//! WP11 — Collaborative Documents (specification pass S13).
//!
//! A Document is an Item whose body lives on the shared rich-text
//! substrate (WP10), extended here with Embedded View references and
//! Comment Anchors. Convergence is an operation-based sequence CRDT
//! implemented in this module with no new dependency (build choice
//! 63): every edit is an operation with a per-operation identity
//! (actor + counter) so a retry applies exactly once, deletions are
//! tombstones, and the visible order is a deterministic traversal of
//! the operation tree, so any two replicas that have received the
//! same operation set hold the same body regardless of delivery
//! order.
//!
//! History is an append-only list of immutable Versions; the head
//! Version aggregates edits until the calendar day or the primary
//! editor changes (the pass's stated granularity floor). Restore
//! appends a new head; Fork creates an independent Document with a
//! provenance Association Link to the source Document and Version.
//!
//! Presence is ephemeral and lives only in a process-local registry
//! in this module: it is never written to the store.

use crate::coll;
use crate::richtext::{Block, Inline, RichText};
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

// ------------------------------------------------------------ CRDT

/// Per-operation identity: the acting actor plus a per-actor
/// monotonic counter. Delivery of the same operation twice is
/// detected by this identity and applied once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OpId {
    pub actor: crate::Id,
    pub counter: u64,
}

impl Ord for OpId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.counter
            .cmp(&other.counter)
            .then_with(|| self.actor.cmp(&other.actor))
    }
}

impl PartialOrd for OpId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// One edit operation against a Document body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EditOp {
    Insert {
        id: OpId,
        /// The character this insertion follows; None means the
        /// start of the body.
        prev: Option<OpId>,
        ch: char,
    },
    Delete {
        id: OpId,
        target: OpId,
    },
}

impl EditOp {
    pub fn id(&self) -> OpId {
        match self {
            EditOp::Insert { id, .. } => *id,
            EditOp::Delete { id, .. } => *id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CharNode {
    id: OpId,
    prev: Option<OpId>,
    ch: char,
    deleted: bool,
}

/// The convergent body state: a tree of character nodes. Children of
/// one parent are ordered by operation identity descending, and the
/// visible sequence is a pre-order traversal, so the result depends
/// only on the operation set, never on arrival order. Operations
/// whose causal parent has not arrived yet are buffered and drained
/// when it lands.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CrdtDoc {
    nodes: Vec<CharNode>,
    applied: Vec<OpId>,
    pending: Vec<EditOp>,
}

impl CrdtDoc {
    pub fn new() -> CrdtDoc {
        CrdtDoc::default()
    }

    /// Build a state (and its operation list) from plain text,
    /// attributed to one actor as a linear chain.
    pub fn from_text(actor: crate::Id, text: &str) -> (CrdtDoc, Vec<EditOp>) {
        let mut doc = CrdtDoc::new();
        let mut ops = Vec::new();
        let mut prev = None;
        for (i, ch) in text.chars().enumerate() {
            let op = EditOp::Insert {
                id: OpId {
                    actor,
                    counter: (i + 1) as u64,
                },
                prev,
                ch,
            };
            prev = Some(op.id());
            doc.apply(&op);
            ops.push(op);
        }
        (doc, ops)
    }

    fn has_node(&self, id: OpId) -> bool {
        self.nodes.iter().any(|n| n.id == id)
    }

    /// Apply one operation. Returns true when the operation changed
    /// the state, false when it was a duplicate (already applied) —
    /// a redelivery is never an error and never applies twice.
    /// Operations delivered before their causal parent are buffered
    /// and report false until the parent arrives and drains them.
    pub fn apply(&mut self, op: &EditOp) -> bool {
        if self.applied.contains(&op.id()) {
            return false;
        }
        match op {
            EditOp::Insert { id, prev, ch } => {
                if let Some(prev) = prev {
                    if !self.has_node(*prev) {
                        if !self.pending.iter().any(|p| p.id() == op.id()) {
                            self.pending.push(op.clone());
                        }
                        return false;
                    }
                }
                self.nodes.push(CharNode {
                    id: *id,
                    prev: *prev,
                    ch: *ch,
                    deleted: false,
                });
                self.applied.push(*id);
            }
            EditOp::Delete { id, target } => {
                if !self.has_node(*target) {
                    if !self.pending.iter().any(|p| p.id() == op.id()) {
                        self.pending.push(op.clone());
                    }
                    return false;
                }
                if let Some(node) = self.nodes.iter_mut().find(|n| n.id == *target) {
                    node.deleted = true;
                }
                self.applied.push(*id);
            }
        }
        // Drain anything the new operation unblocked.
        loop {
            let ready: Vec<EditOp> = self
                .pending
                .iter()
                .filter(|p| match p {
                    EditOp::Insert { prev, .. } => prev.map(|pr| self.has_node(pr)).unwrap_or(true),
                    EditOp::Delete { target, .. } => self.has_node(*target),
                })
                .cloned()
                .collect();
            if ready.is_empty() {
                break;
            }
            self.pending
                .retain(|p| !ready.iter().any(|r| r.id() == p.id()));
            for op in &ready {
                self.apply(op);
            }
        }
        true
    }

    /// Node identifiers in visible (sequence) order, including
    /// tombstoned nodes, so a local replica can address positions.
    pub fn ordered_node_ids(&self) -> Vec<OpId> {
        let mut children: HashMap<Option<OpId>, Vec<OpId>> = HashMap::new();
        for node in &self.nodes {
            children.entry(node.prev).or_default().push(node.id);
        }
        for list in children.values_mut() {
            // Deterministic interleaving: siblings sort by operation
            // identity, highest first, at every replica alike.
            list.sort_by(|a, b| b.cmp(a));
        }
        let mut out = Vec::with_capacity(self.nodes.len());
        let mut stack: Vec<OpId> = children
            .get(&None)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .rev()
            .collect();
        while let Some(id) = stack.pop() {
            out.push(id);
            if let Some(kids) = children.get(&Some(id)) {
                for kid in kids.iter().rev() {
                    stack.push(*kid);
                }
            }
        }
        out
    }

    /// The visible text: the traversal order with tombstones hidden.
    pub fn text(&self) -> String {
        let by_id: HashMap<OpId, &CharNode> = self.nodes.iter().map(|n| (n.id, n)).collect();
        let mut out = String::new();
        for id in self.ordered_node_ids() {
            if let Some(node) = by_id.get(&id) {
                if !node.deleted {
                    out.push(node.ch);
                }
            }
        }
        out
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}

/// One actor's local editing replica: local-first editing happens
/// here, and the operations it produces are what sync exchanges.
#[derive(Debug, Clone)]
pub struct LocalReplica {
    pub actor: crate::Id,
    counter: u64,
    pub state: CrdtDoc,
}

impl LocalReplica {
    pub fn new(actor: crate::Id) -> LocalReplica {
        LocalReplica {
            actor,
            counter: 0,
            state: CrdtDoc::new(),
        }
    }

    pub fn from_text(actor: crate::Id, text: &str) -> (LocalReplica, Vec<EditOp>) {
        let (state, ops) = CrdtDoc::from_text(actor, text);
        let counter = ops.len() as u64;
        (
            LocalReplica {
                actor,
                counter,
                state,
            },
            ops,
        )
    }

    fn next_id(&mut self) -> OpId {
        self.counter += 1;
        OpId {
            actor: self.actor,
            counter: self.counter,
        }
    }

    /// Insert one character at a visible index; returns the
    /// operation to broadcast.
    pub fn insert_at(&mut self, visible_index: usize, ch: char) -> EditOp {
        let visible: Vec<OpId> = self
            .state
            .ordered_node_ids()
            .into_iter()
            .filter(|id| {
                self.state
                    .nodes
                    .iter()
                    .find(|n| &n.id == id)
                    .map(|n| !n.deleted)
                    .unwrap_or(false)
            })
            .collect();
        let prev = if visible_index == 0 {
            None
        } else {
            Some(visible[visible_index.min(visible.len()) - 1])
        };
        let op = EditOp::Insert {
            id: self.next_id(),
            prev,
            ch,
        };
        self.state.apply(&op);
        op
    }

    /// Insert one character directly after a known node (or at the
    /// start when `prev` is None); returns the operation.
    pub fn insert_after(&mut self, prev: Option<OpId>, ch: char) -> EditOp {
        let op = EditOp::Insert {
            id: self.next_id(),
            prev,
            ch,
        };
        self.state.apply(&op);
        op
    }

    pub fn insert_text(&mut self, visible_index: usize, text: &str) -> Vec<EditOp> {
        let mut ops = Vec::new();
        let mut chars = text.chars();
        if let Some(first) = chars.next() {
            let first_op = self.insert_at(visible_index, first);
            let mut prev = Some(first_op.id());
            ops.push(first_op);
            for ch in chars {
                let op = self.insert_after(prev, ch);
                prev = Some(op.id());
                ops.push(op);
            }
        }
        ops
    }

    /// Delete the visible character at an index; returns the
    /// operation to broadcast.
    pub fn delete_at(&mut self, visible_index: usize) -> Option<EditOp> {
        let visible: Vec<OpId> = self
            .state
            .ordered_node_ids()
            .into_iter()
            .filter(|id| {
                self.state
                    .nodes
                    .iter()
                    .find(|n| &n.id == id)
                    .map(|n| !n.deleted)
                    .unwrap_or(false)
            })
            .collect();
        let target = *visible.get(visible_index)?;
        let op = EditOp::Delete {
            id: self.next_id(),
            target,
        };
        self.state.apply(&op);
        Some(op)
    }

    pub fn apply_remote(&mut self, op: &EditOp) -> bool {
        // Keep the local counter ahead of any of our own operations
        // echoed back through another path.
        if op.id().actor == self.actor && op.id().counter > self.counter {
            self.counter = op.id().counter;
        }
        self.state.apply(op)
    }

    pub fn text(&self) -> String {
        self.state.text()
    }
}

// ------------------------------------------------------- documents

/// Where a Document lives: the collection root or a Folder. There
/// is deliberately no variant for containment inside another
/// Document (the no-nesting rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placement {
    Root,
    Folder(crate::Id),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentRecord {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub owner_id: crate::Id,
    /// The name exactly as carried on every backend surface: an
    /// untitled Document's name is the empty string.
    pub name: String,
    pub folder_id: Option<crate::Id>,
    pub body: RichText,
    /// The convergent editing state, seeded lazily from the body
    /// when the first operation-based edit arrives.
    #[serde(default)]
    pub crdt: Option<CrdtDoc>,
    /// Provenance for a Fork: (source Document, source Version
    /// ordinal).
    #[serde(default)]
    pub forked_from: Option<(crate::Id, u64)>,
    pub deleted: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentVersion {
    pub document_id: crate::Id,
    /// Ordinal position in history, starting at 1.
    pub ordinal: u64,
    pub name: String,
    pub body: RichText,
    /// The actor whose edits this Version primarily aggregates.
    pub primary_editor: crate::Id,
    /// Set when this head is a Restore of an earlier Version.
    #[serde(default)]
    pub restored_from: Option<u64>,
    pub created_at: i64,
}

/// The anchor between a Comment and the body. A selection anchor
/// carries the quoted text it was made on; re-evaluation against
/// the current body follows surviving text, shrinks to the longest
/// surviving fragment on partial deletion, and detaches when no
/// fragment survives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CommentAnchor {
    /// The Document itself: a document-level discussion comment.
    Document,
    Selection {
        quote: String,
        start: usize,
        len: usize,
        detached: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentReply {
    pub id: crate::Id,
    pub author_id: crate::Id,
    pub body: RichText,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocComment {
    pub id: crate::Id,
    pub document_id: crate::Id,
    pub author_id: crate::Id,
    pub body: RichText,
    pub anchor: CommentAnchor,
    pub resolved: bool,
    pub resolved_by: Option<crate::Id>,
    pub replies: Vec<CommentReply>,
    pub created_at: i64,
    pub resolved_at: Option<i64>,
}

/// Re-evaluate a selection anchor against the current plain text.
pub fn evaluate_anchor(quote: &str, text: &str) -> (usize, usize, bool) {
    let text_chars: Vec<char> = text.chars().collect();
    let quote_chars: Vec<char> = quote.chars().collect();
    if quote_chars.is_empty() {
        return (0, 0, true);
    }
    if let Some(start) = find_subslice(&text_chars, &quote_chars) {
        return (start, quote_chars.len(), false);
    }
    // Partial survival: a contiguous deletion leaves a prefix of
    // the quote, a suffix, or both. The longer surviving end (the
    // prefix on a tie) is the shrunken anchor. Fragments shorter
    // than two characters do not count for longer quotes: a lone
    // coincidental character elsewhere in the body is not
    // surviving text.
    let min_len = if quote_chars.len() <= 2 { 1 } else { 2 };
    for len in (min_len..quote_chars.len()).rev() {
        let prefix = &quote_chars[..len];
        if let Some(found) = find_subslice(&text_chars, prefix) {
            return (found, len, false);
        }
        let suffix = &quote_chars[quote_chars.len() - len..];
        if let Some(found) = find_subslice(&text_chars, suffix) {
            return (found, len, false);
        }
    }
    (0, 0, true)
}

fn find_subslice(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    (0..=(haystack.len() - needle.len())).find(|&i| &haystack[i..i + needle.len()] == needle)
}

// -------------------------------------------------- embedded views

/// What an Embedded View block points at (the kind lives on the
/// substrate block; this is the documents module's name for it).
/// Database and DatabaseView targets resolve through the resolver
/// interface; their data surface activates with the database
/// package (WP13).
pub type EmbeddedKind = crate::richtext::EmbeddedTargetKind;

#[derive(Debug, Clone, PartialEq)]
pub enum EmbeddedResolution {
    /// The target's current data, rendered under the reader's
    /// standing; the summary is the target's current label.
    Live {
        target_id: crate::Id,
        kind: EmbeddedKind,
        summary: String,
    },
    /// The target exists but the reader cannot open it: an
    /// inaccessible reference, with nothing about it revealed.
    Inaccessible {
        target_id: crate::Id,
        kind: EmbeddedKind,
    },
    /// The target is deleted or not yet available: the
    /// unavailable-reference rendering. The Document opens normally.
    Unavailable {
        target_id: crate::Id,
        kind: EmbeddedKind,
    },
}

/// The resolver interface Embedded View targets are read through.
/// The database package (WP13) implements this for Database and
/// DatabaseView targets; the domain's own implementation below
/// covers the target kinds that exist in this package.
pub trait EmbeddedTargetResolver {
    fn resolve_embedded(
        &self,
        reader: &ActorContext,
        kind: EmbeddedKind,
        target_id: crate::Id,
    ) -> DomainResult<EmbeddedResolution>;
}

impl<S: Store> EmbeddedTargetResolver for Domain<S> {
    fn resolve_embedded(
        &self,
        reader: &ActorContext,
        kind: EmbeddedKind,
        target_id: crate::Id,
    ) -> DomainResult<EmbeddedResolution> {
        match kind {
            EmbeddedKind::Database | EmbeddedKind::DatabaseView => {
                // Activated at WP13 (ledger entry 96): database
                // targets resolve live under the reader's standing
                // through the database registry.
                self.resolve_database_embed(reader, kind, target_id)
            }
            EmbeddedKind::SavedView => {
                let views = self.list_saved_views(reader)?;
                if views.iter().any(|v| v.id == target_id) {
                    Ok(EmbeddedResolution::Live {
                        target_id,
                        kind,
                        summary: views
                            .iter()
                            .find(|v| v.id == target_id)
                            .map(|v| v.name.clone())
                            .unwrap_or_default(),
                    })
                } else {
                    // A saved view the reader cannot see is an
                    // inaccessible reference, never a leak.
                    Ok(EmbeddedResolution::Inaccessible { target_id, kind })
                }
            }
            EmbeddedKind::TaskView | EmbeddedKind::Item => match self.item_by_id(target_id)? {
                Some(item) if !item.deleted && item.workspace_id == reader.workspace_id => {
                    if self.access_level_for(reader.user_id, &item)?.is_some() {
                        Ok(EmbeddedResolution::Live {
                            target_id,
                            kind,
                            summary: item.title.clone(),
                        })
                    } else {
                        Ok(EmbeddedResolution::Inaccessible { target_id, kind })
                    }
                }
                _ => Ok(EmbeddedResolution::Unavailable { target_id, kind }),
            },
        }
    }
}

/// A Document as read: the record, its body, the per-block Embedded
/// View resolutions under the reader's standing, and the
/// document-level discussion thread returned alongside content.
#[derive(Debug, Clone)]
pub struct DocumentRead {
    pub document: DocumentRecord,
    pub embedded: Vec<EmbeddedResolution>,
    pub discussion: Vec<DocComment>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RestoreOutcome {
    /// A new head was appended.
    Restored(DocumentVersion),
    /// The chosen Version is already current: an idempotent no-op,
    /// reported as such.
    AlreadyCurrent,
}

#[derive(Debug, Clone)]
pub enum SyncOutcome {
    Applied {
        applied: usize,
        duplicates: usize,
    },
    /// The actor's access was revoked while they were offline:
    /// nothing was applied, the operations are reported back as
    /// unapplied, and the actor's local text (their edits merged
    /// onto the current body) is retained for them.
    RejectedRevoked {
        unapplied: Vec<EditOp>,
        retained_text: String,
    },
}

// ---------------------------------------------------------- presence

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Presence {
    pub document_id: crate::Id,
    pub user_id: crate::Id,
    pub editing: bool,
    pub selection: Option<(usize, usize)>,
    pub last_seen_at: i64,
}

static PRESENCE: Mutex<Option<HashMap<crate::Id, Vec<Presence>>>> = Mutex::new(None);

fn presence_map() -> std::sync::MutexGuard<'static, Option<HashMap<crate::Id, Vec<Presence>>>> {
    PRESENCE.lock().unwrap()
}

// ------------------------------------------------------------ service

fn day_of(millis: i64) -> i64 {
    millis.div_euclid(86_400_000)
}

impl<S: Store> Domain<S> {
    pub fn document_by_id(&self, id: crate::Id) -> DomainResult<Option<DocumentRecord>> {
        self.load(coll::DOCUMENTS, &id.to_hex())
    }

    fn require_document(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
        min: crate::AccessLevel,
    ) -> DomainResult<(DocumentRecord, crate::AccessLevel)> {
        let (_item, level) = self.require_level(ctx, id, min)?;
        let record = self
            .document_by_id(id)?
            .ok_or_else(|| DomainError::not_found("document not found"))?;
        if record.deleted || record.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("document not found"));
        }
        Ok((record, level))
    }

    fn versions_of(&self, document_id: crate::Id) -> DomainResult<Vec<DocumentVersion>> {
        let mut versions: Vec<DocumentVersion> =
            self.scan(coll::DOC_VERSIONS, &format!("{}:", document_id.to_hex()))?;
        versions.sort_by_key(|v| v.ordinal);
        Ok(versions)
    }

    fn save_version(&self, version: &DocumentVersion) -> DomainResult<()> {
        let key = format!("{}:{:012}", version.document_id.to_hex(), version.ordinal);
        self.save(coll::DOC_VERSIONS, &key, version)
    }

    /// Record a body state into history under the granularity rule:
    /// a new Version starts when the calendar day or the primary
    /// editor differs from the head Version's; otherwise the head
    /// Version's snapshot absorbs the edit (aggregation).
    fn record_version(
        &self,
        record: &DocumentRecord,
        actor: crate::Id,
        restored_from: Option<u64>,
    ) -> DomainResult<DocumentVersion> {
        let versions = self.versions_of(record.id)?;
        let now = self.now();
        if restored_from.is_none() {
            if let Some(head) = versions.last() {
                if head.primary_editor == actor && day_of(head.created_at) == day_of(now) {
                    let mut head = head.clone();
                    head.body = record.body.clone();
                    head.name = record.name.clone();
                    self.save_version(&head)?;
                    return Ok(head);
                }
            }
        }
        let version = DocumentVersion {
            document_id: record.id,
            ordinal: versions.last().map(|v| v.ordinal + 1).unwrap_or(1),
            name: record.name.clone(),
            body: record.body.clone(),
            primary_editor: actor,
            restored_from,
            created_at: now,
        };
        self.save_version(&version)?;
        Ok(version)
    }

    /// Sync the body's mention occurrences and Embedding links into
    /// the linking graph. Body mentions are Body-context: they
    /// create links and backlinks but notify nobody and grant
    /// nothing. Called without the write guard held (the link
    /// operations take it themselves).
    fn sync_body_links(&self, ctx: &ActorContext, record: &DocumentRecord) {
        for target in record.body.item_mentions() {
            let _ = self.add_mention(
                ctx,
                record.id,
                crate::Endpoint::Item(target),
                "body",
                crate::AnchorContext::Body,
            );
        }
        for member in record.body.member_mentions() {
            let _ = self.add_mention(
                ctx,
                record.id,
                crate::Endpoint::Member(member),
                "body",
                crate::AnchorContext::Body,
            );
        }
        for (_kind, target) in record.body.embedded_refs() {
            let _ = self.create_structural_link(
                ctx,
                crate::LinkKind::Embedding,
                crate::Endpoint::Item(record.id),
                crate::Endpoint::Item(target),
            );
        }
    }

    // ------------------------------------------------------ create

    pub fn create_document(
        &self,
        ctx: &ActorContext,
        name: &str,
        placement: Placement,
        body: RichText,
    ) -> DomainResult<DocumentRecord> {
        if name.chars().count() > 200 {
            return Err(DomainError::validation(
                "document name exceeds the 200 character ceiling",
            ));
        }
        let folder_id = match placement {
            Placement::Root => None,
            Placement::Folder(folder_id) => {
                let folder: Option<crate::Folder> =
                    self.load(coll::FOLDERS, &folder_id.to_hex())?;
                match folder {
                    Some(folder) if folder.workspace_id == ctx.workspace_id => {}
                    _ => {
                        return Err(DomainError::validation(
                            "placement folder is not in this workspace",
                        ))
                    }
                }
                Some(folder_id)
            }
        };
        let record = {
            let _guard = self.write_guard();
            let item = self.create_item(ctx, "Document", name)?;
            let now = self.now();
            let record = DocumentRecord {
                id: item.id,
                workspace_id: ctx.workspace_id,
                owner_id: ctx.user_id,
                name: name.to_string(),
                folder_id,
                body,
                crdt: None,
                forked_from: None,
                deleted: false,
                created_at: now,
                updated_at: now,
            };
            self.save(coll::DOCUMENTS, &record.id.to_hex(), &record)?;
            self.record_version(&record, ctx.user_id, None)?;
            self.emit(
                ctx.workspace_id,
                "document.created",
                Some(ctx.user_id),
                serde_json::json!({ "document_id": record.id.to_hex() }),
            )?;
            record
        };
        self.sync_body_links(ctx, &record);
        Ok(record)
    }

    /// The no-nesting rule, stated as an operation: placing a
    /// Document inside another Document is refused; embedding or
    /// mentioning the target is offered instead.
    pub fn place_document_inside_document(
        &self,
        ctx: &ActorContext,
        document_id: crate::Id,
        _container_document_id: crate::Id,
    ) -> DomainResult<()> {
        let _ = self.require_document(ctx, document_id, crate::AccessLevel::Viewer)?;
        Err(DomainError::validation(
            "a document cannot be placed inside another document; embed or mention the target instead",
        ))
    }

    pub fn list_documents(&self, ctx: &ActorContext) -> DomainResult<Vec<DocumentRecord>> {
        let all: Vec<DocumentRecord> = self.scan(coll::DOCUMENTS, "")?;
        let mut out = Vec::new();
        for record in all {
            if record.workspace_id != ctx.workspace_id || record.deleted {
                continue;
            }
            if let Some(item) = self.item_by_id(record.id)? {
                if self.access_level_for(ctx.user_id, &item)?.is_some() {
                    out.push(record);
                }
            }
        }
        out.sort_by_key(|r| std::cmp::Reverse(r.updated_at));
        Ok(out)
    }

    pub fn get_document(&self, ctx: &ActorContext, id: crate::Id) -> DomainResult<DocumentRecord> {
        Ok(self
            .require_document(ctx, id, crate::AccessLevel::Viewer)?
            .0)
    }

    /// Read a Document with its Embedded Views resolved at read
    /// time under the reader's standing, and its document-level
    /// discussion thread alongside.
    pub fn read_document(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
        resolver: &dyn EmbeddedTargetResolver,
    ) -> DomainResult<DocumentRead> {
        let (record, _level) = self.require_document(ctx, id, crate::AccessLevel::Viewer)?;
        let mut embedded = Vec::new();
        for (kind, target) in record.body.embedded_refs() {
            // A deleted target renders unavailable and never blocks
            // the Document opening.
            let resolution = match self.item_by_id(target)? {
                Some(item) if item.deleted => EmbeddedResolution::Unavailable {
                    target_id: target,
                    kind,
                },
                _ => resolver.resolve_embedded(ctx, kind, target)?,
            };
            embedded.push(resolution);
        }
        let discussion = self
            .list_comments(ctx, id, true)?
            .into_iter()
            .filter(|c| matches!(c.anchor, CommentAnchor::Document))
            .collect();
        Ok(DocumentRead {
            document: record,
            embedded,
            discussion,
        })
    }

    pub fn rename_document(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
        name: &str,
    ) -> DomainResult<DocumentRecord> {
        if name.chars().count() > 200 {
            return Err(DomainError::validation(
                "document name exceeds the 200 character ceiling",
            ));
        }
        let _guard = self.write_guard();
        let (mut record, _level) = self.require_document(ctx, id, crate::AccessLevel::Editor)?;
        record.name = name.to_string();
        record.updated_at = self.now();
        self.save(coll::DOCUMENTS, &record.id.to_hex(), &record)?;
        if let Some(mut item) = self.item_by_id(id)? {
            self.rename_item(&mut item, name)?;
        }
        self.record_version(&record, ctx.user_id, None)?;
        Ok(record)
    }

    // -------------------------------------------------------- edit

    /// Replace the body wholesale (the non-collaborative edit path:
    /// imports, agent batch edits, tests of record). Collaborative
    /// edits go through `apply_edit_ops`.
    pub fn edit_body(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
        body: RichText,
    ) -> DomainResult<DocumentRecord> {
        let record = {
            let _guard = self.write_guard();
            let (mut record, _level) =
                self.require_document(ctx, id, crate::AccessLevel::Editor)?;
            record.body = body;
            record.crdt = None;
            record.updated_at = self.now();
            self.save(coll::DOCUMENTS, &record.id.to_hex(), &record)?;
            self.record_version(&record, ctx.user_id, None)?;
            self.emit(
                ctx.workspace_id,
                "document.edited",
                Some(ctx.user_id),
                serde_json::json!({ "document_id": id.to_hex() }),
            )?;
            record
        };
        self.sync_body_links(ctx, &record);
        self.reevaluate_anchors(id)?;
        Ok(record)
    }

    /// Apply operation-based edits from one actor. Idempotent per
    /// operation: a redelivered operation applies zero extra times.
    pub fn apply_edit_ops(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
        ops: &[EditOp],
    ) -> DomainResult<SyncOutcome> {
        let record = {
            let _guard = self.write_guard();
            let (mut record, _level) =
                self.require_document(ctx, id, crate::AccessLevel::Editor)?;
            let mut crdt = match record.crdt.take() {
                Some(crdt) => crdt,
                None => CrdtDoc::from_text(record.owner_id, &record.body.plain_text()).0,
            };
            let mut applied = 0usize;
            let mut duplicates = 0usize;
            for op in ops {
                if crdt.apply(op) {
                    applied += 1;
                } else if crdt.applied.contains(&op.id()) {
                    duplicates += 1;
                }
            }
            record.body = RichText::from_plain(&crdt.text());
            record.crdt = Some(crdt);
            record.updated_at = self.now();
            self.save(coll::DOCUMENTS, &record.id.to_hex(), &record)?;
            self.record_version(&record, ctx.user_id, None)?;
            (record, applied, duplicates)
        };
        let (record, applied, duplicates) = record;
        self.sync_body_links(ctx, &record);
        self.reevaluate_anchors(id)?;
        Ok(SyncOutcome::Applied {
            applied,
            duplicates,
        })
    }

    /// Reconnect synchronisation for edits made offline. When the
    /// actor's access was revoked while offline, nothing is
    /// applied: the operations come back as unapplied and the
    /// actor's local text (their edits over the current body) is
    /// retained in the outcome for their client to keep.
    pub fn sync_offline_edits(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
        ops: &[EditOp],
    ) -> DomainResult<SyncOutcome> {
        match self.require_document(ctx, id, crate::AccessLevel::Editor) {
            Ok(_) => self.apply_edit_ops(ctx, id, ops),
            Err(_) => {
                // The document may simply not exist for this actor;
                // either way nothing is applied. Reconstruct the
                // retained local text when the record is loadable
                // directly (same workspace, deleted or not).
                // The actor's operations were authored against
                // their own replica; the retained local text is
                // stated here as the current body plus the inserted
                // characters of the unapplied operations, in order.
                // The client's own copy remains authoritative.
                let mut inserted = String::new();
                for op in ops {
                    if let EditOp::Insert { ch, .. } = op {
                        inserted.push(*ch);
                    }
                }
                let retained_text = match self.document_by_id(id)? {
                    Some(record) if record.workspace_id == ctx.workspace_id => {
                        let mut text = record.body.plain_text();
                        text.push_str(&inserted);
                        text
                    }
                    _ => inserted,
                };
                Ok(SyncOutcome::RejectedRevoked {
                    unapplied: ops.to_vec(),
                    retained_text,
                })
            }
        }
    }

    pub fn delete_document(&self, ctx: &ActorContext, id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let (mut record, _level) = self.require_document(ctx, id, crate::AccessLevel::Owner)?;
        record.deleted = true;
        record.updated_at = self.now();
        self.save(coll::DOCUMENTS, &record.id.to_hex(), &record)?;
        if let Some(mut item) = self.item_by_id(id)? {
            item.deleted = true;
            item.updated_at = self.now();
            self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        }
        self.emit(
            ctx.workspace_id,
            "document.deleted",
            Some(ctx.user_id),
            serde_json::json!({ "document_id": id.to_hex() }),
        )?;
        Ok(())
    }

    // ----------------------------------------------------- history

    pub fn list_versions(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
    ) -> DomainResult<Vec<DocumentVersion>> {
        // Established: Viewer and Commenter may open history.
        let _ = self.require_document(ctx, id, crate::AccessLevel::Viewer)?;
        let mut versions = self.versions_of(id)?;
        versions.reverse();
        Ok(versions)
    }

    pub fn get_version(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
        ordinal: u64,
    ) -> DomainResult<DocumentVersion> {
        let _ = self.require_document(ctx, id, crate::AccessLevel::Viewer)?;
        self.versions_of(id)?
            .into_iter()
            .find(|v| v.ordinal == ordinal)
            .ok_or_else(|| DomainError::not_found("version not found"))
    }

    pub fn restore_version(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
        ordinal: u64,
    ) -> DomainResult<RestoreOutcome> {
        let version = {
            let _guard = self.write_guard();
            let (mut record, _level) =
                self.require_document(ctx, id, crate::AccessLevel::Editor)?;
            let versions = self.versions_of(id)?;
            let target = versions
                .iter()
                .find(|v| v.ordinal == ordinal)
                .cloned()
                .ok_or_else(|| DomainError::validation("version does not exist"))?;
            if let Some(head) = versions.last() {
                if head.ordinal == target.ordinal && head.body == record.body {
                    return Ok(RestoreOutcome::AlreadyCurrent);
                }
            }
            record.body = target.body.clone();
            record.name = target.name.clone();
            record.crdt = None;
            record.updated_at = self.now();
            self.save(coll::DOCUMENTS, &record.id.to_hex(), &record)?;
            if let Some(mut item) = self.item_by_id(id)? {
                self.rename_item(&mut item, &record.name)?;
            }
            let head = self.record_version(&record, ctx.user_id, Some(ordinal))?;
            self.emit(
                ctx.workspace_id,
                "document.version_restored",
                Some(ctx.user_id),
                serde_json::json!({
                    "document_id": id.to_hex(),
                    "restored_from": ordinal,
                }),
            )?;
            head
        };
        self.reevaluate_anchors(id)?;
        Ok(RestoreOutcome::Restored(version))
    }

    /// Fork a Version into an independent Document owned by the
    /// forking actor. Only read access to the Version is required;
    /// a non-reader's attempt is refused as not-found.
    pub fn fork_version(
        &self,
        ctx: &ActorContext,
        id: crate::Id,
        ordinal: u64,
    ) -> DomainResult<DocumentRecord> {
        let (source, version) = {
            let _ = self.require_document(ctx, id, crate::AccessLevel::Viewer)?;
            let version = self.get_version(ctx, id, ordinal)?;
            let source = self.document_by_id(id)?.unwrap();
            (source, version)
        };
        let fork = {
            let _guard = self.write_guard();
            let item = self.create_item(ctx, "Document", &version.name)?;
            let now = self.now();
            let record = DocumentRecord {
                id: item.id,
                workspace_id: ctx.workspace_id,
                owner_id: ctx.user_id,
                name: version.name.clone(),
                folder_id: source.folder_id,
                body: version.body.clone(),
                crdt: None,
                forked_from: Some((id, ordinal)),
                deleted: false,
                created_at: now,
                updated_at: now,
            };
            self.save(coll::DOCUMENTS, &record.id.to_hex(), &record)?;
            self.record_version(&record, ctx.user_id, None)?;
            self.emit(
                ctx.workspace_id,
                "document.forked",
                Some(ctx.user_id),
                serde_json::json!({
                    "document_id": record.id.to_hex(),
                    "source_document_id": id.to_hex(),
                    "source_version": ordinal,
                }),
            )?;
            record
        };
        // Provenance: an Association Link from the Fork to the
        // source Document (the Version is recorded on the record).
        let _ = self.create_structural_link(
            ctx,
            crate::LinkKind::Association,
            crate::Endpoint::Item(fork.id),
            crate::Endpoint::Item(id),
        );
        Ok(fork)
    }

    // ---------------------------------------------------- comments

    fn comments_of(&self, document_id: crate::Id) -> DomainResult<Vec<DocComment>> {
        let mut comments: Vec<DocComment> =
            self.scan(coll::DOC_COMMENTS, &format!("{}:", document_id.to_hex()))?;
        comments.sort_by_key(|c| c.created_at);
        Ok(comments)
    }

    fn save_comment(&self, comment: &DocComment) -> DomainResult<()> {
        let key = format!(
            "{}:{:012}",
            comment.document_id.to_hex(),
            comment.created_at
        );
        // created_at can collide for same-millisecond comments; the
        // identifier breaks the tie deterministically.
        let key = format!("{key}:{}", comment.id.to_hex());
        self.save(coll::DOC_COMMENTS, &key, comment)
    }

    fn comment_by_id(&self, comment_id: crate::Id) -> DomainResult<Option<DocComment>> {
        let all: Vec<DocComment> = self.scan(coll::DOC_COMMENTS, "")?;
        Ok(all.into_iter().find(|c| c.id == comment_id))
    }

    fn reevaluate_anchors(&self, document_id: crate::Id) -> DomainResult<()> {
        let Some(record) = self.document_by_id(document_id)? else {
            return Ok(());
        };
        let text = record.body.plain_text();
        for mut comment in self.comments_of(document_id)? {
            if let CommentAnchor::Selection {
                quote,
                start,
                len,
                detached,
            } = &comment.anchor
            {
                let (new_start, new_len, new_detached) = evaluate_anchor(quote, &text);
                if (new_start, new_len, new_detached) != (*start, *len, *detached) {
                    comment.anchor = CommentAnchor::Selection {
                        quote: quote.clone(),
                        start: new_start,
                        len: new_len,
                        detached: new_detached,
                    };
                    self.save_comment(&comment)?;
                }
            }
        }
        Ok(())
    }

    /// Create a Comment. `selection` is a character range over the
    /// body's plain text; None creates a document-level comment
    /// whose anchor is the Document itself. An empty selection is
    /// refused.
    pub fn add_comment(
        &self,
        ctx: &ActorContext,
        document_id: crate::Id,
        body: RichText,
        selection: Option<(usize, usize)>,
    ) -> DomainResult<DocComment> {
        if body.plain_text().trim().is_empty() && body.member_mentions().is_empty() {
            return Err(DomainError::validation("comment text must not be empty"));
        }
        let comment = {
            let _guard = self.write_guard();
            let (record, _level) =
                self.require_document(ctx, document_id, crate::AccessLevel::Commenter)?;
            let anchor = match selection {
                None => CommentAnchor::Document,
                Some((start, end)) => {
                    if end <= start {
                        return Err(DomainError::validation(
                            "a comment anchors to a non-empty selection",
                        ));
                    }
                    let chars: Vec<char> = record.body.plain_text().chars().collect();
                    if end > chars.len() {
                        return Err(DomainError::validation("selection out of range"));
                    }
                    let quote: String = chars[start..end].iter().collect();
                    CommentAnchor::Selection {
                        quote,
                        start,
                        len: end - start,
                        detached: false,
                    }
                }
            };
            let comment = DocComment {
                id: self.new_id(),
                document_id,
                author_id: ctx.user_id,
                body,
                anchor,
                resolved: false,
                resolved_by: None,
                replies: Vec::new(),
                created_at: self.now(),
                resolved_at: None,
            };
            self.save_comment(&comment)?;
            self.emit(
                ctx.workspace_id,
                "document.comment_created",
                Some(ctx.user_id),
                serde_json::json!({
                    "document_id": document_id.to_hex(),
                    "comment_id": comment.id.to_hex(),
                }),
            )?;
            comment
        };
        // Comment mentions notify through the linking/inbox path:
        // a Mention occurrence in Comment context, then the inbox
        // pump turns it into a Mention Entry for members who can
        // open the Document. Body mentions never take this path.
        for member in comment.body.member_mentions() {
            if member != ctx.user_id {
                let _ = self.add_mention(
                    ctx,
                    document_id,
                    crate::Endpoint::Member(member),
                    "comment",
                    crate::AnchorContext::Comment,
                );
            }
        }
        let _ = self.pump_inbox_events(ctx.workspace_id);
        Ok(comment)
    }

    pub fn list_comments(
        &self,
        ctx: &ActorContext,
        document_id: crate::Id,
        include_resolved: bool,
    ) -> DomainResult<Vec<DocComment>> {
        let _ = self.require_document(ctx, document_id, crate::AccessLevel::Viewer)?;
        self.reevaluate_anchors(document_id)?;
        let comments = self.comments_of(document_id)?;
        Ok(comments
            .into_iter()
            .filter(|c| include_resolved || !c.resolved)
            .collect())
    }

    pub fn reply_to_comment(
        &self,
        ctx: &ActorContext,
        comment_id: crate::Id,
        body: RichText,
    ) -> DomainResult<DocComment> {
        if body.plain_text().trim().is_empty() && body.member_mentions().is_empty() {
            return Err(DomainError::validation("reply text must not be empty"));
        }
        let _guard = self.write_guard();
        let mut comment = self
            .comment_by_id(comment_id)?
            .ok_or_else(|| DomainError::not_found("comment not found"))?;
        let _ = self.require_document(ctx, comment.document_id, crate::AccessLevel::Commenter)?;
        comment.replies.push(CommentReply {
            id: self.new_id(),
            author_id: ctx.user_id,
            body,
            created_at: self.now(),
        });
        self.save_comment(&comment)?;
        self.emit(
            ctx.workspace_id,
            "document.comment_reply",
            Some(ctx.user_id),
            serde_json::json!({
                "document_id": comment.document_id.to_hex(),
                "comment_id": comment.id.to_hex(),
                "parent_author_id": comment.author_id.to_hex(),
            }),
        )?;
        Ok(comment)
    }

    pub fn resolve_comment(
        &self,
        ctx: &ActorContext,
        comment_id: crate::Id,
        resolved: bool,
    ) -> DomainResult<DocComment> {
        let _guard = self.write_guard();
        let mut comment = self
            .comment_by_id(comment_id)?
            .ok_or_else(|| DomainError::not_found("comment not found"))?;
        let _ = self.require_document(ctx, comment.document_id, crate::AccessLevel::Commenter)?;
        comment.resolved = resolved;
        comment.resolved_by = if resolved { Some(ctx.user_id) } else { None };
        comment.resolved_at = if resolved { Some(self.now()) } else { None };
        self.save_comment(&comment)?;
        Ok(comment)
    }

    // ------------------------------------------------------ export

    /// Plain markdown export of the current body. Mentions serialise
    /// as their display label plus a durable textual reference;
    /// Embedded Views serialise as a reference; comments,
    /// Properties, presence, and history are excluded.
    pub fn export_markdown(&self, ctx: &ActorContext, id: crate::Id) -> DomainResult<String> {
        let (record, _level) = self.require_document(ctx, id, crate::AccessLevel::Viewer)?;
        let mut out: Vec<String> = Vec::new();
        for block in &record.body.blocks {
            match block {
                Block::Paragraph { inlines } => out.push(inlines_markdown(inlines)),
                Block::Heading { level, inlines } => out.push(format!(
                    "{} {}",
                    "#".repeat((*level).into()),
                    inlines_markdown(inlines)
                )),
                Block::BulletList { items } => {
                    for item in items {
                        out.push(format!("- {}", inlines_markdown(item)));
                    }
                }
                Block::Checklist { items } => {
                    for item in items {
                        let mark = if item.checked { "x" } else { " " };
                        out.push(format!("- [{mark}] {}", inlines_markdown(&item.inlines)));
                    }
                }
                Block::EmbeddedView {
                    kind,
                    target_id,
                    label,
                } => {
                    let _ = label;
                    out.push(format!(
                        "[embedded view: {:?}:{}]",
                        kind,
                        target_id.to_hex()
                    ));
                }
            }
        }
        Ok(out.join("\n"))
    }

    // ---------------------------------------------------- presence

    /// Join the ephemeral presence set for a Document the actor can
    /// open. Presence is visible only to Members with the Document
    /// open, and is never persisted.
    pub fn join_presence(
        &self,
        ctx: &ActorContext,
        document_id: crate::Id,
        editing: bool,
        selection: Option<(usize, usize)>,
    ) -> DomainResult<Vec<Presence>> {
        let _ = self.require_document(ctx, document_id, crate::AccessLevel::Viewer)?;
        let now = self.now();
        {
            let mut guard = presence_map();
            let map = guard.get_or_insert_with(HashMap::new);
            let list = map.entry(document_id).or_default();
            list.retain(|p| p.user_id != ctx.user_id);
            list.push(Presence {
                document_id,
                user_id: ctx.user_id,
                editing,
                selection,
                last_seen_at: now,
            });
        }
        self.list_presence(ctx, document_id)
    }

    pub fn list_presence(
        &self,
        ctx: &ActorContext,
        document_id: crate::Id,
    ) -> DomainResult<Vec<Presence>> {
        let _ = self.require_document(ctx, document_id, crate::AccessLevel::Viewer)?;
        let now = self.now();
        let mut guard = presence_map();
        let map = guard.get_or_insert_with(HashMap::new);
        let list = map.entry(document_id).or_default();
        // Presence expires within seconds of inactivity.
        list.retain(|p| now - p.last_seen_at <= 30_000);
        Ok(list.clone())
    }

    pub fn leave_presence(&self, ctx: &ActorContext, document_id: crate::Id) {
        let mut guard = presence_map();
        if let Some(map) = guard.as_mut() {
            if let Some(list) = map.get_mut(&document_id) {
                list.retain(|p| p.user_id != ctx.user_id);
            }
        }
    }

    // ---------------------------------------------- checklist tasks

    /// Bulk-convert checklist items to Tasks through the WP10 API:
    /// the Document is the Origin, creation follows selection
    /// order, skips are reported, and the items remain in the body.
    pub fn convert_checklist_to_tasks(
        &self,
        ctx: &ActorContext,
        document_id: crate::Id,
        selected: Option<Vec<usize>>,
        team_context: bool,
    ) -> DomainResult<crate::tasks::BulkOutcome> {
        let (record, _level) =
            self.require_document(ctx, document_id, crate::AccessLevel::Viewer)?;
        let all = record.body.checklist_texts();
        let texts: Vec<String> = match selected {
            Some(indices) => indices
                .iter()
                .filter_map(|i| all.get(*i).cloned())
                .collect(),
            None => all,
        };
        self.create_tasks_bulk_from_checklist(ctx, document_id, &texts, team_context)
    }
}

fn inlines_markdown(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        let mut text = inline.text.clone();
        if inline.code {
            text = format!("`{text}`");
        }
        if inline.bold {
            text = format!("**{text}**");
        }
        if inline.italic {
            text = format!("*{text}*");
        }
        if let Some(link) = &inline.link {
            text = format!("[{text}]({link})");
        }
        if let (Some(kind), Some(target)) = (inline.mention_kind, inline.mention_id) {
            let kind_label = match kind {
                crate::richtext::MentionKind::Member => "member",
                crate::richtext::MentionKind::Item => "item",
                crate::richtext::MentionKind::Space => "space",
            };
            text = format!("{text} (ref: {kind_label}:{})", target.to_hex());
        }
        if let Some(file) = inline.file_ref {
            text = format!("{text} (ref: file:{})", file.to_hex());
        }
        out.push_str(&text);
    }
    out
}

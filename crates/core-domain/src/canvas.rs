//! WP28 — Canvas and visual boards (specification pass S14).
//!
//! A Canvas is an Item whose scene is a set of entries on a
//! bounded plane. An entry is either a Placement — a reference
//! to another Item, backed by a structural Embedding link, whose
//! card is rendered from the Item's current state at read time,
//! never from a copy — or a native Object (a shape, a text block,
//! or a connector) owned by the Canvas itself, with no existence
//! outside it. The Canvas's sharing never widens a placed Item's
//! access: a reader who cannot open a placed Item sees only the
//! entry's position, size, and stacking — never its label, type,
//! or content (S14 rule 3, the subsystem's security centre).
//!
//! Scene changes commit through an exact-edit batch against a
//! stated scene revision (observation amendment, item 4): at
//! most 100 new entries per batch, the batch commits whole or
//! not at all, a stale revision is refused naming the revision,
//! and every operation carries a per-operation identity so a
//! retried batch never applies twice. Coordinates are bounded
//! to ±1,000,000 on each axis (amendment, item 7), and a read
//! returns at most 300 entries per call, flags truncation
//! explicitly, and reports the full count alongside (amendment,
//! item 8). History, comments, export, and presentation modes
//! are not built (the M5 brief's WP28 scope).

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult, Id};
use intendant_core_store::Store;
use serde::{Deserialize, Serialize};

/// Collection holding one scene record per Canvas, keyed by the
/// Canvas Item's identifier.
pub const CANVASES: &str = "canvases";
/// The plane bound on each axis: coordinates beyond ±1,000,000
/// are refused, naming the bound (amendment, item 7).
pub const PLANE_BOUND: i64 = 1_000_000;
/// New entries a single edit batch may create: 100 accepted,
/// 101 refused whole (amendment, item 8).
pub const MAX_NEW_PER_BATCH: usize = 100;
/// Entries returned per canvas read, with the truncation flag
/// and full count reported alongside (amendment, item 8).
pub const READ_PAGE_SIZE: usize = 300;

/// Whether a scene entry is a placed Item reference or a native
/// Canvas-owned object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryKind {
    Placement,
    Object,
}

/// The kinds of native Canvas Object the edit surface offers
/// (amendment, item 4: shapes, text, and connectors).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectKind {
    Shape,
    Text,
    Connector,
}

/// One entry in a Canvas scene. A Placement carries the placed
/// Item's reference and no copy of its data; an Object carries
/// its content as authored. A connector is an Object whose
/// endpoints are entry identifiers, stored by reference, so
/// moving an endpoint moves the connector's end with it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneEntry {
    pub id: Id,
    pub canvas_id: Id,
    pub kind: EntryKind,
    /// The placed Item (Placements only).
    pub item_id: Option<Id>,
    /// The native kind (Objects only).
    pub object_kind: Option<ObjectKind>,
    /// The object's content as authored (Objects only): text,
    /// style, and geometry payloads ride here as opaque values.
    pub content: serde_json::Value,
    /// A connector's two endpoints, by entry identifier
    /// (connectors only).
    pub endpoints: Option<(Id, Id)>,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    /// Stacking order: higher renders above lower.
    pub z: i64,
    /// The grouping this entry belongs to, if any. Grouping is
    /// a content-level field on entries, set and cleared by the
    /// batch's group operations.
    pub group: Option<String>,
    /// The entry this entry is parented under, if any
    /// (reparenting rides the same batch).
    pub parent: Option<Id>,
    /// Monotonic creation order within the Canvas; the read
    /// ordering tiebreak after stacking order.
    pub created_seq: u64,
    pub created_by: Id,
    pub created_at: i64,
}

/// The stored scene of one Canvas: its revision, its entries,
/// and the operation identities already applied to it (the
/// retry guard for the edit batch).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanvasRecord {
    /// The Canvas Item's identifier.
    pub id: Id,
    pub workspace_id: Id,
    pub owner_id: Id,
    /// Folder placement, or None for the collection root.
    pub folder_id: Option<Id>,
    /// The scene revision: starts at 0, advances by one per
    /// committed batch (and per single placement act).
    pub revision: u64,
    pub entries: Vec<SceneEntry>,
    /// Client operation identities already applied; a batch
    /// whose operations were all applied returns the current
    /// revision unchanged instead of applying twice.
    pub applied_op_ids: Vec<String>,
    pub next_entry_seq: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A Placement as returned by the single placement act: the
/// placed Item, its coordinates on the plane, its size, and its
/// stacking order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Placement {
    pub id: Id,
    pub canvas_id: Id,
    pub item_id: Id,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub z: i64,
}

/// One editor operation in an exact-edit batch. Every operation
/// carries a client operation identity (`op_id` on the wrapper);
/// the batch commits whole or not at all.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum CanvasOpKind {
    CreatePlacement {
        item_id: Id,
        x: i64,
        y: i64,
        w: i64,
        h: i64,
        #[serde(default)]
        z: Option<i64>,
    },
    CreateObject {
        kind: ObjectKind,
        #[serde(default)]
        content: serde_json::Value,
        x: i64,
        y: i64,
        w: i64,
        h: i64,
        /// Required for connectors: the two endpoint entries.
        #[serde(default)]
        endpoints: Option<(Id, Id)>,
        #[serde(default)]
        z: Option<i64>,
    },
    Move {
        entry_id: Id,
        x: i64,
        y: i64,
    },
    Resize {
        entry_id: Id,
        w: i64,
        h: i64,
    },
    Restack {
        entry_id: Id,
        z: i64,
    },
    SetContent {
        entry_id: Id,
        content: serde_json::Value,
    },
    Group {
        entry_ids: Vec<Id>,
        group: String,
    },
    Ungroup {
        group: String,
    },
    SetParent {
        entry_id: Id,
        parent: Option<Id>,
    },
    Delete {
        entry_id: Id,
    },
}

/// An operation with its client identity, as carried in a batch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanvasOp {
    /// The client's per-operation identity: a retried batch is
    /// recognised by these and never applies twice.
    pub op_id: String,
    #[serde(flatten)]
    pub kind: CanvasOpKind,
}

/// One entry as rendered for a reader. For a Placement the card
/// is the placed Item's *current* label and type when the reader
/// can open the Item; otherwise the inaccessible-reference
/// rendering — position, size, and stacking only, with no label,
/// no type, and no Item reference (S14 rule 3).
#[derive(Debug, Clone)]
pub struct CardView {
    pub entry_id: Id,
    pub entry_kind: EntryKind,
    /// The placed Item, only where the reader can open it.
    pub item_id: Option<Id>,
    pub object_kind: Option<ObjectKind>,
    /// The object's content as authored (Objects only; a
    /// Placement's content is the Item's own, never copied here).
    pub content: Option<serde_json::Value>,
    pub endpoints: Option<(Id, Id)>,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub z: i64,
    pub group: Option<String>,
    pub parent: Option<Id>,
    /// Whether the reader can open the placed Item. Always true
    /// for native Objects, which are Canvas-owned content.
    pub accessible: bool,
    /// The placed Item's current label, where accessible.
    pub label: Option<String>,
    /// The placed Item's type, where accessible.
    pub item_type: Option<String>,
}

/// A Canvas read: one page of entries ordered by stacking order
/// then creation, the scene revision, the full entry count, and
/// whether the page was truncated.
#[derive(Debug, Clone)]
pub struct CanvasRead {
    pub revision: u64,
    pub total_entries: usize,
    pub truncated: bool,
    pub entries: Vec<CardView>,
}

/// Validate one plane coordinate against the established bound.
fn check_coordinate(value: i64, axis: &str) -> DomainResult<()> {
    if !(-PLANE_BOUND..=PLANE_BOUND).contains(&value) {
        return Err(DomainError::validation(format!(
            "{axis} coordinate {value} is outside the canvas plane bound of ±{PLANE_BOUND}"
        )));
    }
    Ok(())
}

fn check_position(x: i64, y: i64) -> DomainResult<()> {
    check_coordinate(x, "x")?;
    check_coordinate(y, "y")
}

/// Remove one entry from a scene, together with every connector
/// whose endpoint it is (a connector never dangles) and any
/// parent reference to it. Removed Placements' Item identifiers
/// are collected so their backing links can be ended.
fn remove_entry_cascade(entries: &mut Vec<SceneEntry>, entry_id: Id, cleared: &mut Vec<Id>) {
    let mut queue = vec![entry_id];
    while let Some(id) = queue.pop() {
        let Some(position) = entries.iter().position(|e| e.id == id) else {
            continue;
        };
        let entry = entries.remove(position);
        if entry.kind == EntryKind::Placement {
            if let Some(item_id) = entry.item_id {
                cleared.push(item_id);
            }
        }
        for other in entries.iter_mut() {
            if other.parent == Some(id) {
                other.parent = None;
            }
        }
        let dependents: Vec<Id> = entries
            .iter()
            .filter(|e| {
                e.endpoints
                    .map(|(a, b)| a == id || b == id)
                    .unwrap_or(false)
            })
            .map(|e| e.id)
            .collect();
        queue.extend(dependents);
    }
}

impl<S: Store> Domain<S> {
    // ------------------------------------------------------ creation

    /// Create an empty Canvas at the collection root. The title
    /// is trimmed; after trimming it may be at most 200
    /// characters, and an empty (untitled) Canvas is permitted.
    pub fn create_canvas(&self, ctx: &ActorContext, title: &str) -> DomainResult<crate::Item> {
        self.create_canvas_in_folder(ctx, title, None)
    }

    /// Create an empty Canvas, optionally placed in a Folder.
    pub fn create_canvas_in_folder(
        &self,
        ctx: &ActorContext,
        title: &str,
        folder_id: Option<Id>,
    ) -> DomainResult<crate::Item> {
        let title = title.trim();
        if title.chars().count() > 200 {
            return Err(DomainError::validation(
                "canvas title exceeds 200 characters",
            ));
        }
        if let Some(folder_id) = folder_id {
            let folder: Option<crate::Folder> = self.load(coll::FOLDERS, &folder_id.to_hex())?;
            match folder {
                Some(folder) if folder.workspace_id == ctx.workspace_id => {}
                _ => {
                    return Err(DomainError::validation(
                        "placement folder is not in this workspace",
                    ))
                }
            }
        }
        let _guard = self.write_guard();
        let item = self.create_item(ctx, "Canvas", title)?;
        let now = self.now();
        let record = CanvasRecord {
            id: item.id,
            workspace_id: ctx.workspace_id,
            owner_id: ctx.user_id,
            folder_id,
            revision: 0,
            entries: Vec::new(),
            applied_op_ids: Vec::new(),
            next_entry_seq: 1,
            created_at: now,
            updated_at: now,
        };
        self.save(CANVASES, &record.id.to_hex(), &record)?;
        self.emit(
            ctx.workspace_id,
            "canvas.created",
            Some(ctx.user_id),
            serde_json::json!({ "canvas_id": item.id.to_hex() }),
        )?;
        Ok(item)
    }

    /// The stored scene record for a Canvas, if one exists.
    pub fn canvas_record(&self, canvas_id: Id) -> DomainResult<Option<CanvasRecord>> {
        self.load(CANVASES, &canvas_id.to_hex())
    }

    /// Load a Canvas the actor holds at least `min` standing on.
    /// Denial is indistinguishable from non-existence, as
    /// everywhere in the permission model.
    fn require_canvas(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        min: crate::AccessLevel,
    ) -> DomainResult<(crate::Item, CanvasRecord)> {
        let (item, _level) = self.require_level(ctx, canvas_id, min)?;
        if item.item_type != "Canvas" {
            return Err(DomainError::not_found("canvas not found"));
        }
        let record: CanvasRecord = self
            .load(CANVASES, &canvas_id.to_hex())?
            .filter(|r: &CanvasRecord| r.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("canvas not found"))?;
        Ok((item, record))
    }

    // ----------------------------------------------------- placement

    /// The placement rules shared by the single placement act and
    /// the batch's create operations: the actor must be able to
    /// open the Item (an unopenable Item is refused as not found,
    /// so placement can never probe), the Item must be live and
    /// in this Workspace, and the placement must not put the
    /// Canvas on itself or into its own containment chain.
    /// `entries` is the scene state the check runs against (the
    /// batch passes its simulated state).
    fn check_placeable(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        item_id: Id,
        entries: &[SceneEntry],
    ) -> DomainResult<crate::Item> {
        if item_id == canvas_id {
            return Err(DomainError::validation(
                "a canvas cannot be placed on itself",
            ));
        }
        let item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id || item.deleted {
            return Err(DomainError::not_found("item not found"));
        }
        if self.access_level_for(ctx.user_id, &item)?.is_none() {
            return Err(DomainError::not_found("item not found"));
        }
        if item.item_type == "Canvas" {
            // Walk the containment chain: the placed Canvas must
            // not already contain this Canvas, directly or
            // through further placed Canvases.
            let mut visited: Vec<Id> = Vec::new();
            let mut stack = vec![item_id];
            while let Some(current) = stack.pop() {
                if visited.contains(&current) {
                    continue;
                }
                visited.push(current);
                let current_entries: Vec<SceneEntry> = if current == canvas_id {
                    entries.to_vec()
                } else {
                    match self.canvas_record(current)? {
                        Some(record) => record.entries,
                        None => Vec::new(),
                    }
                };
                for entry in &current_entries {
                    if entry.kind != EntryKind::Placement {
                        continue;
                    }
                    let Some(placed) = entry.item_id else {
                        continue;
                    };
                    if placed == canvas_id {
                        return Err(DomainError::validation(
                            "placement would create a containment cycle",
                        ));
                    }
                    if let Some(placed_item) = self.item_by_id(placed)? {
                        if placed_item.item_type == "Canvas" && !placed_item.deleted {
                            stack.push(placed);
                        }
                    }
                }
            }
        }
        Ok(item)
    }

    /// Place an Item on a Canvas at a position: creates the
    /// Placement and its backing Embedding link together, under
    /// the domain write lock. Duplicate placement of one Item on
    /// one Canvas is permitted; each Placement is independent.
    /// Placement changes Canvas state only — never the placed
    /// Item.
    #[allow(clippy::too_many_arguments)]
    pub fn place_item(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        item_id: Id,
        x: i64,
        y: i64,
        w: i64,
        h: i64,
    ) -> DomainResult<Placement> {
        let _guard = self.write_guard();
        let (_item, mut record) =
            self.require_canvas(ctx, canvas_id, crate::AccessLevel::Editor)?;
        check_position(x, y)?;
        self.check_placeable(ctx, canvas_id, item_id, &record.entries)?;
        let z = record
            .entries
            .iter()
            .map(|e| e.z)
            .max()
            .map(|m| m + 1)
            .unwrap_or(0);
        let entry = SceneEntry {
            id: self.new_id(),
            canvas_id,
            kind: EntryKind::Placement,
            item_id: Some(item_id),
            object_kind: None,
            content: serde_json::Value::Null,
            endpoints: None,
            x,
            y,
            w,
            h,
            z,
            group: None,
            parent: None,
            created_seq: record.next_entry_seq,
            created_by: ctx.user_id,
            created_at: self.now(),
        };
        record.next_entry_seq += 1;
        record.entries.push(entry.clone());
        record.revision += 1;
        record.updated_at = self.now();
        self.save(CANVASES, &record.id.to_hex(), &record)?;
        self.create_structural_link_locked(
            ctx,
            crate::LinkKind::Embedding,
            crate::Endpoint::Item(canvas_id),
            crate::Endpoint::Item(item_id),
        )?;
        self.emit(
            ctx.workspace_id,
            "canvas.placement_added",
            Some(ctx.user_id),
            serde_json::json!({
                "canvas_id": canvas_id.to_hex(),
                "placement_id": entry.id.to_hex(),
                "item_id": item_id.to_hex(),
            }),
        )?;
        Ok(Placement {
            id: entry.id,
            canvas_id,
            item_id,
            x,
            y,
            w,
            h,
            z,
        })
    }

    // ---------------------------------------------------- edit batch

    /// Apply an exact-edit batch against a stated scene revision.
    ///
    /// The batch commits whole or not at all: operations are
    /// applied to a working copy of the scene and the record is
    /// saved only when every operation stands. A batch based on
    /// a revision other than the current one is refused as a
    /// conflict naming the stale revision. A batch creating more
    /// than 100 new entries is refused whole. A batch whose
    /// operation identities were all already applied — a client
    /// retry after a timeout — returns the current revision
    /// unchanged and applies nothing twice. Per-Placement
    /// resolution is last-writer-wins by construction: mutations
    /// are serialised under the write lock.
    pub fn apply_edit_batch(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        base_revision: u64,
        ops: Vec<CanvasOp>,
    ) -> DomainResult<u64> {
        let _guard = self.write_guard();
        let (_item, mut record) =
            self.require_canvas(ctx, canvas_id, crate::AccessLevel::Editor)?;
        // Idempotent retry: every operation identity already
        // stands applied, so there is nothing new to commit.
        let pending: Vec<CanvasOp> = ops
            .into_iter()
            .filter(|op| !record.applied_op_ids.contains(&op.op_id))
            .collect();
        if pending.is_empty() {
            return Ok(record.revision);
        }
        if base_revision != record.revision {
            return Err(DomainError::conflict(format!(
                "stale revision: the batch is based on revision {base_revision}, \
                 but the canvas is at revision {}",
                record.revision
            )));
        }
        let creates = pending
            .iter()
            .filter(|op| {
                matches!(
                    op.kind,
                    CanvasOpKind::CreatePlacement { .. } | CanvasOpKind::CreateObject { .. }
                )
            })
            .count();
        if creates > MAX_NEW_PER_BATCH {
            return Err(DomainError::Unprocessable(format!(
                "an edit batch may create at most {MAX_NEW_PER_BATCH} new items; \
                 this batch creates {creates}"
            )));
        }
        // Simulate the whole batch on a working copy. Any refusal
        // leaves the stored scene untouched; backing-link changes
        // are collected and committed only with the scene.
        let mut entries = record.entries.clone();
        let mut next_seq = record.next_entry_seq;
        let mut link_creates: Vec<Id> = Vec::new();
        let mut link_clears: Vec<Id> = Vec::new();
        let mut placed_events: Vec<(Id, Id)> = Vec::new();
        for op in &pending {
            self.apply_op(
                ctx,
                canvas_id,
                &mut entries,
                &mut next_seq,
                &mut link_creates,
                &mut link_clears,
                &mut placed_events,
                op,
            )?;
        }
        for item_id in &link_creates {
            self.create_structural_link_locked(
                ctx,
                crate::LinkKind::Embedding,
                crate::Endpoint::Item(canvas_id),
                crate::Endpoint::Item(*item_id),
            )?;
        }
        for item_id in &link_clears {
            self.clear_structural_link_locked(
                ctx,
                crate::LinkKind::Embedding,
                crate::Endpoint::Item(canvas_id),
                crate::Endpoint::Item(*item_id),
            )?;
        }
        record.entries = entries;
        record.next_entry_seq = next_seq;
        record.revision += 1;
        record.updated_at = self.now();
        record
            .applied_op_ids
            .extend(pending.iter().map(|op| op.op_id.clone()));
        let new_revision = record.revision;
        self.save(CANVASES, &record.id.to_hex(), &record)?;
        for (placement_id, item_id) in &placed_events {
            self.emit(
                ctx.workspace_id,
                "canvas.placement_added",
                Some(ctx.user_id),
                serde_json::json!({
                    "canvas_id": canvas_id.to_hex(),
                    "placement_id": placement_id.to_hex(),
                    "item_id": item_id.to_hex(),
                }),
            )?;
        }
        self.emit(
            ctx.workspace_id,
            "canvas.edited",
            Some(ctx.user_id),
            serde_json::json!({
                "canvas_id": canvas_id.to_hex(),
                "revision": new_revision,
                "operations": pending.len(),
            }),
        )?;
        Ok(new_revision)
    }

    /// Apply one operation to a working copy of the scene.
    #[allow(clippy::too_many_arguments)]
    fn apply_op(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        entries: &mut Vec<SceneEntry>,
        next_seq: &mut u64,
        link_creates: &mut Vec<Id>,
        link_clears: &mut Vec<Id>,
        placed_events: &mut Vec<(Id, Id)>,
        op: &CanvasOp,
    ) -> DomainResult<()> {
        let find = |entries: &Vec<SceneEntry>, entry_id: Id| -> DomainResult<usize> {
            entries
                .iter()
                .position(|e| e.id == entry_id)
                .ok_or_else(|| DomainError::not_found("canvas entry not found"))
        };
        let top_z = |entries: &Vec<SceneEntry>| {
            entries
                .iter()
                .map(|e| e.z)
                .max()
                .map(|m| m + 1)
                .unwrap_or(0)
        };
        match &op.kind {
            CanvasOpKind::CreatePlacement {
                item_id,
                x,
                y,
                w,
                h,
                z,
            } => {
                check_position(*x, *y)?;
                self.check_placeable(ctx, canvas_id, *item_id, entries)?;
                let entry = SceneEntry {
                    id: self.new_id(),
                    canvas_id,
                    kind: EntryKind::Placement,
                    item_id: Some(*item_id),
                    object_kind: None,
                    content: serde_json::Value::Null,
                    endpoints: None,
                    x: *x,
                    y: *y,
                    w: *w,
                    h: *h,
                    z: z.unwrap_or_else(|| top_z(entries)),
                    group: None,
                    parent: None,
                    created_seq: *next_seq,
                    created_by: ctx.user_id,
                    created_at: self.now(),
                };
                *next_seq += 1;
                placed_events.push((entry.id, *item_id));
                entries.push(entry);
                link_creates.push(*item_id);
                Ok(())
            }
            CanvasOpKind::CreateObject {
                kind,
                content,
                x,
                y,
                w,
                h,
                endpoints,
                z,
            } => {
                check_position(*x, *y)?;
                if *kind == ObjectKind::Connector {
                    let (a, b) = endpoints.ok_or_else(|| {
                        DomainError::validation("a connector requires two endpoints")
                    })?;
                    if a == b {
                        return Err(DomainError::validation(
                            "a connector's endpoints must be two different entries",
                        ));
                    }
                    find(entries, a)?;
                    find(entries, b)?;
                } else if endpoints.is_some() {
                    return Err(DomainError::validation(
                        "only a connector carries endpoints",
                    ));
                }
                let entry = SceneEntry {
                    id: self.new_id(),
                    canvas_id,
                    kind: EntryKind::Object,
                    item_id: None,
                    object_kind: Some(*kind),
                    content: content.clone(),
                    endpoints: *endpoints,
                    x: *x,
                    y: *y,
                    w: *w,
                    h: *h,
                    z: z.unwrap_or_else(|| top_z(entries)),
                    group: None,
                    parent: None,
                    created_seq: *next_seq,
                    created_by: ctx.user_id,
                    created_at: self.now(),
                };
                *next_seq += 1;
                entries.push(entry);
                Ok(())
            }
            CanvasOpKind::Move { entry_id, x, y } => {
                check_position(*x, *y)?;
                let at = find(entries, *entry_id)?;
                entries[at].x = *x;
                entries[at].y = *y;
                Ok(())
            }
            CanvasOpKind::Resize { entry_id, w, h } => {
                let at = find(entries, *entry_id)?;
                entries[at].w = *w;
                entries[at].h = *h;
                Ok(())
            }
            CanvasOpKind::Restack { entry_id, z } => {
                let at = find(entries, *entry_id)?;
                entries[at].z = *z;
                Ok(())
            }
            CanvasOpKind::SetContent { entry_id, content } => {
                let at = find(entries, *entry_id)?;
                if entries[at].kind != EntryKind::Object {
                    return Err(DomainError::validation(
                        "a placement has no editable content; its card renders the placed item",
                    ));
                }
                entries[at].content = content.clone();
                Ok(())
            }
            CanvasOpKind::Group { entry_ids, group } => {
                for entry_id in entry_ids {
                    let at = find(entries, *entry_id)?;
                    entries[at].group = Some(group.clone());
                }
                Ok(())
            }
            CanvasOpKind::Ungroup { group } => {
                for entry in entries.iter_mut() {
                    if entry.group.as_deref() == Some(group.as_str()) {
                        entry.group = None;
                    }
                }
                Ok(())
            }
            CanvasOpKind::SetParent { entry_id, parent } => {
                let at = find(entries, *entry_id)?;
                if let Some(parent_id) = parent {
                    if *parent_id == *entry_id {
                        return Err(DomainError::validation("an entry cannot be its own parent"));
                    }
                    find(entries, *parent_id)?;
                }
                entries[at].parent = *parent;
                Ok(())
            }
            CanvasOpKind::Delete { entry_id } => {
                find(entries, *entry_id)?;
                remove_entry_cascade(entries, *entry_id, link_clears);
                Ok(())
            }
        }
    }

    // ------------------------------------------- single-op conveniences

    /// The current scene revision of a Canvas, for building a
    /// single-operation batch on top of it.
    fn current_revision(&self, canvas_id: Id) -> DomainResult<u64> {
        self.canvas_record(canvas_id)?
            .map(|r| r.revision)
            .ok_or_else(|| DomainError::not_found("canvas not found"))
    }

    fn single_op(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        kind: CanvasOpKind,
    ) -> DomainResult<u64> {
        let base = self.current_revision(canvas_id)?;
        self.apply_edit_batch(
            ctx,
            canvas_id,
            base,
            vec![CanvasOp {
                op_id: self.new_id().to_hex(),
                kind,
            }],
        )
    }

    /// Move one entry. Rides the edit batch, so it carries the
    /// batch's whole contract.
    pub fn move_entry(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        entry_id: Id,
        x: i64,
        y: i64,
    ) -> DomainResult<u64> {
        self.single_op(ctx, canvas_id, CanvasOpKind::Move { entry_id, x, y })
    }

    /// Resize one entry, through the edit batch.
    pub fn resize_entry(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        entry_id: Id,
        w: i64,
        h: i64,
    ) -> DomainResult<u64> {
        self.single_op(ctx, canvas_id, CanvasOpKind::Resize { entry_id, w, h })
    }

    /// Restack one entry, through the edit batch.
    pub fn restack_entry(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        entry_id: Id,
        z: i64,
    ) -> DomainResult<u64> {
        self.single_op(ctx, canvas_id, CanvasOpKind::Restack { entry_id, z })
    }

    /// Remove one entry, through the edit batch: removing a
    /// Placement ends its backing link; the placed Item is
    /// untouched. Connectors referencing the entry are deleted
    /// with it.
    pub fn remove_entry(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        entry_id: Id,
    ) -> DomainResult<u64> {
        self.single_op(ctx, canvas_id, CanvasOpKind::Delete { entry_id })
    }

    // --------------------------------------------------------- reading

    /// Read a Canvas scene: one page of at most 300 entries,
    /// ordered by stacking order then creation, with the full
    /// count and an explicit truncation flag. Cards are reads,
    /// not copies: a Placement renders the placed Item's current
    /// label for a reader who can open it, and the
    /// inaccessible-reference rendering for one who cannot.
    /// Placements whose Item no longer exists are omitted and
    /// lazily removed, with their connectors.
    pub fn read_canvas(
        &self,
        ctx: &ActorContext,
        canvas_id: Id,
        offset: usize,
    ) -> DomainResult<CanvasRead> {
        let _guard = self.write_guard();
        let (_item, mut record) =
            self.require_canvas(ctx, canvas_id, crate::AccessLevel::Viewer)?;
        // Lazy cleanup: a Placement whose Item is gone leaves no
        // stale card behind.
        let mut stale: Vec<Id> = Vec::new();
        for entry in &record.entries {
            if entry.kind != EntryKind::Placement {
                continue;
            }
            let gone = match entry.item_id {
                Some(item_id) => match self.item_by_id(item_id)? {
                    Some(item) => item.deleted,
                    None => true,
                },
                None => true,
            };
            if gone {
                stale.push(entry.id);
            }
        }
        if !stale.is_empty() {
            let mut cleared: Vec<Id> = Vec::new();
            for entry_id in stale {
                remove_entry_cascade(&mut record.entries, entry_id, &mut cleared);
            }
            for item_id in cleared {
                self.clear_structural_link_locked(
                    ctx,
                    crate::LinkKind::Embedding,
                    crate::Endpoint::Item(canvas_id),
                    crate::Endpoint::Item(item_id),
                )?;
            }
            record.updated_at = self.now();
            self.save(CANVASES, &record.id.to_hex(), &record)?;
        }
        let mut ordered: Vec<&SceneEntry> = record.entries.iter().collect();
        ordered.sort_by(|a, b| a.z.cmp(&b.z).then(a.created_seq.cmp(&b.created_seq)));
        let total = ordered.len();
        let page: Vec<&SceneEntry> = ordered
            .into_iter()
            .skip(offset)
            .take(READ_PAGE_SIZE)
            .collect();
        let truncated = offset + page.len() < total;
        let mut views = Vec::with_capacity(page.len());
        for entry in page {
            views.push(self.card_view(ctx, entry)?);
        }
        Ok(CanvasRead {
            revision: record.revision,
            total_entries: total,
            truncated,
            entries: views,
        })
    }

    /// Render one entry for a reader under rule 3.
    fn card_view(&self, ctx: &ActorContext, entry: &SceneEntry) -> DomainResult<CardView> {
        let base = CardView {
            entry_id: entry.id,
            entry_kind: entry.kind,
            item_id: None,
            object_kind: entry.object_kind,
            content: None,
            endpoints: entry.endpoints,
            x: entry.x,
            y: entry.y,
            w: entry.w,
            h: entry.h,
            z: entry.z,
            group: entry.group.clone(),
            parent: entry.parent,
            accessible: true,
            label: None,
            item_type: None,
        };
        match entry.kind {
            EntryKind::Object => Ok(CardView {
                content: Some(entry.content.clone()),
                ..base
            }),
            EntryKind::Placement => {
                let Some(item_id) = entry.item_id else {
                    return Ok(CardView {
                        accessible: false,
                        ..base
                    });
                };
                let Some(item) = self.item_by_id(item_id)? else {
                    return Ok(CardView {
                        accessible: false,
                        ..base
                    });
                };
                if item.deleted {
                    return Ok(CardView {
                        accessible: false,
                        ..base
                    });
                }
                match self.access_level_for(ctx.user_id, &item)? {
                    Some(_) => Ok(CardView {
                        item_id: Some(item_id),
                        label: Some(item.title.clone()),
                        item_type: Some(item.item_type.clone()),
                        ..base
                    }),
                    None => Ok(CardView {
                        accessible: false,
                        ..base
                    }),
                }
            }
        }
    }

    // -------------------------------------------------------- deletion

    /// Delete a Canvas (Owner standing): ends every Placement's
    /// backing link and marks the Canvas Item deleted. No placed
    /// Item is deleted or altered.
    pub fn delete_canvas(&self, ctx: &ActorContext, canvas_id: Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let (_item, record) = self.require_canvas(ctx, canvas_id, crate::AccessLevel::Owner)?;
        let placed: Vec<Id> = record
            .entries
            .iter()
            .filter(|e| e.kind == EntryKind::Placement)
            .filter_map(|e| e.item_id)
            .collect();
        for item_id in placed {
            self.clear_structural_link_locked(
                ctx,
                crate::LinkKind::Embedding,
                crate::Endpoint::Item(canvas_id),
                crate::Endpoint::Item(item_id),
            )?;
        }
        self.delete_record(CANVASES, &canvas_id.to_hex())?;
        self.delete_item_locked(ctx, canvas_id)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "canvas.delete",
            "canvas",
            &canvas_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        self.emit(
            ctx.workspace_id,
            "canvas.deleted",
            Some(ctx.user_id),
            serde_json::json!({ "canvas_id": canvas_id.to_hex() }),
        )?;
        Ok(())
    }

    /// The placed-Item-deleted hook: removes every Placement of
    /// the Item on every Canvas in the Workspace, ending each
    /// Placement's backing link and deleting connectors that
    /// referenced the removed entries. Called by the deletion
    /// integration; reads also clean lazily, so a missed call
    /// never leaves a stale card visible.
    pub fn canvas_on_item_deleted(&self, workspace_id: Id, item_id: Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        // The structural-link helpers address through an actor
        // context; the hook acts on behalf of the deleted Item's
        // owner, in the Item's own Workspace.
        let owner_id = self
            .item_by_id(item_id)?
            .map(|item| item.owner_id)
            .unwrap_or(Id(0));
        let ctx = ActorContext {
            user_id: owner_id,
            workspace_id,
            membership_id: Id(0),
            role: crate::Role::Owner,
        };
        let records: Vec<CanvasRecord> = self.scan(CANVASES, "")?;
        for mut record in records {
            if record.workspace_id != workspace_id {
                continue;
            }
            let hits: Vec<Id> = record
                .entries
                .iter()
                .filter(|e| e.kind == EntryKind::Placement && e.item_id == Some(item_id))
                .map(|e| e.id)
                .collect();
            if hits.is_empty() {
                continue;
            }
            let mut cleared: Vec<Id> = Vec::new();
            for entry_id in hits {
                remove_entry_cascade(&mut record.entries, entry_id, &mut cleared);
            }
            let canvas_id = record.id;
            for placed in cleared {
                self.clear_structural_link_locked(
                    &ctx,
                    crate::LinkKind::Embedding,
                    crate::Endpoint::Item(canvas_id),
                    crate::Endpoint::Item(placed),
                )?;
            }
            record.updated_at = self.now();
            self.save(CANVASES, &record.id.to_hex(), &record)?;
            self.emit(
                workspace_id,
                "canvas.placement_removed",
                None,
                serde_json::json!({
                    "canvas_id": canvas_id.to_hex(),
                    "item_id": item_id.to_hex(),
                }),
            )?;
        }
        Ok(())
    }

    // ---------------------------------------------------------- search

    /// Find Canvases by label, for the search integration: a
    /// Canvas matches when its own title contains the label, or
    /// when a placed Item the actor can open has a title
    /// containing it (case-insensitive). The actor must be able
    /// to open the Canvas itself, and a placed Item they cannot
    /// open contributes nothing — no label leaks through search.
    pub fn find_canvases_by_item_label(
        &self,
        ctx: &ActorContext,
        label: &str,
    ) -> DomainResult<Vec<crate::Item>> {
        let needle = label.to_lowercase();
        let items = self.items_in_workspace(ctx.workspace_id)?;
        let mut out = Vec::new();
        for item in items {
            if item.item_type != "Canvas" || item.deleted {
                continue;
            }
            if self.access_level_for(ctx.user_id, &item)?.is_none() {
                continue;
            }
            if item.title.to_lowercase().contains(&needle) {
                out.push(item);
                continue;
            }
            let Some(record) = self.canvas_record(item.id)? else {
                continue;
            };
            for entry in &record.entries {
                if entry.kind != EntryKind::Placement {
                    continue;
                }
                let Some(placed_id) = entry.item_id else {
                    continue;
                };
                let Some(placed) = self.item_by_id(placed_id)? else {
                    continue;
                };
                if placed.deleted {
                    continue;
                }
                if self.access_level_for(ctx.user_id, &placed)?.is_none() {
                    continue;
                }
                if placed.title.to_lowercase().contains(&needle) {
                    out.push(item);
                    break;
                }
            }
        }
        Ok(out)
    }
}

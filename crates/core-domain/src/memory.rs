//! WP24 — Team Memory: the Workspace's derived memory (S23).
//!
//! Team Memory is a derived, queryable summary of what the
//! Workspace's Items already say. It is never authoritative
//! (rule 1): where memory and a Source disagree, the Source is
//! right, and every answer cites Sources — never Assertions.
//!
//! The security centre is rule 3: access follows Sources,
//! enforced live at query, read, and export time — never baked
//! in at Refresh. An Assertion is visible to an asker only if
//! they can open at least one of its Sources right now; an
//! invisible Assertion is not disclosed in existence, counts,
//! topics, or outlines, and revocation takes effect
//! immediately, with no Refresh in between.
//!
//! Corrections persist (rule 7): a Refresh honours a correction
//! or flags the conflict as Disputed; it never silently
//! reverts one. The conversational write path runs every write
//! through the Privacy Review, a first-class deterministic
//! component whose verdicts — pass and refuse alike — are
//! recorded.

use crate::{ActorContext, Domain, DomainError, DomainResult, Id, Role};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};

/// One topic-organised Memory Document. Assertions live in
/// their own collection; the Document is the topic container.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryDocumentRec {
    pub id: Id,
    pub workspace_id: Id,
    pub topic: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_refresh_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssertionState {
    Current,
    Superseded,
    Corrected,
    Disputed,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CorrectionKind {
    Edit,
    MarkWrong,
    Remove,
}

/// A Member's correction of an Assertion. Corrections are the
/// Member's word against derivation; Refresh must honour them
/// or dispute them, never revert them silently.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Correction {
    pub by: Id,
    pub at: i64,
    pub reason: String,
    pub kind: CorrectionKind,
    pub prior_statement: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryAssertion {
    pub id: Id,
    pub workspace_id: Id,
    pub document_id: Id,
    pub statement: String,
    /// Provenance: Items (or parts of Items) this Assertion was
    /// derived from or cites. Access follows these.
    pub sources: Vec<Id>,
    /// Set when a Member authored the Assertion directly;
    /// Member-authored Assertions are never revised by Refresh.
    pub member_authored_by: Option<Id>,
    /// The declared extractor that derived this Assertion, or
    /// None for Member-authored Assertions.
    pub derived_by: Option<String>,
    /// The derivation key the extractor produced this Assertion
    /// under — the identity a later Refresh matches against, so
    /// a correction can be recognised as standing over the same
    /// derivation.
    pub derivation_key: Option<String>,
    pub state: AssertionState,
    pub correction: Option<Correction>,
    /// The text derivation last produced for this Assertion's
    /// derivation key — the comparison point that lets a
    /// correction stand or become Disputed.
    pub derived_statement: Option<String>,
    pub derived_at: i64,
    pub updated_at: i64,
    pub refresh_seq: u64,
}

/// One Refresh's record: when, over what scope, and the
/// aggregate counts of what it added, revised, and removed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshRecord {
    pub id: Id,
    pub workspace_id: Id,
    pub started_at: i64,
    pub ended_at: i64,
    /// "Completed" | "CompletedPartially" | "Failed".
    pub state: String,
    pub failed_classes: Vec<String>,
    pub added: u32,
    pub revised: u32,
    pub removed: u32,
    pub scope_limited: bool,
}

/// A per-Item exclusion: an excluded Item produces no new
/// Assertions, and the live filter treats its existing
/// Assertions as withdrawn from the moment the exclusion is
/// set (rule 3 applied by the owner).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryExclusion {
    pub item_id: Id,
    pub workspace_id: Id,
    pub set_by: Id,
    pub at: i64,
}

/// One Privacy Review verdict, recorded either way it lands.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacyReviewRec {
    pub id: Id,
    pub workspace_id: Id,
    pub actor_id: Id,
    pub statement: String,
    /// "pass" | "refused".
    pub verdict: String,
    pub reasons: Vec<String>,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemorySettings {
    pub workspace_id: Id,
    pub paused: bool,
}

/// The Privacy Review's verdict.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacyVerdict {
    pub passed: bool,
    pub reasons: Vec<String>,
}

/// The outcome of a conversational write: the Assertion made,
/// and the warning where one applies (a sourceless
/// Member-authored Assertion is visible to every browser of
/// the Memory Document — the author is told before it stands).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssertOutcome {
    pub assertion: MemoryAssertion,
    pub warning: Option<String>,
}

/// A query answer: derived Assertions that survived the live
/// filter, each citing the Sources the asker can open.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryAnswer {
    pub answerable: bool,
    pub assertions: Vec<MemoryAnswerAssertion>,
    pub refreshed_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryAnswerAssertion {
    pub statement: String,
    pub citations: Vec<Id>,
    pub state: AssertionState,
    pub derived_at: i64,
}

/// A Memory Document as one asker sees it: only the Assertions
/// visible to them, and only Documents holding at least one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryDocumentView {
    pub id: Id,
    pub topic: String,
    pub assertions: Vec<MemoryAssertion>,
    pub last_refresh_at: Option<i64>,
}

/// A derivation candidate produced by one declared extractor.
struct Candidate {
    key: String,
    extractor: String,
    statement: String,
    sources: Vec<Id>,
    topic: String,
}

/// The declared extractor set. Derivation reads structured
/// facts only — assignments and authorship as the records
/// state them — never free text. The set is deliberately
/// small and named; more extractors are added by declaring
/// them here, never by widening what an extractor reads.
const EXTRACTOR_TASK_ASSIGNMENT: &str = "task-assignment";
const EXTRACTOR_DOCUMENT_AUTHORSHIP: &str = "document-authorship";
const SOURCE_CLASS_TASKS: &str = "tasks";
const SOURCE_CLASS_DOCUMENTS: &str = "documents";

fn tokenise(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

/// The credential-shape pattern family the Privacy Review
/// refuses on. The same declared family backs the Skill
/// save-time warning (S22); here it refuses, because a memory
/// write carrying a credential would publish it to every
/// browser the Sources allow.
fn credential_shaped(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "-----begin ",
        "private key",
        "password:",
        "passwd:",
        "api_key",
        "api-key",
        "apikey",
        "secret:",
        "bearer ",
    ]
    .iter()
    .any(|p| lower.contains(p))
}

impl<S: Store + BlobStore> Domain<S> {
    // -------------------------------------------------- helpers

    fn memory_settings(&self, workspace_id: Id) -> DomainResult<MemorySettings> {
        Ok(self
            .load(crate::coll::MEMORY_SETTINGS, &workspace_id.to_hex())?
            .unwrap_or(MemorySettings {
                workspace_id,
                paused: false,
            }))
    }

    fn display_name(&self, user_id: Id) -> String {
        match self.user_by_id(user_id) {
            Ok(Some(user)) => user.display_name,
            _ => "A member".to_string(),
        }
    }

    fn is_excluded(&self, workspace_id: Id, item_id: Id) -> DomainResult<bool> {
        Ok(self
            .load::<MemoryExclusion>(crate::coll::MEMORY_EXCLUSIONS, &item_id.to_hex())?
            .filter(|e| e.workspace_id == workspace_id)
            .is_some())
    }

    /// Can this asker open this Source right now? The live
    /// rule-3 test: an excluded Source is withdrawn; a deleted
    /// Source is not openable; a Task answers by its own view
    /// rule; any other Source answers by Item access.
    fn source_openable(&self, asker: &ActorContext, source: Id) -> DomainResult<bool> {
        if self.is_excluded(asker.workspace_id, source)? {
            return Ok(false);
        }
        if let Some(task) = self.load::<crate::tasks::Task>(crate::coll::TASKS, &source.to_hex())? {
            if task.workspace_id == asker.workspace_id {
                return Ok(task.deleted_at.is_none() && self.can_view_task(asker, &task)?);
            }
        }
        if let Some(item) = self.item_by_id(source)? {
            if item.workspace_id != asker.workspace_id || item.deleted {
                return Ok(false);
            }
            return Ok(self.access_level_for(asker.user_id, &item)?.is_some());
        }
        Ok(false)
    }

    /// The serving states: what an answer or a browse may show.
    /// A MarkWrong correction is not served; everything else a
    /// correction touches still serves its corrected text.
    fn serves(assertion: &MemoryAssertion) -> bool {
        match assertion.state {
            AssertionState::Current | AssertionState::Disputed => true,
            AssertionState::Corrected => !matches!(
                assertion.correction.as_ref().map(|c| c.kind),
                Some(CorrectionKind::MarkWrong) | Some(CorrectionKind::Remove)
            ),
            AssertionState::Superseded | AssertionState::Removed => false,
        }
    }

    /// Rule 3, live: visible iff it serves and the asker can
    /// open at least one Source — or it is a sourceless
    /// Member-authored Assertion, which the authoring surface
    /// warns is visible to every browser.
    fn assertion_visible(
        &self,
        asker: &ActorContext,
        assertion: &MemoryAssertion,
    ) -> DomainResult<bool> {
        if assertion.workspace_id != asker.workspace_id || !Self::serves(assertion) {
            return Ok(false);
        }
        if assertion.member_authored_by.is_some() && assertion.sources.is_empty() {
            return Ok(true);
        }
        for source in &assertion.sources {
            if self.source_openable(asker, *source)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn document_for_topic(&self, workspace_id: Id, topic: &str) -> DomainResult<MemoryDocumentRec> {
        let all: Vec<MemoryDocumentRec> = self.scan(crate::coll::MEMORY_DOCUMENTS, "")?;
        if let Some(doc) = all
            .into_iter()
            .find(|d| d.workspace_id == workspace_id && d.topic == topic)
        {
            return Ok(doc);
        }
        let now = self.now();
        let doc = MemoryDocumentRec {
            id: self.new_id(),
            workspace_id,
            topic: topic.to_string(),
            created_at: now,
            updated_at: now,
            last_refresh_at: None,
        };
        self.save(crate::coll::MEMORY_DOCUMENTS, &doc.id.to_hex(), &doc)?;
        Ok(doc)
    }

    // ------------------------------------------------ extractors

    fn extract_candidates(
        &self,
        workspace_id: Id,
        down_classes: &[&str],
    ) -> DomainResult<Vec<Candidate>> {
        let mut out = Vec::new();
        if !down_classes.contains(&SOURCE_CLASS_TASKS) {
            let tasks: Vec<crate::tasks::Task> = self.scan(crate::coll::TASKS, "")?;
            let projects: Vec<crate::tasks::Project> = self.scan(crate::coll::PROJECTS, "")?;
            for task in tasks {
                if task.workspace_id != workspace_id || task.deleted_at.is_some() {
                    continue;
                }
                if self.is_excluded(workspace_id, task.id)? {
                    continue;
                }
                let topic = task
                    .project_id
                    .and_then(|pid| {
                        projects
                            .iter()
                            .find(|p| p.id == pid)
                            .map(|p| p.name.clone())
                    })
                    .unwrap_or_else(|| "Tasks".to_string());
                for assignee in &task.assignees {
                    out.push(Candidate {
                        key: format!(
                            "{EXTRACTOR_TASK_ASSIGNMENT}:{}:{}",
                            task.id.to_hex(),
                            assignee.actor_id.to_hex()
                        ),
                        extractor: EXTRACTOR_TASK_ASSIGNMENT.to_string(),
                        statement: format!(
                            "{} is assigned to '{}'",
                            self.display_name(assignee.actor_id),
                            task.title
                        ),
                        sources: vec![task.id],
                        topic: topic.clone(),
                    });
                }
            }
        }
        if !down_classes.contains(&SOURCE_CLASS_DOCUMENTS) {
            let docs: Vec<crate::documents::DocumentRecord> =
                self.scan(crate::coll::DOCUMENTS, "")?;
            for doc in docs {
                if doc.workspace_id != workspace_id || doc.deleted {
                    continue;
                }
                if self.is_excluded(workspace_id, doc.id)? {
                    continue;
                }
                let name = if doc.name.is_empty() {
                    "Untitled".to_string()
                } else {
                    doc.name.clone()
                };
                out.push(Candidate {
                    key: format!("{EXTRACTOR_DOCUMENT_AUTHORSHIP}:{}", doc.id.to_hex()),
                    extractor: EXTRACTOR_DOCUMENT_AUTHORSHIP.to_string(),
                    statement: format!("{} authored '{}'", self.display_name(doc.owner_id), name),
                    sources: vec![doc.id],
                    topic: "Documents".to_string(),
                });
            }
        }
        Ok(out)
    }

    fn derivation_key(assertion: &MemoryAssertion) -> Option<&str> {
        assertion.derivation_key.as_deref()
    }

    // --------------------------------------------------- refresh

    /// Run a Refresh now. (The pass's cadence is nightly and
    /// there is no refresh-now control in the reference's
    /// interface; this operation is the build's actuation of
    /// the same Refresh, callable by any Member, recorded like
    /// any other.)
    pub fn run_refresh(&self, ctx: &ActorContext) -> DomainResult<RefreshRecord> {
        self.run_refresh_reporting(ctx, &[])
    }

    /// A Refresh where the sync layer reports whole source
    /// classes as unavailable: the Refresh completes partially,
    /// names the classes it could not read, and leaves those
    /// classes' Assertions at their prior state — it neither
    /// blocks on the failure nor reports a clean run.
    pub fn run_refresh_reporting(
        &self,
        ctx: &ActorContext,
        down_classes: &[&str],
    ) -> DomainResult<RefreshRecord> {
        let _guard = self.write_guard();
        if self.memory_settings(ctx.workspace_id)?.paused {
            return Err(DomainError::validation(
                "memory building is paused for this workspace",
            ));
        }
        let started = self.now();
        let seq = self.next_seq(&format!("memory_refresh:{}", ctx.workspace_id.to_hex()))?;
        let candidates = self.extract_candidates(ctx.workspace_id, down_classes)?;
        let candidate_keys: std::collections::HashSet<&str> =
            candidates.iter().map(|c| c.key.as_str()).collect();
        let mut assertions: Vec<MemoryAssertion> = self.scan(crate::coll::MEMORY_ASSERTIONS, "")?;
        let mut added = 0u32;
        let mut revised = 0u32;
        let mut removed = 0u32;

        for candidate in &candidates {
            let existing_idx = assertions.iter().position(|a| {
                a.workspace_id == ctx.workspace_id
                    && a.derived_by.as_deref() == Some(candidate.extractor.as_str())
                    && Self::derivation_key(a) == Some(candidate.key.as_str())
                    && matches!(
                        a.state,
                        AssertionState::Current
                            | AssertionState::Corrected
                            | AssertionState::Disputed
                    )
            });
            match existing_idx {
                None => {
                    let doc = self.document_for_topic(ctx.workspace_id, &candidate.topic)?;
                    let assertion = MemoryAssertion {
                        id: self.new_id(),
                        workspace_id: ctx.workspace_id,
                        document_id: doc.id,
                        statement: candidate.statement.clone(),
                        sources: candidate.sources.clone(),
                        member_authored_by: None,
                        derived_by: Some(candidate.extractor.clone()),
                        derivation_key: Some(candidate.key.clone()),
                        state: AssertionState::Current,
                        correction: None,
                        derived_statement: Some(candidate.statement.clone()),
                        derived_at: self.now(),
                        updated_at: self.now(),
                        refresh_seq: seq,
                    };
                    self.save(
                        crate::coll::MEMORY_ASSERTIONS,
                        &assertion.id.to_hex(),
                        &assertion,
                    )?;
                    assertions.push(assertion);
                    added += 1;
                }
                Some(idx) => {
                    let assertion = &mut assertions[idx];
                    match assertion.state {
                        AssertionState::Current => {
                            if assertion.derived_statement.as_deref()
                                == Some(candidate.statement.as_str())
                            {
                                assertion.refresh_seq = seq;
                                assertion.updated_at = self.now();
                            } else {
                                // Derivation moved: the old
                                // Assertion is Superseded and a
                                // new Current one takes its place.
                                assertion.state = AssertionState::Superseded;
                                assertion.updated_at = self.now();
                                let old = assertion.clone();
                                self.save(crate::coll::MEMORY_ASSERTIONS, &old.id.to_hex(), &old)?;
                                let doc =
                                    self.document_for_topic(ctx.workspace_id, &candidate.topic)?;
                                let fresh = MemoryAssertion {
                                    id: self.new_id(),
                                    workspace_id: ctx.workspace_id,
                                    document_id: doc.id,
                                    statement: candidate.statement.clone(),
                                    sources: candidate.sources.clone(),
                                    member_authored_by: None,
                                    derived_by: Some(candidate.extractor.clone()),
                                    derivation_key: Some(candidate.key.clone()),
                                    state: AssertionState::Current,
                                    correction: None,
                                    derived_statement: Some(candidate.statement.clone()),
                                    derived_at: self.now(),
                                    updated_at: self.now(),
                                    refresh_seq: seq,
                                };
                                self.save(
                                    crate::coll::MEMORY_ASSERTIONS,
                                    &fresh.id.to_hex(),
                                    &fresh,
                                )?;
                                assertions.push(fresh);
                                revised += 1;
                            }
                        }
                        AssertionState::Corrected | AssertionState::Disputed => {
                            // Rule 7: the correction stands
                            // while derivation agrees with what
                            // it last produced; where derivation
                            // has genuinely moved, the conflict
                            // is flagged Disputed — the corrected
                            // text is never silently reverted.
                            if assertion.derived_statement.as_deref()
                                == Some(candidate.statement.as_str())
                                || assertion.statement == candidate.statement
                            {
                                assertion.refresh_seq = seq;
                                assertion.updated_at = self.now();
                            } else {
                                let was = assertion.state;
                                assertion.state = AssertionState::Disputed;
                                assertion.derived_statement = Some(candidate.statement.clone());
                                assertion.derived_at = self.now();
                                assertion.updated_at = self.now();
                                if was != AssertionState::Disputed {
                                    self.emit(
                                        ctx.workspace_id,
                                        "memory.disputed",
                                        None,
                                        serde_json::json!({
                                            "assertion_id": assertion.id.to_hex(),
                                            "corrected_by": assertion
                                                .correction
                                                .as_ref()
                                                .map(|c| c.by.to_hex()),
                                        }),
                                    )?;
                                }
                            }
                        }
                        _ => {}
                    }
                    let current = assertions[idx].clone();
                    self.save(
                        crate::coll::MEMORY_ASSERTIONS,
                        &current.id.to_hex(),
                        &current,
                    )?;
                }
            }
        }

        // Withdrawal: derived Assertions no candidate claims any
        // more. A corrected Assertion is left standing (its
        // correction persists; the live filter hides it while
        // its Sources are unopenable) — everything else is
        // Removed at this Refresh at the latest (rule 5).
        for assertion in assertions.iter_mut() {
            if assertion.workspace_id != ctx.workspace_id
                || assertion.derived_by.is_none()
                || assertion.state != AssertionState::Current
                || assertion
                    .derivation_key
                    .as_deref()
                    .is_some_and(|k| candidate_keys.contains(k))
            {
                continue;
            }
            let class_down = match assertion.derived_by.as_deref() {
                Some(e) if e == EXTRACTOR_TASK_ASSIGNMENT => {
                    down_classes.contains(&SOURCE_CLASS_TASKS)
                }
                Some(e) if e == EXTRACTOR_DOCUMENT_AUTHORSHIP => {
                    down_classes.contains(&SOURCE_CLASS_DOCUMENTS)
                }
                _ => false,
            };
            if class_down {
                continue;
            }
            assertion.state = AssertionState::Removed;
            assertion.updated_at = self.now();
            removed += 1;
            let record = assertion.clone();
            self.save(crate::coll::MEMORY_ASSERTIONS, &record.id.to_hex(), &record)?;
        }

        // Stamp the documents this Refresh touched.
        let mut docs: Vec<MemoryDocumentRec> = self.scan(crate::coll::MEMORY_DOCUMENTS, "")?;
        for doc in docs.iter_mut() {
            if doc.workspace_id == ctx.workspace_id {
                doc.last_refresh_at = Some(self.now());
                doc.updated_at = self.now();
                self.save(crate::coll::MEMORY_DOCUMENTS, &doc.id.to_hex(), doc)?;
            }
        }

        let record = RefreshRecord {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            started_at: started,
            ended_at: self.now(),
            state: if down_classes.is_empty() {
                "Completed".to_string()
            } else {
                "CompletedPartially".to_string()
            },
            failed_classes: down_classes.iter().map(|s| s.to_string()).collect(),
            added,
            revised,
            removed,
            scope_limited: false,
        };
        self.save(crate::coll::MEMORY_REFRESHES, &record.id.to_hex(), &record)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "memory.refreshed",
            "TeamMemory",
            &ctx.workspace_id.to_hex(),
            "ok",
            None,
            Some(format!(
                "added {added}, revised {revised}, removed {removed}"
            )),
        )?;
        Ok(record)
    }

    // ----------------------------------------------------- query

    /// Answer from Team Memory: candidates are retrieved, then
    /// filtered live by rule 3, then composed from the
    /// survivors only, citing Sources. Nothing visible yields
    /// the no-answer form — indistinguishable from nothing
    /// existing.
    pub fn memory_query(&self, ctx: &ActorContext, text: &str) -> DomainResult<MemoryAnswer> {
        let terms = tokenise(text);
        let assertions: Vec<MemoryAssertion> = self.scan(crate::coll::MEMORY_ASSERTIONS, "")?;
        let docs: Vec<MemoryDocumentRec> = self.scan(crate::coll::MEMORY_DOCUMENTS, "")?;
        let refreshed_at = docs
            .iter()
            .filter(|d| d.workspace_id == ctx.workspace_id)
            .filter_map(|d| d.last_refresh_at)
            .max();
        let topic_of = |doc_id: Id| -> String {
            docs.iter()
                .find(|d| d.id == doc_id)
                .map(|d| d.topic.clone())
                .unwrap_or_default()
        };
        let mut out = Vec::new();
        for assertion in &assertions {
            if !self.assertion_visible(ctx, assertion)? {
                continue;
            }
            if !terms.is_empty() {
                let hay = format!(
                    "{} {}",
                    assertion.statement.to_lowercase(),
                    topic_of(assertion.document_id).to_lowercase()
                );
                if !terms.iter().any(|t| hay.contains(t.as_str())) {
                    continue;
                }
            }
            let mut citations = Vec::new();
            for source in &assertion.sources {
                if self.source_openable(ctx, *source)? {
                    citations.push(*source);
                }
            }
            out.push(MemoryAnswerAssertion {
                statement: assertion.statement.clone(),
                citations,
                state: assertion.state,
                derived_at: assertion.derived_at,
            });
        }
        Ok(MemoryAnswer {
            answerable: !out.is_empty(),
            assertions: out,
            refreshed_at,
        })
    }

    /// Browse Team Memory as this Member: Documents holding at
    /// least one Assertion visible to them, with counts and
    /// contents reflecting only what is visible (rule 3).
    pub fn list_memory_documents(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<Vec<MemoryDocumentView>> {
        let docs: Vec<MemoryDocumentRec> = self.scan(crate::coll::MEMORY_DOCUMENTS, "")?;
        let assertions: Vec<MemoryAssertion> = self.scan(crate::coll::MEMORY_ASSERTIONS, "")?;
        let mut out = Vec::new();
        for doc in docs
            .into_iter()
            .filter(|d| d.workspace_id == ctx.workspace_id)
        {
            let mut visible = Vec::new();
            for assertion in assertions.iter().filter(|a| a.document_id == doc.id) {
                if self.assertion_visible(ctx, assertion)? {
                    visible.push(assertion.clone());
                }
            }
            if !visible.is_empty() {
                out.push(MemoryDocumentView {
                    id: doc.id,
                    topic: doc.topic,
                    assertions: visible,
                    last_refresh_at: doc.last_refresh_at,
                });
            }
        }
        out.sort_by_key(|d| d.topic.clone());
        Ok(out)
    }

    // --------------------------------------- conversational write

    /// The Privacy Review: a deterministic component every
    /// conversational write passes through. It refuses a write
    /// carrying credential-shaped material, a write citing a
    /// Source its author cannot open (provenance the author
    /// cannot verify), and an empty write. Every verdict is
    /// recorded.
    pub fn privacy_review(
        &self,
        ctx: &ActorContext,
        statement: &str,
        source_ids: &[Id],
    ) -> DomainResult<PrivacyVerdict> {
        let mut reasons = Vec::new();
        if statement.trim().is_empty() {
            reasons.push("the statement is empty".to_string());
        }
        if credential_shaped(statement) {
            reasons.push(
                "the statement appears to contain a credential; memory never stores credentials"
                    .to_string(),
            );
        }
        for source in source_ids {
            if !self.source_openable(ctx, *source)? {
                reasons.push(
                    "a cited source cannot be opened by the author, so its provenance cannot be verified"
                        .to_string(),
                );
            }
        }
        let verdict = PrivacyVerdict {
            passed: reasons.is_empty(),
            reasons,
        };
        let record = PrivacyReviewRec {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            actor_id: ctx.user_id,
            statement: statement.to_string(),
            verdict: if verdict.passed { "pass" } else { "refused" }.to_string(),
            reasons: verdict.reasons.clone(),
            at: self.now(),
        };
        self.save(crate::coll::MEMORY_REVIEWS, &record.id.to_hex(), &record)?;
        Ok(verdict)
    }

    /// The Privacy Review's recorded verdicts. Administrators
    /// and Owners only: the log names what Members tried to
    /// write, and that is itself sensitive.
    pub fn list_privacy_reviews(&self, ctx: &ActorContext) -> DomainResult<Vec<PrivacyReviewRec>> {
        if ctx.role == Role::Member {
            return Err(DomainError::unauthorised(
                "the privacy review log belongs to administrators",
            ));
        }
        let all: Vec<PrivacyReviewRec> = self.scan(crate::coll::MEMORY_REVIEWS, "")?;
        let mut out: Vec<_> = all
            .into_iter()
            .filter(|r| r.workspace_id == ctx.workspace_id)
            .collect();
        out.sort_by_key(|r| r.at);
        Ok(out)
    }

    /// The conversational write path (the protocol's
    /// memory.assert arm, and the browse surface's add): a
    /// Member-directed update, attributed to its author, gated
    /// by the Privacy Review.
    pub fn memory_assert(
        &self,
        ctx: &ActorContext,
        statement: &str,
        source_ids: &[Id],
        topic: Option<&str>,
    ) -> DomainResult<AssertOutcome> {
        let _guard = self.write_guard();
        let verdict = self.privacy_review(ctx, statement, source_ids)?;
        if !verdict.passed {
            return Err(DomainError::validation(format!(
                "the privacy review refused this write: {}",
                verdict.reasons.join("; ")
            )));
        }
        let doc = self.document_for_topic(ctx.workspace_id, topic.unwrap_or("General"))?;
        let now = self.now();
        let assertion = MemoryAssertion {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            document_id: doc.id,
            statement: statement.trim().to_string(),
            sources: source_ids.to_vec(),
            member_authored_by: Some(ctx.user_id),
            derived_by: None,
            derivation_key: None,
            state: AssertionState::Current,
            correction: None,
            derived_statement: None,
            derived_at: now,
            updated_at: now,
            refresh_seq: 0,
        };
        self.save(
            crate::coll::MEMORY_ASSERTIONS,
            &assertion.id.to_hex(),
            &assertion,
        )?;
        let warning = if source_ids.is_empty() {
            Some(
                "this assertion cites no source, so it will be visible to everyone who can browse team memory"
                    .to_string(),
            )
        } else {
            None
        };
        Ok(AssertOutcome { assertion, warning })
    }

    /// Correct an Assertion: edit its statement, mark it wrong,
    /// or remove it. The Assertion must be visible to the
    /// corrector (an invisible Assertion is not correctable by
    /// someone who cannot see it). The correction is recorded
    /// with its author and reason, and Refresh will honour it
    /// or dispute it — never silently revert it.
    pub fn correct_assertion(
        &self,
        ctx: &ActorContext,
        assertion_id: Id,
        kind: CorrectionKind,
        new_statement: Option<&str>,
        reason: &str,
    ) -> DomainResult<MemoryAssertion> {
        let _guard = self.write_guard();
        let mut assertion = self
            .load::<MemoryAssertion>(crate::coll::MEMORY_ASSERTIONS, &assertion_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("assertion not found"))?;
        if !self.assertion_visible(ctx, &assertion)? {
            return Err(DomainError::not_found("assertion not found"));
        }
        let prior = assertion.statement.clone();
        match kind {
            CorrectionKind::Edit => {
                let text = new_statement
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        DomainError::validation("an edit correction needs the corrected statement")
                    })?;
                assertion.statement = text;
                assertion.state = AssertionState::Corrected;
            }
            CorrectionKind::MarkWrong => {
                assertion.state = AssertionState::Corrected;
            }
            CorrectionKind::Remove => {
                assertion.state = AssertionState::Removed;
            }
        }
        assertion.correction = Some(Correction {
            by: ctx.user_id,
            at: self.now(),
            reason: reason.to_string(),
            kind,
            prior_statement: prior,
        });
        assertion.updated_at = self.now();
        self.save(
            crate::coll::MEMORY_ASSERTIONS,
            &assertion.id.to_hex(),
            &assertion,
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "memory.corrected",
            "MemoryAssertion",
            &assertion.id.to_hex(),
            "ok",
            None,
            Some(format!("{kind:?}: {reason}")),
        )?;
        Ok(assertion)
    }

    // ---------------------------------------------------- export

    /// Export Team Memory as plain markdown, filtered by the
    /// exporter's access exactly as reading is, and audited.
    pub fn export_memory(&self, ctx: &ActorContext) -> DomainResult<String> {
        let views = self.list_memory_documents(ctx)?;
        let mut out = String::from("# Team Memory\n");
        for view in &views {
            out.push_str(&format!("\n## {}\n\n", view.topic));
            for assertion in &view.assertions {
                let mut refs = Vec::new();
                for source in &assertion.sources {
                    if self.source_openable(ctx, *source)? {
                        refs.push(self.source_label(*source));
                    }
                }
                out.push_str(&format!("- {}", assertion.statement));
                if !refs.is_empty() {
                    out.push_str(&format!(" (sources: {})", refs.join(", ")));
                }
                out.push('\n');
            }
        }
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "memory.exported",
            "TeamMemory",
            &ctx.workspace_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(out)
    }

    fn source_label(&self, source: Id) -> String {
        if let Ok(Some(task)) =
            self.load::<crate::tasks::Task>(crate::coll::TASKS, &source.to_hex())
        {
            return format!("task '{}'", task.title);
        }
        if let Ok(Some(doc)) =
            self.load::<crate::documents::DocumentRecord>(crate::coll::DOCUMENTS, &source.to_hex())
        {
            let name = if doc.name.is_empty() {
                "Untitled"
            } else {
                &doc.name
            };
            return format!("document '{name}'");
        }
        if let Ok(Some(item)) = self.item_by_id(source) {
            return format!("item '{}'", item.title);
        }
        "a source".to_string()
    }

    // ------------------------------------------------ administer

    /// Exclude (or un-exclude) a Source Item. The Item's owner
    /// or an administrator only. Exclusion is effective in the
    /// live filter immediately; Refresh withdraws the derived
    /// Assertions formally.
    pub fn set_memory_exclusion(
        &self,
        ctx: &ActorContext,
        item_id: Id,
        excluded: bool,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let item = self
            .item_by_id(item_id)?
            .filter(|i| i.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("item not found"))?;
        if item.owner_id != ctx.user_id && ctx.role == Role::Member {
            return Err(DomainError::unauthorised(
                "excluding a source takes its owner or an administrator",
            ));
        }
        if excluded {
            let record = MemoryExclusion {
                item_id,
                workspace_id: ctx.workspace_id,
                set_by: ctx.user_id,
                at: self.now(),
            };
            self.save(crate::coll::MEMORY_EXCLUSIONS, &item_id.to_hex(), &record)?;
        } else {
            self.delete_record(crate::coll::MEMORY_EXCLUSIONS, &item_id.to_hex())?;
        }
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            if excluded {
                "memory.source_excluded"
            } else {
                "memory.source_included"
            },
            "Item",
            &item_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    pub fn refresh_history(&self, ctx: &ActorContext) -> DomainResult<Vec<RefreshRecord>> {
        let all: Vec<RefreshRecord> = self.scan(crate::coll::MEMORY_REFRESHES, "")?;
        let mut out: Vec<_> = all
            .into_iter()
            .filter(|r| r.workspace_id == ctx.workspace_id)
            .collect();
        out.sort_by_key(|r| r.started_at);
        Ok(out)
    }

    pub fn set_memory_paused(&self, ctx: &ActorContext, paused: bool) -> DomainResult<()> {
        let _guard = self.write_guard();
        if ctx.role == Role::Member {
            return Err(DomainError::unauthorised(
                "pausing memory building is an administrator act",
            ));
        }
        let settings = MemorySettings {
            workspace_id: ctx.workspace_id,
            paused,
        };
        self.save(
            crate::coll::MEMORY_SETTINGS,
            &ctx.workspace_id.to_hex(),
            &settings,
        )?;
        Ok(())
    }

    pub fn memory_paused(&self, ctx: &ActorContext) -> DomainResult<bool> {
        Ok(self.memory_settings(ctx.workspace_id)?.paused)
    }
}

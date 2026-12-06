//! WP30 — code-review links (S19, with S20's merge gate and the
//! plan's D4/D5 decisions).
//!
//! A Code Host Connection is a declared port in the WP14 shape:
//! the host is the sole authority for request content and state,
//! and the in-tree counterpart is simulated. Mirrored Code-Change
//! References carry the host's record; there is no local edit path
//! for host-owned fields. Task Links join Tasks to references from
//! three sources — a Member, an Agent Session, or the person's own
//! Session — and nothing else creates them: an identifier
//! mentioned in prose is never a link (the pass's rule, stated
//! because the intuitive opposite is the common design).
//!
//! The normative Status automation is the producer WP10's
//! recorded-cause machinery was waiting for: it evaluates a
//! Task's linked references as a set, never moves a Task
//! backwards, never moves a Canceled Task, and never overrides a
//! Member's manual Status set after the triggering host event.
//! Merging is a host action: mergeability is re-read from the
//! host at confirmation time, and the agent-protocol path to a
//! merge runs through the S20 MergeCodeChange gate (WP20), which
//! is structural and unchanged by anything here.

use crate::tasks::TaskStatus;
use crate::{ActorContext, Domain, DomainError, DomainResult, Id, Role, Store};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

const CODE_CONNECTIONS: &str = "code_host_connections";
const CODE_REFERENCES: &str = "code_change_references";
const CODE_COMMENTS: &str = "code_review_comments";
const CODE_TASK_LINKS: &str = "code_task_links";
const CODE_SETTINGS: &str = "code_review_settings";

/// D5 defaults: mirrored requests per Connection, mirrored
/// comments per request. Operator-adjustable per Connection.
pub const DEFAULT_MAX_REFERENCES: u32 = 10_000;
pub const DEFAULT_MAX_COMMENTS_PER_REQUEST: u32 = 1_000;

// ------------------------------------------------------------------ records

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodeHostState {
    Connected,
    Disconnected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeHostConnection {
    pub id: Id,
    pub workspace_id: Id,
    pub provider_label: String,
    pub repos: Vec<String>,
    pub state: CodeHostState,
    /// Members granted read access to host content (diffs, comment
    /// bodies) through this connection. The connector is added at
    /// connect time; administrators always qualify.
    pub readers: Vec<Id>,
    pub max_references: u32,
    pub max_comments_per_request: u32,
    pub created_by: Id,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefState {
    Draft,
    Open,
    Merged,
    Closed,
}

impl RefState {
    pub fn is_terminal(&self) -> bool {
        matches!(self, RefState::Merged | RefState::Closed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefDecision {
    None,
    Approved,
    ChangesRequested,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeChangeReference {
    pub id: Id,
    pub workspace_id: Id,
    pub connection_id: Id,
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub author_label: String,
    pub author_user_id: Option<Id>,
    pub state: RefState,
    pub decision: RefDecision,
    pub source_branch: String,
    pub target_branch: String,
    /// Review activity has occurred (a submitted review, a
    /// decision, or a comment) — one of the automation's inputs.
    pub review_activity: bool,
    /// The request converted from Draft to ready at least once;
    /// the conversion is a review entry under the build rule.
    pub converted_ready: bool,
    pub host_created_at: i64,
    pub host_updated_at: i64,
    pub merged_at: Option<i64>,
    pub closed_at: Option<i64>,
    /// Host content: served only to the connection's readers.
    pub diff_text: Option<String>,
    pub requested_reviewers: Vec<Id>,
    pub events_seen: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeReviewComment {
    pub id: Id,
    pub workspace_id: Id,
    pub reference_id: Id,
    pub host_comment_id: String,
    pub author_label: String,
    pub author_user_id: Option<Id>,
    pub body: String,
    pub host_created_at: i64,
    pub mirrored_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkSource {
    Manual,
    Agent,
    Session,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeTaskLink {
    pub id: Id,
    pub workspace_id: Id,
    pub task_id: Id,
    pub reference_id: Id,
    pub source: LinkSource,
    pub created_by: Id,
    pub created_at: i64,
    pub active: bool,
    pub unlinked_by: Option<Id>,
    pub unlinked_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CodeReviewSettings {
    pub workspace_id: Id,
    pub automation_enabled: bool,
}

/// What a pasted or typed host address resolves to under the
/// connection's scope: a mirrored reference, or a plain external
/// reference that stores the address and mirrors nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddressResolution {
    Mirrored(Id),
    ExternalOnly,
}

/// The visibility line every surface may show for a reference;
/// host content rides only in `read_reference` for readers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceView {
    pub reference: CodeChangeReference,
    pub diff_text: Option<String>,
}

// ------------------------------------------------------------------ host port

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostComment {
    pub host_comment_id: String,
    pub author_label: String,
    pub author_user_id: Option<Id>,
    pub body: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostRequest {
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub author_label: String,
    pub author_user_id: Option<Id>,
    pub state: RefState,
    pub decision: RefDecision,
    pub source_branch: String,
    pub target_branch: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub merged_at: Option<i64>,
    pub closed_at: Option<i64>,
    pub diff_text: Option<String>,
    pub mergeable: bool,
    pub merge_block_reason: Option<String>,
    pub comments: Vec<HostComment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostEventKind {
    Opened,
    ConvertedToReady,
    ReviewSubmitted,
    DecisionChanged,
    CommentAdded,
    CommitsPushed,
    Merged,
    Closed,
    Reopened,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostEvent {
    pub repo: String,
    pub number: u64,
    pub kind: HostEventKind,
    pub at: i64,
    pub actor_user_id: Option<Id>,
    pub comment: Option<HostComment>,
}

/// The declared code-host contract. Implementations owe: fetch
/// is authoritative and total for one request; merge re-checks
/// nothing itself (the domain re-reads mergeability first, per
/// the pass) and returns the post-merge record.
pub trait CodeHostPort {
    fn fetch_request(&self, repo: &str, number: u64) -> Result<Option<HostRequest>, String>;
    fn merge(&self, repo: &str, number: u64, at: i64) -> Result<HostRequest, String>;
}

/// The simulated counterpart: an in-memory host whose requests
/// are seeded and mutated by tests and the shell's demo wiring.
/// Its state changes only through its own verbs — mirroring never
/// writes to it.
pub struct SimulatedCodeHost {
    requests: Mutex<HashMap<(String, u64), HostRequest>>,
}

impl SimulatedCodeHost {
    pub fn new() -> Self {
        SimulatedCodeHost {
            requests: Mutex::new(HashMap::new()),
        }
    }

    pub fn seed_request(&self, request: HostRequest) {
        self.requests
            .lock()
            .unwrap()
            .insert((request.repo.clone(), request.number), request);
    }

    pub fn mutate_request<F: FnOnce(&mut HostRequest)>(&self, repo: &str, number: u64, f: F) {
        if let Some(r) = self
            .requests
            .lock()
            .unwrap()
            .get_mut(&(repo.to_string(), number))
        {
            f(r);
        }
    }

    pub fn stored(&self, repo: &str, number: u64) -> Option<HostRequest> {
        self.requests
            .lock()
            .unwrap()
            .get(&(repo.to_string(), number))
            .cloned()
    }
}

impl Default for SimulatedCodeHost {
    fn default() -> Self {
        Self::new()
    }
}

impl CodeHostPort for SimulatedCodeHost {
    fn fetch_request(&self, repo: &str, number: u64) -> Result<Option<HostRequest>, String> {
        Ok(self.stored(repo, number))
    }

    fn merge(&self, repo: &str, number: u64, at: i64) -> Result<HostRequest, String> {
        let mut map = self.requests.lock().unwrap();
        let r = map
            .get_mut(&(repo.to_string(), number))
            .ok_or_else(|| "no such request on the host".to_string())?;
        if !r.mergeable {
            return Err(r
                .merge_block_reason
                .clone()
                .unwrap_or_else(|| "not mergeable".to_string()));
        }
        r.state = RefState::Merged;
        r.merged_at = Some(at);
        r.updated_at = at;
        Ok(r.clone())
    }
}

// ------------------------------------------------------------------ domain

impl<S: Store> Domain<S> {
    fn code_connection(&self, connection_id: Id) -> DomainResult<CodeHostConnection> {
        self.load(CODE_CONNECTIONS, &connection_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("code host connection not found"))
    }

    fn require_code_connection(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
    ) -> DomainResult<CodeHostConnection> {
        let conn = self.code_connection(connection_id)?;
        if conn.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("code host connection not found"));
        }
        Ok(conn)
    }

    fn code_reference(&self, reference_id: Id) -> DomainResult<CodeChangeReference> {
        self.load(CODE_REFERENCES, &reference_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("code-change reference not found"))
    }

    fn find_reference(
        &self,
        workspace_id: Id,
        connection_id: Id,
        repo: &str,
        number: u64,
    ) -> DomainResult<Option<CodeChangeReference>> {
        let all: Vec<CodeChangeReference> = self.scan(CODE_REFERENCES, "")?;
        Ok(all.into_iter().find(|r| {
            r.workspace_id == workspace_id
                && r.connection_id == connection_id
                && r.repo == repo
                && r.number == number
        }))
    }

    fn settings_for(&self, workspace_id: Id) -> DomainResult<CodeReviewSettings> {
        Ok(self
            .load(CODE_SETTINGS, &workspace_id.to_hex())?
            .unwrap_or(CodeReviewSettings {
                workspace_id,
                automation_enabled: true,
            }))
    }

    pub fn connect_code_host(
        &self,
        ctx: &ActorContext,
        provider_label: &str,
        repos: Vec<String>,
    ) -> DomainResult<CodeHostConnection> {
        let _guard = self.write_guard();
        let now = self.now();
        let conn = CodeHostConnection {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            provider_label: provider_label.to_string(),
            repos,
            state: CodeHostState::Connected,
            readers: vec![ctx.user_id],
            max_references: DEFAULT_MAX_REFERENCES,
            max_comments_per_request: DEFAULT_MAX_COMMENTS_PER_REQUEST,
            created_by: ctx.user_id,
            created_at: now,
        };
        self.save(CODE_CONNECTIONS, &conn.id.to_hex(), &conn)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "code_host.connect",
            "code_host_connection",
            &conn.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(conn)
    }

    pub fn code_host_connection(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
    ) -> DomainResult<CodeHostConnection> {
        self.require_code_connection(ctx, connection_id)
    }

    /// Repository scope is set by an administrator; the change is
    /// prospective — existing mirrors are not silently dropped.
    pub fn set_code_host_repos(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
        repos: Vec<String>,
    ) -> DomainResult<CodeHostConnection> {
        let _guard = self.write_guard();
        if !matches!(ctx.role, Role::Admin | Role::Owner) {
            return Err(DomainError::unauthorised(
                "repository scope is set by an administrator",
            ));
        }
        let mut conn = self.require_code_connection(ctx, connection_id)?;
        conn.repos = repos;
        self.save(CODE_CONNECTIONS, &conn.id.to_hex(), &conn)?;
        Ok(conn)
    }

    pub fn set_code_host_ceilings(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
        max_references: u32,
        max_comments_per_request: u32,
    ) -> DomainResult<CodeHostConnection> {
        let _guard = self.write_guard();
        if !matches!(ctx.role, Role::Admin | Role::Owner) {
            return Err(DomainError::unauthorised(
                "mirror ceilings are set by an administrator",
            ));
        }
        let mut conn = self.require_code_connection(ctx, connection_id)?;
        conn.max_references = max_references;
        conn.max_comments_per_request = max_comments_per_request;
        self.save(CODE_CONNECTIONS, &conn.id.to_hex(), &conn)?;
        Ok(conn)
    }

    pub fn grant_code_host_read(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
        user_id: Id,
    ) -> DomainResult<CodeHostConnection> {
        let _guard = self.write_guard();
        if !matches!(ctx.role, Role::Admin | Role::Owner)
            && ctx.user_id != self.code_connection(connection_id)?.created_by
        {
            return Err(DomainError::unauthorised(
                "host read access is granted by an administrator or the connector",
            ));
        }
        let mut conn = self.require_code_connection(ctx, connection_id)?;
        if !conn.readers.contains(&user_id) {
            conn.readers.push(user_id);
        }
        self.save(CODE_CONNECTIONS, &conn.id.to_hex(), &conn)?;
        Ok(conn)
    }

    pub fn disconnect_code_host(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
    ) -> DomainResult<CodeHostConnection> {
        let _guard = self.write_guard();
        let mut conn = self.require_code_connection(ctx, connection_id)?;
        conn.state = CodeHostState::Disconnected;
        self.save(CODE_CONNECTIONS, &conn.id.to_hex(), &conn)?;
        Ok(conn)
    }

    pub fn reconnect_code_host(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
    ) -> DomainResult<CodeHostConnection> {
        let _guard = self.write_guard();
        let mut conn = self.require_code_connection(ctx, connection_id)?;
        conn.state = CodeHostState::Connected;
        self.save(CODE_CONNECTIONS, &conn.id.to_hex(), &conn)?;
        Ok(conn)
    }

    /// Converge one mirrored reference from the host's record.
    /// The host's values replace the mirror's wholesale for
    /// host-owned fields; locally-owned fields (reviewer
    /// assignments made here, event counters) are preserved.
    fn converge_reference(
        &self,
        ctx: &ActorContext,
        conn: &CodeHostConnection,
        host: &dyn CodeHostPort,
        repo: &str,
        number: u64,
    ) -> DomainResult<CodeChangeReference> {
        let fetched = host
            .fetch_request(repo, number)
            .map_err(DomainError::validation)?
            .ok_or_else(|| DomainError::not_found("no such request on the host"))?;
        let now = self.now();
        let mut reference = match self.find_reference(ctx.workspace_id, conn.id, repo, number)? {
            Some(existing) => existing,
            None => {
                let count = self
                    .scan::<CodeChangeReference>(CODE_REFERENCES, "")?
                    .iter()
                    .filter(|r| r.connection_id == conn.id)
                    .count();
                if count as u32 >= conn.max_references {
                    return Err(DomainError::Unprocessable(format!(
                        "mirror ceiling reached: {} requests for this connection",
                        conn.max_references
                    )));
                }
                CodeChangeReference {
                    id: self.new_id(),
                    workspace_id: ctx.workspace_id,
                    connection_id: conn.id,
                    repo: repo.to_string(),
                    number,
                    title: String::new(),
                    author_label: String::new(),
                    author_user_id: None,
                    state: RefState::Open,
                    decision: RefDecision::None,
                    source_branch: String::new(),
                    target_branch: String::new(),
                    review_activity: false,
                    converted_ready: false,
                    host_created_at: 0,
                    host_updated_at: 0,
                    merged_at: None,
                    closed_at: None,
                    diff_text: None,
                    requested_reviewers: Vec::new(),
                    events_seen: 0,
                    created_at: now,
                    updated_at: now,
                }
            }
        };
        reference.title = fetched.title.clone();
        reference.author_label = fetched.author_label.clone();
        reference.author_user_id = fetched.author_user_id;
        reference.state = fetched.state;
        reference.decision = fetched.decision;
        reference.source_branch = fetched.source_branch.clone();
        reference.target_branch = fetched.target_branch.clone();
        reference.host_created_at = fetched.created_at;
        reference.host_updated_at = fetched.updated_at;
        reference.merged_at = fetched.merged_at;
        reference.closed_at = fetched.closed_at;
        reference.diff_text = fetched.diff_text.clone();
        if fetched.decision != RefDecision::None {
            reference.review_activity = true;
        }
        reference.updated_at = now;
        self.save(CODE_REFERENCES, &reference.id.to_hex(), &reference)?;
        // Mirror comments up to the per-request ceiling.
        for comment in fetched
            .comments
            .iter()
            .take(conn.max_comments_per_request as usize)
        {
            self.mirror_comment(ctx, &reference, comment)?;
        }
        Ok(reference)
    }

    fn mirror_comment(
        &self,
        ctx: &ActorContext,
        reference: &CodeChangeReference,
        comment: &HostComment,
    ) -> DomainResult<()> {
        let existing: Vec<CodeReviewComment> = self.scan(CODE_COMMENTS, "")?;
        if existing
            .iter()
            .any(|c| c.reference_id == reference.id && c.host_comment_id == comment.host_comment_id)
        {
            return Ok(());
        }
        let record = CodeReviewComment {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            reference_id: reference.id,
            host_comment_id: comment.host_comment_id.clone(),
            author_label: comment.author_label.clone(),
            author_user_id: comment.author_user_id,
            body: comment.body.clone(),
            host_created_at: comment.created_at,
            mirrored_at: self.now(),
        };
        self.save(CODE_COMMENTS, &record.id.to_hex(), &record)?;
        Ok(())
    }

    /// Mirror (or re-mirror) one request. Out-of-scope repositories
    /// are refused here; the address-resolution path is the one
    /// that degrades them to plain external references.
    pub fn mirror_request(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
        host: &dyn CodeHostPort,
        repo: &str,
        number: u64,
    ) -> DomainResult<CodeChangeReference> {
        let _guard = self.write_guard();
        let conn = self.require_code_connection(ctx, connection_id)?;
        if conn.state == CodeHostState::Disconnected {
            return Err(DomainError::validation(
                "the connection is disconnected; its mirrors are frozen",
            ));
        }
        if !conn.repos.iter().any(|r| r == repo) {
            return Err(DomainError::validation(format!(
                "repository {repo} is outside this connection's scope"
            )));
        }
        self.converge_reference(ctx, &conn, host, repo, number)
    }

    /// A pasted address resolves to a mirror when its repository
    /// is in scope, and to a plain external reference otherwise —
    /// never an error, never a partial mirror.
    pub fn resolve_address(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
        host: &dyn CodeHostPort,
        repo: &str,
        number: u64,
    ) -> DomainResult<AddressResolution> {
        let conn = self.require_code_connection(ctx, connection_id)?;
        if !conn.repos.iter().any(|r| r == repo) {
            return Ok(AddressResolution::ExternalOnly);
        }
        let reference = self.mirror_request(ctx, connection_id, host, repo, number)?;
        Ok(AddressResolution::Mirrored(reference.id))
    }

    /// The visibility line, plus host content for readers.
    pub fn read_reference(
        &self,
        ctx: &ActorContext,
        reference_id: Id,
    ) -> DomainResult<ReferenceView> {
        let reference = self.code_reference(reference_id)?;
        if reference.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("code-change reference not found"));
        }
        let conn = self.code_connection(reference.connection_id)?;
        let is_reader =
            conn.readers.contains(&ctx.user_id) || matches!(ctx.role, Role::Admin | Role::Owner);
        Ok(ReferenceView {
            diff_text: if is_reader {
                reference.diff_text.clone()
            } else {
                None
            },
            reference,
        })
    }

    pub fn list_code_comments(
        &self,
        ctx: &ActorContext,
        reference_id: Id,
    ) -> DomainResult<Vec<CodeReviewComment>> {
        let reference = self.code_reference(reference_id)?;
        if reference.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("code-change reference not found"));
        }
        let conn = self.code_connection(reference.connection_id)?;
        let is_reader =
            conn.readers.contains(&ctx.user_id) || matches!(ctx.role, Role::Admin | Role::Owner);
        if !is_reader {
            return Ok(Vec::new());
        }
        let mut all: Vec<CodeReviewComment> = self.scan(CODE_COMMENTS, "")?;
        all.retain(|c| c.reference_id == reference_id);
        all.sort_by_key(|c| c.host_created_at);
        Ok(all)
    }

    pub fn set_requested_reviewers(
        &self,
        ctx: &ActorContext,
        reference_id: Id,
        reviewers: Vec<Id>,
    ) -> DomainResult<CodeChangeReference> {
        let _guard = self.write_guard();
        let mut reference = self.code_reference(reference_id)?;
        if reference.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("code-change reference not found"));
        }
        reference.requested_reviewers = reviewers;
        reference.updated_at = self.now();
        self.save(CODE_REFERENCES, &reference.id.to_hex(), &reference)?;
        Ok(reference)
    }

    // ------------------------------------------------------------ task links

    pub fn link_task_to_reference(
        &self,
        ctx: &ActorContext,
        task_id: Id,
        reference_id: Id,
        source: LinkSource,
    ) -> DomainResult<CodeTaskLink> {
        let _guard = self.write_guard();
        // The Member must be able to open the Task; the reference
        // must live in the same workspace.
        self.get_task(ctx, task_id)?;
        let reference = self.code_reference(reference_id)?;
        if reference.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("code-change reference not found"));
        }
        let all: Vec<CodeTaskLink> = self.scan(CODE_TASK_LINKS, "")?;
        if let Some(existing) = all
            .iter()
            .find(|l| l.task_id == task_id && l.reference_id == reference_id && l.active)
        {
            return Ok(existing.clone());
        }
        let link = CodeTaskLink {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            task_id,
            reference_id,
            source,
            created_by: ctx.user_id,
            created_at: self.now(),
            active: true,
            unlinked_by: None,
            unlinked_at: None,
        };
        self.save(CODE_TASK_LINKS, &link.id.to_hex(), &link)?;
        Ok(link)
    }

    pub fn unlink_task_from_reference(
        &self,
        ctx: &ActorContext,
        task_id: Id,
        reference_id: Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut all: Vec<CodeTaskLink> = self.scan(CODE_TASK_LINKS, "")?;
        for link in all
            .iter_mut()
            .filter(|l| l.task_id == task_id && l.reference_id == reference_id && l.active)
        {
            link.active = false;
            link.unlinked_by = Some(ctx.user_id);
            link.unlinked_at = Some(self.now());
            self.save(CODE_TASK_LINKS, &link.id.to_hex(), link)?;
        }
        Ok(())
    }

    pub fn task_links(&self, task_id: Id) -> DomainResult<Vec<CodeTaskLink>> {
        let all: Vec<CodeTaskLink> = self.scan(CODE_TASK_LINKS, "")?;
        Ok(all.into_iter().filter(|l| l.task_id == task_id).collect())
    }

    fn active_references_for_task(&self, task_id: Id) -> DomainResult<Vec<CodeChangeReference>> {
        let links = self.task_links(task_id)?;
        let mut out = Vec::new();
        for link in links.iter().filter(|l| l.active) {
            out.push(self.code_reference(link.reference_id)?);
        }
        Ok(out)
    }

    // ------------------------------------------------------------ automation

    pub fn set_code_automation_enabled(
        &self,
        ctx: &ActorContext,
        enabled: bool,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        if !matches!(ctx.role, Role::Admin | Role::Owner) {
            return Err(DomainError::unauthorised(
                "the automation switch is set by an administrator",
            ));
        }
        let settings = CodeReviewSettings {
            workspace_id: ctx.workspace_id,
            automation_enabled: enabled,
        };
        self.save(CODE_SETTINGS, &ctx.workspace_id.to_hex(), &settings)?;
        Ok(())
    }

    pub fn code_automation_enabled(&self, workspace_id: Id) -> DomainResult<bool> {
        Ok(self.settings_for(workspace_id)?.automation_enabled)
    }

    /// Evaluate the normative mapping for one Task over its linked
    /// references as a set. `event_at` is the triggering host
    /// event's time, against which the manual-override rule is
    /// judged.
    fn evaluate_task_automation(
        &self,
        ctx: &ActorContext,
        task_id: Id,
        event_at: i64,
    ) -> DomainResult<()> {
        if !self.settings_for(ctx.workspace_id)?.automation_enabled {
            return Ok(());
        }
        let references = self.active_references_for_task(task_id)?;
        if references.is_empty() {
            return Ok(());
        }
        let target = if references.iter().all(|r| r.state.is_terminal())
            && references.iter().any(|r| r.state == RefState::Merged)
        {
            Some(TaskStatus::Completed)
        } else if references
            .iter()
            .any(|r| !r.state.is_terminal() && (r.review_activity || r.converted_ready))
        {
            Some(TaskStatus::InReview)
        } else if references.iter().any(|r| !r.state.is_terminal()) {
            Some(TaskStatus::InProgress)
        } else {
            None
        };
        let Some(target) = target else {
            return Ok(());
        };
        // Manual override: a Member's manual Status set at or
        // after the triggering event, landing on the current
        // Status, is never overridden by this evaluation.
        let task = self.get_task(ctx, task_id)?;
        let history = self.task_status_history(ctx, task_id)?;
        if let Some(last_human) = history
            .iter()
            .filter(|h| h.cause_class == "human")
            .max_by_key(|h| h.seq)
        {
            if last_human.at >= event_at && last_human.to == task.status {
                return Ok(());
            }
        }
        let cause_ref = references
            .first()
            .map(|r| r.id.to_hex())
            .unwrap_or_default();
        self.apply_automation_status(ctx, task_id, target, &cause_ref)?;
        Ok(())
    }

    // ------------------------------------------------------------ host events

    /// Ingest one host event: converge the mirror, mirror any
    /// comment, notify the participants through the Inbox, and run
    /// the Status automation for every linked Task. The mutation
    /// phase runs under the write guard; Inbox intake and the
    /// automation run after it is released, because both take the
    /// guard themselves on their own paths.
    pub fn ingest_host_event(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
        host: &dyn CodeHostPort,
        event: HostEvent,
    ) -> DomainResult<CodeChangeReference> {
        let (reference, recipients, target_task) = {
            let _guard = self.write_guard();
            let conn = self.require_code_connection(ctx, connection_id)?;
            if conn.state == CodeHostState::Disconnected {
                return Err(DomainError::validation(
                    "the connection is disconnected; its mirrors are frozen",
                ));
            }
            if !conn.repos.iter().any(|r| r == &event.repo) {
                return Err(DomainError::validation(format!(
                    "repository {} is outside this connection's scope",
                    event.repo
                )));
            }
            let mut reference =
                self.converge_reference(ctx, &conn, host, &event.repo, event.number)?;
            match event.kind {
                HostEventKind::ReviewSubmitted
                | HostEventKind::DecisionChanged
                | HostEventKind::CommentAdded => {
                    reference.review_activity = true;
                }
                HostEventKind::ConvertedToReady => {
                    reference.converted_ready = true;
                    reference.review_activity = true;
                }
                _ => {}
            }
            reference.events_seen += 1;
            reference.updated_at = self.now();
            self.save(CODE_REFERENCES, &reference.id.to_hex(), &reference)?;
            if let Some(comment) = &event.comment {
                self.mirror_comment(ctx, &reference, comment)?;
            }

            // Inbox intake for review activity: the author,
            // requested reviewers, and linked Tasks' assignees —
            // never the member whose action it was.
            let notifiable = matches!(
                event.kind,
                HostEventKind::ReviewSubmitted
                    | HostEventKind::DecisionChanged
                    | HostEventKind::CommentAdded
                    | HostEventKind::Merged
                    | HostEventKind::Closed
            );
            let links = self.task_links_for_reference(reference.id)?;
            let mut recipients: Vec<Id> = Vec::new();
            let mut target_task: Option<Id> = None;
            if notifiable {
                if let Some(author) = reference.author_user_id {
                    recipients.push(author);
                }
                recipients.extend(reference.requested_reviewers.iter().copied());
                for link in links.iter().filter(|l| l.active) {
                    if target_task.is_none() {
                        target_task = Some(link.task_id);
                    }
                    if let Ok(task) = self.get_task(ctx, link.task_id) {
                        for assignee in task.assignees.iter() {
                            recipients.push(assignee.actor_id);
                        }
                    }
                }
                recipients.sort_by_key(|id| id.to_hex());
                recipients.dedup();
                if let Some(actor) = event.actor_user_id {
                    recipients.retain(|r| *r != actor);
                }
            }
            (reference, recipients, target_task)
        };

        if let Some(target) = target_task {
            for member in recipients {
                let _ = self.raise_inbox_entry(
                    ctx.workspace_id,
                    member,
                    target,
                    crate::InboxReason::CodeChangeOutcome,
                    &reference.id.to_hex(),
                    reference.events_seen,
                );
            }
        }

        let links = self.task_links_for_reference(reference.id)?;
        for link in links.iter().filter(|l| l.active) {
            self.evaluate_task_automation(ctx, link.task_id, event.at)?;
        }
        Ok(reference)
    }

    fn task_links_for_reference(&self, reference_id: Id) -> DomainResult<Vec<CodeTaskLink>> {
        let all: Vec<CodeTaskLink> = self.scan(CODE_TASK_LINKS, "")?;
        Ok(all
            .into_iter()
            .filter(|l| l.reference_id == reference_id)
            .collect())
    }

    // ------------------------------------------------------------ merge

    /// Merge on the host. Mergeability is re-read at confirmation
    /// time; a host-reported block refuses with the host's reason.
    /// The mirror converges from the host's post-merge record, and
    /// the automation runs for linked Tasks.
    pub fn merge_reference(
        &self,
        ctx: &ActorContext,
        reference_id: Id,
        host: &dyn CodeHostPort,
    ) -> DomainResult<CodeChangeReference> {
        let merged = {
            let _guard = self.write_guard();
            let reference = self.code_reference(reference_id)?;
            if reference.workspace_id != ctx.workspace_id {
                return Err(DomainError::not_found("code-change reference not found"));
            }
            let conn = self.code_connection(reference.connection_id)?;
            if conn.state == CodeHostState::Disconnected {
                return Err(DomainError::validation(
                    "the connection is disconnected; its mirrors are frozen",
                ));
            }
            let fresh = host
                .fetch_request(&reference.repo, reference.number)
                .map_err(DomainError::validation)?
                .ok_or_else(|| DomainError::not_found("no such request on the host"))?;
            if !fresh.mergeable {
                return Err(DomainError::validation(format!(
                    "the host reports this request is not mergeable: {}",
                    fresh
                        .merge_block_reason
                        .clone()
                        .unwrap_or_else(|| "no reason given".to_string())
                )));
            }
            host.merge(&reference.repo, reference.number, self.now())
                .map_err(DomainError::validation)?;
            self.converge_reference(ctx, &conn, host, &reference.repo, reference.number)?
        };
        let links = self.task_links_for_reference(merged.id)?;
        for link in links.iter().filter(|l| l.active) {
            self.evaluate_task_automation(ctx, link.task_id, self.now())?;
        }
        Ok(merged)
    }

    /// Reconciliation after a reconnect (or on demand): every
    /// mirror of the connection converges from the host. Returns
    /// how many references were re-read.
    pub fn reconcile_code_host(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
        host: &dyn CodeHostPort,
    ) -> DomainResult<usize> {
        let _guard = self.write_guard();
        let conn = self.require_code_connection(ctx, connection_id)?;
        if conn.state == CodeHostState::Disconnected {
            return Err(DomainError::validation(
                "the connection is disconnected; its mirrors are frozen",
            ));
        }
        let mine: Vec<CodeChangeReference> = self
            .scan::<CodeChangeReference>(CODE_REFERENCES, "")?
            .into_iter()
            .filter(|r| r.connection_id == connection_id)
            .collect();
        let mut count = 0;
        for reference in mine {
            if host
                .fetch_request(&reference.repo, reference.number)
                .map_err(DomainError::validation)?
                .is_some()
            {
                self.converge_reference(ctx, &conn, host, &reference.repo, reference.number)?;
                count += 1;
            }
        }
        Ok(count)
    }
}

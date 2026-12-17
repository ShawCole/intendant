//! The intendant domain core: the domain model, its state
//! transitions, Actor Context derivation, and permission evaluation.
//!
//! Everything the specification assigns to the domain lives here and
//! nowhere else. The core is addressed through the persistence
//! boundary in `intendant-core-store`; it contains no transport code
//! and no storage-driver specifics.

pub mod admin;
pub mod agents;
pub mod calendar;
pub mod calls;
pub mod canvas;
pub mod codereview;
pub mod crm;
pub mod databases;
pub mod distribution;
pub mod documents;
pub mod files;
pub mod foundation;
pub mod identity;
pub mod imports;
pub mod inbox;
pub mod layout;
pub mod lifecycle;
pub mod links;
pub mod machines;
pub mod mail;
pub mod memory;
pub mod messaging;
pub mod model;
pub mod notifications;
pub mod permissions;
pub mod presence;
pub mod properties;
pub mod protocol;
pub mod richtext;
pub mod routines;
pub mod search;
pub mod shell;
pub mod skills;
pub mod syncprov;
pub mod tasks;
pub mod tz;

pub use files::CollectionView;
pub use foundation::{
    Clock, DomainError, DomainResult, Entropy, Id, SystemClock, SystemEntropy, TestClock,
    TestEntropy,
};
pub use identity::{AcceptOutcome, SessionTokens};
pub use model::*;
pub use presence::SharedPresence;
pub use properties::{OptionDecision, PropertyValueView};
pub use protocol::{
    CatalogueEntry, CredentialError, DispatchError, IssuedCredential, ProtocolCredential, Scope,
    ScopeLevel,
};
pub use search::{
    Command, CommandMenu, CommandOutcome, CommandPerson, Facet, SearchQuery, SearchResponse,
    SearchResult, SearchScope, SearchSort,
};

use intendant_core_store::{Store, WriteOp};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::sync::{Arc, Mutex};

/// Deployment-configurable limits and lifetimes. Every value here is
/// either fixed by the specification or recorded in the ledger as a
/// build choice with its default.
#[derive(Debug, Clone)]
pub struct Config {
    /// One-time sign-in code validity: three minutes, single-use.
    pub code_validity_millis: i64,
    /// Wrong-code attempts tolerated before a code is burned.
    pub code_max_attempts: u32,
    /// Code requests allowed per address per hour.
    pub code_requests_per_hour: u32,
    /// Access token stated life: exactly one hour.
    pub access_token_life_millis: i64,
    /// Refresh token life (recorded default; configurable).
    pub refresh_token_life_millis: i64,
    /// Session absolute lifetime (recorded default; configurable).
    pub session_absolute_millis: i64,
    /// Session idle timeout (recorded default; configurable).
    pub session_idle_millis: i64,
    /// Invitation expiry (recorded default; configurable).
    pub invitation_life_millis: i64,
    /// Invitations a member may create per hour.
    pub invitation_creates_per_hour: u32,
    /// Re-authentication freshness window for destructive acts.
    pub reauth_window_millis: i64,
    /// File content ceiling: 25 mebibytes by default.
    pub file_ceiling_bytes: u64,
    /// Trash retention before purge (recorded default: thirty days).
    pub trash_retention_millis: i64,
    /// Backlink / candidate page size.
    pub graph_page_size: usize,
    /// Search default page size: fifty.
    pub search_page_size: usize,
    /// Search maximum page size (recorded build choice).
    pub search_max_page_size: usize,
    /// Search clause cap: fifty distinct terms, exact.
    pub search_clause_cap: usize,
    /// Distinct names allowed across the people operators: five.
    pub search_people_name_cap: usize,
    /// Snippet length bound in characters (recorded build choice).
    pub snippet_bound: usize,
    /// Recent list retention per member (recorded build choice).
    pub recent_list_limit: usize,
    /// Inbox feed page size: fifty per batch.
    pub inbox_page_size: usize,
    /// Done-entry retention before pruning (recorded default).
    pub inbox_done_retention_millis: i64,
}

impl Default for Config {
    fn default() -> Self {
        const MIN: i64 = 60_000;
        const HOUR: i64 = 60 * MIN;
        const DAY: i64 = 24 * HOUR;
        Config {
            code_validity_millis: 3 * MIN,
            code_max_attempts: 5,
            code_requests_per_hour: 30,
            access_token_life_millis: HOUR,
            refresh_token_life_millis: 30 * DAY,
            session_absolute_millis: 30 * DAY,
            session_idle_millis: 7 * DAY,
            invitation_life_millis: 7 * DAY,
            invitation_creates_per_hour: 50,
            reauth_window_millis: 5 * MIN,
            file_ceiling_bytes: 25 * 1024 * 1024,
            trash_retention_millis: 30 * DAY,
            graph_page_size: 50,
            search_page_size: 50,
            search_max_page_size: 200,
            search_clause_cap: 50,
            search_people_name_cap: 5,
            snippet_bound: 160,
            recent_list_limit: 100,
            inbox_page_size: 50,
            inbox_done_retention_millis: 90 * DAY,
        }
    }
}

/// The actor a request runs as, re-derived on every request from the
/// session and the target workspace. Nothing about an actor is cached
/// across requests.
#[derive(Debug, Clone)]
pub struct ActorContext {
    pub user_id: Id,
    pub workspace_id: Id,
    pub membership_id: Id,
    pub role: Role,
}

/// The domain service. Mutations are serialised through one lock so
/// multi-record operations are atomic at the domain level; the store
/// adds transactional batches underneath.
pub struct Domain<S: Store> {
    pub store: S,
    pub clock: Arc<dyn Clock>,
    pub entropy: Arc<dyn Entropy>,
    pub config: Config,
    write_lock: Mutex<()>,
}

impl<S: Store> Domain<S> {
    pub fn new(store: S, clock: Arc<dyn Clock>, entropy: Arc<dyn Entropy>, config: Config) -> Self {
        Domain {
            store,
            clock,
            entropy,
            config,
            write_lock: Mutex::new(()),
        }
    }

    pub fn with_defaults(store: S) -> Self {
        Domain::new(
            store,
            Arc::new(SystemClock),
            Arc::new(SystemEntropy::new()),
            Config::default(),
        )
    }

    pub fn now(&self) -> i64 {
        self.clock.now_millis()
    }

    /// Liveness of the backing store, for the deployment's
    /// health endpoint: a probe read that touches nothing.
    pub fn health_check(&self) -> bool {
        self.store.get("health", "probe").is_ok()
    }

    pub fn new_id(&self) -> Id {
        Id::from_entropy(self.entropy.as_ref())
    }

    /// Serialise a mutation. Returns the lock guard; the caller holds
    /// it for the whole read-modify-write cycle.
    pub fn write_guard(&self) -> std::sync::MutexGuard<'_, ()> {
        self.write_lock.lock().unwrap()
    }

    // ------------------------------------------------ store helpers

    pub fn load<T: DeserializeOwned>(
        &self,
        collection: &str,
        key: &str,
    ) -> DomainResult<Option<T>> {
        match self.store.get(collection, key)? {
            Some(bytes) => {
                Ok(Some(serde_json::from_slice(&bytes).map_err(|e| {
                    DomainError::ServiceUnavailable(e.to_string())
                })?))
            }
            None => Ok(None),
        }
    }

    pub fn save<T: Serialize>(&self, collection: &str, key: &str, value: &T) -> DomainResult<()> {
        let bytes = serde_json::to_vec(value)
            .map_err(|e| DomainError::ServiceUnavailable(e.to_string()))?;
        self.store.put(collection, key, bytes)?;
        Ok(())
    }

    pub fn delete_record(&self, collection: &str, key: &str) -> DomainResult<()> {
        self.store.remove(collection, key)?;
        Ok(())
    }

    pub fn scan<T: DeserializeOwned>(
        &self,
        collection: &str,
        prefix: &str,
    ) -> DomainResult<Vec<T>> {
        let rows = self.store.scan_prefix(collection, prefix)?;
        let mut out = Vec::with_capacity(rows.len());
        for (_, bytes) in rows {
            out.push(
                serde_json::from_slice(&bytes)
                    .map_err(|e| DomainError::ServiceUnavailable(e.to_string()))?,
            );
        }
        Ok(out)
    }

    pub fn transact(&self, ops: &[WriteOp]) -> DomainResult<()> {
        self.store.transact(ops)?;
        Ok(())
    }

    pub fn put_op<T: Serialize>(collection: &str, key: String, value: &T) -> WriteOp {
        WriteOp::Put {
            collection: collection.to_string(),
            key,
            value: serde_json::to_vec(value).unwrap_or_default(),
        }
    }

    // ------------------------------------------------ sequences

    /// Next value of a named monotonic sequence (audit trail, event
    /// log). Sequences start at 1.
    pub fn next_seq(&self, name: &str) -> DomainResult<u64> {
        let key = format!("seq:{name}");
        let current: Option<u64> = self.load("counters", &key)?;
        let next = current.unwrap_or(0) + 1;
        self.save("counters", &key, &next)?;
        Ok(next)
    }

    // ------------------------------------------------ audit + events

    /// Append one entry to the append-only audit trail.
    #[allow(clippy::too_many_arguments)]
    pub fn audit(
        &self,
        workspace_id: Option<Id>,
        actor_id: Option<Id>,
        act: &str,
        object_type: &str,
        object_id: &str,
        outcome: &str,
        prior_value: Option<String>,
        new_value: Option<String>,
    ) -> DomainResult<()> {
        let seq = self.next_seq("audit")?;
        let entry = AuditEntry {
            seq,
            workspace_id,
            actor_id,
            act: act.to_string(),
            object_type: object_type.to_string(),
            object_id: object_id.to_string(),
            outcome: outcome.to_string(),
            at: self.now(),
            prior_value,
            new_value,
        };
        self.save("audit", &format!("{seq:012}"), &entry)
    }

    /// Emit a declared domain event. Subsystems feed each other only
    /// through this log.
    pub fn emit(
        &self,
        workspace_id: Id,
        kind: &str,
        actor_id: Option<Id>,
        data: serde_json::Value,
    ) -> DomainResult<u64> {
        let seq = self.next_seq("events")?;
        let event = DomainEvent {
            seq,
            workspace_id,
            kind: kind.to_string(),
            actor_id,
            at: self.now(),
            data,
        };
        self.save("events", &format!("{seq:012}"), &event)?;
        Ok(seq)
    }

    pub fn events_since(&self, after_seq: u64) -> DomainResult<Vec<DomainEvent>> {
        let all: Vec<DomainEvent> = self.scan("events", "")?;
        Ok(all.into_iter().filter(|e| e.seq > after_seq).collect())
    }
}

// Collection names, centralised so services agree on them.
pub mod coll {
    pub const USERS: &str = "users";
    pub const EMAIL_INDEX: &str = "email_index";
    pub const WORKSPACES: &str = "workspaces";
    pub const POLICIES: &str = "workspace_policies";
    pub const MEMBERSHIPS: &str = "memberships";
    pub const INVITATIONS: &str = "invitations";
    pub const SESSIONS: &str = "sessions";
    pub const ACCESS_TOKENS: &str = "access_tokens";
    pub const REFRESH_TOKENS: &str = "refresh_tokens";
    pub const SIGNIN_CODES: &str = "signin_codes";
    pub const REAUTH: &str = "reauth_grants";
    pub const GUESTS: &str = "guest_participations";
    pub const EXTERNAL_IDS: &str = "external_identities";
    pub const ITEMS: &str = "items";
    pub const GRANTS: &str = "grants";
    pub const PUBLIC_LINKS: &str = "public_links";
    pub const SPACES: &str = "spaces";
    pub const SPACE_PARTICIPANTS: &str = "space_participants";
    pub const SPACE_ITEMS: &str = "space_items";
    pub const LINKS: &str = "links";
    pub const OCCURRENCES: &str = "occurrences";
    pub const DEFINITIONS: &str = "property_definitions";
    pub const PROP_VALUES: &str = "property_values";
    pub const PROP_HISTORY: &str = "property_history";
    pub const TAGS: &str = "tags";
    pub const ITEM_TAGS: &str = "item_tags";
    pub const FILES: &str = "files";
    pub const FOLDERS: &str = "folders";
    pub const UPLOADS: &str = "upload_sessions";
    pub const INBOX: &str = "inbox_entries";
    pub const INBOX_RULES: &str = "classification_rules";
    pub const RECENT: &str = "recent_lists";
    pub const LAYOUTS: &str = "layouts";
    pub const RATE: &str = "rate_counters";
    pub const DOCUMENTS: &str = "documents";
    pub const DOC_VERSIONS: &str = "document_versions";
    pub const DOC_COMMENTS: &str = "document_comments";
    pub const TASKS: &str = "tasks";
    pub const MESSAGES: &str = "messages";
    pub const MSG_SPACES: &str = "msg_spaces";
    pub const MSG_PARTICIPANTS: &str = "msg_participants";
    pub const MSG_REACTIONS: &str = "msg_reactions";
    pub const MSG_AGENTS: &str = "msg_agents";
    pub const MSG_AGENT_SESSIONS: &str = "msg_agent_sessions";
    pub const PROJECTS: &str = "projects";
    pub const DISCUSSION: &str = "discussion_comments";
    pub const TASK_SESSIONS: &str = "task_sessions";
    pub const TASK_HISTORY: &str = "task_history";
    pub const SAVED_VIEWS: &str = "saved_views";
    pub const CUSTOMER_ACCESS: &str = "customer_access";
    pub const DB_OBJECTS: &str = "db_objects";
    pub const DB_FIELDS: &str = "db_fields";
    pub const DB_RECORDS: &str = "db_records";
    pub const DB_VIEWS: &str = "db_views";
    pub const INBOX_SETTINGS: &str = "inbox_settings";
    pub const PROVIDER_CONNECTIONS: &str = "provider_connections";
    pub const SYNC_STREAMS: &str = "sync_streams";
    pub const OUTBOUND_ACTIONS: &str = "outbound_actions";
    pub const MAIL_THREADS: &str = "mail_threads";
    pub const MAIL_MESSAGES: &str = "mail_messages";
    pub const MAIL_DRAFTS: &str = "mail_drafts";
    pub const SHARED_INBOXES: &str = "shared_inboxes";
    pub const SHARED_THREAD_STATES: &str = "shared_thread_states";
    pub const CALENDAR_EVENTS: &str = "calendar_events";
    pub const BOOKING_LINKS: &str = "booking_links";
    pub const CRM_PIPELINES: &str = "crm_pipelines";
    pub const CRM_ASSOCIATIONS: &str = "crm_associations";
    pub const CRM_ENRICHMENT: &str = "crm_enrichment";
    pub const CRM_SETUP: &str = "crm_setup";
    pub const IMPORT_PLANS: &str = "import_plans";
    pub const IMPORT_BATCHES: &str = "import_batches";
    pub const IMPORT_IDENTITY_MAP: &str = "import_identity_map";
    pub const PLAN_ASSIGNMENTS: &str = "plan_assignments";
    pub const EXPORTS: &str = "exports";
    pub const DB_QUERIES: &str = "db_queries";
    pub const PROTOCOL_CREDENTIALS: &str = "protocol_credentials";
    pub const BULK_CALLS: &str = "bulk_calls";
    pub const AGENT_PERSONAS: &str = "agent_personas";
    pub const AGENT_SESSIONS: &str = "agent_sessions";
    pub const APPROVAL_REQUESTS: &str = "approval_requests";
    pub const ROUTINES: &str = "routines";
    pub const ROUTINE_RUNS: &str = "routine_runs";
    pub const STANDING_APPROVALS: &str = "standing_approvals";
    pub const AGENT_STANDING_APPROVALS: &str = "agent_standing_approvals";
    pub const SKILLS: &str = "skills";
    pub const SKILL_ATTACHMENTS: &str = "skill_attachments";
    pub const SKILL_LOADS: &str = "skill_loads";
    pub const MEMORY_DOCUMENTS: &str = "memory_documents";
    pub const MEMORY_SETTINGS: &str = "memory_settings";
    pub const MEMORY_REFRESHES: &str = "memory_refreshes";
    pub const MEMORY_EXCLUSIONS: &str = "memory_exclusions";
    pub const AGENT_CONNECTIONS: &str = "agent_connections";
    pub const NOTIF_DEVICES: &str = "notif_devices";
    pub const NOTIF_DIGESTS: &str = "notif_digests";
    pub const MEMORY_ASSERTIONS: &str = "memory_assertions";
    pub const MEMORY_REVIEWS: &str = "memory_reviews";
    pub const MACHINES: &str = "machines";
    pub const PAIRING_CODES: &str = "pairing_codes";
    pub const LOCAL_AGENTS: &str = "local_agents";
    pub const NOTIF_PREFS: &str = "notification_preferences";
    pub const NOTIF_DELIVERIES: &str = "notification_deliveries";
    pub const NOTIF_ITEM_RULES: &str = "notification_item_rules";
}

/// Rate-limit helper: counts actions in the current hour bucket for a
/// key and reports whether one more is allowed. The limits exist and
/// are configurable; their values are recorded build choices.
impl<S: Store> Domain<S> {
    pub fn rate_check(&self, key: &str, limit: u32) -> DomainResult<bool> {
        let bucket = self.now() / 3_600_000;
        let counter_key = format!("{key}:{bucket}");
        let current: Option<u32> = self.load(coll::RATE, &counter_key)?;
        let count = current.unwrap_or(0);
        if count >= limit {
            return Ok(false);
        }
        self.save(coll::RATE, &counter_key, &(count + 1))?;
        Ok(true)
    }
}

//! WP14 — Provider sync foundations (specification pass S08).
//!
//! An External Connection binds one external account to this
//! workspace (a member's personal connection, or a
//! workspace-owned one). The record holds a credential REFERENCE
//! only; the credential itself lives in deployment secret storage
//! and never enters the domain. Each scoped external object (a
//! mailbox, a calendar) is a Sync Stream with its own checkpoint,
//! health, and retry state, so one object's failure never stalls
//! another. Mirrored data is workspace content: disconnecting
//! stops the streams and drops the credential reference, it does
//! not delete what was mirrored (ledger entry 128).
//!
//! The provider port is the only boundary: the domain defines the
//! operations and the change shapes; the server fulfils them
//! through deployment-configured adapters. Tests run against the
//! faithful in-memory provider in this module, behind the same
//! port (ledger entry 127).

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub enum ProviderKind {
    Mail,
    Calendar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../../apps/ui/src/api-types.ts",
        rename_all = "snake_case"
    )
)]
pub enum ConnectionState {
    Connected,
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../../apps/ui/src/api-types.ts",
        rename_all = "snake_case"
    )
)]
pub enum StreamState {
    Initialising,
    Live,
    Lagging,
    Error,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ProviderConnection {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    /// The owning member for a personal connection; None for a
    /// workspace-owned connection.
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub owner_user_id: Option<crate::Id>,
    pub kind: ProviderKind,
    pub provider: String,
    pub external_account: String,
    pub scope: Vec<String>,
    /// Reference into deployment secret storage. Never a
    /// credential.
    pub credential_ref: Option<String>,
    pub state: ConnectionState,
    /// True after a disconnect: mirrored content remains, marked
    /// source-disconnected, until a reconnect with the same
    /// account.
    pub source_disconnected: bool,
    /// Provider objects that failed to parse, counted and reported
    /// to the owner; they never block the rest of a sync.
    pub parse_failures: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SyncStream {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub connection_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    pub external_object_id: String,
    pub state: StreamState,
    /// Opaque provider position; only equality and the provider's
    /// own ordering mean anything here.
    pub checkpoint: String,
    pub backfill_cursor: Option<String>,
    pub backfill_complete: bool,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub last_success_at: Option<i64>,
    pub last_error: Option<String>,
    pub consecutive_errors: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub next_attempt_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboundState {
    Submitted,
    Accepted,
    Rejected,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutboundAction {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub connection_id: crate::Id,
    pub kind: String,
    pub idempotency_key: String,
    pub state: OutboundState,
    pub external_id: Option<String>,
    pub detail: Option<String>,
    pub created_by: crate::Id,
    pub created_at: i64,
    pub resolved_at: Option<i64>,
}

/// One provider-side change, in the provider-neutral shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderChange {
    pub external_object_id: String,
    pub external_id: String,
    pub version: u64,
    /// The stream checkpoint after this change is applied.
    pub checkpoint: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BackfillPage {
    pub changes: Vec<ProviderChange>,
    pub next_cursor: Option<String>,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SubmitOutcome {
    Accepted(String),
    Rejected(String),
    /// The provider's answer was lost or ambiguous: the action
    /// may or may not have happened.
    Unknown(String),
}

/// The provider port (entry 127). Implementations live outside
/// the domain; the domain never sees a network, a credential, or
/// a wire format.
pub trait ProviderPort {
    fn fetch_backfill_page(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        cursor: Option<&str>,
    ) -> Result<BackfillPage, String>;
    fn fetch_changes(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        checkpoint: &str,
    ) -> Result<Vec<ProviderChange>, String>;
    fn head_checkpoint(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
    ) -> Result<String, String>;
    fn submit(
        &self,
        connection: &ProviderConnection,
        kind: &str,
        idempotency_key: &str,
        payload: &serde_json::Value,
    ) -> SubmitOutcome;
    fn revoke(&self, connection: &ProviderConnection) -> Result<(), String>;
}

// ------------------------------------------------------------ simulated provider

#[derive(Default)]
struct SimState {
    /// (account, object) -> historical objects, newest first.
    backfill: BTreeMap<(String, String), Vec<ProviderChange>>,
    /// (account, object) -> ordered change log; a change's
    /// checkpoint is its 1-based position as a string.
    log: BTreeMap<(String, String), Vec<ProviderChange>>,
    /// Idempotency key -> recorded outcome (the provider is
    /// itself idempotent per key).
    submissions: BTreeMap<String, SubmitOutcome>,
    submit_mode: Option<String>,
    revoked: Vec<String>,
    fail_fetch: Option<String>,
    fail_object: Option<String>,
    fail_after_backfill_pages: Option<usize>,
    backfill_pages_served: usize,
}

/// A faithful in-memory provider behind the port: full history
/// for backfill, an ordered change log with checkpoints,
/// idempotent submission, and injectable failure modes. Used by
/// the acceptance tests and available to deployments as a demo
/// adapter.
#[derive(Default)]
pub struct SimulatedProvider {
    state: Mutex<SimState>,
}

impl SimulatedProvider {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seed one historical object (a message, an event) into an
    /// account's backfill history.
    pub fn seed_backfill(&self, account: &str, object_id: &str, change: ProviderChange) {
        let mut state = self.state.lock().unwrap();
        state
            .backfill
            .entry((account.to_string(), object_id.to_string()))
            .or_default()
            .push(change);
    }

    /// Append one change to an account's live change log.
    pub fn push_change(&self, account: &str, object_id: &str, mut change: ProviderChange) {
        let mut state = self.state.lock().unwrap();
        let log = state
            .log
            .entry((account.to_string(), object_id.to_string()))
            .or_default();
        change.checkpoint = (log.len() + 1).to_string();
        log.push(change);
    }

    /// Make the next submission (any key without a recorded
    /// outcome) resolve as "accepted", "rejected", or "unknown".
    pub fn set_submit_mode(&self, mode: &str) {
        self.state.lock().unwrap().submit_mode = Some(mode.to_string());
    }

    /// Make fetches fail with the given error class until cleared
    /// with an empty string.
    pub fn set_fetch_failure(&self, class: &str) {
        self.state.lock().unwrap().fail_fetch = if class.is_empty() {
            None
        } else {
            Some(class.to_string())
        };
    }

    /// Make fetches for one external object fail with the given
    /// class until cleared with an empty class.
    pub fn set_object_failure(&self, object_id: &str, class: &str) {
        let mut state = self.state.lock().unwrap();
        state.fail_object = if class.is_empty() {
            None
        } else {
            Some(object_id.to_string())
        };
        if class.is_empty() {
            state.fail_fetch = None;
        } else if state.fail_object.is_some() {
            state.fail_fetch = Some(class.to_string());
        }
    }

    /// Fail backfill page fetches after `pages` successful pages
    /// (an interruption mid-backfill), until cleared with None.
    pub fn set_backfill_page_limit(&self, pages: Option<usize>) {
        let mut state = self.state.lock().unwrap();
        state.fail_after_backfill_pages = pages;
        state.backfill_pages_served = 0;
    }

    pub fn revoked_accounts(&self) -> Vec<String> {
        self.state.lock().unwrap().revoked.clone()
    }

    pub fn submission_count(&self) -> usize {
        self.state.lock().unwrap().submissions.len()
    }
}

impl ProviderPort for SimulatedProvider {
    fn fetch_backfill_page(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        cursor: Option<&str>,
    ) -> Result<BackfillPage, String> {
        let mut state = self.state.lock().unwrap();
        if let Some(class) = &state.fail_fetch {
            if state.fail_object.is_none()
                || state.fail_object.as_deref() == Some(stream.external_object_id.as_str())
            {
                return Err(class.clone());
            }
        }
        if let Some(limit) = state.fail_after_backfill_pages {
            if state.backfill_pages_served >= limit {
                return Err("transient provider failure".to_string());
            }
        }
        state.backfill_pages_served += 1;
        let key = (
            connection.external_account.clone(),
            stream.external_object_id.clone(),
        );
        let all = state.backfill.get(&key).cloned().unwrap_or_default();
        // Newest first: the seeded order is treated as oldest
        // first, so pages walk it in reverse, two at a time.
        let total = all.len();
        let start: usize = cursor.and_then(|c| c.parse().ok()).unwrap_or(0);
        let mut page: Vec<ProviderChange> = Vec::new();
        let mut idx = start;
        while page.len() < 2 && idx < total {
            page.push(all[total - 1 - idx].clone());
            idx += 1;
        }
        let done = idx >= total;
        Ok(BackfillPage {
            changes: page,
            next_cursor: if done { None } else { Some(idx.to_string()) },
            done,
        })
    }

    fn fetch_changes(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        checkpoint: &str,
    ) -> Result<Vec<ProviderChange>, String> {
        let state = self.state.lock().unwrap();
        if let Some(class) = &state.fail_fetch {
            if state.fail_object.is_none()
                || state.fail_object.as_deref() == Some(stream.external_object_id.as_str())
            {
                return Err(class.clone());
            }
        }
        let key = (
            connection.external_account.clone(),
            stream.external_object_id.clone(),
        );
        let log = state.log.get(&key).cloned().unwrap_or_default();
        let after: usize = checkpoint.parse().unwrap_or(0);
        Ok(log.into_iter().skip(after).collect())
    }

    fn head_checkpoint(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
    ) -> Result<String, String> {
        let state = self.state.lock().unwrap();
        let key = (
            connection.external_account.clone(),
            stream.external_object_id.clone(),
        );
        Ok(state
            .log
            .get(&key)
            .map(|log| log.len().to_string())
            .unwrap_or_else(|| "0".to_string()))
    }

    fn submit(
        &self,
        _connection: &ProviderConnection,
        _kind: &str,
        idempotency_key: &str,
        _payload: &serde_json::Value,
    ) -> SubmitOutcome {
        let mut state = self.state.lock().unwrap();
        if let Some(outcome) = state.submissions.get(idempotency_key) {
            return outcome.clone();
        }
        let outcome = match state.submit_mode.as_deref() {
            Some("rejected") => SubmitOutcome::Rejected("provider refused the submission".into()),
            Some("unknown") => SubmitOutcome::Unknown("the provider's answer was lost".into()),
            _ => SubmitOutcome::Accepted(format!("ext-{}", state.submissions.len() + 1)),
        };
        state
            .submissions
            .insert(idempotency_key.to_string(), outcome.clone());
        outcome
    }

    fn revoke(&self, connection: &ProviderConnection) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .revoked
            .push(connection.external_account.clone());
        Ok(())
    }
}

// ------------------------------------------------------------ domain operations

impl<S: Store + BlobStore> Domain<S> {
    /// Build an actor context for a workspace member (system-side
    /// acts: provider event application, booking side effects).
    pub fn ctx_for_user(
        &self,
        workspace_id: crate::Id,
        user_id: crate::Id,
    ) -> DomainResult<ActorContext> {
        let membership = self
            .active_membership(workspace_id, user_id)?
            .ok_or_else(|| DomainError::not_found("no active membership for the member"))?;
        Ok(ActorContext {
            user_id,
            workspace_id,
            membership_id: membership.id,
            role: membership.role,
        })
    }

    fn audit_simple(
        &self,
        workspace_id: crate::Id,
        actor_id: Option<crate::Id>,
        act: &str,
        object_id: &str,
    ) -> DomainResult<()> {
        self.audit(
            Some(workspace_id),
            actor_id,
            act,
            "provider",
            object_id,
            "ok",
            None,
            None,
        )
    }

    pub fn provider_connection(
        &self,
        connection_id: crate::Id,
    ) -> DomainResult<Option<ProviderConnection>> {
        self.load(coll::PROVIDER_CONNECTIONS, &connection_id.to_hex())
    }

    pub fn list_provider_connections(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<Vec<ProviderConnection>> {
        let mut out: Vec<ProviderConnection> = self
            .scan::<ProviderConnection>(coll::PROVIDER_CONNECTIONS, "")?
            .into_iter()
            .filter(|c| {
                c.workspace_id == ctx.workspace_id
                    && (c.owner_user_id.is_none() || c.owner_user_id == Some(ctx.user_id))
            })
            .collect();
        out.sort_by_key(|c| c.created_at);
        Ok(out)
    }

    pub fn connection_streams(&self, connection_id: crate::Id) -> DomainResult<Vec<SyncStream>> {
        let mut out: Vec<SyncStream> = self
            .scan::<SyncStream>(coll::SYNC_STREAMS, "")?
            .into_iter()
            .filter(|s| s.connection_id == connection_id)
            .collect();
        out.sort_by(|a, b| a.external_object_id.cmp(&b.external_object_id));
        Ok(out)
    }

    pub fn sync_stream(&self, stream_id: crate::Id) -> DomainResult<Option<SyncStream>> {
        self.load(coll::SYNC_STREAMS, &stream_id.to_hex())
    }

    fn save_stream(&self, stream: &SyncStream) -> DomainResult<()> {
        self.save(coll::SYNC_STREAMS, &stream.id.to_hex(), stream)
    }

    fn save_connection(&self, connection: &ProviderConnection) -> DomainResult<()> {
        self.save(
            coll::PROVIDER_CONNECTIONS,
            &connection.id.to_hex(),
            connection,
        )
    }

    /// Who may manage a connection: its owner, or — for a
    /// workspace-owned connection — a workspace administrator.
    /// An administrator has NO standing over another member's
    /// personal connection (S08 test 13).
    fn require_connection_manage(
        &self,
        ctx: &ActorContext,
        connection: &ProviderConnection,
    ) -> DomainResult<()> {
        match connection.owner_user_id {
            Some(owner) if owner == ctx.user_id => Ok(()),
            None if matches!(ctx.role, crate::Role::Admin | crate::Role::Owner) => Ok(()),
            _ => Err(DomainError::unauthorised(
                "only the connection's owner may manage it",
            )),
        }
    }

    /// Connect an external account. `owner` is the connecting
    /// member for a personal connection, or None for a
    /// workspace-owned one. Reconnecting an existing disconnected
    /// connection with the same account resumes it; a different
    /// account is refused as an identity mismatch.
    #[allow(clippy::too_many_arguments)]
    pub fn connect_provider(
        &self,
        ctx: &ActorContext,
        owner: Option<crate::Id>,
        kind: ProviderKind,
        provider: &str,
        external_account: &str,
        scope: Vec<String>,
        credential_ref: Option<String>,
    ) -> DomainResult<ProviderConnection> {
        let _guard = self.write_guard();
        if let Some(owner_id) = owner {
            if owner_id != ctx.user_id {
                return Err(DomainError::unauthorised(
                    "a personal connection is created by its owner",
                ));
            }
        } else if !matches!(ctx.role, crate::Role::Admin | crate::Role::Owner) {
            return Err(DomainError::unauthorised(
                "a workspace connection is created by an administrator",
            ));
        }
        let existing = self
            .scan::<ProviderConnection>(coll::PROVIDER_CONNECTIONS, "")?
            .into_iter()
            .find(|c| {
                c.workspace_id == ctx.workspace_id
                    && c.kind == kind
                    && c.external_account == external_account
            });
        if let Some(connection) = existing {
            if connection.state == ConnectionState::Disconnected {
                return self.reconnect_provider_locked(
                    ctx,
                    connection.id,
                    external_account,
                    credential_ref,
                );
            }
            return Ok(connection);
        }
        let now = self.now();
        if kind == ProviderKind::Mail {
            self.check_mail_account_entitlement(ctx.workspace_id)?;
        }
        let connection = ProviderConnection {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            owner_user_id: owner,
            kind,
            provider: provider.to_string(),
            external_account: external_account.to_string(),
            scope: scope.clone(),
            credential_ref,
            state: ConnectionState::Connected,
            source_disconnected: false,
            parse_failures: 0,
            created_at: now,
            updated_at: now,
        };
        self.save_connection(&connection)?;
        for object_id in &scope {
            let stream = SyncStream {
                id: self.new_id(),
                connection_id: connection.id,
                workspace_id: ctx.workspace_id,
                external_object_id: object_id.clone(),
                state: StreamState::Initialising,
                checkpoint: "0".to_string(),
                backfill_cursor: None,
                backfill_complete: false,
                last_success_at: None,
                last_error: None,
                consecutive_errors: 0,
                next_attempt_at: now,
            };
            self.save_stream(&stream)?;
        }
        self.audit_simple(
            ctx.workspace_id,
            Some(ctx.user_id),
            "provider.connected",
            &connection.id.to_hex(),
        )?;
        Ok(connection)
    }

    /// Widen a connection's scope: new objects begin Initialising
    /// without disturbing the streams already live (test 10).
    pub fn widen_connection_scope(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        additional_objects: Vec<String>,
    ) -> DomainResult<ProviderConnection> {
        let _guard = self.write_guard();
        let mut connection = self
            .provider_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("connection not found"))?;
        self.require_connection_manage(ctx, &connection)?;
        let now = self.now();
        for object_id in additional_objects {
            if connection.scope.contains(&object_id) {
                continue;
            }
            connection.scope.push(object_id.clone());
            let stream = SyncStream {
                id: self.new_id(),
                connection_id: connection.id,
                workspace_id: connection.workspace_id,
                external_object_id: object_id,
                state: StreamState::Initialising,
                checkpoint: "0".to_string(),
                backfill_cursor: None,
                backfill_complete: false,
                last_success_at: None,
                last_error: None,
                consecutive_errors: 0,
                next_attempt_at: now,
            };
            self.save_stream(&stream)?;
        }
        connection.updated_at = now;
        self.save_connection(&connection)?;
        Ok(connection)
    }

    /// Disconnect: streams stop, the credential reference is
    /// dropped, mirrored content stays as workspace content marked
    /// source-disconnected (entry 128). Disconnect is not delete.
    pub fn disconnect_provider(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        port: Option<&dyn ProviderPort>,
    ) -> DomainResult<ProviderConnection> {
        let _guard = self.write_guard();
        let mut connection = self
            .provider_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("connection not found"))?;
        self.require_connection_manage(ctx, &connection)?;
        if let Some(port) = port {
            let _ = port.revoke(&connection);
        }
        connection.state = ConnectionState::Disconnected;
        connection.credential_ref = None;
        connection.source_disconnected = true;
        connection.updated_at = self.now();
        self.save_connection(&connection)?;
        for mut stream in self.connection_streams(connection_id)? {
            stream.state = StreamState::Stopped;
            self.save_stream(&stream)?;
        }
        self.audit_simple(
            ctx.workspace_id,
            Some(ctx.user_id),
            "provider.disconnected",
            &connection.id.to_hex(),
        )?;
        Ok(connection)
    }

    pub fn reconnect_provider(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        external_account: &str,
        credential_ref: Option<String>,
    ) -> DomainResult<ProviderConnection> {
        let _guard = self.write_guard();
        self.reconnect_provider_locked(ctx, connection_id, external_account, credential_ref)
    }

    fn reconnect_provider_locked(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        external_account: &str,
        credential_ref: Option<String>,
    ) -> DomainResult<ProviderConnection> {
        let mut connection = self
            .provider_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("connection not found"))?;
        self.require_connection_manage(ctx, &connection)?;
        if connection.external_account != external_account {
            return Err(DomainError::validation(
                "identity mismatch: the reconnected account differs from the mirrored data's account; mirrored data is untouched",
            ));
        }
        connection.state = ConnectionState::Connected;
        connection.credential_ref = credential_ref;
        connection.source_disconnected = false;
        connection.updated_at = self.now();
        self.save_connection(&connection)?;
        for mut stream in self.connection_streams(connection_id)? {
            stream.state = if stream.backfill_complete {
                StreamState::Live
            } else {
                StreamState::Initialising
            };
            stream.consecutive_errors = 0;
            stream.last_error = None;
            self.save_stream(&stream)?;
        }
        Ok(connection)
    }

    /// Apply one provider change to its mirror. Dispatch is by
    /// connection kind; the mail and calendar subsystems own the
    /// per-kind application. Defined here so backfill, live sync,
    /// and provider events share one path.
    pub fn apply_provider_change(
        &self,
        connection: &ProviderConnection,
        change: &ProviderChange,
    ) -> DomainResult<()> {
        let owner = connection
            .owner_user_id
            .ok_or_else(|| DomainError::validation("a personal connection is required"))?;
        let ctx = self.ctx_for_user(connection.workspace_id, owner)?;
        match connection.kind {
            ProviderKind::Mail => self.ingest_mail_change(&ctx, connection, change),
            ProviderKind::Calendar => self.ingest_calendar_change(&ctx, connection, change),
        }
    }

    fn note_stream_error(&self, stream: &mut SyncStream, class: &str) -> DomainResult<()> {
        stream.consecutive_errors += 1;
        stream.last_error = Some(class.to_string());
        stream.state = if class.contains("limit") || stream.consecutive_errors < 3 {
            StreamState::Lagging
        } else {
            StreamState::Error
        };
        let backoff = (1_000i64 << stream.consecutive_errors.min(6)).min(60_000);
        stream.next_attempt_at = self.now() + backoff;
        self.save_stream(stream)
    }

    fn note_stream_success(&self, stream: &mut SyncStream) -> DomainResult<()> {
        stream.consecutive_errors = 0;
        stream.last_error = None;
        stream.last_success_at = Some(self.now());
        if stream.backfill_complete {
            stream.state = StreamState::Live;
        }
        self.save_stream(stream)
    }

    /// Run one stream's backfill to the provider's current head:
    /// pages are applied newest first, each page's application is
    /// idempotent, and an interruption resumes from the saved
    /// cursor. Returns the stream's final state.
    pub fn run_backfill(
        &self,
        ctx: &ActorContext,
        stream_id: crate::Id,
        port: &dyn ProviderPort,
    ) -> DomainResult<SyncStream> {
        // No write guard is held across provider application:
        // application enters the mail/calendar subsystems' own
        // guarded leaf operations (the codebase convention).
        let mut stream = self
            .sync_stream(stream_id)?
            .ok_or_else(|| DomainError::not_found("sync stream not found"))?;
        let connection = self
            .provider_connection(stream.connection_id)?
            .ok_or_else(|| DomainError::not_found("connection not found"))?;
        self.require_connection_manage(ctx, &connection)?;
        if connection.state != ConnectionState::Connected {
            return Err(DomainError::ServiceUnavailable(
                "the connection is disconnected".into(),
            ));
        }
        for _ in 0..100_000 {
            if stream.backfill_complete {
                break;
            }
            let page = match port.fetch_backfill_page(
                &connection,
                &stream,
                stream.backfill_cursor.as_deref(),
            ) {
                Ok(page) => page,
                Err(class) => {
                    self.note_stream_error(&mut stream, &class)?;
                    return Ok(stream);
                }
            };
            for change in &page.changes {
                self.apply_provider_change(&connection, change)?;
            }
            stream.backfill_cursor = page.next_cursor.clone();
            if page.done {
                stream.backfill_complete = true;
                stream.checkpoint = port
                    .head_checkpoint(&connection, &stream)
                    .unwrap_or_else(|_| stream.checkpoint.clone());
            }
            self.note_stream_success(&mut stream)?;
            if page.done {
                break;
            }
        }
        Ok(stream)
    }

    /// Apply the changes after the stream's checkpoint, in
    /// provider order; re-delivery is harmless because application
    /// is idempotent per external identity.
    pub fn sync_stream_once(
        &self,
        ctx: &ActorContext,
        stream_id: crate::Id,
        port: &dyn ProviderPort,
    ) -> DomainResult<SyncStream> {
        // No write guard is held across provider application:
        // application enters the mail/calendar subsystems' own
        // guarded leaf operations (the codebase convention).
        let mut stream = self
            .sync_stream(stream_id)?
            .ok_or_else(|| DomainError::not_found("sync stream not found"))?;
        let connection = self
            .provider_connection(stream.connection_id)?
            .ok_or_else(|| DomainError::not_found("connection not found"))?;
        self.require_connection_manage(ctx, &connection)?;
        if connection.state != ConnectionState::Connected {
            return Err(DomainError::ServiceUnavailable(
                "the connection is disconnected".into(),
            ));
        }
        let changes = match port.fetch_changes(&connection, &stream, &stream.checkpoint.clone()) {
            Ok(changes) => changes,
            Err(class) => {
                self.note_stream_error(&mut stream, &class)?;
                return Ok(stream);
            }
        };
        for change in &changes {
            self.apply_provider_change(&connection, change)?;
            stream.checkpoint = change.checkpoint.clone();
        }
        self.note_stream_success(&mut stream)?;
        Ok(stream)
    }

    /// The scheduling decision: due streams in the order they
    /// should run — earliest due first, ties broken by identifier
    /// so the rotation is deterministic and no stream starves
    /// behind another's retries (test 18 at the decision level).
    pub fn due_streams(&self, workspace_id: crate::Id, now: i64) -> DomainResult<Vec<SyncStream>> {
        let mut out: Vec<SyncStream> = self
            .scan::<SyncStream>(coll::SYNC_STREAMS, "")?
            .into_iter()
            .filter(|s| {
                s.workspace_id == workspace_id
                    && s.state != StreamState::Stopped
                    && s.next_attempt_at <= now
            })
            .collect();
        out.sort_by(|a, b| {
            a.next_attempt_at
                .cmp(&b.next_attempt_at)
                .then_with(|| a.id.to_hex().cmp(&b.id.to_hex()))
        });
        Ok(out)
    }

    /// A provider-pushed event. Unauthenticated events are
    /// discarded and the discard is logged; they never mutate the
    /// mirror (test 14).
    pub fn ingest_provider_event(
        &self,
        connection_id: crate::Id,
        authenticated: bool,
        change: &ProviderChange,
    ) -> DomainResult<bool> {
        // No write guard is held across provider application:
        // application enters the mail/calendar subsystems' own
        // guarded leaf operations (the codebase convention).
        let connection = self
            .provider_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("connection not found"))?;
        if !authenticated {
            self.audit_simple(
                connection.workspace_id,
                None,
                "provider.event_discarded",
                &connection.id.to_hex(),
            )?;
            return Ok(false);
        }
        if connection.state != ConnectionState::Connected {
            return Ok(false);
        }
        self.apply_provider_change(&connection, change)?;
        Ok(true)
    }

    /// Submit an outbound action through the submission ledger
    /// (entry 127): a repeat with the same idempotency key returns
    /// the recorded outcome and never reaches the provider twice;
    /// an unresolved outcome blocks re-submission outright.
    pub fn submit_outbound(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        kind: &str,
        idempotency_key: &str,
        payload: &serde_json::Value,
        port: &dyn ProviderPort,
    ) -> DomainResult<OutboundAction> {
        let _guard = self.write_guard();
        let connection = self
            .provider_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("connection not found"))?;
        self.require_connection_manage(ctx, &connection)?;
        let existing = self
            .scan::<OutboundAction>(coll::OUTBOUND_ACTIONS, "")?
            .into_iter()
            .find(|a| a.connection_id == connection_id && a.idempotency_key == idempotency_key);
        if let Some(action) = existing {
            return match action.state {
                OutboundState::Accepted | OutboundState::Rejected => Ok(action),
                OutboundState::Unknown | OutboundState::Submitted => Err(DomainError::conflict(
                    "the previous submission's outcome is unresolved; reconcile it before re-submitting",
                )),
            };
        }
        let now = self.now();
        let mut action = OutboundAction {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            connection_id,
            kind: kind.to_string(),
            idempotency_key: idempotency_key.to_string(),
            state: OutboundState::Submitted,
            external_id: None,
            detail: None,
            created_by: ctx.user_id,
            created_at: now,
            resolved_at: None,
        };
        self.save(coll::OUTBOUND_ACTIONS, &action.id.to_hex(), &action)?;
        match port.submit(&connection, kind, idempotency_key, payload) {
            SubmitOutcome::Accepted(external_id) => {
                action.state = OutboundState::Accepted;
                action.external_id = Some(external_id);
            }
            SubmitOutcome::Rejected(reason) => {
                action.state = OutboundState::Rejected;
                action.detail = Some(reason);
            }
            SubmitOutcome::Unknown(reason) => {
                action.state = OutboundState::Unknown;
                action.detail = Some(reason);
            }
        }
        action.resolved_at = Some(self.now());
        self.save(coll::OUTBOUND_ACTIONS, &action.id.to_hex(), &action)?;
        Ok(action)
    }

    pub fn outbound_action(
        &self,
        connection_id: crate::Id,
        idempotency_key: &str,
    ) -> DomainResult<Option<OutboundAction>> {
        Ok(self
            .scan::<OutboundAction>(coll::OUTBOUND_ACTIONS, "")?
            .into_iter()
            .find(|a| a.connection_id == connection_id && a.idempotency_key == idempotency_key))
    }

    /// Record a parse failure against a connection (the owner sees
    /// the count; sync continues past the failed object).
    pub fn note_parse_failure(&self, connection_id: crate::Id) -> DomainResult<u32> {
        let _guard = self.write_guard();
        let mut connection = self
            .provider_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("connection not found"))?;
        connection.parse_failures += 1;
        connection.updated_at = self.now();
        let count = connection.parse_failures;
        self.save_connection(&connection)?;
        Ok(count)
    }
}

//! WP20 — the public agent protocol made real (S09): protocol
//! credentials with Option C scopes, the generated Tool Catalogue,
//! and the dispatcher that executes protocol calls through the same
//! domain operations the interface uses.
//!
//! The M1 holder-access reading is superseded here by the plan's
//! scopes decision (Option C): a credential carries a per-surface
//! scope chosen at issue, the consent summary shown at issue is the
//! stored scope, and a call outside the scope is refused naming the
//! scope — the catalogue a client cached is a hint, never authority.

use crate::foundation::sha256_hex;
use crate::tasks::{CreateTask, TaskStatus};
use crate::{ActorContext, Domain, DomainError, DomainResult, Id};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

// ------------------------------------------------------------ scopes

/// One surface's level in a scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ScopeLevel {
    None,
    Read,
    Write,
}

/// The product's surfaces, in catalogue order.
pub const SURFACES: &[&str] = &[
    "Inbox",
    "Items",
    "Search",
    "Files",
    "Tasks",
    "Documents",
    "Messaging",
    "Mail",
    "Calendar",
    "Databases",
    "CRM",
    "Calls",
    "Memory",
    "Agents",
    "Administration",
];

/// An Option C scope: a level per surface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    pub surfaces: BTreeMap<String, ScopeLevel>,
}

impl Scope {
    pub fn uniform(level: ScopeLevel) -> Scope {
        Scope {
            surfaces: SURFACES.iter().map(|s| (s.to_string(), level)).collect(),
        }
    }
    /// Preset: Read Only — Read on every surface.
    pub fn read_only() -> Scope {
        Scope::uniform(ScopeLevel::Read)
    }
    /// Preset: Read and Write — Write on every surface.
    pub fn read_and_write() -> Scope {
        Scope::uniform(ScopeLevel::Write)
    }
    /// Preset: Maximally Permissive — the first-class,
    /// user-selectable maximal setting (Shaw's requirement,
    /// 2026-12-05): every surface at Read-and-Write, chosen as
    /// one setting, not assembled surface by surface. This is
    /// the holder-access equivalent under Option C: scope never
    /// refuses a call for a credential or persona carrying it.
    /// (Approval gates are a separate mechanism; see the agents
    /// module for how they behave under this setting.)
    pub fn maximally_permissive() -> Scope {
        Scope::uniform(ScopeLevel::Write)
    }
    /// Whether this scope is the maximal setting: Write on
    /// every surface, with none narrower.
    pub fn is_maximally_permissive(&self) -> bool {
        SURFACES.iter().all(|s| self.level(s) == ScopeLevel::Write)
    }
    /// The preset this scope exactly matches, if any — surfaces
    /// name the setting the user chose, not a reconstruction.
    pub fn preset_name(&self) -> Option<&'static str> {
        if self.is_maximally_permissive() {
            Some("Maximally Permissive")
        } else if SURFACES.iter().all(|s| self.level(s) == ScopeLevel::Read) {
            Some("Read Only")
        } else {
            None
        }
    }
    pub fn custom(pairs: &[(&str, ScopeLevel)]) -> DomainResult<Scope> {
        let mut scope = Scope::uniform(ScopeLevel::None);
        for (surface, level) in pairs {
            if !SURFACES.contains(surface) {
                return Err(DomainError::validation(format!(
                    "unknown surface: {surface}"
                )));
            }
            scope.surfaces.insert(surface.to_string(), *level);
        }
        Ok(scope)
    }
    pub fn level(&self, surface: &str) -> ScopeLevel {
        self.surfaces
            .get(surface)
            .copied()
            .unwrap_or(ScopeLevel::None)
    }
    /// The plain-language consent summary. This text is generated
    /// from the stored scope itself, so what was shown is what runs.
    pub fn consent_summary(&self) -> String {
        let mut parts = Vec::new();
        for surface in SURFACES {
            match self.level(surface) {
                ScopeLevel::None => {}
                ScopeLevel::Read => parts.push(format!("read {surface}")),
                ScopeLevel::Write => parts.push(format!("read and write {surface}")),
            }
        }
        if parts.is_empty() {
            "This credential can do nothing.".to_string()
        } else {
            format!("This credential can {}.", parts.join("; "))
        }
    }
    /// The intersection of two scopes (per-surface minimum). Used
    /// wherever two standings combine — a grant and a persona, a
    /// pairing and a catalogue — the result never exceeds either.
    pub fn intersect(&self, other: &Scope) -> Scope {
        Scope {
            surfaces: SURFACES
                .iter()
                .map(|s| (s.to_string(), std::cmp::min(self.level(s), other.level(s))))
                .collect(),
        }
    }
}

// ------------------------------------------------------- credentials

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CredentialState {
    Active,
    Revoked,
}

/// A protocol credential. The secret is stored hashed only; the
/// plaintext is shown once, at issue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtocolCredential {
    pub id: Id,
    pub workspace_id: Id,
    pub issuer_id: Id,
    pub holder_id: Id,
    pub holder_is_agent: bool,
    pub label: String,
    pub scope: Scope,
    pub secret_hash: String,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub state: CredentialState,
    pub last_used_at: Option<i64>,
}

/// What issue returns: the record, the one-time secret, and the
/// consent summary that was presented for this scope.
#[derive(Debug, Clone)]
pub struct IssuedCredential {
    pub credential: ProtocolCredential,
    pub secret: String,
    pub consent_summary: String,
}

/// Why a presented secret did not authenticate. Revoked and expired
/// are different failure classes, on purpose (S09 test 11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialError {
    Unknown,
    Revoked,
    Expired,
}

impl CredentialError {
    pub fn class(&self) -> &'static str {
        match self {
            CredentialError::Unknown => "unauthorised",
            CredentialError::Revoked => "credential_revoked",
            CredentialError::Expired => "credential_expired",
        }
    }
    pub fn message(&self) -> &'static str {
        match self {
            CredentialError::Unknown => "the credential is not recognised",
            CredentialError::Revoked => "the credential has been revoked",
            CredentialError::Expired => "the credential has expired",
        }
    }
}

// -------------------------------------------------------- dispatcher

/// A dispatch failure with a wire class. Domain errors keep their
/// own classes; scope refusals name the surface and the scope.
#[derive(Debug, Clone)]
pub enum DispatchError {
    Domain(DomainError),
    Credential(CredentialError),
    ScopeRefused {
        surface: String,
        required: ScopeLevel,
        granted: ScopeLevel,
    },
    UnknownMethod(String),
}

impl DispatchError {
    pub fn class(&self) -> String {
        match self {
            DispatchError::Domain(e) => e.class().to_string(),
            DispatchError::Credential(e) => e.class().to_string(),
            DispatchError::ScopeRefused { .. } => "scope_refused".to_string(),
            DispatchError::UnknownMethod(_) => "unknown_method".to_string(),
        }
    }
    pub fn message(&self) -> String {
        match self {
            DispatchError::Domain(e) => e.message().to_string(),
            DispatchError::Credential(e) => e.message().to_string(),
            DispatchError::ScopeRefused {
                surface,
                required,
                granted,
            } => format!(
                "the credential's scope for {surface} is {granted:?}; this call needs {required:?}"
            ),
            DispatchError::UnknownMethod(m) => format!("unknown method: {m}"),
        }
    }
}

impl From<DomainError> for DispatchError {
    fn from(e: DomainError) -> Self {
        DispatchError::Domain(e)
    }
}

pub type DispatchResult = Result<Value, DispatchError>;

/// One catalogue entry: a method, the surface it touches, and
/// whether it writes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogueEntry {
    pub method: String,
    pub surface: String,
    pub write: bool,
}

/// The full method table: (method, surface, write). Identity
/// methods carry an empty surface and are scope-exempt — a caller
/// must be able to learn who it is.
pub const METHOD_TABLE: &[(&str, &str, bool)] = &[
    ("session.whoami", "", false),
    ("workspace.list", "", false),
    ("search.query", "Search", false),
    ("item.get", "Items", false),
    ("item.create", "Items", true),
    ("item.set_property", "Items", true),
    ("inbox.list", "Inbox", false),
    ("inbox.counts", "Inbox", false),
    ("inbox.done", "Inbox", true),
    ("inbox.snooze", "Inbox", true),
    ("inbox.reopen", "Inbox", true),
    ("file.list", "Files", false),
    ("file.read_text", "Files", false),
    ("task.list", "Tasks", false),
    ("task.create", "Tasks", true),
    ("task.create_bulk", "Tasks", true),
    ("task.set_status", "Tasks", true),
    ("document.get", "Documents", false),
    ("document.edit", "Documents", true),
    ("message.list", "Messaging", false),
    ("message.send", "Messaging", true),
    ("mail.draft.create", "Mail", true),
    ("mail.send", "Mail", true),
    ("memory.query", "Memory", false),
    ("memory.assert", "Memory", true),
    ("agent.invoke", "Agents", true),
    ("agent.session.get", "Agents", false),
    ("skill.list", "Agents", false),
    ("skill.load", "Agents", true),
    ("call.transcript", "Calls", false),
    ("crm.record", "CRM", false),
    ("crm.timeline", "CRM", false),
    ("crm.discussion", "CRM", false),
    ("crm.apply_call_outcome", "CRM", true),
];

fn method_spec(method: &str) -> Option<(&'static str, &'static str, bool)> {
    METHOD_TABLE.iter().find(|(m, _, _)| *m == method).copied()
}

fn param_id(params: &Value, key: &str) -> Result<Id, DispatchError> {
    let text = params
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| DomainError::validation(format!("missing parameter: {key}")))?;
    Id::parse(text)
        .ok_or_else(|| DomainError::validation(format!("malformed identifier: {key}")).into())
}

fn param_str(params: &Value, key: &str) -> Result<String, DispatchError> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| DomainError::validation(format!("missing parameter: {key}")).into())
}

/// Page a list by cursor (an offset) with a continuation that is
/// present exactly when more remains — no page is silently
/// truncated (S09 test 10).
fn paginate<T: Serialize>(items: Vec<T>, params: &Value) -> Value {
    let total = items.len();
    let cursor: usize = params
        .get("cursor")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let limit: usize = params
        .get("limit")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .unwrap_or(50)
        .clamp(1, 200);
    let page: Vec<&T> = items.iter().skip(cursor).take(limit).collect();
    let next = cursor + page.len();
    json!({
        "items": page,
        "total": total,
        "next_cursor": if next < total { Some(next.to_string()) } else { None },
    })
}

impl<S: Store + BlobStore> Domain<S> {
    // ------------------------------------------------ credentials

    pub fn issue_credential(
        &self,
        ctx: &ActorContext,
        holder_id: Id,
        holder_is_agent: bool,
        label: &str,
        scope: Scope,
        expires_at: Option<i64>,
    ) -> DomainResult<IssuedCredential> {
        let _guard = self.write_guard();
        if label.trim().is_empty() {
            return Err(DomainError::validation("a credential needs a label"));
        }
        if let Some(at) = expires_at {
            if at <= self.now() {
                return Err(DomainError::validation("expiry must be in the future"));
            }
        }
        if holder_is_agent {
            // An agent holder must be a registered agent of this
            // workspace (the messaging registry is the record).
            let registered: Option<Id> = self.load(crate::coll::MSG_AGENTS, &holder_id.to_hex())?;
            if registered != Some(ctx.workspace_id) {
                return Err(DomainError::not_found("agent not found"));
            }
        } else {
            self.active_membership(ctx.workspace_id, holder_id)?
                .ok_or_else(|| DomainError::not_found("member not found"))?;
        }
        let consent_summary = scope.consent_summary();
        let secret = crate::foundation::new_token(self.entropy.as_ref());
        let credential = ProtocolCredential {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            issuer_id: ctx.user_id,
            holder_id,
            holder_is_agent,
            label: label.trim().to_string(),
            scope,
            secret_hash: sha256_hex(secret.as_bytes()),
            created_at: self.now(),
            expires_at,
            state: CredentialState::Active,
            last_used_at: None,
        };
        self.save(
            crate::coll::PROTOCOL_CREDENTIALS,
            &credential.id.to_hex(),
            &credential,
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "protocol.credential_issued",
            "ProtocolCredential",
            &credential.id.to_hex(),
            "ok",
            None,
            Some(consent_summary.clone()),
        )?;
        Ok(IssuedCredential {
            credential,
            secret,
            consent_summary,
        })
    }

    /// The credential list: identity, scope, creation, last use —
    /// never the secret (S09 test 6).
    pub fn list_credentials(&self, ctx: &ActorContext) -> DomainResult<Vec<ProtocolCredential>> {
        let all: Vec<ProtocolCredential> = self.scan(crate::coll::PROTOCOL_CREDENTIALS, "")?;
        let mut out: Vec<_> = all
            .into_iter()
            .filter(|c| c.workspace_id == ctx.workspace_id)
            .collect();
        out.sort_by_key(|c| c.created_at);
        Ok(out)
    }

    pub fn revoke_credential(
        &self,
        ctx: &ActorContext,
        credential_id: Id,
    ) -> DomainResult<ProtocolCredential> {
        let _guard = self.write_guard();
        let mut credential: ProtocolCredential = self
            .load(crate::coll::PROTOCOL_CREDENTIALS, &credential_id.to_hex())?
            .filter(|c: &ProtocolCredential| c.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("credential not found"))?;
        credential.state = CredentialState::Revoked;
        self.save(
            crate::coll::PROTOCOL_CREDENTIALS,
            &credential.id.to_hex(),
            &credential,
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "protocol.credential_revoked",
            "ProtocolCredential",
            &credential.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(credential)
    }

    /// Resolve a presented secret to its credential and the
    /// holder's freshly derived Actor Context.
    pub fn authenticate_credential(
        &self,
        secret: &str,
    ) -> Result<(ProtocolCredential, ActorContext), CredentialError> {
        let hash = sha256_hex(secret.as_bytes());
        let all: Vec<ProtocolCredential> = self
            .scan(crate::coll::PROTOCOL_CREDENTIALS, "")
            .map_err(|_| CredentialError::Unknown)?;
        let credential = all
            .into_iter()
            .find(|c| c.secret_hash == hash)
            .ok_or(CredentialError::Unknown)?;
        if credential.state == CredentialState::Revoked {
            return Err(CredentialError::Revoked);
        }
        if let Some(at) = credential.expires_at {
            if self.now() >= at {
                return Err(CredentialError::Expired);
            }
        }
        let ctx = self
            .credential_actor_context(&credential)
            .map_err(|_| CredentialError::Unknown)?;
        Ok((credential, ctx))
    }

    fn credential_actor_context(
        &self,
        credential: &ProtocolCredential,
    ) -> DomainResult<ActorContext> {
        if credential.holder_is_agent {
            Ok(ActorContext {
                user_id: credential.holder_id,
                workspace_id: credential.workspace_id,
                membership_id: credential.holder_id,
                role: crate::Role::Member,
            })
        } else {
            let membership = self
                .active_membership(credential.workspace_id, credential.holder_id)?
                .ok_or_else(|| DomainError::not_found("member not found"))?;
            Ok(ActorContext {
                user_id: credential.holder_id,
                workspace_id: credential.workspace_id,
                membership_id: membership.id,
                role: membership.role,
            })
        }
    }

    fn touch_credential(&self, credential: &ProtocolCredential) -> DomainResult<()> {
        // Touch the STORED record, never the caller's object:
        // session execution dispatches under a synthetic
        // credential that shares the real credential's id
        // (label "session", the session's effective scope, no
        // secret hash). Saving the passed object would clobber
        // the real record — label, granted scope and secret
        // hash — on every session call.
        let stored: Option<ProtocolCredential> =
            self.load(crate::coll::PROTOCOL_CREDENTIALS, &credential.id.to_hex())?;
        if let Some(mut updated) = stored {
            updated.last_used_at = Some(self.now());
            self.save(
                crate::coll::PROTOCOL_CREDENTIALS,
                &updated.id.to_hex(),
                &updated,
            )?;
        }
        Ok(())
    }

    // -------------------------------------------------- catalogue

    /// The Tool Catalogue for a credential: generated at open time
    /// from the credential's current scope — never a stored list,
    /// and never offering an operation the scope forbids.
    pub fn tool_catalogue(&self, credential: &ProtocolCredential) -> Vec<CatalogueEntry> {
        METHOD_TABLE
            .iter()
            .filter(|(_, surface, write)| {
                if surface.is_empty() {
                    return true;
                }
                let level = credential.scope.level(surface);
                if *write {
                    level == ScopeLevel::Write
                } else {
                    level >= ScopeLevel::Read
                }
            })
            .map(|(method, surface, write)| CatalogueEntry {
                method: method.to_string(),
                surface: surface.to_string(),
                write: *write,
            })
            .collect()
    }

    // ------------------------------------------------- dispatcher

    /// Execute one protocol call. Authentication, scope, and the
    /// owning subsystem's own permission evaluation all run, in
    /// that order, for every call.
    pub fn dispatch(&self, secret: &str, method: &str, params: &Value) -> DispatchResult {
        let (credential, ctx) = self
            .authenticate_credential(secret)
            .map_err(DispatchError::Credential)?;
        self.dispatch_as(&credential, &ctx, method, params)
    }

    /// Dispatch for an already-authenticated credential. Session
    /// execution (WP21) calls this so a session's calls pass the
    /// same scope and permission checks as an external caller's.
    pub fn dispatch_as(
        &self,
        credential: &ProtocolCredential,
        ctx: &ActorContext,
        method: &str,
        params: &Value,
    ) -> DispatchResult {
        let (_, surface, write) =
            method_spec(method).ok_or_else(|| DispatchError::UnknownMethod(method.to_string()))?;
        if !surface.is_empty() {
            let granted = credential.scope.level(surface);
            let required = if write {
                ScopeLevel::Write
            } else {
                ScopeLevel::Read
            };
            if granted < required {
                return Err(DispatchError::ScopeRefused {
                    surface: surface.to_string(),
                    required,
                    granted,
                });
            }
        }
        let result = self.execute(credential, ctx, method, params)?;
        let _ = self.touch_credential(credential);
        Ok(result)
    }

    fn execute(
        &self,
        credential: &ProtocolCredential,
        ctx: &ActorContext,
        method: &str,
        params: &Value,
    ) -> DispatchResult {
        match method {
            "session.whoami" => Ok(json!({
                "actor_id": ctx.user_id.to_hex(),
                "workspace_id": ctx.workspace_id.to_hex(),
                "holder_is_agent": credential.holder_is_agent,
                "scope_summary": credential.scope.consent_summary(),
            })),
            "workspace.list" => {
                let ws = self
                    .workspace_by_id(ctx.workspace_id)?
                    .ok_or_else(|| DomainError::not_found("workspace not found"))?;
                Ok(json!({ "workspaces": [ws] }))
            }
            "search.query" => {
                let text = params
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let response = self.search(
                    ctx,
                    &crate::SearchQuery {
                        text,
                        ..Default::default()
                    },
                )?;
                Ok(
                    json!({ "results": response.results.iter().map(|r| json!({ "item_id": r.item.id.to_hex(), "item_type": r.item.item_type, "title": r.item.title, "snippet": r.snippet, "matched_field": r.matched_field })).collect::<Vec<_>>() }),
                )
            }
            "item.get" => {
                let id = param_id(params, "item_id")?;
                let item = self
                    .item_by_id(id)?
                    .filter(|i| i.workspace_id == ctx.workspace_id && !i.deleted)
                    .ok_or_else(|| DomainError::not_found("item not found"))?;
                // A reference the holder may not open is
                // indistinguishable from a nonexistent one.
                if self.access_level_for(ctx.user_id, &item)?.is_none() {
                    return Err(DomainError::not_found("item not found").into());
                }
                Ok(serde_json::to_value(&item).unwrap_or(json!({})))
            }
            "item.create" => {
                let item_type = param_str(params, "item_type")?;
                let title = param_str(params, "title")?;
                let item = self.create_item(ctx, &item_type, &title)?;
                Ok(serde_json::to_value(&item).unwrap_or(json!({})))
            }
            "item.set_property" => {
                let item_id = param_id(params, "item_id")?;
                let definition_id = param_id(params, "definition_id")?;
                let value: Option<crate::Value> = match params.get("value") {
                    None | Some(Value::Null) => None,
                    Some(v) => Some(
                        serde_json::from_value(v.clone())
                            .map_err(|e| DomainError::validation(e.to_string()))?,
                    ),
                };
                self.set_property_value(ctx, item_id, definition_id, value)?;
                Ok(json!({ "ok": true }))
            }
            "call.transcript" => {
                let call_id = param_id(params, "call_id")?;
                let view = self.call_record_for_scope(ctx, call_id)?;
                let call = &view.call;
                let transcript = view
                    .transcript
                    .as_ref()
                    .map(|t| {
                        t.segments
                            .iter()
                            .map(|s| match &s.speaker_label {
                                Some(label) => format!("{label}: {}", s.text),
                                None => s.text.clone(),
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_default();
                let summary = view
                    .call
                    .summary
                    .as_ref()
                    .map(|s| {
                        s.edited_text
                            .clone()
                            .unwrap_or_else(|| s.generated_text.clone())
                    })
                    .unwrap_or_default();
                Ok(json!({
                    "call_id": call.id.to_hex(),
                    "title": view.call.title,
                    "transcript": transcript,
                    "summary": summary,
                }))
            }
            "crm.record" => {
                let record_id = param_id(params, "record_id")?;
                Ok(self.crm_record_detail(ctx, record_id)?)
            }
            "crm.timeline" => {
                let record_id = param_id(params, "record_id")?;
                let entries = self.crm_record_history(ctx, record_id)?;
                Ok(serde_json::to_value(entries).unwrap_or(json!([])))
            }
            "crm.discussion" => {
                let record_id = param_id(params, "record_id")?;
                let comments = self.list_discussion(ctx, record_id)?;
                let values: Vec<Value> = comments
                    .iter()
                    .map(|c| {
                        json!({
                            "author_id": c.author_id.to_hex(),
                            "text": c.body.plain_text(),
                            "created_at": c.created_at,
                        })
                    })
                    .collect();
                Ok(json!({ "comments": values }))
            }
            "crm.apply_call_outcome" => {
                let call_id = param_id(params, "call_id")?;
                Ok(self.apply_call_outcome(ctx, call_id)?)
            }
            "inbox.list" => {
                let entries = self.list_inbox(ctx, crate::inbox::InboxView::Default, None, 0)?;
                let values: Vec<Value> = entries
                    .iter()
                    .map(|e| serde_json::to_value(e).unwrap_or(json!({})))
                    .collect();
                Ok(paginate(values, params))
            }
            "inbox.counts" => {
                let counts = self.inbox_counts(ctx)?;
                let map: serde_json::Map<String, Value> = counts
                    .into_iter()
                    .map(|(view, n)| (format!("{view:?}"), json!(n)))
                    .collect();
                Ok(Value::Object(map))
            }
            "inbox.done" => {
                let id = param_id(params, "entry_id")?;
                let outcome = self.mark_inbox_done(ctx, id)?;
                Ok(json!({ "outcome": format!("{outcome:?}") }))
            }
            "inbox.snooze" => {
                let id = param_id(params, "entry_id")?;
                let wake_at = params
                    .get("wake_at")
                    .and_then(|v| v.as_i64())
                    .ok_or_else(|| DomainError::validation("missing parameter: wake_at"))?;
                let outcome = self.snooze_inbox_entry(ctx, id, wake_at)?;
                Ok(json!({ "outcome": format!("{outcome:?}") }))
            }
            "inbox.reopen" => {
                let id = param_id(params, "entry_id")?;
                let outcome = self.reopen_inbox_entry(ctx, id)?;
                Ok(json!({ "outcome": format!("{outcome:?}") }))
            }
            "file.list" => {
                let files = self.list_collection(ctx, crate::CollectionView::Default, None, 0)?;
                let values: Vec<Value> = files
                    .iter()
                    .map(|f| serde_json::to_value(f).unwrap_or(json!({})))
                    .collect();
                Ok(paginate(values, params))
            }
            "file.read_text" => {
                let id = param_id(params, "file_id")?;
                let text = self.read_extracted_text(ctx, id)?;
                Ok(json!({ "text": text }))
            }
            "task.list" => {
                let all: Vec<crate::tasks::Task> = self.scan(crate::coll::TASKS, "")?;
                let mut visible = Vec::new();
                for task in all {
                    if task.workspace_id == ctx.workspace_id
                        && task.deleted_at.is_none()
                        && self.can_view_task(ctx, &task)?
                    {
                        visible.push(task);
                    }
                }
                visible.sort_by_key(|t| t.created_at);
                let values: Vec<Value> = visible
                    .iter()
                    .map(|t| serde_json::to_value(t).unwrap_or(json!({})))
                    .collect();
                Ok(paginate(values, params))
            }
            "task.create" => {
                let title = param_str(params, "title")?;
                let task = self.create_task(ctx, task_spec(params, &title)?)?;
                Ok(serde_json::to_value(&task).unwrap_or(json!({})))
            }
            "task.create_bulk" => self.task_create_bulk(credential, ctx, params),
            "task.set_status" => {
                let id = param_id(params, "task_id")?;
                let status_text = param_str(params, "status")?;
                let status = TaskStatus::parse(&status_text)
                    .ok_or_else(|| DomainError::validation("unknown task status"))?;
                let task = self.set_task_status(ctx, id, status)?;
                Ok(serde_json::to_value(&task).unwrap_or(json!({})))
            }
            "document.get" => {
                let id = param_id(params, "document_id")?;
                let record = self.get_document(ctx, id)?;
                Ok(json!({
                    "id": record.id.to_hex(),
                    "title": record.name,
                    "body_text": record.body.plain_text(),
                }))
            }
            "document.edit" => {
                let id = param_id(params, "document_id")?;
                let text = param_str(params, "body_text")?;
                let record =
                    self.edit_body(ctx, id, crate::richtext::RichText::from_plain(&text))?;
                Ok(json!({ "id": record.id.to_hex(), "updated_at": record.updated_at }))
            }
            "message.list" => {
                let space_id = param_id(params, "space_id")?;
                let page = self.list_history(ctx, space_id, None)?;
                let values: Vec<Value> = page
                    .messages
                    .iter()
                    .map(|m| serde_json::to_value(&m.message).unwrap_or(json!({})))
                    .collect();
                Ok(paginate(values, params))
            }
            "message.send" => {
                let space_id = param_id(params, "space_id")?;
                let text = param_str(params, "text")?;
                let message = if credential.holder_is_agent {
                    self.send_agent_message(
                        ctx.workspace_id,
                        ctx.user_id,
                        space_id,
                        crate::messaging::SendMessage {
                            body: crate::richtext::RichText::from_plain(&text),
                            ..Default::default()
                        },
                    )?
                } else {
                    self.send_message(
                        ctx,
                        space_id,
                        crate::messaging::SendMessage {
                            body: crate::richtext::RichText::from_plain(&text),
                            ..Default::default()
                        },
                    )?
                };
                Ok(serde_json::to_value(&message).unwrap_or(json!({})))
            }
            "mail.draft.create" => {
                let connection_id = param_id(params, "connection_id")?;
                let to: Vec<String> = params
                    .get("to")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let subject = param_str(params, "subject")?;
                let body = param_str(params, "body")?;
                let draft = if credential.holder_is_agent {
                    // The requesting Member is the credential's
                    // issuer: the draft is theirs to approve.
                    let issuer_ctx = self.credential_actor_context(&ProtocolCredential {
                        holder_id: credential.issuer_id,
                        holder_is_agent: false,
                        ..credential.clone()
                    })?;
                    self.create_agent_draft(&issuer_ctx, connection_id, None, to, &subject, &body)?
                } else {
                    self.create_draft(
                        ctx,
                        connection_id,
                        None,
                        to,
                        Vec::new(),
                        Vec::new(),
                        &subject,
                        &body,
                    )?
                };
                Ok(serde_json::to_value(&draft).unwrap_or(json!({})))
            }
            "mail.send" => {
                let draft_id = param_id(params, "draft_id")?;
                let draft = self
                    .mail_draft(draft_id)?
                    .ok_or_else(|| DomainError::not_found("draft not found"))?;
                if draft.author_is_agent && draft.approved_by.is_none() {
                    return Err(DomainError::unauthorised(
                        "an agent-authored draft needs a member's approval before it can be sent",
                    )
                    .into());
                }
                Err(DomainError::ServiceUnavailable(
                    "sending runs through the hosting surface's provider port".to_string(),
                )
                .into())
            }
            "memory.query" => self.memory_query_dispatch(ctx, params),
            "memory.assert" => self.memory_assert_dispatch(ctx, params),
            "agent.invoke" => self.agent_invoke_dispatch(credential, ctx, params),
            "agent.session.get" => self.agent_session_get_dispatch(ctx, params),
            "skill.list" => self.skill_list_dispatch(ctx),
            "skill.load" => self.skill_load_dispatch(ctx, params),
            _ => Err(DispatchError::UnknownMethod(method.to_string())),
        }
    }

    /// Bulk task creation: per-item outcomes, idempotent under a
    /// per-call identity — a repeat of the same call returns the
    /// recorded outcomes and creates nothing twice (S09 test 5).
    fn task_create_bulk(
        &self,
        credential: &ProtocolCredential,
        ctx: &ActorContext,
        params: &Value,
    ) -> DispatchResult {
        let call_id = param_str(params, "call_id")?;
        let key = format!("{}:{}", credential.id.to_hex(), call_id);
        if let Some(stored) = self.load::<Value>(crate::coll::BULK_CALLS, &key)? {
            return Ok(stored);
        }
        let titles: Vec<String> = params
            .get("titles")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .ok_or_else(|| DomainError::validation("missing parameter: titles"))?;
        let mut outcomes = Vec::new();
        for (index, title) in titles.iter().enumerate() {
            let spec = CreateTask {
                title: title.clone(),
                description: crate::richtext::RichText::default(),
                priority: None,
                assignees: Vec::new(),
                start_date: None,
                due_date: None,
                project_id: None,
                origin: None,
                team_shared: None,
                team_context: false,
                composition_id: Some(format!("{call_id}:{index}")),
            };
            match self.create_task(ctx, spec) {
                Ok(task) => outcomes.push(json!({
                    "index": index, "ok": true, "task_id": task.id.to_hex(),
                })),
                Err(e) => outcomes.push(json!({
                    "index": index, "ok": false,
                    "error_class": e.class(), "error": e.message(),
                })),
            }
        }
        let result = json!({ "outcomes": outcomes });
        self.save(crate::coll::BULK_CALLS, &key, &result)?;
        Ok(result)
    }
}

fn task_spec(params: &Value, title: &str) -> DomainResult<CreateTask> {
    let description = params
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Ok(CreateTask {
        title: title.to_string(),
        description: crate::richtext::RichText::from_plain(&description),
        priority: None,
        assignees: Vec::new(),
        start_date: None,
        due_date: None,
        project_id: None,
        origin: None,
        team_shared: None,
        team_context: false,
        composition_id: params
            .get("composition_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
    })
}

// ------------------------------------------------- later-milestone arms
// The memory and agent arms are real dispatch entries from WP20
// (the catalogue offers them under their surfaces); their engines
// land in WP24 and WP21 respectively, replacing these refusals.

impl<S: Store + BlobStore> Domain<S> {
    /// S22 Section 7: an agent discovers the Skills available to
    /// it through the protocol. Names and Descriptions only —
    /// progressive disclosure; Bodies load through skill.load.
    /// A Member holder sees the Workspace Skills and their own
    /// Personal Skills; an agent holder sees the Workspace
    /// Skills (an agent has no personal library of its own).
    pub(crate) fn skill_list_dispatch(&self, ctx: &ActorContext) -> DispatchResult {
        let library = self.list_skills(ctx)?;
        let out: Vec<serde_json::Value> = library
            .into_iter()
            .filter(|s| s.state == crate::skills::SkillState::Active)
            .map(|s| {
                serde_json::json!({
                    "skill_id": s.id.to_hex(),
                    "name": s.name,
                    "description": s.description,
                    "version": s.current_version,
                    "built_in": s.built_in,
                    "imported": s.imported,
                })
            })
            .collect();
        Ok(serde_json::json!({ "skills": out }))
    }

    /// Load a Skill Body through the protocol. The load is
    /// recorded with its Version (S22 Section 5.3); the Body is
    /// know-how only — loading changes no scope and removes no
    /// gate (rule 2).
    pub(crate) fn skill_load_dispatch(
        &self,
        ctx: &ActorContext,
        params: &serde_json::Value,
    ) -> DispatchResult {
        let skill_id = param_id(params, "skill_id")?;
        let _guard = self.write_guard();
        let skill = self
            .load::<crate::skills::Skill>(crate::coll::SKILLS, &skill_id.to_hex())?
            .filter(|s| {
                s.workspace_id == ctx.workspace_id
                    && s.state == crate::skills::SkillState::Active
                    && (s.scope == crate::skills::SkillScope::Workspace
                        || s.owner_id == ctx.user_id)
            })
            .ok_or_else(|| DomainError::not_found("skill not found"))?;
        let load = crate::skills::SkillLoad {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            skill_id,
            skill_name: skill.name.clone(),
            version: skill.current_version,
            session_id: None,
            loaded_by: ctx.user_id,
            at: self.now(),
        };
        self.save(crate::coll::SKILL_LOADS, &load.id.to_hex(), &load)?;
        Ok(serde_json::json!({
            "skill_id": skill.id.to_hex(),
            "name": skill.name,
            "version": skill.current_version,
            "body": skill.body,
            "imported": skill.imported,
            "supporting_files": skill.supporting_files.iter().map(|f| serde_json::json!({
                "file_id": f.file_id.to_hex(),
                "name": f.name,
                "available": match self.load::<crate::FileRecord>(crate::coll::FILES, &f.file_id.to_hex()) {
                    Ok(Some(rec)) => rec.state != crate::FileState::Deleted
                        && rec.state != crate::FileState::Purged,
                    _ => false,
                },
            })).collect::<Vec<_>>(),
        }))
    }

    /// S23: a memory query through the protocol. The asker is
    /// the credential's holder (the Member in delegate modes,
    /// the agent's own account in account-holder mode — S24's
    /// refinement), and rule 3 filters live against that
    /// asker's access: an answer cites Sources, never
    /// Assertions, and an invisible Assertion leaves no trace.
    pub(crate) fn memory_query_dispatch(
        &self,
        ctx: &ActorContext,
        params: &Value,
    ) -> DispatchResult {
        let text = param_str(params, "text")?;
        let answer = self.memory_query(ctx, &text)?;
        Ok(serde_json::to_value(&answer).unwrap_or(json!({})))
    }

    /// S23: the conversational write path. A Member-directed
    /// update arrives as an assertion; the Privacy Review gates
    /// it, and a refusal names the review's reasons.
    pub(crate) fn memory_assert_dispatch(
        &self,
        ctx: &ActorContext,
        params: &Value,
    ) -> DispatchResult {
        let statement = param_str(params, "statement")?;
        let mut source_ids = Vec::new();
        if let Some(list) = params.get("source_ids").and_then(|v| v.as_array()) {
            for entry in list {
                let text = entry.as_str().ok_or_else(|| {
                    DomainError::validation("source_ids must be identifier strings")
                })?;
                source_ids.push(
                    Id::parse(text)
                        .ok_or_else(|| DomainError::validation("a source id is malformed"))?,
                );
            }
        }
        let topic = params.get("topic").and_then(|v| v.as_str());
        let outcome = self.memory_assert(ctx, &statement, &source_ids, topic)?;
        Ok(json!({
            "assertion_id": outcome.assertion.id.to_hex(),
            "warning": outcome.warning,
        }))
    }
    pub(crate) fn agent_invoke_dispatch(
        &self,
        _credential: &ProtocolCredential,
        ctx: &ActorContext,
        params: &Value,
    ) -> DispatchResult {
        let credential_id = param_id(params, "credential_id")?;
        let persona_id = match params.get("persona_id").and_then(|v| v.as_str()) {
            Some(text) => Some(
                Id::parse(text)
                    .ok_or_else(|| DomainError::validation("malformed identifier: persona_id"))?,
            ),
            None => None,
        };
        let instruction = param_str(params, "instruction")?;
        let task_id = match params.get("task_id").and_then(|v| v.as_str()) {
            Some(text) => Id::parse(text),
            None => None,
        };
        let plan = crate::agents::plan_from_instruction(&instruction);
        let session = self.invoke_agent(
            ctx,
            credential_id,
            persona_id,
            &instruction,
            plan,
            task_id,
            None,
            None,
        )?;
        let session = self.run_session(session.id)?;
        Ok(serde_json::to_value(&session).unwrap_or(json!({})))
    }
    pub(crate) fn agent_session_get_dispatch(
        &self,
        ctx: &ActorContext,
        params: &Value,
    ) -> DispatchResult {
        let session_id = param_id(params, "session_id")?;
        let session = self
            .agent_session(session_id)?
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("session not found"))?;
        Ok(serde_json::to_value(&session).unwrap_or(json!({})))
    }
}

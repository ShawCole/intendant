//! WP25 — Bring-your-own and local agents (S24).
//!
//! External agents join a Workspace in three modes: A, a
//! protocol delegate holding a Member-issued credential; B, a
//! local bridge delegate on a paired Machine, acting as the
//! pairing Member within the Machine's permissions; and C, an
//! agent as account holder, with only the access the Workspace
//! grants its own account. Once admitted, an outside agent is
//! a full agent actor — hosting is not a privilege class. The
//! same authorisation path, ceilings, and structural gates
//! apply to it as to any agent.
//!
//! Admission is explicit and visible: every Machine and
//! connection appears in configuration with its mode, holder,
//! permissions, and state. Pairing is one Member's act, done
//! under a short-lived single-use device code; the permission
//! bypass is a separate, warned, revocable act after pairing,
//! and it never covers the structural gates.

use crate::agents::{AgentSession, PlannedCall, TranscriptEntry};
use crate::protocol::Scope;
use crate::{ActorContext, Domain, DomainError, DomainResult, Id, Role};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Device code lifetime: ten minutes (the pass's fixed value).
pub const PAIRING_CODE_LIFE_MILLIS: i64 = 600_000;
/// Failed approval attempts before a pairing code burns.
pub const PAIRING_ATTEMPT_CAP: u32 = 5;
/// A bridge is online while its last heartbeat is within this
/// window (a build choice, recorded in the ledger).
pub const BRIDGE_ONLINE_WINDOW_MILLIS: i64 = 120_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedAgent {
    /// A detected kind (the public list is the pass's) or
    /// "custom" with a Member-stated command.
    pub kind: String,
    pub custom_command: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PairingState {
    Pending,
    Approved,
    Expired,
    Burned,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingRequest {
    pub id: Id,
    pub workspace_id: Id,
    /// The code's hash. The code itself is shown once, on the
    /// Machine, and never stored.
    pub code_hash: String,
    pub host_label: String,
    pub agents: Vec<DetectedAgent>,
    pub folder_label: String,
    /// "dedicated" | "home" | "system" — the latter two are
    /// refused, with the reason, before a request can stand.
    pub folder_kind: String,
    pub owner_email: String,
    pub state: PairingState,
    pub failed_attempts: u32,
    pub created_at: i64,
    pub expires_at: i64,
    pub machine_id: Option<Id>,
    /// What the approval granted — recorded with the request,
    /// so what was shown at review is what stands.
    pub approved_permissions: Option<Scope>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineAgent {
    pub kind: String,
    pub custom_command: Option<String>,
    pub agent_id: Id,
    pub credential_id: Id,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MachineState {
    Paired,
    Paused,
    Revoked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Machine {
    pub id: Id,
    pub workspace_id: Id,
    /// The pairing Member: the Mode B holder. Workspace acts
    /// through this Machine are attributed to them.
    pub owner_id: Id,
    pub host_label: String,
    pub agents: Vec<MachineAgent>,
    /// The Workspace Folder, as a label. The Workspace never
    /// learns or stores a host path beyond what the Member
    /// named, and holds no copy of the Machine's files.
    pub folder_label: String,
    pub folder_kind: String,
    /// The per-surface pairing catalogue: what this Machine's
    /// agents may do, chosen at approval.
    pub permissions: Scope,
    /// The permission bypass: a separate act after pairing,
    /// never on by default, never bundled into pairing, and
    /// never covering the structural gates.
    pub bypass_enabled: bool,
    pub bypass_enabled_by: Option<Id>,
    pub bypass_enabled_at: Option<i64>,
    pub state: MachineState,
    pub bridge_secret_hash: String,
    pub paired_at: i64,
    pub paired_by: Id,
}

/// The simulated bridge's state: the folder's contents as the
/// bridge reports them, and the connection bookkeeping. The
/// bridge connects outward only; every bridge operation here
/// is bridge-initiated.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeState {
    pub machine_id: Id,
    pub files: BTreeMap<String, String>,
    pub connected: bool,
    pub last_seen_at: i64,
    pub connection_count: u32,
    pub replacements: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionState {
    Connected,
    Revoked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentConnection {
    pub id: Id,
    pub workspace_id: Id,
    pub kind_label: String,
    /// "A" | "B" | "C".
    pub mode: String,
    pub holder_id: Id,
    pub credential_id: Option<Id>,
    pub machine_id: Option<Id>,
    pub state: ConnectionState,
    pub created_at: i64,
}

/// The plain-language pairing review: the named computer, the
/// named agents, the named folder, and the named permission
/// set — what the approver is shown, and what is recorded.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingReview {
    pub request_id: Id,
    pub host_label: String,
    pub agents: Vec<String>,
    pub folder_label: String,
    pub owner_email: String,
    pub expires_at: i64,
}

fn generic_pairing_refusal() -> DomainError {
    // One refusal for absent, expired, used, and burned codes:
    // a wrong code reveals nothing about which codes exist.
    DomainError::unauthorised("pairing code is not valid")
}

fn folder_refusal(kind: &str) -> DomainError {
    DomainError::validation(format!(
        "the workspace folder cannot be a {kind} directory: choose a dedicated folder for this workspace"
    ))
}

impl<S: Store + BlobStore> Domain<S> {
    // --------------------------------------------------- pairing

    /// Begin a pairing: the Machine states its host label, its
    /// detected agents, its folder, and its owner's address,
    /// and receives a short-lived single-use code. A home or
    /// system folder is refused here, with the reason — such a
    /// request never stands.
    pub fn create_pairing_request(
        &self,
        workspace_id: Id,
        host_label: &str,
        agents: Vec<DetectedAgent>,
        folder_label: &str,
        folder_kind: &str,
        owner_email: &str,
    ) -> DomainResult<(PairingRequest, String)> {
        let _guard = self.write_guard();
        if folder_kind == "home" || folder_kind == "system" {
            return Err(folder_refusal(folder_kind));
        }
        if folder_kind != "dedicated" {
            return Err(DomainError::validation(
                "the folder kind must be stated: dedicated, home, or system",
            ));
        }
        if agents.is_empty() {
            return Err(DomainError::validation(
                "a pairing names at least one agent",
            ));
        }
        for agent in &agents {
            if agent.kind.trim().is_empty() {
                return Err(DomainError::validation("an agent kind is required"));
            }
            if agent.kind == "custom" && agent.custom_command.is_none() {
                return Err(DomainError::validation(
                    "a custom agent states the command it runs",
                ));
            }
        }
        let token = crate::foundation::new_token(self.entropy.as_ref());
        let code: String = token
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect::<String>()
            .to_uppercase();
        let now = self.now();
        let request = PairingRequest {
            id: self.new_id(),
            workspace_id,
            code_hash: crate::foundation::sha256_hex(code.as_bytes()),
            host_label: host_label.to_string(),
            agents,
            folder_label: folder_label.to_string(),
            folder_kind: folder_kind.to_string(),
            owner_email: crate::foundation::normalise_email(owner_email),
            state: PairingState::Pending,
            failed_attempts: 0,
            created_at: now,
            expires_at: now + PAIRING_CODE_LIFE_MILLIS,
            machine_id: None,
            approved_permissions: None,
        };
        self.save(crate::coll::PAIRING_CODES, &request.id.to_hex(), &request)?;
        Ok((request, code))
    }

    fn find_pairing(&self, code: &str) -> DomainResult<Option<PairingRequest>> {
        let hash = crate::foundation::sha256_hex(code.to_uppercase().as_bytes());
        let all: Vec<PairingRequest> = self.scan(crate::coll::PAIRING_CODES, "")?;
        Ok(all.into_iter().find(|r| r.code_hash == hash))
    }

    fn live_pairing(&self, code: &str) -> DomainResult<PairingRequest> {
        let mut request = self
            .find_pairing(code)?
            .ok_or_else(generic_pairing_refusal)?;
        if request.state != PairingState::Pending {
            return Err(generic_pairing_refusal());
        }
        if self.now() > request.expires_at {
            request.state = PairingState::Expired;
            self.save(crate::coll::PAIRING_CODES, &request.id.to_hex(), &request)?;
            return Err(generic_pairing_refusal());
        }
        Ok(request)
    }

    /// Review a pairing code: the plain-language statement of
    /// what approval would admit.
    pub fn review_pairing(&self, ctx: &ActorContext, code: &str) -> DomainResult<PairingReview> {
        let request = self.live_pairing(code)?;
        if request.workspace_id != ctx.workspace_id {
            return Err(generic_pairing_refusal());
        }
        Ok(PairingReview {
            request_id: request.id,
            host_label: request.host_label.clone(),
            agents: request
                .agents
                .iter()
                .map(|a| match &a.custom_command {
                    Some(command) => format!(
                        "{} (custom command: {command} — runs with the owner's local privileges)",
                        a.kind
                    ),
                    None => a.kind.clone(),
                })
                .collect(),
            folder_label: request.folder_label.clone(),
            owner_email: request.owner_email.clone(),
            expires_at: request.expires_at,
        })
    }

    /// Approve a pairing. Atomic: the Machine, its agent
    /// actors, their credentials, and the Mode B connections
    /// all stand together, or none do. The approver must be
    /// the Machine's owner (named by the request) or an
    /// administrator acting on the recorded request; anyone
    /// else's approval is refused and counts against the code.
    /// Returns the Machine and the bridge secret — shown once,
    /// here; the Workspace keeps only its hash.
    pub fn approve_pairing(
        &self,
        ctx: &ActorContext,
        code: &str,
        permissions: Scope,
    ) -> DomainResult<(Machine, String)> {
        let mut request = self.live_pairing(code)?;
        if request.workspace_id != ctx.workspace_id {
            return Err(generic_pairing_refusal());
        }
        let approver = self
            .user_by_id(ctx.user_id)?
            .ok_or_else(|| DomainError::not_found("approver not found"))?;
        let is_owner = approver.email == request.owner_email;
        if !is_owner && ctx.role == Role::Member {
            request.failed_attempts += 1;
            if request.failed_attempts >= PAIRING_ATTEMPT_CAP {
                request.state = PairingState::Burned;
            }
            self.save(crate::coll::PAIRING_CODES, &request.id.to_hex(), &request)?;
            return Err(DomainError::unauthorised(
                "pairing approval belongs to the machine's owner or an administrator",
            ));
        }
        let owner = if is_owner {
            approver
        } else {
            self.user_by_email(&request.owner_email)?
                .filter(|u| {
                    self.active_membership(ctx.workspace_id, u.id)
                        .map(|m| m.is_some())
                        .unwrap_or(false)
                })
                .ok_or_else(|| {
                    DomainError::validation(
                        "the pairing's named owner is not a member of this workspace",
                    )
                })?
        };
        if request.folder_kind == "home" || request.folder_kind == "system" {
            return Err(folder_refusal(&request.folder_kind));
        }
        // Create the agent actors and their credentials first;
        // the Machine record lands last, so a failure mid-way
        // leaves no half-admitted Machine.
        let mut machine_agents = Vec::new();
        for detected in &request.agents {
            let agent_id = self.new_id();
            self.open_agent_conversation(ctx, agent_id)?;
            let issued = self.issue_credential(
                ctx,
                agent_id,
                true,
                &format!("{} on {}", detected.kind, request.host_label),
                permissions.clone(),
                None,
            )?;
            machine_agents.push(MachineAgent {
                kind: detected.kind.clone(),
                custom_command: detected.custom_command.clone(),
                agent_id,
                credential_id: issued.credential.id,
            });
        }
        let bridge_secret = crate::foundation::new_token(self.entropy.as_ref());
        let now = self.now();
        let machine = Machine {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            owner_id: owner.id,
            host_label: request.host_label.clone(),
            agents: machine_agents.clone(),
            folder_label: request.folder_label.clone(),
            folder_kind: request.folder_kind.clone(),
            permissions: permissions.clone(),
            bypass_enabled: false,
            bypass_enabled_by: None,
            bypass_enabled_at: None,
            state: MachineState::Paired,
            bridge_secret_hash: crate::foundation::sha256_hex(bridge_secret.as_bytes()),
            paired_at: now,
            paired_by: ctx.user_id,
        };
        self.save(crate::coll::MACHINES, &machine.id.to_hex(), &machine)?;
        for agent in &machine_agents {
            let connection = AgentConnection {
                id: self.new_id(),
                workspace_id: ctx.workspace_id,
                kind_label: agent.kind.clone(),
                mode: "B".to_string(),
                holder_id: owner.id,
                credential_id: Some(agent.credential_id),
                machine_id: Some(machine.id),
                state: ConnectionState::Connected,
                created_at: now,
            };
            self.save(
                crate::coll::AGENT_CONNECTIONS,
                &connection.id.to_hex(),
                &connection,
            )?;
        }
        request.state = PairingState::Approved;
        request.machine_id = Some(machine.id);
        request.approved_permissions = Some(permissions);
        self.save(crate::coll::PAIRING_CODES, &request.id.to_hex(), &request)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "machine.paired",
            "Machine",
            &machine.id.to_hex(),
            "ok",
            None,
            Some(format!(
                "host {}; folder {}; agents {}",
                machine.host_label,
                machine.folder_label,
                machine.agents.len()
            )),
        )?;
        self.emit(
            ctx.workspace_id,
            "machine.paired",
            Some(ctx.user_id),
            serde_json::json!({
                "machine_id": machine.id.to_hex(),
                "owner_id": owner.id.to_hex(),
            }),
        )?;
        Ok((machine, bridge_secret))
    }

    pub fn machine(&self, machine_id: Id) -> DomainResult<Option<Machine>> {
        self.load(crate::coll::MACHINES, &machine_id.to_hex())
    }

    fn require_machine(&self, ctx: &ActorContext, machine_id: Id) -> DomainResult<Machine> {
        self.machine(machine_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("machine not found"))
    }

    /// Configuration visibility: every Machine in the Workspace,
    /// with its mode, holder, permissions, and state. No silent
    /// agents.
    pub fn list_machines(&self, ctx: &ActorContext) -> DomainResult<Vec<Machine>> {
        let all: Vec<Machine> = self.scan(crate::coll::MACHINES, "")?;
        Ok(all
            .into_iter()
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .collect())
    }

    pub fn list_agent_connections(&self, ctx: &ActorContext) -> DomainResult<Vec<AgentConnection>> {
        let all: Vec<AgentConnection> = self.scan(crate::coll::AGENT_CONNECTIONS, "")?;
        Ok(all
            .into_iter()
            .filter(|c| c.workspace_id == ctx.workspace_id)
            .collect())
    }

    // ---------------------------------------------- machine acts

    /// Change the Workspace Folder: the owner's act, and it
    /// re-runs the folder confirmation — a home or system
    /// folder is refused again, with the reason.
    pub fn set_machine_folder(
        &self,
        ctx: &ActorContext,
        machine_id: Id,
        folder_label: &str,
        folder_kind: &str,
    ) -> DomainResult<Machine> {
        let _guard = self.write_guard();
        let mut machine = self.require_machine(ctx, machine_id)?;
        if machine.owner_id != ctx.user_id {
            return Err(DomainError::unauthorised(
                "the folder is the machine owner's to choose",
            ));
        }
        if folder_kind == "home" || folder_kind == "system" {
            return Err(folder_refusal(folder_kind));
        }
        machine.folder_label = folder_label.to_string();
        machine.folder_kind = folder_kind.to_string();
        self.save(crate::coll::MACHINES, &machine.id.to_hex(), &machine)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "machine.folder_changed",
            "Machine",
            &machine.id.to_hex(),
            "ok",
            None,
            Some(folder_label.to_string()),
        )?;
        Ok(machine)
    }

    /// Change the Machine's permission catalogue: the owner's
    /// act, recorded, effective at the next invocation (the
    /// invocation intersects the catalogue with the agent's
    /// credential and the holder's standing).
    pub fn set_machine_permissions(
        &self,
        ctx: &ActorContext,
        machine_id: Id,
        permissions: Scope,
    ) -> DomainResult<Machine> {
        let _guard = self.write_guard();
        let mut machine = self.require_machine(ctx, machine_id)?;
        if machine.owner_id != ctx.user_id {
            return Err(DomainError::unauthorised(
                "the permission catalogue is the machine owner's to set",
            ));
        }
        machine.permissions = permissions;
        self.save(crate::coll::MACHINES, &machine.id.to_hex(), &machine)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "machine.permissions_changed",
            "Machine",
            &machine.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(machine)
    }

    /// The permission bypass: a separate step after pairing.
    /// Enabling takes the owner's distinct, warned confirmation
    /// — the caller must state the warning was shown — and
    /// every change is audited with who, when, and whether the
    /// warning was shown. The bypass never covers the
    /// structural gates.
    pub fn set_machine_bypass(
        &self,
        ctx: &ActorContext,
        machine_id: Id,
        enabled: bool,
        confirmed_warning: bool,
    ) -> DomainResult<Machine> {
        let _guard = self.write_guard();
        let mut machine = self.require_machine(ctx, machine_id)?;
        if machine.owner_id != ctx.user_id {
            return Err(DomainError::unauthorised(
                "the bypass is the machine owner's to set",
            ));
        }
        if enabled && !confirmed_warning {
            return Err(DomainError::validation(
                "enabling the bypass takes its own warned confirmation, separate from pairing",
            ));
        }
        machine.bypass_enabled = enabled;
        machine.bypass_enabled_by = Some(ctx.user_id);
        machine.bypass_enabled_at = Some(self.now());
        self.save(crate::coll::MACHINES, &machine.id.to_hex(), &machine)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            if enabled {
                "machine.bypass_enabled"
            } else {
                "machine.bypass_disabled"
            },
            "Machine",
            &machine.id.to_hex(),
            "ok",
            None,
            Some(format!("warning shown: {confirmed_warning}")),
        )?;
        Ok(machine)
    }

    pub fn pause_machine(&self, ctx: &ActorContext, machine_id: Id) -> DomainResult<Machine> {
        let _guard = self.write_guard();
        let mut machine = self.require_machine(ctx, machine_id)?;
        if machine.owner_id != ctx.user_id && ctx.role == Role::Member {
            return Err(DomainError::unauthorised(
                "pausing a machine takes its owner or an administrator",
            ));
        }
        if machine.state == MachineState::Paired {
            machine.state = MachineState::Paused;
            self.save(crate::coll::MACHINES, &machine.id.to_hex(), &machine)?;
        }
        Ok(machine)
    }

    /// Revocation is immediate and total: the Machine's
    /// credentials stop working, its connections close, its
    /// in-flight sessions stop under session-stop semantics,
    /// and its bridge secret is dead even if the bridge never
    /// disconnects.
    pub fn revoke_machine(&self, ctx: &ActorContext, machine_id: Id) -> DomainResult<Machine> {
        let mut machine = self.require_machine(ctx, machine_id)?;
        if machine.owner_id != ctx.user_id && ctx.role == Role::Member {
            return Err(DomainError::unauthorised(
                "revoking a machine takes its owner or an administrator",
            ));
        }
        machine.state = MachineState::Revoked;
        self.save(crate::coll::MACHINES, &machine.id.to_hex(), &machine)?;
        let agent_ids: Vec<Id> = machine.agents.iter().map(|a| a.agent_id).collect();
        for agent in &machine.agents {
            self.revoke_credential(ctx, agent.credential_id)?;
        }
        let connections: Vec<AgentConnection> = self.scan(crate::coll::AGENT_CONNECTIONS, "")?;
        for mut connection in connections
            .into_iter()
            .filter(|c| c.machine_id == Some(machine_id))
        {
            connection.state = ConnectionState::Revoked;
            self.save(
                crate::coll::AGENT_CONNECTIONS,
                &connection.id.to_hex(),
                &connection,
            )?;
        }
        // Stop in-flight sessions of this Machine's agents.
        let sessions: Vec<AgentSession> = self.scan(crate::coll::AGENT_SESSIONS, "")?;
        for mut session in sessions.into_iter().filter(|s| {
            agent_ids.contains(&s.agent_id)
                && matches!(
                    s.state,
                    crate::agents::AgentSessionState::Queued
                        | crate::agents::AgentSessionState::Running
                        | crate::agents::AgentSessionState::AwaitingApproval
                )
        }) {
            session.state = crate::agents::AgentSessionState::Stopped;
            session.ended_at = Some(self.now());
            self.save(crate::coll::AGENT_SESSIONS, &session.id.to_hex(), &session)?;
            self.emit(
                session.workspace_id,
                "agent.session_settled",
                Some(session.agent_id),
                serde_json::json!({
                    "session_id": session.id.to_hex(),
                    "agent_id": session.agent_id.to_hex(),
                    "invoker_id": session.invoker_id.to_hex(),
                    "state": "Stopped",
                }),
            )?;
        }
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "machine.revoked",
            "Machine",
            &machine.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(machine)
    }

    // ---------------------------------------------------- bridge

    fn bridge_state(&self, machine_id: Id) -> DomainResult<BridgeState> {
        Ok(self
            .load(crate::coll::LOCAL_AGENTS, &machine_id.to_hex())?
            .unwrap_or(BridgeState {
                machine_id,
                files: BTreeMap::new(),
                connected: false,
                last_seen_at: 0,
                connection_count: 0,
                replacements: 0,
            }))
    }

    /// The bridge connects — outward only; the Workspace
    /// initiates nothing. A second live connection replaces
    /// the first, and the replacement is recorded (this
    /// build's stated choice under the pass's either/or).
    pub fn bridge_connect(&self, machine_id: Id, bridge_secret: &str) -> DomainResult<BridgeState> {
        let _guard = self.write_guard();
        let machine = self
            .machine(machine_id)?
            .ok_or_else(|| DomainError::not_found("machine not found"))?;
        if machine.state == MachineState::Revoked {
            return Err(DomainError::unauthorised("the machine is revoked"));
        }
        if crate::foundation::sha256_hex(bridge_secret.as_bytes()) != machine.bridge_secret_hash {
            return Err(DomainError::unauthorised(
                "the bridge credential is not valid",
            ));
        }
        let mut state = self.bridge_state(machine_id)?;
        if state.connected {
            state.replacements += 1;
        }
        state.connected = true;
        state.last_seen_at = self.now();
        state.connection_count += 1;
        self.save(crate::coll::LOCAL_AGENTS, &machine_id.to_hex(), &state)?;
        Ok(state)
    }

    pub fn bridge_heartbeat(&self, machine_id: Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut state = self.bridge_state(machine_id)?;
        if state.connected {
            state.last_seen_at = self.now();
            self.save(crate::coll::LOCAL_AGENTS, &machine_id.to_hex(), &state)?;
        }
        Ok(())
    }

    pub fn bridge_disconnect(&self, machine_id: Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut state = self.bridge_state(machine_id)?;
        state.connected = false;
        self.save(crate::coll::LOCAL_AGENTS, &machine_id.to_hex(), &state)?;
        Ok(())
    }

    pub fn machine_online(&self, machine_id: Id) -> DomainResult<bool> {
        let state = self.bridge_state(machine_id)?;
        Ok(state.connected && self.now() - state.last_seen_at <= BRIDGE_ONLINE_WINDOW_MILLIS)
    }

    /// A folder-bounded file act, as the bridge reports it.
    /// Paths must stay inside the Workspace Folder: absolute
    /// paths and escapes are refused, and a refused act leaves
    /// no Workspace record.
    fn folder_path(path: &str) -> DomainResult<String> {
        let trimmed = path.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('/')
            || trimmed.starts_with('\\')
            || trimmed.contains("..")
            || trimmed.chars().nth(1) == Some(':')
        {
            return Err(DomainError::validation(
                "a file act must name a path inside the workspace folder",
            ));
        }
        Ok(trimmed.to_string())
    }

    pub fn bridge_write_file(&self, machine_id: Id, path: &str, content: &str) -> DomainResult<()> {
        let _guard = self.write_guard();
        let machine = self
            .machine(machine_id)?
            .ok_or_else(|| DomainError::not_found("machine not found"))?;
        if machine.state == MachineState::Revoked {
            return Err(DomainError::unauthorised("the machine is revoked"));
        }
        let path = Self::folder_path(path)?;
        let mut state = self.bridge_state(machine_id)?;
        state.files.insert(path, content.to_string());
        self.save(crate::coll::LOCAL_AGENTS, &machine_id.to_hex(), &state)?;
        Ok(())
    }

    pub fn bridge_read_file(&self, machine_id: Id, path: &str) -> DomainResult<Option<String>> {
        let path = Self::folder_path(path)?;
        let state = self.bridge_state(machine_id)?;
        Ok(state.files.get(&path).cloned())
    }

    // ------------------------------------------------ invocation

    /// Invoke one of a Machine's agents (Mode B). The session
    /// runs as the pairing Member's delegate: Workspace acts
    /// are attributed to the holder, access is the holder's
    /// standing intersected with the Machine's catalogue, and
    /// whoever mentions the agent invokes it as the pairing
    /// Member's delegate — never as their own, and never wider.
    /// An offline Machine is a refusal naming the state;
    /// nothing is queued.
    pub fn invoke_local_agent(
        &self,
        ctx: &ActorContext,
        machine_id: Id,
        agent_kind: &str,
        instruction: &str,
        plan: Vec<PlannedCall>,
    ) -> DomainResult<AgentSession> {
        let machine = self.require_machine(ctx, machine_id)?;
        match machine.state {
            MachineState::Paused => {
                return Err(DomainError::unauthorised(
                    "the machine is paused; its agents cannot be invoked",
                ))
            }
            MachineState::Revoked => {
                return Err(DomainError::unauthorised(
                    "the machine is revoked; its agents cannot be invoked",
                ))
            }
            MachineState::Paired => {}
        }
        if !self.machine_online(machine_id)? {
            return Err(DomainError::unauthorised(
                "the machine is offline; the invocation is refused, not queued",
            ));
        }
        let agent = machine
            .agents
            .iter()
            .find(|a| a.kind == agent_kind)
            .ok_or_else(|| DomainError::not_found("that agent is not on this machine"))?;
        let mut session = self.invoke_agent(
            ctx,
            agent.credential_id,
            None,
            instruction,
            plan,
            None,
            None,
            Some(machine.permissions.clone()),
        )?;
        session.delegate_holder = Some(machine.owner_id);
        session.connection_ref = Some(format!("machine:{}", machine.id.to_hex()));
        let seq = session.transcript.len() as u64 + 1;
        session.transcript.push(TranscriptEntry {
            seq,
            kind: "delegation".to_string(),
            text: format!(
                "mode B delegate session: holder {} via machine {} ({})",
                machine.owner_id.to_hex(),
                machine.host_label,
                agent.kind
            ),
            at: self.now(),
        });
        self.save(crate::coll::AGENT_SESSIONS, &session.id.to_hex(), &session)?;
        Ok(session)
    }

    // ------------------------------------------- modes A and C

    /// Mode A: an external agent connects with a Member-issued
    /// protocol credential. The connection is recorded against
    /// the credential and its holder; the agent's acts already
    /// run through the protocol dispatcher under that
    /// credential.
    pub fn connect_protocol_agent(
        &self,
        ctx: &ActorContext,
        credential_id: Id,
        kind_label: &str,
    ) -> DomainResult<AgentConnection> {
        let _guard = self.write_guard();
        let credential: crate::ProtocolCredential = self
            .load(crate::coll::PROTOCOL_CREDENTIALS, &credential_id.to_hex())?
            .filter(|c: &crate::ProtocolCredential| c.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("credential not found"))?;
        if credential.state == crate::protocol::CredentialState::Revoked {
            return Err(DomainError::unauthorised("the credential is revoked"));
        }
        let connection = AgentConnection {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            kind_label: kind_label.to_string(),
            mode: "A".to_string(),
            holder_id: credential.holder_id,
            credential_id: Some(credential_id),
            machine_id: None,
            state: ConnectionState::Connected,
            created_at: self.now(),
        };
        self.save(
            crate::coll::AGENT_CONNECTIONS,
            &connection.id.to_hex(),
            &connection,
        )?;
        Ok(connection)
    }

    /// Revoke a connection: its credential stops working with
    /// it (revocation is total, whichever mode admitted it).
    pub fn revoke_connection(
        &self,
        ctx: &ActorContext,
        connection_id: Id,
    ) -> DomainResult<AgentConnection> {
        let mut connection: AgentConnection = self
            .load(crate::coll::AGENT_CONNECTIONS, &connection_id.to_hex())?
            .filter(|c: &AgentConnection| c.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("connection not found"))?;
        if let Some(credential_id) = connection.credential_id {
            // Mode B credentials belong to the Machine; revoking
            // one connection of a Machine goes through the
            // Machine. Modes A and C revoke directly.
            if connection.mode != "B" {
                self.revoke_credential(ctx, credential_id)?;
            }
        }
        connection.state = ConnectionState::Revoked;
        self.save(
            crate::coll::AGENT_CONNECTIONS,
            &connection.id.to_hex(),
            &connection,
        )?;
        Ok(connection)
    }

    /// Mode C: an agent as account holder. An administrator's
    /// deliberate act, audited as such: the agent gets its own
    /// account and credential, and its access is only what the
    /// Workspace grants that account — the operator's access
    /// never flows through it. Returns the connection and the
    /// account's credential secret, shown once at creation.
    pub fn create_agent_account(
        &self,
        ctx: &ActorContext,
        display_name: &str,
        scope: Scope,
    ) -> DomainResult<(AgentConnection, String)> {
        if ctx.role == Role::Member {
            return Err(DomainError::unauthorised(
                "creating an agent account is an administrator act",
            ));
        }
        let agent_id = self.new_id();
        self.open_agent_conversation(ctx, agent_id)?;
        let issued = self.issue_credential(
            ctx,
            agent_id,
            true,
            &format!("agent account: {display_name}"),
            scope,
            None,
        )?;
        let connection = AgentConnection {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            kind_label: display_name.to_string(),
            mode: "C".to_string(),
            holder_id: agent_id,
            credential_id: Some(issued.credential.id),
            machine_id: None,
            state: ConnectionState::Connected,
            created_at: self.now(),
        };
        self.save(
            crate::coll::AGENT_CONNECTIONS,
            &connection.id.to_hex(),
            &connection,
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "agent_account.created",
            "AgentConnection",
            &connection.id.to_hex(),
            "ok",
            None,
            Some(display_name.to_string()),
        )?;
        Ok((connection, issued.secret))
    }
}

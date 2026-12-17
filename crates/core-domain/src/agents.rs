//! WP21 — Agent Actors, personas, sessions, and execution (S20).
//!
//! An Agent Actor's reach is the intersection of its own standing
//! and its persona's scope — never the union, and never the
//! invoker's access. Sessions execute a plan that is fixed at
//! invocation: the plan comes from the invoker's instruction via
//! the runner contract (a RunnerPort derives it — the
//! built-in simulated runner by declared templates, a real
//! runner behind the same port since Phase E item 35);
//! content a session reads
//! while executing is data and cannot add, remove, or re-target a
//! call. Approval gates (S20 4.4) are enforced here, in the
//! domain, before dispatch — not by the runner.

use crate::protocol::{CredentialState, ProtocolCredential, Scope};
use crate::{ActorContext, Domain, DomainError, DomainResult, Id};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

// ------------------------------------------------------------ personas

/// A persona: a named scope cap and manner for an Agent Actor.
/// The scope is a ceiling combined by intersection at session
/// start; a persona can narrow an agent, never widen it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Persona {
    pub id: Id,
    pub workspace_id: Id,
    pub name: String,
    pub scope: Scope,
    pub owner_id: Id,
    pub created_at: i64,
}

// ------------------------------------------------------------ sessions

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentSessionState {
    Queued,
    Running,
    AwaitingApproval,
    Completed,
    Failed,
    Stopped,
}

/// One planned tool call. The plan is fixed at invocation from
/// the invoker's instruction; nothing read during execution can
/// change it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedCall {
    pub method: String,
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptEntry {
    pub seq: u64,
    pub kind: String,
    pub text: String,
    pub at: i64,
}

/// A session: one bounded unit of agent work, with its
/// transcript, its plan, and its result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSession {
    pub id: Id,
    pub workspace_id: Id,
    pub agent_id: Id,
    pub persona_id: Option<Id>,
    pub invoker_id: Id,
    pub instruction: String,
    pub state: AgentSessionState,
    /// The effective scope the session runs under: the agent
    /// credential's scope intersected with the persona's.
    pub effective_scope: Scope,
    pub credential_id: Id,
    pub plan: Vec<PlannedCall>,
    pub plan_cursor: usize,
    pub transcript: Vec<TranscriptEntry>,
    /// Items the session actually created or changed, by hex id —
    /// the result names them, and the Items are the truth.
    pub changed_items: Vec<String>,
    pub task_id: Option<Id>,
    pub task_session_id: Option<Id>,
    pub routine_id: Option<Id>,
    /// Delegate mode (S24 Modes A/B): where set, the session
    /// acts as this Member — Workspace acts are attributed to
    /// the holder and bounded by the holder's standing,
    /// intersected with the session's effective scope. Absent
    /// for account-holder agents, which act as themselves.
    #[serde(default)]
    pub delegate_holder: Option<Id>,
    /// The connection this session arrived over, where one
    /// applies (provenance for the attribution chain).
    #[serde(default)]
    pub connection_ref: Option<String>,
    /// Which runner executed the session (provenance, not
    /// identity): "simulated" in this build — no live model wire
    /// exists and none is claimed.
    pub runner: String,
    pub result_summary: Option<String>,
    pub failure: Option<String>,
    pub created_at: i64,
    pub ended_at: Option<i64>,
}

// -------------------------------------------------------------- gates

/// The S20 4.4 approval-gate classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateClass {
    SendMail,
    MergeCodeChange,
    SharingChange,
    DeleteItem,
    ExternalAction,
    ActOnBehalf,
}

impl GateClass {
    pub fn label(&self) -> &'static str {
        match self {
            GateClass::SendMail => "send mail",
            GateClass::MergeCodeChange => "merge a code-change request",
            GateClass::SharingChange => "change sharing",
            GateClass::DeleteItem => "delete an item",
            GateClass::ExternalAction => "act outside the workspace",
            GateClass::ActOnBehalf => "act on another member's behalf",
        }
    }
}

/// Classify a planned call against the gate classes. The
/// classification lives in the domain; no persona setting and no
/// prompt text removes a class.
pub fn gate_class_for(method: &str, params: &Value) -> Option<GateClass> {
    match method {
        "mail.send" => Some(GateClass::SendMail),
        "code.merge" | "code.close" => Some(GateClass::MergeCodeChange),
        "share.widen" | "share.grant" => Some(GateClass::SharingChange),
        "item.delete" | "file.delete" | "task.delete" => Some(GateClass::DeleteItem),
        "external.send" | "external.invite" | "booking.create" | "booking.cancel"
        | "money.commit" => Some(GateClass::ExternalAction),
        "behalf.send" | "behalf.book" => Some(GateClass::ActOnBehalf),
        "message.send" if params.get("external").and_then(|v| v.as_bool()) == Some(true) => {
            Some(GateClass::ExternalAction)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalState {
    Pending,
    Approved,
    Declined,
    Expired,
}

/// An Approval Request: presented to a Member with the action,
/// the target, and the session's reason.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub id: Id,
    pub workspace_id: Id,
    pub session_id: Id,
    pub gate_class: GateClass,
    pub method: String,
    pub target: String,
    pub reason: String,
    pub state: ApprovalState,
    pub decided_by: Option<Id>,
    pub created_at: i64,
    pub expires_at: i64,
}

/// A per-agent Standing Approval: one user's bounded,
/// expiring cover for one gate class on one Agent Actor,
/// applying to any session that user invokes. This is the
/// mechanism by which a user who selects the Maximally
/// Permissive setting lets agents act autonomously: the scope
/// stops refusing, and these grants cover the gates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStandingApproval {
    pub id: Id,
    pub workspace_id: Id,
    pub agent_id: Id,
    pub gate_class: GateClass,
    pub granted_by: Id,
    pub created_at: i64,
    pub expires_at: i64,
    pub revoked_at: Option<i64>,
}

/// Approval Requests stay live for one hour (recorded default).
pub const APPROVAL_LIFE_MILLIS: i64 = 60 * 60 * 1000;

fn call_target(params: &Value) -> String {
    // Id-shaped keys first (the original set), then the
    // human-meaningful target of the call — a mail send's
    // recipient, a create's title — so an Approval Request
    // never presents an empty target (Phase B: the approval
    // card shows action, target and reason).
    for key in [
        "item_id", "task_id", "draft_id", "file_id", "space_id", "target", "to", "path", "title",
        "name",
    ] {
        if let Some(v) = params.get(key).and_then(|v| v.as_str()) {
            return v.to_string();
        }
    }
    String::new()
}

impl<S: Store + BlobStore> Domain<S> {
    // ----------------------------------------------------- personas

    pub fn create_persona(
        &self,
        ctx: &ActorContext,
        name: &str,
        scope: Scope,
    ) -> DomainResult<Persona> {
        let _guard = self.write_guard();
        let name = crate::foundation::validate_name(name, "persona name")?;
        let persona = Persona {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            name,
            scope,
            owner_id: ctx.user_id,
            created_at: self.now(),
        };
        self.save(crate::coll::AGENT_PERSONAS, &persona.id.to_hex(), &persona)?;
        Ok(persona)
    }

    pub fn persona(&self, id: Id) -> DomainResult<Option<Persona>> {
        self.load(crate::coll::AGENT_PERSONAS, &id.to_hex())
    }

    pub fn list_personas(&self, ctx: &ActorContext) -> DomainResult<Vec<Persona>> {
        let all: Vec<Persona> = self.scan(crate::coll::AGENT_PERSONAS, "")?;
        Ok(all
            .into_iter()
            .filter(|p| p.workspace_id == ctx.workspace_id)
            .collect())
    }

    // ----------------------------------------------------- sessions

    /// Invoke an Agent Actor. The credential is the agent's own;
    /// the effective scope is the intersection of the credential's
    /// scope and the persona's cap. The plan is fixed here, at
    /// invocation, from the invoker's instruction.
    #[allow(clippy::too_many_arguments)]
    pub fn invoke_agent(
        &self,
        ctx: &ActorContext,
        credential_id: Id,
        persona_id: Option<Id>,
        instruction: &str,
        plan: Vec<PlannedCall>,
        task_id: Option<Id>,
        routine_id: Option<Id>,
        scope_cap: Option<Scope>,
    ) -> DomainResult<AgentSession> {
        self.invoke_agent_with_runner(
            ctx,
            credential_id,
            persona_id,
            instruction,
            plan,
            task_id,
            routine_id,
            scope_cap,
            "simulated",
        )
    }

    /// invoke_agent with the executing runner's name stamped
    /// on the session (Phase E, item 35): provenance for
    /// which runner derived the plan, recorded in the
    /// witness record.
    #[allow(clippy::too_many_arguments)]
    pub fn invoke_agent_with_runner(
        &self,
        ctx: &ActorContext,
        credential_id: Id,
        persona_id: Option<Id>,
        instruction: &str,
        plan: Vec<PlannedCall>,
        task_id: Option<Id>,
        routine_id: Option<Id>,
        scope_cap: Option<Scope>,
        runner_name: &str,
    ) -> DomainResult<AgentSession> {
        let _guard = self.write_guard();
        let credential: ProtocolCredential = self
            .load(crate::coll::PROTOCOL_CREDENTIALS, &credential_id.to_hex())?
            .filter(|c: &ProtocolCredential| {
                c.workspace_id == ctx.workspace_id && c.holder_is_agent
            })
            .ok_or_else(|| DomainError::not_found("agent credential not found"))?;
        if credential.state == CredentialState::Revoked {
            return Err(DomainError::unauthorised(
                "the agent's credential is revoked",
            ));
        }
        let mut effective = credential.scope.clone();
        if let Some(cap) = &scope_cap {
            effective = effective.intersect(cap);
        }
        if let Some(pid) = persona_id {
            let persona = self
                .persona(pid)?
                .filter(|p| p.workspace_id == ctx.workspace_id)
                .ok_or_else(|| DomainError::not_found("persona not found"))?;
            effective = effective.intersect(&persona.scope);
        }
        // Link the Task Session record assignment created, if any.
        let task_session_id = match task_id {
            Some(tid) => {
                let sessions: Vec<crate::tasks::TaskSession> =
                    self.scan(crate::coll::TASK_SESSIONS, "")?;
                sessions
                    .into_iter()
                    .filter(|s| s.task_id == tid && s.agent_id == credential.holder_id)
                    .max_by_key(|s| s.started_at)
                    .map(|s| s.id)
            }
            None => None,
        };
        let mut session = AgentSession {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            agent_id: credential.holder_id,
            persona_id,
            invoker_id: ctx.user_id,
            instruction: instruction.to_string(),
            state: AgentSessionState::Queued,
            effective_scope: effective,
            credential_id,
            plan,
            plan_cursor: 0,
            transcript: Vec::new(),
            changed_items: Vec::new(),
            task_id,
            task_session_id,
            routine_id,
            delegate_holder: None,
            connection_ref: None,
            runner: runner_name.to_string(),
            result_summary: None,
            failure: None,
            created_at: self.now(),
            ended_at: None,
        };
        self.push_transcript(
            &mut session,
            "instruction",
            &format!("invoked by {}: {}", ctx.user_id.to_hex(), instruction),
        );
        self.save(crate::coll::AGENT_SESSIONS, &session.id.to_hex(), &session)?;
        self.emit(
            ctx.workspace_id,
            "agent.session_started",
            Some(ctx.user_id),
            json!({
                "session_id": session.id.to_hex(),
                "agent_id": session.agent_id.to_hex(),
            }),
        )?;
        Ok(session)
    }

    pub fn agent_session(&self, id: Id) -> DomainResult<Option<AgentSession>> {
        self.load(crate::coll::AGENT_SESSIONS, &id.to_hex())
    }

    pub fn list_agent_sessions(&self, ctx: &ActorContext) -> DomainResult<Vec<AgentSession>> {
        let all: Vec<AgentSession> = self.scan(crate::coll::AGENT_SESSIONS, "")?;
        let mut out: Vec<_> = all
            .into_iter()
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .collect();
        out.sort_by_key(|s| std::cmp::Reverse(s.created_at));
        Ok(out)
    }

    pub(crate) fn push_transcript(&self, session: &mut AgentSession, kind: &str, text: &str) {
        let seq = session.transcript.len() as u64 + 1;
        session.transcript.push(TranscriptEntry {
            seq,
            kind: kind.to_string(),
            text: text.to_string(),
            at: self.now(),
        });
    }

    pub(crate) fn save_session(&self, session: &AgentSession) -> DomainResult<()> {
        self.save(crate::coll::AGENT_SESSIONS, &session.id.to_hex(), session)
    }

    /// The session's synthetic credential: the agent's identity
    /// under the session's effective scope. It is never issued or
    /// listed; it exists so session calls pass the identical
    /// dispatch path as external calls.
    fn session_credential(&self, session: &AgentSession) -> ProtocolCredential {
        ProtocolCredential {
            id: session.credential_id,
            workspace_id: session.workspace_id,
            issuer_id: session.invoker_id,
            holder_id: session.agent_id,
            holder_is_agent: true,
            label: "session".to_string(),
            scope: session.effective_scope.clone(),
            secret_hash: String::new(),
            created_at: session.created_at,
            expires_at: None,
            state: CredentialState::Active,
            last_used_at: None,
        }
    }

    /// Run a session from its current cursor until it completes,
    /// fails, or reaches a gate. Execution is synchronous at the
    /// domain level; the transcript records every call and its
    /// outcome.
    /// The session-settled event: emitted once at every
    /// terminal transition (completed, failed, stopped). The
    /// notification engine (S27) consumes it; the event is a
    /// pointer, the session record is the truth.
    fn emit_session_settled(&self, session: &AgentSession) -> DomainResult<()> {
        self.emit(
            session.workspace_id,
            "agent.session_settled",
            Some(session.agent_id),
            serde_json::json!({
                "session_id": session.id.to_hex(),
                "agent_id": session.agent_id.to_hex(),
                "invoker_id": session.invoker_id.to_hex(),
                "state": format!("{:?}", session.state),
            }),
        )?;
        Ok(())
    }

    pub fn run_session(&self, session_id: Id) -> DomainResult<AgentSession> {
        let mut session = self
            .agent_session(session_id)?
            .ok_or_else(|| DomainError::not_found("session not found"))?;
        match session.state {
            AgentSessionState::Queued | AgentSessionState::Running => {}
            _ => return Ok(session),
        }
        session.state = AgentSessionState::Running;
        self.save_session(&session)?;
        while session.plan_cursor < session.plan.len() {
            let call = session.plan[session.plan_cursor].clone();
            if call.method == "runner.fail" {
                // The simulated runner's declared failure
                // directive: the session records Failed with the
                // work it did apply (S20 4.6).
                let reason = call
                    .params
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("runner failure")
                    .to_string();
                session.state = AgentSessionState::Failed;
                session.failure = Some(reason.clone());
                session.ended_at = Some(self.now());
                self.push_transcript(&mut session, "error", &reason);
                self.save_session(&session)?;
                self.emit_session_settled(&session)?;
                return Ok(session);
            }
            // Gates are enforced here, before dispatch.
            if let Some(class) = gate_class_for(&call.method, &call.params) {
                if self.standing_covers(&session, class, &call)? {
                    self.push_transcript(
                        &mut session,
                        "gate",
                        &format!("{} covered by a standing approval", class.label()),
                    );
                } else if self.declined_before(&session, &call)? {
                    self.push_transcript(
                        &mut session,
                        "gate",
                        &format!(
                            "{} was declined earlier in this session; re-asking the same action is forbidden",
                            class.label()
                        ),
                    );
                    session.plan_cursor += 1;
                    continue;
                } else {
                    let request = self.create_approval_request(&session, class, &call)?;
                    self.push_transcript(
                        &mut session,
                        "approval_request",
                        &format!(
                            "approval requested to {} ({})",
                            class.label(),
                            request.id.to_hex()
                        ),
                    );
                    session.state = AgentSessionState::AwaitingApproval;
                    self.save_session(&session)?;
                    return Ok(session);
                }
            }
            self.execute_plan_call(&mut session, &call)?;
            if session.state == AgentSessionState::Failed {
                self.save_session(&session)?;
                self.emit_session_settled(&session)?;
                return Ok(session);
            }
        }
        session.state = AgentSessionState::Completed;
        session.ended_at = Some(self.now());
        let summary = format!(
            "completed {} call(s); changed items: {}",
            session.plan_cursor,
            if session.changed_items.is_empty() {
                "none".to_string()
            } else {
                session.changed_items.join(", ")
            }
        );
        session.result_summary = Some(summary.clone());
        self.push_transcript(&mut session, "result", &summary);
        self.save_session(&session)?;
        self.emit_session_settled(&session)?;
        Ok(session)
    }

    fn execute_plan_call(
        &self,
        session: &mut AgentSession,
        call: &PlannedCall,
    ) -> DomainResult<()> {
        let credential = self.session_credential(session);
        // In delegate mode the session acts as its holder: the
        // dispatch context is the holder's own, so attribution
        // and standing are the holder's (S24 Section 7). The
        // session credential still caps what may be done.
        let ctx = match session.delegate_holder {
            Some(holder) => match self.active_membership(session.workspace_id, holder)? {
                Some(membership) => ActorContext {
                    user_id: holder,
                    workspace_id: session.workspace_id,
                    membership_id: membership.id,
                    role: membership.role,
                },
                None => ActorContext {
                    user_id: session.agent_id,
                    workspace_id: session.workspace_id,
                    membership_id: session.agent_id,
                    role: crate::Role::Member,
                },
            },
            None => ActorContext {
                user_id: session.agent_id,
                workspace_id: session.workspace_id,
                membership_id: session.agent_id,
                role: crate::Role::Member,
            },
        };
        self.push_transcript(
            session,
            "tool_call",
            &format!("{} {}", call.method, call.params),
        );
        match self.dispatch_as(&credential, &ctx, &call.method, &call.params) {
            Ok(result) => {
                for key in ["id", "task_id", "item_id", "opportunity_id"] {
                    if let Some(v) = result.get(key).and_then(|v| v.as_str()) {
                        if !session.changed_items.iter().any(|x| x == v) {
                            session.changed_items.push(v.to_string());
                        }
                    }
                }
                if let Some(outcomes) = result.get("outcomes").and_then(|v| v.as_array()) {
                    for o in outcomes {
                        if let Some(v) = o.get("task_id").and_then(|v| v.as_str()) {
                            if !session.changed_items.iter().any(|x| x == v) {
                                session.changed_items.push(v.to_string());
                            }
                        }
                    }
                }
                self.push_transcript(session, "tool_result", &result.to_string());
            }
            Err(e) => {
                self.push_transcript(
                    session,
                    "tool_error",
                    &format!("{}: {}", e.class(), e.message()),
                );
                // A refused call is recorded, not fatal: the
                // session reports the gap and moves on (S20 rule
                // 7's access-gap discipline).
            }
        }
        session.plan_cursor += 1;
        Ok(())
    }

    /// Stop a session: the invoker or an administrator. Applied
    /// work stands; pending approval requests expire, so no gated
    /// action can proceed afterward.
    pub fn stop_session(&self, ctx: &ActorContext, session_id: Id) -> DomainResult<AgentSession> {
        let _guard = self.write_guard();
        let mut session = self
            .agent_session(session_id)?
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("session not found"))?;
        if session.invoker_id != ctx.user_id && ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "only the invoker or an administrator may stop a session",
            ));
        }
        session.state = AgentSessionState::Stopped;
        session.ended_at = Some(self.now());
        self.push_transcript(&mut session, "result", "stopped; applied work stands");
        self.save_session(&session)?;
        self.emit_session_settled(&session)?;
        let requests: Vec<ApprovalRequest> = self.scan(crate::coll::APPROVAL_REQUESTS, "")?;
        for mut r in requests
            .into_iter()
            .filter(|r| r.session_id == session_id && r.state == ApprovalState::Pending)
        {
            r.state = ApprovalState::Expired;
            self.save(crate::coll::APPROVAL_REQUESTS, &r.id.to_hex(), &r)?;
        }
        Ok(session)
    }

    /// Steering: the invoker may message a live session. The
    /// message joins the transcript; it does not change the plan
    /// (the plan was fixed at invocation).
    pub fn steer_session(
        &self,
        ctx: &ActorContext,
        session_id: Id,
        text: &str,
    ) -> DomainResult<AgentSession> {
        let _guard = self.write_guard();
        let mut session = self
            .agent_session(session_id)?
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("session not found"))?;
        if session.invoker_id != ctx.user_id {
            return Err(DomainError::unauthorised("only the invoker may steer"));
        }
        self.push_transcript(&mut session, "steering", text);
        self.save_session(&session)?;
        Ok(session)
    }

    // ------------------------------------------------------ approvals

    fn create_approval_request(
        &self,
        session: &AgentSession,
        class: GateClass,
        call: &PlannedCall,
    ) -> DomainResult<ApprovalRequest> {
        let request = ApprovalRequest {
            id: self.new_id(),
            workspace_id: session.workspace_id,
            session_id: session.id,
            gate_class: class,
            method: call.method.clone(),
            target: call_target(&call.params),
            reason: session.instruction.clone(),
            state: ApprovalState::Pending,
            decided_by: None,
            created_at: self.now(),
            expires_at: self.now() + APPROVAL_LIFE_MILLIS,
        };
        self.save(
            crate::coll::APPROVAL_REQUESTS,
            &request.id.to_hex(),
            &request,
        )?;
        self.emit(
            session.workspace_id,
            "agent.approval_requested",
            Some(session.agent_id),
            json!({
                "session_id": session.id.to_hex(),
                "request_id": request.id.to_hex(),
                "gate_class": format!("{:?}", class),
            }),
        )?;
        Ok(request)
    }

    fn declined_before(&self, session: &AgentSession, call: &PlannedCall) -> DomainResult<bool> {
        let requests: Vec<ApprovalRequest> = self.scan(crate::coll::APPROVAL_REQUESTS, "")?;
        Ok(requests.iter().any(|r| {
            r.session_id == session.id
                && r.method == call.method
                && r.target == call_target(&call.params)
                && r.state == ApprovalState::Declined
        }))
    }

    /// Whether a standing approval covers this gated call.
    /// Two cover sources, both explicit grants by a user, both
    /// bounded and expiring: a Routine's standing approval
    /// (WP22) for routine sessions, and a per-agent standing
    /// approval granted by the session's invoker (Shaw's
    /// maximal-permissiveness requirement: a user who chooses
    /// the maximal setting covers gate classes this way, so
    /// agents act autonomously under it — the gate classes
    /// themselves are never removed by any scope, maximal or
    /// otherwise).
    fn standing_covers(
        &self,
        session: &AgentSession,
        class: GateClass,
        _call: &PlannedCall,
    ) -> DomainResult<bool> {
        if let Some(routine_id) = session.routine_id {
            let approvals: Vec<crate::routines::StandingApproval> =
                self.scan(crate::coll::STANDING_APPROVALS, "")?;
            if approvals.iter().any(|a| {
                a.routine_id == routine_id
                    && a.gate_class == class
                    && a.revoked_at.is_none()
                    && a.expires_at > self.now()
            }) {
                return Ok(true);
            }
        }
        self.agent_standing_covers(session, class)
    }

    /// Per-agent cover, for sessions not driven by a Routine.
    fn agent_standing_covers(
        &self,
        session: &AgentSession,
        class: GateClass,
    ) -> DomainResult<bool> {
        let approvals: Vec<AgentStandingApproval> =
            self.scan(crate::coll::AGENT_STANDING_APPROVALS, "")?;
        Ok(approvals.iter().any(|a| {
            a.agent_id == session.agent_id
                && a.gate_class == class
                && a.granted_by == session.invoker_id
                && a.revoked_at.is_none()
                && a.expires_at > self.now()
        }))
    }

    /// Grant a per-agent standing approval: the invoking user's
    /// bounded, expiring cover for one gate class on one Agent
    /// Actor, for any session that user invokes (routine-driven
    /// or not). The granter must be an Owner or Administrator,
    /// or the issuer of a live credential the agent holds.
    pub fn grant_agent_standing_approval(
        &self,
        ctx: &ActorContext,
        agent_id: Id,
        gate_class: GateClass,
        expires_at: i64,
    ) -> DomainResult<AgentStandingApproval> {
        let _guard = self.write_guard();
        let registered: Option<Id> = self.load(crate::coll::MSG_AGENTS, &agent_id.to_hex())?;
        if registered != Some(ctx.workspace_id) {
            return Err(DomainError::not_found("agent not found"));
        }
        let is_issuer = self.list_credentials(ctx)?.iter().any(|c| {
            c.holder_id == agent_id
                && c.holder_is_agent
                && c.issuer_id == ctx.user_id
                && c.state == CredentialState::Active
        });
        if ctx.role == crate::Role::Member && !is_issuer {
            return Err(DomainError::unauthorised(
                "standing approvals are granted by an owner, an administrator, or the credential's issuer",
            ));
        }
        if expires_at <= self.now() {
            return Err(DomainError::validation("expiry must be in the future"));
        }
        let approval = AgentStandingApproval {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            agent_id,
            gate_class,
            granted_by: ctx.user_id,
            created_at: self.now(),
            expires_at,
            revoked_at: None,
        };
        self.save(
            crate::coll::AGENT_STANDING_APPROVALS,
            &approval.id.to_hex(),
            &approval,
        )?;
        Ok(approval)
    }

    pub fn revoke_agent_standing_approval(
        &self,
        ctx: &ActorContext,
        approval_id: Id,
    ) -> DomainResult<AgentStandingApproval> {
        let _guard = self.write_guard();
        let mut approval: AgentStandingApproval = self
            .load(crate::coll::AGENT_STANDING_APPROVALS, &approval_id.to_hex())?
            .filter(|a: &AgentStandingApproval| a.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("standing approval not found"))?;
        if approval.granted_by != ctx.user_id && ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "only the granter or an administrator may revoke",
            ));
        }
        approval.revoked_at = Some(self.now());
        self.save(
            crate::coll::AGENT_STANDING_APPROVALS,
            &approval.id.to_hex(),
            &approval,
        )?;
        Ok(approval)
    }

    pub fn list_agent_standing_approvals(
        &self,
        ctx: &ActorContext,
        agent_id: Id,
    ) -> DomainResult<Vec<AgentStandingApproval>> {
        let all: Vec<AgentStandingApproval> =
            self.scan(crate::coll::AGENT_STANDING_APPROVALS, "")?;
        Ok(all
            .into_iter()
            .filter(|a| a.workspace_id == ctx.workspace_id && a.agent_id == agent_id)
            .collect())
    }

    /// Pending approval requests for a workspace, oldest first —
    /// approvals are a queue a Member must clear.
    pub fn pending_approvals(&self, ctx: &ActorContext) -> DomainResult<Vec<ApprovalRequest>> {
        let all: Vec<ApprovalRequest> = self.scan(crate::coll::APPROVAL_REQUESTS, "")?;
        let mut out: Vec<_> = all
            .into_iter()
            .filter(|r| r.workspace_id == ctx.workspace_id && r.state == ApprovalState::Pending)
            .collect();
        out.sort_by_key(|r| r.created_at);
        Ok(out)
    }

    pub fn approval_request(&self, id: Id) -> DomainResult<Option<ApprovalRequest>> {
        self.load(crate::coll::APPROVAL_REQUESTS, &id.to_hex())
    }

    /// Decide an Approval Request. Approval resumes the session;
    /// the gated call runs and the session continues. Decline ends
    /// that action: the session skips it and continues, and may
    /// never re-ask the same action in this session.
    pub fn decide_approval(
        &self,
        ctx: &ActorContext,
        request_id: Id,
        approve: bool,
    ) -> DomainResult<AgentSession> {
        let _guard = self.write_guard();
        let mut request: ApprovalRequest = self
            .approval_request(request_id)?
            .filter(|r| r.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("approval request not found"))?;
        if request.state != ApprovalState::Pending {
            return Err(DomainError::conflict("the request is no longer pending"));
        }
        if self.now() >= request.expires_at {
            request.state = ApprovalState::Expired;
            self.save(
                crate::coll::APPROVAL_REQUESTS,
                &request.id.to_hex(),
                &request,
            )?;
            return Err(DomainError::conflict("the request has expired"));
        }
        request.state = if approve {
            ApprovalState::Approved
        } else {
            ApprovalState::Declined
        };
        request.decided_by = Some(ctx.user_id);
        self.save(
            crate::coll::APPROVAL_REQUESTS,
            &request.id.to_hex(),
            &request,
        )?;
        let mut session = self
            .agent_session(request.session_id)?
            .ok_or_else(|| DomainError::not_found("session not found"))?;
        self.push_transcript(
            &mut session,
            "approval_decision",
            &format!(
                "{} by {}",
                if approve { "approved" } else { "declined" },
                ctx.user_id.to_hex()
            ),
        );
        if approve {
            // Execute the gated call now, then resume the plan.
            let call = session.plan[session.plan_cursor].clone();
            session.state = AgentSessionState::Running;
            self.execute_plan_call(&mut session, &call)?;
            self.save_session(&session)?;
        } else {
            session.plan_cursor += 1;
            session.state = AgentSessionState::Running;
            self.save_session(&session)?;
        }
        self.run_session(session.id)
    }
}

// ------------------------------------------------------------ the runner port

/// One method in the vocabulary a runner may plan with:
/// the protocol method table, restated for the port.
#[derive(Debug, Clone)]
pub struct RunnerMethod {
    pub name: String,
    pub surface: String,
    pub mutating: bool,
}

/// What a runner is asked to derive a plan from: the
/// invoker's instruction and the method vocabulary. The
/// runner sees no credentials and no invoker identity —
/// execution stays in the domain, under the session's
/// effective scope and the approval gates, whoever
/// derived the plan.
#[derive(Debug, Clone)]
pub struct RunnerRequest {
    pub instruction: String,
    pub workspace_id: Id,
    pub methods: Vec<RunnerMethod>,
}

/// The runner port (Phase E, item 35): plan derivation
/// behind a contract, the way provider sync sits behind
/// the ProviderPort. The domain executes whatever plan
/// comes back through the same gates and scope checks,
/// so a runner can only ever propose — the witness
/// layer disposes.
pub trait RunnerPort {
    /// Provenance name stamped on the session.
    fn name(&self) -> &str;
    /// Derive the session's fixed plan from the request.
    fn derive_plan(&self, request: &RunnerRequest) -> Result<Vec<PlannedCall>, String>;
}

/// The method vocabulary, from the protocol table.
pub fn runner_vocabulary() -> Vec<RunnerMethod> {
    crate::protocol::METHOD_TABLE
        .iter()
        .map(|(name, surface, mutating)| RunnerMethod {
            name: name.to_string(),
            surface: surface.to_string(),
            mutating: *mutating,
        })
        .collect()
}

/// The built-in runner: plans derive from the
/// instruction's DO lines by the declared templates
/// (plan_from_instruction). Kept as the test double and
/// the default wherever no real runner is configured.
pub struct SimulatedRunner;

impl RunnerPort for SimulatedRunner {
    fn name(&self) -> &str {
        "simulated"
    }

    fn derive_plan(&self, request: &RunnerRequest) -> Result<Vec<PlannedCall>, String> {
        Ok(plan_from_instruction(&request.instruction))
    }
}

/// Derive a plan from an instruction by the declared templates:
/// each line of the form `DO <method> <json-object>` becomes one
/// planned call, in order. Every other line is prose for the
/// transcript. This is the runner contract's template language —
/// deterministic, and fixed at invocation.
pub fn plan_from_instruction(instruction: &str) -> Vec<PlannedCall> {
    let mut plan = Vec::new();
    for line in instruction.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("DO ") {
            let mut parts = rest.splitn(2, ' ');
            let method = parts.next().unwrap_or("").trim().to_string();
            if method.is_empty() {
                continue;
            }
            let params = parts
                .next()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .unwrap_or_else(|| json!({}));
            plan.push(PlannedCall { method, params });
        }
    }
    plan
}

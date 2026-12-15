//! WP22 — Routines: scheduled and event-triggered agent work
//! (S21). A Routine is owner + instruction + persona + trigger +
//! grant. It starts enabled, its run history belongs to its
//! owner, its sessions run under grant ∩ persona ∩ credential
//! scope, and its gates hold unless a bounded, expiring Standing
//! Approval covers the step. Three consecutive failed runs
//! disable a Routine (the pass's own test value); an
//! administrator's kill switch can disable any Routine at once.

use crate::agents::{AgentSession, PlannedCall};
use crate::protocol::Scope;
use crate::{ActorContext, Domain, DomainError, DomainResult, Id};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};

// ------------------------------------------------------------- triggers

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Trigger {
    Schedule {
        interval_millis: i64,
        next_run_at: i64,
    },
    /// A domain-event trigger. `object_id` narrows the trigger to
    /// events about one Object or Item — the graft's G8 surface:
    /// a generated Object's record events are domain events like
    /// any standard one, indistinguishable in kind.
    Event {
        event_kind: String,
        object_id: Option<Id>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Routine {
    pub id: Id,
    pub workspace_id: Id,
    pub owner_id: Id,
    pub name: String,
    pub instruction: String,
    pub persona_id: Option<Id>,
    pub credential_id: Id,
    /// The grant: a scope cap the owner gives this Routine. Its
    /// sessions run under grant ∩ persona ∩ credential.
    pub grant_scope: Scope,
    pub trigger: Trigger,
    pub enabled: bool,
    pub disabled_reason: Option<String>,
    pub consecutive_failures: u32,
    /// Event-trigger watermark: the last event sequence this
    /// Routine has consumed.
    pub event_watermark: u64,
    pub created_at: i64,
    pub last_run_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoutineRunState {
    Completed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutineRun {
    pub id: Id,
    pub workspace_id: Id,
    pub routine_id: Id,
    pub session_id: Option<Id>,
    pub trigger_kind: String,
    pub state: RoutineRunState,
    pub summary: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
}

/// A Standing Approval: a Member's bounded, expiring cover for
/// one gate class on one Routine. Without one, a Routine's gates
/// hold at 3 a.m. exactly as at noon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StandingApproval {
    pub id: Id,
    pub workspace_id: Id,
    pub routine_id: Id,
    pub gate_class: crate::agents::GateClass,
    pub granted_by: Id,
    pub created_at: i64,
    pub expires_at: i64,
    pub revoked_at: Option<i64>,
}

/// Consecutive failures that disable a Routine (the pass's own
/// test value, stated rather than left implicit).
pub const FAILURE_THRESHOLD: u32 = 3;
/// Standing approvals expiring within this window are warned
/// about (one day).
pub const EXPIRY_WARNING_MILLIS: i64 = 24 * 60 * 60 * 1000;

impl<S: Store + BlobStore> Domain<S> {
    #[allow(clippy::too_many_arguments)]
    pub fn create_routine(
        &self,
        ctx: &ActorContext,
        name: &str,
        instruction: &str,
        persona_id: Option<Id>,
        credential_id: Id,
        grant_scope: Scope,
        trigger: Trigger,
    ) -> DomainResult<Routine> {
        let _guard = self.write_guard();
        let name = crate::foundation::validate_name(name, "routine name")?;
        if instruction.trim().is_empty() {
            return Err(DomainError::validation("a routine needs an instruction"));
        }
        // The watermark starts at the current event head: a new
        // Routine never fires for events that predate it.
        let events: Vec<crate::DomainEvent> = self.scan("events", "")?;
        let watermark = events.iter().map(|e| e.seq).max().unwrap_or(0);
        let routine = Routine {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            owner_id: ctx.user_id,
            name,
            instruction: instruction.to_string(),
            persona_id,
            credential_id,
            grant_scope,
            trigger,
            enabled: true, // start-enabled
            disabled_reason: None,
            consecutive_failures: 0,
            event_watermark: watermark,
            created_at: self.now(),
            last_run_at: None,
        };
        self.save(crate::coll::ROUTINES, &routine.id.to_hex(), &routine)?;
        Ok(routine)
    }

    pub fn routine(&self, id: Id) -> DomainResult<Option<Routine>> {
        self.load(crate::coll::ROUTINES, &id.to_hex())
    }

    fn require_routine(&self, ctx: &ActorContext, id: Id) -> DomainResult<Routine> {
        self.routine(id)?
            .filter(|r| r.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("routine not found"))
    }

    pub fn list_routines(&self, ctx: &ActorContext) -> DomainResult<Vec<Routine>> {
        let all: Vec<Routine> = self.scan(crate::coll::ROUTINES, "")?;
        Ok(all
            .into_iter()
            .filter(|r| r.workspace_id == ctx.workspace_id && r.owner_id == ctx.user_id)
            .collect())
    }

    pub fn set_routine_enabled(
        &self,
        ctx: &ActorContext,
        routine_id: Id,
        enabled: bool,
    ) -> DomainResult<Routine> {
        let _guard = self.write_guard();
        let mut routine = self.require_routine(ctx, routine_id)?;
        if routine.owner_id != ctx.user_id {
            return Err(DomainError::unauthorised(
                "only the owner may toggle a routine",
            ));
        }
        routine.enabled = enabled;
        if enabled {
            routine.disabled_reason = None;
            routine.consecutive_failures = 0;
        }
        self.save(crate::coll::ROUTINES, &routine.id.to_hex(), &routine)?;
        Ok(routine)
    }

    /// The administrator kill switch: any administrator may
    /// disable any Routine in the workspace, at once.
    pub fn admin_disable_routine(
        &self,
        ctx: &ActorContext,
        routine_id: Id,
    ) -> DomainResult<Routine> {
        let _guard = self.write_guard();
        if ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "the kill switch is an administrator's",
            ));
        }
        let mut routine = self.require_routine(ctx, routine_id)?;
        routine.enabled = false;
        routine.disabled_reason = Some("disabled by an administrator".to_string());
        self.save(crate::coll::ROUTINES, &routine.id.to_hex(), &routine)?;
        Ok(routine)
    }

    // ------------------------------------------------ standing approvals

    pub fn grant_standing_approval(
        &self,
        ctx: &ActorContext,
        routine_id: Id,
        gate_class: crate::agents::GateClass,
        expires_at: i64,
    ) -> DomainResult<StandingApproval> {
        let _guard = self.write_guard();
        let routine = self.require_routine(ctx, routine_id)?;
        if routine.owner_id != ctx.user_id {
            return Err(DomainError::unauthorised(
                "only the routine's owner may grant a standing approval",
            ));
        }
        if expires_at <= self.now() {
            return Err(DomainError::validation("expiry must be in the future"));
        }
        let approval = StandingApproval {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            routine_id,
            gate_class,
            granted_by: ctx.user_id,
            created_at: self.now(),
            expires_at,
            revoked_at: None,
        };
        self.save(
            crate::coll::STANDING_APPROVALS,
            &approval.id.to_hex(),
            &approval,
        )?;
        Ok(approval)
    }

    pub fn revoke_standing_approval(
        &self,
        ctx: &ActorContext,
        approval_id: Id,
    ) -> DomainResult<StandingApproval> {
        let _guard = self.write_guard();
        let mut approval: StandingApproval = self
            .load(crate::coll::STANDING_APPROVALS, &approval_id.to_hex())?
            .filter(|a: &StandingApproval| a.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("standing approval not found"))?;
        approval.revoked_at = Some(self.now());
        self.save(
            crate::coll::STANDING_APPROVALS,
            &approval.id.to_hex(),
            &approval,
        )?;
        Ok(approval)
    }

    /// Standing approvals expiring within the warning window —
    /// the expiry warnings the owner sees before cover lapses.
    /// All standing approvals recorded for one Routine,
    /// newest first (Phase B: the Routines surface's cover
    /// list; the warnings list below is the expiring subset
    /// across the workspace).
    pub fn list_routine_standing_approvals(
        &self,
        ctx: &ActorContext,
        routine_id: Id,
    ) -> DomainResult<Vec<StandingApproval>> {
        let _ = self.require_routine(ctx, routine_id)?;
        let all: Vec<StandingApproval> = self.scan(crate::coll::STANDING_APPROVALS, "")?;
        let mut out: Vec<_> = all
            .into_iter()
            .filter(|a| a.routine_id == routine_id)
            .collect();
        out.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        Ok(out)
    }

    pub fn standing_approval_warnings(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<Vec<StandingApproval>> {
        let all: Vec<StandingApproval> = self.scan(crate::coll::STANDING_APPROVALS, "")?;
        let horizon = self.now() + EXPIRY_WARNING_MILLIS;
        Ok(all
            .into_iter()
            .filter(|a| {
                a.workspace_id == ctx.workspace_id
                    && a.granted_by == ctx.user_id
                    && a.revoked_at.is_none()
                    && a.expires_at > self.now()
                    && a.expires_at <= horizon
            })
            .collect())
    }

    // ------------------------------------------------------------ runs

    /// Execute one run of a Routine now: build the session under
    /// grant ∩ persona ∩ credential and run it. The run record
    /// and the failure counter are updated from the session's
    /// actual outcome.
    pub fn run_routine(
        &self,
        ctx: &ActorContext,
        routine_id: Id,
        trigger_kind: &str,
    ) -> DomainResult<RoutineRun> {
        let routine = self.require_routine(ctx, routine_id)?;
        let started = self.now();
        if !routine.enabled {
            let run = RoutineRun {
                id: self.new_id(),
                workspace_id: ctx.workspace_id,
                routine_id,
                session_id: None,
                trigger_kind: trigger_kind.to_string(),
                state: RoutineRunState::Skipped,
                summary: "routine is disabled".to_string(),
                started_at: started,
                ended_at: Some(started),
            };
            self.save(crate::coll::ROUTINE_RUNS, &run.id.to_hex(), &run)?;
            return Ok(run);
        }
        let plan: Vec<PlannedCall> = crate::agents::plan_from_instruction(&routine.instruction);
        let session = self.invoke_agent(
            ctx,
            routine.credential_id,
            routine.persona_id,
            &routine.instruction,
            plan,
            None,
            Some(routine_id),
            Some(routine.grant_scope.clone()),
        )?;
        let session = self.run_session(session.id)?;
        self.finish_run(ctx, &routine, session, trigger_kind, started)
    }

    fn finish_run(
        &self,
        ctx: &ActorContext,
        routine: &Routine,
        session: AgentSession,
        trigger_kind: &str,
        started: i64,
    ) -> DomainResult<RoutineRun> {
        let failed = session.state == crate::agents::AgentSessionState::Failed;
        let run = RoutineRun {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            routine_id: routine.id,
            session_id: Some(session.id),
            trigger_kind: trigger_kind.to_string(),
            state: if failed {
                RoutineRunState::Failed
            } else {
                RoutineRunState::Completed
            },
            summary: session
                .result_summary
                .clone()
                .or_else(|| session.failure.clone())
                .unwrap_or_else(|| format!("session ended as {:?}", session.state)),
            started_at: started,
            ended_at: Some(self.now()),
        };
        self.save(crate::coll::ROUTINE_RUNS, &run.id.to_hex(), &run)?;
        // The run-finished event: the notification engine (S27)
        // carries the routine-run classes from it.
        self.emit(
            ctx.workspace_id,
            if failed {
                "routine.run_failed"
            } else {
                "routine.run_finished"
            },
            None,
            serde_json::json!({
                "routine_id": routine.id.to_hex(),
                "run_id": run.id.to_hex(),
                "owner_id": routine.owner_id.to_hex(),
                "session_id": session.id.to_hex(),
            }),
        )?;
        let mut updated = routine.clone();
        updated.last_run_at = Some(self.now());
        if failed {
            updated.consecutive_failures += 1;
            if updated.consecutive_failures >= FAILURE_THRESHOLD {
                updated.enabled = false;
                updated.disabled_reason = Some(format!(
                    "disabled after {FAILURE_THRESHOLD} consecutive failed runs"
                ));
            }
        } else {
            updated.consecutive_failures = 0;
        }
        self.save(crate::coll::ROUTINES, &updated.id.to_hex(), &updated)?;
        Ok(run)
    }

    /// Fire every due schedule Routine owned by the context's
    /// member. Catch-up is once: however many intervals were
    /// missed, a due Routine runs once and its next run is set
    /// from now.
    pub fn tick_routines(&self, ctx: &ActorContext) -> DomainResult<Vec<RoutineRun>> {
        let mut runs = Vec::new();
        for routine in self.list_routines(ctx)? {
            if !routine.enabled {
                continue;
            }
            if let Trigger::Schedule {
                interval_millis,
                next_run_at,
            } = routine.trigger
            {
                if self.now() >= next_run_at {
                    let run = self.run_routine(ctx, routine.id, "schedule")?;
                    let mut updated = self.require_routine(ctx, routine.id)?;
                    updated.trigger = Trigger::Schedule {
                        interval_millis,
                        next_run_at: self.now() + interval_millis,
                    };
                    self.save(crate::coll::ROUTINES, &updated.id.to_hex(), &updated)?;
                    runs.push(run);
                }
            }
        }
        Ok(runs)
    }

    /// Consume domain events for one event-triggered Routine.
    /// Matching events since the watermark fire the Routine once
    /// (catch-up-once), and the watermark advances to the head
    /// either way — consumed events never re-fire.
    pub fn process_routine_events(
        &self,
        ctx: &ActorContext,
        routine_id: Id,
    ) -> DomainResult<Option<RoutineRun>> {
        let routine = self.require_routine(ctx, routine_id)?;
        let Trigger::Event {
            event_kind,
            object_id,
        } = &routine.trigger
        else {
            return Ok(None);
        };
        let events = self.events_since(routine.event_watermark)?;
        let head = events
            .iter()
            .map(|e| e.seq)
            .max()
            .unwrap_or(routine.event_watermark);
        let matched = events.iter().any(|e| {
            e.workspace_id == routine.workspace_id
                && e.kind == *event_kind
                && match object_id {
                    None => true,
                    Some(oid) => {
                        e.data.get("object_id").and_then(|v| v.as_str())
                            == Some(oid.to_hex().as_str())
                            || e.data.get("item_id").and_then(|v| v.as_str())
                                == Some(oid.to_hex().as_str())
                    }
                }
        });
        let mut updated = routine.clone();
        updated.event_watermark = head;
        self.save(crate::coll::ROUTINES, &updated.id.to_hex(), &updated)?;
        if matched && routine.enabled {
            let run = self.run_routine(ctx, routine_id, "event")?;
            // Self-trigger suppression: the watermark advances
            // past the events the run itself produced, so a
            // Routine never fires on its own output.
            let events: Vec<crate::DomainEvent> = self.scan("events", "")?;
            let head = events.iter().map(|e| e.seq).max().unwrap_or(0);
            let mut updated = self.require_routine(ctx, routine_id)?;
            updated.event_watermark = head;
            self.save(crate::coll::ROUTINES, &updated.id.to_hex(), &updated)?;
            return Ok(Some(run));
        }
        Ok(None)
    }

    /// Run history belongs to the owner: no one else — not even
    /// the administrator who holds the kill switch — reads it
    /// through this surface.
    pub fn list_routine_runs(
        &self,
        ctx: &ActorContext,
        routine_id: Id,
    ) -> DomainResult<Vec<RoutineRun>> {
        let routine = self.require_routine(ctx, routine_id)?;
        if routine.owner_id != ctx.user_id {
            return Err(DomainError::unauthorised(
                "run history belongs to the owner",
            ));
        }
        let all: Vec<RoutineRun> = self.scan(crate::coll::ROUTINE_RUNS, "")?;
        let mut out: Vec<_> = all
            .into_iter()
            .filter(|r| r.routine_id == routine_id)
            .collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.started_at));
        Ok(out)
    }
}

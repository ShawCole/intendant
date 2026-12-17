//! WP22 acceptance tests, from the S21 selections the M4 brief
//! names: start-enabled, owner-only run history, grant ∩ persona,
//! standing approvals with expiry warnings, watermark /
//! catch-up-once, the failure threshold of 3, and the
//! administrator kill switch.

use intendant_core_domain::agents::{AgentSessionState, GateClass};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::protocol::{Scope, ScopeLevel};
use intendant_core_domain::routines::{RoutineRunState, Trigger};
use intendant_core_domain::{ActorContext, Config, Domain, Id, Role};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;
const HOUR: i64 = 3_600_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: ActorContext,
    admin_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
    #[allow(dead_code)]
    agent: Id,
    credential_id: Id,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(2222)),
        Config::default(),
    );
    let (_u, tokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&tokens.access_token, "Team", false)
        .unwrap();
    let owner_ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
    let inv = domain
        .invite_member(&owner_ctx, "admin@example.com", Role::Admin)
        .unwrap();
    let (_u2, t2) = domain
        .complete_provider_sign_in("admin@example.com", "Admin")
        .unwrap();
    domain.accept_invitation(&t2.access_token, inv.id).unwrap();
    let admin_ctx = domain.actor_context(&t2.access_token, ws.id).unwrap();
    let agent = Id::from_counter(888);
    domain.open_agent_conversation(&owner_ctx, agent).unwrap();
    let credential_id = domain
        .issue_credential(
            &owner_ctx,
            agent,
            true,
            "routine key",
            Scope::read_and_write(),
            None,
        )
        .unwrap()
        .credential
        .id;
    Rig {
        domain,
        clock,
        owner_ctx,
        admin_ctx,
        ws,
        agent,
        credential_id,
    }
}

fn schedule_routine(rig: &Rig, instruction: &str) -> intendant_core_domain::routines::Routine {
    rig.domain
        .create_routine(
            &rig.owner_ctx,
            "Nightly",
            instruction,
            None,
            rig.credential_id,
            Scope::read_and_write(),
            Trigger::Schedule {
                interval_millis: HOUR,
                next_run_at: T0,
            },
            None,
        )
        .unwrap()
}

#[test]
fn routines_start_enabled_and_tick_runs_them_once_with_catch_up_once() {
    let rig = rig();
    let routine = schedule_routine(&rig, "DO task.create {\"title\": \"Nightly task\"}");
    assert!(routine.enabled, "start-enabled by default");
    // Miss three intervals; the tick still runs the routine once.
    rig.clock.advance(3 * HOUR);
    let runs = rig
        .domain
        .tick_routines(
            &rig.owner_ctx,
            &intendant_core_domain::agents::SimulatedRunner,
        )
        .unwrap();
    assert_eq!(
        runs.len(),
        1,
        "catch-up is once, not once per missed interval"
    );
    assert_eq!(runs[0].state, RoutineRunState::Completed);
    let tasks: Vec<intendant_core_domain::tasks::Task> = rig
        .domain
        .scan(intendant_core_domain::coll::TASKS, "")
        .unwrap();
    assert_eq!(tasks.len(), 1);
    // Not due again immediately.
    assert!(rig
        .domain
        .tick_routines(
            &rig.owner_ctx,
            &intendant_core_domain::agents::SimulatedRunner
        )
        .unwrap()
        .is_empty());
}

#[test]
fn run_history_belongs_to_the_owner() {
    let rig = rig();
    let routine = schedule_routine(&rig, "DO task.create {\"title\": \"T\"}");
    rig.domain
        .run_routine(
            &rig.owner_ctx,
            routine.id,
            "manual",
            None,
            &intendant_core_domain::agents::SimulatedRunner,
        )
        .unwrap();
    let history = rig
        .domain
        .list_routine_runs(&rig.owner_ctx, routine.id)
        .unwrap();
    assert_eq!(history.len(), 1);
    assert!(
        rig.domain
            .list_routine_runs(&rig.admin_ctx, routine.id)
            .is_err(),
        "not even the admin reads it"
    );
}

#[test]
fn grant_intersect_persona_bounds_the_session() {
    let rig = rig();
    let persona = rig
        .domain
        .create_persona(
            &rig.owner_ctx,
            "Cap",
            Scope::custom(&[("Tasks", ScopeLevel::Read)]).unwrap(),
        )
        .unwrap();
    let routine = rig
        .domain
        .create_routine(
            &rig.owner_ctx,
            "Capped",
            "DO task.create {\"title\": \"Nope\"}",
            Some(persona.id),
            rig.credential_id,
            Scope::read_and_write(),
            Trigger::Schedule {
                interval_millis: HOUR,
                next_run_at: T0,
            },
            None,
        )
        .unwrap();
    let run = rig
        .domain
        .run_routine(
            &rig.owner_ctx,
            routine.id,
            "manual",
            None,
            &intendant_core_domain::agents::SimulatedRunner,
        )
        .unwrap();
    let session = rig
        .domain
        .agent_session(run.session_id.unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(session.effective_scope.level("Tasks"), ScopeLevel::Read);
    let tasks: Vec<intendant_core_domain::tasks::Task> = rig
        .domain
        .scan(intendant_core_domain::coll::TASKS, "")
        .unwrap();
    assert!(tasks.is_empty());
}

#[test]
fn gates_hold_without_standing_approval_and_are_covered_with_one() {
    let rig = rig();
    let routine = schedule_routine(&rig, "DO mail.send {\"draft_id\": \"abc\"}");
    let run = rig
        .domain
        .run_routine(
            &rig.owner_ctx,
            routine.id,
            "manual",
            None,
            &intendant_core_domain::agents::SimulatedRunner,
        )
        .unwrap();
    let session = rig
        .domain
        .agent_session(run.session_id.unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        session.state,
        AgentSessionState::AwaitingApproval,
        "the gate holds at 3 a.m."
    );
    // Grant a standing approval: the next run is covered.
    rig.domain
        .grant_standing_approval(
            &rig.owner_ctx,
            routine.id,
            GateClass::SendMail,
            T0 + 10 * HOUR,
        )
        .unwrap();
    let run2 = rig
        .domain
        .run_routine(
            &rig.owner_ctx,
            routine.id,
            "manual",
            None,
            &intendant_core_domain::agents::SimulatedRunner,
        )
        .unwrap();
    let session2 = rig
        .domain
        .agent_session(run2.session_id.unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(session2.state, AgentSessionState::Completed);
    let transcript = session2
        .transcript
        .iter()
        .map(|t| t.text.clone())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(transcript.contains("standing approval"), "{transcript}");
}

#[test]
fn standing_approval_expiry_warnings_surface() {
    let rig = rig();
    let routine = schedule_routine(&rig, "DO task.create {\"title\": \"T\"}");
    rig.domain
        .grant_standing_approval(
            &rig.owner_ctx,
            routine.id,
            GateClass::SendMail,
            T0 + 12 * HOUR,
        )
        .unwrap();
    rig.domain
        .grant_standing_approval(
            &rig.owner_ctx,
            routine.id,
            GateClass::DeleteItem,
            T0 + 72 * HOUR,
        )
        .unwrap();
    let warnings = rig
        .domain
        .standing_approval_warnings(&rig.owner_ctx)
        .unwrap();
    assert_eq!(
        warnings.len(),
        1,
        "only the approval expiring within a day warns"
    );
    assert_eq!(warnings[0].gate_class, GateClass::SendMail);
}

#[test]
fn three_consecutive_failures_disable_the_routine() {
    let rig = rig();
    let routine = schedule_routine(&rig, "DO runner.fail {\"reason\": \"boom\"}");
    for _ in 0..3 {
        let run = rig
            .domain
            .run_routine(
                &rig.owner_ctx,
                routine.id,
                "manual",
                None,
                &intendant_core_domain::agents::SimulatedRunner,
            )
            .unwrap();
        assert_eq!(run.state, RoutineRunState::Failed);
    }
    let after = rig.domain.routine(routine.id).unwrap().unwrap();
    assert!(!after.enabled);
    assert!(after.disabled_reason.unwrap().contains("3 consecutive"));
    // A disabled routine's run is a recorded skip, not a session.
    let run = rig
        .domain
        .run_routine(
            &rig.owner_ctx,
            routine.id,
            "manual",
            None,
            &intendant_core_domain::agents::SimulatedRunner,
        )
        .unwrap();
    assert_eq!(run.state, RoutineRunState::Skipped);
}

#[test]
fn event_trigger_fires_once_and_the_watermark_advances() {
    let rig = rig();
    let routine = rig
        .domain
        .create_routine(
            &rig.owner_ctx,
            "On item",
            "DO task.create {\"title\": \"Reacted\"}",
            None,
            rig.credential_id,
            Scope::read_and_write(),
            Trigger::Event {
                event_kind: "item.created".to_string(),
                object_id: None,
            },
            None,
        )
        .unwrap();
    // No events yet: nothing fires.
    assert!(rig
        .domain
        .process_routine_events(
            &rig.owner_ctx,
            routine.id,
            &intendant_core_domain::agents::SimulatedRunner
        )
        .unwrap()
        .is_none());
    rig.domain
        .create_item(&rig.owner_ctx, "Document", "Trigger doc")
        .unwrap();
    let run = rig
        .domain
        .process_routine_events(
            &rig.owner_ctx,
            routine.id,
            &intendant_core_domain::agents::SimulatedRunner,
        )
        .unwrap();
    assert!(run.is_some());
    // The watermark advanced: the same event never re-fires.
    assert!(rig
        .domain
        .process_routine_events(
            &rig.owner_ctx,
            routine.id,
            &intendant_core_domain::agents::SimulatedRunner
        )
        .unwrap()
        .is_none());
    let tasks: Vec<intendant_core_domain::tasks::Task> = rig
        .domain
        .scan(intendant_core_domain::coll::TASKS, "")
        .unwrap();
    assert_eq!(tasks.len(), 1);
}

#[test]
fn admin_kill_switch_disables_any_routine() {
    let rig = rig();
    let routine = schedule_routine(&rig, "DO task.create {\"title\": \"T\"}");
    let killed = rig
        .domain
        .admin_disable_routine(&rig.admin_ctx, routine.id)
        .unwrap();
    assert!(!killed.enabled);
    // A plain member may not use the kill switch.
    let inv = rig
        .domain
        .invite_member(&rig.owner_ctx, "plain@example.com", Role::Member)
        .unwrap();
    let (_u, t) = rig
        .domain
        .complete_provider_sign_in("plain@example.com", "Plain")
        .unwrap();
    rig.domain
        .accept_invitation(&t.access_token, inv.id)
        .unwrap();
    let plain_ctx = rig
        .domain
        .actor_context(&t.access_token, rig.ws.id)
        .unwrap();
    let routine2 = schedule_routine(&rig, "DO task.create {\"title\": \"T2\"}");
    assert!(rig
        .domain
        .admin_disable_routine(&plain_ctx, routine2.id)
        .is_err());
}

//! Shaw's maximal-permissiveness requirement (2026-12-05),
//! acceptance tests. Two points, both tested:
//!  1. A Maximally Permissive setting exists as a first-class,
//!     user-selectable preset for credentials and personas —
//!     every surface at Read-and-Write, chosen as one setting.
//!  2. Gate behaviour under it: the six structural gate classes
//!     are NOT removed by the maximal scope (they are structural,
//!     not scope), but the user who chose maximal permissiveness
//!     can cover every class with per-agent standing approvals,
//!     so agents act autonomously under the setting. Declines
//!     still bind: no re-ask after decline.

use intendant_core_domain::agents::{AgentSessionState, GateClass, PlannedCall};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::protocol::{Scope, ScopeLevel, SURFACES};
use intendant_core_domain::{ActorContext, Config, Domain, Id};
use intendant_core_store::MemStore;
use serde_json::json;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;
const HOUR: i64 = 3_600_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: ActorContext,
    agent: Id,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(4242)),
        Config::default(),
    );
    let (_u, tokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&tokens.access_token, "Team", false)
        .unwrap();
    let owner_ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
    let agent = Id::from_counter(999);
    domain.open_agent_conversation(&owner_ctx, agent).unwrap();
    Rig {
        domain,
        clock,
        owner_ctx,
        agent,
    }
}

fn maximal_credential(rig: &Rig) -> intendant_core_domain::ProtocolCredential {
    rig.domain
        .issue_credential(
            &rig.owner_ctx,
            rig.agent,
            true,
            "max key",
            Scope::maximally_permissive(),
            None,
        )
        .unwrap()
        .credential
}

fn call(method: &str, params: serde_json::Value) -> PlannedCall {
    PlannedCall {
        method: method.to_string(),
        params,
    }
}

const ALL_GATES: [(&str, GateClass); 6] = [
    ("mail.send", GateClass::SendMail),
    ("code.merge", GateClass::MergeCodeChange),
    ("share.widen", GateClass::SharingChange),
    ("item.delete", GateClass::DeleteItem),
    ("external.send", GateClass::ExternalAction),
    ("behalf.send", GateClass::ActOnBehalf),
];

#[test]
fn maximal_is_a_first_class_preset_for_credentials_and_personas() {
    let scope = Scope::maximally_permissive();
    assert!(SURFACES.iter().all(|s| scope.level(s) == ScopeLevel::Write));
    assert!(scope.is_maximally_permissive());
    assert_eq!(scope.preset_name(), Some("Maximally Permissive"));
    assert_eq!(
        scope,
        Scope::read_and_write(),
        "the maximal setting is the holder-access equivalent"
    );
    assert!(!Scope::read_only().is_maximally_permissive());
    // One surface narrowed is no longer the maximal setting.
    let narrowed = Scope::custom(&[("Mail", ScopeLevel::Read)]).unwrap();
    assert!(!narrowed.is_maximally_permissive());

    let rig = rig();
    // As a credential scope: the catalogue offers every method,
    // writes included.
    let cred = maximal_credential(&rig);
    let catalogue = rig.domain.tool_catalogue(&cred);
    let methods: Vec<&str> = catalogue.iter().map(|c| c.method.as_str()).collect();
    for m in [
        "task.create",
        "document.edit",
        "message.send",
        "mail.draft.create",
        "agent.invoke",
        "item.set_property",
    ] {
        assert!(methods.contains(&m), "maximal catalogue must offer {m}");
    }
    // As a persona scope: the session's effective scope stays maximal.
    let persona = rig
        .domain
        .create_persona(&rig.owner_ctx, "Max", Scope::maximally_permissive())
        .unwrap();
    let session = rig
        .domain
        .invoke_agent(
            &rig.owner_ctx,
            cred.id,
            Some(persona.id),
            "go",
            vec![],
            None,
            None,
            None,
        )
        .unwrap();
    assert!(session.effective_scope.is_maximally_permissive());
    // And dispatch under it writes on multiple surfaces without
    // any scope refusal.
    let issued = rig
        .domain
        .issue_credential(
            &rig.owner_ctx,
            rig.owner_ctx.user_id,
            false,
            "self max",
            Scope::maximally_permissive(),
            None,
        )
        .unwrap();
    let out = rig
        .domain
        .dispatch(
            &issued.secret,
            "task.create",
            &json!({ "title": "Maximal task" }),
        )
        .unwrap();
    assert_eq!(out["title"], "Maximal task");
}

#[test]
fn maximal_scope_alone_does_not_remove_the_structural_gates() {
    let rig = rig();
    let cred = maximal_credential(&rig);
    let plan = vec![call(
        "mail.send",
        json!({ "draft_id": Id::from_counter(3).to_hex() }),
    )];
    let session = rig
        .domain
        .invoke_agent(
            &rig.owner_ctx,
            cred.id,
            None,
            "send",
            plan,
            None,
            None,
            None,
        )
        .unwrap();
    let session = rig.domain.run_session(session.id).unwrap();
    assert_eq!(
        session.state,
        AgentSessionState::AwaitingApproval,
        "gates are structural: maximal scope widens reach, it does not silently approve gated classes"
    );
}

#[test]
fn standing_approvals_cover_all_six_gate_classes_under_the_maximal_setting() {
    let rig = rig();
    let cred = maximal_credential(&rig);
    for (_, class) in ALL_GATES {
        rig.domain
            .grant_agent_standing_approval(&rig.owner_ctx, rig.agent, class, T0 + 10 * HOUR)
            .unwrap();
    }
    let plan: Vec<PlannedCall> = ALL_GATES
        .iter()
        .map(|(method, _)| call(method, json!({ "target": "t" })))
        .collect();
    let session = rig
        .domain
        .invoke_agent(
            &rig.owner_ctx,
            cred.id,
            None,
            "do everything",
            plan,
            None,
            None,
            None,
        )
        .unwrap();
    let session = rig.domain.run_session(session.id).unwrap();
    assert_eq!(
        session.state,
        AgentSessionState::Completed,
        "the agent acted autonomously under maximal + standing cover"
    );
    assert!(
        rig.domain
            .pending_approvals(&rig.owner_ctx)
            .unwrap()
            .is_empty(),
        "no approval was requested"
    );
    let covered = session
        .transcript
        .iter()
        .filter(|t| t.text.contains("standing approval"))
        .count();
    assert_eq!(
        covered, 6,
        "every gate class was covered by a standing approval"
    );
}

#[test]
fn expired_or_revoked_cover_leaves_the_gate_holding() {
    let rig = rig();
    let cred = maximal_credential(&rig);
    let approval = rig
        .domain
        .grant_agent_standing_approval(&rig.owner_ctx, rig.agent, GateClass::SendMail, T0 + HOUR)
        .unwrap();
    // Expire it.
    rig.clock.advance(2 * HOUR);
    let plan = vec![call(
        "mail.send",
        json!({ "draft_id": Id::from_counter(4).to_hex() }),
    )];
    let session = rig
        .domain
        .invoke_agent(
            &rig.owner_ctx,
            cred.id,
            None,
            "send",
            plan.clone(),
            None,
            None,
            None,
        )
        .unwrap();
    let session = rig.domain.run_session(session.id).unwrap();
    assert_eq!(
        session.state,
        AgentSessionState::AwaitingApproval,
        "expired cover does not cover"
    );
    // Revocation has the same effect immediately.
    let approval2 = rig
        .domain
        .grant_agent_standing_approval(
            &rig.owner_ctx,
            rig.agent,
            GateClass::SendMail,
            T0 + 10 * HOUR,
        )
        .unwrap();
    let _ = approval;
    rig.domain
        .revoke_agent_standing_approval(&rig.owner_ctx, approval2.id)
        .unwrap();
    let session2 = rig
        .domain
        .invoke_agent(
            &rig.owner_ctx,
            cred.id,
            None,
            "send",
            plan,
            None,
            None,
            None,
        )
        .unwrap();
    // The first session still waits; stop it, then run the second.
    rig.domain.stop_session(&rig.owner_ctx, session.id).unwrap();
    let session2 = rig.domain.run_session(session2.id).unwrap();
    assert_eq!(
        session2.state,
        AgentSessionState::AwaitingApproval,
        "revoked cover does not cover"
    );
}

#[test]
fn decline_still_binds_under_the_maximal_setting() {
    let rig = rig();
    let cred = maximal_credential(&rig);
    let gated = call(
        "item.delete",
        json!({ "item_id": Id::from_counter(8).to_hex() }),
    );
    let plan = vec![gated.clone(), gated];
    let session = rig
        .domain
        .invoke_agent(
            &rig.owner_ctx,
            cred.id,
            None,
            "delete twice",
            plan,
            None,
            None,
            None,
        )
        .unwrap();
    let session = rig.domain.run_session(session.id).unwrap();
    assert_eq!(session.state, AgentSessionState::AwaitingApproval);
    let pending = rig.domain.pending_approvals(&rig.owner_ctx).unwrap();
    let session = rig
        .domain
        .decide_approval(&rig.owner_ctx, pending[0].id, false)
        .unwrap();
    assert_eq!(session.state, AgentSessionState::Completed);
    assert!(
        rig.domain
            .pending_approvals(&rig.owner_ctx)
            .unwrap()
            .is_empty(),
        "no re-ask after decline, even at maximal scope"
    );
}

#[test]
fn another_users_standing_approval_does_not_cover_my_session() {
    let rig = rig();
    // A second owner-grade user grants cover for the agent.
    let inv = rig
        .domain
        .invite_member(
            &rig.owner_ctx,
            "second@example.com",
            intendant_core_domain::Role::Admin,
        )
        .unwrap();
    let (_u, t) = rig
        .domain
        .complete_provider_sign_in("second@example.com", "Second")
        .unwrap();
    rig.domain
        .accept_invitation(&t.access_token, inv.id)
        .unwrap();
    let ws_id = rig.owner_ctx.workspace_id;
    let second_ctx = rig.domain.actor_context(&t.access_token, ws_id).unwrap();
    rig.domain
        .grant_agent_standing_approval(&second_ctx, rig.agent, GateClass::SendMail, T0 + 10 * HOUR)
        .unwrap();
    // My session is not covered by their grant.
    let cred = maximal_credential(&rig);
    let plan = vec![call(
        "mail.send",
        json!({ "draft_id": Id::from_counter(6).to_hex() }),
    )];
    let session = rig
        .domain
        .invoke_agent(
            &rig.owner_ctx,
            cred.id,
            None,
            "send",
            plan,
            None,
            None,
            None,
        )
        .unwrap();
    let session = rig.domain.run_session(session.id).unwrap();
    assert_eq!(
        session.state,
        AgentSessionState::AwaitingApproval,
        "cover is personal to the invoking user"
    );
}

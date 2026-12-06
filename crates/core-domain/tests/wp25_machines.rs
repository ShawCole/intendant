//! WP25 acceptance tests, from the S24 pass: pairing under a
//! ten-minute single-use attempt-capped code, the plain-
//! language review, folder-bounded bridge acts, the bypass as
//! a separate warned act that never covers the gates, delegate
//! attribution, total revocation, and Modes A and C standing
//! as full agent actors.

use intendant_core_domain::agents::{AgentSessionState, PlannedCall};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::machines::{DetectedAgent, MachineState};
use intendant_core_domain::protocol::{Scope, ScopeLevel};
use intendant_core_domain::{ActorContext, Config, Domain, Id, Role};
use intendant_core_store::MemStore;
use serde_json::json;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: ActorContext,
    member_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(2525)),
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
        .invite_member(&owner_ctx, "member@example.com", Role::Member)
        .unwrap();
    let (_u2, t2) = domain
        .complete_provider_sign_in("member@example.com", "Member")
        .unwrap();
    domain.accept_invitation(&t2.access_token, inv.id).unwrap();
    let member_ctx = domain.actor_context(&t2.access_token, ws.id).unwrap();
    Rig {
        domain,
        clock,
        owner_ctx,
        member_ctx,
        ws,
    }
}

fn request(rig: &Rig) -> String {
    rig.domain
        .create_pairing_request(
            rig.ws.id,
            "Studio Mac",
            vec![DetectedAgent {
                kind: "claude-code".to_string(),
                custom_command: None,
            }],
            "intendant-work",
            "dedicated",
            "owner@example.com",
        )
        .unwrap()
        .1
}

fn paired(rig: &Rig) -> (intendant_core_domain::machines::Machine, String) {
    let code = request(rig);
    rig.domain
        .approve_pairing(&rig.owner_ctx, &code, Scope::read_and_write())
        .unwrap()
}

#[test]
fn pairing_happy_path_and_review() {
    let rig = rig();
    let code = request(&rig);
    let review = rig.domain.review_pairing(&rig.owner_ctx, &code).unwrap();
    assert_eq!(review.host_label, "Studio Mac");
    assert_eq!(review.agents, vec!["claude-code".to_string()]);
    assert_eq!(review.folder_label, "intendant-work");
    assert_eq!(review.owner_email, "owner@example.com");
    let (machine, _secret) = rig
        .domain
        .approve_pairing(&rig.owner_ctx, &code, Scope::read_and_write())
        .unwrap();
    assert_eq!(machine.state, MachineState::Paired);
    assert!(!machine.bypass_enabled, "bypass is never part of pairing");
    assert_eq!(machine.owner_id, rig.owner_ctx.user_id);
    assert_eq!(machine.agents.len(), 1);
    let listed = rig.domain.list_machines(&rig.member_ctx).unwrap();
    assert_eq!(listed.len(), 1);
    let connections = rig.domain.list_agent_connections(&rig.owner_ctx).unwrap();
    assert_eq!(connections.len(), 1);
    assert_eq!(connections[0].mode, "B");
    assert_eq!(connections[0].holder_id, rig.owner_ctx.user_id);
}

#[test]
fn codes_are_single_use_short_lived_and_generic_when_wrong() {
    let rig = rig();
    let code = request(&rig);
    rig.domain
        .approve_pairing(&rig.owner_ctx, &code, Scope::read_and_write())
        .unwrap();
    // Second use: the generic refusal.
    let err = rig
        .domain
        .approve_pairing(&rig.owner_ctx, &code, Scope::read_and_write())
        .unwrap_err();
    assert_eq!(err.message(), "pairing code is not valid");
    // A wrong code: the same refusal, nothing revealed.
    let err = rig
        .domain
        .approve_pairing(&rig.owner_ctx, "ZZZZ9999", Scope::read_and_write())
        .unwrap_err();
    assert_eq!(err.message(), "pairing code is not valid");
    // Expired: ten minutes is the lifetime.
    let code2 = request(&rig);
    rig.clock.advance(600_001);
    let err = rig
        .domain
        .approve_pairing(&rig.owner_ctx, &code2, Scope::read_and_write())
        .unwrap_err();
    assert_eq!(err.message(), "pairing code is not valid");
}

#[test]
fn wrong_approver_counts_toward_the_attempt_cap_and_burns_the_code() {
    let rig = rig();
    let code = request(&rig);
    for _ in 0..5 {
        let err = rig
            .domain
            .approve_pairing(&rig.member_ctx, &code, Scope::read_and_write())
            .unwrap_err();
        assert_eq!(err.class(), "unauthorised");
    }
    // Burned: even the owner can no longer use it.
    let err = rig
        .domain
        .approve_pairing(&rig.owner_ctx, &code, Scope::read_and_write())
        .unwrap_err();
    assert_eq!(err.message(), "pairing code is not valid");
}

#[test]
fn home_and_system_folders_are_refused_with_the_reason() {
    let rig = rig();
    for kind in ["home", "system"] {
        let err = rig
            .domain
            .create_pairing_request(
                rig.ws.id,
                "Mac",
                vec![DetectedAgent {
                    kind: "codex".to_string(),
                    custom_command: None,
                }],
                "~",
                kind,
                "owner@example.com",
            )
            .unwrap_err();
        assert_eq!(err.class(), "validation");
        assert!(
            err.message().contains("dedicated folder"),
            "{}",
            err.message()
        );
    }
    // Changing the folder later re-runs the same confirmation.
    let (machine, _secret) = paired(&rig);
    let err = rig
        .domain
        .set_machine_folder(&rig.owner_ctx, machine.id, "/etc", "system")
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    let err = rig
        .domain
        .set_machine_folder(&rig.member_ctx, machine.id, "other", "dedicated")
        .unwrap_err();
    assert_eq!(err.class(), "unauthorised");
}

#[test]
fn bypass_is_a_separate_warned_act_and_never_covers_the_gates() {
    let rig = rig();
    let (machine, secret) = paired(&rig);
    // Enabling without the warned confirmation is refused.
    let err = rig
        .domain
        .set_machine_bypass(&rig.owner_ctx, machine.id, true, false)
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    let machine = rig
        .domain
        .set_machine_bypass(&rig.owner_ctx, machine.id, true, true)
        .unwrap();
    assert!(machine.bypass_enabled);
    // With the bypass ON, a gated class still raises an
    // approval: the bypass never covers the structural gates.
    rig.domain.bridge_connect(machine.id, &secret).unwrap();
    let session = rig
        .domain
        .invoke_local_agent(
            &rig.owner_ctx,
            machine.id,
            "claude-code",
            "send the update",
            vec![PlannedCall {
                method: "mail.send".to_string(),
                params: json!({ "to": "a@example.com", "subject": "s", "body": "b" }),
            }],
        )
        .unwrap();
    let session = rig.domain.run_session(session.id).unwrap();
    assert_eq!(session.state, AgentSessionState::AwaitingApproval);
}

#[test]
fn offline_invocation_is_refused_naming_the_state_never_queued() {
    let rig = rig();
    let (machine, secret) = paired(&rig);
    let err = rig
        .domain
        .invoke_local_agent(&rig.owner_ctx, machine.id, "claude-code", "go", vec![])
        .unwrap_err();
    assert!(err.message().contains("offline"), "{}", err.message());
    rig.domain.bridge_connect(machine.id, &secret).unwrap();
    let session = rig
        .domain
        .invoke_local_agent(&rig.owner_ctx, machine.id, "claude-code", "go", vec![])
        .unwrap();
    assert_eq!(session.state, AgentSessionState::Queued);
    // The heartbeat window lapses: offline again.
    rig.clock.advance(120_001);
    let err = rig
        .domain
        .invoke_local_agent(&rig.owner_ctx, machine.id, "claude-code", "go", vec![])
        .unwrap_err();
    assert!(err.message().contains("offline"));
    rig.domain.bridge_heartbeat(machine.id).unwrap();
    rig.domain
        .invoke_local_agent(&rig.owner_ctx, machine.id, "claude-code", "go", vec![])
        .unwrap();
}

#[test]
fn a_mentioners_session_runs_as_the_pairing_members_delegate() {
    let rig = rig();
    let (machine, secret) = paired(&rig);
    rig.domain.bridge_connect(machine.id, &secret).unwrap();
    // The MEMBER mentions the agent; the session is the
    // pairing Member's (the owner's) delegate, not the
    // mentioner's.
    let session = rig
        .domain
        .invoke_local_agent(
            &rig.member_ctx,
            machine.id,
            "claude-code",
            "make a task",
            vec![PlannedCall {
                method: "task.create".to_string(),
                params: json!({ "title": "From the mac" }),
            }],
        )
        .unwrap();
    assert_eq!(session.delegate_holder, Some(rig.owner_ctx.user_id));
    let session = rig.domain.run_session(session.id).unwrap();
    assert_eq!(session.state, AgentSessionState::Completed);
    assert_eq!(session.changed_items.len(), 1);
    let task_id = Id::parse(&session.changed_items[0]).unwrap();
    let task = rig.domain.task_by_id(task_id).unwrap().unwrap();
    assert_eq!(
        task.creator_id, rig.owner_ctx.user_id,
        "workspace acts are attributed to the holder"
    );
    assert!(session
        .transcript
        .iter()
        .any(|t| t.kind == "delegation" && t.text.contains("mode B")));
}

#[test]
fn revocation_is_immediate_and_total() {
    let rig = rig();
    let (machine, secret) = paired(&rig);
    rig.domain.bridge_connect(machine.id, &secret).unwrap();
    let session = rig
        .domain
        .invoke_local_agent(&rig.owner_ctx, machine.id, "claude-code", "go", vec![])
        .unwrap();
    let machine = rig
        .domain
        .revoke_machine(&rig.owner_ctx, machine.id)
        .unwrap();
    assert_eq!(machine.state, MachineState::Revoked);
    // The bridge secret is dead even though the bridge never
    // disconnected.
    let err = rig.domain.bridge_connect(machine.id, &secret).unwrap_err();
    assert_eq!(err.class(), "unauthorised");
    // The in-flight session stopped.
    let session = rig.domain.agent_session(session.id).unwrap().unwrap();
    assert_eq!(session.state, AgentSessionState::Stopped);
    // Invocation is refused.
    let err = rig
        .domain
        .invoke_local_agent(&rig.owner_ctx, machine.id, "claude-code", "go", vec![])
        .unwrap_err();
    assert!(err.message().contains("revoked"));
    // The connections closed with it.
    let connections = rig.domain.list_agent_connections(&rig.owner_ctx).unwrap();
    assert!(connections
        .iter()
        .all(|c| c.state == intendant_core_domain::machines::ConnectionState::Revoked));
}

#[test]
fn a_second_bridge_connection_replaces_the_first_and_is_recorded() {
    let rig = rig();
    let (machine, secret) = paired(&rig);
    let state = rig.domain.bridge_connect(machine.id, &secret).unwrap();
    assert_eq!(state.connection_count, 1);
    assert_eq!(state.replacements, 0);
    let state = rig.domain.bridge_connect(machine.id, &secret).unwrap();
    assert_eq!(state.connection_count, 2);
    assert_eq!(state.replacements, 1);
    // A wrong secret connects nothing.
    let err = rig.domain.bridge_connect(machine.id, "wrong").unwrap_err();
    assert_eq!(err.class(), "unauthorised");
}

#[test]
fn bridge_file_acts_are_folder_bounded() {
    let rig = rig();
    let (machine, _secret) = paired(&rig);
    for bad in ["../escape.txt", "/abs.txt", "a/../../b.txt"] {
        let err = rig
            .domain
            .bridge_write_file(machine.id, bad, "x")
            .unwrap_err();
        assert_eq!(err.class(), "validation", "{bad}");
    }
    rig.domain
        .bridge_write_file(machine.id, "notes/today.txt", "hello")
        .unwrap();
    assert_eq!(
        rig.domain
            .bridge_read_file(machine.id, "notes/today.txt")
            .unwrap(),
        Some("hello".to_string())
    );
}

#[test]
fn permission_catalogue_change_binds_the_next_invocation() {
    let rig = rig();
    let (machine, secret) = paired(&rig);
    rig.domain.bridge_connect(machine.id, &secret).unwrap();
    rig.domain
        .set_machine_permissions(
            &rig.owner_ctx,
            machine.id,
            Scope::custom(&[("Tasks", ScopeLevel::Read)]).unwrap(),
        )
        .unwrap();
    let session = rig
        .domain
        .invoke_local_agent(
            &rig.owner_ctx,
            machine.id,
            "claude-code",
            "make a task",
            vec![PlannedCall {
                method: "task.create".to_string(),
                params: json!({ "title": "Should not exist" }),
            }],
        )
        .unwrap();
    let session = rig.domain.run_session(session.id).unwrap();
    assert!(session.changed_items.is_empty());
    assert!(session
        .transcript
        .iter()
        .any(|t| t.kind == "tool_error" && t.text.contains("scope")));
}

#[test]
fn mode_a_connection_lifecycle_and_mode_c_isolation() {
    let rig = rig();
    // Mode A: a Member-issued credential, connected and later
    // revoked — revocation kills the credential with it.
    let issued = rig
        .domain
        .issue_credential(
            &rig.owner_ctx,
            rig.member_ctx.user_id,
            false,
            "chat agent key",
            Scope::read_and_write(),
            None,
        )
        .unwrap();
    let connection = rig
        .domain
        .connect_protocol_agent(&rig.owner_ctx, issued.credential.id, "chat-agent")
        .unwrap();
    assert_eq!(connection.mode, "A");
    assert_eq!(connection.holder_id, rig.member_ctx.user_id);
    rig.domain
        .dispatch(&issued.secret, "session.whoami", &json!({}))
        .unwrap();
    rig.domain
        .revoke_connection(&rig.owner_ctx, connection.id)
        .unwrap();
    let err = rig
        .domain
        .dispatch(&issued.secret, "session.whoami", &json!({}))
        .unwrap_err();
    assert_eq!(err.class(), "credential_revoked");
    // Mode C: an agent account sees only what the Workspace
    // grants it — the operator's private work never flows
    // through it.
    let private_task = rig
        .domain
        .create_task(
            &rig.owner_ctx,
            intendant_core_domain::tasks::CreateTask {
                title: "Operator private".to_string(),
                team_context: false,
                team_shared: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
    let (_connection, secret) = rig
        .domain
        .create_agent_account(&rig.owner_ctx, "Researcher", Scope::read_and_write())
        .unwrap();
    let listed = rig
        .domain
        .dispatch(&secret, "task.list", &json!({}))
        .unwrap();
    let titles: Vec<&str> = listed["items"]
        .as_array()
        .map(|a| a.iter().filter_map(|t| t["title"].as_str()).collect())
        .unwrap_or_default();
    assert!(
        titles.iter().all(|t| *t != "Operator private"),
        "{titles:?}"
    );
    let _ = private_task;
    // A plain Member cannot create an agent account.
    let err = rig
        .domain
        .create_agent_account(&rig.member_ctx, "Nope", Scope::read_and_write())
        .unwrap_err();
    assert_eq!(err.class(), "unauthorised");
}

#[test]
fn a_routine_may_not_pair_a_machine() {
    // Pairing is a Member act with no routine entry point: the
    // only approval path is approve_pairing under a Member's
    // own context, and a routine's sessions run under agent
    // contexts that hold no membership. This test pins the
    // shape: approval under an agent-flavoured context (no
    // membership) cannot stand in for the owner.
    let rig = rig();
    let code = request(&rig);
    let agent_ctx = ActorContext {
        user_id: Id::from_counter(31337),
        workspace_id: rig.ws.id,
        membership_id: Id::from_counter(31337),
        role: Role::Member,
    };
    let err = rig
        .domain
        .approve_pairing(&agent_ctx, &code, Scope::read_and_write())
        .unwrap_err();
    assert_eq!(err.class(), "not_found");
    // The code is untouched by the attempt from a non-account.
    rig.domain
        .approve_pairing(&rig.owner_ctx, &code, Scope::read_and_write())
        .unwrap();
}

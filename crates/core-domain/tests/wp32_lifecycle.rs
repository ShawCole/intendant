//! WP32 acceptance tests: the Workspace deletion ceremony
//! (S28), the Export artefact's file carrier, and the skills
//! departure cascade (closing entry 161).

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::lifecycle::DeletionState;
use intendant_core_domain::skills::{SkillScope, SkillState};
use intendant_core_domain::tasks::CreateTask;
use intendant_core_domain::{ActorContext, Config, Domain, Id, Role};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner: ActorContext,
    member: ActorContext,
    ws: Id,
}

fn rig(seed: u64) -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(seed)),
        Config::default(),
    );
    let (_u, tokens) = domain
        .complete_provider_sign_in("owner@acme.test", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&tokens.access_token, "Acme", false)
        .unwrap();
    let owner = domain.actor_context(&tokens.access_token, ws.id).unwrap();
    let inv = domain
        .invite_member(&owner, "dev@acme.test", Role::Member)
        .unwrap();
    let (_u2, t2) = domain
        .complete_provider_sign_in("dev@acme.test", "Dev")
        .unwrap();
    domain.accept_invitation(&t2.access_token, inv.id).unwrap();
    let member = domain.actor_context(&t2.access_token, ws.id).unwrap();
    Rig {
        domain,
        clock,
        owner,
        member,
        ws: ws.id,
    }
}

fn seed_content(rig: &Rig) -> Id {
    let item = rig
        .domain
        .create_item(&rig.owner, "Task", "Roadmap")
        .unwrap();
    rig.domain
        .create_task(
            &rig.owner,
            CreateTask {
                title: "Do the thing".to_string(),
                team_context: true,
                ..Default::default()
            },
        )
        .unwrap();
    item.id
}

#[test]
fn deletion_requires_the_owner_and_the_exact_name() {
    let rig = rig(3201);
    // A member cannot delete.
    assert!(rig
        .domain
        .request_workspace_deletion(&rig.member, "Acme", true)
        .is_err());
    // A wrong name refuses.
    let err = rig
        .domain
        .request_workspace_deletion(&rig.owner, "acme", true)
        .unwrap_err();
    assert!(format!("{err}").contains("exactly"));
    // Nothing was deleted.
    assert!(rig.domain.item_by_id(seed_content(&rig)).unwrap().is_some());
}

#[test]
fn scheduled_deletion_can_be_cancelled_and_then_never_runs() {
    let rig = rig(3202);
    let item_id = seed_content(&rig);
    let receipt = rig
        .domain
        .request_workspace_deletion(&rig.owner, "Acme", false)
        .unwrap();
    assert_eq!(receipt.state, DeletionState::Scheduled);
    assert!(receipt.execute_at.unwrap() > T0);
    // A second request while one is scheduled conflicts.
    assert!(rig
        .domain
        .request_workspace_deletion(&rig.owner, "Acme", false)
        .is_err());
    let canceled = rig.domain.cancel_workspace_deletion(&rig.owner).unwrap();
    assert_eq!(canceled.state, DeletionState::Canceled);
    // Long past the cooling-off: nothing runs, content intact.
    rig.clock.set(T0 + 30 * 24 * 3600 * 1000);
    let ran = rig.domain.run_due_deletions().unwrap();
    assert!(ran.is_empty());
    assert!(rig.domain.item_by_id(item_id).unwrap().is_some());
}

#[test]
fn due_deletion_executes_and_the_workspace_is_really_gone() {
    let rig = rig(3203);
    let item_id = seed_content(&rig);
    rig.domain
        .request_workspace_deletion(&rig.owner, "Acme", false)
        .unwrap();
    rig.clock.set(T0 + 8 * 24 * 3600 * 1000);
    let ran = rig.domain.run_due_deletions().unwrap();
    assert_eq!(ran.len(), 1);
    let receipt = &ran[0];
    assert_eq!(receipt.state, DeletionState::Executed);
    assert!(receipt.executed_at.is_some());
    let total: usize = receipt.deleted_counts.values().sum();
    assert!(total >= 3, "counts: {:?}", receipt.deleted_counts);
    assert!(receipt.retained.iter().any(|r| r.contains("audit trail")));

    // Content is gone, through every surface the test can reach.
    assert!(rig.domain.item_by_id(item_id).unwrap().is_none());
    let page = rig
        .domain
        .query_tasks(
            &rig.owner,
            intendant_core_domain::tasks::TaskViewKind::AllTasks,
            None,
            intendant_core_domain::tasks::GroupBy::None,
            intendant_core_domain::tasks::TaskSort::CreatedDesc,
            None,
            50,
        )
        .unwrap();
    assert!(page
        .groups
        .iter()
        .all(|g| g.tasks.iter().all(|t| t.title != "Do the thing")));
    // Membership is gone: no actor context can be derived.
    let (_u, tokens) = rig
        .domain
        .complete_provider_sign_in("owner@acme.test", "Owner")
        .unwrap();
    assert!(rig
        .domain
        .actor_context(&tokens.access_token, rig.ws)
        .is_err());
    // The receipt survives the Workspace it describes.
    let stored = rig
        .domain
        .workspace_deletion_receipt(rig.ws)
        .unwrap()
        .unwrap();
    assert_eq!(stored.state, DeletionState::Executed);
}

#[test]
fn immediate_deletion_leaves_other_workspaces_untouched() {
    let rig = rig(3204);
    let (_u, tokens) = rig
        .domain
        .complete_provider_sign_in("owner@acme.test", "Owner")
        .unwrap();
    let ws2 = rig
        .domain
        .create_workspace(&tokens.access_token, "Second", false)
        .unwrap();
    let owner2 = rig
        .domain
        .actor_context(&tokens.access_token, ws2.id)
        .unwrap();
    let keep = rig.domain.create_item(&owner2, "Task", "Keep me").unwrap();
    seed_content(&rig);
    let receipt = rig
        .domain
        .request_workspace_deletion(&rig.owner, "Acme", true)
        .unwrap();
    assert_eq!(receipt.state, DeletionState::Executed);
    assert!(rig.domain.item_by_id(keep.id).unwrap().is_some());
    assert!(rig
        .domain
        .actor_context(&tokens.access_token, ws2.id)
        .is_ok());
}

#[test]
fn export_artefact_rides_the_file_framework() {
    let rig = rig(3205);
    seed_content(&rig);
    let export = rig.domain.create_export(&rig.owner).unwrap();
    assert_eq!(export.state, "completed");
    let file_id = export
        .artefact_file_id
        .expect("artefact has a File carrier");
    let file = rig.domain.file_by_id(file_id).unwrap().unwrap();
    assert_eq!(file.content_type, "application/json");
    // Download reads through the File and yields the bundle,
    // whose manifest matches the record's.
    let (name, bytes) = rig
        .domain
        .download_export(&rig.owner, export.item_id)
        .unwrap();
    assert!(name.ends_with(".json"));
    let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(parsed.get("workspace").is_some());
    assert!(rig
        .domain
        .verify_export(&rig.owner, export.item_id)
        .unwrap());
    // Deleting the Export takes the artefact File with it.
    rig.domain
        .delete_export(&rig.owner, export.item_id)
        .unwrap();
    assert!(rig.domain.file_by_id(file_id).unwrap().is_none());
}

#[test]
fn departing_members_skills_are_archived_and_flagged() {
    let rig = rig(3206);
    let skill = rig
        .domain
        .create_skill(
            &rig.member,
            "deploy checklist",
            "how we deploy",
            "steps",
            &[],
            &[],
            SkillScope::Workspace,
        )
        .unwrap();
    let owners_skill = rig
        .domain
        .create_skill(
            &rig.owner,
            "owner skill",
            "stays",
            "body",
            &[],
            &[],
            SkillScope::Workspace,
        )
        .unwrap();
    // Remove the member (the administrator path delegates to the
    // same removal act).
    let memberships = rig.domain.active_memberships(rig.ws).unwrap();
    let member_membership = memberships
        .iter()
        .find(|m| m.user_id == rig.member.user_id)
        .unwrap();
    rig.domain
        .admin_remove_member(&rig.owner, member_membership.id)
        .unwrap();

    let flagged = rig.domain.departed_owner_skills(&rig.owner).unwrap();
    assert_eq!(flagged.len(), 1);
    assert_eq!(flagged[0].id, skill.0.id);
    assert_eq!(flagged[0].state, SkillState::Archived);
    // The owner's own skill is untouched and unflagged.
    let all = rig.domain.departed_owner_skills(&rig.owner).unwrap();
    assert!(all.iter().all(|s| s.id != owners_skill.0.id));
    // A plain member cannot read the review list.
    let (_u3, t3) = rig
        .domain
        .complete_provider_sign_in("third@acme.test", "Third")
        .unwrap();
    let inv = rig
        .domain
        .invite_member(&rig.owner, "third@acme.test", Role::Member)
        .unwrap();
    rig.domain
        .accept_invitation(&t3.access_token, inv.id)
        .unwrap();
    let third = rig.domain.actor_context(&t3.access_token, rig.ws).unwrap();
    assert!(rig.domain.departed_owner_skills(&third).is_err());
}

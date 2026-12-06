//! WP30 acceptance tests (S19; D4/D5): host-authoritative
//! mirrors, Task Links from the three sources only, the normative
//! Status automation as a set evaluation with its guards, review
//! activity in the Inbox, the visibility line for host content,
//! merge as a host action with a confirmation-time re-read, and
//! reconciliation after a disconnect.

use intendant_core_domain::codereview::{
    AddressResolution, HostComment, HostEvent, HostEventKind, HostRequest, LinkSource, RefDecision,
    RefState, SimulatedCodeHost,
};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::inbox::InboxView;
use intendant_core_domain::tasks::{CreateTask, TaskStatus};
use intendant_core_domain::{ActorContext, Config, Domain, Id, InboxReason};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;
const REPO: &str = "acme/widgets";

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner: ActorContext,
    member: ActorContext,
    reviewer: ActorContext,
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
    let (owner, ws) = {
        let (_u, tokens) = domain
            .complete_provider_sign_in("owner@acme.test", "Owner")
            .unwrap();
        let ws = domain
            .create_workspace(&tokens.access_token, "Acme", false)
            .unwrap();
        let ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
        (ctx, ws.id)
    };
    let join = |domain: &Domain<MemStore>, email: &str, name: &str| {
        let inv = domain
            .invite_member(&owner, email, intendant_core_domain::Role::Member)
            .unwrap();
        let (_u, tokens) = domain.complete_provider_sign_in(email, name).unwrap();
        domain
            .accept_invitation(&tokens.access_token, inv.id)
            .unwrap();
        domain.actor_context(&tokens.access_token, ws).unwrap()
    };
    let member = join(&domain, "dev@acme.test", "Dev");
    let reviewer = join(&domain, "rev@acme.test", "Rev");
    Rig {
        domain,
        clock,
        owner,
        member,
        reviewer,
        ws,
    }
}

fn host_request(number: u64, author: Option<Id>) -> HostRequest {
    HostRequest {
        repo: REPO.to_string(),
        number,
        title: format!("Request {number}"),
        author_label: "dev".to_string(),
        author_user_id: author,
        state: RefState::Open,
        decision: RefDecision::None,
        source_branch: "feature".to_string(),
        target_branch: "main".to_string(),
        created_at: T0,
        updated_at: T0,
        merged_at: None,
        closed_at: None,
        diff_text: Some("diff --git a/x b/x".to_string()),
        mergeable: true,
        merge_block_reason: None,
        comments: Vec::new(),
    }
}

fn task(rig: &Rig, title: &str) -> Id {
    rig.domain
        .create_task(
            &rig.owner,
            CreateTask {
                title: title.to_string(),
                team_context: true,
                ..Default::default()
            },
        )
        .unwrap()
        .id
}

fn connect(rig: &Rig) -> Id {
    rig.domain
        .connect_code_host(&rig.owner, "host", vec![REPO.to_string()])
        .unwrap()
        .id
}

fn event(number: u64, kind: HostEventKind, at: i64) -> HostEvent {
    HostEvent {
        repo: REPO.to_string(),
        number,
        kind,
        at,
        actor_user_id: None,
        comment: None,
    }
}

fn status(rig: &Rig, task_id: Id) -> TaskStatus {
    rig.domain.get_task(&rig.owner, task_id).unwrap().status
}

#[test]
fn mirror_carries_the_hosts_record_and_converges_on_remirror() {
    let rig = rig(3001);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(7, Some(rig.member.user_id)));
    let conn = connect(&rig);
    let reference = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 7)
        .unwrap();
    assert_eq!(reference.title, "Request 7");
    assert_eq!(reference.state, RefState::Open);
    assert_eq!(reference.author_user_id, Some(rig.member.user_id));

    // The host changes; the mirror converges on re-read. Nothing
    // the mirror does writes back to the host.
    host.mutate_request(REPO, 7, |r| {
        r.title = "Request 7 (revised)".to_string();
        r.decision = RefDecision::Approved;
    });
    let again = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 7)
        .unwrap();
    assert_eq!(again.id, reference.id);
    assert_eq!(again.title, "Request 7 (revised)");
    assert_eq!(again.decision, RefDecision::Approved);
    assert!(again.review_activity);
    assert_eq!(host.stored(REPO, 7).unwrap().title, "Request 7 (revised)");
}

#[test]
fn out_of_scope_addresses_degrade_to_plain_external_references() {
    let rig = rig(3002);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(3, None));
    let conn = connect(&rig);
    // Direct mirroring refuses out-of-scope…
    let err = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, "other/repo", 3)
        .unwrap_err();
    assert!(format!("{err}").contains("outside this connection's scope"));
    // …while address resolution degrades, never errors.
    let resolved = rig
        .domain
        .resolve_address(&rig.owner, conn, &host, "other/repo", 3)
        .unwrap();
    assert_eq!(resolved, AddressResolution::ExternalOnly);
    let resolved = rig
        .domain
        .resolve_address(&rig.owner, conn, &host, REPO, 3)
        .unwrap();
    assert!(matches!(resolved, AddressResolution::Mirrored(_)));
}

#[test]
fn task_links_come_from_the_three_sources_and_unlink_is_recorded() {
    let rig = rig(3003);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(1, None));
    let conn = connect(&rig);
    let reference = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();
    let t = task(&rig, "Linked work");
    for source in [LinkSource::Manual, LinkSource::Agent, LinkSource::Session] {
        let link = rig
            .domain
            .link_task_to_reference(&rig.owner, t, reference.id, source)
            .unwrap();
        assert!(link.active);
        // Idempotent: a second link of the same pair is the same link.
        let again = rig
            .domain
            .link_task_to_reference(&rig.owner, t, reference.id, source)
            .unwrap();
        assert_eq!(again.id, link.id);
        rig.domain
            .unlink_task_from_reference(&rig.owner, t, reference.id)
            .unwrap();
    }
    let links = rig.domain.task_links(t).unwrap();
    assert_eq!(links.len(), 3);
    assert!(links.iter().all(|l| !l.active && l.unlinked_by.is_some()));

    // An identifier in prose is not a link (the pass's rule).
    let prose = task(&rig, "Fixes acme/widgets#1 and closes #1");
    assert!(rig.domain.task_links(prose).unwrap().is_empty());
}

#[test]
fn automation_walks_the_ladder_over_a_set_of_references() {
    let rig = rig(3004);
    let host = SimulatedCodeHost::new();
    let mut draft = host_request(1, None);
    draft.state = RefState::Draft;
    host.seed_request(draft);
    host.seed_request(host_request(2, None));
    let conn = connect(&rig);
    let r1 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();
    let r2 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 2)
        .unwrap();
    let t = task(&rig, "Ladder");
    rig.domain
        .link_task_to_reference(&rig.owner, t, r1.id, LinkSource::Manual)
        .unwrap();
    rig.domain
        .link_task_to_reference(&rig.owner, t, r2.id, LinkSource::Manual)
        .unwrap();

    // Opened (draft counts) → In Progress.
    rig.domain
        .ingest_host_event(
            &rig.owner,
            conn,
            &host,
            event(1, HostEventKind::Opened, T0 + 1),
        )
        .unwrap();
    assert_eq!(status(&rig, t), TaskStatus::InProgress);

    // Review activity → In Review.
    host.mutate_request(REPO, 1, |r| {
        r.state = RefState::Open;
        r.decision = RefDecision::ChangesRequested;
    });
    rig.domain
        .ingest_host_event(
            &rig.owner,
            conn,
            &host,
            event(1, HostEventKind::ReviewSubmitted, T0 + 2),
        )
        .unwrap();
    assert_eq!(status(&rig, t), TaskStatus::InReview);

    // One merges, one still open → stays In Review (not all terminal).
    host.mutate_request(REPO, 1, |r| {
        r.state = RefState::Merged;
        r.merged_at = Some(T0 + 3);
    });
    rig.domain
        .ingest_host_event(
            &rig.owner,
            conn,
            &host,
            event(1, HostEventKind::Merged, T0 + 3),
        )
        .unwrap();
    assert_eq!(status(&rig, t), TaskStatus::InReview);

    // The second closes unmerged: all terminal but not all merged
    // and at least one merged → Completed.
    host.mutate_request(REPO, 2, |r| {
        r.state = RefState::Closed;
        r.closed_at = Some(T0 + 4);
    });
    rig.domain
        .ingest_host_event(
            &rig.owner,
            conn,
            &host,
            event(2, HostEventKind::Closed, T0 + 4),
        )
        .unwrap();
    assert_eq!(status(&rig, t), TaskStatus::Completed);

    // The causes are recorded as automatic, naming the reference.
    let history = rig.domain.task_status_history(&rig.owner, t).unwrap();
    assert!(history
        .iter()
        .any(|h| h.cause_class == "automatic" && h.to == TaskStatus::Completed));
}

#[test]
fn automation_never_moves_backwards_and_never_touches_canceled() {
    let rig = rig(3005);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(1, None));
    let conn = connect(&rig);
    let r1 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();

    let done = task(&rig, "Already done");
    rig.domain
        .set_task_status(&rig.owner, done, TaskStatus::Completed)
        .unwrap();
    rig.domain
        .link_task_to_reference(&rig.owner, done, r1.id, LinkSource::Manual)
        .unwrap();
    rig.domain
        .ingest_host_event(
            &rig.owner,
            conn,
            &host,
            event(1, HostEventKind::Opened, T0 + 1),
        )
        .unwrap();
    assert_eq!(status(&rig, done), TaskStatus::Completed);

    let canceled = task(&rig, "Canceled");
    rig.domain
        .set_task_status(&rig.owner, canceled, TaskStatus::Canceled)
        .unwrap();
    rig.domain
        .link_task_to_reference(&rig.owner, canceled, r1.id, LinkSource::Manual)
        .unwrap();
    rig.domain
        .ingest_host_event(
            &rig.owner,
            conn,
            &host,
            event(1, HostEventKind::Opened, T0 + 2),
        )
        .unwrap();
    assert_eq!(status(&rig, canceled), TaskStatus::Canceled);
}

#[test]
fn automation_respects_a_manual_status_set_after_the_event() {
    let rig = rig(3006);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(1, None));
    let conn = connect(&rig);
    let r1 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();
    let t = task(&rig, "Manual wins");
    rig.domain
        .link_task_to_reference(&rig.owner, t, r1.id, LinkSource::Manual)
        .unwrap();
    // The member sets the Status by hand at T0+20 (the rig clock),
    // moving the Task to In Progress themselves.
    rig.clock.set(T0 + 20);
    rig.domain
        .set_task_status(&rig.owner, t, TaskStatus::InProgress)
        .unwrap();
    // A host event from BEFORE that manual set (T0+10) now arrives
    // carrying review activity: its target (In Review) must not
    // override the member's later manual decision.
    host.mutate_request(REPO, 1, |r| {
        r.decision = RefDecision::Approved;
    });
    rig.domain
        .ingest_host_event(
            &rig.owner,
            conn,
            &host,
            event(1, HostEventKind::ReviewSubmitted, T0 + 10),
        )
        .unwrap();
    assert_eq!(status(&rig, t), TaskStatus::InProgress);
    // An event from AFTER the manual set evaluates normally.
    rig.domain
        .ingest_host_event(
            &rig.owner,
            conn,
            &host,
            event(1, HostEventKind::ReviewSubmitted, T0 + 30),
        )
        .unwrap();
    assert_eq!(status(&rig, t), TaskStatus::InReview);
}

#[test]
fn automation_switch_off_stops_all_moves() {
    let rig = rig(3007);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(1, None));
    let conn = connect(&rig);
    let r1 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();
    let t = task(&rig, "Switched off");
    rig.domain
        .link_task_to_reference(&rig.owner, t, r1.id, LinkSource::Manual)
        .unwrap();
    rig.domain
        .set_code_automation_enabled(&rig.owner, false)
        .unwrap();
    assert!(!rig.domain.code_automation_enabled(rig.ws).unwrap());
    rig.domain
        .ingest_host_event(
            &rig.owner,
            conn,
            &host,
            event(1, HostEventKind::Opened, T0 + 1),
        )
        .unwrap();
    assert_eq!(status(&rig, t), TaskStatus::NotStarted);
}

#[test]
fn review_activity_notifies_participants_but_never_the_actor() {
    let rig = rig(3008);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(1, Some(rig.member.user_id)));
    let conn = connect(&rig);
    let r1 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();
    rig.domain
        .set_requested_reviewers(&rig.owner, r1.id, vec![rig.reviewer.user_id])
        .unwrap();
    let t = task(&rig, "Reviewed work");
    rig.domain
        .link_task_to_reference(&rig.owner, t, r1.id, LinkSource::Manual)
        .unwrap();

    let mut ev = event(1, HostEventKind::CommentAdded, T0 + 1);
    ev.actor_user_id = Some(rig.reviewer.user_id);
    ev.comment = Some(HostComment {
        host_comment_id: "c1".to_string(),
        author_label: "rev".to_string(),
        author_user_id: Some(rig.reviewer.user_id),
        body: "Please rework the parser.".to_string(),
        created_at: T0 + 1,
    });
    rig.domain
        .ingest_host_event(&rig.owner, conn, &host, ev)
        .unwrap();

    let reasons_for = |ctx: &ActorContext| {
        rig.domain
            .list_inbox(ctx, InboxView::Default, None, 0)
            .unwrap()
            .into_iter()
            .filter(|e| e.target_item_id == t)
            .flat_map(|e| e.reasons.into_iter().map(|r| r.reason))
            .collect::<Vec<_>>()
    };
    // The author is notified; the commenting reviewer is not.
    assert!(reasons_for(&rig.member).contains(&InboxReason::CodeChangeOutcome));
    assert!(!reasons_for(&rig.reviewer).contains(&InboxReason::CodeChangeOutcome));

    // The comment is mirrored for readers.
    let comments = rig.domain.list_code_comments(&rig.owner, r1.id).unwrap();
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].body, "Please rework the parser.");
}

#[test]
fn host_content_is_reader_only_while_the_line_is_visible_to_all() {
    let rig = rig(3009);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(1, None));
    let conn = connect(&rig);
    let r1 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();

    // A member who is not a reader sees title/state/decision, no diff.
    let view = rig.domain.read_reference(&rig.member, r1.id).unwrap();
    assert_eq!(view.reference.title, "Request 1");
    assert_eq!(view.reference.state, RefState::Open);
    assert!(view.diff_text.is_none());
    assert!(rig
        .domain
        .list_code_comments(&rig.member, r1.id)
        .unwrap()
        .is_empty());

    // The connector (a reader) sees the content.
    let view = rig.domain.read_reference(&rig.owner, r1.id).unwrap();
    assert_eq!(view.diff_text.as_deref(), Some("diff --git a/x b/x"));

    // Granting read access opens the content.
    rig.domain
        .grant_code_host_read(&rig.owner, conn, rig.member.user_id)
        .unwrap();
    let view = rig.domain.read_reference(&rig.member, r1.id).unwrap();
    assert!(view.diff_text.is_some());
}

#[test]
fn merge_rereads_mergeability_at_confirmation_time() {
    let rig = rig(3010);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(1, None));
    let conn = connect(&rig);
    let r1 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();
    let t = task(&rig, "Merge me");
    rig.domain
        .link_task_to_reference(&rig.owner, t, r1.id, LinkSource::Manual)
        .unwrap();

    // The host becomes unmergeable after the mirror was taken.
    host.mutate_request(REPO, 1, |r| {
        r.mergeable = false;
        r.merge_block_reason = Some("checks are failing".to_string());
    });
    let err = rig
        .domain
        .merge_reference(&rig.owner, r1.id, &host)
        .unwrap_err();
    assert!(format!("{err}").contains("checks are failing"));

    host.mutate_request(REPO, 1, |r| {
        r.mergeable = true;
        r.merge_block_reason = None;
    });
    let merged = rig
        .domain
        .merge_reference(&rig.owner, r1.id, &host)
        .unwrap();
    assert_eq!(merged.state, RefState::Merged);
    assert_eq!(status(&rig, t), TaskStatus::Completed);
}

#[test]
fn ceilings_bound_the_mirror() {
    let rig = rig(3011);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(1, None));
    let mut second = host_request(2, None);
    second.comments = (0..5)
        .map(|i| HostComment {
            host_comment_id: format!("c{i}"),
            author_label: "rev".to_string(),
            author_user_id: None,
            body: format!("note {i}"),
            created_at: T0 + i,
        })
        .collect();
    host.seed_request(second);
    let conn = connect(&rig);
    rig.domain
        .set_code_host_ceilings(&rig.owner, conn, 1, 3)
        .unwrap();
    rig.domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();
    // A second distinct request exceeds the connection ceiling.
    let err = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 2)
        .unwrap_err();
    assert!(format!("{err}").contains("mirror ceiling"));
    // Comments beyond the per-request ceiling are not mirrored:
    // raise the request ceiling and mirror request 2 fresh.
    rig.domain
        .set_code_host_ceilings(&rig.owner, conn, 10, 3)
        .unwrap();
    let r2 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 2)
        .unwrap();
    assert_eq!(
        rig.domain
            .list_code_comments(&rig.owner, r2.id)
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn disconnect_freezes_and_reconnect_reconciles() {
    let rig = rig(3012);
    let host = SimulatedCodeHost::new();
    host.seed_request(host_request(1, None));
    let conn = connect(&rig);
    let r1 = rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .unwrap();
    rig.domain.disconnect_code_host(&rig.owner, conn).unwrap();
    // While disconnected, host changes do not flow and mirroring refuses.
    host.mutate_request(REPO, 1, |r| {
        r.title = "Changed while away".to_string();
        r.state = RefState::Closed;
        r.closed_at = Some(T0 + 9);
    });
    assert!(rig
        .domain
        .mirror_request(&rig.owner, conn, &host, REPO, 1)
        .is_err());
    let frozen = rig.domain.read_reference(&rig.owner, r1.id).unwrap();
    assert_eq!(frozen.reference.title, "Request 1");

    rig.domain.reconnect_code_host(&rig.owner, conn).unwrap();
    let count = rig
        .domain
        .reconcile_code_host(&rig.owner, conn, &host)
        .unwrap();
    assert_eq!(count, 1);
    let after = rig.domain.read_reference(&rig.owner, r1.id).unwrap();
    assert_eq!(after.reference.title, "Changed while away");
    assert_eq!(after.reference.state, RefState::Closed);
}

#[test]
fn repository_scope_changes_are_administrative() {
    let rig = rig(3013);
    let conn = connect(&rig);
    // A plain member cannot widen the scope.
    assert!(rig
        .domain
        .set_code_host_repos(&rig.member, conn, vec!["other/repo".to_string()])
        .is_err());
    let updated = rig
        .domain
        .set_code_host_repos(
            &rig.owner,
            conn,
            vec![REPO.to_string(), "other/repo".to_string()],
        )
        .unwrap();
    assert_eq!(updated.repos.len(), 2);
}

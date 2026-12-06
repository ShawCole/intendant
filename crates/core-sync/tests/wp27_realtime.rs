//! WP27 acceptance tests: the sync engine driven live —
//! subscriptions deliver accepted events in order with no gaps,
//! resume loses and duplicates nothing observable, presence is
//! carried on the shared registry with access-filtered rosters
//! and expiry, and Document presence (WP11) behaves exactly as
//! before through the shared registry.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::{ActorContext, Config, Domain, Role};
use intendant_core_store::MemStore;
use intendant_core_sync::{Checkpoint, LiveSubscription, SyncEngine, SyncHealth};
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner: ActorContext,
    member: ActorContext,
    outsider: ActorContext,
    ws_id: intendant_core_domain::Id,
}

fn rig_seeded(seed: u64) -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(seed)),
        Config::default(),
    );
    let (_u, t) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&t.access_token, "Team", false)
        .unwrap();
    let owner = domain.actor_context(&t.access_token, ws.id).unwrap();
    let inv = domain
        .invite_member(&owner, "member@example.com", Role::Member)
        .unwrap();
    let (_u2, t2) = domain
        .complete_provider_sign_in("member@example.com", "Member")
        .unwrap();
    domain.accept_invitation(&t2.access_token, inv.id).unwrap();
    let member = domain.actor_context(&t2.access_token, ws.id).unwrap();
    // A member of a different workspace: no standing here.
    let (_u3, t3) = domain
        .complete_provider_sign_in("outsider@example.com", "Outsider")
        .unwrap();
    let ws2 = domain
        .create_workspace(&t3.access_token, "Other", false)
        .unwrap();
    let outsider = domain.actor_context(&t3.access_token, ws2.id).unwrap();
    Rig {
        domain,
        clock,
        owner,
        member,
        outsider,
        ws_id: ws.id,
    }
}

#[test]
fn subscription_delivers_events_in_order_without_gaps() {
    let rig = rig_seeded(2801);
    let engine = SyncEngine::new(&rig.domain);
    let mut sub = LiveSubscription::open(rig.ws_id, 0);
    // Drain whatever the workspace setup emitted.
    let mut seen: Vec<u64> = Vec::new();
    loop {
        let d = sub.poll(&engine).unwrap();
        seen.extend(d.events.iter().map(|e| e.seq));
        if !d.has_more {
            break;
        }
    }
    let base = *seen.last().unwrap_or(&0);
    // Three accepted changes.
    rig.domain.create_item(&rig.owner, "Task", "Alpha").unwrap();
    rig.domain.create_item(&rig.owner, "Task", "Beta").unwrap();
    rig.domain.create_item(&rig.owner, "Task", "Gamma").unwrap();
    let d = sub.poll(&engine).unwrap();
    let seqs: Vec<u64> = d.events.iter().map(|e| e.seq).collect();
    assert!(seqs.len() >= 3, "expected the three changes, got {seqs:?}");
    assert!(
        seqs.windows(2).all(|w| w[1] == w[0] + 1),
        "no gaps: {seqs:?}"
    );
    assert_eq!(seqs[0], base + 1);
    assert_eq!(d.health, SyncHealth::Current);
    // A second poll delivers nothing new.
    let d2 = sub.poll(&engine).unwrap();
    assert!(d2.events.is_empty());
}

#[test]
fn resume_from_checkpoint_replays_exactly_the_missed_events() {
    let rig = rig_seeded(2802);
    let engine = SyncEngine::new(&rig.domain);
    let head = engine.head(rig.ws_id).unwrap();
    rig.domain.create_item(&rig.owner, "Task", "One").unwrap();
    rig.domain.create_item(&rig.owner, "Task", "Two").unwrap();
    // A fresh subscription opened at the old head (a client that
    // was disconnected while the changes landed).
    let mut sub = LiveSubscription::open(rig.ws_id, head);
    let d = sub.poll(&engine).unwrap();
    assert_eq!(d.events.len(), 2);
    assert_eq!(d.next.after_seq, head + 2);
    // A checkpoint ahead of the head is diverged, as catch-up says.
    let future = Checkpoint {
        workspace_id: rig.ws_id,
        after_seq: head + 100,
    };
    assert_eq!(engine.health(future).unwrap(), SyncHealth::Diverged);
}

#[test]
fn presence_heartbeat_roster_and_expiry() {
    let rig = rig_seeded(2803);
    let doc = rig
        .domain
        .create_item(&rig.owner, "Document", "Spec")
        .unwrap();
    let engine = SyncEngine::new(&rig.domain);
    let roster = engine
        .presence_heartbeat(
            &rig.owner,
            doc.id,
            "document",
            serde_json::json!({"editing": true}),
        )
        .unwrap();
    assert_eq!(roster.len(), 1);
    assert_eq!(roster[0].user_id, rig.owner.user_id);
    // The member (who cannot open the owner's private document)
    // gets the indistinguishable not-found result.
    assert!(engine.presence_roster(&rig.member, doc.id).is_err());
    assert!(engine
        .presence_heartbeat(&rig.member, doc.id, "document", serde_json::json!({}))
        .is_err());
    // Share it, and the member's heartbeat joins the roster.
    rig.domain
        .grant_access(
            &rig.owner,
            doc.id,
            rig.member.user_id,
            intendant_core_domain::AccessLevel::Editor,
        )
        .unwrap();
    let roster = engine
        .presence_heartbeat(&rig.member, doc.id, "document", serde_json::json!({}))
        .unwrap();
    assert_eq!(roster.len(), 2);
    // Expiry: after the window, both heartbeats are gone.
    rig.clock.advance(31_000);
    let roster = engine.presence_roster(&rig.owner, doc.id).unwrap();
    assert!(
        roster.is_empty(),
        "expired presence must disappear: {roster:?}"
    );
    // Leave removes immediately.
    engine
        .presence_heartbeat(&rig.owner, doc.id, "document", serde_json::json!({}))
        .unwrap();
    engine.presence_leave(&rig.owner, doc.id);
    assert!(engine
        .presence_roster(&rig.owner, doc.id)
        .unwrap()
        .is_empty());
    // An outsider from another workspace learns nothing.
    assert!(engine.presence_roster(&rig.outsider, doc.id).is_err());
}

#[test]
fn document_presence_rides_the_shared_registry() {
    // WP11's surface, unchanged in expectation: join, list, leave.
    let rig = rig_seeded(2804);
    let doc = rig
        .domain
        .create_document(
            &rig.owner,
            "Shared Spec",
            intendant_core_domain::documents::Placement::Root,
            intendant_core_domain::richtext::RichText::from_plain("body"),
        )
        .unwrap();
    let present = rig
        .domain
        .join_presence(&rig.owner, doc.id, true, Some((1, 4)))
        .unwrap();
    assert_eq!(present.len(), 1);
    assert!(present[0].editing);
    assert_eq!(present[0].selection, Some((1, 4)));
    // The same presence is visible through the sync-layer roster:
    // one registry, not two.
    let engine = SyncEngine::new(&rig.domain);
    let roster = engine.presence_roster(&rig.owner, doc.id).unwrap();
    assert_eq!(roster.len(), 1);
    assert_eq!(roster[0].surface, "document");
    rig.domain.leave_presence(&rig.owner, doc.id);
    assert!(rig
        .domain
        .list_presence(&rig.owner, doc.id)
        .unwrap()
        .is_empty());
}

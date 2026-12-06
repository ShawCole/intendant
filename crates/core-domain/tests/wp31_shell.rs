//! WP31 acceptance tests (S26/S02): deep-link resolution with
//! the non-disclosure gradient, and restore-with-re-check
//! including the mobile reduction.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::layout::{DEVICE_DESKTOP, DEVICE_MOBILE};
use intendant_core_domain::shell::DeepLinkResolution;
use intendant_core_domain::{AccessLevel, ActorContext, Config, Domain, Id};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner: ActorContext,
    member: ActorContext,
    ws: Id,
}

fn rig(seed: u64) -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock,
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
        .invite_member(&owner, "dev@acme.test", intendant_core_domain::Role::Member)
        .unwrap();
    let (_u2, t2) = domain
        .complete_provider_sign_in("dev@acme.test", "Dev")
        .unwrap();
    domain.accept_invitation(&t2.access_token, inv.id).unwrap();
    let member = domain.actor_context(&t2.access_token, ws.id).unwrap();
    Rig {
        domain,
        owner,
        member,
        ws: ws.id,
    }
}

fn link(ws: Id, kind: &str, target: &str) -> String {
    format!("intendant://w/{}/{}/{}", ws.to_hex(), kind, target)
}

#[test]
fn deep_link_opens_an_item_the_member_can_open() {
    let rig = rig(3101);
    let item = rig
        .domain
        .create_item(&rig.owner, "Task", "Roadmap")
        .unwrap();
    let resolved = rig
        .domain
        .resolve_deep_link(&rig.owner, &link(rig.ws, "i", &item.id.to_hex()))
        .unwrap();
    assert_eq!(
        resolved,
        DeepLinkResolution::OpenItem {
            item_id: item.id,
            item_type: "Task".to_string(),
            title: "Roadmap".to_string(),
        }
    );
    // A surface link resolves as a surface.
    let resolved = rig
        .domain
        .resolve_deep_link(&rig.owner, &link(rig.ws, "p", "inbox"))
        .unwrap();
    assert_eq!(
        resolved,
        DeepLinkResolution::OpenSurface {
            surface: "inbox".to_string()
        }
    );
}

#[test]
fn inaccessible_and_nonexistent_are_the_same_answer() {
    let rig = rig(3102);
    // The owner's private item: the member has no grant.
    let item = rig
        .domain
        .create_item(&rig.owner, "Task", "Private")
        .unwrap();
    let inaccessible = rig
        .domain
        .resolve_deep_link(&rig.member, &link(rig.ws, "i", &item.id.to_hex()))
        .unwrap();
    let nonexistent = rig
        .domain
        .resolve_deep_link(
            &rig.member,
            &link(rig.ws, "i", &Id::from_counter(424_242).to_hex()),
        )
        .unwrap();
    assert_eq!(inaccessible, DeepLinkResolution::Indistinguishable);
    assert_eq!(inaccessible, nonexistent);
}

#[test]
fn malformed_links_land_on_the_inbox_with_a_plain_notice() {
    let rig = rig(3103);
    for bad in [
        "https://example.com/whatever",
        "intendant://w/not-hex/i/abc",
        "intendant://w/",
        "intendant://x/abc",
        "",
    ] {
        let resolved = rig.domain.resolve_deep_link(&rig.owner, bad).unwrap();
        match resolved {
            DeepLinkResolution::Malformed { notice } => {
                assert!(notice.contains("Inbox"), "notice: {notice}");
            }
            other => panic!("expected Malformed for {bad:?}, got {other:?}"),
        }
    }
}

#[test]
fn cross_workspace_links_switch_or_vanish() {
    let rig = rig(3104);
    // A second workspace the owner belongs to.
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
    let item2 = rig
        .domain
        .create_item(&owner2, "Task", "Elsewhere")
        .unwrap();
    let resolved = rig
        .domain
        .resolve_deep_link(&rig.owner, &link(ws2.id, "i", &item2.id.to_hex()))
        .unwrap();
    assert_eq!(
        resolved,
        DeepLinkResolution::SwitchWorkspace {
            workspace_id: ws2.id
        }
    );

    // A workspace the member does not belong to: indistinguishable.
    let resolved = rig
        .domain
        .resolve_deep_link(&rig.member, &link(ws2.id, "i", &item2.id.to_hex()))
        .unwrap();
    assert_eq!(resolved, DeepLinkResolution::Indistinguishable);
}

#[test]
fn restore_drops_panes_whose_items_are_gone_or_unopenable() {
    let rig = rig(3105);
    let shared = rig
        .domain
        .create_item(&rig.owner, "Task", "Shared")
        .unwrap();
    rig.domain
        .grant_access(
            &rig.owner,
            shared.id,
            rig.member.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    let gone = rig.domain.create_item(&rig.owner, "Task", "Gone").unwrap();
    rig.domain
        .grant_access(&rig.owner, gone.id, rig.member.user_id, AccessLevel::Viewer)
        .unwrap();
    rig.domain
        .save_layout(
            &rig.member,
            DEVICE_DESKTOP,
            serde_json::json!({
                "panes": [
                    { "surface": "inbox" },
                    { "surface": "item", "item_id": shared.id.to_hex() },
                    { "surface": "item", "item_id": gone.id.to_hex() },
                ],
                "focused": 2,
            }),
        )
        .unwrap();
    // The second item is deleted before the member's shell restores.
    rig.domain.delete_item(&rig.owner, gone.id).unwrap();
    let restored = rig
        .domain
        .restore_layout(&rig.member, DEVICE_DESKTOP)
        .unwrap();
    let panes = restored.document["panes"].as_array().unwrap();
    assert_eq!(panes.len(), 2);
    assert!(panes.iter().all(|p| p["item_id"] != gone.id.to_hex()));
    // Focus clamped onto a surviving pane.
    assert!(restored.document["focused"].as_u64().unwrap() < 2);
}

#[test]
fn restore_with_nothing_left_falls_back_to_the_inbox() {
    let rig = rig(3106);
    let item = rig.domain.create_item(&rig.owner, "Task", "Solo").unwrap();
    rig.domain
        .save_layout(
            &rig.member,
            DEVICE_DESKTOP,
            serde_json::json!({
                "panes": [ { "surface": "item", "item_id": item.id.to_hex() } ],
                "focused": 0,
            }),
        )
        .unwrap();
    // The member never had access; restore is the first-run layout.
    let restored = rig
        .domain
        .restore_layout(&rig.member, DEVICE_DESKTOP)
        .unwrap();
    assert_eq!(
        restored.document,
        serde_json::json!({ "panes": [ { "surface": "inbox" } ], "focused": 0 })
    );
}

#[test]
fn workspace_switching_is_total() {
    // The member belongs to two Workspaces; each has its own
    // layout and its own content, and switching presents the
    // target Workspace whole — nothing of the other bleeds
    // through (S26 rule 10).
    let rig = rig(3108);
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
    let item2 = rig
        .domain
        .create_item(&owner2, "Task", "Second only")
        .unwrap();
    rig.domain
        .save_layout(
            &owner2,
            DEVICE_DESKTOP,
            serde_json::json!({
                "panes": [ { "surface": "item", "item_id": item2.id.to_hex() } ],
                "focused": 0,
            }),
        )
        .unwrap();
    // In workspace 1 the same member's restore is the first-run
    // layout; in workspace 2 it is the saved one. The layouts —
    // and the access behind them — are per-Workspace, total on
    // switch.
    let in_first = rig
        .domain
        .restore_layout(&rig.owner, DEVICE_DESKTOP)
        .unwrap();
    assert_eq!(
        in_first.document,
        serde_json::json!({ "panes": [ { "surface": "inbox" } ], "focused": 0 })
    );
    let in_second = rig.domain.restore_layout(&owner2, DEVICE_DESKTOP).unwrap();
    assert_eq!(in_second.document["panes"][0]["item_id"], item2.id.to_hex());
    // And a link into workspace 2's item, resolved from
    // workspace 1, is a switch — never the item itself.
    let resolved = rig
        .domain
        .resolve_deep_link(&rig.owner, &link(ws2.id, "i", &item2.id.to_hex()))
        .unwrap();
    assert_eq!(
        resolved,
        DeepLinkResolution::SwitchWorkspace {
            workspace_id: ws2.id
        }
    );
}

#[test]
fn mobile_restore_is_a_single_pane_reduction() {
    let rig = rig(3107);
    let a = rig.domain.create_item(&rig.owner, "Task", "A").unwrap();
    let b = rig.domain.create_item(&rig.owner, "Task", "B").unwrap();
    rig.domain
        .save_layout(
            &rig.owner,
            DEVICE_MOBILE,
            serde_json::json!({
                "panes": [
                    { "surface": "item", "item_id": a.id.to_hex() },
                    { "surface": "item", "item_id": b.id.to_hex() },
                ],
                "focused": 1,
            }),
        )
        .unwrap();
    let restored = rig
        .domain
        .restore_layout(&rig.owner, DEVICE_MOBILE)
        .unwrap();
    let panes = restored.document["panes"].as_array().unwrap();
    assert_eq!(panes.len(), 1);
    assert_eq!(panes[0]["item_id"], b.id.to_hex());
}

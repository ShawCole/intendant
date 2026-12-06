//! WP8 acceptance tests (domain half), drawn from the S26
//! Section 11 matrix's layout legs: exact restore, first-run
//! state, structural pane rules, device-class keying (D9), and
//! total sign-out effect on stored layout. Shell behaviour
//! proper (focus routing, escape unwinding, rendering) is
//! exercised by the shell itself and its published keymap.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::layout::{DEVICE_DESKTOP, DEVICE_MOBILE, MAX_PANES};
use intendant_core_domain::{Config, Domain, Role};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: intendant_core_domain::ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock,
        Arc::new(TestEntropy::new(83)),
        Config::default(),
    );
    let (_o, tokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let token = tokens.access_token;
    let ws = domain.create_workspace(&token, "Team", false).unwrap();
    let owner_ctx = domain.actor_context(&token, ws.id).unwrap();
    Rig {
        domain,
        owner_ctx,
        ws,
    }
}

fn add_member(rig: &Rig, email: &str) -> intendant_core_domain::ActorContext {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, Role::Member)
        .unwrap();
    let (_user, tokens) = rig
        .domain
        .complete_provider_sign_in(email, "Member")
        .unwrap();
    rig.domain
        .accept_invitation(&tokens.access_token, invitation.id)
        .unwrap();
    rig.domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .unwrap()
}

#[test]
fn first_run_opens_the_unified_inbox_as_the_single_pane() {
    let rig = rig();
    let layout = rig
        .domain
        .get_layout(&rig.owner_ctx, DEVICE_DESKTOP)
        .unwrap();
    let panes = layout.document["panes"].as_array().unwrap();
    assert_eq!(panes.len(), 1);
    assert_eq!(panes[0]["surface"], "inbox");
    assert_eq!(layout.document["focused"], 0);
}

#[test]
fn test1_layout_restore_is_exact() {
    let rig = rig();
    let document = serde_json::json!({
        "panes": [
            { "surface": "inbox" },
            { "surface": "item", "item_id": "abc" },
            { "surface": "files" }
        ],
        "focused": 1,
        "widths": [0.3, 0.4, 0.3]
    });
    rig.domain
        .save_layout(&rig.owner_ctx, DEVICE_DESKTOP, document.clone())
        .unwrap();
    let restored = rig
        .domain
        .get_layout(&rig.owner_ctx, DEVICE_DESKTOP)
        .unwrap();
    assert_eq!(restored.document, document);
}

#[test]
fn layout_is_keyed_by_member_workspace_and_device_class() {
    let rig = rig();
    let member_ctx = add_member(&rig, "member@example.com");
    let desktop_doc = serde_json::json!({ "panes": [ { "surface": "tasks" } ], "focused": 0 });
    rig.domain
        .save_layout(&rig.owner_ctx, DEVICE_DESKTOP, desktop_doc.clone())
        .unwrap();
    // Another member, same class: first-run layout, not the owner's.
    let theirs = rig.domain.get_layout(&member_ctx, DEVICE_DESKTOP).unwrap();
    assert_eq!(theirs.document["panes"][0]["surface"], "inbox");
    // Same member, mobile class: independent.
    let mobile = rig
        .domain
        .get_layout(&rig.owner_ctx, DEVICE_MOBILE)
        .unwrap();
    assert_eq!(mobile.document["panes"][0]["surface"], "inbox");
    // Same member, desktop class: the saved document (D9 within-class sync).
    let mine = rig
        .domain
        .get_layout(&rig.owner_ctx, DEVICE_DESKTOP)
        .unwrap();
    assert_eq!(mine.document, desktop_doc);
    // Unknown device class refused.
    assert!(rig.domain.get_layout(&rig.owner_ctx, "fridge").is_err());
}

#[test]
fn structural_rules_pane_bounds_focus_and_one_item_one_pane() {
    let rig = rig();
    // Zero panes refused.
    assert!(rig
        .domain
        .save_layout(
            &rig.owner_ctx,
            DEVICE_DESKTOP,
            serde_json::json!({ "panes": [], "focused": 0 })
        )
        .is_err());
    // More than the recorded maximum refused.
    let too_many = serde_json::json!({
        "panes": (0..=MAX_PANES).map(|_| serde_json::json!({ "surface": "inbox" })).collect::<Vec<_>>(),
        "focused": 0
    });
    assert!(rig
        .domain
        .save_layout(&rig.owner_ctx, DEVICE_DESKTOP, too_many)
        .is_err());
    // Focus outside the pane range refused.
    assert!(rig
        .domain
        .save_layout(
            &rig.owner_ctx,
            DEVICE_DESKTOP,
            serde_json::json!({ "panes": [ { "surface": "inbox" } ], "focused": 3 })
        )
        .is_err());
    // A pane without a surface refused.
    assert!(rig
        .domain
        .save_layout(
            &rig.owner_ctx,
            DEVICE_DESKTOP,
            serde_json::json!({ "panes": [ { "item_id": "x" } ], "focused": 0 })
        )
        .is_err());
    // One item, one pane: the same item in two panes refused.
    assert!(rig
        .domain
        .save_layout(
            &rig.owner_ctx,
            DEVICE_DESKTOP,
            serde_json::json!({
                "panes": [
                    { "surface": "item", "item_id": "same" },
                    { "surface": "item", "item_id": "same" }
                ],
                "focused": 0
            })
        )
        .is_err());
}

#[test]
fn oversized_layout_document_refused() {
    let rig = rig();
    let big = serde_json::json!({
        "panes": [ { "surface": "inbox", "padding": "x".repeat(300_000) } ],
        "focused": 0
    });
    let err = rig
        .domain
        .save_layout(&rig.owner_ctx, DEVICE_DESKTOP, big)
        .unwrap_err();
    assert_eq!(err.class(), "unprocessable");
}

#[test]
fn test14_sign_out_clears_stored_layouts() {
    let rig = rig();
    let doc = serde_json::json!({ "panes": [ { "surface": "tasks" } ], "focused": 0 });
    rig.domain
        .save_layout(&rig.owner_ctx, DEVICE_DESKTOP, doc)
        .unwrap();
    rig.domain.clear_layouts(&rig.owner_ctx).unwrap();
    let after = rig
        .domain
        .get_layout(&rig.owner_ctx, DEVICE_DESKTOP)
        .unwrap();
    assert_eq!(after.document["panes"][0]["surface"], "inbox");
}

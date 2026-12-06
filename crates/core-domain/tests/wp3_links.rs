//! WP3 acceptance tests, drawn from the S03 Section 11 matrix.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::{
    AccessLevel, AnchorContext, Config, Domain, Endpoint, LinkKind, LinkState, Role,
};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000; // 2023-11-14T22:13:20Z

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: intendant_core_domain::ActorContext,
    ws: intendant_core_domain::Workspace,
    owner_token: String,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(11)),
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
        clock,
        owner_ctx,
        ws,
        owner_token: token,
    }
}

fn add_member(
    rig: &Rig,
    email: &str,
) -> (
    intendant_core_domain::UserAccount,
    intendant_core_domain::ActorContext,
) {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, Role::Member)
        .unwrap();
    let (user, tokens) = rig
        .domain
        .complete_provider_sign_in(email, "Member")
        .unwrap();
    rig.domain
        .accept_invitation(&tokens.access_token, invitation.id)
        .unwrap();
    let ctx = rig
        .domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .unwrap();
    (user, ctx)
}

fn doc(rig: &Rig, title: &str) -> intendant_core_domain::Item {
    rig.domain
        .create_item(&rig.owner_ctx, "Document", title)
        .unwrap()
}

#[test]
fn test1_mention_is_visible_from_both_ends() {
    let rig = rig();
    let a = doc(&rig, "Alpha");
    let b = doc(&rig, "Beta");
    rig.domain
        .add_mention(
            &rig.owner_ctx,
            a.id,
            Endpoint::Item(b.id),
            "see beta",
            AnchorContext::Body,
        )
        .unwrap();
    let backs = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(b.id), 0)
        .unwrap();
    assert_eq!(backs.len(), 1);
    assert_eq!(backs[0].source_item.as_ref().unwrap().id, a.id);
}

#[test]
fn test2_mentions_aggregate_into_one_link() {
    let rig = rig();
    let a = doc(&rig, "Alpha");
    let b = doc(&rig, "Beta");
    let mut link_id = None;
    for i in 0..3 {
        let (link, _occ) = rig
            .domain
            .add_mention(
                &rig.owner_ctx,
                a.id,
                Endpoint::Item(b.id),
                &format!("anchor {i}"),
                AnchorContext::Body,
            )
            .unwrap();
        match link_id {
            None => link_id = Some(link.id),
            Some(id) => assert_eq!(id, link.id),
        }
    }
    let backs = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(b.id), 0)
        .unwrap();
    assert_eq!(backs.len(), 1);
}

#[test]
fn test3_link_ends_only_with_its_last_backing() {
    let rig = rig();
    let a = doc(&rig, "Alpha");
    let b = doc(&rig, "Beta");
    let mut occs = Vec::new();
    for i in 0..3 {
        let (_l, occ) = rig
            .domain
            .add_mention(
                &rig.owner_ctx,
                a.id,
                Endpoint::Item(b.id),
                &format!("a{i}"),
                AnchorContext::Body,
            )
            .unwrap();
        occs.push(occ.id);
    }
    for (n, occ) in occs.iter().enumerate() {
        rig.domain.remove_occurrence(&rig.owner_ctx, *occ).unwrap();
        let backs = rig
            .domain
            .backlinks(&rig.owner_ctx, Endpoint::Item(b.id), 0)
            .unwrap();
        if n < 2 {
            assert_eq!(backs.len(), 1, "link must stay live with backings left");
        } else {
            assert_eq!(backs.len(), 0, "link ends with its last backing");
        }
    }
}

#[test]
fn test4_structural_backing_outlives_occurrence_removal() {
    let rig = rig();
    let a = doc(&rig, "Alpha");
    let b = doc(&rig, "Beta");
    let (link, occ) = rig
        .domain
        .add_mention(
            &rig.owner_ctx,
            a.id,
            Endpoint::Item(b.id),
            "embed",
            AnchorContext::Body,
        )
        .unwrap();
    rig.domain.strengthen_link(&rig.owner_ctx, link.id).unwrap();
    rig.domain
        .remove_occurrence(&rig.owner_ctx, occ.id)
        .unwrap();
    let backs = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(b.id), 0)
        .unwrap();
    assert_eq!(backs.len(), 1);
    assert_eq!(backs[0].link.state, LinkState::Live);
}

#[test]
fn test6_mention_label_is_the_current_label_at_read() {
    let rig = rig();
    let a = doc(&rig, "Alpha");
    let b = doc(&rig, "Beta");
    let (_l, occ) = rig
        .domain
        .add_mention(
            &rig.owner_ctx,
            a.id,
            Endpoint::Item(b.id),
            "see beta",
            AnchorContext::Body,
        )
        .unwrap();
    // Rename the target after the mention was written. Per the
    // recorded decision, mention labels follow the specification
    // pass: the current label at read.
    rig.domain
        .update_item_title(&rig.owner_ctx, b.id, "Beta Renamed")
        .unwrap();
    let view = rig.domain.render_mention(&rig.owner_ctx, occ.id).unwrap();
    assert_eq!(view.label.as_deref(), Some("Beta Renamed"));
    assert!(view.openable);
}

#[test]
fn test7_space_link_lifetime_binds_the_placement() {
    let rig = rig();
    let (member, _mctx) = add_member(&rig, "m@example.com");
    let item = doc(&rig, "Shared");
    let space = rig
        .domain
        .create_space(
            &rig.owner_ctx,
            intendant_core_domain::SpaceKind::Private,
            "room",
        )
        .unwrap();
    rig.domain
        .add_participant(&rig.owner_ctx, space.id, member.id)
        .unwrap();
    rig.domain
        .link_item_into_space(&rig.owner_ctx, space.id, item.id, AccessLevel::Editor)
        .unwrap();
    assert_eq!(
        rig.domain.access_level_for(member.id, &item).unwrap(),
        Some(AccessLevel::Editor)
    );
    rig.domain
        .unlink_item_from_space(&rig.owner_ctx, space.id, item.id)
        .unwrap();
    assert_eq!(rig.domain.access_level_for(member.id, &item).unwrap(), None);
}

#[test]
fn test8_deleting_the_target_breaks_the_link_not_the_source() {
    let rig = rig();
    let a = doc(&rig, "Alpha");
    let b = doc(&rig, "Beta");
    let (_l, occ) = rig
        .domain
        .add_mention(
            &rig.owner_ctx,
            a.id,
            Endpoint::Item(b.id),
            "see beta",
            AnchorContext::Body,
        )
        .unwrap();
    rig.domain.delete_item(&rig.owner_ctx, b.id).unwrap();
    let view = rig.domain.render_mention(&rig.owner_ctx, occ.id).unwrap();
    assert!(view.broken);
    assert_eq!(view.label, None);
    assert_eq!(view.item_type.as_deref(), Some("Document"));
    // The source is unrewritten and unaffected.
    let source = rig.domain.require_item(a.id).unwrap();
    assert_eq!(source.title, "Alpha");
    assert!(!source.deleted);
}

#[test]
fn test9_backlinks_never_reveal_unopenable_sources() {
    let rig = rig();
    let (member, mctx) = add_member(&rig, "m@example.com");
    let secret = doc(&rig, "Secret Source");
    let target = doc(&rig, "Target");
    rig.domain
        .grant_access(&rig.owner_ctx, target.id, member.id, AccessLevel::Viewer)
        .unwrap();
    rig.domain
        .add_mention(
            &rig.owner_ctx,
            secret.id,
            Endpoint::Item(target.id),
            "hidden",
            AnchorContext::Body,
        )
        .unwrap();
    let backs = rig
        .domain
        .backlinks(&mctx, Endpoint::Item(target.id), 0)
        .unwrap();
    assert_eq!(backs.len(), 0);
}

#[test]
fn test10_self_mentions_do_not_count_for_the_member() {
    let rig = rig();
    let mine = doc(&rig, "My Doc");
    let owner_id = rig.owner_ctx.user_id;
    rig.domain
        .add_mention(
            &rig.owner_ctx,
            mine.id,
            Endpoint::Member(owner_id),
            "me",
            AnchorContext::Body,
        )
        .unwrap();
    let backs = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Member(owner_id), 0)
        .unwrap();
    assert_eq!(backs.len(), 0);
}

#[test]
fn test11_date_reference_never_re_resolves() {
    let rig = rig();
    let a = doc(&rig, "Alpha");
    let (link, _occ) = rig
        .domain
        .add_date_reference(&rig.owner_ctx, a.id, "tomorrow", "tomorrow")
        .unwrap();
    let Endpoint::Date(instant) = link.target else {
        panic!("expected a date target");
    };
    // 2023-11-15T00:00:00Z
    assert_eq!(instant, 1_700_006_400_000);
    rig.clock.advance(10 * 86_400_000);
    let stored = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Date(instant), 0)
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].link.kind, LinkKind::DateReference);
}

#[test]
fn test12_candidates_never_include_unopenable_items() {
    let rig = rig();
    let (_member, mctx) = add_member(&rig, "m@example.com");
    let _secret = doc(&rig, "Secret Plans");
    let candidates = rig.domain.mention_candidates(&mctx, "Secret").unwrap();
    assert_eq!(candidates.len(), 0);
    let candidates = rig
        .domain
        .mention_candidates(&rig.owner_ctx, "Secret")
        .unwrap();
    assert_eq!(candidates.len(), 1);
}

#[test]
fn test18_cross_workspace_link_is_refused_and_creates_nothing() {
    let rig = rig();
    let a = doc(&rig, "Alpha");
    // A second workspace owned by someone else.
    let (_u2, t2) = rig
        .domain
        .complete_provider_sign_in("other@example.com", "Other")
        .unwrap();
    let ws2 = rig
        .domain
        .create_workspace(&t2.access_token, "Elsewhere", false)
        .unwrap();
    let ctx2 = rig.domain.actor_context(&t2.access_token, ws2.id).unwrap();
    let foreign = rig
        .domain
        .create_item(&ctx2, "Document", "Foreign")
        .unwrap();
    let err = rig
        .domain
        .add_mention(
            &rig.owner_ctx,
            a.id,
            Endpoint::Item(foreign.id),
            "x",
            AnchorContext::Body,
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    let backs = rig
        .domain
        .backlinks(&ctx2, Endpoint::Item(foreign.id), 0)
        .unwrap();
    assert_eq!(backs.len(), 0);
}

#[test]
fn test19_mention_of_a_deleted_target_is_refused() {
    let rig = rig();
    let a = doc(&rig, "Alpha");
    let b = doc(&rig, "Beta");
    rig.domain.delete_item(&rig.owner_ctx, b.id).unwrap();
    let err = rig
        .domain
        .add_mention(
            &rig.owner_ctx,
            a.id,
            Endpoint::Item(b.id),
            "x",
            AnchorContext::Body,
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
}

#[test]
fn test5_structural_attachment_appears_in_backlinks() {
    let rig = rig();
    let file = rig
        .domain
        .create_item(&rig.owner_ctx, "File", "photo.png")
        .unwrap();
    let document = doc(&rig, "Gallery");
    rig.domain
        .create_structural_link(
            &rig.owner_ctx,
            LinkKind::Attachment,
            Endpoint::Item(file.id),
            Endpoint::Item(document.id),
        )
        .unwrap();
    let backs = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(document.id), 0)
        .unwrap();
    assert_eq!(backs.len(), 1);
    assert_eq!(backs[0].link.kind, LinkKind::Attachment);
}

#[test]
fn owner_token_is_live_for_the_rig() {
    let rig = rig();
    assert!(rig
        .domain
        .actor_context(&rig.owner_token, rig.ws.id)
        .is_ok());
}

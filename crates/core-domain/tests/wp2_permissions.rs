//! WP2 acceptance tests, drawn from the S02 Section 11 matrix.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::{
    AcceptOutcome, AccessLevel, ActorContext, Config, Domain, Id, Role, SpaceKind,
};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    ws: intendant_core_domain::Workspace,
    owner_ctx: ActorContext,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock,
        Arc::new(TestEntropy::new(7)),
        Config::default(),
    );
    let (_o, otokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let otoken = otokens.access_token;
    let ws = domain.create_workspace(&otoken, "Team", false).unwrap();
    let owner_ctx = domain.actor_context(&otoken, ws.id).unwrap();
    Rig {
        domain,
        // The owner token is exercised through owner_ctx.
        ws,
        owner_ctx,
    }
}

/// Add a member by invitation and return (user, token, ctx).
fn add_member(
    rig: &Rig,
    email: &str,
    role: Role,
) -> (intendant_core_domain::UserAccount, String, ActorContext) {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, role)
        .unwrap();
    let (user, tokens) = rig
        .domain
        .complete_provider_sign_in(email, "Member")
        .unwrap();
    let token = tokens.access_token;
    match rig.domain.accept_invitation(&token, invitation.id).unwrap() {
        AcceptOutcome::Accepted(_) => {}
        other => panic!("{other:?}"),
    }
    let ctx = rig.domain.actor_context(&token, rig.ws.id).unwrap();
    (user, token, ctx)
}

fn level_of(rig: &Rig, user: Id, item: &intendant_core_domain::Item) -> Option<AccessLevel> {
    rig.domain.access_level_for(user, item).unwrap()
}

#[test]
fn test1_channel_sharing_gives_space_members_the_level() {
    let rig = rig();
    let (member, _t, _c) = add_member(&rig, "m1@example.com", Role::Member);
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Spec")
        .unwrap();
    let space = rig
        .domain
        .create_space(&rig.owner_ctx, SpaceKind::Private, "room")
        .unwrap();
    rig.domain
        .add_participant(&rig.owner_ctx, space.id, member.id)
        .unwrap();
    rig.domain
        .place_item_in_space(&rig.owner_ctx, space.id, item.id, AccessLevel::Editor)
        .unwrap();
    assert_eq!(level_of(&rig, member.id, &item), Some(AccessLevel::Editor));
}

#[test]
fn test2_late_joiner_sees_everything_linked_before_they_joined() {
    let rig = rig();
    let (member, _t, mctx) = add_member(&rig, "m1@example.com", Role::Member);
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Spec")
        .unwrap();
    let space = rig
        .domain
        .create_space(&rig.owner_ctx, SpaceKind::Private, "room")
        .unwrap();
    rig.domain
        .place_item_in_space(&rig.owner_ctx, space.id, item.id, AccessLevel::Viewer)
        .unwrap();
    assert_eq!(level_of(&rig, member.id, &item), None);
    rig.domain
        .add_participant(&rig.owner_ctx, space.id, member.id)
        .unwrap();
    // Immediately visible after joining, no re-share needed.
    assert_eq!(level_of(&rig, member.id, &item), Some(AccessLevel::Viewer));
    let _ = mctx;
}

#[test]
fn test3_most_permissive_wins() {
    let rig = rig();
    let (member, _t, _c) = add_member(&rig, "m1@example.com", Role::Member);
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Spec")
        .unwrap();
    rig.domain
        .grant_access(&rig.owner_ctx, item.id, member.id, AccessLevel::Editor)
        .unwrap();
    let space = rig
        .domain
        .create_space(&rig.owner_ctx, SpaceKind::Private, "room")
        .unwrap();
    rig.domain
        .add_participant(&rig.owner_ctx, space.id, member.id)
        .unwrap();
    rig.domain
        .place_item_in_space(&rig.owner_ctx, space.id, item.id, AccessLevel::Viewer)
        .unwrap();
    assert_eq!(level_of(&rig, member.id, &item), Some(AccessLevel::Editor));
}

#[test]
fn test8_leaving_ends_channel_sharing_but_not_direct_grants() {
    let rig = rig();
    let (member, _t, mctx) = add_member(&rig, "m1@example.com", Role::Member);
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Spec")
        .unwrap();
    rig.domain
        .grant_access(&rig.owner_ctx, item.id, member.id, AccessLevel::Viewer)
        .unwrap();
    let space = rig
        .domain
        .create_space(&rig.owner_ctx, SpaceKind::Private, "room")
        .unwrap();
    rig.domain
        .add_participant(&rig.owner_ctx, space.id, member.id)
        .unwrap();
    rig.domain
        .place_item_in_space(&rig.owner_ctx, space.id, item.id, AccessLevel::Editor)
        .unwrap();
    assert_eq!(level_of(&rig, member.id, &item), Some(AccessLevel::Editor));
    rig.domain.leave_space(&mctx, space.id).unwrap();
    // Channel level gone at once; the direct grant survives untouched.
    assert_eq!(level_of(&rig, member.id, &item), Some(AccessLevel::Viewer));
}

#[test]
fn test13_denied_is_indistinguishable_from_nonexistent() {
    let rig = rig();
    let (member, _t, mctx) = add_member(&rig, "m1@example.com", Role::Member);
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Secret")
        .unwrap();
    assert_eq!(level_of(&rig, member.id, &item), None);
    let err = rig
        .domain
        .require_level(&mctx, item.id, AccessLevel::Viewer)
        .unwrap_err();
    assert_eq!(err.class(), "not_found");
    let err2 = rig
        .domain
        .require_level(&mctx, Id::from_counter(999), AccessLevel::Viewer)
        .unwrap_err();
    assert_eq!(err2.class(), err.class());
}

#[test]
fn test14_15_grant_authority_bounds() {
    let rig = rig();
    let (viewer, _t, vctx) = add_member(&rig, "v@example.com", Role::Member);
    let (editor, _t2, ectx) = add_member(&rig, "e@example.com", Role::Member);
    let (third, _t3, _c3) = add_member(&rig, "t@example.com", Role::Member);
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Spec")
        .unwrap();
    rig.domain
        .grant_access(&rig.owner_ctx, item.id, viewer.id, AccessLevel::Viewer)
        .unwrap();
    rig.domain
        .grant_access(&rig.owner_ctx, item.id, editor.id, AccessLevel::Editor)
        .unwrap();
    // A Viewer cannot grant at all.
    assert!(rig
        .domain
        .grant_access(&vctx, item.id, third.id, AccessLevel::Viewer)
        .is_err());
    // An Editor cannot create an Owner grant.
    assert!(rig
        .domain
        .grant_access(&ectx, item.id, third.id, AccessLevel::Owner)
        .is_err());
    // An Editor can grant up to their own level.
    assert!(rig
        .domain
        .grant_access(&ectx, item.id, third.id, AccessLevel::Editor)
        .is_ok());
}

#[test]
fn test12_unsupported_level_is_rejected_not_downgraded() {
    let rig = rig();
    let (member, _t, _c) = add_member(&rig, "m1@example.com", Role::Member);
    let canvas = rig
        .domain
        .create_item(&rig.owner_ctx, "Canvas", "Board")
        .unwrap();
    let err = rig
        .domain
        .grant_access(&rig.owner_ctx, canvas.id, member.id, AccessLevel::Owner)
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    assert_eq!(level_of(&rig, member.id, &canvas), None);
}

#[test]
fn test5_16_public_link_read_only_and_regeneration() {
    let rig = rig();
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Public")
        .unwrap();
    let (_link, token) = rig
        .domain
        .create_public_link(&rig.owner_ctx, item.id)
        .unwrap();
    // A person with no account resolves the link to the item.
    let resolved = rig.domain.resolve_public_link(&token).unwrap();
    assert_eq!(resolved.id, item.id);
    // Regeneration invalidates the old bearer value immediately.
    let links = rig
        .domain
        .scan::<intendant_core_domain::PublicLink>(intendant_core_domain::coll::PUBLIC_LINKS, "")
        .unwrap();
    let new_token = rig
        .domain
        .regenerate_public_link(&rig.owner_ctx, links[0].id)
        .unwrap();
    assert!(rig.domain.resolve_public_link(&token).is_err());
    assert!(rig.domain.resolve_public_link(&new_token).is_ok());
}

#[test]
fn test4_18_ownership_transfer_rules() {
    let rig = rig();
    let (heir, _t, _c) = add_member(&rig, "heir@example.com", Role::Member);
    let (nobody, _t2, _c2) = add_member(&rig, "nobody@example.com", Role::Member);
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Spec")
        .unwrap();
    // Transfer to someone without Editor standing is refused.
    assert!(rig
        .domain
        .transfer_ownership(&rig.owner_ctx, item.id, nobody.id)
        .is_err());
    rig.domain
        .grant_access(&rig.owner_ctx, item.id, heir.id, AccessLevel::Editor)
        .unwrap();
    rig.domain
        .transfer_ownership(&rig.owner_ctx, item.id, heir.id)
        .unwrap();
    let after = rig.domain.require_item(item.id).unwrap();
    assert_eq!(after.owner_id, heir.id);
    // The former owner is an Editor by default.
    let owner_user = rig.owner_ctx.user_id;
    assert_eq!(
        level_of(&rig, owner_user, &after),
        Some(AccessLevel::Editor)
    );
    assert_eq!(level_of(&rig, heir.id, &after), Some(AccessLevel::Owner));
}

#[test]
fn test10_26_guest_containment() {
    let rig = rig();
    let scoped = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Scoped")
        .unwrap();
    let other = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Other")
        .unwrap();
    let participation = rig
        .domain
        .create_guest_participation("booking", scoped.id, rig.owner_ctx.user_id)
        .unwrap();
    assert_eq!(
        rig.domain
            .guest_item_access(&participation, &scoped)
            .unwrap(),
        Some(AccessLevel::Viewer)
    );
    assert_eq!(
        rig.domain
            .guest_item_access(&participation, &other)
            .unwrap(),
        None
    );
}

#[test]
fn team_space_visibility_is_a_derived_grant_without_joining() {
    let rig = rig();
    let (member, _t, _c) = add_member(&rig, "m1@example.com", Role::Member);
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Team Doc")
        .unwrap();
    let space = rig
        .domain
        .create_space(&rig.owner_ctx, SpaceKind::Team, "general")
        .unwrap();
    rig.domain
        .place_item_in_space(&rig.owner_ctx, space.id, item.id, AccessLevel::Commenter)
        .unwrap();
    // Never joined; team kind itself grants the read.
    assert!(!rig.domain.is_participant(space.id, member.id).unwrap());
    assert_eq!(
        level_of(&rig, member.id, &item),
        Some(AccessLevel::Commenter)
    );
}

#[test]
fn space_kind_is_immutable() {
    let rig = rig();
    let space = rig
        .domain
        .create_space(&rig.owner_ctx, SpaceKind::Private, "room")
        .unwrap();
    // The substrate exposes no kind mutation at all; the stored kind
    // is the created kind.
    let stored = rig.domain.space_by_id(space.id).unwrap().unwrap();
    assert_eq!(stored.kind, SpaceKind::Private);
}

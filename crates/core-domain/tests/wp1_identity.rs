//! WP1 acceptance tests, drawn from the S01 Section 11 matrix.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::{coll, AcceptOutcome, Config, Domain, Id, MembershipState, Role};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(42)),
        Config::default(),
    );
    Rig { domain, clock }
}

fn sign_up(rig: &Rig, email: &str, name: &str) -> (intendant_core_domain::UserAccount, String) {
    let (user, tokens) = rig.domain.complete_provider_sign_in(email, name).unwrap();
    (user, tokens.access_token)
}

fn user_count(rig: &Rig) -> usize {
    rig.domain
        .scan::<intendant_core_domain::UserAccount>(coll::USERS, "")
        .unwrap()
        .len()
}

#[test]
fn test1_provider_signup_creates_one_account_and_session() {
    let rig = rig();
    let (user, token) = sign_up(&rig, "ada@example.com", "Ada");
    assert_eq!(user_count(&rig), 1);
    let ws = rig.domain.create_workspace(&token, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&token, ws.id).unwrap();
    assert_eq!(ctx.user_id, user.id);
    assert_eq!(ctx.role, Role::Owner);
}

#[test]
fn test2_workspace_creation_is_atomic_with_owner_membership() {
    let rig = rig();
    let (_user, token) = sign_up(&rig, "ada@example.com", "Ada");
    let ws = rig.domain.create_workspace(&token, "Team", false).unwrap();
    let members = rig.domain.active_memberships(ws.id).unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].role, Role::Owner);
}

#[test]
fn test3_invite_and_accept_creates_membership_and_notifies() {
    let rig = rig();
    let (_owner, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let octx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    let invitation = rig
        .domain
        .invite_member(&octx, "guest@example.com", Role::Member)
        .unwrap();
    let (_guest, gtoken) = sign_up(&rig, "guest@example.com", "Guest");
    let outcome = rig
        .domain
        .accept_invitation(&gtoken, invitation.id)
        .unwrap();
    let mid = match outcome {
        AcceptOutcome::Accepted(id) => id,
        other => panic!("expected acceptance, got {other:?}"),
    };
    let membership = rig.domain.membership_by_id(mid).unwrap().unwrap();
    assert_eq!(membership.role, Role::Member);
    assert_eq!(membership.state, MembershipState::Active);
    let stored = rig
        .domain
        .load::<intendant_core_domain::Invitation>(coll::INVITATIONS, &invitation.id.to_hex())
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.state,
        intendant_core_domain::InvitationState::Accepted
    );
    let events = rig.domain.events_since(0).unwrap();
    assert!(events.iter().any(|e| e.kind == "invitation.accepted"));
}

#[test]
fn test4_switching_workspace_reuses_the_session() {
    let rig = rig();
    let (_user, token) = sign_up(&rig, "ada@example.com", "Ada");
    let ws1 = rig.domain.create_workspace(&token, "One", false).unwrap();
    let ws2 = rig.domain.create_workspace(&token, "Two", false).unwrap();
    let ctx1 = rig.domain.actor_context(&token, ws1.id).unwrap();
    let ctx2 = rig.domain.actor_context(&token, ws2.id).unwrap();
    assert_eq!(ctx1.workspace_id, ws1.id);
    assert_eq!(ctx2.workspace_id, ws2.id);
    let listed = rig.domain.list_my_workspaces(&token).unwrap();
    assert_eq!(listed.len(), 2);
}

#[test]
fn test5_external_identity_full_scope_signals_sync() {
    let rig = rig();
    let (_user, token) = sign_up(&rig, "ada@example.com", "Ada");
    let ws = rig.domain.create_workspace(&token, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&token, ws.id).unwrap();
    let record = rig
        .domain
        .connect_external_identity(&ctx, "mail-provider", "ada@example.com", true)
        .unwrap();
    assert_eq!(
        record.state,
        intendant_core_domain::ExternalIdentityState::Connected
    );
    let events = rig.domain.events_since(0).unwrap();
    assert!(events.iter().any(|e| e.kind == "sync.start_requested"));
}

#[test]
fn test6_and_26_guest_participation_is_confined_to_its_scope() {
    let rig = rig();
    let host = Id::from_counter(100);
    let other = Id::from_counter(200);
    let scope = Id::from_counter(300);
    let participation = rig
        .domain
        .create_guest_participation("booking", scope, host)
        .unwrap();
    assert!(rig
        .domain
        .guest_scope_check(participation.id, "booking", scope)
        .is_ok());
    // A reference bound to one scope validates against no other.
    assert!(rig
        .domain
        .guest_scope_check(participation.id, "booking", other)
        .is_err());
    assert!(rig
        .domain
        .guest_scope_check(participation.id, "meeting", scope)
        .is_err());
}

#[test]
fn test7_email_length_boundary_254_ok_255_rejected() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    let at_max = format!("{}@example.com", "a".repeat(242));
    assert_eq!(at_max.len(), 254);
    assert!(rig
        .domain
        .invite_member(&ctx, &at_max, Role::Member)
        .is_ok());
    let over = format!("{}@example.com", "a".repeat(243));
    assert_eq!(over.len(), 255);
    assert!(rig.domain.invite_member(&ctx, &over, Role::Member).is_err());
}

#[test]
fn test8_domain_case_variant_resolves_to_existing_account() {
    let rig = rig();
    let (first, _) = sign_up(&rig, "Person@Example.COM", "Person");
    let (second, _) = sign_up(&rig, "person@example.com", "Person Again");
    assert_eq!(first.id, second.id);
    assert_eq!(user_count(&rig), 1);
}

#[test]
fn test9_whitespace_display_name_rejected() {
    let rig = rig();
    assert!(rig
        .domain
        .complete_provider_sign_in("ada@example.com", "   ")
        .is_err());
    assert_eq!(user_count(&rig), 0);
}

#[test]
fn test10_duplicate_workspace_names_are_distinguishable() {
    let rig = rig();
    let (_u, token) = sign_up(&rig, "ada@example.com", "Ada");
    let a = rig.domain.create_workspace(&token, "Same", false).unwrap();
    let b = rig.domain.create_workspace(&token, "Same", false).unwrap();
    assert_ne!(a.id, b.id);
    let listed = rig.domain.list_my_workspaces(&token).unwrap();
    assert_eq!(listed.len(), 2);
}

#[test]
fn test11_invitation_expiry_is_deterministic_at_the_instant() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    let invitation = rig
        .domain
        .invite_member(&ctx, "guest@example.com", Role::Member)
        .unwrap();
    let (_g, _gtoken) = sign_up(&rig, "guest@example.com", "Guest");
    rig.clock.set(invitation.expires_at);
    // A fresh session at the expiry instant: the original access
    // token has itself expired by then, by design.
    let (_g2, gtoken) = sign_up(&rig, "guest@example.com", "Guest");
    let first = rig.domain.accept_invitation(&gtoken, invitation.id);
    assert!(first.is_err());
    let second = rig.domain.accept_invitation(&gtoken, invitation.id);
    assert!(second.is_err());
    let stored = rig
        .domain
        .load::<intendant_core_domain::Invitation>(coll::INVITATIONS, &invitation.id.to_hex())
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.state,
        intendant_core_domain::InvitationState::Expired
    );
}

#[test]
fn test13_acceptance_by_a_different_address_is_refused_quietly() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    let invitation = rig
        .domain
        .invite_member(&ctx, "invited@example.com", Role::Member)
        .unwrap();
    let (_other, other_token) = sign_up(&rig, "other@example.com", "Other");
    let err = rig
        .domain
        .accept_invitation(&other_token, invitation.id)
        .unwrap_err();
    assert_eq!(err.class(), "unauthorised");
    assert!(rig
        .domain
        .active_membership(
            ws.id,
            rig.domain
                .user_by_email("other@example.com")
                .unwrap()
                .unwrap()
                .id
        )
        .unwrap()
        .is_none());
}

#[test]
fn test14_terminal_invitation_cannot_be_accepted_twice() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    let invitation = rig
        .domain
        .invite_member(&ctx, "guest@example.com", Role::Member)
        .unwrap();
    let (guest, gtoken) = sign_up(&rig, "guest@example.com", "Guest");
    rig.domain
        .accept_invitation(&gtoken, invitation.id)
        .unwrap();
    let again = rig
        .domain
        .accept_invitation(&gtoken, invitation.id)
        .unwrap();
    assert!(matches!(again, AcceptOutcome::AlreadyAccepted(_)));
    let members = rig.domain.active_memberships(ws.id).unwrap();
    assert_eq!(members.iter().filter(|m| m.user_id == guest.id).count(), 1);
}

#[test]
fn test15_member_cannot_change_roles_or_remove() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let octx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    let invitation = rig
        .domain
        .invite_member(&octx, "member@example.com", Role::Member)
        .unwrap();
    let (_m, mtoken) = sign_up(&rig, "member@example.com", "Member");
    let mid = match rig
        .domain
        .accept_invitation(&mtoken, invitation.id)
        .unwrap()
    {
        AcceptOutcome::Accepted(id) => id,
        other => panic!("{other:?}"),
    };
    let mctx = rig.domain.actor_context(&mtoken, ws.id).unwrap();
    assert!(rig.domain.change_role(&mctx, mid, Role::Admin).is_err());
    assert!(rig.domain.remove_member(&mctx, octx.membership_id).is_err());
}

#[test]
fn test16_last_owner_cannot_be_removed_or_demoted() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    assert!(rig
        .domain
        .change_role(&ctx, ctx.membership_id, Role::Admin)
        .is_err());
    assert!(rig.domain.remove_member(&ctx, ctx.membership_id).is_err());
    let m = rig
        .domain
        .membership_by_id(ctx.membership_id)
        .unwrap()
        .unwrap();
    assert_eq!(m.role, Role::Owner);
    assert_eq!(m.state, MembershipState::Active);
}

#[test]
fn test17_removal_invalidates_context_for_that_workspace_only() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws1 = rig.domain.create_workspace(&otoken, "One", false).unwrap();
    let ws2 = rig.domain.create_workspace(&otoken, "Two", false).unwrap();
    let octx1 = rig.domain.actor_context(&otoken, ws1.id).unwrap();
    let invitation = rig
        .domain
        .invite_member(&octx1, "member@example.com", Role::Member)
        .unwrap();
    let (_m, mtoken) = sign_up(&rig, "member@example.com", "Member");
    let mid = match rig
        .domain
        .accept_invitation(&mtoken, invitation.id)
        .unwrap()
    {
        AcceptOutcome::Accepted(id) => id,
        other => panic!("{other:?}"),
    };
    // The member also joins ws2 by creating it themselves.
    let own = rig.domain.create_workspace(&mtoken, "Mine", false).unwrap();
    rig.domain.remove_member(&octx1, mid).unwrap();
    assert!(rig.domain.actor_context(&mtoken, ws1.id).is_err());
    assert!(rig.domain.actor_context(&mtoken, own.id).is_ok());
    let _ = ws2;
}

#[test]
fn test19_revoked_provider_grant_puts_identity_in_error() {
    let rig = rig();
    let (_u, token) = sign_up(&rig, "ada@example.com", "Ada");
    let ws = rig.domain.create_workspace(&token, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&token, ws.id).unwrap();
    let record = rig
        .domain
        .connect_external_identity(&ctx, "mail-provider", "ada@example.com", true)
        .unwrap();
    let updated = rig
        .domain
        .refresh_external_identity(record.id, true)
        .unwrap();
    assert_eq!(
        updated.state,
        intendant_core_domain::ExternalIdentityState::Error
    );
    // Account and memberships are unaffected.
    assert!(rig.domain.actor_context(&token, ws.id).is_ok());
}

#[test]
fn test20_suspension_revokes_all_sessions_and_sign_in() {
    let rig = rig();
    let (user, token) = sign_up(&rig, "ada@example.com", "Ada");
    let ws = rig.domain.create_workspace(&token, "Team", false).unwrap();
    assert!(rig.domain.actor_context(&token, ws.id).is_ok());
    rig.domain.set_user_suspended(user.id, true).unwrap();
    assert!(rig.domain.actor_context(&token, ws.id).is_err());
    assert!(rig
        .domain
        .complete_provider_sign_in("ada@example.com", "Ada")
        .is_err());
}

#[test]
fn test21_concurrent_signups_yield_exactly_one_account() {
    let rig = rig();
    let domain = Arc::new(rig.domain);
    let mut handles = Vec::new();
    for name in ["Racer", "Racer Two"] {
        let d = domain.clone();
        handles.push(std::thread::spawn(move || {
            d.complete_provider_sign_in("Racer@Example.COM", name)
                .unwrap()
                .0
                .id
        }));
    }
    let ids: Vec<Id> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(ids[0], ids[1]);
    let users = domain
        .scan::<intendant_core_domain::UserAccount>(coll::USERS, "")
        .unwrap();
    assert_eq!(users.len(), 1);
}

#[test]
fn test22_concurrent_acceptances_yield_exactly_one_membership() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let octx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    let invitation = rig
        .domain
        .invite_member(&octx, "guest@example.com", Role::Member)
        .unwrap();
    let (guest, gtoken) = sign_up(&rig, "guest@example.com", "Guest");
    let domain = Arc::new(rig.domain);
    let mut handles = Vec::new();
    for _ in 0..2 {
        let d = domain.clone();
        let t = gtoken.clone();
        handles.push(std::thread::spawn(move || {
            d.accept_invitation(&t, invitation.id).unwrap()
        }));
    }
    let outcomes: Vec<AcceptOutcome> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert!(outcomes
        .iter()
        .any(|o| matches!(o, AcceptOutcome::Accepted(_))));
    let members = domain.active_memberships(ws.id).unwrap();
    assert_eq!(members.iter().filter(|m| m.user_id == guest.id).count(), 1);
}

#[test]
fn test23_concurrent_role_change_and_removal_settle_consistently() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let octx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    // A second owner, so both operations are individually lawful.
    let invitation = rig
        .domain
        .invite_member(&octx, "two@example.com", Role::Owner)
        .unwrap();
    let (_t, ttoken) = sign_up(&rig, "two@example.com", "Two");
    let mid = match rig
        .domain
        .accept_invitation(&ttoken, invitation.id)
        .unwrap()
    {
        AcceptOutcome::Accepted(id) => id,
        other => panic!("{other:?}"),
    };
    let domain = Arc::new(rig.domain);
    let d1 = domain.clone();
    let ctx1 = octx.clone();
    let h1 = std::thread::spawn(move || d1.change_role(&ctx1, mid, Role::Member));
    let d2 = domain.clone();
    let ctx2 = octx.clone();
    let h2 = std::thread::spawn(move || d2.remove_member(&ctx2, mid));
    let _ = h1.join().unwrap();
    let _ = h2.join().unwrap();
    let final_m = domain.membership_by_id(mid).unwrap().unwrap();
    // Exactly one final state: removed, or active with the new role.
    let consistent = final_m.state == MembershipState::Removed
        || (final_m.state == MembershipState::Active && final_m.role == Role::Member);
    assert!(consistent, "final state was {final_m:?}");
    let audit = domain
        .scan::<intendant_core_domain::AuditEntry>("audit", "")
        .unwrap();
    assert!(audit
        .iter()
        .any(|a| a.act == "member.change_role" || a.act == "member.remove"));
}

#[test]
fn test24_address_normalisation_vector() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    let invitation = rig
        .domain
        .invite_member(&ctx, "  Invited@EXAMPLE.com ", Role::Admin)
        .unwrap();
    let (_g, gtoken) = sign_up(&rig, "invited@example.com", "Invited");
    let mid = match rig
        .domain
        .accept_invitation(&gtoken, invitation.id)
        .unwrap()
    {
        AcceptOutcome::Accepted(id) => id,
        other => panic!("{other:?}"),
    };
    let m = rig.domain.membership_by_id(mid).unwrap().unwrap();
    assert_eq!(m.role, Role::Admin);
    assert_eq!(m.workspace_id, ws.id);
}

#[test]
fn test25_identifier_opacity_both_directions() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@example.com", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Team", false).unwrap();
    let ctx = rig.domain.actor_context(&otoken, ws.id).unwrap();
    // A membership identifier where a workspace identifier is required.
    assert!(rig
        .domain
        .actor_context(&otoken, ctx.membership_id)
        .is_err());
    // A workspace identifier where a membership identifier is required.
    assert!(rig.domain.change_role(&ctx, ws.id, Role::Member).is_err());
}

#[test]
fn code_flow_validity_single_use_and_error_wording() {
    let rig = rig();
    let code = rig.domain.request_sign_in_code("new@example.com").unwrap();
    // Wrong code: "not accepted" wording, distinct from no-outstanding.
    let err = rig
        .domain
        .redeem_sign_in_code("new@example.com", "000000")
        .unwrap_err();
    if code != "000000" {
        assert!(err.message().contains("not accepted"), "{}", err.message());
    }
    let (user, _tokens) = rig
        .domain
        .redeem_sign_in_code("new@example.com", &code)
        .unwrap();
    assert_eq!(user.email, "new@example.com");
    // Single use: a second redemption reports no outstanding sign-in.
    let err = rig
        .domain
        .redeem_sign_in_code("new@example.com", &code)
        .unwrap_err();
    assert!(
        err.message().contains("no outstanding"),
        "{}",
        err.message()
    );
    // No code was ever requested for this address.
    let err = rig
        .domain
        .redeem_sign_in_code("ghost@example.com", "123456")
        .unwrap_err();
    assert!(
        err.message().contains("no outstanding"),
        "{}",
        err.message()
    );
}

#[test]
fn code_expires_after_three_minutes() {
    let rig = rig();
    let code = rig.domain.request_sign_in_code("ada@example.com").unwrap();
    rig.clock.advance(179_000);
    assert!(rig
        .domain
        .redeem_sign_in_code("ada@example.com", &code)
        .is_ok());
    let code2 = rig.domain.request_sign_in_code("ada@example.com").unwrap();
    rig.clock.advance(181_000);
    assert!(rig
        .domain
        .redeem_sign_in_code("ada@example.com", &code2)
        .is_err());
}

#[test]
fn access_token_life_is_exactly_one_hour() {
    let rig = rig();
    let (_u, token) = sign_up(&rig, "ada@example.com", "Ada");
    let ws = rig.domain.create_workspace(&token, "Team", false).unwrap();
    rig.clock.advance(59 * 60_000);
    assert!(rig.domain.actor_context(&token, ws.id).is_ok());
    rig.clock.advance(2 * 60_000);
    assert!(rig.domain.actor_context(&token, ws.id).is_err());
}

#[test]
fn refresh_rotation_burns_the_old_token_and_reuse_revokes() {
    let rig = rig();
    let (_user, tokens) = rig
        .domain
        .complete_provider_sign_in("ada@example.com", "Ada")
        .unwrap();
    let rotated = rig.domain.refresh_session(&tokens.refresh_token).unwrap();
    assert_ne!(rotated.refresh_token, tokens.refresh_token);
    // Reusing the burned token revokes the session.
    assert!(rig.domain.refresh_session(&tokens.refresh_token).is_err());
    assert!(rig.domain.refresh_session(&rotated.refresh_token).is_err());
}

#[test]
fn domain_join_creates_membership_without_invitation() {
    let rig = rig();
    let (_o, otoken) = sign_up(&rig, "owner@acme.example", "Owner");
    let ws = rig.domain.create_workspace(&otoken, "Acme", true).unwrap();
    let (joiner, _t) = sign_up(&rig, "colleague@acme.example", "Colleague");
    let m = rig
        .domain
        .active_membership(ws.id, joiner.id)
        .unwrap()
        .unwrap();
    assert_eq!(
        m.source,
        intendant_core_domain::MembershipSource::DomainJoin
    );
    assert_eq!(m.role, Role::Member);
}

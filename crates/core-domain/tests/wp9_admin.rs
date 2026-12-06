//! WP9 acceptance tests, drawn from the S28 Section 11 M1 legs.
//!
//! The package's structural criterion — the administration surface
//! contains no content-read path — holds by construction: this
//! module's public operations return only workspaces, policies,
//! memberships, invitations, and audit entries. There is no
//! operation here that returns an item's content, a file's bytes,
//! or a message body, and these tests exercise the full surface.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::{Cardinality, Config, DefinitionScope, Domain, Role, ValueType};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: intendant_core_domain::ActorContext,
    ws: intendant_core_domain::Workspace,
    owner_token: String,
}

fn rig() -> Rig {
    let domain = Domain::new(
        MemStore::new(),
        Arc::new(TestClock::new(T0)),
        Arc::new(TestEntropy::new(41)),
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
        owner_token: token,
    }
}

fn add_member(
    rig: &Rig,
    email: &str,
) -> (
    intendant_core_domain::UserAccount,
    intendant_core_domain::ActorContext,
    intendant_core_domain::Id,
) {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, Role::Member)
        .unwrap();
    let (user, tokens) = rig
        .domain
        .complete_provider_sign_in(email, "Member")
        .unwrap();
    let outcome = rig
        .domain
        .accept_invitation(&tokens.access_token, invitation.id)
        .unwrap();
    let membership_id = match outcome {
        intendant_core_domain::AcceptOutcome::Accepted(m) => m,
        other => panic!("{other:?}"),
    };
    let ctx = rig
        .domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .unwrap();
    (user, ctx, membership_id)
}

fn reauth(rig: &Rig) {
    let code = rig
        .domain
        .request_sign_in_code("owner@example.com")
        .unwrap();
    rig.domain
        .reauthenticate_with_code(&rig.owner_token, &code)
        .unwrap();
}

#[test]
fn members_have_no_administration_surface() {
    let rig = rig();
    let (_m, mctx, _mid) = add_member(&rig, "m@example.com");
    assert_eq!(
        rig.domain
            .rename_workspace(&mctx, "Nope")
            .unwrap_err()
            .class(),
        "unauthorised"
    );
    assert!(rig.domain.set_branding(&mctx, None, None).is_err());
    assert!(rig.domain.set_members_can_invite(&mctx, false).is_err());
    assert!(rig.domain.admin_list_members(&mctx).is_err());
    assert!(rig.domain.list_audit(&mctx, 0, 10).is_err());
    assert!(rig.domain.admin_policy(&mctx).is_err());
}

#[test]
fn rename_is_audited_with_prior_and_new_values() {
    let rig = rig();
    let ws = rig
        .domain
        .rename_workspace(&rig.owner_ctx, "New Name")
        .unwrap();
    assert_eq!(ws.name, "New Name");
    let audit = rig.domain.list_audit(&rig.owner_ctx, 0, 50).unwrap();
    let entry = audit
        .iter()
        .find(|e| e.act == "workspace.rename")
        .expect("rename must be audited");
    assert_eq!(entry.prior_value.as_deref(), Some("Team"));
    assert_eq!(entry.new_value.as_deref(), Some("New Name"));
    assert_eq!(entry.actor_id, Some(rig.owner_ctx.user_id));
    assert_eq!(entry.outcome, "ok");
}

#[test]
fn test9_change_chains_show_both_changes_with_makers() {
    let rig = rig();
    // A second administrator.
    let (_admin, _actx, admin_mid) = add_member(&rig, "admin@example.com");
    rig.domain
        .change_role(&rig.owner_ctx, admin_mid, Role::Admin)
        .unwrap();
    // A fresh sign-in rebuilds the admin context at the new role.
    let (_u, tokens) = rig
        .domain
        .complete_provider_sign_in("admin@example.com", "Admin")
        .unwrap();
    let admin_ctx = rig
        .domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .unwrap();
    rig.domain
        .set_branding(&rig.owner_ctx, None, Some("#111111".to_string()))
        .unwrap();
    rig.domain
        .set_branding(&admin_ctx, None, Some("#222222".to_string()))
        .unwrap();
    let policy = rig.domain.admin_policy(&rig.owner_ctx).unwrap();
    assert_eq!(policy.branding.accent_colour.as_deref(), Some("#222222"));
    let audit = rig.domain.list_audit(&rig.owner_ctx, 0, 50).unwrap();
    let chain: Vec<_> = audit
        .iter()
        .filter(|e| e.act == "workspace.branding")
        .collect();
    assert_eq!(chain.len(), 2);
    assert_eq!(chain[0].actor_id, Some(rig.owner_ctx.user_id));
    assert_eq!(chain[1].actor_id, Some(admin_ctx.user_id));
    assert!(chain[0].new_value.as_ref().unwrap().contains("#111111"));
    assert!(chain[1].prior_value.as_ref().unwrap().contains("#111111"));
    assert!(chain[1].new_value.as_ref().unwrap().contains("#222222"));
}

#[test]
fn branding_validation_and_icon_rules() {
    let rig = rig();
    assert!(rig
        .domain
        .set_branding(&rig.owner_ctx, None, Some("blue".to_string()))
        .is_err());
    assert!(rig
        .domain
        .set_branding(&rig.owner_ctx, None, Some("#12".to_string()))
        .is_err());
    // The icon must be a file in this workspace.
    let not_a_file = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Doc")
        .unwrap();
    assert!(rig
        .domain
        .set_branding(&rig.owner_ctx, Some(not_a_file.id), None)
        .is_err());
    let file = rig
        .domain
        .upload_file(&rig.owner_ctx, "mark.png", None, "image/png", &[1, 2, 3])
        .unwrap();
    let policy = rig
        .domain
        .set_branding(&rig.owner_ctx, Some(file.item_id), Some("#abc".to_string()))
        .unwrap();
    assert_eq!(policy.branding.icon_file_id, Some(file.item_id));
    assert_eq!(policy.branding.accent_colour.as_deref(), Some("#abc"));
}

#[test]
fn settings_take_effect_on_the_surfaces_they_govern() {
    let rig = rig();
    let (member, mctx, _mid) = add_member(&rig, "m@example.com");
    // Members can invite by default; closing the setting stops them.
    rig.domain
        .set_members_can_invite(&rig.owner_ctx, false)
        .unwrap();
    assert!(rig
        .domain
        .invite_member(&mctx, "x@example.com", Role::Member)
        .is_err());
    // Definition management is open by default; closing it restricts
    // members but not administrators.
    rig.domain
        .create_property_definition(
            &mctx,
            "Field",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .unwrap();
    rig.domain
        .set_definition_management_open(&rig.owner_ctx, false)
        .unwrap();
    assert!(rig
        .domain
        .create_property_definition(
            &mctx,
            "Field2",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .is_err());
    let _ = member;
}

#[test]
fn role_change_through_admin_surface_needs_reauth() {
    let rig = rig();
    let (_m, _mctx, mid) = add_member(&rig, "m@example.com");
    let err = rig
        .domain
        .admin_change_role(&rig.owner_ctx, mid, Role::Admin)
        .unwrap_err();
    assert_eq!(err.class(), "reauth_required");
    reauth(&rig);
    rig.domain
        .admin_change_role(&rig.owner_ctx, mid, Role::Admin)
        .unwrap();
    let members = rig.domain.admin_list_members(&rig.owner_ctx).unwrap();
    let changed = members.iter().find(|m| m.id == mid).unwrap();
    assert_eq!(changed.role, Role::Admin);
}

#[test]
fn test6_last_owner_cannot_be_demoted_or_removed() {
    let rig = rig();
    let owner_mid = rig
        .domain
        .admin_list_members(&rig.owner_ctx)
        .unwrap()
        .into_iter()
        .find(|m| m.user_id == rig.owner_ctx.user_id)
        .unwrap()
        .id;
    reauth(&rig);
    // The refusal names the invariant: the workspace must always
    // have an owner.
    let err = rig
        .domain
        .admin_change_role(&rig.owner_ctx, owner_mid, Role::Member)
        .unwrap_err();
    assert!(
        err.message().to_lowercase().contains("owner"),
        "refusal must name the invariant: {}",
        err.message()
    );
    assert!(rig
        .domain
        .admin_remove_member(&rig.owner_ctx, owner_mid)
        .is_err());
    let members = rig.domain.admin_list_members(&rig.owner_ctx).unwrap();
    let owner = members.iter().find(|m| m.id == owner_mid).unwrap();
    assert_eq!(owner.role, Role::Owner);
    assert_eq!(owner.state, intendant_core_domain::MembershipState::Active);
}

#[test]
fn audit_trail_is_append_only_and_complete_for_admin_acts() {
    let rig = rig();
    rig.domain
        .rename_workspace(&rig.owner_ctx, "Audited")
        .unwrap();
    rig.domain
        .set_members_can_invite(&rig.owner_ctx, false)
        .unwrap();
    let first = rig.domain.list_audit(&rig.owner_ctx, 0, 500).unwrap();
    assert!(
        first.len() >= 3,
        "creation, rename, and policy change are all trailed"
    );
    assert!(
        first.windows(2).all(|w| w[0].seq < w[1].seq),
        "entries are sequence-ordered and only ever appended"
    );
    // A later read returns the earlier entries unchanged, plus more.
    rig.domain
        .set_members_can_invite(&rig.owner_ctx, true)
        .unwrap();
    let second = rig.domain.list_audit(&rig.owner_ctx, 0, 500).unwrap();
    assert_eq!(second.len(), first.len() + 1);
    let first_seqs: Vec<u64> = first.iter().map(|e| e.seq).collect();
    let second_seqs: Vec<u64> = second[..first.len()].iter().map(|e| e.seq).collect();
    assert_eq!(second_seqs, first_seqs, "earlier entries are unchanged");
}

#[test]
fn member_management_surface_round_trip() {
    let rig = rig();
    let invitation = rig
        .domain
        .admin_invite_member(&rig.owner_ctx, "new@example.com", Role::Member)
        .unwrap();
    let (_u, tokens) = rig
        .domain
        .complete_provider_sign_in("new@example.com", "New")
        .unwrap();
    let outcome = rig
        .domain
        .accept_invitation(&tokens.access_token, invitation.id)
        .unwrap();
    let mid = match outcome {
        intendant_core_domain::AcceptOutcome::Accepted(m) => m,
        other => panic!("{other:?}"),
    };
    rig.domain.admin_remove_member(&rig.owner_ctx, mid).unwrap();
    let members = rig.domain.admin_list_members(&rig.owner_ctx).unwrap();
    let removed = members.iter().find(|m| m.id == mid).unwrap();
    assert_eq!(
        removed.state,
        intendant_core_domain::MembershipState::Removed
    );
}

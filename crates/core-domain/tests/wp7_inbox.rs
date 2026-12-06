//! WP7 acceptance tests, drawn from the S05 Section 11 matrix as
//! selected by the M1 brief. Test 23 (automatic Noise
//! classification) is the brief's one declared exception and is
//! not attempted: M1 ships rules plus the Signal default, per the
//! recorded decision following the observation.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::inbox::{InboxView, TriageOutcome};
use intendant_core_domain::{
    AccessLevel, AnchorContext, Classification, Config, Domain, Endpoint, InboxReason, Role,
    RuleKind, SeenState, TriageState,
};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: intendant_core_domain::ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(71)),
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
    }
}

fn add_member(
    rig: &Rig,
    email: &str,
    name: &str,
) -> (
    intendant_core_domain::UserAccount,
    intendant_core_domain::ActorContext,
) {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, Role::Member)
        .unwrap();
    let (user, tokens) = rig.domain.complete_provider_sign_in(email, name).unwrap();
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

fn raise(
    rig: &Rig,
    member: intendant_core_domain::Id,
    target: intendant_core_domain::Id,
    reason: InboxReason,
    source: &str,
) -> Option<intendant_core_domain::InboxEntry> {
    rig.domain
        .raise_inbox_entry(rig.ws.id, member, target, reason, source, 0)
        .unwrap()
}

fn default_titles(rig: &Rig, ctx: &intendant_core_domain::ActorContext) -> Vec<String> {
    rig.domain
        .list_inbox(ctx, InboxView::Default, None, 0)
        .unwrap()
        .iter()
        .map(|e| {
            rig.domain
                .item_by_id(e.target_item_id)
                .unwrap()
                .unwrap()
                .title
        })
        .collect()
}

fn count(rig: &Rig, ctx: &intendant_core_domain::ActorContext, view: InboxView) -> usize {
    rig.domain
        .inbox_counts(ctx)
        .unwrap()
        .into_iter()
        .find(|(v, _)| *v == view)
        .unwrap()
        .1
}

#[test]
fn test1_three_events_three_targets_three_entries() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let b = doc(&rig, "B");
    let c = doc(&rig, "C");
    let ea = raise(&rig, me, a.id, InboxReason::Share, "owner@example.com").unwrap();
    let eb = raise(&rig, me, b.id, InboxReason::Mention, "owner@example.com").unwrap();
    let ec = raise(&rig, me, c.id, InboxReason::MailReceived, "x@y.example.com").unwrap();
    assert_eq!(ea.reasons[0].reason, InboxReason::Share);
    assert_eq!(eb.reasons[0].reason, InboxReason::Mention);
    assert_eq!(ec.reasons[0].reason, InboxReason::MailReceived);
    assert_eq!(default_titles(&rig, &rig.owner_ctx).len(), 3);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Default), 3);
}

#[test]
fn test7_second_event_aggregates_onto_the_one_entry() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let first = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    rig.clock.advance(60_000);
    let second = raise(&rig, me, a.id, InboxReason::Mention, "s@x.example.com").unwrap();
    assert_eq!(first.id, second.id);
    assert_eq!(second.reasons.len(), 2);
    assert!(second.activity_at > first.activity_at);
    assert_eq!(default_titles(&rig, &rig.owner_ctx).len(), 1);
}

#[test]
fn test2_seen_is_not_triage() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let entry = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    assert_eq!(entry.seen, SeenState::Unseen);
    let opened = rig
        .domain
        .open_inbox_entry(&rig.owner_ctx, entry.id)
        .unwrap();
    assert_eq!(opened.id, a.id);
    let listed = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Default, None, 0)
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].seen, SeenState::Seen);
    assert_eq!(listed[0].triage, TriageState::Pending);
    rig.domain
        .mark_inbox_done(&rig.owner_ctx, entry.id)
        .unwrap();
    assert_eq!(default_titles(&rig, &rig.owner_ctx).len(), 0);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Done), 1);
}

#[test]
fn test3_snooze_lifecycle_and_lazy_wake() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let entry = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    // A past wake time is refused (test 15).
    assert!(rig
        .domain
        .snooze_inbox_entry(&rig.owner_ctx, entry.id, T0 - 1)
        .is_err());
    rig.domain
        .snooze_inbox_entry(&rig.owner_ctx, entry.id, T0 + 3_600_000)
        .unwrap();
    assert_eq!(default_titles(&rig, &rig.owner_ctx).len(), 0);
    let snoozed = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Snoozed, None, 0)
        .unwrap();
    assert_eq!(snoozed.len(), 1);
    // Server time passes the wake time: the entry reads as Pending
    // with no new activity and no promoter run.
    rig.clock.advance(3_600_001);
    let back = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Default, None, 0)
        .unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].triage, TriageState::Pending);
}

#[test]
fn test3b_no_snooze_maximum_year_9999_accepted() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let entry = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    // 9999-12-31T00:00:00Z in epoch milliseconds.
    let year_9999 = 253_402_300_800_000i64;
    rig.domain
        .snooze_inbox_entry(&rig.owner_ctx, entry.id, year_9999)
        .unwrap();
}

#[test]
fn test9_only_a_mention_wakes_a_snoozed_entry_early() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let entry = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    rig.domain
        .snooze_inbox_entry(&rig.owner_ctx, entry.id, T0 + 86_400_000)
        .unwrap();
    // An unrelated event aggregates but does not wake.
    raise(&rig, me, a.id, InboxReason::MailReceived, "s@x.example.com");
    let snoozed = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Snoozed, None, 0)
        .unwrap();
    assert_eq!(snoozed.len(), 1);
    // A direct mention wakes it.
    raise(&rig, me, a.id, InboxReason::Mention, "s@x.example.com");
    assert_eq!(default_titles(&rig, &rig.owner_ctx).len(), 1);
    let listed = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Default, None, 0)
        .unwrap();
    assert_eq!(listed[0].seen, SeenState::Unseen);
}

#[test]
fn test8_resurrection_from_done() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let entry = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    rig.domain
        .open_inbox_entry(&rig.owner_ctx, entry.id)
        .unwrap();
    rig.domain
        .mark_inbox_done(&rig.owner_ctx, entry.id)
        .unwrap();
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Done), 1);
    let back = raise(&rig, me, a.id, InboxReason::Mention, "s@x.example.com").unwrap();
    assert_eq!(back.triage, TriageState::Pending);
    assert_eq!(back.seen, SeenState::Unseen);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Done), 0);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Default), 1);
}

#[test]
fn test10_resolution_by_underlying_work() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let b = doc(&rig, "B");
    // Sole live reason resolves: the entry completes itself.
    raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com");
    rig.domain
        .resolve_inbox_reason(rig.ws.id, me, a.id, InboxReason::Share, None)
        .unwrap();
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Done), 1);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Default), 0);
    // One of two reasons resolves: the entry stays Pending on the
    // remaining live reason.
    raise(&rig, me, b.id, InboxReason::Share, "s@x.example.com");
    raise(&rig, me, b.id, InboxReason::Mention, "s@x.example.com");
    rig.domain
        .resolve_inbox_reason(rig.ws.id, me, b.id, InboxReason::Share, None)
        .unwrap();
    let listed = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Default, None, 0)
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].target_item_id, b.id);
}

#[test]
fn test4_signal_band_before_noise_at_equal_activity() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "Alpha");
    let b = doc(&rig, "Beta");
    let ea = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    raise(&rig, me, b.id, InboxReason::Share, "s@x.example.com");
    rig.domain
        .reclassify_inbox_entry(&rig.owner_ctx, ea.id, Classification::Noise, false)
        .unwrap();
    let titles = default_titles(&rig, &rig.owner_ctx);
    assert_eq!(titles, vec!["Beta".to_string(), "Alpha".to_string()]);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Signal), 1);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Noise), 1);
}

#[test]
fn tests5_11_rules_classify_future_entries_address_beats_domain() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    // Domain rule: everything from the domain is Noise.
    rig.domain
        .create_classification_rule(
            &rig.owner_ctx,
            RuleKind::Domain,
            "updates.example.com",
            Classification::Noise,
        )
        .unwrap();
    let a = doc(&rig, "A");
    let ea = raise(
        &rig,
        me,
        a.id,
        InboxReason::MailReceived,
        "news@updates.example.com",
    )
    .unwrap();
    assert_eq!(ea.classification, Classification::Noise);
    // Address rule for the specific sender wins over the domain.
    rig.domain
        .create_classification_rule(
            &rig.owner_ctx,
            RuleKind::Address,
            "news@updates.example.com",
            Classification::Signal,
        )
        .unwrap();
    let b = doc(&rig, "B");
    let eb = raise(
        &rig,
        me,
        b.id,
        InboxReason::MailReceived,
        "news@updates.example.com",
    )
    .unwrap();
    assert_eq!(eb.classification, Classification::Signal);
    // Rules apply to future entries only: the first entry keeps
    // its creation-time classification.
    let noise = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Noise, None, 0)
        .unwrap();
    assert_eq!(noise.len(), 1);
    assert_eq!(noise[0].target_item_id, a.id);
    // A different sender at the domain still falls to the domain rule.
    let c = doc(&rig, "C");
    let ec = raise(
        &rig,
        me,
        c.id,
        InboxReason::MailReceived,
        "other@updates.example.com",
    )
    .unwrap();
    assert_eq!(ec.classification, Classification::Noise);
    // No rule anywhere: the Signal default.
    let d = doc(&rig, "D");
    let ed = raise(
        &rig,
        me,
        d.id,
        InboxReason::MailReceived,
        "pal@elsewhere.example.org",
    )
    .unwrap();
    assert_eq!(ed.classification, Classification::Signal);
}

#[test]
fn rule_creation_is_idempotent_and_validated() {
    let rig = rig();
    let r1 = rig
        .domain
        .create_classification_rule(
            &rig.owner_ctx,
            RuleKind::Address,
            "News@Updates.Example.com",
            Classification::Noise,
        )
        .unwrap();
    let r2 = rig
        .domain
        .create_classification_rule(
            &rig.owner_ctx,
            RuleKind::Address,
            "news@updates.example.com",
            Classification::Noise,
        )
        .unwrap();
    assert_eq!(r1.id, r2.id);
    assert_eq!(
        rig.domain
            .list_classification_rules(&rig.owner_ctx)
            .unwrap()
            .len(),
        1
    );
    assert!(rig
        .domain
        .create_classification_rule(
            &rig.owner_ctx,
            RuleKind::Address,
            "not-an-address",
            Classification::Noise
        )
        .is_err());
    assert!(rig
        .domain
        .create_classification_rule(
            &rig.owner_ctx,
            RuleKind::Domain,
            "nodot",
            Classification::Noise
        )
        .is_err());
}

#[test]
fn reclassify_with_rule_teaches_future_entries() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let ea = raise(
        &rig,
        me,
        a.id,
        InboxReason::MailReceived,
        "news@updates.example.com",
    )
    .unwrap();
    assert_eq!(ea.classification, Classification::Signal);
    rig.domain
        .reclassify_inbox_entry(&rig.owner_ctx, ea.id, Classification::Noise, true)
        .unwrap();
    let b = doc(&rig, "B");
    let eb = raise(
        &rig,
        me,
        b.id,
        InboxReason::MailReceived,
        "news@updates.example.com",
    )
    .unwrap();
    assert_eq!(eb.classification, Classification::Noise);
    // Reclassifying to the held classification is a no-op success.
    assert_eq!(
        rig.domain
            .reclassify_inbox_entry(&rig.owner_ctx, eb.id, Classification::Noise, false)
            .unwrap(),
        TriageOutcome::Applied
    );
}

#[test]
fn pump_share_grant_raises_and_revocation_removes_silently() {
    let rig = rig();
    let (member, mctx) = add_member(&rig, "member@example.com", "Member");
    let a = doc(&rig, "Shared Doc");
    let grant = rig
        .domain
        .grant_access(&rig.owner_ctx, a.id, member.id, AccessLevel::Viewer)
        .unwrap();
    rig.domain.pump_inbox_events(rig.ws.id).unwrap();
    let listed = rig
        .domain
        .list_inbox(&mctx, InboxView::Default, None, 0)
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].reasons[0].reason, InboxReason::Share);
    assert_eq!(listed[0].target_item_id, a.id);
    // Revocation: the entry vanishes from every view and count.
    rig.domain.revoke_grant(&rig.owner_ctx, grant.id).unwrap();
    assert_eq!(
        rig.domain
            .list_inbox(&mctx, InboxView::Default, None, 0)
            .unwrap()
            .len(),
        0
    );
    assert_eq!(count(&rig, &mctx, InboxView::Default), 0);
}

#[test]
fn test24_mention_discipline_body_none_comment_for_openers_only() {
    let rig = rig();
    let (member, mctx) = add_member(&rig, "member@example.com", "Member");
    let (outsider, _octx) = add_member(&rig, "outsider@example.com", "Outsider");
    let a = doc(&rig, "Mentioned In");
    // The member can open the document; the outsider cannot.
    rig.domain
        .grant_access(&rig.owner_ctx, a.id, member.id, AccessLevel::Viewer)
        .unwrap();
    // Body mention: no entry for anyone.
    rig.domain
        .add_mention(
            &rig.owner_ctx,
            a.id,
            Endpoint::Member(member.id),
            "body mention",
            AnchorContext::Body,
        )
        .unwrap();
    rig.domain.pump_inbox_events(rig.ws.id).unwrap();
    let after_body = rig
        .domain
        .list_inbox(&mctx, InboxView::Default, None, 0)
        .unwrap();
    // Only the Share entry from the grant is present.
    assert_eq!(after_body.len(), 1);
    assert_eq!(after_body[0].reasons.len(), 1);
    assert_eq!(after_body[0].reasons[0].reason, InboxReason::Share);
    // Comment mentions: the member's entry aggregates a Mention
    // reason; the outsider (cannot open) gets no entry at all.
    rig.domain
        .add_mention(
            &rig.owner_ctx,
            a.id,
            Endpoint::Member(member.id),
            "comment mention",
            AnchorContext::Comment,
        )
        .unwrap();
    rig.domain
        .add_mention(
            &rig.owner_ctx,
            a.id,
            Endpoint::Member(outsider.id),
            "comment mention outsider",
            AnchorContext::Comment,
        )
        .unwrap();
    rig.domain.pump_inbox_events(rig.ws.id).unwrap();
    let after_comment = rig
        .domain
        .list_inbox(&mctx, InboxView::Default, None, 0)
        .unwrap();
    assert_eq!(after_comment.len(), 1);
    assert_eq!(after_comment[0].reasons.len(), 2);
    assert!(after_comment[0]
        .reasons
        .iter()
        .any(|r| r.reason == InboxReason::Mention));
    let outsider_ctx = rig
        .domain
        .actor_context(
            &rig.domain
                .complete_provider_sign_in("outsider@example.com", "Outsider")
                .unwrap()
                .1
                .access_token,
            rig.ws.id,
        )
        .unwrap();
    assert_eq!(
        rig.domain
            .list_inbox(&outsider_ctx, InboxView::Default, None, 0)
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn test14_another_members_entry_is_not_found() {
    let rig = rig();
    let (_member, mctx) = add_member(&rig, "member@example.com", "Member");
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let entry = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    let err = rig.domain.mark_inbox_done(&mctx, entry.id).unwrap_err();
    assert_eq!(err.class(), "not_found");
    assert!(rig.domain.open_inbox_entry(&mctx, entry.id).is_err());
    // The owner's entry is untouched.
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Default), 1);
}

#[test]
fn test18_removed_members_entries_are_listed_to_no_one() {
    let rig = rig();
    let (member, mctx) = add_member(&rig, "member@example.com", "Member");
    let a = doc(&rig, "A");
    rig.domain
        .grant_access(&rig.owner_ctx, a.id, member.id, AccessLevel::Viewer)
        .unwrap();
    rig.domain.pump_inbox_events(rig.ws.id).unwrap();
    assert_eq!(count(&rig, &mctx, InboxView::Default), 1);
    // Remove the member: they can no longer form a context, and no
    // other member's feed changes.
    rig.domain
        .remove_member(&rig.owner_ctx, mctx.membership_id)
        .unwrap();
    let (_u, tokens) = rig
        .domain
        .complete_provider_sign_in("member@example.com", "Member")
        .unwrap();
    assert!(rig
        .domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .is_err());
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Default), 0);
}

#[test]
fn test16_non_members_get_no_entries() {
    let rig = rig();
    let a = doc(&rig, "A");
    let stranger = intendant_core_domain::Id::from_counter(999_999);
    let raised = raise(&rig, stranger, a.id, InboxReason::Share, "s@x.example.com");
    assert!(raised.is_none());
}

#[test]
fn triage_on_deleted_target_is_already_gone() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let entry = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    rig.domain.delete_item(&rig.owner_ctx, a.id).unwrap();
    let outcome = rig
        .domain
        .mark_inbox_done(&rig.owner_ctx, entry.id)
        .unwrap();
    assert_eq!(outcome, TriageOutcome::AlreadyGone);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Default), 0);
}

#[test]
fn multi_select_reports_each_entry_individually() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let b = doc(&rig, "B");
    let ea = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    let eb = raise(&rig, me, b.id, InboxReason::Share, "s@x.example.com").unwrap();
    let bogus = intendant_core_domain::Id::from_counter(424_242);
    let results = rig
        .domain
        .mark_inbox_done_many(&rig.owner_ctx, &[ea.id, bogus, eb.id]);
    assert_eq!(results.len(), 3);
    assert!(results[0].1.is_ok());
    assert!(results[1].1.is_err());
    assert!(results[2].1.is_ok());
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Done), 2);
}

#[test]
fn test19_done_racing_new_activity_settles_by_acceptance_order() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let a = doc(&rig, "A");
    let entry = raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com").unwrap();
    // Done accepted first, then new activity: resurrected.
    rig.domain
        .mark_inbox_done(&rig.owner_ctx, entry.id)
        .unwrap();
    raise(&rig, me, a.id, InboxReason::Mention, "s@x.example.com");
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Default), 1);
    // Activity first, then Done: done, with both reasons recorded.
    raise(&rig, me, a.id, InboxReason::Share, "s@x.example.com");
    rig.domain
        .mark_inbox_done(&rig.owner_ctx, entry.id)
        .unwrap();
    let done = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Done, None, 0)
        .unwrap();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].reasons.len(), 3);
}

#[test]
fn counts_agree_with_lists_across_views() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    for (i, title) in ["A", "B", "C", "D"].iter().enumerate() {
        let item = doc(&rig, title);
        let e = raise(&rig, me, item.id, InboxReason::Share, "s@x.example.com").unwrap();
        match i {
            1 => {
                rig.domain
                    .reclassify_inbox_entry(&rig.owner_ctx, e.id, Classification::Noise, false)
                    .unwrap();
            }
            2 => {
                rig.domain
                    .snooze_inbox_entry(&rig.owner_ctx, e.id, T0 + 60_000)
                    .unwrap();
            }
            3 => {
                rig.domain.mark_inbox_done(&rig.owner_ctx, e.id).unwrap();
            }
            _ => {}
        }
    }
    for view in [
        InboxView::Default,
        InboxView::Signal,
        InboxView::Noise,
        InboxView::Snoozed,
        InboxView::Done,
    ] {
        let listed = rig
            .domain
            .list_inbox(&rig.owner_ctx, view, None, 0)
            .unwrap();
        assert_eq!(listed.len(), count(&rig, &rig.owner_ctx, view), "{view:?}");
    }
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Default), 2);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Signal), 1);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Noise), 1);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Snoozed), 1);
    assert_eq!(count(&rig, &rig.owner_ctx, InboxView::Done), 1);
}

#[test]
fn kind_filter_narrows_views() {
    let rig = rig();
    let me = rig.owner_ctx.user_id;
    let d = doc(&rig, "Doc");
    let t = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Task")
        .unwrap();
    raise(&rig, me, d.id, InboxReason::Share, "s@x.example.com");
    raise(&rig, me, t.id, InboxReason::Share, "s@x.example.com");
    let tasks = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Default, Some("Task"), 0)
        .unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].target_item_id, t.id);
}

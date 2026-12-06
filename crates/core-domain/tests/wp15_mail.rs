//! WP15 acceptance tests, drawn from the S10 Section 11 matrix
//! and the S05 selections the brief names (test 21 shared-inbox
//! collective triage, test 23 as amended by the classification
//! decision, test 24's mail half): threads as Items, combined
//! accounts, ordering, folder authority, parse failures, the
//! ceilings and the honest-failure divergence, the draft
//! lifecycle, reply-all, sharing, task-from-thread, handler
//! removal, and the classification scale.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::inbox::ClassificationSensitivity;
use intendant_core_domain::inbox::InboxView;
use intendant_core_domain::mail::{MailMessageRec, MessageDirection};
use intendant_core_domain::syncprov::{ProviderChange, ProviderKind, SimulatedProvider};
use intendant_core_domain::{
    ActorContext, Classification, Config, Domain, InboxReason, Role, TriageState,
};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
    provider: SimulatedProvider,
}

fn rig() -> Rig {
    let domain = Domain::new(
        MemStore::new(),
        Arc::new(TestClock::new(T0)),
        Arc::new(TestEntropy::new(1515)),
        Config::default(),
    );
    let (_user, tokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&tokens.access_token, "Team", false)
        .unwrap();
    let owner_ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
    Rig {
        domain,
        owner_ctx,
        ws,
        provider: SimulatedProvider::new(),
    }
}

fn add_member(rig: &Rig, email: &str, name: &str) -> ActorContext {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, Role::Member)
        .unwrap();
    let (_user, tokens) = rig.domain.complete_provider_sign_in(email, name).unwrap();
    rig.domain
        .accept_invitation(&tokens.access_token, invitation.id)
        .unwrap();
    rig.domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .unwrap()
}

fn msg(
    thread: &str,
    id: &str,
    from: &str,
    subject: &str,
    body: &str,
    sent_at: i64,
) -> ProviderChange {
    ProviderChange {
        external_object_id: "INBOX".to_string(),
        external_id: id.to_string(),
        version: 1,
        checkpoint: "0".to_string(),
        payload: serde_json::json!({
            "thread_id": thread, "message_id": id, "from": from,
            "to": ["owner@example.com"], "subject": subject, "body": body,
            "sent_at": sent_at, "folder": "Inbox", "direction": "inbound",
        }),
    }
}

fn connect(rig: &Rig, account: &str) -> intendant_core_domain::syncprov::ProviderConnection {
    rig.domain
        .connect_provider(
            &rig.owner_ctx,
            Some(rig.owner_ctx.user_id),
            ProviderKind::Mail,
            "simulated",
            account,
            vec!["INBOX".to_string()],
            Some("vault:mail".to_string()),
        )
        .unwrap()
}

fn backfill(rig: &Rig, connection_id: intendant_core_domain::Id) {
    let stream = rig.domain.connection_streams(connection_id).unwrap()[0].clone();
    rig.domain
        .run_backfill(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
}

fn entries_for(
    rig: &Rig,
    ctx: &ActorContext,
    target: intendant_core_domain::Id,
) -> Vec<intendant_core_domain::InboxEntry> {
    rig.domain
        .list_inbox(ctx, InboxView::Default, None, 0)
        .unwrap()
        .into_iter()
        .filter(|e| e.target_item_id == target)
        .collect()
}

#[test]
fn test1_thread_is_an_item_with_a_mail_received_entry() {
    let rig = rig();
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "Hello", "hi there", 100),
    );
    let connection = connect(&rig, "owner@example.com");
    backfill(&rig, connection.id);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert_eq!(threads.len(), 1);
    let item = rig
        .domain
        .item_by_id(threads[0].thread.item_id)
        .unwrap()
        .unwrap();
    assert_eq!(item.item_type, "MailThread");
    let entries = entries_for(&rig, &rig.owner_ctx, threads[0].thread.item_id);
    assert_eq!(entries.len(), 1);
    assert!(entries[0]
        .reasons
        .iter()
        .any(|r| r.reason == InboxReason::MailReceived));
    assert_eq!(entries[0].classification, Classification::Signal);
}

#[test]
fn test2_multiple_accounts_one_combined_list_with_filtering() {
    let rig = rig();
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "One", "x", 100),
    );
    rig.provider.seed_backfill(
        "second@example.com",
        "INBOX",
        msg("t2", "m2", "b@x.com", "Two", "x", 200),
    );
    let first = connect(&rig, "owner@example.com");
    backfill(&rig, first.id);
    let second = connect(&rig, "second@example.com");
    backfill(&rig, second.id);
    let all = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert_eq!(all.len(), 2);
    let filtered = rig
        .domain
        .list_mail_threads(&rig.owner_ctx, Some(second.id))
        .unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].thread.provider_thread_id, "t2");
}

#[test]
fn test3_messages_order_by_sent_time_then_provider_order() {
    let rig = rig();
    // Applied newest-first (backfill order), read in sent order.
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "T", "first", 100),
    );
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m2", "a@x.com", "T", "second", 200),
    );
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m3", "a@x.com", "T", "third", 300),
    );
    let connection = connect(&rig, "owner@example.com");
    backfill(&rig, connection.id);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let (_t, messages) = rig
        .domain
        .read_mail_thread(&rig.owner_ctx, threads[0].thread.item_id)
        .unwrap();
    let bodies: Vec<&str> = messages.iter().map(|m| m.body.as_str()).collect();
    assert_eq!(bodies, vec!["first", "second", "third"]);
}

#[test]
fn test5_folders_follow_the_provider_and_triage_never_writes_a_folder() {
    let rig = rig();
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "T", "x", 100),
    );
    let connection = connect(&rig, "owner@example.com");
    backfill(&rig, connection.id);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let thread_id = threads[0].thread.item_id;
    // Local triage: done. The folder does not move.
    let entry_id = entries_for(&rig, &rig.owner_ctx, thread_id)[0].id;
    rig.domain
        .mark_inbox_done(&rig.owner_ctx, entry_id)
        .unwrap();
    let (thread, _m) = rig
        .domain
        .read_mail_thread(&rig.owner_ctx, thread_id)
        .unwrap();
    assert_eq!(thread.folder, "Inbox");
    // A provider folder move is applied as provider truth.
    let mut moved = msg("t1", "m1", "a@x.com", "T", "x", 100);
    moved.payload["folder"] = serde_json::json!("Archive");
    rig.domain
        .ingest_provider_event(connection.id, true, &moved)
        .unwrap();
    let (thread, _m) = rig
        .domain
        .read_mail_thread(&rig.owner_ctx, thread_id)
        .unwrap();
    assert_eq!(thread.folder, "Archive");
}

#[test]
fn test7_parse_failures_are_counted_and_do_not_block() {
    let rig = rig();
    let bad = ProviderChange {
        external_object_id: "INBOX".to_string(),
        external_id: "bad1".to_string(),
        version: 1,
        checkpoint: "0".to_string(),
        payload: serde_json::json!({ "parse_error": true }),
    };
    rig.provider
        .seed_backfill("owner@example.com", "INBOX", bad);
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "Good", "x", 100),
    );
    let connection = connect(&rig, "owner@example.com");
    backfill(&rig, connection.id);
    let connection = rig
        .domain
        .provider_connection(connection.id)
        .unwrap()
        .unwrap();
    assert_eq!(connection.parse_failures, 1);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert_eq!(threads.len(), 1);
}

#[test]
fn test9_shared_inbox_triage_and_seen_are_collective() {
    // S05 test 21, activated by this milestone.
    let rig = rig();
    let handler_a = add_member(&rig, "a@example.com", "A");
    let handler_b = add_member(&rig, "b@example.com", "B");
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "cust@x.com", "Help", "please", 100),
    );
    let connection = connect(&rig, "owner@example.com");
    rig.domain
        .register_shared_inbox(
            &rig.owner_ctx,
            connection.id,
            vec![handler_a.user_id, handler_b.user_id],
        )
        .unwrap();
    backfill(&rig, connection.id);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let thread_id = threads[0].thread.item_id;
    // Both handlers hold an entry.
    assert_eq!(entries_for(&rig, &handler_a, thread_id).len(), 1);
    assert_eq!(entries_for(&rig, &handler_b, thread_id).len(), 1);
    // A handles it: every handler's entry closes, and the record
    // names A.
    let state = rig.domain.shared_mark_done(&handler_a, thread_id).unwrap();
    assert_eq!(state.triage, TriageState::Done);
    assert!(state
        .handling
        .iter()
        .any(|(user, action, _)| *user == handler_a.user_id && action == "done"));
    assert!(entries_for(&rig, &handler_b, thread_id).is_empty());
    let b_done = rig
        .domain
        .list_inbox(&handler_b, InboxView::Done, None, 0)
        .unwrap()
        .into_iter()
        .filter(|e| e.target_item_id == thread_id)
        .count();
    assert_eq!(b_done, 1);
    // B opens a second thread: seen is collective too.
    rig.provider.push_change(
        "owner@example.com",
        "INBOX",
        msg("t2", "m2", "cust@x.com", "More", "please", 200),
    );
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .sync_stream_once(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let thread2 = threads
        .iter()
        .find(|t| t.thread.provider_thread_id == "t2")
        .unwrap()
        .thread
        .item_id;
    let (_t, _m, state) = rig.domain.shared_open_thread(&handler_b, thread2).unwrap();
    assert_eq!(state.seen, intendant_core_domain::SeenState::Seen);
    let a_entries = entries_for(&rig, &handler_a, thread2);
    assert_eq!(a_entries.len(), 1);
    assert_eq!(a_entries[0].seen, intendant_core_domain::SeenState::Seen);
}

#[test]
fn test19_a_removed_handler_keeps_no_entries_and_gets_no_new_ones() {
    let rig = rig();
    let handler_a = add_member(&rig, "a@example.com", "A");
    let handler_b = add_member(&rig, "b@example.com", "B");
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "cust@x.com", "Help", "please", 100),
    );
    let connection = connect(&rig, "owner@example.com");
    rig.domain
        .register_shared_inbox(
            &rig.owner_ctx,
            connection.id,
            vec![handler_a.user_id, handler_b.user_id],
        )
        .unwrap();
    backfill(&rig, connection.id);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let thread_id = threads[0].thread.item_id;
    assert_eq!(entries_for(&rig, &handler_b, thread_id).len(), 1);
    rig.domain
        .remove_shared_handler(&rig.owner_ctx, connection.id, handler_b.user_id)
        .unwrap();
    assert!(entries_for(&rig, &handler_b, thread_id).is_empty());
    rig.provider.push_change(
        "owner@example.com",
        "INBOX",
        msg("t2", "m2", "cust@x.com", "New", "please", 200),
    );
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .sync_stream_once(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let thread2 = threads
        .iter()
        .find(|t| t.thread.provider_thread_id == "t2")
        .unwrap()
        .thread
        .item_id;
    assert!(entries_for(&rig, &handler_b, thread2).is_empty());
    assert_eq!(entries_for(&rig, &handler_a, thread2).len(), 1);
}

#[test]
fn test_classification_scale_default_conservative_and_rules_win() {
    // S05 test 23 as amended + S10 test 23: at the Conservative
    // default, a person-authored message is Signal and bulk mail
    // is Noise, each under its owner's own setting.
    let rig = rig();
    let mut newsletter = msg(
        "t1",
        "m1",
        "news@bulk.com",
        "Weekly",
        "the newsletter body",
        100,
    );
    newsletter.payload["headers"] =
        serde_json::json!({ "list_unsubscribe": true, "list_id": true });
    rig.provider
        .seed_backfill("owner@example.com", "INBOX", newsletter);
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg(
            "t2",
            "m2",
            "person@x.com",
            "Contract",
            "hello, a note from a person",
            200,
        ),
    );
    let connection = connect(&rig, "owner@example.com");
    backfill(&rig, connection.id);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let t1 = threads
        .iter()
        .find(|t| t.thread.provider_thread_id == "t1")
        .unwrap()
        .thread
        .item_id;
    let t2 = threads
        .iter()
        .find(|t| t.thread.provider_thread_id == "t2")
        .unwrap()
        .thread
        .item_id;
    assert_eq!(
        entries_for(&rig, &rig.owner_ctx, t1)[0].classification,
        Classification::Noise
    );
    assert_eq!(
        entries_for(&rig, &rig.owner_ctx, t2)[0].classification,
        Classification::Signal
    );
    // Off: nothing is automatic.
    rig.domain
        .set_mail_classification_sensitivity(&rig.owner_ctx, ClassificationSensitivity::Off)
        .unwrap();
    rig.provider.push_change("owner@example.com", "INBOX", {
        let mut n = msg("t3", "m3", "news@bulk.com", "Weekly 2", "more bulk", 300);
        n.payload["headers"] = serde_json::json!({ "list_unsubscribe": true });
        n
    });
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .sync_stream_once(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let t3 = threads
        .iter()
        .find(|t| t.thread.provider_thread_id == "t3")
        .unwrap()
        .thread
        .item_id;
    assert_eq!(
        entries_for(&rig, &rig.owner_ctx, t3)[0].classification,
        Classification::Signal
    );
    // A Classification Rule beats the automatic layer at any
    // sensitivity: rule the bulk sender Signal, restore
    // Conservative, and the next issue is Signal.
    rig.domain
        .create_classification_rule(
            &rig.owner_ctx,
            intendant_core_domain::RuleKind::Address,
            "news@bulk.com",
            Classification::Signal,
        )
        .unwrap();
    rig.domain
        .set_mail_classification_sensitivity(
            &rig.owner_ctx,
            ClassificationSensitivity::Conservative,
        )
        .unwrap();
    rig.provider.push_change("owner@example.com", "INBOX", {
        let mut n = msg("t4", "m4", "news@bulk.com", "Weekly 3", "more bulk", 400);
        n.payload["headers"] = serde_json::json!({ "list_unsubscribe": true });
        n
    });
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .sync_stream_once(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let t4 = threads
        .iter()
        .find(|t| t.thread.provider_thread_id == "t4")
        .unwrap()
        .thread
        .item_id;
    assert_eq!(
        entries_for(&rig, &rig.owner_ctx, t4)[0].classification,
        Classification::Signal
    );
}

#[test]
fn test_classification_aggressive_adds_low_priority_automated() {
    let rig = rig();
    let shipping = msg(
        "t1",
        "m1",
        "ship@carrier.com",
        "Your package has shipped",
        "tracking inside",
        100,
    );
    rig.provider
        .seed_backfill("owner@example.com", "INBOX", shipping);
    let connection = connect(&rig, "owner@example.com");
    backfill(&rig, connection.id);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let t1 = threads[0].thread.item_id;
    // Conservative: a shipping update is not a bulk class.
    assert_eq!(
        entries_for(&rig, &rig.owner_ctx, t1)[0].classification,
        Classification::Signal
    );
    // Aggressive: the next shipping update is Noise, while a
    // directed request stays Signal.
    rig.domain
        .set_mail_classification_sensitivity(&rig.owner_ctx, ClassificationSensitivity::Aggressive)
        .unwrap();
    rig.provider.push_change(
        "owner@example.com",
        "INBOX",
        msg(
            "t2",
            "m2",
            "ship@carrier.com",
            "Your package has shipped",
            "again",
            200,
        ),
    );
    rig.provider.push_change(
        "owner@example.com",
        "INBOX",
        msg(
            "t3",
            "m3",
            "client@x.com",
            "Question",
            "can you review this today?",
            300,
        ),
    );
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .sync_stream_once(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let t2 = threads
        .iter()
        .find(|t| t.thread.provider_thread_id == "t2")
        .unwrap()
        .thread
        .item_id;
    let t3 = threads
        .iter()
        .find(|t| t.thread.provider_thread_id == "t3")
        .unwrap()
        .thread
        .item_id;
    assert_eq!(
        entries_for(&rig, &rig.owner_ctx, t2)[0].classification,
        Classification::Noise
    );
    assert_eq!(
        entries_for(&rig, &rig.owner_ctx, t3)[0].classification,
        Classification::Signal
    );
}

#[test]
fn test_send_success_lands_in_sent_and_closes_the_draft() {
    let rig = rig();
    let connection = connect(&rig, "owner@example.com");
    let draft = rig
        .domain
        .create_draft(
            &rig.owner_ctx,
            connection.id,
            None,
            vec!["client@x.com".to_string()],
            vec![],
            vec![],
            "Proposal",
            "here it is",
        )
        .unwrap();
    let message = rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .unwrap();
    assert_eq!(message.direction, MessageDirection::Outbound);
    assert_eq!(message.folder, "Sent");
    let draft = rig.domain.mail_draft(draft.id).unwrap().unwrap();
    assert_eq!(draft.state, intendant_core_domain::mail::DraftState::Sent);
    assert!(rig.domain.list_drafts(&rig.owner_ctx).unwrap().is_empty());
    // A second send returns the same message: exactly one sent.
    let again = rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .unwrap();
    assert_eq!(again.id, message.id);
    assert_eq!(rig.provider.submission_count(), 1);
}

#[test]
fn test_malformed_recipient_is_refused_with_the_field_named() {
    let rig = rig();
    let connection = connect(&rig, "owner@example.com");
    let draft = rig
        .domain
        .create_draft(
            &rig.owner_ctx,
            connection.id,
            None,
            vec!["not-an-address".to_string()],
            vec![],
            vec![],
            "Hi",
            "body",
        )
        .unwrap();
    let error = rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .unwrap_err();
    assert!(
        error.message().contains("'to'"),
        "error names the field: {}",
        error.message()
    );
    let draft = rig.domain.mail_draft(draft.id).unwrap().unwrap();
    assert_eq!(draft.state, intendant_core_domain::mail::DraftState::Draft);
    assert!(draft.last_send_error.is_some());
}

#[test]
fn test_provider_rejection_surfaces_and_the_draft_retries() {
    let rig = rig();
    let connection = connect(&rig, "owner@example.com");
    let draft = rig
        .domain
        .create_draft(
            &rig.owner_ctx,
            connection.id,
            None,
            vec!["client@x.com".to_string()],
            vec![],
            vec![],
            "Hi",
            "body",
        )
        .unwrap();
    rig.provider.set_submit_mode("rejected");
    let error = rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .unwrap_err();
    assert!(error.message().contains("refused"));
    let draft_after = rig.domain.mail_draft(draft.id).unwrap().unwrap();
    assert_eq!(
        draft_after.state,
        intendant_core_domain::mail::DraftState::Draft
    );
    assert!(draft_after.last_send_error.is_some());
    // Retryable: once the provider accepts, the same draft sends.
    rig.provider.set_submit_mode("accepted");
    let message = rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .unwrap();
    assert_eq!(message.direction, MessageDirection::Outbound);
}

#[test]
fn test_unknown_outcome_blocks_resubmission() {
    let rig = rig();
    let connection = connect(&rig, "owner@example.com");
    let draft = rig
        .domain
        .create_draft(
            &rig.owner_ctx,
            connection.id,
            None,
            vec!["client@x.com".to_string()],
            vec![],
            vec![],
            "Hi",
            "body",
        )
        .unwrap();
    rig.provider.set_submit_mode("unknown");
    assert!(rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .is_err());
    let draft_after = rig.domain.mail_draft(draft.id).unwrap().unwrap();
    assert!(draft_after.send_blocked);
    assert_eq!(
        draft_after.state,
        intendant_core_domain::mail::DraftState::Draft
    );
    rig.provider.set_submit_mode("accepted");
    assert!(rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .is_err());
    assert_eq!(rig.provider.submission_count(), 1);
}

#[test]
fn test_attachment_ceilings_at_reservation_and_completion() {
    let rig = rig();
    let connection = connect(&rig, "owner@example.com");
    let draft = rig
        .domain
        .create_draft(
            &rig.owner_ctx,
            connection.id,
            None,
            vec!["client@x.com".to_string()],
            vec![],
            vec![],
            "Files",
            "see attached",
        )
        .unwrap();
    // Zero-byte refused.
    assert!(rig
        .domain
        .reserve_draft_attachment(&rig.owner_ctx, draft.id, "empty.bin", 0, "abc")
        .is_err());
    // The full ceiling is reservable; one more byte is not.
    let draft = rig
        .domain
        .reserve_draft_attachment(&rig.owner_ctx, draft.id, "big.bin", 18_000_000, "abc")
        .unwrap();
    assert_eq!(draft.attachments.len(), 1);
    assert!(rig
        .domain
        .reserve_draft_attachment(&rig.owner_ctx, draft.id, "one.bin", 1, "abc")
        .is_err());
    // Completion verifies bytes against the reservation.
    let draft2 = rig
        .domain
        .create_draft(
            &rig.owner_ctx,
            connection.id,
            None,
            vec!["client@x.com".to_string()],
            vec![],
            vec![],
            "Small",
            "body",
        )
        .unwrap();
    let bytes = b"hello attachment";
    let fingerprint = intendant_core_domain::foundation::sha256_hex(bytes);
    rig.domain
        .reserve_draft_attachment(
            &rig.owner_ctx,
            draft2.id,
            "note.txt",
            bytes.len() as u64,
            &fingerprint,
        )
        .unwrap();
    assert!(rig
        .domain
        .complete_draft_attachment(&rig.owner_ctx, draft2.id, 0, b"wrong bytes here")
        .is_err());
    let completed = rig
        .domain
        .complete_draft_attachment(&rig.owner_ctx, draft2.id, 0, bytes)
        .unwrap();
    assert!(completed.attachments[0].file_id.is_some());
}

#[test]
fn test_oversized_send_request_is_refused_and_surfaced() {
    let rig = rig();
    let connection = connect(&rig, "owner@example.com");
    let huge_body = "x".repeat(2_097_152);
    let draft = rig
        .domain
        .create_draft(
            &rig.owner_ctx,
            connection.id,
            None,
            vec!["client@x.com".to_string()],
            vec![],
            vec![],
            "Big",
            &huge_body,
        )
        .unwrap();
    let error = rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .unwrap_err();
    assert!(
        error.message().contains("2097152"),
        "ceiling named: {}",
        error.message()
    );
    let draft = rig.domain.mail_draft(draft.id).unwrap().unwrap();
    assert_eq!(draft.state, intendant_core_domain::mail::DraftState::Draft);
    assert!(draft.last_send_error.unwrap().contains("exceeds"));
    assert_eq!(rig.provider.submission_count(), 0);
}

#[test]
fn test_agent_draft_needs_approval_and_is_private_to_the_requester() {
    let rig = rig();
    let other = add_member(&rig, "other@example.com", "Other");
    let connection = connect(&rig, "owner@example.com");
    let draft = rig
        .domain
        .create_agent_draft(
            &rig.owner_ctx,
            connection.id,
            None,
            vec!["client@x.com".to_string()],
            "Drafted",
            "agent body",
        )
        .unwrap();
    // Visible only to the requesting member.
    assert!(rig.domain.list_drafts(&other).unwrap().is_empty());
    assert_eq!(rig.domain.list_drafts(&rig.owner_ctx).unwrap().len(), 1);
    // Not sendable before approval.
    assert!(rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .is_err());
    rig.domain.approve_draft(&rig.owner_ctx, draft.id).unwrap();
    let message = rig
        .domain
        .send_draft(&rig.owner_ctx, draft.id, &rig.provider)
        .unwrap();
    assert_eq!(message.direction, MessageDirection::Outbound);
}

#[test]
fn test_reply_all_never_readds_bcc_except_the_author() {
    let original = MailMessageRec {
        id: intendant_core_domain::Id(1),
        thread_item_id: intendant_core_domain::Id(2),
        workspace_id: intendant_core_domain::Id(3),
        provider_message_id: "m1".to_string(),
        from: "sender@x.com".to_string(),
        to: vec!["owner@example.com".to_string(), "peer@x.com".to_string()],
        cc: vec!["watcher@x.com".to_string()],
        bcc: vec!["owner@example.com".to_string(), "hidden@x.com".to_string()],
        subject: "S".to_string(),
        body: "b".to_string(),
        sent_at: 1,
        order: 0,
        direction: MessageDirection::Inbound,
        folder: "Inbox".to_string(),
    };
    let (to, cc, bcc) = intendant_core_domain::Domain::<MemStore>::reply_all_recipients(
        "owner@example.com",
        &original,
    );
    assert!(to.contains(&"sender@x.com".to_string()));
    assert!(to.contains(&"peer@x.com".to_string()));
    assert!(!to.contains(&"owner@example.com".to_string()));
    assert_eq!(cc, vec!["watcher@x.com".to_string()]);
    // Only the author's own BCC address carries over.
    assert_eq!(bcc, vec!["owner@example.com".to_string()]);
}

#[test]
fn test_thread_sharing_opens_the_thread_but_not_the_mailbox() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "Shared", "read me", 100),
    );
    let connection = connect(&rig, "owner@example.com");
    backfill(&rig, connection.id);
    let channel = rig
        .domain
        .create_channel(
            &rig.owner_ctx,
            "team",
            intendant_core_domain::messaging::ChannelVisibility::TeamVisible,
            None,
            &[member.user_id],
        )
        .unwrap();
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let thread_id = threads[0].thread.item_id;
    assert!(rig.domain.read_mail_thread(&member, thread_id).is_err());
    rig.domain
        .share_thread_to_space(&rig.owner_ctx, thread_id, channel.space_id)
        .unwrap();
    let (_t, messages) = rig.domain.read_mail_thread(&member, thread_id).unwrap();
    assert_eq!(messages.len(), 1);
    // Sending from the owner's mailbox stays the owner's.
    let draft = rig.domain.create_draft(
        &member,
        connection.id,
        None,
        vec!["x@y.com".to_string()],
        vec![],
        vec![],
        "Nope",
        "body",
    );
    assert!(draft.is_ok()); // composing locally is fine...
    let draft = draft.unwrap();
    // ...but the send runs through the owner's connection, and
    // connection management refuses the member.
    assert!(rig
        .domain
        .send_draft(&member, draft.id, &rig.provider)
        .is_err());
}

#[test]
fn test_task_from_thread_carries_origin_and_leaves_triage_alone() {
    let rig = rig();
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "Work", "do it", 100),
    );
    let connection = connect(&rig, "owner@example.com");
    backfill(&rig, connection.id);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let thread_id = threads[0].thread.item_id;
    let task = rig
        .domain
        .create_task_from_thread(&rig.owner_ctx, thread_id, "Follow up")
        .unwrap();
    assert_eq!(
        task.origin.as_ref().unwrap().kind,
        intendant_core_domain::tasks::OriginKind::MailThread
    );
    rig.domain
        .set_task_status(
            &rig.owner_ctx,
            task.id,
            intendant_core_domain::tasks::TaskStatus::Completed,
        )
        .unwrap();
    let entries = entries_for(&rig, &rig.owner_ctx, thread_id);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].triage, TriageState::Pending);
}

#[test]
fn test_inbound_attachment_ingests_through_the_file_pipeline() {
    let rig = rig();
    let mut with_file = msg("t1", "m1", "a@x.com", "Report", "attached", 100);
    with_file.payload["attachments"] = serde_json::json!([
        { "name": "report.txt", "content_type": "text/plain", "data": "quarterly numbers" }
    ]);
    rig.provider
        .seed_backfill("owner@example.com", "INBOX", with_file);
    let connection = connect(&rig, "owner@example.com");
    backfill(&rig, connection.id);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let files = rig
        .domain
        .files_for_record(&rig.owner_ctx, threads[0].thread.item_id)
        .unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(
        files[0].origin,
        intendant_core_domain::FileOrigin::MailAttachment
    );
    // The default file collection does not surface mail
    // attachments (S10's origin rule).
    let listed = rig
        .domain
        .list_collection(
            &rig.owner_ctx,
            intendant_core_domain::files::CollectionView::Default,
            None,
            0,
        )
        .unwrap();
    assert!(listed.iter().all(|f| f.item_id != files[0].item_id));
}

//! WP14 acceptance tests, drawn from the S08 Section 11 matrix
//! selections named in the M3 build brief: connection binding
//! and scope, backfill completeness and partial honesty, resume,
//! idempotent application, freshness honesty, independent stream
//! failure, scope widening, the outbound submission ledger,
//! administrator standing, unauthenticated-event discard,
//! reconnect semantics, the scheduling decision, and mirroring
//! limits.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::syncprov::{
    ConnectionState, ProviderChange, ProviderKind, SimulatedProvider, StreamState,
};
use intendant_core_domain::{ActorContext, Config, Domain, Role};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let domain = Domain::new(
        MemStore::new(),
        Arc::new(TestClock::new(T0)),
        Arc::new(TestEntropy::new(1414)),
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
    }
}

fn add_member(rig: &Rig, email: &str, name: &str, role: Role) -> ActorContext {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, role)
        .unwrap();
    let (_user, tokens) = rig.domain.complete_provider_sign_in(email, name).unwrap();
    rig.domain
        .accept_invitation(&tokens.access_token, invitation.id)
        .unwrap();
    rig.domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .unwrap()
}

fn msg(thread: &str, id: &str, from: &str, subject: &str, sent_at: i64) -> ProviderChange {
    ProviderChange {
        external_object_id: "INBOX".to_string(),
        external_id: id.to_string(),
        version: 1,
        checkpoint: "0".to_string(),
        payload: serde_json::json!({
            "thread_id": thread,
            "message_id": id,
            "from": from,
            "to": ["owner@example.com"],
            "subject": subject,
            "body": "hello",
            "sent_at": sent_at,
            "folder": "Inbox",
            "direction": "inbound",
        }),
    }
}

fn connect_mail(
    rig: &Rig,
    provider: &SimulatedProvider,
    account: &str,
) -> intendant_core_domain::syncprov::ProviderConnection {
    let _ = provider;
    rig.domain
        .connect_provider(
            &rig.owner_ctx,
            Some(rig.owner_ctx.user_id),
            ProviderKind::Mail,
            "simulated",
            account,
            vec!["INBOX".to_string()],
            Some("vault:mail-1".to_string()),
        )
        .unwrap()
}

#[test]
fn test1_personal_connection_binds_account_and_scope() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    assert_eq!(connection.state, ConnectionState::Connected);
    assert_eq!(connection.credential_ref.as_deref(), Some("vault:mail-1"));
    let streams = rig.domain.connection_streams(connection.id).unwrap();
    assert_eq!(streams.len(), 1);
    assert_eq!(streams[0].external_object_id, "INBOX");
    assert_eq!(streams[0].state, StreamState::Initialising);
    assert!(!streams[0].backfill_complete);
}

#[test]
fn test5_backfill_completeness_and_partial_honesty() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "One", 100),
    );
    provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m2", "a@x.com", "One", 200),
    );
    provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t2", "m3", "b@x.com", "Two", 300),
    );
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    // Before backfill: nothing mirrored, and the state says so.
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert!(threads.is_empty());
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    let stream = rig
        .domain
        .run_backfill(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    assert!(stream.backfill_complete);
    assert_eq!(stream.state, StreamState::Live);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert_eq!(threads.len(), 2);
    assert!(threads.iter().all(|t| !t.sync_partial));
    let (_thread, messages) = rig
        .domain
        .read_mail_thread(
            &rig.owner_ctx,
            threads
                .iter()
                .find(|t| t.thread.provider_thread_id == "t1")
                .unwrap()
                .thread
                .item_id,
        )
        .unwrap();
    assert_eq!(messages.len(), 2);
}

#[test]
fn test6_backfill_interruption_resumes_without_duplicates() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    for i in 1..=5 {
        provider.seed_backfill(
            "owner@example.com",
            "INBOX",
            msg("t1", &format!("m{i}"), "a@x.com", "Thread", i * 100),
        );
    }
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    // Interrupt after the first page (2 of 5 objects).
    provider.set_backfill_page_limit(Some(1));
    let stream = rig
        .domain
        .run_backfill(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    assert!(!stream.backfill_complete);
    assert_eq!(stream.state, StreamState::Lagging);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert_eq!(threads.len(), 1);
    assert!(threads[0].sync_partial);
    let (_t, messages) = rig
        .domain
        .read_mail_thread(&rig.owner_ctx, threads[0].thread.item_id)
        .unwrap();
    assert_eq!(messages.len(), 2);
    // Resume: the rest lands, nothing duplicates.
    provider.set_backfill_page_limit(None);
    let stream = rig
        .domain
        .run_backfill(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    assert!(stream.backfill_complete);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let (_t, messages) = rig
        .domain
        .read_mail_thread(&rig.owner_ctx, threads[0].thread.item_id)
        .unwrap();
    assert_eq!(messages.len(), 5);
}

#[test]
fn test7_change_application_is_idempotent() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let change = msg("t1", "m1", "a@x.com", "Hi", 100);
    assert!(rig
        .domain
        .ingest_provider_event(connection.id, true, &change)
        .unwrap());
    assert!(rig
        .domain
        .ingest_provider_event(connection.id, true, &change)
        .unwrap());
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert_eq!(threads.len(), 1);
    let (_t, messages) = rig
        .domain
        .read_mail_thread(&rig.owner_ctx, threads[0].thread.item_id)
        .unwrap();
    assert_eq!(messages.len(), 1);
}

#[test]
fn test8_freshness_follows_the_last_success() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "Hi", 100),
    );
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    let stream = rig
        .domain
        .run_backfill(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    assert!(stream.last_success_at.is_some());
    provider.set_fetch_failure("transient provider failure");
    let stream = rig
        .domain
        .sync_stream_once(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    assert_eq!(stream.state, StreamState::Lagging);
    assert!(stream.last_error.is_some());
    // The last success stays visible; it is never presented as now.
    assert!(stream.last_success_at.is_some());
}

#[test]
fn test9_streams_fail_independently() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "Hi", 100),
    );
    provider.seed_backfill(
        "owner@example.com",
        "ARCHIVE",
        msg("t2", "m2", "a@x.com", "Old", 50),
    );
    let connection = rig
        .domain
        .connect_provider(
            &rig.owner_ctx,
            Some(rig.owner_ctx.user_id),
            ProviderKind::Mail,
            "simulated",
            "owner@example.com",
            vec!["INBOX".to_string(), "ARCHIVE".to_string()],
            Some("vault:mail-1".to_string()),
        )
        .unwrap();
    let streams = rig.domain.connection_streams(connection.id).unwrap();
    let inbox_stream = streams
        .iter()
        .find(|s| s.external_object_id == "INBOX")
        .unwrap()
        .clone();
    let archive_stream = streams
        .iter()
        .find(|s| s.external_object_id == "ARCHIVE")
        .unwrap()
        .clone();
    provider.set_object_failure("ARCHIVE", "provider error");
    let archive = rig
        .domain
        .run_backfill(&rig.owner_ctx, archive_stream.id, &provider)
        .unwrap();
    assert_eq!(archive.state, StreamState::Lagging);
    let inbox = rig
        .domain
        .run_backfill(&rig.owner_ctx, inbox_stream.id, &provider)
        .unwrap();
    assert!(inbox.backfill_complete);
    assert_eq!(inbox.state, StreamState::Live);
}

#[test]
fn test10_scope_widening_starts_fresh_streams_only() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "Hi", 100),
    );
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .run_backfill(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    let connection = rig
        .domain
        .widen_connection_scope(&rig.owner_ctx, connection.id, vec!["SENT".to_string()])
        .unwrap();
    assert_eq!(connection.scope.len(), 2);
    let streams = rig.domain.connection_streams(connection.id).unwrap();
    let inbox = streams
        .iter()
        .find(|s| s.external_object_id == "INBOX")
        .unwrap();
    let sent = streams
        .iter()
        .find(|s| s.external_object_id == "SENT")
        .unwrap();
    assert_eq!(inbox.state, StreamState::Live);
    assert_eq!(sent.state, StreamState::Initialising);
}

#[test]
fn test11_no_connection_exists_before_authorisation_completes() {
    let rig = rig();
    // The connect act is the completion of authorisation; before
    // it, nothing is retained: no record, no stream, no mirror.
    let connections = rig
        .domain
        .list_provider_connections(&rig.owner_ctx)
        .unwrap();
    assert!(connections.is_empty());
}

#[test]
fn test12_outbound_submission_is_idempotent_and_unknown_blocks() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let payload = serde_json::json!({ "kind": "send" });
    let first = rig
        .domain
        .submit_outbound(
            &rig.owner_ctx,
            connection.id,
            "mail.send",
            "key-1",
            &payload,
            &provider,
        )
        .unwrap();
    let second = rig
        .domain
        .submit_outbound(
            &rig.owner_ctx,
            connection.id,
            "mail.send",
            "key-1",
            &payload,
            &provider,
        )
        .unwrap();
    assert_eq!(first.id, second.id);
    assert_eq!(provider.submission_count(), 1);
    // An unresolved outcome blocks re-submission under a new key
    // discipline: the recorded action is returned for accepted or
    // rejected, and an unknown raises a conflict on repeat.
    provider.set_submit_mode("unknown");
    let unknown = rig
        .domain
        .submit_outbound(
            &rig.owner_ctx,
            connection.id,
            "mail.send",
            "key-2",
            &payload,
            &provider,
        )
        .unwrap();
    assert_eq!(
        unknown.state,
        intendant_core_domain::syncprov::OutboundState::Unknown
    );
    let repeat = rig.domain.submit_outbound(
        &rig.owner_ctx,
        connection.id,
        "mail.send",
        "key-2",
        &payload,
        &provider,
    );
    assert!(repeat.is_err());
}

#[test]
fn test13_administrator_has_no_standing_over_a_personal_connection() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let admin_ctx = add_member(&rig, "admin@example.com", "Admin", Role::Admin);
    assert!(rig
        .domain
        .disconnect_provider(&admin_ctx, connection.id, None)
        .is_err());
    assert!(rig
        .domain
        .widen_connection_scope(&admin_ctx, connection.id, vec!["SENT".to_string()])
        .is_err());
    // The owner can.
    assert!(rig
        .domain
        .disconnect_provider(&rig.owner_ctx, connection.id, None)
        .is_ok());
}

#[test]
fn test14_unauthenticated_provider_events_are_discarded() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let change = msg("t1", "m1", "a@x.com", "Forged", 100);
    assert!(!rig
        .domain
        .ingest_provider_event(connection.id, false, &change)
        .unwrap());
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert!(threads.is_empty());
}

#[test]
fn test15_and_19_reconnect_resumes_and_disconnect_keeps_the_mirror() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "Hi", 100),
    );
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .run_backfill(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    let connection = rig
        .domain
        .disconnect_provider(&rig.owner_ctx, connection.id, Some(&provider))
        .unwrap();
    assert_eq!(connection.state, ConnectionState::Disconnected);
    assert!(connection.credential_ref.is_none());
    assert!(connection.source_disconnected);
    assert_eq!(provider.revoked_accounts().len(), 1);
    // The mirror survives, marked source-disconnected.
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert_eq!(threads.len(), 1);
    assert!(threads[0].source_disconnected);
    let streams = rig.domain.connection_streams(connection.id).unwrap();
    assert_eq!(streams[0].state, StreamState::Stopped);
    // A different account is refused as an identity mismatch.
    let mismatch = rig.domain.reconnect_provider(
        &rig.owner_ctx,
        connection.id,
        "someone-else@example.com",
        Some("vault:mail-2".to_string()),
    );
    assert!(mismatch.is_err());
    // The same account resumes, and sync continues.
    let connection = rig
        .domain
        .reconnect_provider(
            &rig.owner_ctx,
            connection.id,
            "owner@example.com",
            Some("vault:mail-1".to_string()),
        )
        .unwrap();
    assert_eq!(connection.state, ConnectionState::Connected);
    provider.push_change(
        "owner@example.com",
        "INBOX",
        msg("t1", "m2", "a@x.com", "Again", 200),
    );
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .sync_stream_once(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let (_t, messages) = rig
        .domain
        .read_mail_thread(&rig.owner_ctx, threads[0].thread.item_id)
        .unwrap();
    assert_eq!(messages.len(), 2);
}

#[test]
fn test17_workspace_connection_is_admin_managed() {
    let rig = rig();
    let connection = rig
        .domain
        .connect_provider(
            &rig.owner_ctx,
            None,
            ProviderKind::Mail,
            "simulated",
            "team@example.com",
            vec!["INBOX".to_string()],
            Some("vault:team".to_string()),
        )
        .unwrap();
    assert!(connection.owner_user_id.is_none());
    let member_ctx = add_member(&rig, "member@example.com", "Member", Role::Member);
    assert!(rig
        .domain
        .disconnect_provider(&member_ctx, connection.id, None)
        .is_err());
    let admin_ctx = add_member(&rig, "admin2@example.com", "Admin", Role::Admin);
    assert!(rig
        .domain
        .disconnect_provider(&admin_ctx, connection.id, None)
        .is_ok());
}

#[test]
fn test18_due_streams_rotate_without_starvation() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    let connection = rig
        .domain
        .connect_provider(
            &rig.owner_ctx,
            Some(rig.owner_ctx.user_id),
            ProviderKind::Mail,
            "simulated",
            "owner@example.com",
            vec!["A".to_string(), "B".to_string(), "C".to_string()],
            Some("vault:mail-1".to_string()),
        )
        .unwrap();
    provider.set_fetch_failure("transient provider failure");
    for stream in rig.domain.connection_streams(connection.id).unwrap() {
        rig.domain
            .run_backfill(&rig.owner_ctx, stream.id, &provider)
            .unwrap();
    }
    provider.set_fetch_failure("");
    // All three failed streams are due in the far future view, in
    // a deterministic order: none is starved behind another.
    let due = rig.domain.due_streams(rig.ws.id, T0 + 10_000_000).unwrap();
    assert_eq!(due.len(), 3);
    let due_again = rig.domain.due_streams(rig.ws.id, T0 + 10_000_000).unwrap();
    assert_eq!(
        due.iter().map(|s| s.id).collect::<Vec<_>>(),
        due_again.iter().map(|s| s.id).collect::<Vec<_>>()
    );
}

#[test]
fn test20_rate_limit_shows_lagging_with_a_retry_time() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    provider.set_fetch_failure("rate limit exceeded");
    let stream = rig
        .domain
        .run_backfill(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    assert_eq!(stream.state, StreamState::Lagging);
    assert!(stream.next_attempt_at > T0);
    provider.set_fetch_failure("");
    let stream = rig
        .domain
        .run_backfill(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    assert!(stream.backfill_complete);
}

#[test]
fn test21_mirroring_never_exceeds_the_granted_scope() {
    let rig = rig();
    let provider = SimulatedProvider::new();
    provider.seed_backfill(
        "owner@example.com",
        "SENT",
        msg("t9", "m9", "a@x.com", "Secret", 100),
    );
    provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        msg("t1", "m1", "a@x.com", "Hi", 100),
    );
    let connection = connect_mail(&rig, &provider, "owner@example.com");
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .run_backfill(&rig.owner_ctx, stream.id, &provider)
        .unwrap();
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].thread.provider_thread_id, "t1");
}

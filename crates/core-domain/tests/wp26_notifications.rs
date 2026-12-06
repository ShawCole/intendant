//! WP26 acceptance tests, from the S27 pass as amended by
//! observation: exactly three channels, the forty-class
//! catalogue, disable-list preferences, per-item mute /
//! mentions-only / snooze, no coalescing, no quiet hours, the
//! digest as a single toggle, send-time access re-checks with
//! recorded suppressions, and the one-week mail rule.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::inbox::InboxView;
use intendant_core_domain::messaging::{ChannelVisibility, SendMessage};
use intendant_core_domain::notifications::{Channel, NotifState, NOTIFICATION_CLASSES};
use intendant_core_domain::protocol::Scope;
use intendant_core_domain::richtext::{Block, Inline, RichText};
use intendant_core_domain::syncprov::{ProviderChange, ProviderKind, SimulatedProvider};
use intendant_core_domain::{ActorContext, Config, Domain, Id, Role};
use intendant_core_store::MemStore;
use serde_json::json;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;
const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: ActorContext,
    member_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(2626)),
        Config::default(),
    );
    let (_u, tokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&tokens.access_token, "Team", false)
        .unwrap();
    let owner_ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
    let inv = domain
        .invite_member(&owner_ctx, "member@example.com", Role::Member)
        .unwrap();
    let (_u2, t2) = domain
        .complete_provider_sign_in("member@example.com", "Member")
        .unwrap();
    domain.accept_invitation(&t2.access_token, inv.id).unwrap();
    let member_ctx = domain.actor_context(&t2.access_token, ws.id).unwrap();
    Rig {
        domain,
        clock,
        owner_ctx,
        member_ctx,
        ws,
    }
}

fn channel(rig: &Rig) -> Id {
    rig.domain
        .create_channel(
            &rig.owner_ctx,
            "general",
            ChannelVisibility::TeamVisible,
            None,
            &[rig.member_ctx.user_id],
        )
        .unwrap()
        .space_id
}

fn say(rig: &Rig, ctx: &ActorContext, space: Id, text: &str) {
    rig.domain
        .send_message(
            ctx,
            space,
            SendMessage {
                body: RichText::from_plain(text),
                thread_root: None,
                ..Default::default()
            },
        )
        .unwrap();
}

fn say_mentioning(rig: &Rig, ctx: &ActorContext, space: Id, text: &str, who: Id, label: &str) {
    let body = RichText {
        blocks: vec![Block::Paragraph {
            inlines: vec![
                Inline::plain(text),
                Inline::mention_member(who, format!(" @{label}")),
            ],
        }],
    };
    rig.domain
        .send_message(
            ctx,
            space,
            SendMessage {
                body,
                thread_root: None,
                ..Default::default()
            },
        )
        .unwrap();
}

fn history(
    rig: &Rig,
    ctx: &ActorContext,
) -> Vec<intendant_core_domain::notifications::NotificationRecord> {
    rig.domain.notification_history(ctx, 0).unwrap()
}

fn pump(rig: &Rig) {
    rig.domain.pump_notification_events(rig.ws.id).unwrap();
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
}

#[test]
fn catalogue_is_exactly_forty_with_mandatory_labels() {
    assert_eq!(NOTIFICATION_CLASSES.len(), 40);
    let rig = rig();
    let settings = rig.domain.notification_settings(&rig.member_ctx).unwrap();
    assert_eq!(settings.classes.len(), 40);
    assert!(
        settings
            .classes
            .iter()
            .filter(|c| c.mandatory.is_some())
            .count()
            >= 3
    );
    // A mandatory class cannot be disabled, and the refusal
    // carries its reason.
    let err = rig
        .domain
        .set_class_disabled(&rig.member_ctx, "inbox_reauthentication", true)
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    assert!(err.message().contains("mandatory"), "{}", err.message());
    // An unknown class is refused with the catalogue size.
    let err = rig
        .domain
        .set_class_disabled(&rig.member_ctx, "telepathy", true)
        .unwrap_err();
    assert!(err.message().contains("40"), "{}", err.message());
}

#[test]
fn channel_message_notifies_and_never_touches_the_inbox() {
    let rig = rig();
    let space = channel(&rig);
    pump(&rig); // settle the creation events
    let before: Vec<(Id, String)> = rig
        .domain
        .list_inbox(&rig.member_ctx, InboxView::Default, None, 0)
        .unwrap()
        .iter()
        .map(|e| (e.id, format!("{:?}", e.triage)))
        .collect();
    say(&rig, &rig.owner_ctx, space, "hello channel");
    rig.domain.pump_notification_events(rig.ws.id).unwrap();
    let records = history(&rig, &rig.member_ctx);
    let in_app: Vec<_> = records
        .iter()
        .filter(|r| r.class_id == "channel_message" && r.channel == Channel::InApp)
        .collect();
    assert_eq!(in_app.len(), 1);
    assert_eq!(in_app[0].state, NotifState::Queued);
    assert!(records
        .iter()
        .any(|r| r.class_id == "channel_message" && r.channel == Channel::Email));
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
    let records = history(&rig, &rig.member_ctx);
    let delivered = records
        .iter()
        .find(|r| r.class_id == "channel_message" && r.channel == Channel::InApp)
        .unwrap();
    assert_eq!(delivered.state, NotifState::Delivered);
    // The notification is a pointer: the Inbox is unchanged by
    // pumping and delivery alike.
    let after: Vec<(Id, String)> = rig
        .domain
        .list_inbox(&rig.member_ctx, InboxView::Default, None, 0)
        .unwrap()
        .iter()
        .map(|e| (e.id, format!("{:?}", e.triage)))
        .collect();
    assert_eq!(before, after);
}

#[test]
fn mention_replaces_the_plain_message_notification() {
    let rig = rig();
    let space = channel(&rig);
    pump(&rig);
    say_mentioning(
        &rig,
        &rig.owner_ctx,
        space,
        "please see",
        rig.member_ctx.user_id,
        "Member",
    );
    pump(&rig);
    let records = history(&rig, &rig.member_ctx);
    let for_space: Vec<_> = records
        .iter()
        .filter(|r| r.space_id == Some(space) && r.channel == Channel::InApp)
        .collect();
    assert_eq!(for_space.len(), 1, "one record, not two: {for_space:?}");
    assert_eq!(for_space[0].class_id, "channel_mention");
    assert_eq!(for_space[0].state, NotifState::Delivered);
}

#[test]
fn bursts_are_never_coalesced() {
    let rig = rig();
    let space = channel(&rig);
    pump(&rig);
    for i in 0..8 {
        say(&rig, &rig.owner_ctx, space, &format!("burst {i}"));
    }
    pump(&rig);
    let records = history(&rig, &rig.member_ctx);
    let count = records
        .iter()
        .filter(|r| r.class_id == "channel_message" && r.channel == Channel::InApp)
        .count();
    assert_eq!(count, 8);
}

#[test]
fn bot_authored_activity_produces_nothing_for_human_seats() {
    let rig = rig();
    let space = channel(&rig);
    let agent = Id::from_counter(777);
    rig.domain
        .add_agent_to_space(&rig.owner_ctx, space, agent)
        .unwrap();
    pump(&rig);
    rig.domain
        .send_agent_message(
            rig.ws.id,
            agent,
            space,
            SendMessage {
                body: RichText::from_plain("agent here"),
                thread_root: None,
                ..Default::default()
            },
        )
        .unwrap();
    pump(&rig);
    let records = history(&rig, &rig.member_ctx);
    assert!(
        records.iter().all(|r| r.class_id != "channel_message"),
        "{records:?}"
    );
}

#[test]
fn disabled_class_suppresses_with_the_decision_recorded() {
    let rig = rig();
    let space = channel(&rig);
    rig.domain
        .set_class_disabled(&rig.member_ctx, "channel_message", true)
        .unwrap();
    say(&rig, &rig.owner_ctx, space, "muted by class");
    pump(&rig);
    let records = history(&rig, &rig.member_ctx);
    let record = records
        .iter()
        .find(|r| r.class_id == "channel_message")
        .expect("a suppression is still a record");
    assert_eq!(record.state, NotifState::Suppressed);
    assert!(record.decision.contains("disabled"), "{}", record.decision);
    // Nothing on any channel.
    assert!(records
        .iter()
        .filter(|r| r.class_id == "channel_message")
        .all(|r| r.state == NotifState::Suppressed));
}

#[test]
fn unsubscribe_disables_one_class_by_email_only() {
    let rig = rig();
    let space = channel(&rig);
    rig.domain
        .unsubscribe_email(&rig.member_ctx, "channel_message")
        .unwrap();
    say(&rig, &rig.owner_ctx, space, "hello");
    pump(&rig);
    let records = history(&rig, &rig.member_ctx);
    let email = records
        .iter()
        .find(|r| r.class_id == "channel_message" && r.channel == Channel::Email)
        .unwrap();
    assert_eq!(email.state, NotifState::Suppressed);
    let in_app = records
        .iter()
        .find(|r| r.class_id == "channel_message" && r.channel == Channel::InApp)
        .unwrap();
    assert_eq!(in_app.state, NotifState::Delivered);
    let settings = rig.domain.notification_settings(&rig.member_ctx).unwrap();
    let class = settings
        .classes
        .iter()
        .find(|c| c.id == "channel_message")
        .unwrap();
    assert!(class.email_disabled);
    assert!(!class.disabled);
}

#[test]
fn item_mute_mentions_only_and_snooze() {
    let rig = rig();
    let space = channel(&rig);
    pump(&rig);
    // Mentions-only: a plain message is suppressed, a mention
    // is delivered.
    rig.domain
        .set_item_rule(&rig.member_ctx, space, Some("mentions_only"), None)
        .unwrap();
    say(&rig, &rig.owner_ctx, space, "plain");
    pump(&rig);
    let records = history(&rig, &rig.member_ctx);
    let plain = records
        .iter()
        .find(|r| r.class_id == "channel_message" && r.channel == Channel::InApp)
        .unwrap();
    assert_eq!(plain.state, NotifState::Suppressed);
    assert!(
        plain.decision.contains("mentions only"),
        "{}",
        plain.decision
    );
    say_mentioning(
        &rig,
        &rig.owner_ctx,
        space,
        "hey",
        rig.member_ctx.user_id,
        "Member",
    );
    pump(&rig);
    let records = history(&rig, &rig.member_ctx);
    assert!(records
        .iter()
        .any(|r| r.class_id == "channel_mention" && r.state == NotifState::Delivered));
    // Snooze: held, then released after it lapses.
    rig.domain
        .set_item_rule(&rig.member_ctx, space, None, Some(T0 + HOUR))
        .unwrap();
    say(&rig, &rig.owner_ctx, space, "while snoozed");
    rig.domain.pump_notification_events(rig.ws.id).unwrap();
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
    let records = history(&rig, &rig.member_ctx);
    let held = records
        .iter()
        .filter(|r| r.class_id == "channel_message")
        .find(|r| r.state == NotifState::Held)
        .expect("the snoozed message is held");
    assert!(held.decision.contains("snoozed"), "{}", held.decision);
    rig.clock.advance(HOUR + 1);
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
    let records = history(&rig, &rig.member_ctx);
    assert!(records
        .iter()
        .any(|r| r.class_id == "channel_message" && r.state == NotifState::Delivered));
    // Mute: suppressed outright.
    rig.domain
        .set_item_rule(&rig.member_ctx, space, Some("muted"), None)
        .unwrap();
    say(&rig, &rig.owner_ctx, space, "while muted");
    pump(&rig);
    let records = history(&rig, &rig.member_ctx);
    assert!(records.iter().any(|r| {
        r.class_id == "channel_message"
            && r.state == NotifState::Suppressed
            && r.decision.contains("muted")
    }));
}

#[test]
fn send_time_rechecks_suppress_revoked_deleted_and_changed() {
    let rig = rig();
    // Revoked access: grant, pump, revoke, deliver.
    let doc = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            "Private notes",
            intendant_core_domain::documents::Placement::Root,
            RichText::from_plain("x"),
        )
        .unwrap();
    let grant = rig
        .domain
        .grant_access(
            &rig.owner_ctx,
            doc.id,
            rig.member_ctx.user_id,
            intendant_core_domain::AccessLevel::Viewer,
        )
        .unwrap();
    rig.domain.pump_notification_events(rig.ws.id).unwrap();
    rig.domain.revoke_grant(&rig.owner_ctx, grant.id).unwrap();
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
    let records = history(&rig, &rig.member_ctx);
    let record = records
        .iter()
        .find(|r| r.class_id == "access_granted")
        .expect("the grant produced a record");
    assert_eq!(record.state, NotifState::Suppressed);
    assert!(record.decision.contains("revoked"), "{}", record.decision);
    // Deleted item: grant on a second document, delete it,
    // deliver.
    let doc2 = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            "Doomed",
            intendant_core_domain::documents::Placement::Root,
            RichText::from_plain("x"),
        )
        .unwrap();
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            doc2.id,
            rig.member_ctx.user_id,
            intendant_core_domain::AccessLevel::Viewer,
        )
        .unwrap();
    rig.domain.pump_notification_events(rig.ws.id).unwrap();
    rig.domain.delete_document(&rig.owner_ctx, doc2.id).unwrap();
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
    let records = history(&rig, &rig.member_ctx);
    let doomed: Vec<_> = records
        .iter()
        .filter(|r| r.class_id == "access_granted" && r.item_id == Some(doc2.id))
        .collect();
    assert!(doomed
        .iter()
        .all(|r| r.state == NotifState::Suppressed && r.decision.contains("deleted")));
    // Rule changed while queued: disable after the pump,
    // before delivery — the send-time rule governs.
    let space = channel(&rig);
    pump(&rig);
    say(&rig, &rig.owner_ctx, space, "queued then disabled");
    rig.domain.pump_notification_events(rig.ws.id).unwrap();
    rig.domain
        .set_class_disabled(&rig.member_ctx, "channel_message", true)
        .unwrap();
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
    let records = history(&rig, &rig.member_ctx);
    let record = records
        .iter()
        .find(|r| r.class_id == "channel_message" && r.channel == Channel::InApp)
        .unwrap();
    assert_eq!(record.state, NotifState::Suppressed);
    assert!(
        record.decision.contains("disabled before send"),
        "{}",
        record.decision
    );
}

#[test]
fn dead_tokens_fail_then_die_and_bounces_suspend_email() {
    let rig = rig();
    let space = channel(&rig);
    let device = rig
        .domain
        .register_device(&rig.member_ctx, "Phone", "token-abc")
        .unwrap();
    // The stored reference is a hash, never the token.
    assert_ne!(device.token_ref, "token-abc");
    pump(&rig);
    rig.domain.report_device_token_invalid(device.id).unwrap();
    for i in 0..3 {
        say(&rig, &rig.owner_ctx, space, &format!("ping {i}"));
        pump(&rig);
    }
    let settings = rig.domain.notification_settings(&rig.member_ctx).unwrap();
    let device_view = settings.devices.iter().find(|d| d.id == device.id).unwrap();
    assert_eq!(device_view.state, "Dead");
    assert_eq!(device_view.failures, 3);
    let records = history(&rig, &rig.member_ctx);
    assert!(records
        .iter()
        .any(|r| r.channel == Channel::Push && r.state == NotifState::Failed));
    // Bounces: two suspend email, visibly.
    rig.domain.report_email_bounce(&rig.member_ctx).unwrap();
    rig.domain.report_email_bounce(&rig.member_ctx).unwrap();
    let settings = rig.domain.notification_settings(&rig.member_ctx).unwrap();
    assert!(settings.email_suspended);
    say(&rig, &rig.owner_ctx, space, "after suspension");
    pump(&rig);
    let records = history(&rig, &rig.member_ctx);
    assert!(records.iter().any(|r| {
        r.class_id == "channel_message"
            && r.channel == Channel::Email
            && r.state == NotifState::Failed
    }));
}

#[test]
fn digest_holds_drops_handled_and_never_touches_the_inbox() {
    let rig = rig();
    let space = channel(&rig);
    rig.domain
        .set_digest_enabled(&rig.member_ctx, true)
        .unwrap();
    pump(&rig);
    say(&rig, &rig.owner_ctx, space, "one");
    say(&rig, &rig.owner_ctx, space, "two");
    rig.domain.pump_notification_events(rig.ws.id).unwrap();
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
    let records = history(&rig, &rig.member_ctx);
    let held: Vec<_> = records
        .iter()
        .filter(|r| r.channel == Channel::Email && r.state == NotifState::Held)
        .collect();
    assert_eq!(held.len(), 2);
    // The digest bundles both, and the Inbox is untouched.
    let before: Vec<(Id, String)> = rig
        .domain
        .list_inbox(&rig.member_ctx, InboxView::Default, None, 0)
        .unwrap()
        .iter()
        .map(|e| (e.id, format!("{:?}", e.triage)))
        .collect();
    let digest = rig.domain.build_digest(&rig.member_ctx).unwrap();
    assert!(digest.is_some());
    assert_eq!(digest.unwrap().notification_ids.len(), 2);
    let after: Vec<(Id, String)> = rig
        .domain
        .list_inbox(&rig.member_ctx, InboxView::Default, None, 0)
        .unwrap()
        .iter()
        .map(|e| (e.id, format!("{:?}", e.triage)))
        .collect();
    assert_eq!(before, after);
    // Nothing left: an empty digest is not sent.
    assert!(rig.domain.build_digest(&rig.member_ctx).unwrap().is_none());
}

#[test]
fn approval_requests_notify_the_owning_member_not_the_agent() {
    let rig = rig();
    let agent = Id::from_counter(888);
    rig.domain
        .open_agent_conversation(&rig.owner_ctx, agent)
        .unwrap();
    let credential = rig
        .domain
        .issue_credential(
            &rig.owner_ctx,
            agent,
            true,
            "agent key",
            Scope::read_and_write(),
            None,
        )
        .unwrap()
        .credential;
    let session = rig
        .domain
        .invoke_agent(
            &rig.owner_ctx,
            credential.id,
            None,
            "send mail",
            vec![intendant_core_domain::agents::PlannedCall {
                method: "mail.send".to_string(),
                params: json!({ "to": "a@example.com", "subject": "s", "body": "b" }),
            }],
            None,
            None,
            None,
        )
        .unwrap();
    rig.domain.run_session(session.id).unwrap();
    pump(&rig);
    let records = history(&rig, &rig.owner_ctx);
    assert!(records
        .iter()
        .any(|r| r.class_id == "agent_session_waiting" && r.state == NotifState::Delivered));
    // The agent itself has no notification history.
    let agent_ctx = ActorContext {
        user_id: agent,
        workspace_id: rig.ws.id,
        membership_id: agent,
        role: Role::Member,
    };
    assert!(rig
        .domain
        .notification_history(&agent_ctx, 0)
        .unwrap()
        .is_empty());
}

#[test]
fn history_pages_at_fifty() {
    let rig = rig();
    let space = channel(&rig);
    pump(&rig);
    for i in 0..30 {
        say(&rig, &rig.owner_ctx, space, &format!("msg {i}"));
    }
    pump(&rig);
    // 30 messages × 2 channels = 60 records for the member.
    let page1 = rig.domain.notification_history(&rig.member_ctx, 0).unwrap();
    assert_eq!(page1.len(), 50);
    let page2 = rig
        .domain
        .notification_history(&rig.member_ctx, 50)
        .unwrap();
    assert_eq!(page2.len(), 10);
}

// ------------------------------------------------------ mail

struct MailRig {
    domain: Domain<MemStore>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
    provider: SimulatedProvider,
}

fn mail_rig() -> MailRig {
    let domain = Domain::new(
        MemStore::new(),
        Arc::new(TestClock::new(T0)),
        Arc::new(TestEntropy::new(1515)),
        Config::default(),
    );
    let (_u, tokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&tokens.access_token, "Team", false)
        .unwrap();
    let owner_ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
    MailRig {
        domain,
        owner_ctx,
        ws,
        provider: SimulatedProvider::new(),
    }
}

fn mail_msg(thread: &str, id: &str, subject: &str, sent_at: i64) -> ProviderChange {
    ProviderChange {
        external_object_id: "INBOX".to_string(),
        external_id: id.to_string(),
        version: 1,
        checkpoint: "0".to_string(),
        payload: json!({
            "thread_id": thread, "message_id": id, "from": "sender@example.com",
            "to": ["owner@example.com"], "subject": subject, "body": "body",
            "sent_at": sent_at, "folder": "Inbox", "direction": "inbound",
        }),
    }
}

fn deliver_mail(rig: &MailRig, thread: &str, id: &str, subject: &str, sent_at: i64) {
    let connection = rig
        .domain
        .connect_provider(
            &rig.owner_ctx,
            Some(rig.owner_ctx.user_id),
            ProviderKind::Mail,
            "simulated",
            "owner@example.com",
            vec!["INBOX".to_string()],
            Some("vault:mail".to_string()),
        )
        .unwrap();
    rig.provider.seed_backfill(
        "owner@example.com",
        "INBOX",
        mail_msg(thread, id, subject, sent_at),
    );
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .run_backfill(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
}

#[test]
fn new_email_notifies_but_week_old_mail_does_not() {
    let rig = mail_rig();
    deliver_mail(&rig, "t-fresh", "m1", "Fresh", T0 - HOUR);
    rig.domain.pump_notification_events(rig.ws.id).unwrap();
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
    let records = rig.domain.notification_history(&rig.owner_ctx, 0).unwrap();
    assert!(records
        .iter()
        .any(|r| r.class_id == "new_email" && r.state == NotifState::Delivered));
    // A second account delivers mail dated eight days before
    // it reached the Workspace: no notification at all.
    let rig2 = mail_rig();
    deliver_mail(&rig2, "t-old", "m9", "Ancient", T0 - 8 * DAY);
    rig2.domain.pump_notification_events(rig2.ws.id).unwrap();
    let records = rig2
        .domain
        .notification_history(&rig2.owner_ctx, 0)
        .unwrap();
    assert!(
        records.iter().all(|r| r.class_id != "new_email"),
        "{records:?}"
    );
}

#[test]
fn noise_classified_mail_never_pushes_and_only_rides_the_digest() {
    let rig = mail_rig();
    deliver_mail(&rig, "t-noise", "m1", "Newsletter", T0 - HOUR);
    // The owner reclassifies the thread's entry to Noise
    // before the notification engine runs.
    let entries = rig
        .domain
        .list_inbox(&rig.owner_ctx, InboxView::Default, None, 0)
        .unwrap();
    let entry = entries
        .first()
        .expect("the delivered mail raised an inbox entry")
        .clone();
    rig.domain
        .reclassify_inbox_entry(
            &rig.owner_ctx,
            entry.id,
            intendant_core_domain::Classification::Noise,
            false,
        )
        .unwrap();
    rig.domain.set_digest_enabled(&rig.owner_ctx, true).unwrap();
    rig.domain.pump_notification_events(rig.ws.id).unwrap();
    rig.domain.deliver_notifications(rig.ws.id).unwrap();
    let records = rig.domain.notification_history(&rig.owner_ctx, 0).unwrap();
    let mail_records: Vec<_> = records
        .iter()
        .filter(|r| r.class_id == "new_email")
        .collect();
    assert_eq!(mail_records.len(), 1, "{mail_records:?}");
    assert_eq!(mail_records[0].channel, Channel::Email);
    assert_eq!(mail_records[0].state, NotifState::Held);
}

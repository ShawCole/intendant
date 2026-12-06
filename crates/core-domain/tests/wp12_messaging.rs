//! WP12 acceptance tests, drawn from the S11 Section 11 matrix
//! as amended (observation amendments govern where they conflict
//! with the pass), plus the M2 brief's WP12 selection.
//!
//! Excluded per the brief: tests 5, 6, 17, 24 (bridged
//! conversations and mail sharing — a later milestone) and the
//! agent-execution halves of tests 11 and 25 (mechanics and
//! records are tested; execution is a later milestone).

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::inbox::InboxView;
use intendant_core_domain::messaging::{
    ActorKind, ChannelVisibility, NotificationPreference, SendMessage,
};
use intendant_core_domain::richtext::{Inline, RichText};
use intendant_core_domain::{
    ActorContext, Config, Domain, Endpoint, Id, InboxReason, Role, SearchQuery,
};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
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
        clock,
        owner_ctx,
        ws,
    }
}

fn add_member(
    rig: &Rig,
    email: &str,
    name: &str,
) -> (intendant_core_domain::UserAccount, ActorContext) {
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

fn send(
    rig: &Rig,
    ctx: &ActorContext,
    space: Id,
    text: &str,
) -> intendant_core_domain::messaging::Message {
    rig.domain
        .send_message(
            ctx,
            space,
            SendMessage {
                body: RichText::from_plain(text),
                ..Default::default()
            },
        )
        .unwrap()
}

fn reply(
    rig: &Rig,
    ctx: &ActorContext,
    space: Id,
    root: Id,
    text: &str,
) -> intendant_core_domain::messaging::Message {
    rig.domain
        .send_message(
            ctx,
            space,
            SendMessage {
                body: RichText::from_plain(text),
                thread_root: Some(root),
                ..Default::default()
            },
        )
        .unwrap()
}

fn body_with_mentions(text: &str, members: &[(Id, &str)], items: &[(Id, &str)]) -> RichText {
    let mut inlines = vec![Inline::plain(text)];
    for (id, label) in members {
        inlines.push(Inline::mention_member(*id, format!(" @{label}")));
    }
    for (id, label) in items {
        inlines.push(Inline::mention_item(*id, format!(" [{label}]")));
    }
    RichText {
        blocks: vec![intendant_core_domain::richtext::Block::Paragraph { inlines }],
    }
}

fn inbox_reasons(rig: &Rig, ctx: &ActorContext, target: Id) -> Vec<InboxReason> {
    rig.domain
        .list_inbox(ctx, InboxView::Default, None, 0)
        .unwrap()
        .into_iter()
        .filter(|e| e.target_item_id == target)
        .flat_map(|e| e.reasons.into_iter().filter(|r| r.live).map(|r| r.reason))
        .collect()
}

fn all_live_reasons(rig: &Rig, ctx: &ActorContext) -> Vec<(Id, InboxReason)> {
    rig.domain
        .list_inbox(ctx, InboxView::Default, None, 0)
        .unwrap()
        .into_iter()
        .flat_map(|e| {
            let target = e.target_item_id;
            e.reasons
                .into_iter()
                .filter(|r| r.live)
                .map(move |r| (target, r.reason))
        })
        .collect()
}

fn channel(rig: &Rig, name: &str, visibility: ChannelVisibility, participants: &[Id]) -> Id {
    rig.domain
        .create_channel(&rig.owner_ctx, name, visibility, None, participants)
        .unwrap()
        .space_id
}

// ------------------------------------------------------------ S11 test 1

#[test]
fn test1_direct_message_unique_per_pair_with_history() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let dm = rig
        .domain
        .open_direct_message(&rig.owner_ctx, ada.id)
        .unwrap();
    let first = send(&rig, &rig.owner_ctx, dm.space_id, "hello ada");
    let second = send(&rig, &ada_ctx, dm.space_id, "hello owner");
    // Reopening from either side returns the same space.
    let reopened = rig
        .domain
        .open_direct_message(&ada_ctx, rig.owner_ctx.user_id)
        .unwrap();
    assert_eq!(reopened.space_id, dm.space_id);
    let again = rig
        .domain
        .open_direct_message(&rig.owner_ctx, ada.id)
        .unwrap();
    assert_eq!(again.space_id, dm.space_id);
    let history = rig
        .domain
        .list_history(&ada_ctx, dm.space_id, None)
        .unwrap();
    let texts: Vec<String> = history
        .messages
        .iter()
        .map(|v| v.message.visible_text())
        .collect();
    assert_eq!(texts, vec!["hello ada", "hello owner"]);
    assert!(first.position < second.position);
    // A DM raises Conversation Activity for the recipient.
    assert!(inbox_reasons(&rig, &ada_ctx, first.id).contains(&InboxReason::ConversationActivity));
}

// ------------------------------------------------------------ S11 test 2

#[test]
fn test2_joining_channel_grants_retroactive_access_and_sharing() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "general", ChannelVisibility::TeamVisible, &[]);
    send(&rig, &rig.owner_ctx, space, "before ada joined");
    let doc = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            "Shared doc",
            intendant_core_domain::documents::Placement::Root,
            RichText::from_plain("doc body"),
        )
        .unwrap();
    let mention = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: body_with_mentions("see this", &[], &[(doc.id, "Shared doc")]),
                ..Default::default()
            },
        )
        .unwrap();
    let _ = mention;
    rig.domain.join_channel(&ada_ctx, space).unwrap();
    // History from before joining is readable.
    let history = rig.domain.list_history(&ada_ctx, space, None).unwrap();
    assert_eq!(history.messages.len(), 2);
    // The mentioned Document opens under Channel Sharing.
    let level = rig
        .domain
        .access_level_for(ada.id, &rig.domain.item_by_id(doc.id).unwrap().unwrap())
        .unwrap();
    assert!(level.is_some());
    // The directory lists the team-visible channel.
    let directory = rig.domain.channel_directory(&ada_ctx).unwrap();
    assert!(directory.iter().any(|s| s.space_id == space));
}

// ------------------------------------------------------- S11 tests 3 + 7

#[test]
fn test3_and_7_thread_collapse_threshold_is_three() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "threads", ChannelVisibility::TeamVisible, &[ada.id]);
    let root = send(&rig, &rig.owner_ctx, space, "root message");
    for i in 1..=3 {
        reply(&rig, &ada_ctx, space, root.id, &format!("reply {i}"));
    }
    let history = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    let root_view = history
        .messages
        .iter()
        .find(|v| v.message.id == root.id)
        .unwrap();
    assert_eq!(root_view.reply_count, 3);
    assert_eq!(root_view.inline_replies.len(), 3);
    assert_eq!(root_view.collapsed_count, 0);
    // The fourth reply is the first collapsed.
    reply(&rig, &ada_ctx, space, root.id, "reply 4");
    let history = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    let root_view = history
        .messages
        .iter()
        .find(|v| v.message.id == root.id)
        .unwrap();
    assert_eq!(root_view.reply_count, 4);
    assert_eq!(root_view.inline_replies.len(), 3);
    assert_eq!(root_view.collapsed_count, 1);
    // The full Thread read returns every reply, in order, and
    // replies are searchable.
    let thread = rig.domain.get_thread(&rig.owner_ctx, root.id).unwrap();
    assert_eq!(thread.replies.len(), 4);
    let response = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "reply 4".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(response
        .results
        .iter()
        .any(|r| r.item.title.contains("reply 4")));
}

// ------------------------------------------------------------ S11 test 8

#[test]
fn test8_reply_to_reply_joins_the_same_thread() {
    let rig = rig();
    let space = channel(&rig, "nesting", ChannelVisibility::TeamVisible, &[]);
    let root = send(&rig, &rig.owner_ctx, space, "root");
    let first = reply(&rig, &rig.owner_ctx, space, root.id, "first reply");
    let second = reply(&rig, &rig.owner_ctx, space, first.id, "reply to reply");
    assert_eq!(second.thread_root, Some(root.id));
    let thread = rig.domain.get_thread(&rig.owner_ctx, root.id).unwrap();
    assert_eq!(thread.replies.len(), 2);
    assert_eq!(thread.replies[1].id, second.id);
}

// ------------------------------------------------------------ S11 test 4

#[test]
fn test4_task_created_from_message_carries_origin_link() {
    let rig = rig();
    let space = channel(&rig, "tasks", ChannelVisibility::TeamVisible, &[]);
    let message = send(&rig, &rig.owner_ctx, space, "please do the thing");
    let task = rig
        .domain
        .create_task_from_message(&rig.owner_ctx, message.id, "Do the thing")
        .unwrap();
    let origin = task.origin.clone().expect("origin link recorded");
    assert_eq!(origin.target_item_id, Some(message.id));
    // The Message's presentation shows the connection through its
    // backlinks.
    let backlinks = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(message.id), 0)
        .unwrap();
    assert!(backlinks
        .iter()
        .any(|b| b.source_item.as_ref().map(|i| i.id) == Some(task.id)));
}

// ------------------------------------------------------------ S11 test 9

#[test]
fn test9_leave_and_rejoin_history_intact_no_absence_entries() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "leaving", ChannelVisibility::Private, &[ada.id]);
    let own = send(&rig, &ada_ctx, space, "ada was here");
    rig.domain.leave_messaging_space(&ada_ctx, space).unwrap();
    let during = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: body_with_mentions("while you were out", &[(ada.id, "Ada")], &[]),
                ..Default::default()
            },
        )
        .unwrap();
    // No Inbox Entry was created for the absence period.
    assert!(inbox_reasons(&rig, &ada_ctx, during.id).is_empty());
    // Rejoining (the creator re-adds her) restores the history.
    rig.domain
        .add_member_to_space(&rig.owner_ctx, space, ada.id)
        .unwrap();
    let history = rig.domain.list_history(&ada_ctx, space, None).unwrap();
    let texts: Vec<String> = history
        .messages
        .iter()
        .map(|v| v.message.visible_text())
        .collect();
    assert!(texts.iter().any(|t| t.contains("while you were out")));
    assert!(history
        .messages
        .iter()
        .any(|v| v.message.id == own.id && v.message.author_id == ada.id));
}

// ----------------------------------------------------------- S11 test 10

#[test]
fn test10_reaction_toggle_never_counts_twice() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "reactions", ChannelVisibility::TeamVisible, &[ada.id]);
    let message = send(&rig, &rig.owner_ctx, space, "react to me");
    assert!(rig
        .domain
        .toggle_reaction(&ada_ctx, message.id, "👍")
        .unwrap());
    let summaries = rig.domain.reaction_summaries(&ada_ctx, message.id).unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].count, 1);
    assert!(summaries[0].mine);
    // Re-applying toggles off: the count is zero, never two.
    assert!(!rig
        .domain
        .toggle_reaction(&ada_ctx, message.id, "👍")
        .unwrap());
    let summaries = rig.domain.reaction_summaries(&ada_ctx, message.id).unwrap();
    assert!(summaries.is_empty());
    // An unrecognised symbol is rejected.
    assert!(rig
        .domain
        .toggle_reaction(&ada_ctx, message.id, "not-a-symbol")
        .is_err());
    // A Reaction creates no Inbox Entry and no Link.
    assert!(all_live_reasons(&rig, &rig.owner_ctx).is_empty());
    let backlinks = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(message.id), 0)
        .unwrap();
    assert!(backlinks.is_empty());
}

// ----------------------------------------------------------- S11 test 11

#[test]
fn test11_mention_of_item_person_and_agent() {
    let rig = rig();
    let (ada, _ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let ada_ctx = _ada_ctx;
    let space = channel(&rig, "mentions", ChannelVisibility::TeamVisible, &[ada.id]);
    let agent = Id::from_counter(777);
    rig.domain
        .add_agent_to_space(&rig.owner_ctx, space, agent)
        .unwrap();
    let doc = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            "Mentioned doc",
            intendant_core_domain::documents::Placement::Root,
            RichText::from_plain("body"),
        )
        .unwrap();
    let message = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: body_with_mentions(
                    "all together",
                    &[(ada.id, "Ada"), (agent, "Agent")],
                    &[(doc.id, "Mentioned doc")],
                ),
                ..Default::default()
            },
        )
        .unwrap();
    // The Item is Linked.
    let backlinks = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(doc.id), 0)
        .unwrap();
    assert!(backlinks
        .iter()
        .any(|b| b.source_item.as_ref().map(|i| i.id) == Some(message.id)));
    // The person receives a Mention Entry.
    assert!(inbox_reasons(&rig, &ada_ctx, message.id).contains(&InboxReason::Mention));
    // The Agent's session opens in a Thread on the Message.
    let sessions = rig
        .domain
        .agent_sessions_for(&rig.owner_ctx, message.id)
        .unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].agent_id, agent);
    assert_eq!(sessions[0].root_message_id, message.id);
}

// ----------------------------------------------------------- S11 test 12

#[test]
fn test12_whitespace_rejected_unless_attachment_present() {
    let rig = rig();
    let space = channel(&rig, "empty", ChannelVisibility::TeamVisible, &[]);
    let rejected = rig.domain.send_message(
        &rig.owner_ctx,
        space,
        SendMessage {
            body: RichText::from_plain("   "),
            ..Default::default()
        },
    );
    assert!(rejected.is_err());
    let file = rig
        .domain
        .upload_file(&rig.owner_ctx, "note.txt", None, "text/plain", b"hi")
        .unwrap();
    let accepted = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: RichText::from_plain("   "),
                attachments: vec![file.item_id],
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(accepted.attachments, vec![file.item_id]);
    // The Attachment Link completes at acceptance.
    let backlinks = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(file.item_id), 0)
        .unwrap();
    assert!(backlinks
        .iter()
        .any(|b| b.source_item.as_ref().map(|i| i.id) == Some(accepted.id)));
    let history = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    assert_eq!(history.messages.len(), 1);
}

// ----------------------------------------------------------- S11 test 13

#[test]
fn test13_private_channel_never_disclosed_to_non_participants() {
    let rig = rig();
    let (ada, _ada) = add_member(&rig, "ada@example.com", "Ada");
    let (_bob, bob_ctx) = add_member(&rig, "bob@example.com", "Bob");
    let _ = ada;
    let space = channel(&rig, "secret-plans", ChannelVisibility::Private, &[]);
    let message = send(&rig, &rig.owner_ctx, space, "the zebrafish protocol");
    // Directory: absent.
    let directory = rig.domain.channel_directory(&bob_ctx).unwrap();
    assert!(!directory.iter().any(|s| s.space_id == space));
    // Own space list: absent.
    let mine = rig.domain.list_my_spaces(&bob_ctx).unwrap();
    assert!(!mine.iter().any(|s| s.space_id == space));
    // Search by exact phrase: neither the Channel nor its
    // Messages appear.
    let response = rig
        .domain
        .search(
            &bob_ctx,
            &SearchQuery {
                text: "zebrafish".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(response.results.is_empty());
    let by_name = rig
        .domain
        .search(
            &bob_ctx,
            &SearchQuery {
                text: "secret-plans".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(by_name.results.is_empty());
    // A copied reference is not a capability.
    assert!(rig.domain.get_message_view(&bob_ctx, message.id).is_err());
    assert!(rig.domain.list_history(&bob_ctx, space, None).is_err());
    assert!(rig.domain.get_thread(&bob_ctx, message.id).is_err());
}

// ----------------------------------------------------------- S11 test 14

#[test]
fn test14_former_participant_can_neither_send_nor_read() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "former", ChannelVisibility::Private, &[ada.id]);
    send(&rig, &rig.owner_ctx, space, "while a member");
    rig.domain
        .remove_participant_from_space(&rig.owner_ctx, space, ada.id)
        .unwrap();
    assert!(rig
        .domain
        .send_message(
            &ada_ctx,
            space,
            SendMessage {
                body: RichText::from_plain("sneaking back"),
                ..Default::default()
            },
        )
        .is_err());
    assert!(rig.domain.list_history(&ada_ctx, space, None).is_err());
    // Nothing they attempted became visible.
    let history = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    assert_eq!(history.messages.len(), 1);
}

// ----------------------------------------------------------- S11 test 15

#[test]
fn test15_guest_sees_only_in_scope_spaces() {
    let rig = rig();
    let space = channel(&rig, "guest-room", ChannelVisibility::Private, &[]);
    let other = channel(&rig, "elsewhere", ChannelVisibility::TeamVisible, &[]);
    send(&rig, &rig.owner_ctx, space, "for the guest");
    send(&rig, &rig.owner_ctx, other, "not for the guest");
    let participation = rig
        .domain
        .create_guest_participation("space", space, rig.owner_ctx.user_id)
        .unwrap();
    rig.domain
        .add_guest_to_space(&rig.owner_ctx, space, participation.id)
        .unwrap();
    let spaces = rig.domain.list_guest_spaces(participation.id).unwrap();
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].space_id, space);
    let history = rig
        .domain
        .list_guest_history(participation.id, space, None)
        .unwrap();
    assert_eq!(history.messages.len(), 1);
    assert!(rig
        .domain
        .list_guest_history(participation.id, other, None)
        .is_err());
}

// ----------------------------------------------------------- S11 test 16

#[test]
fn test16_duplicate_send_retry_produces_one_message() {
    let rig = rig();
    let space = channel(&rig, "retry", ChannelVisibility::TeamVisible, &[]);
    let spec = SendMessage {
        body: RichText::from_plain("sent once"),
        composition_id: Some("composition-1".to_string()),
        ..Default::default()
    };
    let first = rig
        .domain
        .send_message(&rig.owner_ctx, space, spec.clone())
        .unwrap();
    let second = rig
        .domain
        .send_message(&rig.owner_ctx, space, spec)
        .unwrap();
    assert_eq!(first.id, second.id);
    let history = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    assert_eq!(history.messages.len(), 1);
}

// ----------------------------------------------------------- S11 test 18

#[test]
fn test18_rejected_message_leaves_nothing_visible() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "atomic", ChannelVisibility::TeamVisible, &[ada.id]);
    // A missing attachment target rejects the send whole.
    let missing = Id::from_counter(999_999);
    let rejected = rig.domain.send_message(
        &rig.owner_ctx,
        space,
        SendMessage {
            body: body_with_mentions("with attachment", &[(ada.id, "Ada")], &[]),
            attachments: vec![missing],
            ..Default::default()
        },
    );
    assert!(rejected.is_err());
    // A mention of a missing Item also rejects whole.
    let rejected = rig.domain.send_message(
        &rig.owner_ctx,
        space,
        SendMessage {
            body: body_with_mentions("bad mention", &[], &[(missing, "Ghost")]),
            ..Default::default()
        },
    );
    assert!(rejected.is_err());
    // Nothing is visible, no Entry was raised, no Link exists.
    let history = rig.domain.list_history(&ada_ctx, space, None).unwrap();
    assert!(history.messages.is_empty());
    assert!(all_live_reasons(&rig, &ada_ctx).is_empty());
    // A reply naming a root in another space is rejected too.
    let other = channel(&rig, "other", ChannelVisibility::TeamVisible, &[ada.id]);
    let root = send(&rig, &rig.owner_ctx, other, "root elsewhere");
    assert!(rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: RichText::from_plain("cross-space reply"),
                thread_root: Some(root.id),
                ..Default::default()
            },
        )
        .is_err());
    let history = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    assert!(history.messages.is_empty());
}

// ----------------------------------------------------------- S11 test 19

#[test]
fn test19_concurrent_sends_converge_to_one_total_order() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "order", ChannelVisibility::TeamVisible, &[ada.id]);
    for i in 0..10 {
        send(&rig, &rig.owner_ctx, space, &format!("owner {i}"));
        send(&rig, &ada_ctx, space, &format!("ada {i}"));
    }
    let owner_view = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    let ada_view = rig.domain.list_history(&ada_ctx, space, None).unwrap();
    let owner_order: Vec<Id> = owner_view.messages.iter().map(|v| v.message.id).collect();
    let ada_order: Vec<Id> = ada_view.messages.iter().map(|v| v.message.id).collect();
    assert_eq!(owner_order, ada_order);
    assert_eq!(owner_order.len(), 20);
    let positions: Vec<u64> = owner_view
        .messages
        .iter()
        .map(|v| v.message.position)
        .collect();
    let mut sorted = positions.clone();
    sorted.sort_unstable();
    assert_eq!(positions, sorted);
    assert_eq!(sorted.first(), Some(&1));
    assert_eq!(sorted.last(), Some(&20));
}

// ----------------------------------------------------------- S11 test 20

#[test]
fn test20_removal_concurrent_with_send_acceptance_order_decides() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "race", ChannelVisibility::Private, &[ada.id]);
    // Accepted before removal: her last Message stands.
    let last = send(&rig, &ada_ctx, space, "accepted before removal");
    rig.domain
        .remove_participant_from_space(&rig.owner_ctx, space, ada.id)
        .unwrap();
    // Submitted after removal: rejected.
    assert!(rig
        .domain
        .send_message(
            &ada_ctx,
            space,
            SendMessage {
                body: RichText::from_plain("after removal"),
                ..Default::default()
            },
        )
        .is_err());
    let history = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    assert_eq!(history.messages.len(), 1);
    assert_eq!(history.messages[0].message.id, last.id);
    assert_eq!(history.messages[0].message.author_id, ada.id);
}

// ----------------------------------------------------------- S11 test 21

#[test]
fn test21_mark_read_race_with_mentioning_message() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "readrace", ChannelVisibility::TeamVisible, &[ada.id]);
    let first = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: body_with_mentions("first mention", &[(ada.id, "Ada")], &[]),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(inbox_reasons(&rig, &ada_ctx, first.id).contains(&InboxReason::Mention));
    // Mark-read accepted after the Message covers its position:
    // the Entry resolves.
    rig.domain.mark_space_read(&ada_ctx, space).unwrap();
    assert!(inbox_reasons(&rig, &ada_ctx, first.id).is_empty());
    // A mentioning Message accepted after the mark-read survives.
    let second = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: body_with_mentions("second mention", &[(ada.id, "Ada")], &[]),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(inbox_reasons(&rig, &ada_ctx, second.id).contains(&InboxReason::Mention));
    assert_eq!(rig.domain.unread_count(&ada_ctx, space).unwrap(), 1);
}

// ----------------------------------------------------------- S11 test 22

#[test]
fn test22_focus_discipline_busy_channel_creates_no_entries() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let (bob, _bob_ctx) = add_member(&rig, "bob@example.com", "Bob");
    let space = channel(
        &rig,
        "busy",
        ChannelVisibility::TeamVisible,
        &[ada.id, bob.id],
    );
    for i in 0..40 {
        send(&rig, &rig.owner_ctx, space, &format!("traffic {i}"));
    }
    // Forty Messages, none mentioning Ada and none in her
    // Threads: no Inbox Entries for her.
    assert!(all_live_reasons(&rig, &ada_ctx).is_empty());
    // The unread presentation still counts the traffic.
    assert_eq!(rig.domain.unread_count(&ada_ctx, space).unwrap(), 40);
}

// ----------------------------------------------------------- S11 test 23

#[test]
fn test23_cross_surface_mention_links_task_and_file() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "cross", ChannelVisibility::TeamVisible, &[ada.id]);
    let task = rig
        .domain
        .create_task(
            &rig.owner_ctx,
            intendant_core_domain::tasks::CreateTask {
                title: "Mentioned task".to_string(),
                team_context: true,
                ..Default::default()
            },
        )
        .unwrap();
    let file = rig
        .domain
        .upload_file(&rig.owner_ctx, "spec.txt", None, "text/plain", b"data")
        .unwrap();
    let message = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: body_with_mentions(
                    "cross surface",
                    &[],
                    &[(task.id, "Mentioned task"), (file.item_id, "spec.txt")],
                ),
                ..Default::default()
            },
        )
        .unwrap();
    for target in [task.id, file.item_id] {
        let backlinks = rig
            .domain
            .backlinks(&rig.owner_ctx, Endpoint::Item(target), 0)
            .unwrap();
        assert!(backlinks
            .iter()
            .any(|b| b.source_item.as_ref().map(|i| i.id) == Some(message.id)));
        // Openable by Channel members under Channel Sharing.
        let item = rig.domain.item_by_id(target).unwrap().unwrap();
        assert!(rig
            .domain
            .access_level_for(ada.id, &item)
            .unwrap()
            .is_some());
    }
    let _ = ada_ctx;
}

// ----------------------------------------------------------- S11 test 25

#[test]
fn test25_agent_attribution_is_preserved() {
    let rig = rig();
    let space = channel(&rig, "agents", ChannelVisibility::TeamVisible, &[]);
    let agent = Id::from_counter(4242);
    rig.domain
        .add_agent_to_space(&rig.owner_ctx, space, agent)
        .unwrap();
    let message = rig
        .domain
        .send_agent_message(
            rig.ws.id,
            agent,
            space,
            SendMessage {
                body: RichText::from_plain("agent summary"),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(message.author_id, agent);
    assert_eq!(message.author_kind, ActorKind::Agent);
    // A Task created from it carries the Message as its Origin.
    let task = rig
        .domain
        .create_task_from_message(&rig.owner_ctx, message.id, "From agent summary")
        .unwrap();
    assert_eq!(task.origin.and_then(|o| o.target_item_id), Some(message.id));
    // An Agent Conversation is a Direct Message space with the
    // Agent, unique per pair.
    let convo = rig
        .domain
        .open_agent_conversation(&rig.owner_ctx, agent)
        .unwrap();
    assert_eq!(
        convo.kind,
        intendant_core_domain::messaging::MsgSpaceKind::AgentConversation
    );
    let again = rig
        .domain
        .open_agent_conversation(&rig.owner_ctx, agent)
        .unwrap();
    assert_eq!(again.space_id, convo.space_id);
}

// ----------------------------------------------------------- S11 test 26

#[test]
fn test26_added_participant_reads_full_history_removed_reads_none() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "history", ChannelVisibility::Private, &[]);
    for day in 1..=9 {
        rig.clock.advance(86_400_000);
        send(&rig, &rig.owner_ctx, space, &format!("day {day}"));
    }
    // Added on day ten: days one to nine are readable in full.
    rig.clock.advance(86_400_000);
    rig.domain
        .add_member_to_space(&rig.owner_ctx, space, ada.id)
        .unwrap();
    let history = rig.domain.list_history(&ada_ctx, space, None).unwrap();
    assert_eq!(history.messages.len(), 9);
    // Removed on day eleven: reads nothing from then on.
    rig.clock.advance(86_400_000);
    rig.domain
        .remove_participant_from_space(&rig.owner_ctx, space, ada.id)
        .unwrap();
    assert!(rig.domain.list_history(&ada_ctx, space, None).is_err());
}

// ------------------------------------------------- edit / delete (choice 64)

#[test]
fn edit_and_delete_follow_the_conditional_states() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let space = channel(&rig, "editing", ChannelVisibility::TeamVisible, &[ada.id]);
    let doc = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            "Linked doc",
            intendant_core_domain::documents::Placement::Root,
            RichText::from_plain("body"),
        )
        .unwrap();
    let message = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: body_with_mentions("original", &[], &[(doc.id, "Linked doc")]),
                ..Default::default()
            },
        )
        .unwrap();
    let child = reply(&rig, &ada_ctx, space, message.id, "a reply");
    rig.domain
        .toggle_reaction(&ada_ctx, message.id, "🎉")
        .unwrap();
    // Only the author may edit.
    assert!(rig
        .domain
        .edit_message(&ada_ctx, message.id, RichText::from_plain("hijack"))
        .is_err());
    let edited = rig
        .domain
        .edit_message(&rig.owner_ctx, message.id, RichText::from_plain("revised"))
        .unwrap();
    assert!(edited.edited_at.is_some());
    assert_eq!(edited.visible_text(), "revised");
    // Prior content is the author's alone.
    let priors = rig
        .domain
        .message_prior_bodies(&rig.owner_ctx, message.id)
        .unwrap();
    assert_eq!(priors.len(), 1);
    assert!(priors[0].plain_text().contains("original"));
    assert!(rig
        .domain
        .message_prior_bodies(&ada_ctx, message.id)
        .is_err());
    // Deletion: a marker preserving Thread structure and
    // Reactions; Links sourced by the Message end.
    let deleted = rig
        .domain
        .delete_message(&rig.owner_ctx, message.id)
        .unwrap();
    assert!(deleted.deleted);
    assert_eq!(deleted.visible_text(), "");
    let thread = rig.domain.get_thread(&rig.owner_ctx, message.id).unwrap();
    assert_eq!(thread.replies.len(), 1);
    assert_eq!(thread.replies[0].id, child.id);
    let summaries = rig
        .domain
        .reaction_summaries(&rig.owner_ctx, message.id)
        .unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].count, 1);
    let backlinks = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(doc.id), 0)
        .unwrap();
    assert!(!backlinks
        .iter()
        .any(|b| b.source_item.as_ref().map(|i| i.id) == Some(message.id)));
    // The deleted Message leaves the search index.
    let response = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "revised".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(!response.results.iter().any(|r| r.item.id == message.id));
}

// ------------------------------------------------------------- read state

#[test]
fn read_state_positions_mark_unread_and_no_receipts() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let dm = rig
        .domain
        .open_direct_message(&rig.owner_ctx, ada.id)
        .unwrap();
    let first = send(&rig, &rig.owner_ctx, dm.space_id, "one");
    let _second = send(&rig, &rig.owner_ctx, dm.space_id, "two");
    assert_eq!(rig.domain.unread_count(&ada_ctx, dm.space_id).unwrap(), 2);
    // The author's own viewed-at is not visible to Ada: her
    // record carries only her own state.
    let mine = rig.domain.my_participation(&ada_ctx, dm.space_id).unwrap();
    assert_eq!(mine.viewed_at, None);
    assert_eq!(mine.read_position, 0);
    let position = rig.domain.mark_space_read(&ada_ctx, dm.space_id).unwrap();
    assert_eq!(position, 2);
    assert_eq!(rig.domain.unread_count(&ada_ctx, dm.space_id).unwrap(), 0);
    // Mark-read resolved the covered Conversation Activity.
    assert!(inbox_reasons(&rig, &ada_ctx, first.id).is_empty());
    let mine = rig.domain.my_participation(&ada_ctx, dm.space_id).unwrap();
    assert!(mine.viewed_at.is_some());
    // Mark-unread exists: at a Message, the position moves to
    // just before it.
    let position = rig
        .domain
        .mark_space_unread(&ada_ctx, dm.space_id, Some(first.id))
        .unwrap();
    assert_eq!(position, 0);
    assert_eq!(rig.domain.unread_count(&ada_ctx, dm.space_id).unwrap(), 2);
    // Thread replies count toward the space's unread state.
    rig.domain.mark_space_read(&ada_ctx, dm.space_id).unwrap();
    reply(&rig, &rig.owner_ctx, dm.space_id, first.id, "thread reply");
    assert_eq!(rig.domain.unread_count(&ada_ctx, dm.space_id).unwrap(), 1);
}

// -------------------------------------------------- notification preference

#[test]
fn notification_preference_has_exactly_four_levels() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let dm = rig
        .domain
        .open_direct_message(&rig.owner_ctx, ada.id)
        .unwrap();
    // Mentions only: DM activity raises nothing, a mention does.
    rig.domain
        .set_notification_preference(
            &ada_ctx,
            dm.space_id,
            NotificationPreference::MentionsOnly,
            None,
        )
        .unwrap();
    let plain = send(&rig, &rig.owner_ctx, dm.space_id, "plain dm");
    assert!(inbox_reasons(&rig, &ada_ctx, plain.id).is_empty());
    let mentioned = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            dm.space_id,
            SendMessage {
                body: body_with_mentions("ping", &[(ada.id, "Ada")], &[]),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(inbox_reasons(&rig, &ada_ctx, mentioned.id).contains(&InboxReason::Mention));
    // Muted: activity suppressed, direct Mentions never are.
    rig.domain
        .set_notification_preference(&ada_ctx, dm.space_id, NotificationPreference::Muted, None)
        .unwrap();
    let plain2 = send(&rig, &rig.owner_ctx, dm.space_id, "muted dm");
    assert!(inbox_reasons(&rig, &ada_ctx, plain2.id).is_empty());
    let mentioned2 = rig
        .domain
        .send_message(
            &rig.owner_ctx,
            dm.space_id,
            SendMessage {
                body: body_with_mentions("ping again", &[(ada.id, "Ada")], &[]),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(inbox_reasons(&rig, &ada_ctx, mentioned2.id).contains(&InboxReason::Mention));
    // Snoozed needs a future wake time; while snoozed the Entry
    // still lands in the Inbox.
    assert!(rig
        .domain
        .set_notification_preference(
            &ada_ctx,
            dm.space_id,
            NotificationPreference::Snoozed,
            Some(T0 - 1),
        )
        .is_err());
    rig.domain
        .set_notification_preference(
            &ada_ctx,
            dm.space_id,
            NotificationPreference::Snoozed,
            Some(T0 + 3_600_000),
        )
        .unwrap();
    let during = send(&rig, &rig.owner_ctx, dm.space_id, "during snooze");
    assert!(inbox_reasons(&rig, &ada_ctx, during.id).contains(&InboxReason::ConversationActivity));
    // Back to All activity (the default level).
    let participant = rig
        .domain
        .set_notification_preference(
            &ada_ctx,
            dm.space_id,
            NotificationPreference::AllActivity,
            None,
        )
        .unwrap();
    assert_eq!(participant.preference, NotificationPreference::AllActivity);
}

// --------------------------------------------------------------- lifecycle

#[test]
fn archival_closes_a_space_to_new_messages_but_keeps_it_readable() {
    let rig = rig();
    let space = channel(&rig, "archive-me", ChannelVisibility::TeamVisible, &[]);
    send(&rig, &rig.owner_ctx, space, "before archive");
    rig.domain.archive_space(&rig.owner_ctx, space).unwrap();
    assert!(rig
        .domain
        .send_message(
            &rig.owner_ctx,
            space,
            SendMessage {
                body: RichText::from_plain("after archive"),
                ..Default::default()
            },
        )
        .is_err());
    let history = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    assert_eq!(history.messages.len(), 1);
    rig.domain.unarchive_space(&rig.owner_ctx, space).unwrap();
    send(&rig, &rig.owner_ctx, space, "after unarchive");
    let history = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    assert_eq!(history.messages.len(), 2);
}

#[test]
fn channel_creation_collects_name_picture_visibility_participants() {
    let rig = rig();
    let (ada, _ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let created = rig
        .domain
        .create_channel(
            &rig.owner_ctx,
            "pictured",
            ChannelVisibility::Private,
            Some("file:picture-1".to_string()),
            &[ada.id],
        )
        .unwrap();
    assert_eq!(created.name, "pictured");
    assert_eq!(created.picture.as_deref(), Some("file:picture-1"));
    assert_eq!(created.visibility, Some(ChannelVisibility::Private));
    // Duplicate names are permitted; identifiers distinguish.
    let dupe = rig
        .domain
        .create_channel(
            &rig.owner_ctx,
            "pictured",
            ChannelVisibility::Private,
            None,
            &[],
        )
        .unwrap();
    assert_ne!(dupe.space_id, created.space_id);
    // Empty and over-long names are refused.
    assert!(rig
        .domain
        .create_channel(&rig.owner_ctx, "  ", ChannelVisibility::Private, None, &[])
        .is_err());
    assert!(rig
        .domain
        .create_channel(
            &rig.owner_ctx,
            &"n".repeat(101),
            ChannelVisibility::Private,
            None,
            &[],
        )
        .is_err());
    // Renaming follows the current-label rule.
    let renamed = rig
        .domain
        .rename_channel(&rig.owner_ctx, created.space_id, "renamed")
        .unwrap();
    assert_eq!(renamed.name, "renamed");
}

#[test]
fn group_conversation_and_direct_extension() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let (bob, _bob_ctx) = add_member(&rig, "bob@example.com", "Bob");
    // A group needs at least two other participants.
    assert!(rig
        .domain
        .create_group_conversation(&rig.owner_ctx, None, &[ada.id])
        .is_err());
    let group = rig
        .domain
        .create_group_conversation(&rig.owner_ctx, Some("trio"), &[ada.id, bob.id])
        .unwrap();
    assert_eq!(
        group.kind,
        intendant_core_domain::messaging::MsgSpaceKind::GroupConversation
    );
    let message = send(&rig, &ada_ctx, group.space_id, "group hello");
    // Group activity raises Conversation Activity Entries.
    assert!(inbox_reasons(&rig, &rig.owner_ctx, message.id)
        .contains(&InboxReason::ConversationActivity));
    // A Direct Message's set is fixed; extending it creates a
    // Group Conversation as a new space.
    let dm = rig
        .domain
        .open_direct_message(&rig.owner_ctx, ada.id)
        .unwrap();
    assert!(rig
        .domain
        .add_member_to_space(&rig.owner_ctx, dm.space_id, bob.id)
        .is_err());
    let extended = rig
        .domain
        .extend_direct_message(&rig.owner_ctx, dm.space_id, bob.id)
        .unwrap();
    assert_ne!(extended.space_id, dm.space_id);
    assert_eq!(
        extended.kind,
        intendant_core_domain::messaging::MsgSpaceKind::GroupConversation
    );
}

#[test]
fn thread_participation_raises_conversation_activity_in_channels() {
    let rig = rig();
    let (ada, ada_ctx) = add_member(&rig, "ada@example.com", "Ada");
    let (bob, bob_ctx) = add_member(&rig, "bob@example.com", "Bob");
    let space = channel(
        &rig,
        "threadfeed",
        ChannelVisibility::TeamVisible,
        &[ada.id, bob.id],
    );
    let root = send(&rig, &ada_ctx, space, "ada's root");
    // Bob is not a Thread participant: no Entry for him.
    let reply1 = reply(&rig, &rig.owner_ctx, space, root.id, "owner replies");
    assert!(inbox_reasons(&rig, &ada_ctx, reply1.id).contains(&InboxReason::ConversationActivity));
    assert!(inbox_reasons(&rig, &bob_ctx, reply1.id).is_empty());
    // Once Bob replies, later Thread activity reaches him.
    reply(&rig, &bob_ctx, space, root.id, "bob joins the thread");
    let reply3 = reply(&rig, &rig.owner_ctx, space, root.id, "owner again");
    assert!(inbox_reasons(&rig, &bob_ctx, reply3.id).contains(&InboxReason::ConversationActivity));
}

// ------------------------------------------------------------------ limits

#[test]
fn limits_message_length_history_pages_thread_size_and_participants() {
    let rig = rig();
    let space = channel(&rig, "limits", ChannelVisibility::TeamVisible, &[]);
    // A Message of at least 1,000,000 characters is accepted
    // without truncation.
    let big = "x".repeat(1_000_000);
    let message = send(&rig, &rig.owner_ctx, space, &big);
    assert_eq!(message.visible_text().chars().count(), 1_000_000);
    // History pages at twenty-five Messages per batch.
    for i in 0..29 {
        send(&rig, &rig.owner_ctx, space, &format!("page filler {i}"));
    }
    let first_page = rig
        .domain
        .list_history(&rig.owner_ctx, space, None)
        .unwrap();
    assert_eq!(first_page.messages.len(), 25);
    let cursor = first_page.next_cursor.expect("older batch exists");
    let second_page = rig
        .domain
        .list_history(&rig.owner_ctx, space, Some(cursor))
        .unwrap();
    assert_eq!(second_page.messages.len(), 5);
    assert!(second_page.next_cursor.is_none());
    // A Thread read returns all replies, tested at forty.
    let root = send(&rig, &rig.owner_ctx, space, "thread root");
    for i in 0..40 {
        reply(&rig, &rig.owner_ctx, space, root.id, &format!("r{i}"));
    }
    let thread = rig.domain.get_thread(&rig.owner_ctx, root.id).unwrap();
    assert_eq!(thread.replies.len(), 40);
    let view = rig
        .domain
        .get_message_view(&rig.owner_ctx, root.id)
        .unwrap();
    assert_eq!(view.inline_replies.len(), 3);
    assert_eq!(view.collapsed_count, 37);
}

#[test]
fn limits_at_least_105_participants_per_channel() {
    let rig = rig();
    let mut ids = Vec::new();
    let mut last_ctx = None;
    for i in 0..105 {
        if i > 0 && i % 25 == 0 {
            // Step into a fresh invitation rate bucket.
            rig.clock.advance(3_700_000);
        }
        let (user, ctx) = add_member(
            &rig,
            &format!("member{i}@example.com"),
            &format!("Member {i}"),
        );
        ids.push(user.id);
        last_ctx = Some(ctx);
    }
    let last_ctx = last_ctx.unwrap();
    let space = rig
        .domain
        .create_channel(
            &rig.owner_ctx,
            "crowded",
            ChannelVisibility::Private,
            None,
            &ids,
        )
        .unwrap();
    let message = send(&rig, &rig.owner_ctx, space.space_id, "to everyone");
    assert_eq!(message.position, 1);
    // A participant at the far end of the list can read it.
    let _ = ids;
    let history = rig
        .domain
        .list_history(&last_ctx, space.space_id, None)
        .unwrap();
    assert_eq!(history.messages.len(), 1);
}

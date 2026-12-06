//! WP26 — Notifications in full (S27, with the observation
//! amendments governing over the pass text where they
//! conflict).
//!
//! Exactly three channels: in-application, email, and push.
//! The class catalogue is the observed forty. Preferences are
//! held as a disable list, empty by default; individual Items
//! can be muted, set to mentions-only, or snoozed. There is no
//! coalescing (bursts produce one record per event), no quiet
//! hours (the per-Item controls stand instead), and the digest
//! is a single on/off toggle.
//!
//! The Inbox is the record; a notification is a pointer. A
//! notification never creates, changes, or resolves an Inbox
//! Entry. Worthiness is decided once, at the event; access is
//! checked again at send time, per recipient, and a failed
//! re-check suppresses the delivery with the reason recorded —
//! so "why didn't I hear about this" is always answerable from
//! the Member's own history.
//!
//! No live email or push provider exists in this build and
//! none is claimed: delivery outcomes at those channels are
//! recorded from provider feedback operations, the same
//! contract honesty as the sync ports.

use crate::{ActorContext, Domain, DomainError, DomainResult, Id, Role};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotifFamily {
    Direct,
    Watch,
    System,
}

#[derive(Debug, Clone, Copy)]
pub struct ClassDef {
    pub id: &'static str,
    pub label: &'static str,
    pub family: NotifFamily,
    /// Why this class cannot be disabled, where it is
    /// mandatory. Mandatory classes are labelled as such.
    pub mandatory: Option<&'static str>,
}

/// The forty-class catalogue. The count and the families are
/// the observation's; the enumeration beyond the classes the
/// observation itself named is this build's, recorded in the
/// ledger. Classes without a producer in this build are
/// catalogued honestly and simply never fire.
pub const NOTIFICATION_CLASSES: &[ClassDef] = &[
    ClassDef {
        id: "channel_mention",
        label: "Mentioned in a channel",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "document_mention",
        label: "Mentioned in a document",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "document_comment_mention",
        label: "Mentioned in a document comment",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "task_assignment",
        label: "Assigned a task",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "channel_message",
        label: "Channel message",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "channel_message_reply",
        label: "Reply to your channel message",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "channel_message_reaction",
        label: "Reaction to your channel message",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "channel_invite",
        label: "Invited to a channel",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "document_comment",
        label: "Comment on your document",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "document_comment_reply",
        label: "Reply to your document comment",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "project_discussion",
        label: "Project discussion",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "crm_discussion",
        label: "CRM discussion",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "external_chat_message",
        label: "External chat message",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "new_email",
        label: "New email",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "call_started",
        label: "Call started",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "ai_response",
        label: "AI response",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "agent_session_mention",
        label: "Mentioned by an agent session",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "access_requested",
        label: "Access requested",
        family: NotifFamily::System,
        mandatory: None,
    },
    ClassDef {
        id: "access_granted",
        label: "Access granted to you",
        family: NotifFamily::System,
        mandatory: None,
    },
    ClassDef {
        id: "team_invite",
        label: "Team invitation",
        family: NotifFamily::System,
        mandatory: None,
    },
    ClassDef {
        id: "inbox_reauthentication",
        label: "Inbox needs reauthentication",
        family: NotifFamily::System,
        mandatory: Some("connection failures affecting your own accounts always notify"),
    },
    ClassDef {
        id: "crm_email_sharing_changed",
        label: "CRM email sharing changed",
        family: NotifFamily::System,
        mandatory: None,
    },
    ClassDef {
        id: "calendar_event_reminder",
        label: "Calendar event reminder",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "calendar_join_request",
        label: "Calendar join request",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "code_review_requested",
        label: "Code review requested",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "code_review_submitted",
        label: "Code review submitted",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "agent_session_settled",
        label: "Agent session settled",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "agent_session_waiting",
        label: "Agent session waiting for your input",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "routine_run_finished",
        label: "Routine run finished",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "routine_run_failed",
        label: "Routine run failed",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "agent_signin_expiry",
        label: "Agent sign-in expiring",
        family: NotifFamily::System,
        mandatory: Some("security events always notify"),
    },
    ClassDef {
        id: "computer_setup",
        label: "Computer set up",
        family: NotifFamily::System,
        mandatory: None,
    },
    ClassDef {
        id: "ping",
        label: "Ping",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "runtime_access_removed",
        label: "Runtime access removed",
        family: NotifFamily::System,
        mandatory: Some("security events always notify"),
    },
    ClassDef {
        id: "memory_dispute",
        label: "Team memory correction disputed",
        family: NotifFamily::Direct,
        mandatory: None,
    },
    ClassDef {
        id: "task_reminder",
        label: "Task reminder",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "task_discussion",
        label: "Task discussion",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "skill_updated",
        label: "A skill you use was updated",
        family: NotifFamily::Watch,
        mandatory: None,
    },
    ClassDef {
        id: "machine_offline",
        label: "Machine went offline",
        family: NotifFamily::System,
        mandatory: None,
    },
    ClassDef {
        id: "mail_thread_assigned",
        label: "Mail thread assigned to you",
        family: NotifFamily::Direct,
        mandatory: None,
    },
];

pub fn class_def(id: &str) -> Option<&'static ClassDef> {
    NOTIFICATION_CLASSES.iter().find(|c| c.id == id)
}

const MENTION_CLASSES: &[&str] = &[
    "channel_mention",
    "document_mention",
    "document_comment_mention",
    "agent_session_mention",
];

/// Mail dated more than one week before it reaches the
/// Workspace does not notify (the amendment's one concrete
/// delivery rule).
pub const OLD_MAIL_MILLIS: i64 = 7 * 24 * 3_600_000;
/// The history read window: 50 per call, a window, not a cap.
pub const HISTORY_PAGE: usize = 50;
/// A device registration dies after this many consecutive
/// delivery failures (a build choice; the states and their
/// visibility are the pass's).
pub const DEVICE_DEATH_THRESHOLD: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    InApp,
    Email,
    Push,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotifState {
    Queued,
    Sent,
    Delivered,
    Failed,
    Suppressed,
    Held,
    Dropped,
}

/// One notification record: the pointer, the decision that
/// selected, held, or suppressed it, and its delivery state.
/// Suppressions are records too — the decision is the answer
/// to "why didn't I hear about this".
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationRecord {
    pub id: Id,
    pub workspace_id: Id,
    pub recipient_id: Id,
    pub class_id: String,
    pub channel: Channel,
    pub event_seq: u64,
    pub item_id: Option<Id>,
    pub space_id: Option<Id>,
    pub actor_id: Option<Id>,
    /// Minimal content by default: who acted, what kind of
    /// thing, and the thing's name — never the thing's body.
    pub title: String,
    pub body: String,
    pub state: NotifState,
    pub decision: String,
    pub created_at: i64,
    pub sent_at: Option<i64>,
    pub device_id: Option<Id>,
}

/// A Member's notification preferences: a disable list, empty
/// by default; a per-class email disable list (what an email
/// unsubscribe writes); the single digest toggle; and the
/// email suspension state bounces produce.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationPreferences {
    pub member_id: Id,
    pub workspace_id: Id,
    pub disabled_classes: Vec<String>,
    pub email_disabled_classes: Vec<String>,
    pub digest_enabled: bool,
    pub email_suspended: bool,
    pub email_bounces: u32,
}

/// A per-Item rule: muted, mentions-only, or snoozed until a
/// time. Keyed by Item id, and by space id for channel events
/// (a channel is muted as an Item).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationItemRule {
    pub member_id: Id,
    pub workspace_id: Id,
    pub item_id: Id,
    /// "muted" | "mentions_only".
    pub mode: Option<String>,
    pub snooze_until: Option<i64>,
}

/// A registered push device. The token is stored only as a
/// hash reference — never readable, never returned.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceRegistration {
    pub id: Id,
    pub member_id: Id,
    pub workspace_id: Id,
    pub label: String,
    pub token_ref: String,
    pub token_valid: bool,
    /// "Active" | "Failing" | "Dead".
    pub state: String,
    pub failures: u32,
    pub last_success_at: Option<i64>,
    pub created_at: i64,
}

/// One digest delivery: the bundle record. Digests never
/// touch Inbox Entries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DigestRecord {
    pub id: Id,
    pub member_id: Id,
    pub workspace_id: Id,
    pub notification_ids: Vec<Id>,
    pub created_at: i64,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassSettingView {
    pub id: String,
    pub label: String,
    pub family: String,
    pub mandatory: Option<String>,
    pub disabled: bool,
    pub email_disabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationSettingsView {
    pub classes: Vec<ClassSettingView>,
    pub digest_enabled: bool,
    pub email_suspended: bool,
    pub devices: Vec<DeviceRegistration>,
}

struct Intake {
    recipient: Id,
    class_id: &'static str,
    item_id: Option<Id>,
    space_id: Option<Id>,
    actor_id: Option<Id>,
    title: String,
    body: String,
}

impl<S: Store + BlobStore> Domain<S> {
    // -------------------------------------------------- helpers

    fn prefs(&self, workspace_id: Id, member_id: Id) -> DomainResult<NotificationPreferences> {
        let key = format!("{}:{}", workspace_id.to_hex(), member_id.to_hex());
        Ok(self
            .load(crate::coll::NOTIF_PREFS, &key)?
            .unwrap_or(NotificationPreferences {
                member_id,
                workspace_id,
                disabled_classes: Vec::new(),
                email_disabled_classes: Vec::new(),
                digest_enabled: false,
                email_suspended: false,
                email_bounces: 0,
            }))
    }

    fn save_prefs(&self, prefs: &NotificationPreferences) -> DomainResult<()> {
        let key = format!(
            "{}:{}",
            prefs.workspace_id.to_hex(),
            prefs.member_id.to_hex()
        );
        self.save(crate::coll::NOTIF_PREFS, &key, prefs)
    }

    fn item_rule(
        &self,
        workspace_id: Id,
        member_id: Id,
        key_id: Id,
    ) -> DomainResult<Option<NotificationItemRule>> {
        let all: Vec<NotificationItemRule> = self.scan(crate::coll::NOTIF_ITEM_RULES, "")?;
        Ok(all.into_iter().find(|r| {
            r.workspace_id == workspace_id && r.member_id == member_id && r.item_id == key_id
        }))
    }

    fn devices_for(
        &self,
        workspace_id: Id,
        member_id: Id,
    ) -> DomainResult<Vec<DeviceRegistration>> {
        let all: Vec<DeviceRegistration> = self.scan(crate::coll::NOTIF_DEVICES, "")?;
        Ok(all
            .into_iter()
            .filter(|d| d.workspace_id == workspace_id && d.member_id == member_id)
            .collect())
    }

    fn actor_name(&self, actor_id: Option<Id>) -> String {
        match actor_id {
            Some(id) => match self.user_by_id(id) {
                Ok(Some(user)) => user.display_name,
                _ => "An agent".to_string(),
            },
            None => "The system".to_string(),
        }
    }

    fn space_participants(&self, space_id: Id) -> DomainResult<Vec<Id>> {
        let all: Vec<crate::messaging::MsgParticipant> =
            self.scan(crate::coll::MSG_PARTICIPANTS, "")?;
        Ok(all
            .into_iter()
            .filter(|p| {
                p.space_id == space_id
                    && p.state == crate::ParticipantState::Active
                    && p.kind == crate::messaging::ActorKind::Member
            })
            .map(|p| p.actor_id)
            .collect())
    }

    // --------------------------------------------------- intake

    /// Record one intake: apply the Member's class preferences
    /// and per-Item rules, then write the per-channel records.
    /// One event yields at most one record per Member per
    /// channel — bursts are never coalesced, so N events yield
    /// N records.
    fn intake(&self, workspace_id: Id, event_seq: u64, intake: Intake) -> DomainResult<()> {
        // Agents never receive notifications: recipients are
        // Members with an active membership, nobody else.
        if self
            .active_membership(workspace_id, intake.recipient)?
            .is_none()
        {
            return Ok(());
        }
        let prefs = self.prefs(workspace_id, intake.recipient)?;
        let now = self.now();
        let make = |channel: Channel,
                    state: NotifState,
                    decision: String,
                    device_id: Option<Id>|
         -> DomainResult<()> {
            // Dedup: one record per (event, member, channel,
            // device) — a pump replay never duplicates.
            let existing: Vec<NotificationRecord> = self.scan(crate::coll::NOTIF_DELIVERIES, "")?;
            if existing.iter().any(|r| {
                r.event_seq == event_seq
                    && r.recipient_id == intake.recipient
                    && r.channel == channel
                    && r.device_id == device_id
                    && r.class_id == intake.class_id
            }) {
                return Ok(());
            }
            let record = NotificationRecord {
                id: self.new_id(),
                workspace_id,
                recipient_id: intake.recipient,
                class_id: intake.class_id.to_string(),
                channel,
                event_seq,
                item_id: intake.item_id,
                space_id: intake.space_id,
                actor_id: intake.actor_id,
                title: intake.title.clone(),
                body: intake.body.clone(),
                state,
                decision,
                created_at: now,
                sent_at: None,
                device_id,
            };
            self.save(crate::coll::NOTIF_DELIVERIES, &record.id.to_hex(), &record)?;
            Ok(())
        };
        // Class disabled by preference: one record, suppressed,
        // the decision on it. Mandatory classes cannot be in
        // the list (the settings surface refuses them), so a
        // mandatory class never lands here.
        if prefs.disabled_classes.iter().any(|c| c == intake.class_id) {
            make(
                Channel::InApp,
                NotifState::Suppressed,
                "class disabled by the member's preference".to_string(),
                None,
            )?;
            return Ok(());
        }
        // Per-Item rules: mute, mentions-only, snooze.
        let rule_key = intake.item_id.or(intake.space_id);
        if let Some(key) = rule_key {
            if let Some(rule) = self.item_rule(workspace_id, intake.recipient, key)? {
                if let Some(until) = rule.snooze_until {
                    if until > now {
                        make(
                            Channel::InApp,
                            NotifState::Held,
                            format!("item snoozed until {until}"),
                            None,
                        )?;
                        make(
                            Channel::Email,
                            NotifState::Held,
                            format!("item snoozed until {until}"),
                            None,
                        )?;
                        return Ok(());
                    }
                }
                match rule.mode.as_deref() {
                    Some("muted") => {
                        make(
                            Channel::InApp,
                            NotifState::Suppressed,
                            "item muted by the member".to_string(),
                            None,
                        )?;
                        return Ok(());
                    }
                    Some("mentions_only") if !MENTION_CLASSES.contains(&intake.class_id) => {
                        make(
                            Channel::InApp,
                            NotifState::Suppressed,
                            "item set to mentions only by the member".to_string(),
                            None,
                        )?;
                        return Ok(());
                    }
                    _ => {}
                }
            }
        }
        make(
            Channel::InApp,
            NotifState::Queued,
            "selected at the event".to_string(),
            None,
        )?;
        if prefs
            .email_disabled_classes
            .iter()
            .any(|c| c == intake.class_id)
        {
            make(
                Channel::Email,
                NotifState::Suppressed,
                "email unsubscribed for this class".to_string(),
                None,
            )?;
        } else if prefs.digest_enabled {
            make(
                Channel::Email,
                NotifState::Held,
                "held for the digest".to_string(),
                None,
            )?;
        } else {
            make(
                Channel::Email,
                NotifState::Queued,
                "selected at the event".to_string(),
                None,
            )?;
        }
        for device in self.devices_for(workspace_id, intake.recipient)? {
            if device.state == "Active" || device.state == "Failing" {
                make(
                    Channel::Push,
                    NotifState::Queued,
                    "selected at the event".to_string(),
                    Some(device.id),
                )?;
            }
        }
        Ok(())
    }

    /// Noise-disciplined mail intake: a Noise-classified thread
    /// never becomes a push or a single email. With the digest
    /// on, it may ride the digest; otherwise it produces no
    /// notification at all.
    fn intake_noise_mail(
        &self,
        workspace_id: Id,
        event_seq: u64,
        intake: Intake,
    ) -> DomainResult<()> {
        if self
            .active_membership(workspace_id, intake.recipient)?
            .is_none()
        {
            return Ok(());
        }
        let prefs = self.prefs(workspace_id, intake.recipient)?;
        if !prefs.digest_enabled {
            return Ok(());
        }
        let record = NotificationRecord {
            id: self.new_id(),
            workspace_id,
            recipient_id: intake.recipient,
            class_id: intake.class_id.to_string(),
            channel: Channel::Email,
            event_seq,
            item_id: intake.item_id,
            space_id: intake.space_id,
            actor_id: intake.actor_id,
            title: intake.title,
            body: intake.body,
            state: NotifState::Held,
            decision: "noise-classified: digest only".to_string(),
            created_at: self.now(),
            sent_at: None,
            device_id: None,
        };
        self.save(crate::coll::NOTIF_DELIVERIES, &record.id.to_hex(), &record)?;
        Ok(())
    }

    // ----------------------------------------------------- pump

    /// Consume the domain event log from this engine's cursor
    /// and turn events into notification records. Idempotent:
    /// the cursor only advances, and intake dedups per event.
    pub fn pump_notification_events(&self, workspace_id: Id) -> DomainResult<usize> {
        let _guard = self.write_guard();
        let cursor_key = format!("notif_cursor:{}", workspace_id.to_hex());
        let cursor: u64 = self.load("counters", &cursor_key)?.unwrap_or(0);
        let events = self.events_since(cursor)?;
        let mut max_seq = cursor;
        let mut processed = 0;
        for event in &events {
            if event.seq > max_seq {
                max_seq = event.seq;
            }
            if event.workspace_id != workspace_id {
                continue;
            }
            processed += 1;
            self.intake_event(workspace_id, event)?;
        }
        if max_seq > cursor {
            self.save("counters", &cursor_key, &max_seq)?;
        }
        Ok(processed)
    }

    fn data_id(event: &crate::DomainEvent, key: &str) -> Option<Id> {
        event
            .data
            .get(key)
            .and_then(|v| v.as_str())
            .and_then(Id::parse)
    }

    fn intake_event(&self, workspace_id: Id, event: &crate::DomainEvent) -> DomainResult<()> {
        let actor = event.actor_id;
        match event.kind.as_str() {
            "messaging.message_accepted" => {
                let Some(message_id) = Self::data_id(event, "message_id") else {
                    return Ok(());
                };
                let Some(message) = self.load::<crate::messaging::Message>(
                    crate::coll::MESSAGES,
                    &message_id.to_hex(),
                )?
                else {
                    return Ok(());
                };
                // Attribution, verified by the observation both
                // ways: activity on a bot-authored message
                // produces nothing for human seats.
                if message.author_kind == crate::messaging::ActorKind::Agent {
                    return Ok(());
                }
                let space_name = self
                    .load::<crate::messaging::MessagingSpace>(
                        crate::coll::MSG_SPACES,
                        &message.space_id.to_hex(),
                    )?
                    .map(|s| s.name)
                    .unwrap_or_default();
                if let Some(root_id) = message.thread_root {
                    // A reply notifies the root's author.
                    if let Some(root) = self.load::<crate::messaging::Message>(
                        crate::coll::MESSAGES,
                        &root_id.to_hex(),
                    )? {
                        if root.author_id != message.author_id {
                            self.intake(
                                workspace_id,
                                event.seq,
                                Intake {
                                    recipient: root.author_id,
                                    class_id: "channel_message_reply",
                                    item_id: None,
                                    space_id: Some(message.space_id),
                                    actor_id: actor,
                                    title: "Reply to your message".to_string(),
                                    body: format!(
                                        "{} replied in {}",
                                        self.actor_name(actor),
                                        space_name
                                    ),
                                },
                            )?;
                        }
                    }
                } else {
                    for participant in self.space_participants(message.space_id)? {
                        if participant == message.author_id {
                            continue;
                        }
                        self.intake(
                            workspace_id,
                            event.seq,
                            Intake {
                                recipient: participant,
                                class_id: "channel_message",
                                item_id: None,
                                space_id: Some(message.space_id),
                                actor_id: actor,
                                title: "New channel message".to_string(),
                                body: format!(
                                    "{} posted in {}",
                                    self.actor_name(actor),
                                    space_name
                                ),
                            },
                        )?;
                    }
                }
            }
            "messaging.mention" => {
                let (Some(message_id), Some(member_id)) = (
                    Self::data_id(event, "message_id"),
                    Self::data_id(event, "member_id"),
                ) else {
                    return Ok(());
                };
                let Some(message) = self.load::<crate::messaging::Message>(
                    crate::coll::MESSAGES,
                    &message_id.to_hex(),
                )?
                else {
                    return Ok(());
                };
                // The mention REPLACES the plain message
                // notification for the mentioned seat — it never
                // duplicates it.
                let records: Vec<NotificationRecord> =
                    self.scan(crate::coll::NOTIF_DELIVERIES, "")?;
                let mut replaced = false;
                for mut record in records.into_iter().filter(|r| {
                    r.recipient_id == member_id
                        && r.space_id == Some(message.space_id)
                        && r.class_id == "channel_message"
                        && matches!(r.state, NotifState::Queued | NotifState::Held)
                }) {
                    record.class_id = "channel_mention".to_string();
                    record.title = "You were mentioned".to_string();
                    record.decision = "mention replaces the plain message notification".to_string();
                    self.save(crate::coll::NOTIF_DELIVERIES, &record.id.to_hex(), &record)?;
                    replaced = true;
                }
                if !replaced {
                    self.intake(
                        workspace_id,
                        event.seq,
                        Intake {
                            recipient: member_id,
                            class_id: "channel_mention",
                            item_id: None,
                            space_id: Some(message.space_id),
                            actor_id: actor,
                            title: "You were mentioned".to_string(),
                            body: format!("{} mentioned you", self.actor_name(actor)),
                        },
                    )?;
                }
            }
            "messaging.reaction_added" => {
                let Some(message_id) = Self::data_id(event, "message_id") else {
                    return Ok(());
                };
                let Some(message) = self.load::<crate::messaging::Message>(
                    crate::coll::MESSAGES,
                    &message_id.to_hex(),
                )?
                else {
                    return Ok(());
                };
                if message.author_kind == crate::messaging::ActorKind::Agent {
                    return Ok(());
                }
                if Some(message.author_id) != actor {
                    self.intake(
                        workspace_id,
                        event.seq,
                        Intake {
                            recipient: message.author_id,
                            class_id: "channel_message_reaction",
                            item_id: None,
                            space_id: Some(message.space_id),
                            actor_id: actor,
                            title: "Reaction to your message".to_string(),
                            body: format!("{} reacted to your message", self.actor_name(actor)),
                        },
                    )?;
                }
            }
            "messaging.participant_joined" => {
                // Only an add by another Member is an invite; a
                // self-join carries no user_id and notifies no
                // one.
                if let Some(user_id) = Self::data_id(event, "user_id") {
                    if Some(user_id) != actor {
                        self.intake(
                            workspace_id,
                            event.seq,
                            Intake {
                                recipient: user_id,
                                class_id: "channel_invite",
                                item_id: None,
                                space_id: Self::data_id(event, "space_id"),
                                actor_id: actor,
                                title: "Channel invitation".to_string(),
                                body: format!("{} added you to a channel", self.actor_name(actor)),
                            },
                        )?;
                    }
                }
            }
            "document.comment_created" => {
                let Some(document_id) = Self::data_id(event, "document_id") else {
                    return Ok(());
                };
                if let Some(doc) = self.load::<crate::documents::DocumentRecord>(
                    crate::coll::DOCUMENTS,
                    &document_id.to_hex(),
                )? {
                    if Some(doc.owner_id) != actor {
                        self.intake(
                            workspace_id,
                            event.seq,
                            Intake {
                                recipient: doc.owner_id,
                                class_id: "document_comment",
                                item_id: Some(document_id),
                                space_id: None,
                                actor_id: actor,
                                title: "Comment on your document".to_string(),
                                body: format!(
                                    "{} commented on '{}'",
                                    self.actor_name(actor),
                                    doc.name
                                ),
                            },
                        )?;
                    }
                }
            }
            "document.comment_reply" => {
                let (Some(document_id), Some(parent_author)) = (
                    Self::data_id(event, "document_id"),
                    Self::data_id(event, "parent_author_id"),
                ) else {
                    return Ok(());
                };
                if Some(parent_author) != actor {
                    self.intake(
                        workspace_id,
                        event.seq,
                        Intake {
                            recipient: parent_author,
                            class_id: "document_comment_reply",
                            item_id: Some(document_id),
                            space_id: None,
                            actor_id: actor,
                            title: "Reply to your comment".to_string(),
                            body: format!("{} replied to your comment", self.actor_name(actor)),
                        },
                    )?;
                }
            }
            "mention.created" => {
                let target = event
                    .data
                    .get("target")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let Some(member_hex) = target.strip_prefix("member:") else {
                    return Ok(());
                };
                let Some(member_id) = Id::parse(member_hex) else {
                    return Ok(());
                };
                let Some(source_item_id) = Self::data_id(event, "source_item_id") else {
                    return Ok(());
                };
                let Some(item) = self.item_by_id(source_item_id)? else {
                    return Ok(());
                };
                if item.item_type != "Document" {
                    return Ok(());
                }
                let context = event
                    .data
                    .get("context")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let class_id = if context == "Comment" {
                    "document_comment_mention"
                } else {
                    "document_mention"
                };
                self.intake(
                    workspace_id,
                    event.seq,
                    Intake {
                        recipient: member_id,
                        class_id,
                        item_id: Some(source_item_id),
                        space_id: None,
                        actor_id: actor,
                        title: "You were mentioned".to_string(),
                        body: format!(
                            "{} mentioned you in '{}'",
                            self.actor_name(actor),
                            item.title
                        ),
                    },
                )?;
            }
            "mail.received" => {
                let Some(thread_id) = Self::data_id(event, "thread_id") else {
                    return Ok(());
                };
                let Some(thread) = self.mail_thread(thread_id)? else {
                    return Ok(());
                };
                let messages = self.thread_messages(thread_id)?;
                let newest_inbound = messages
                    .iter()
                    .filter(|m| m.direction == crate::mail::MessageDirection::Inbound)
                    .map(|m| m.sent_at)
                    .max();
                if let Some(sent_at) = newest_inbound {
                    if event.at - sent_at > OLD_MAIL_MILLIS {
                        // Dated more than a week before it
                        // reached the Workspace: no notification.
                        return Ok(());
                    }
                }
                let recipients: Vec<Id> =
                    match self.shared_inbox_for_connection(thread.connection_id)? {
                        Some(inbox) => inbox.handler_user_ids.clone(),
                        None => match self.provider_connection(thread.connection_id)? {
                            Some(connection) => connection.owner_user_id.into_iter().collect(),
                            None => Vec::new(),
                        },
                    };
                for recipient in recipients {
                    // The member's own classification of this
                    // thread, as their Inbox Entry carries it.
                    let entries: Vec<crate::InboxEntry> = self.scan(crate::coll::INBOX, "")?;
                    let classification = entries
                        .iter()
                        .find(|e| e.member_id == recipient && e.target_item_id == thread_id)
                        .map(|e| e.classification);
                    let intake = Intake {
                        recipient,
                        class_id: "new_email",
                        item_id: Some(thread_id),
                        space_id: None,
                        actor_id: actor,
                        title: "New email".to_string(),
                        body: format!("New email: {}", thread.subject),
                    };
                    if classification == Some(crate::Classification::Noise) {
                        self.intake_noise_mail(workspace_id, event.seq, intake)?;
                    } else {
                        self.intake(workspace_id, event.seq, intake)?;
                    }
                }
            }
            "agent.approval_requested" => {
                let Some(session_id) = Self::data_id(event, "session_id") else {
                    return Ok(());
                };
                if let Some(session) = self.agent_session(session_id)? {
                    self.intake(
                        workspace_id,
                        event.seq,
                        Intake {
                            recipient: session.invoker_id,
                            class_id: "agent_session_waiting",
                            item_id: None,
                            space_id: None,
                            actor_id: actor,
                            title: "An agent session is waiting for your input".to_string(),
                            body: "An approval request is open".to_string(),
                        },
                    )?;
                }
            }
            "agent.session_settled" => {
                let Some(invoker) = Self::data_id(event, "invoker_id") else {
                    return Ok(());
                };
                self.intake(
                    workspace_id,
                    event.seq,
                    Intake {
                        recipient: invoker,
                        class_id: "agent_session_settled",
                        item_id: None,
                        space_id: None,
                        actor_id: actor,
                        title: "Agent session settled".to_string(),
                        body: "A session you invoked has settled".to_string(),
                    },
                )?;
            }
            "routine.run_finished" | "routine.run_failed" => {
                let Some(owner) = Self::data_id(event, "owner_id") else {
                    return Ok(());
                };
                let failed = event.kind == "routine.run_failed";
                self.intake(
                    workspace_id,
                    event.seq,
                    Intake {
                        recipient: owner,
                        class_id: if failed {
                            "routine_run_failed"
                        } else {
                            "routine_run_finished"
                        },
                        item_id: Self::data_id(event, "routine_id"),
                        space_id: None,
                        actor_id: actor,
                        title: if failed {
                            "Routine run failed".to_string()
                        } else {
                            "Routine run finished".to_string()
                        },
                        body: "A routine you own has run".to_string(),
                    },
                )?;
            }
            "memory.disputed" => {
                let Some(assertion_id) = Self::data_id(event, "assertion_id") else {
                    return Ok(());
                };
                if let Some(assertion) = self.load::<crate::memory::MemoryAssertion>(
                    crate::coll::MEMORY_ASSERTIONS,
                    &assertion_id.to_hex(),
                )? {
                    let mut recipients: Vec<Id> = Vec::new();
                    if let Some(correction) = &assertion.correction {
                        recipients.push(correction.by);
                    }
                    if let Some(author) = assertion.member_authored_by {
                        if !recipients.contains(&author) {
                            recipients.push(author);
                        }
                    }
                    for recipient in recipients {
                        self.intake(
                            workspace_id,
                            event.seq,
                            Intake {
                                recipient,
                                class_id: "memory_dispute",
                                item_id: None,
                                space_id: None,
                                actor_id: actor,
                                title: "A memory correction is disputed".to_string(),
                                body: "Derivation now disagrees with a correction".to_string(),
                            },
                        )?;
                    }
                }
            }
            "machine.paired" => {
                let Some(owner) = Self::data_id(event, "owner_id") else {
                    return Ok(());
                };
                self.intake(
                    workspace_id,
                    event.seq,
                    Intake {
                        recipient: owner,
                        class_id: "computer_setup",
                        item_id: Self::data_id(event, "machine_id"),
                        space_id: None,
                        actor_id: actor,
                        title: "Computer set up".to_string(),
                        body: "A machine was paired to this workspace".to_string(),
                    },
                )?;
            }
            "skill.edited" => {
                let Some(skill_id) = Self::data_id(event, "skill_id") else {
                    return Ok(());
                };
                let attachments: Vec<crate::skills::SkillAttachment> =
                    self.scan(crate::coll::SKILL_ATTACHMENTS, "")?;
                let mut recipients: Vec<Id> = Vec::new();
                for attachment in attachments
                    .into_iter()
                    .filter(|a| a.skill_id == skill_id && a.active)
                {
                    let owner = match attachment.consumer_kind.as_str() {
                        "persona" => self.persona(attachment.consumer_id)?.map(|p| p.owner_id),
                        "project" => self
                            .load::<crate::tasks::Project>(
                                crate::coll::PROJECTS,
                                &attachment.consumer_id.to_hex(),
                            )?
                            .map(|p| p.creator_id),
                        "task" => self
                            .load::<crate::tasks::Task>(
                                crate::coll::TASKS,
                                &attachment.consumer_id.to_hex(),
                            )?
                            .map(|t| t.creator_id),
                        "routine" => self.routine(attachment.consumer_id)?.map(|r| r.owner_id),
                        "session" => self
                            .agent_session(attachment.consumer_id)?
                            .map(|s| s.invoker_id),
                        _ => None,
                    };
                    if let Some(owner) = owner {
                        if Some(owner) != actor && !recipients.contains(&owner) {
                            recipients.push(owner);
                        }
                    }
                }
                for recipient in recipients {
                    self.intake(
                        workspace_id,
                        event.seq,
                        Intake {
                            recipient,
                            class_id: "skill_updated",
                            item_id: None,
                            space_id: None,
                            actor_id: actor,
                            title: "A skill you use was updated".to_string(),
                            body: "A skill attached to your work changed".to_string(),
                        },
                    )?;
                }
            }
            "access.granted" => {
                let (Some(item_id), Some(grantee)) = (
                    Self::data_id(event, "item_id"),
                    Self::data_id(event, "grantee_user"),
                ) else {
                    return Ok(());
                };
                if Some(grantee) != actor {
                    self.intake(
                        workspace_id,
                        event.seq,
                        Intake {
                            recipient: grantee,
                            class_id: "access_granted",
                            item_id: Some(item_id),
                            space_id: None,
                            actor_id: actor,
                            title: "Access granted".to_string(),
                            body: format!("{} granted you access", self.actor_name(actor)),
                        },
                    )?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    // ------------------------------------------------- delivery

    /// The delivery pass: send what is queued, release what was
    /// held past its snooze, and re-check access at send time
    /// for every record. A failed re-check suppresses the
    /// record with the reason on it. (No background scheduler
    /// exists in this build; the pass is the actuation, as with
    /// Refresh.)
    pub fn deliver_notifications(&self, workspace_id: Id) -> DomainResult<usize> {
        let _guard = self.write_guard();
        let mut records: Vec<NotificationRecord> = self.scan(crate::coll::NOTIF_DELIVERIES, "")?;
        records.sort_by_key(|r| r.created_at);
        let now = self.now();
        let mut handled = 0;
        for mut record in records
            .into_iter()
            .filter(|r| r.workspace_id == workspace_id)
        {
            let due = match record.state {
                NotifState::Queued => true,
                NotifState::Held => {
                    // Snooze-held records release when the
                    // snooze expires — or when the rule that
                    // held them is cleared. Digest-held records
                    // wait for the digest.
                    let key = record.item_id.or(record.space_id);
                    match key {
                        Some(key) => {
                            match self.item_rule(workspace_id, record.recipient_id, key)? {
                                Some(rule) => {
                                    matches!(rule.snooze_until, Some(until) if until <= now)
                                }
                                None => record.decision.starts_with("item snoozed"),
                            }
                        }
                        None => false,
                    }
                }
                _ => false,
            };
            if !due {
                continue;
            }
            handled += 1;
            self.deliver_one(&mut record)?;
            self.save(crate::coll::NOTIF_DELIVERIES, &record.id.to_hex(), &record)?;
        }
        Ok(handled)
    }

    fn suppress(record: &mut NotificationRecord, reason: &str) {
        record.state = NotifState::Suppressed;
        record.decision = format!("suppressed at send time: {reason}");
    }

    fn deliver_one(&self, record: &mut NotificationRecord) -> DomainResult<()> {
        let workspace_id = record.workspace_id;
        let recipient = record.recipient_id;
        // Send-time re-checks, in order. The rule at send time
        // governs, not the rule at the event.
        if self.active_membership(workspace_id, recipient)?.is_none() {
            Self::suppress(record, "the recipient is no longer a member");
            return Ok(());
        }
        let prefs = self.prefs(workspace_id, recipient)?;
        if prefs.disabled_classes.iter().any(|c| c == &record.class_id) {
            Self::suppress(record, "the class was disabled before send");
            return Ok(());
        }
        if let Some(item_id) = record.item_id {
            if let Some(item) = self.item_by_id(item_id)? {
                if item.deleted {
                    Self::suppress(record, "the item was deleted");
                    return Ok(());
                }
                // Mail threads are Items whose access is the
                // connection's, not the grant graph's; ordinary
                // Items re-check access.
                if item.item_type != "MailThread"
                    && self.access_level_for(recipient, &item)?.is_none()
                {
                    Self::suppress(record, "access was revoked before send");
                    return Ok(());
                }
            }
            if let Some(rule) = self.item_rule(workspace_id, recipient, item_id)? {
                if rule.mode.as_deref() == Some("muted") {
                    Self::suppress(record, "the item was muted before send");
                    return Ok(());
                }
            }
        }
        if let Some(space_id) = record.space_id {
            let participants = self.space_participants(space_id)?;
            if !participants.contains(&recipient) {
                Self::suppress(record, "the recipient left the channel before send");
                return Ok(());
            }
            if let Some(rule) = self.item_rule(workspace_id, recipient, space_id)? {
                if rule.mode.as_deref() == Some("muted") {
                    Self::suppress(record, "the channel was muted before send");
                    return Ok(());
                }
            }
        }
        match record.channel {
            Channel::InApp => {
                record.state = NotifState::Delivered;
                record.sent_at = Some(self.now());
            }
            Channel::Email => {
                if prefs.email_suspended {
                    record.state = NotifState::Failed;
                    record.decision =
                        "email is suspended for this member after repeated bounces".to_string();
                } else {
                    record.state = NotifState::Sent;
                    record.sent_at = Some(self.now());
                }
            }
            Channel::Push => {
                if let Some(device_id) = record.device_id {
                    if let Some(mut device) = self.load::<DeviceRegistration>(
                        crate::coll::NOTIF_DEVICES,
                        &device_id.to_hex(),
                    )? {
                        if device.token_valid && device.state != "Dead" {
                            device.failures = 0;
                            device.state = "Active".to_string();
                            device.last_success_at = Some(self.now());
                            record.state = NotifState::Delivered;
                            record.sent_at = Some(self.now());
                        } else {
                            device.failures += 1;
                            device.state = if device.failures >= DEVICE_DEATH_THRESHOLD {
                                "Dead".to_string()
                            } else {
                                "Failing".to_string()
                            };
                            record.state = NotifState::Failed;
                            record.decision =
                                "the device token was rejected by the provider".to_string();
                        }
                        self.save(crate::coll::NOTIF_DEVICES, &device.id.to_hex(), &device)?;
                    } else {
                        Self::suppress(record, "the device registration is gone");
                    }
                }
            }
        }
        Ok(())
    }

    // ---------------------------------------------------- digest

    /// Build the Member's digest from their held email records.
    /// Entries for events the Member has already handled are
    /// dropped at bundle time; an empty digest is not sent.
    /// The digest never touches Inbox Entries.
    pub fn build_digest(&self, ctx: &ActorContext) -> DomainResult<Option<DigestRecord>> {
        let _guard = self.write_guard();
        let records: Vec<NotificationRecord> = self.scan(crate::coll::NOTIF_DELIVERIES, "")?;
        let entries: Vec<crate::InboxEntry> = self.scan(crate::coll::INBOX, "")?;
        let mut bundled = Vec::new();
        for mut record in records.into_iter().filter(|r| {
            r.workspace_id == ctx.workspace_id
                && r.recipient_id == ctx.user_id
                && r.channel == Channel::Email
                && r.state == NotifState::Held
        }) {
            let handled = record.item_id.is_some_and(|item_id| {
                entries.iter().any(|e| {
                    e.member_id == ctx.user_id
                        && e.target_item_id == item_id
                        && e.triage == crate::TriageState::Done
                })
            });
            if handled {
                record.state = NotifState::Dropped;
                record.decision = "already handled before the digest".to_string();
            } else {
                record.state = NotifState::Sent;
                record.sent_at = Some(self.now());
                record.decision = "delivered in the digest".to_string();
                bundled.push(record.id);
            }
            self.save(crate::coll::NOTIF_DELIVERIES, &record.id.to_hex(), &record)?;
        }
        if bundled.is_empty() {
            return Ok(None);
        }
        let digest = DigestRecord {
            id: self.new_id(),
            member_id: ctx.user_id,
            workspace_id: ctx.workspace_id,
            notification_ids: bundled,
            created_at: self.now(),
            state: "Sent".to_string(),
        };
        self.save(crate::coll::NOTIF_DIGESTS, &digest.id.to_hex(), &digest)?;
        Ok(Some(digest))
    }

    // -------------------------------------------------- surfaces

    /// The Member's own notification history: newest first,
    /// paged at 50 — sent, held, and suppressed-with-reason
    /// alike.
    pub fn notification_history(
        &self,
        ctx: &ActorContext,
        offset: usize,
    ) -> DomainResult<Vec<NotificationRecord>> {
        let all: Vec<NotificationRecord> = self.scan(crate::coll::NOTIF_DELIVERIES, "")?;
        let mut mine: Vec<_> = all
            .into_iter()
            .filter(|r| r.workspace_id == ctx.workspace_id && r.recipient_id == ctx.user_id)
            .collect();
        mine.sort_by_key(|r| std::cmp::Reverse(r.created_at));
        Ok(mine.into_iter().skip(offset).take(HISTORY_PAGE).collect())
    }

    pub fn notification_settings(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<NotificationSettingsView> {
        let prefs = self.prefs(ctx.workspace_id, ctx.user_id)?;
        let classes = NOTIFICATION_CLASSES
            .iter()
            .map(|c| ClassSettingView {
                id: c.id.to_string(),
                label: c.label.to_string(),
                family: format!("{:?}", c.family),
                mandatory: c.mandatory.map(|m| m.to_string()),
                disabled: prefs.disabled_classes.iter().any(|d| d == c.id),
                email_disabled: prefs.email_disabled_classes.iter().any(|d| d == c.id),
            })
            .collect();
        Ok(NotificationSettingsView {
            classes,
            digest_enabled: prefs.digest_enabled,
            email_suspended: prefs.email_suspended,
            devices: self.devices_for(ctx.workspace_id, ctx.user_id)?,
        })
    }

    /// Disable or enable a class. A mandatory class refuses,
    /// with its reason — it is labelled mandatory precisely so
    /// this refusal is explainable.
    pub fn set_class_disabled(
        &self,
        ctx: &ActorContext,
        class_id: &str,
        disabled: bool,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let class = class_def(class_id).ok_or_else(|| {
            DomainError::validation(format!(
                "unknown notification class: {class_id}; the catalogue holds {} classes",
                NOTIFICATION_CLASSES.len()
            ))
        })?;
        if disabled {
            if let Some(reason) = class.mandatory {
                return Err(DomainError::validation(format!(
                    "this class is mandatory and cannot be disabled: {reason}"
                )));
            }
        }
        let mut prefs = self.prefs(ctx.workspace_id, ctx.user_id)?;
        prefs.disabled_classes.retain(|c| c != class_id);
        if disabled {
            prefs.disabled_classes.push(class_id.to_string());
        }
        self.save_prefs(&prefs)
    }

    /// The unsubscribe act: disables one class by email only.
    /// Nothing else changes.
    pub fn unsubscribe_email(&self, ctx: &ActorContext, class_id: &str) -> DomainResult<()> {
        let _guard = self.write_guard();
        class_def(class_id).ok_or_else(|| {
            DomainError::validation(format!("unknown notification class: {class_id}"))
        })?;
        let mut prefs = self.prefs(ctx.workspace_id, ctx.user_id)?;
        if !prefs.email_disabled_classes.iter().any(|c| c == class_id) {
            prefs.email_disabled_classes.push(class_id.to_string());
        }
        self.save_prefs(&prefs)
    }

    pub fn set_digest_enabled(&self, ctx: &ActorContext, enabled: bool) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut prefs = self.prefs(ctx.workspace_id, ctx.user_id)?;
        prefs.digest_enabled = enabled;
        self.save_prefs(&prefs)
    }

    /// Set a per-Item rule: a mode (muted / mentions_only), a
    /// snooze-until time, both, or neither (which clears it).
    pub fn set_item_rule(
        &self,
        ctx: &ActorContext,
        item_id: Id,
        mode: Option<&str>,
        snooze_until: Option<i64>,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        if let Some(mode) = mode {
            if mode != "muted" && mode != "mentions_only" {
                return Err(DomainError::validation(
                    "an item rule is muted or mentions_only",
                ));
            }
        }
        let key = format!(
            "{}:{}:{}",
            ctx.workspace_id.to_hex(),
            ctx.user_id.to_hex(),
            item_id.to_hex()
        );
        if mode.is_none() && snooze_until.is_none() {
            self.delete_record(crate::coll::NOTIF_ITEM_RULES, &key)?;
            return Ok(());
        }
        let rule = NotificationItemRule {
            member_id: ctx.user_id,
            workspace_id: ctx.workspace_id,
            item_id,
            mode: mode.map(|m| m.to_string()),
            snooze_until,
        };
        self.save(crate::coll::NOTIF_ITEM_RULES, &key, &rule)
    }

    // --------------------------------------------------- devices

    /// Register a push device. The token is stored as a hash
    /// reference only — it is never readable back, here or
    /// anywhere.
    pub fn register_device(
        &self,
        ctx: &ActorContext,
        label: &str,
        token: &str,
    ) -> DomainResult<DeviceRegistration> {
        let _guard = self.write_guard();
        let device = DeviceRegistration {
            id: self.new_id(),
            member_id: ctx.user_id,
            workspace_id: ctx.workspace_id,
            label: label.to_string(),
            token_ref: crate::foundation::sha256_hex(token.as_bytes()),
            token_valid: true,
            state: "Active".to_string(),
            failures: 0,
            last_success_at: None,
            created_at: self.now(),
        };
        self.save(crate::coll::NOTIF_DEVICES, &device.id.to_hex(), &device)?;
        Ok(device)
    }

    pub fn remove_device(&self, ctx: &ActorContext, device_id: Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let device: DeviceRegistration = self
            .load(crate::coll::NOTIF_DEVICES, &device_id.to_hex())?
            .filter(|d: &DeviceRegistration| {
                d.workspace_id == ctx.workspace_id && d.member_id == ctx.user_id
            })
            .ok_or_else(|| DomainError::not_found("device not found"))?;
        self.delete_record(crate::coll::NOTIF_DEVICES, &device.id.to_hex())
    }

    /// Provider feedback: a device token was rejected. Recorded
    /// against the registration; delivery attempts move it
    /// Failing, then Dead, and it is never retried forever.
    pub fn report_device_token_invalid(&self, device_id: Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut device: DeviceRegistration = self
            .load(crate::coll::NOTIF_DEVICES, &device_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("device not found"))?;
        device.token_valid = false;
        self.save(crate::coll::NOTIF_DEVICES, &device.id.to_hex(), &device)
    }

    /// Provider feedback: an email bounced. Repeated bounces
    /// suspend email for the Member, with the state visible in
    /// their settings.
    pub fn report_email_bounce(&self, ctx: &ActorContext) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut prefs = self.prefs(ctx.workspace_id, ctx.user_id)?;
        prefs.email_bounces += 1;
        if prefs.email_bounces >= 2 {
            prefs.email_suspended = true;
        }
        self.save_prefs(&prefs)
    }

    /// Aggregate delivery health for administrators: counts by
    /// state. Never per-recipient content.
    pub fn delivery_health(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<std::collections::BTreeMap<String, u32>> {
        if ctx.role == Role::Member {
            return Err(DomainError::unauthorised(
                "delivery health is an administrator aggregate",
            ));
        }
        let all: Vec<NotificationRecord> = self.scan(crate::coll::NOTIF_DELIVERIES, "")?;
        let mut counts: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
        for record in all
            .into_iter()
            .filter(|r| r.workspace_id == ctx.workspace_id)
        {
            *counts.entry(format!("{:?}", record.state)).or_default() += 1;
        }
        Ok(counts)
    }
}

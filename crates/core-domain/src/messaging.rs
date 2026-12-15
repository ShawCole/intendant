//! WP12 — Team messaging (specification pass S11), built on the
//! M1 Conversation Space substrate (S02), the shared rich-text
//! substrate (WP10 step 0), the linking graph (S03), and the
//! Unified Inbox (S05).
//!
//! Behaviour notes, per the pass as amended by observation:
//! - A Direct Message space is unique per unordered pair per
//!   Workspace; reopening returns the existing space and history.
//! - Threads are exactly one level deep; the inline collapse
//!   threshold is three replies, and a full Thread read returns
//!   every reply.
//! - Thread replies count toward the space's unread state.
//! - Message edit and delete are implemented per the pass
//!   Section 5.1 conditional states (ledger entry 64): an edited
//!   Message carries an edited indication and its prior content
//!   is retained author-side only; a deleted Message becomes a
//!   deletion marker that preserves Thread structure and
//!   Reactions, and Links sourced by the Message end.
//! - Space archival is implemented and there is no space
//!   deletion (ledger entry 65).
//! - Notification Preference has exactly four levels: All
//!   activity (default), Mentions only, Muted, and Snoozed.
//! - There are no read receipts: a Message record carries no
//!   read-by data; the only read artefact is a per-Member
//!   per-space viewed-at timestamp returned to its owner alone.
//! - Drafts are client-local only; the server stores none.
//! - Priority Classification rule for Conversation Activity
//!   intake (ledger entry for WP12): a Conversation Activity
//!   Entry is raised for a Participant when a Message arrives in
//!   a Direct Message, Group Conversation, or Agent
//!   Conversation space they participate in, or when a Message
//!   replies in a Thread they participate in (as root author,
//!   prior replier, or mentioned Member). Ordinary unmentioned
//!   Channel traffic raises no Entry. The Entry's classification
//!   is the member's S05 classification (their rules, else the
//!   Signal default), decided by the inbox intake itself.
//!   Notification Preference gates intake: Mentions only and
//!   Muted suppress Conversation Activity Entries; a direct
//!   Mention Entry is never suppressed by Muted.

use crate::coll;
use crate::richtext::{Block, Inline, MentionKind, RichText};
use crate::tasks::{CreateTask, OriginKind, OriginLink, Task};
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;
use serde::{Deserialize, Serialize};

// ------------------------------------------------------------ records

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MsgSpaceKind {
    Channel,
    DirectMessage,
    GroupConversation,
    AgentConversation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelVisibility {
    TeamVisible,
    Private,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessagingSpace {
    pub space_id: crate::Id,
    pub workspace_id: crate::Id,
    pub kind: MsgSpaceKind,
    /// Set for Channels only.
    pub visibility: Option<ChannelVisibility>,
    pub name: String,
    pub picture: Option<String>,
    pub archived: bool,
    pub created_by: crate::Id,
    pub created_at: i64,
    /// For Direct Message and Agent Conversation spaces: the
    /// unordered pair of actor identifiers, sorted.
    pub pair: Option<(crate::Id, crate::Id)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActorKind {
    Member,
    Agent,
    Guest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationPreference {
    AllActivity,
    MentionsOnly,
    Muted,
    Snoozed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MsgParticipant {
    pub space_id: crate::Id,
    pub actor_id: crate::Id,
    pub kind: ActorKind,
    pub state: crate::ParticipantState,
    pub joined_at: i64,
    /// The total-order position this Participant has read up to.
    pub read_position: u64,
    /// Per-Member per-space viewed-at timestamp. Returned to its
    /// owner alone; never part of any other Participant's view.
    pub viewed_at: Option<i64>,
    pub preference: NotificationPreference,
    pub snooze_until: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub space_id: crate::Id,
    pub author_id: crate::Id,
    pub author_kind: ActorKind,
    pub body: RichText,
    /// The Thread root, when this Message is a reply. Replies to
    /// replies carry the same root: Threads are one level deep.
    pub thread_root: Option<crate::Id>,
    /// Position in the space's total order, by server acceptance.
    pub position: u64,
    pub attachments: Vec<crate::Id>,
    pub composition_id: Option<String>,
    pub edited_at: Option<i64>,
    /// Prior bodies, retained for the author and audit only;
    /// never returned to other Participants.
    pub prior_bodies: Vec<RichText>,
    pub deleted: bool,
    /// Mention occurrence identifiers backing this Message's
    /// Links, so edit and delete can end exactly what it sourced.
    pub occurrence_ids: Vec<crate::Id>,
    pub created_at: i64,
}

impl Message {
    /// The text other Participants see. A deleted Message shows
    /// no content: its record is a deletion marker.
    pub fn visible_text(&self) -> String {
        if self.deleted {
            String::new()
        } else {
            self.body.plain_text()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reaction {
    pub message_id: crate::Id,
    pub space_id: crate::Id,
    pub actor_id: crate::Id,
    pub symbol: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReactionSummary {
    pub symbol: String,
    pub count: usize,
    pub actor_ids: Vec<crate::Id>,
    pub mine: bool,
}

/// The record that an agent session was opened on a Message by a
/// mention. Mechanics and record only; execution is a later
/// milestone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMsgSession {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub space_id: crate::Id,
    /// The Message the session is threaded on: the root of the
    /// Thread the agent's work occupies.
    pub root_message_id: crate::Id,
    pub agent_id: crate::Id,
    pub opened_by: crate::Id,
    pub state: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct MessageView {
    pub message: Message,
    pub reply_count: usize,
    /// The first replies under the collapse rule (at most
    /// `COLLAPSE_THRESHOLD`).
    pub inline_replies: Vec<Message>,
    pub collapsed_count: usize,
    pub reactions: Vec<ReactionSummary>,
}

#[derive(Debug, Clone)]
pub struct ThreadView {
    pub root: Message,
    pub replies: Vec<Message>,
}

#[derive(Debug, Clone)]
pub struct HistoryPage {
    pub messages: Vec<MessageView>,
    /// Cursor for the next older batch, when one exists.
    pub next_cursor: Option<u64>,
}

/// The inline collapse threshold (established): the fourth reply
/// is the first collapsed.
pub const COLLAPSE_THRESHOLD: usize = 3;

/// Channel history page size (established): twenty-five
/// Messages per batch.
pub const HISTORY_PAGE_SIZE: usize = 25;

/// The standard reaction symbols the client offers. An
/// unrecognised symbol is rejected, never stored as free text.
pub const REACTION_SYMBOLS: &[&str] = &["👍", "❤️", "😂", "🎉", "👀", "🚀", "✅", "🔥", "👏", "💡"];

#[derive(Debug, Clone, Default)]
pub struct SendMessage {
    pub body: RichText,
    pub thread_root: Option<crate::Id>,
    pub attachments: Vec<crate::Id>,
    pub composition_id: Option<String>,
}

// ------------------------------------------------------------ helpers

fn participant_key(space_id: crate::Id, actor_id: crate::Id) -> String {
    format!("{}:{}", space_id.to_hex(), actor_id.to_hex())
}

fn reaction_key(message_id: crate::Id, actor_id: crate::Id, symbol: &str) -> String {
    format!(
        "{}:{}:{}",
        message_id.to_hex(),
        actor_id.to_hex(),
        crate::foundation::sha256_hex(symbol.as_bytes())
    )
}

fn sorted_pair(a: crate::Id, b: crate::Id) -> (crate::Id, crate::Id) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Walk every inline in a body and rewrite it.
fn map_inlines(body: &RichText, f: &mut dyn FnMut(&mut Inline)) -> RichText {
    let mut out = body.clone();
    for block in out.blocks.iter_mut() {
        match block {
            Block::Paragraph { inlines } | Block::Heading { inlines, .. } => {
                for inline in inlines.iter_mut() {
                    f(inline);
                }
            }
            Block::BulletList { items } => {
                for item in items.iter_mut() {
                    for inline in item.iter_mut() {
                        f(inline);
                    }
                }
            }
            Block::Checklist { items } => {
                for item in items.iter_mut() {
                    for inline in item.inlines.iter_mut() {
                        f(inline);
                    }
                }
            }
            Block::EmbeddedView { .. } => {}
        }
    }
    out
}

fn body_file_refs(body: &RichText) -> Vec<crate::Id> {
    let mut out = Vec::new();
    let mut collect = |inlines: &[Inline]| {
        for inline in inlines {
            if let Some(id) = inline.file_ref {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    };
    for block in &body.blocks {
        match block {
            Block::Paragraph { inlines } | Block::Heading { inlines, .. } => collect(inlines),
            Block::BulletList { items } => {
                for item in items {
                    collect(item);
                }
            }
            Block::Checklist { items } => {
                for item in items {
                    collect(&item.inlines);
                }
            }
            Block::EmbeddedView { .. } => {}
        }
    }
    out
}

impl<S: Store> Domain<S> {
    // ---------------------------------------------------- storage

    pub fn messaging_space(&self, space_id: crate::Id) -> DomainResult<Option<MessagingSpace>> {
        self.load(coll::MSG_SPACES, &space_id.to_hex())
    }

    fn require_messaging_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
    ) -> DomainResult<MessagingSpace> {
        self.messaging_space(space_id)?
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("space not found"))
    }

    fn msg_participant(
        &self,
        space_id: crate::Id,
        actor_id: crate::Id,
    ) -> DomainResult<Option<MsgParticipant>> {
        self.load(coll::MSG_PARTICIPANTS, &participant_key(space_id, actor_id))
    }

    fn save_msg_participant(&self, participant: &MsgParticipant) -> DomainResult<()> {
        self.save(
            coll::MSG_PARTICIPANTS,
            &participant_key(participant.space_id, participant.actor_id),
            participant,
        )?;
        // Mirror member participation into the S02 substrate so
        // channel sharing derivation follows the same state.
        if participant.kind == ActorKind::Member {
            let substrate = crate::SpaceParticipant {
                space_id: participant.space_id,
                user_id: participant.actor_id,
                state: participant.state,
                joined_at: participant.joined_at,
            };
            self.save(
                coll::SPACE_PARTICIPANTS,
                &participant_key(participant.space_id, participant.actor_id),
                &substrate,
            )?;
        }
        Ok(())
    }

    fn participants_of(&self, space_id: crate::Id) -> DomainResult<Vec<MsgParticipant>> {
        let all: Vec<MsgParticipant> = self.scan(coll::MSG_PARTICIPANTS, "")?;
        Ok(all.into_iter().filter(|p| p.space_id == space_id).collect())
    }

    fn active_participants_of(&self, space_id: crate::Id) -> DomainResult<Vec<MsgParticipant>> {
        Ok(self
            .participants_of(space_id)?
            .into_iter()
            .filter(|p| p.state == crate::ParticipantState::Active)
            .collect())
    }

    /// Require an active Participant record for a member actor.
    /// Membership must also be live: removal from the Workspace
    /// ends space access at the same moment.
    fn require_member_participant(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
    ) -> DomainResult<MsgParticipant> {
        let participant = self
            .msg_participant(space_id, ctx.user_id)?
            .filter(|p| p.state == crate::ParticipantState::Active && p.kind == ActorKind::Member)
            .ok_or_else(|| DomainError::not_found("space not found"))?;
        if self
            .active_membership(ctx.workspace_id, ctx.user_id)?
            .is_none()
        {
            return Err(DomainError::not_found("space not found"));
        }
        Ok(participant)
    }

    pub fn message_by_id(&self, id: crate::Id) -> DomainResult<Option<Message>> {
        self.load(coll::MESSAGES, &id.to_hex())
    }

    fn messages_in_space(&self, space_id: crate::Id) -> DomainResult<Vec<Message>> {
        let all: Vec<Message> = self.scan(coll::MESSAGES, "")?;
        let mut out: Vec<Message> = all.into_iter().filter(|m| m.space_id == space_id).collect();
        out.sort_by_key(|m| m.position);
        Ok(out)
    }

    fn replies_of(&self, root_id: crate::Id) -> DomainResult<Vec<Message>> {
        let all: Vec<Message> = self.scan(coll::MESSAGES, "")?;
        let mut out: Vec<Message> = all
            .into_iter()
            .filter(|m| m.thread_root == Some(root_id))
            .collect();
        out.sort_by_key(|m| m.position);
        Ok(out)
    }

    fn is_registered_agent(
        &self,
        workspace_id: crate::Id,
        actor_id: crate::Id,
    ) -> DomainResult<bool> {
        let registered: Option<crate::Id> = self.load(coll::MSG_AGENTS, &actor_id.to_hex())?;
        Ok(registered == Some(workspace_id))
    }

    fn register_agent(&self, workspace_id: crate::Id, agent_id: crate::Id) -> DomainResult<()> {
        self.save(coll::MSG_AGENTS, &agent_id.to_hex(), &workspace_id)
    }

    /// Register a new agent actor in the caller's workspace and
    /// return its id (Phase B: the Agents surface's create path;
    /// registration is the same record the messaging paths
    /// write when an agent is first added to a space).
    pub fn register_agent_actor(&self, ctx: &crate::ActorContext) -> DomainResult<crate::Id> {
        let agent_id = self.new_id();
        self.register_agent(ctx.workspace_id, agent_id)?;
        Ok(agent_id)
    }

    // ------------------------------------------------ space creation

    fn create_space_record(
        &self,
        ctx: &ActorContext,
        kind: MsgSpaceKind,
        visibility: Option<ChannelVisibility>,
        name: &str,
        picture: Option<String>,
        pair: Option<(crate::Id, crate::Id)>,
    ) -> DomainResult<MessagingSpace> {
        let substrate_kind = match (kind, visibility) {
            (MsgSpaceKind::Channel, Some(ChannelVisibility::TeamVisible)) => crate::SpaceKind::Team,
            (MsgSpaceKind::DirectMessage, _) | (MsgSpaceKind::AgentConversation, _) => {
                crate::SpaceKind::Direct
            }
            _ => crate::SpaceKind::Private,
        };
        let now = self.now();
        let space = crate::Space {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            kind: substrate_kind,
            name: name.to_string(),
            created_by: ctx.user_id,
            created_at: now,
        };
        self.save(coll::SPACES, &space.id.to_hex(), &space)?;
        let record = MessagingSpace {
            space_id: space.id,
            workspace_id: ctx.workspace_id,
            kind,
            visibility,
            name: name.to_string(),
            picture,
            archived: false,
            created_by: ctx.user_id,
            created_at: now,
            pair,
        };
        self.save(coll::MSG_SPACES, &record.space_id.to_hex(), &record)?;
        self.emit(
            ctx.workspace_id,
            "messaging.space_created",
            Some(ctx.user_id),
            serde_json::json!({
                "space_id": record.space_id.to_hex(),
                "kind": format!("{:?}", record.kind),
            }),
        )?;
        Ok(record)
    }

    fn add_participant_record(
        &self,
        space_id: crate::Id,
        actor_id: crate::Id,
        kind: ActorKind,
    ) -> DomainResult<MsgParticipant> {
        if let Some(existing) = self.msg_participant(space_id, actor_id)? {
            if existing.state == crate::ParticipantState::Active {
                return Ok(existing);
            }
            // Rejoining creates a new Participant period; the Read
            // Position is the position at leaving, per the pass.
            let mut rejoined = existing;
            rejoined.state = crate::ParticipantState::Active;
            rejoined.joined_at = self.now();
            self.save_msg_participant(&rejoined)?;
            return Ok(rejoined);
        }
        let participant = MsgParticipant {
            space_id,
            actor_id,
            kind,
            state: crate::ParticipantState::Active,
            joined_at: self.now(),
            read_position: 0,
            viewed_at: None,
            preference: NotificationPreference::AllActivity,
            snooze_until: None,
        };
        self.save_msg_participant(&participant)?;
        Ok(participant)
    }

    /// Create a Channel. The creation form collects exactly: a
    /// name, an optional picture, a visibility choice, and
    /// participants. There is no purpose or topic field.
    pub fn create_channel(
        &self,
        ctx: &ActorContext,
        name: &str,
        visibility: ChannelVisibility,
        picture: Option<String>,
        participants: &[crate::Id],
    ) -> DomainResult<MessagingSpace> {
        let name = crate::foundation::validate_name(name, "channel name")?;
        for member in participants {
            if self.active_membership(ctx.workspace_id, *member)?.is_none() {
                return Err(DomainError::validation(
                    "participant must be a workspace member",
                ));
            }
        }
        let record = self.create_space_record(
            ctx,
            MsgSpaceKind::Channel,
            Some(visibility),
            &name,
            picture,
            None,
        )?;
        self.add_participant_record(record.space_id, ctx.user_id, ActorKind::Member)?;
        for member in participants {
            if *member != ctx.user_id {
                self.add_participant_record(record.space_id, *member, ActorKind::Member)?;
            }
        }
        Ok(record)
    }

    /// Open a Direct Message with another Member. Unique per
    /// unordered pair per Workspace: reopening returns the
    /// existing space with its history.
    pub fn open_direct_message(
        &self,
        ctx: &ActorContext,
        other: crate::Id,
    ) -> DomainResult<MessagingSpace> {
        if other == ctx.user_id {
            return Err(DomainError::validation(
                "a direct message needs another participant",
            ));
        }
        if self.active_membership(ctx.workspace_id, other)?.is_none() {
            return Err(DomainError::validation(
                "participant must be a workspace member",
            ));
        }
        let pair = sorted_pair(ctx.user_id, other);
        let all: Vec<MessagingSpace> = self.scan(coll::MSG_SPACES, "")?;
        if let Some(existing) = all.into_iter().find(|s| {
            s.workspace_id == ctx.workspace_id
                && s.kind == MsgSpaceKind::DirectMessage
                && s.pair == Some(pair)
        }) {
            return Ok(existing);
        }
        let record = self.create_space_record(
            ctx,
            MsgSpaceKind::DirectMessage,
            None,
            "Direct message",
            None,
            Some(pair),
        )?;
        self.add_participant_record(record.space_id, ctx.user_id, ActorKind::Member)?;
        self.add_participant_record(record.space_id, other, ActorKind::Member)?;
        Ok(record)
    }

    /// Open an Agent Conversation: a Direct Message space with an
    /// Agent Actor, unique per (Member, Agent) pair.
    pub fn open_agent_conversation(
        &self,
        ctx: &ActorContext,
        agent_id: crate::Id,
    ) -> DomainResult<MessagingSpace> {
        self.register_agent(ctx.workspace_id, agent_id)?;
        let pair = sorted_pair(ctx.user_id, agent_id);
        let all: Vec<MessagingSpace> = self.scan(coll::MSG_SPACES, "")?;
        if let Some(existing) = all.into_iter().find(|s| {
            s.workspace_id == ctx.workspace_id
                && s.kind == MsgSpaceKind::AgentConversation
                && s.pair == Some(pair)
        }) {
            return Ok(existing);
        }
        let record = self.create_space_record(
            ctx,
            MsgSpaceKind::AgentConversation,
            None,
            "Agent conversation",
            None,
            Some(pair),
        )?;
        self.add_participant_record(record.space_id, ctx.user_id, ActorKind::Member)?;
        self.add_participant_record(record.space_id, agent_id, ActorKind::Agent)?;
        Ok(record)
    }

    /// Create a Group Conversation: the creator plus two or more
    /// other participants.
    pub fn create_group_conversation(
        &self,
        ctx: &ActorContext,
        name: Option<&str>,
        participants: &[crate::Id],
    ) -> DomainResult<MessagingSpace> {
        let others: Vec<crate::Id> = participants
            .iter()
            .copied()
            .filter(|p| *p != ctx.user_id)
            .collect();
        if others.len() < 2 {
            return Err(DomainError::validation(
                "a group conversation needs at least two other participants",
            ));
        }
        for member in &others {
            if self.active_membership(ctx.workspace_id, *member)?.is_none() {
                return Err(DomainError::validation(
                    "participant must be a workspace member",
                ));
            }
        }
        let name = match name {
            Some(name) => crate::foundation::validate_name(name, "group name")?,
            None => "Group conversation".to_string(),
        };
        let record = self.create_space_record(
            ctx,
            MsgSpaceKind::GroupConversation,
            None,
            &name,
            None,
            None,
        )?;
        self.add_participant_record(record.space_id, ctx.user_id, ActorKind::Member)?;
        for member in &others {
            self.add_participant_record(record.space_id, *member, ActorKind::Member)?;
        }
        Ok(record)
    }

    // -------------------------------------------------- membership

    /// The Channel directory: Team-visible Channels of the
    /// Workspace, for Members. Private Channels never appear, in
    /// the directory or in any count derived from it.
    pub fn channel_directory(&self, ctx: &ActorContext) -> DomainResult<Vec<MessagingSpace>> {
        if self
            .active_membership(ctx.workspace_id, ctx.user_id)?
            .is_none()
        {
            return Err(DomainError::not_found("space not found"));
        }
        let all: Vec<MessagingSpace> = self.scan(coll::MSG_SPACES, "")?;
        let mut out: Vec<MessagingSpace> = all
            .into_iter()
            .filter(|s| {
                s.workspace_id == ctx.workspace_id
                    && s.kind == MsgSpaceKind::Channel
                    && s.visibility == Some(ChannelVisibility::TeamVisible)
            })
            .collect();
        out.sort_by_key(|s| s.created_at);
        Ok(out)
    }

    /// Every space the actor currently participates in.
    pub fn list_my_spaces(&self, ctx: &ActorContext) -> DomainResult<Vec<MessagingSpace>> {
        let mine: Vec<MsgParticipant> = self.scan(coll::MSG_PARTICIPANTS, "")?;
        let mut out = Vec::new();
        for participant in mine {
            if participant.actor_id == ctx.user_id
                && participant.state == crate::ParticipantState::Active
            {
                if let Some(space) = self.messaging_space(participant.space_id)? {
                    if space.workspace_id == ctx.workspace_id {
                        out.push(space);
                    }
                }
            }
        }
        out.sort_by_key(|s| s.created_at);
        Ok(out)
    }

    /// A Guest sees only their in-scope spaces: the spaces a Guest
    /// Participation record covers, and nothing else.
    pub fn list_guest_spaces(
        &self,
        participation_id: crate::Id,
    ) -> DomainResult<Vec<MessagingSpace>> {
        let record: crate::GuestParticipation = self
            .load(coll::GUESTS, &participation_id.to_hex())?
            .ok_or_else(|| DomainError::unauthorised("guest reference not recognised"))?;
        if record.revoked {
            return Err(DomainError::unauthorised(
                "guest reference does not cover this scope",
            ));
        }
        let mine: Vec<MsgParticipant> = self.scan(coll::MSG_PARTICIPANTS, "")?;
        let mut out = Vec::new();
        for participant in mine {
            if participant.actor_id == participation_id
                && participant.kind == ActorKind::Guest
                && participant.state == crate::ParticipantState::Active
            {
                if let Some(space) = self.messaging_space(participant.space_id)? {
                    out.push(space);
                }
            }
        }
        out.sort_by_key(|s| s.created_at);
        Ok(out)
    }

    /// Join a Team-visible Channel. Joining grants retroactive
    /// access to earlier Messages and linked Items, because
    /// channel sharing is derived from current participation.
    pub fn join_channel(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
    ) -> DomainResult<MessagingSpace> {
        let space = self.require_messaging_space(ctx, space_id)?;
        if space.kind != MsgSpaceKind::Channel
            || space.visibility != Some(ChannelVisibility::TeamVisible)
        {
            return Err(DomainError::not_found("space not found"));
        }
        self.add_participant_record(space_id, ctx.user_id, ActorKind::Member)?;
        self.emit(
            ctx.workspace_id,
            "messaging.participant_joined",
            Some(ctx.user_id),
            serde_json::json!({ "space_id": space_id.to_hex() }),
        )?;
        Ok(space)
    }

    /// Add a Member to a Channel or Group Conversation. A Direct
    /// Message's Participant set is fixed at two: extending it
    /// creates a Group Conversation instead (see
    /// `extend_direct_message`).
    pub fn add_member_to_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        user_id: crate::Id,
    ) -> DomainResult<()> {
        let space = self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        match space.kind {
            MsgSpaceKind::DirectMessage | MsgSpaceKind::AgentConversation => {
                return Err(DomainError::validation(
                    "a direct conversation's participant set is fixed; create a group conversation instead",
                ));
            }
            _ => {}
        }
        if self.active_membership(ctx.workspace_id, user_id)?.is_none() {
            return Err(DomainError::validation(
                "participant must be a workspace member",
            ));
        }
        self.add_participant_record(space_id, user_id, ActorKind::Member)?;
        self.emit(
            ctx.workspace_id,
            "messaging.participant_joined",
            Some(ctx.user_id),
            serde_json::json!({
                "space_id": space_id.to_hex(),
                "user_id": user_id.to_hex(),
            }),
        )?;
        Ok(())
    }

    /// Extend a Direct Message into a new Group Conversation
    /// holding the original pair plus the added Member.
    pub fn extend_direct_message(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        extra: crate::Id,
    ) -> DomainResult<MessagingSpace> {
        let space = self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        if space.kind != MsgSpaceKind::DirectMessage {
            return Err(DomainError::validation(
                "only a direct message extends into a group conversation",
            ));
        }
        let pair = space
            .pair
            .ok_or_else(|| DomainError::not_found("space not found"))?;
        let other = if pair.0 == ctx.user_id {
            pair.1
        } else {
            pair.0
        };
        self.create_group_conversation(ctx, None, &[other, extra])
    }

    /// Add an Agent Actor as a Participant of a space.
    pub fn add_agent_to_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        agent_id: crate::Id,
    ) -> DomainResult<()> {
        self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        self.register_agent(ctx.workspace_id, agent_id)?;
        self.add_participant_record(space_id, agent_id, ActorKind::Agent)?;
        Ok(())
    }

    /// Admit a Guest to exactly the space their Guest
    /// Participation is bound to.
    pub fn add_guest_to_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        participation_id: crate::Id,
    ) -> DomainResult<()> {
        self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        let record: crate::GuestParticipation = self
            .load(coll::GUESTS, &participation_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("guest participation not found"))?;
        if record.revoked || record.scope_kind != "space" || record.scope_ref != space_id {
            return Err(DomainError::unauthorised(
                "guest reference does not cover this scope",
            ));
        }
        self.add_participant_record(space_id, participation_id, ActorKind::Guest)?;
        Ok(())
    }

    /// Leave a space. Access ends immediately; authored Messages
    /// remain, attributed to their author.
    pub fn leave_messaging_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
    ) -> DomainResult<()> {
        self.require_messaging_space(ctx, space_id)?;
        let mut participant = self.require_member_participant(ctx, space_id)?;
        participant.state = crate::ParticipantState::Left;
        self.save_msg_participant(&participant)?;
        self.emit(
            ctx.workspace_id,
            "messaging.participant_left",
            Some(ctx.user_id),
            serde_json::json!({ "space_id": space_id.to_hex() }),
        )?;
        Ok(())
    }

    /// Remove a Participant. Takes effect for new reads
    /// immediately; their authored Messages remain attributed.
    pub fn remove_participant_from_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        actor_id: crate::Id,
    ) -> DomainResult<()> {
        let space = self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        let mut participant = self
            .msg_participant(space_id, actor_id)?
            .filter(|p| p.state == crate::ParticipantState::Active)
            .ok_or_else(|| DomainError::not_found("participant not found"))?;
        participant.state = crate::ParticipantState::Removed;
        self.save_msg_participant(&participant)?;
        if (space.kind == MsgSpaceKind::Channel
            && space.visibility == Some(ChannelVisibility::Private))
            || space.kind == MsgSpaceKind::GroupConversation
        {
            self.audit(
                Some(ctx.workspace_id),
                Some(ctx.user_id),
                "messaging.participant_removed",
                "space",
                &space_id.to_hex(),
                "ok",
                None,
                Some(actor_id.to_hex()),
            )?;
        }
        self.emit(
            ctx.workspace_id,
            "messaging.participant_removed",
            Some(ctx.user_id),
            serde_json::json!({
                "space_id": space_id.to_hex(),
                "user_id": actor_id.to_hex(),
            }),
        )?;
        Ok(())
    }

    pub fn rename_channel(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        name: &str,
    ) -> DomainResult<MessagingSpace> {
        let mut space = self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        let name = crate::foundation::validate_name(name, "channel name")?;
        space.name = name.clone();
        self.save(coll::MSG_SPACES, &space.space_id.to_hex(), &space)?;
        if let Some(mut substrate) = self.space_by_id(space_id)? {
            substrate.name = name;
            self.save(coll::SPACES, &substrate.id.to_hex(), &substrate)?;
        }
        Ok(space)
    }

    /// Archive a space: closed to new Messages, still readable
    /// by its Participants. There is no space deletion.
    pub fn archive_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
    ) -> DomainResult<MessagingSpace> {
        let mut space = self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        space.archived = true;
        self.save(coll::MSG_SPACES, &space.space_id.to_hex(), &space)?;
        self.emit(
            ctx.workspace_id,
            "messaging.space_archived",
            Some(ctx.user_id),
            serde_json::json!({ "space_id": space_id.to_hex() }),
        )?;
        Ok(space)
    }

    pub fn unarchive_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
    ) -> DomainResult<MessagingSpace> {
        let mut space = self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        space.archived = false;
        self.save(coll::MSG_SPACES, &space.space_id.to_hex(), &space)?;
        Ok(space)
    }

    // ------------------------------------------------------ sending

    /// Validate a composition before anything is written. A
    /// rejected Message leaves nothing visible and the author's
    /// composition is preserved by the client (drafts are
    /// client-local; the server stores none).
    fn validate_composition(
        &self,
        ctx: &ActorContext,
        space: &MessagingSpace,
        spec: &SendMessage,
    ) -> DomainResult<(RichText, Option<crate::Id>)> {
        if spec.body.is_empty() && spec.attachments.is_empty() {
            return Err(DomainError::validation(
                "a message needs text, a mention, or an attachment",
            ));
        }
        // Attachments must be Files the author can open; a failed
        // attachment rejects the send whole.
        for file_id in &spec.attachments {
            let item = self
                .item_by_id(*file_id)?
                .filter(|i| !i.deleted && i.workspace_id == ctx.workspace_id)
                .ok_or_else(|| DomainError::validation("attachment not found"))?;
            if item.item_type != "File" {
                return Err(DomainError::validation("an attachment must be a file"));
            }
            if self.access_level_for(ctx.user_id, &item)?.is_none() {
                return Err(DomainError::validation(
                    "attachment is not openable by the author",
                ));
            }
        }
        // File references carried as body content follow the
        // attachment rule: a missing target rejects the send.
        for file_id in body_file_refs(&spec.body) {
            let item = self
                .item_by_id(file_id)?
                .filter(|i| !i.deleted && i.workspace_id == ctx.workspace_id)
                .ok_or_else(|| DomainError::validation("file reference not found"))?;
            if item.item_type != "File" {
                return Err(DomainError::validation("a file reference must name a file"));
            }
        }
        // Item mentions: a missing or deleted target rejects the
        // send; a target the author cannot open degrades to plain
        // text under the S03 fallback.
        for target_id in spec.body.item_mentions() {
            let item = self
                .item_by_id(target_id)?
                .filter(|i| i.workspace_id == ctx.workspace_id)
                .ok_or_else(|| DomainError::validation("mention target not found"))?;
            if item.deleted {
                return Err(DomainError::validation("cannot mention a deleted item"));
            }
        }
        // Thread root: must be a live root Message of this space.
        let mut root = None;
        if let Some(root_id) = spec.thread_root {
            let root_message = self
                .message_by_id(root_id)?
                .filter(|m| m.workspace_id == ctx.workspace_id)
                .ok_or_else(|| DomainError::validation("thread root not found"))?;
            if root_message.space_id != space.space_id {
                return Err(DomainError::validation("a thread cannot span spaces"));
            }
            if root_message.deleted {
                return Err(DomainError::validation("cannot reply to a deleted message"));
            }
            // A reply to a reply joins the same Thread.
            root = Some(root_message.thread_root.unwrap_or(root_message.id));
        }
        // Degrade mentions the author cannot use: Item mentions
        // they cannot open, and person mentions of actors who are
        // neither Members nor registered Agents, become plain
        // text. Accessible mentions keep their reference.
        let mut inaccessible_items: Vec<crate::Id> = Vec::new();
        for target_id in spec.body.item_mentions() {
            if let Some(item) = self.item_by_id(target_id)? {
                if self.access_level_for(ctx.user_id, &item)?.is_none() {
                    inaccessible_items.push(target_id);
                }
            }
        }
        let mut unusable_people: Vec<crate::Id> = Vec::new();
        for person in spec.body.member_mentions() {
            let is_member = self.active_membership(ctx.workspace_id, person)?.is_some();
            let is_agent = self.is_registered_agent(ctx.workspace_id, person)?;
            if !is_member && !is_agent {
                unusable_people.push(person);
            }
        }
        let body = map_inlines(&spec.body, &mut |inline| {
            if let (Some(kind), Some(id)) = (inline.mention_kind, inline.mention_id) {
                let strip = match kind {
                    MentionKind::Item => inaccessible_items.contains(&id),
                    MentionKind::Member => unusable_people.contains(&id),
                    MentionKind::Space => false,
                };
                if strip {
                    inline.mention_kind = None;
                    inline.mention_id = None;
                }
            }
        });
        Ok((body, root))
    }

    /// Send a Message as the context's Member.
    pub fn send_message(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        spec: SendMessage,
    ) -> DomainResult<Message> {
        let space = self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        if space.archived {
            return Err(DomainError::conflict(
                "this space is archived and closed to new messages",
            ));
        }
        self.accept_message(ctx, &space, ctx.user_id, ActorKind::Member, spec)
    }

    /// Send a Message authored by an Agent Actor Participant.
    /// Attribution is the Agent's, never the invoking Member's.
    pub fn send_agent_message(
        &self,
        workspace_id: crate::Id,
        agent_id: crate::Id,
        space_id: crate::Id,
        spec: SendMessage,
    ) -> DomainResult<Message> {
        let space = self
            .messaging_space(space_id)?
            .filter(|s| s.workspace_id == workspace_id)
            .ok_or_else(|| DomainError::not_found("space not found"))?;
        let participant = self
            .msg_participant(space_id, agent_id)?
            .filter(|p| p.state == crate::ParticipantState::Active && p.kind == ActorKind::Agent)
            .ok_or_else(|| DomainError::not_found("space not found"))?;
        let _ = participant;
        if space.archived {
            return Err(DomainError::conflict(
                "this space is archived and closed to new messages",
            ));
        }
        // Agent sends run under a synthetic context for the shared
        // acceptance path; authorship is recorded as the Agent's.
        let ctx = ActorContext {
            user_id: agent_id,
            workspace_id,
            membership_id: agent_id,
            role: crate::Role::Member,
        };
        self.accept_message(&ctx, &space, agent_id, ActorKind::Agent, spec)
    }

    fn accept_message(
        &self,
        ctx: &ActorContext,
        space: &MessagingSpace,
        author_id: crate::Id,
        author_kind: ActorKind,
        spec: SendMessage,
    ) -> DomainResult<Message> {
        // Idempotent retry: the same per-composition identity
        // from the same author in the same space returns the
        // already-accepted Message.
        if let Some(composition_id) = &spec.composition_id {
            let existing: Vec<Message> = self.scan(coll::MESSAGES, "")?;
            if let Some(found) = existing.into_iter().find(|m| {
                m.space_id == space.space_id
                    && m.author_id == author_id
                    && m.composition_id.as_deref() == Some(composition_id.as_str())
            }) {
                return Ok(found);
            }
        }
        let (body, root) = if author_kind == ActorKind::Agent {
            // Agent compositions skip the member-standing mention
            // degradation; their targets are validated for
            // existence only.
            let mut root = None;
            if spec.body.is_empty() && spec.attachments.is_empty() {
                return Err(DomainError::validation(
                    "a message needs text, a mention, or an attachment",
                ));
            }
            if let Some(root_id) = spec.thread_root {
                let root_message = self
                    .message_by_id(root_id)?
                    .filter(|m| m.workspace_id == ctx.workspace_id)
                    .ok_or_else(|| DomainError::validation("thread root not found"))?;
                if root_message.space_id != space.space_id {
                    return Err(DomainError::validation("a thread cannot span spaces"));
                }
                root = Some(root_message.thread_root.unwrap_or(root_message.id));
            }
            (spec.body.clone(), root)
        } else {
            self.validate_composition(ctx, space, &spec)?
        };

        // Acceptance: the Item, the Message record, its space
        // placement, its mention Links and occurrences, its
        // Attachment Links, and the Channel Sharing derivation
        // for mentioned Items are one unit of work from the
        // caller's perspective; validation above ran first, so a
        // rejected Message has written nothing.
        let plain = body.plain_text();
        let title: String = if plain.trim().is_empty() {
            "Attachment".to_string()
        } else {
            plain.chars().take(80).collect()
        };
        let item = self.create_item(ctx, "Message", &title)?;
        let position = self.next_seq(&format!("msg:{}", space.space_id.to_hex()))?;
        let now = self.now();
        let mut message = Message {
            id: item.id,
            workspace_id: ctx.workspace_id,
            space_id: space.space_id,
            author_id,
            author_kind,
            body: body.clone(),
            thread_root: root,
            position,
            attachments: spec.attachments.clone(),
            composition_id: spec.composition_id.clone(),
            edited_at: None,
            prior_bodies: Vec::new(),
            deleted: false,
            occurrence_ids: Vec::new(),
            created_at: now,
        };
        self.save(coll::MESSAGES, &message.id.to_hex(), &message)?;

        // The Message is placed into its space, so Participants
        // can open it (and its Inbox Entries can be raised), and
        // non-Participants cannot.
        let placement = crate::SpaceItem {
            space_id: space.space_id,
            item_id: message.id,
            level: crate::AccessLevel::Viewer,
            placed_by: author_id,
            created_at: now,
        };
        self.save(
            coll::SPACE_ITEMS,
            &participant_key(space.space_id, message.id),
            &placement,
        )?;

        if author_kind == ActorKind::Member {
            // Mention Links (S03), Body context.
            for target in body.item_mentions() {
                if let Ok((_link, occurrence)) = self.add_mention(
                    ctx,
                    message.id,
                    crate::Endpoint::Item(target),
                    "message",
                    crate::AnchorContext::Body,
                ) {
                    message.occurrence_ids.push(occurrence.id);
                }
                // Channel Sharing derivation: the mentioned Item
                // is shared with the space at Viewer level.
                let _ = self.place_item_in_space(
                    ctx,
                    space.space_id,
                    target,
                    crate::AccessLevel::Viewer,
                );
            }
            for person in body.member_mentions() {
                if self.is_registered_agent(ctx.workspace_id, person)? {
                    // An Agent mention is a Person Reference whose
                    // target holds no Membership, so it is written
                    // directly rather than through the member
                    // mention path.
                    let (link, occurrence) = self.write_agent_reference(ctx, message.id, person)?;
                    message.occurrence_ids.push(occurrence.id);
                    let _ = link;
                    self.open_agent_session(ctx, space, &message, person)?;
                } else if let Ok((_link, occurrence)) = self.add_mention(
                    ctx,
                    message.id,
                    crate::Endpoint::Member(person),
                    "message",
                    crate::AnchorContext::Body,
                ) {
                    message.occurrence_ids.push(occurrence.id);
                }
            }
        }
        // Attachment completion (S07): an Attachment Link from
        // the Message to each File.
        for file_id in &spec.attachments {
            let _ = self.create_structural_link(
                ctx,
                crate::LinkKind::Attachment,
                crate::Endpoint::Item(message.id),
                crate::Endpoint::Item(*file_id),
            );
        }
        if !message.occurrence_ids.is_empty() {
            self.save(coll::MESSAGES, &message.id.to_hex(), &message)?;
        }

        // The author has always seen their own Message.
        if let Some(mut participant) = self.msg_participant(space.space_id, author_id)? {
            if participant.read_position < position {
                participant.read_position = position;
            }
            participant.viewed_at = Some(now);
            self.save_msg_participant(&participant)?;
        }

        self.emit(
            ctx.workspace_id,
            "messaging.message_accepted",
            Some(author_id),
            serde_json::json!({
                "space_id": space.space_id.to_hex(),
                "message_id": message.id.to_hex(),
                "position": position,
                "thread_root": root.map(|r| r.to_hex()),
            }),
        )?;

        self.intake_inbox(ctx, space, &message)?;
        Ok(message)
    }

    /// A Person Reference Link + occurrence for an Agent target,
    /// written directly because the member-mention path requires
    /// a Membership the Agent does not hold.
    fn write_agent_reference(
        &self,
        ctx: &ActorContext,
        source_item_id: crate::Id,
        agent_id: crate::Id,
    ) -> DomainResult<(crate::Link, crate::Occurrence)> {
        let source = crate::Endpoint::Item(source_item_id);
        let target = crate::Endpoint::Member(agent_id);
        let links: Vec<crate::Link> = self.scan(coll::LINKS, "")?;
        let link = match links.into_iter().find(|l| {
            l.workspace_id == ctx.workspace_id
                && l.kind == crate::LinkKind::PersonReference
                && l.source == source
                && l.target == target
                && l.state != crate::LinkState::Ended
        }) {
            Some(link) => link,
            None => {
                let link = crate::Link {
                    id: self.new_id(),
                    workspace_id: ctx.workspace_id,
                    kind: crate::LinkKind::PersonReference,
                    source,
                    target,
                    state: crate::LinkState::Live,
                    structural_backing: 0,
                    created_at: self.now(),
                };
                self.save(coll::LINKS, &link.id.to_hex(), &link)?;
                link
            }
        };
        let occurrence = crate::Occurrence {
            id: self.new_id(),
            link_id: link.id,
            source_item_id,
            anchor: "message".to_string(),
            context: crate::AnchorContext::Body,
            state: crate::LinkState::Live,
            created_at: self.now(),
        };
        self.save(coll::OCCURRENCES, &occurrence.id.to_hex(), &occurrence)?;
        Ok((link, occurrence))
    }

    /// Mentioning an Agent opens a session Thread on the Message:
    /// a record binding the Agent to the Thread rooted at the
    /// mentioning Message (or its root, when the mention itself
    /// is a reply). Mechanics and record only.
    fn open_agent_session(
        &self,
        ctx: &ActorContext,
        space: &MessagingSpace,
        message: &Message,
        agent_id: crate::Id,
    ) -> DomainResult<AgentMsgSession> {
        let root_id = message.thread_root.unwrap_or(message.id);
        let existing: Vec<AgentMsgSession> = self.scan(coll::MSG_AGENT_SESSIONS, "")?;
        if let Some(found) = existing
            .into_iter()
            .find(|s| s.root_message_id == root_id && s.agent_id == agent_id && s.state == "Open")
        {
            return Ok(found);
        }
        // The Agent joins the space if it is not already a
        // Participant, so its Thread replies are ordinary
        // Messages in the space.
        if self.msg_participant(space.space_id, agent_id)?.is_none() {
            self.add_participant_record(space.space_id, agent_id, ActorKind::Agent)?;
        }
        let session = AgentMsgSession {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            space_id: space.space_id,
            root_message_id: root_id,
            agent_id,
            opened_by: ctx.user_id,
            state: "Open".to_string(),
            created_at: self.now(),
        };
        self.save(coll::MSG_AGENT_SESSIONS, &session.id.to_hex(), &session)?;
        self.emit(
            ctx.workspace_id,
            "messaging.agent_session_opened",
            Some(ctx.user_id),
            serde_json::json!({
                "space_id": space.space_id.to_hex(),
                "root_message_id": root_id.to_hex(),
                "agent_id": agent_id.to_hex(),
            }),
        )?;
        Ok(session)
    }

    pub fn agent_sessions_for(
        &self,
        ctx: &ActorContext,
        root_message_id: crate::Id,
    ) -> DomainResult<Vec<AgentMsgSession>> {
        let message = self
            .message_by_id(root_message_id)?
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        self.require_member_participant(ctx, message.space_id)?;
        let all: Vec<AgentMsgSession> = self.scan(coll::MSG_AGENT_SESSIONS, "")?;
        Ok(all
            .into_iter()
            .filter(|s| s.workspace_id == ctx.workspace_id && s.root_message_id == root_message_id)
            .collect())
    }

    /// S05 intake for one accepted Message, under the Priority
    /// Classification rule stated at the head of this module and
    /// each recipient's Notification Preference.
    fn intake_inbox(
        &self,
        ctx: &ActorContext,
        space: &MessagingSpace,
        message: &Message,
    ) -> DomainResult<()> {
        let mentioned = message.body.member_mentions();
        // Thread participants: the root's author, prior
        // repliers, and Members mentioned in the Thread.
        let mut thread_people: Vec<crate::Id> = Vec::new();
        if let Some(root_id) = message.thread_root {
            if let Some(root_message) = self.message_by_id(root_id)? {
                thread_people.push(root_message.author_id);
                for person in root_message.body.member_mentions() {
                    thread_people.push(person);
                }
            }
            for reply in self.replies_of(root_id)? {
                if reply.id != message.id {
                    thread_people.push(reply.author_id);
                    for person in reply.body.member_mentions() {
                        thread_people.push(person);
                    }
                }
            }
        }
        let participants = self.active_participants_of(space.space_id)?;
        for participant in participants {
            if participant.actor_id == message.author_id || participant.kind != ActorKind::Member {
                continue;
            }
            let is_mentioned = mentioned.contains(&participant.actor_id);
            if is_mentioned {
                // A direct Mention Entry is never suppressed by
                // Muted, and survives every preference level.
                let seq = self.emit(
                    ctx.workspace_id,
                    "messaging.mention",
                    Some(message.author_id),
                    serde_json::json!({
                        "message_id": message.id.to_hex(),
                        "member_id": participant.actor_id.to_hex(),
                    }),
                )?;
                self.raise_inbox_entry(
                    ctx.workspace_id,
                    participant.actor_id,
                    message.id,
                    crate::InboxReason::Mention,
                    &message.author_id.to_hex(),
                    seq,
                )?;
                continue;
            }
            let activity_eligible = match space.kind {
                MsgSpaceKind::DirectMessage
                | MsgSpaceKind::GroupConversation
                | MsgSpaceKind::AgentConversation => true,
                MsgSpaceKind::Channel => {
                    // Channel activity surfaces only through
                    // Thread participation; ordinary Channel
                    // traffic raises no Entry.
                    message.thread_root.is_some() && thread_people.contains(&participant.actor_id)
                }
            };
            if !activity_eligible {
                continue;
            }
            match participant.preference {
                NotificationPreference::MentionsOnly | NotificationPreference::Muted => {
                    continue;
                }
                NotificationPreference::AllActivity | NotificationPreference::Snoozed => {}
            }
            let seq = self.emit(
                ctx.workspace_id,
                "messaging.conversation_activity",
                Some(message.author_id),
                serde_json::json!({
                    "message_id": message.id.to_hex(),
                    "member_id": participant.actor_id.to_hex(),
                }),
            )?;
            self.raise_inbox_entry(
                ctx.workspace_id,
                participant.actor_id,
                message.id,
                crate::InboxReason::ConversationActivity,
                &message.author_id.to_hex(),
                seq,
            )?;
        }
        Ok(())
    }

    // ------------------------------------------------- edit / delete

    /// Edit a Message (author only). The edited Message carries
    /// an edited indication; prior content is retained for the
    /// author and audit only, never exposed to others.
    pub fn edit_message(
        &self,
        ctx: &ActorContext,
        message_id: crate::Id,
        new_body: RichText,
    ) -> DomainResult<Message> {
        let mut message = self
            .message_by_id(message_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        if message.author_id != ctx.user_id || message.author_kind != ActorKind::Member {
            return Err(DomainError::unauthorised(
                "only the author may edit a message",
            ));
        }
        if message.deleted {
            return Err(DomainError::conflict("a deleted message cannot be edited"));
        }
        let space = self.require_messaging_space(ctx, message.space_id)?;
        let spec = SendMessage {
            body: new_body,
            thread_root: message.thread_root,
            attachments: message.attachments.clone(),
            composition_id: None,
        };
        let (body, _root) = self.validate_composition(ctx, &space, &spec)?;
        // End the Links the old body sourced, then re-derive
        // from the new body.
        let old_occurrences = std::mem::take(&mut message.occurrence_ids);
        for occurrence_id in old_occurrences {
            let _ = self.remove_occurrence(ctx, occurrence_id);
        }
        message.prior_bodies.push(message.body.clone());
        message.body = body;
        message.edited_at = Some(self.now());
        self.save(coll::MESSAGES, &message.id.to_hex(), &message)?;
        let mut occurrence_ids = Vec::new();
        for target in message.body.item_mentions() {
            if let Ok((_link, occurrence)) = self.add_mention(
                ctx,
                message.id,
                crate::Endpoint::Item(target),
                "message",
                crate::AnchorContext::Body,
            ) {
                occurrence_ids.push(occurrence.id);
            }
            let _ =
                self.place_item_in_space(ctx, message.space_id, target, crate::AccessLevel::Viewer);
        }
        for person in message.body.member_mentions() {
            if self.is_registered_agent(ctx.workspace_id, person)? {
                let (_link, occurrence) = self.write_agent_reference(ctx, message.id, person)?;
                occurrence_ids.push(occurrence.id);
            } else if let Ok((_link, occurrence)) = self.add_mention(
                ctx,
                message.id,
                crate::Endpoint::Member(person),
                "message",
                crate::AnchorContext::Body,
            ) {
                occurrence_ids.push(occurrence.id);
            }
        }
        message.occurrence_ids = occurrence_ids;
        self.save(coll::MESSAGES, &message.id.to_hex(), &message)?;
        self.emit(
            ctx.workspace_id,
            "messaging.message_edited",
            Some(ctx.user_id),
            serde_json::json!({ "message_id": message.id.to_hex() }),
        )?;
        Ok(message)
    }

    /// The prior bodies of a Message, for its author alone.
    pub fn message_prior_bodies(
        &self,
        ctx: &ActorContext,
        message_id: crate::Id,
    ) -> DomainResult<Vec<RichText>> {
        let message = self
            .message_by_id(message_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        if message.author_id != ctx.user_id {
            return Err(DomainError::not_found("message not found"));
        }
        Ok(message.prior_bodies.clone())
    }

    /// Delete a Message (its author, or a Workspace Admin or
    /// Owner). The record becomes a deletion marker: Thread
    /// structure and Reactions are preserved, Links sourced by
    /// the Message end, and its content is gone.
    pub fn delete_message(
        &self,
        ctx: &ActorContext,
        message_id: crate::Id,
    ) -> DomainResult<Message> {
        let mut message = self
            .message_by_id(message_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        let by_author = message.author_id == ctx.user_id;
        if !by_author && ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "only the author or an administrator may delete a message",
            ));
        }
        if message.deleted {
            return Ok(message);
        }
        let old_occurrences = std::mem::take(&mut message.occurrence_ids);
        for occurrence_id in old_occurrences {
            let _ = self.remove_occurrence(ctx, occurrence_id);
        }
        message.body = RichText::default();
        message.deleted = true;
        self.save(coll::MESSAGES, &message.id.to_hex(), &message)?;
        if !by_author {
            self.audit(
                Some(ctx.workspace_id),
                Some(ctx.user_id),
                "messaging.message_deleted",
                "message",
                &message_id.to_hex(),
                "ok",
                None,
                None,
            )?;
        }
        self.emit(
            ctx.workspace_id,
            "messaging.message_deleted",
            Some(ctx.user_id),
            serde_json::json!({ "message_id": message.id.to_hex() }),
        )?;
        Ok(message)
    }

    // ------------------------------------------------------ reactions

    /// Apply or remove a Reaction: one per (Participant,
    /// Message, symbol); re-applying the same symbol toggles it
    /// off. A Reaction creates no Inbox Entry and no Link.
    pub fn toggle_reaction(
        &self,
        ctx: &ActorContext,
        message_id: crate::Id,
        symbol: &str,
    ) -> DomainResult<bool> {
        if !REACTION_SYMBOLS.contains(&symbol) {
            return Err(DomainError::validation("unrecognised reaction symbol"));
        }
        let message = self
            .message_by_id(message_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        self.require_member_participant(ctx, message.space_id)?;
        if message.deleted {
            return Err(DomainError::validation("cannot react to a deleted message"));
        }
        let key = reaction_key(message_id, ctx.user_id, symbol);
        let existing: Option<Reaction> = self.load(coll::MSG_REACTIONS, &key)?;
        if existing.is_some() {
            self.delete_record(coll::MSG_REACTIONS, &key)?;
            self.emit(
                ctx.workspace_id,
                "messaging.reaction_removed",
                Some(ctx.user_id),
                serde_json::json!({
                    "message_id": message_id.to_hex(),
                    "symbol": symbol,
                }),
            )?;
            return Ok(false);
        }
        let reaction = Reaction {
            message_id,
            space_id: message.space_id,
            actor_id: ctx.user_id,
            symbol: symbol.to_string(),
            created_at: self.now(),
        };
        self.save(coll::MSG_REACTIONS, &key, &reaction)?;
        self.emit(
            ctx.workspace_id,
            "messaging.reaction_added",
            Some(ctx.user_id),
            serde_json::json!({
                "message_id": message_id.to_hex(),
                "symbol": symbol,
            }),
        )?;
        Ok(true)
    }

    pub fn reaction_summaries(
        &self,
        ctx: &ActorContext,
        message_id: crate::Id,
    ) -> DomainResult<Vec<ReactionSummary>> {
        let message = self
            .message_by_id(message_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        self.require_member_participant(ctx, message.space_id)?;
        self.summaries_for(message_id, ctx.user_id)
    }

    fn summaries_for(
        &self,
        message_id: crate::Id,
        viewer: crate::Id,
    ) -> DomainResult<Vec<ReactionSummary>> {
        let all: Vec<Reaction> = self.scan(coll::MSG_REACTIONS, "")?;
        let mut summaries: Vec<ReactionSummary> = Vec::new();
        for reaction in all.into_iter().filter(|r| r.message_id == message_id) {
            match summaries.iter_mut().find(|s| s.symbol == reaction.symbol) {
                Some(summary) => {
                    summary.count += 1;
                    summary.actor_ids.push(reaction.actor_id);
                    if reaction.actor_id == viewer {
                        summary.mine = true;
                    }
                }
                None => summaries.push(ReactionSummary {
                    mine: reaction.actor_id == viewer,
                    symbol: reaction.symbol,
                    count: 1,
                    actor_ids: vec![reaction.actor_id],
                }),
            }
        }
        summaries.sort_by(|a, b| a.symbol.cmp(&b.symbol));
        Ok(summaries)
    }

    // --------------------------------------------------------- reading

    fn view_for(&self, message: Message, viewer: crate::Id) -> DomainResult<MessageView> {
        let replies = if message.thread_root.is_none() {
            self.replies_of(message.id)?
        } else {
            Vec::new()
        };
        let reply_count = replies.len();
        let inline_replies: Vec<Message> =
            replies.iter().take(COLLAPSE_THRESHOLD).cloned().collect();
        let collapsed_count = reply_count.saturating_sub(COLLAPSE_THRESHOLD);
        let reactions = self.summaries_for(message.id, viewer)?;
        Ok(MessageView {
            message,
            reply_count,
            inline_replies,
            collapsed_count,
            reactions,
        })
    }

    /// Channel history: pages of twenty-five Messages in total
    /// order, with a cursor for older batches.
    pub fn list_history(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        cursor: Option<u64>,
    ) -> DomainResult<HistoryPage> {
        self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)?;
        let all = self.messages_in_space(space_id)?;
        let eligible: Vec<Message> = match cursor {
            Some(before) => all.into_iter().filter(|m| m.position < before).collect(),
            None => all,
        };
        let start = eligible.len().saturating_sub(HISTORY_PAGE_SIZE);
        let page: Vec<Message> = eligible[start..].to_vec();
        let next_cursor = if start > 0 {
            page.first().map(|m| m.position)
        } else {
            None
        };
        let mut views = Vec::new();
        for message in page {
            views.push(self.view_for(message, ctx.user_id)?);
        }
        Ok(HistoryPage {
            messages: views,
            next_cursor,
        })
    }

    /// History for a Guest, under their Participation alone.
    pub fn list_guest_history(
        &self,
        participation_id: crate::Id,
        space_id: crate::Id,
        cursor: Option<u64>,
    ) -> DomainResult<HistoryPage> {
        let participant = self
            .msg_participant(space_id, participation_id)?
            .filter(|p| p.kind == ActorKind::Guest && p.state == crate::ParticipantState::Active)
            .ok_or_else(|| DomainError::not_found("space not found"))?;
        let _ = participant;
        let all = self.messages_in_space(space_id)?;
        let eligible: Vec<Message> = match cursor {
            Some(before) => all.into_iter().filter(|m| m.position < before).collect(),
            None => all,
        };
        let start = eligible.len().saturating_sub(HISTORY_PAGE_SIZE);
        let page: Vec<Message> = eligible[start..].to_vec();
        let next_cursor = if start > 0 {
            page.first().map(|m| m.position)
        } else {
            None
        };
        let mut views = Vec::new();
        for message in page {
            views.push(self.view_for(message, participation_id)?);
        }
        Ok(HistoryPage {
            messages: views,
            next_cursor,
        })
    }

    /// A full Thread read returns every reply, in Thread order.
    pub fn get_thread(
        &self,
        ctx: &ActorContext,
        root_message_id: crate::Id,
    ) -> DomainResult<ThreadView> {
        let root = self
            .message_by_id(root_message_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        self.require_member_participant(ctx, root.space_id)?;
        let root_id = root.thread_root.unwrap_or(root.id);
        let root = if root_id == root.id {
            root
        } else {
            self.message_by_id(root_id)?
                .ok_or_else(|| DomainError::not_found("message not found"))?
        };
        let replies = self.replies_of(root_id)?;
        Ok(ThreadView { root, replies })
    }

    pub fn get_message_view(
        &self,
        ctx: &ActorContext,
        message_id: crate::Id,
    ) -> DomainResult<MessageView> {
        let message = self
            .message_by_id(message_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        self.require_member_participant(ctx, message.space_id)?;
        self.view_for(message, ctx.user_id)
    }

    // ----------------------------------------------------- read state

    /// Unread Messages for the context's Member in one space:
    /// Messages after their Read Position, not authored by them.
    /// Thread replies count toward the space's unread state.
    pub fn unread_count(&self, ctx: &ActorContext, space_id: crate::Id) -> DomainResult<usize> {
        let participant = self.require_member_participant(ctx, space_id)?;
        let messages = self.messages_in_space(space_id)?;
        Ok(messages
            .iter()
            .filter(|m| m.position > participant.read_position && m.author_id != ctx.user_id)
            .count())
    }

    /// The Member's own Participant record for a space — the
    /// only surface that returns their viewed-at timestamp.
    pub fn my_participation(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
    ) -> DomainResult<MsgParticipant> {
        self.require_messaging_space(ctx, space_id)?;
        self.require_member_participant(ctx, space_id)
    }

    /// Mark a space read: advance the Read Position and resolve
    /// the covered Conversation Activity and Mention Entries
    /// (S05 rule 6). Returns the new Read Position.
    pub fn mark_space_read(&self, ctx: &ActorContext, space_id: crate::Id) -> DomainResult<u64> {
        self.require_messaging_space(ctx, space_id)?;
        let mut participant = self.require_member_participant(ctx, space_id)?;
        let messages = self.messages_in_space(space_id)?;
        let latest = messages.last().map(|m| m.position).unwrap_or(0);
        participant.read_position = latest;
        participant.viewed_at = Some(self.now());
        self.save_msg_participant(&participant)?;
        // Resolve covered Entries: every Entry of this Member
        // whose target is a Message of this space at or before
        // the new position.
        let covered: Vec<crate::Id> = messages
            .iter()
            .filter(|m| m.position <= latest)
            .map(|m| m.id)
            .collect();
        for target in covered {
            self.resolve_inbox_reason(
                ctx.workspace_id,
                ctx.user_id,
                target,
                crate::InboxReason::Mention,
                None,
            )?;
            self.resolve_inbox_reason(
                ctx.workspace_id,
                ctx.user_id,
                target,
                crate::InboxReason::ConversationActivity,
                None,
            )?;
        }
        self.emit(
            ctx.workspace_id,
            "messaging.space_read",
            Some(ctx.user_id),
            serde_json::json!({
                "space_id": space_id.to_hex(),
                "position": latest,
            }),
        )?;
        Ok(latest)
    }

    /// Mark a space unread: with a Message, the Read Position
    /// moves to just before it; without one, to just before the
    /// latest Message.
    pub fn mark_space_unread(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        at_message: Option<crate::Id>,
    ) -> DomainResult<u64> {
        self.require_messaging_space(ctx, space_id)?;
        let mut participant = self.require_member_participant(ctx, space_id)?;
        let target_position = match at_message {
            Some(message_id) => {
                let message = self
                    .message_by_id(message_id)?
                    .filter(|m| m.space_id == space_id)
                    .ok_or_else(|| DomainError::not_found("message not found"))?;
                message.position
            }
            None => {
                let messages = self.messages_in_space(space_id)?;
                messages.last().map(|m| m.position).unwrap_or(0)
            }
        };
        participant.read_position = target_position.saturating_sub(1);
        self.save_msg_participant(&participant)?;
        Ok(participant.read_position)
    }

    /// Set the Notification Preference for a space: exactly All
    /// activity, Mentions only, Muted, or Snoozed (until a chosen
    /// time; the space's Items stay visible in the Inbox).
    pub fn set_notification_preference(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        preference: NotificationPreference,
        snooze_until: Option<i64>,
    ) -> DomainResult<MsgParticipant> {
        self.require_messaging_space(ctx, space_id)?;
        let mut participant = self.require_member_participant(ctx, space_id)?;
        if preference == NotificationPreference::Snoozed {
            match snooze_until {
                Some(until) if until > self.now() => {}
                _ => {
                    return Err(DomainError::validation(
                        "a snoozed preference needs a future wake time",
                    ))
                }
            }
        }
        participant.preference = preference;
        participant.snooze_until = if preference == NotificationPreference::Snoozed {
            snooze_until
        } else {
            None
        };
        self.save_msg_participant(&participant)?;
        self.emit(
            ctx.workspace_id,
            "messaging.preference_changed",
            Some(ctx.user_id),
            serde_json::json!({
                "space_id": space_id.to_hex(),
                "preference": format!("{preference:?}"),
            }),
        )?;
        Ok(participant)
    }

    // -------------------------------------------------- task creation

    /// Create a Task from a Message: the Task is born with an
    /// Origin Link to the Message, and the Message's backlinks
    /// show the connection.
    pub fn create_task_from_message(
        &self,
        ctx: &ActorContext,
        message_id: crate::Id,
        title: &str,
    ) -> DomainResult<Task> {
        let message = self
            .message_by_id(message_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        self.require_member_participant(ctx, message.space_id)?;
        if message.deleted {
            return Err(DomainError::validation(
                "cannot create a task from a deleted message",
            ));
        }
        self.create_task(
            ctx,
            CreateTask {
                title: title.to_string(),
                description: RichText::from_plain(&message.visible_text()),
                origin: Some(OriginLink {
                    kind: OriginKind::Message,
                    target_item_id: Some(message.id),
                }),
                team_context: true,
                ..CreateTask::default()
            },
        )
    }
}

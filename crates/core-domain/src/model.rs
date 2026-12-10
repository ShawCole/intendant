//! Record types for the domain. Records are serialised as JSON behind
//! the persistence boundary; field names here are the domain's own and
//! carry no wire meaning (the protocol crate owns the wire shape).

use crate::foundation::Id;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- S01

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub enum UserState {
    Active,
    Suspended,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct UserAccount {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: Id,
    /// Normalised sign-in address (trimmed, case-folded).
    pub email: String,
    pub display_name: String,
    pub state: UserState,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

/// The three workspace roles, exactly: Member, Admin, Owner. Role
/// changes are Owner-only; a workspace must always have an Owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Role {
    Member,
    Admin,
    Owner,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: Id,
    pub name: String,
    pub created_by: Id,
    pub created_at: i64,
}

/// Per-workspace policy data, stored separately from the workspace
/// record so later layers (branding inheritance, entitlements) extend
/// policy without touching membership.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspacePolicy {
    pub workspace_id: Id,
    /// Whether ordinary Members may send invitations.
    pub members_can_invite: bool,
    /// Domain-join: addresses of `domain_join_domain` receive a
    /// Membership directly at sign-in while the toggle is on.
    pub domain_join_enabled: bool,
    pub domain_join_domain: String,
    /// Whether ordinary Members may create and edit property
    /// definitions. Observed default: open.
    pub definition_management_open: bool,
    pub branding: Branding,
}

/// Branding basics, stored as workspace policy data the shell renders;
/// never hard-coded in the shell.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Branding {
    /// An uploaded file identifier used as the workspace mark, if any;
    /// otherwise the shell renders an initial-based mark.
    pub icon_file_id: Option<Id>,
    /// One accent colour, as a CSS hex value such as "#3366cc".
    pub accent_colour: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MembershipState {
    Active,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MembershipSource {
    Creator,
    Invitation,
    DomainJoin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Membership {
    pub id: Id,
    pub workspace_id: Id,
    pub user_id: Id,
    pub role: Role,
    pub state: MembershipState,
    pub source: MembershipSource,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvitationState {
    Pending,
    Accepted,
    Expired,
    Revoked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invitation {
    pub id: Id,
    pub workspace_id: Id,
    pub email: String,
    pub role: Role,
    pub state: InvitationState,
    pub invited_by: Id,
    pub created_at: i64,
    pub expires_at: i64,
    pub accepted_membership_id: Option<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: Id,
    pub user_id: Id,
    pub created_at: i64,
    pub last_seen_at: i64,
    pub revoked: bool,
}

/// A short-lived access token. Only its hash is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessToken {
    pub session_id: Id,
    pub user_id: Id,
    pub issued_at: i64,
    pub expires_at: i64,
}

/// A rotating refresh token. Only its hash is stored; a token is
/// single-use, and presenting a used token revokes the session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshToken {
    pub session_id: Id,
    pub user_id: Id,
    pub issued_at: i64,
    pub expires_at: i64,
    pub used: bool,
}

/// An outstanding email one-time sign-in code. Only its hash is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignInCode {
    pub email: String,
    pub code_hash: String,
    pub issued_at: i64,
    pub expires_at: i64,
    pub attempts: u32,
    pub consumed: bool,
}

/// Proof that a member re-authenticated recently (a fresh sign-in
/// factor), required before destructive or role-changing acts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReauthGrant {
    pub user_id: Id,
    pub issued_at: i64,
    pub expires_at: i64,
}

/// A guest's scoped entry record. A guest has no membership and no
/// role; the record binds participation to exactly one scope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuestParticipation {
    pub id: Id,
    /// Scope kind, for example "booking" or "meeting".
    pub scope_kind: String,
    /// The scoped object the participation is bound to.
    pub scope_ref: Id,
    /// The principal whose scope this is (for example the host of a
    /// booking). A reference bound to one principal validates against
    /// no other.
    pub bound_principal: Id,
    pub created_at: i64,
    pub revoked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExternalIdentityState {
    Connected,
    Error,
    Revoked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectedIdentity {
    pub id: Id,
    pub user_id: Id,
    pub provider: String,
    pub external_account: String,
    pub full_sync_scope: bool,
    pub state: ExternalIdentityState,
    pub created_at: i64,
}

// ------------------------------------------------------------- Items

/// The Item substrate: every addressable thing in a workspace is an
/// Item with a stable identifier, a type from the registry, an owner,
/// and creation/modification facts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: Id,
    pub workspace_id: Id,
    pub item_type: String,
    pub owner_id: Id,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted: bool,
}

// ---------------------------------------------------------------- S02

/// Access levels, ordered: Viewer < Commenter < Editor < Owner.
/// The most permissive applicable grant wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AccessLevel {
    Viewer,
    Commenter,
    Editor,
    Owner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Grantee {
    User(Id),
    Space(Id),
    PublicLink(Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GrantState {
    Active,
    Revoked,
}

/// A direct sharing grant on one Item.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Grant {
    pub id: Id,
    pub workspace_id: Id,
    pub item_id: Id,
    pub grantee: Grantee,
    pub level: AccessLevel,
    pub state: GrantState,
    pub created_by: Id,
    pub created_at: i64,
}

/// A public link: a bearer capability for read-only access by a person
/// with no account. Only the token's hash is stored; regeneration
/// invalidates the old value immediately.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicLink {
    pub id: Id,
    pub workspace_id: Id,
    pub item_id: Id,
    pub token_hash: String,
    pub state: GrantState,
    pub created_by: Id,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpaceKind {
    Team,
    Private,
    Direct,
}

/// A conversation space's identity, visibility kind, and membership.
/// The kind is fixed at creation: no team-to-private conversion exists.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Space {
    pub id: Id,
    pub workspace_id: Id,
    pub kind: SpaceKind,
    pub name: String,
    pub created_by: Id,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParticipantState {
    Active,
    Left,
    Removed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceParticipant {
    pub space_id: Id,
    pub user_id: Id,
    pub state: ParticipantState,
    pub joined_at: i64,
}

/// An Item placed into a space (the channel-sharing backing record).
/// Derived access is computed from this record and current space
/// membership at request time, so leaving a space ends the derived
/// access immediately.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceItem {
    pub space_id: Id,
    pub item_id: Id,
    pub level: AccessLevel,
    pub placed_by: Id,
    pub created_at: i64,
}

// ---------------------------------------------------------------- S03

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkKind {
    Mention,
    Origin,
    Relation,
    Embedding,
    Attachment,
    PersonReference,
    SpaceReference,
    DateReference,
    Association,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Endpoint {
    Item(Id),
    Member(Id),
    Space(Id),
    /// A date reference resolves at creation to an absolute instant
    /// and never re-resolves.
    Date(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkState {
    Live,
    Ended,
    Broken,
}

/// A Link: one stored bidirectional association. It lives while at
/// least one backing occurrence or structural record is live.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub id: Id,
    pub workspace_id: Id,
    pub kind: LinkKind,
    pub source: Endpoint,
    pub target: Endpoint,
    pub state: LinkState,
    pub structural_backing: u32,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnchorContext {
    /// Mention inside body content: produces no inbox entry.
    Body,
    /// Mention inside a comment: produces an inbox entry for a
    /// mentioned member who can open the source.
    Comment,
}

/// One occurrence backing a Link: an anchor into the source's content.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Occurrence {
    pub id: Id,
    pub link_id: Id,
    pub source_item_id: Id,
    /// Opaque anchor into the source item's content.
    pub anchor: String,
    pub context: AnchorContext,
    pub state: LinkState,
    pub created_at: i64,
}

// ---------------------------------------------------------------- S06

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValueType {
    Text,
    Number,
    Date,
    DateTime,
    SingleChoice,
    MultipleChoice,
    Person,
    ItemReference,
    TrueOrFalse,
    FileReference,
    Formula,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cardinality {
    Single,
    Multiple,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefinitionScope {
    Database,
    Project,
    ItemType,
    Workspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefinitionState {
    Draft,
    Active,
    Deleted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChoiceOption {
    pub id: String,
    pub label: String,
}

/// A property value. Choice values hold option identifiers; Person,
/// ItemReference, and FileReference hold identifiers of their targets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum Value {
    Text(String),
    Number(f64),
    /// ISO calendar date, "YYYY-MM-DD".
    Date(String),
    /// Millis since the Unix epoch.
    DateTime(i64),
    Choice(Vec<String>),
    Person(Vec<Id>),
    ItemRef(Vec<Id>),
    Bool(bool),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyDefinition {
    pub id: Id,
    pub workspace_id: Id,
    pub name: String,
    pub value_type: ValueType,
    pub cardinality: Cardinality,
    pub required: bool,
    pub default: Option<Value>,
    pub options: Vec<ChoiceOption>,
    pub scope: DefinitionScope,
    /// What the scope binds to: an item type name, or a database /
    /// project identifier rendered as text.
    pub scope_ref: String,
    pub state: DefinitionState,
    /// Built-in definitions are supplied by the system for an item
    /// type and cannot be deleted.
    pub built_in: bool,
    pub created_by: Id,
    pub created_at: i64,
    /// Text ceiling for Text definitions (characters).
    pub text_ceiling: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyHistoryEntry {
    pub item_id: Id,
    pub definition_id: Id,
    pub actor_id: Id,
    pub at: i64,
    pub seq: u64,
    /// The value after the write; None records a clearing.
    pub value_after: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: Id,
    pub workspace_id: Id,
    /// Normalised form: trimmed and case-folded. Unique per workspace.
    pub normalised: String,
    /// Display label as first written.
    pub label: String,
    pub created_by: Id,
    pub created_at: i64,
}

// ---------------------------------------------------------------- S07

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub enum FileOrigin {
    DirectUpload,
    MailAttachment,
    ConversationAttachment,
    Import,
    AgentCreated,
    SystemGenerated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub enum FileState {
    Staged,
    Processing,
    Ready,
    ProcessingFailed,
    Quarantined,
    Deleted,
    Purged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct FileRecord {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub item_id: Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: Id,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub folder_id: Option<Id>,
    pub origin: FileOrigin,
    pub state: FileState,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size: u64,
    /// SHA-256 of the content, hex encoded.
    pub fingerprint: String,
    /// Content version; advances when the stored content changes.
    pub version: u32,
    pub blob_id: String,
    pub content_type: String,
    pub extracted_text: Option<String>,
    pub extraction_failed: bool,
    pub preview_available: bool,
    /// Set when the file was extracted from a source item: the source
    /// and the attachment position within it. The pair is unique.
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub source_item_id: Option<Id>,
    pub source_position: Option<u32>,
    /// While true and the file has no grants of its own, its sharing
    /// is exactly its source's sharing.
    pub inherits_source_sharing: bool,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub deleted_at: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    pub id: Id,
    pub workspace_id: Id,
    pub name: String,
    pub parent_id: Option<Id>,
    pub owner_id: Id,
    pub created_at: i64,
}

/// A chunked, resumable upload in progress. No partial file is visible
/// in any collection while an upload is incomplete.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadSession {
    pub id: Id,
    pub workspace_id: Id,
    pub uploader_id: Id,
    pub name: String,
    pub folder_id: Option<Id>,
    /// The media type declared at upload start, carried to the
    /// file record on completion.
    pub content_type: String,
    pub declared_size: u64,
    pub received_bytes: u64,
    pub blob_id: String,
    pub created_at: i64,
    pub completed: bool,
}

// ---------------------------------------------------------------- S05

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InboxReason {
    MailReceived,
    ConversationActivity,
    Mention,
    TaskAssignment,
    AgentResponse,
    Share,
    CallOutcome,
    CodeChangeOutcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReasonInstance {
    pub reason: InboxReason,
    pub at: i64,
    /// The event sequence that produced this reason.
    pub event_seq: u64,
    /// Whether the underlying work is still live (a share not yet
    /// revoked, a mention occurrence not yet removed).
    pub live: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub enum TriageState {
    Pending,
    Done,
    Snoozed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub enum SeenState {
    Unseen,
    Seen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Classification {
    Signal,
    Noise,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxEntry {
    pub id: Id,
    pub workspace_id: Id,
    pub member_id: Id,
    pub target_item_id: Id,
    pub reasons: Vec<ReasonInstance>,
    pub triage: TriageState,
    pub seen: SeenState,
    pub snooze_wake_at: Option<i64>,
    /// The entry's priority classification: decided at creation by
    /// the member's rules, else the Signal default; changed only by
    /// the member's manual reclassification.
    pub classification: Classification,
    /// When the entry last entered Done (member- or system-caused);
    /// the Done view orders by it.
    pub handled_at: Option<i64>,
    pub activity_at: i64,
    /// Source key used by classification rules: an address for
    /// mail-shaped sources, otherwise the acting member's identifier.
    pub source_key: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleKind {
    Address,
    Domain,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassificationRule {
    pub id: Id,
    pub workspace_id: Id,
    pub member_id: Id,
    pub kind: RuleKind,
    pub pattern: String,
    pub effect: Classification,
    pub created_at: i64,
}

// ------------------------------------------------------- audit/events

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub seq: u64,
    pub workspace_id: Option<Id>,
    pub actor_id: Option<Id>,
    pub act: String,
    pub object_type: String,
    pub object_id: String,
    pub outcome: String,
    pub at: i64,
    /// Prior and new values for policy-style change chains.
    pub prior_value: Option<String>,
    pub new_value: Option<String>,
}

/// A domain event. Declared events are the only way subsystems feed
/// each other: search indexing, inbox intake, and sharing derivation
/// all consume this log.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DomainEvent {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub seq: u64,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: Id,
    pub kind: String,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub actor_id: Option<Id>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub at: i64,
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub data: serde_json::Value,
}

// ---------------------------------------------------------------- S26

/// A member's shell layout for one workspace on one device class,
/// stored server-side so layout syncs within the device class.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layout {
    pub member_id: Id,
    pub workspace_id: Id,
    pub device_class: String,
    /// Opaque layout document owned by the shell (pane arrangement,
    /// surfaces, focus). The core stores it without interpreting it.
    pub document: serde_json::Value,
    pub updated_at: i64,
}

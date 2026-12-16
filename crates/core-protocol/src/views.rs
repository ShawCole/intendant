//! HTTP response views (D6, 2026-12-09): the wire shape of
//! every JSON response the HTTP transport returns, defined
//! once here as typed structs.
//!
//! Before this module, `http.rs` assembled responses with
//! `serde_json::json!` literals and the TypeScript client
//! mirrored the shapes by hand. That mirror drifted twice
//! (ledger 222: the currency wire shape; ledger 223: the
//! relation render entries), both times discovered live
//! rather than at build time. Now the transport serialises
//! these structs, the TypeScript types are generated from
//! them (ts-rs, exported to the UI's `api-types.ts`, with a
//! drift gate in `scripts/check.sh`), and a shape change
//! breaks a build instead of shipping silently.
//!
//! Field names and value shapes reproduce the pre-D6 wire
//! exactly; the golden-response diff in the D6 working notes
//! is the evidence. Where a response embeds a domain type
//! directly, the envelope field carries that domain type —
//! its serde shape is its own single definition. Two fields
//! stay `serde_json::Value` deliberately, each marked at its
//! site: row cell values are already typed by the domain's
//! `CellValue` (the view map is its serialisation), and the
//! sync poll's events belong to the sync crate, which this
//! crate may not depend on.

use serde::{Deserialize, Serialize};

use crate::ProtocolError;
use intendant_core_domain::agents::{
    AgentSession, AgentStandingApproval, ApprovalRequest, GateClass, Persona, PlannedCall,
    TranscriptEntry,
};
use intendant_core_domain::databases::{
    FieldDefinition, ObjectDefinition, RowView as DomainRowView, SelectOption, ViewResult,
};
use intendant_core_domain::documents::{
    CommentAnchor, DocComment as DocumentComment, DocumentRecord, DocumentVersion,
    EmbeddedResolution,
};
use intendant_core_domain::messaging::{Message, MessageView as DomainMessageView, MessagingSpace};
use intendant_core_domain::protocol::ProtocolCredential;
use intendant_core_domain::routines::{
    Routine, RoutineRun, StandingApproval as RoutineStandingApproval, Trigger,
};
use intendant_core_domain::tasks::{Project, Task};
use std::collections::BTreeMap;

// ----------------------------------------------------------------
// Shared envelopes

/// The error body: `{ "error": { "class", "message" } }` —
/// the protocol's error shape, reused by the HTTP transport.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ErrorResponse {
    pub error: ProtocolError,
}

/// `{ "deleted": true }` and its kin: a single named boolean.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DeletedResponse {
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct OutcomeResponse {
    pub outcome: String,
}

// ----------------------------------------------------------------
// Auth and session

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CodeResponse {
    /// The plaintext code, present only when the deployment's
    /// sign-in delivery mode returns it to the caller (the
    /// development mode). Delivered modes leave this empty.
    pub code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RedeemResponse {
    pub user: intendant_core_domain::UserAccount,
    pub access_token: String,
    pub refresh_token: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub access_expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct WorkspaceCreatedView {
    pub id: String,
    pub name: String,
}

/// The signed-in person's workspaces, for the sign-in picker.
/// Reuses the created view's shape: an id and a display name.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct WorkspaceListView {
    pub workspaces: Vec<WorkspaceCreatedView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SessionView {
    pub user_id: String,
    pub workspace_id: String,
    pub membership_id: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MemberView {
    pub id: String,
    pub user_id: String,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct InvitationView {
    pub id: String,
    pub email: String,
    pub role: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct GrantView {
    pub id: String,
    pub item_id: String,
    pub grantee_user_id: String,
    pub level: String,
    pub state: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PublicLinkView {
    pub id: String,
    pub item_id: String,
    pub state: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ItemSharesResponse {
    pub grants: Vec<GrantView>,
    pub links: Vec<PublicLinkView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PublicLinkCreatedResponse {
    pub link: PublicLinkView,
    /// The bearer token, returned exactly once at creation
    /// or regeneration; only its hash is stored.
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PublicItemView {
    pub id: String,
    pub title: String,
    pub item_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MyInvitationView {
    pub id: String,
    pub workspace_id: String,
    pub workspace_name: String,
    pub role: String,
    pub state: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MembersResponse {
    pub members: Vec<MemberView>,
    pub invitations: Vec<InvitationView>,
}

// ----------------------------------------------------------------
// Databases (S15)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SelectOptionView {
    pub value: String,
    pub label: String,
    pub active: bool,
}

impl From<&SelectOption> for SelectOptionView {
    fn from(option: &SelectOption) -> Self {
        SelectOptionView {
            value: option.value.clone(),
            label: option.label.clone(),
            active: option.active,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct FieldView {
    pub id: String,
    pub name: String,
    pub label: String,
    #[serde(rename = "type")]
    pub field_type: String,
    pub options: Vec<SelectOptionView>,
    pub searchable: bool,
    pub unique: bool,
    pub state: String,
    pub system: bool,
}

impl From<&FieldDefinition> for FieldView {
    fn from(field: &FieldDefinition) -> Self {
        FieldView {
            id: field.id.to_hex(),
            name: field.name.clone(),
            label: field.label.clone(),
            field_type: format!("{:?}", field.field_type),
            options: field.options.iter().map(SelectOptionView::from).collect(),
            searchable: field.searchable,
            unique: field.unique,
            state: format!("{:?}", field.state),
            system: field.system,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DatabaseView {
    pub id: String,
    pub name: String,
    pub label_field_id: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

impl From<&ObjectDefinition> for DatabaseView {
    fn from(object: &ObjectDefinition) -> Self {
        DatabaseView {
            id: object.id.to_hex(),
            name: object.name.clone(),
            label_field_id: object.label_field_id.to_hex(),
            created_at: object.created_at,
        }
    }
}

/// One row of a database view. `values` maps Field hex ids to
/// the domain `CellValue` serialisation (or null); `relations`
/// is the domain's relation-render map serialised as-is —
/// both are typed at the domain layer, and this view carries
/// their serialised form unchanged.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RowView {
    pub id: String,
    pub label: String,
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
    pub values: serde_json::Map<String, serde_json::Value>,
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown[]>"))]
    pub relations: serde_json::Value,
    pub broken_formulas: Vec<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub position: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

impl From<&DomainRowView> for RowView {
    fn from(view: &DomainRowView) -> Self {
        RowView {
            id: view.record.id.to_hex(),
            label: view.label.clone(),
            values: view
                .values
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        serde_json::to_value(v).unwrap_or(serde_json::Value::Null),
                    )
                })
                .collect(),
            relations: serde_json::to_value(&view.relations).unwrap_or(serde_json::Value::Null),
            broken_formulas: view.broken_formulas.iter().map(|f| f.to_hex()).collect(),
            position: view.record.position,
            created_at: view.record.created_at,
            updated_at: view.record.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DatabasesResponse {
    pub databases: Vec<DatabaseView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DatabaseDetailView {
    pub database: DatabaseView,
    pub fields: Vec<FieldView>,
    pub rows: Vec<RowView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ViewCreatedView {
    pub id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ViewGroupView {
    pub group: Option<String>,
    pub row_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ViewEvaluationView {
    pub rows: Vec<RowView>,
    pub groups: Vec<ViewGroupView>,
    pub unscheduled: Vec<String>,
}

impl From<&ViewResult> for ViewEvaluationView {
    fn from(result: &ViewResult) -> Self {
        ViewEvaluationView {
            rows: result.rows.iter().map(RowView::from).collect(),
            groups: result
                .groups
                .iter()
                .map(|(group, ids)| ViewGroupView {
                    group: group.clone(),
                    row_ids: ids.iter().map(|i| i.to_hex()).collect(),
                })
                .collect(),
            unscheduled: result.unscheduled.iter().map(|i| i.to_hex()).collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct QuerySourceRowsView {
    pub source: String,
    pub rows: Vec<RowView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct QueryRunView {
    pub sources: Vec<QuerySourceRowsView>,
    pub inaccessible_sources: Vec<String>,
    pub unavailable_sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct NamedIdView {
    pub id: String,
    pub name: String,
}

// ----------------------------------------------------------------
// Tasks and projects (S12)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct TaskAssigneeView {
    pub actor_id: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct TaskView {
    pub id: String,
    pub title: String,
    pub description_text: String,
    pub status: String,
    pub priority: Option<String>,
    pub assignees: Vec<TaskAssigneeView>,
    pub creator_id: String,
    pub project_id: Option<String>,
    /// The due date as a calendar day ("YYYY-MM-DD"),
    /// when one is set.
    pub due_date: Option<String>,
    /// The due instant in epoch milliseconds (the stated
    /// time, or 09:00 local for a bare date).
    pub due_millis: Option<i64>,
    pub team_shared: bool,
    /// The item a task was created from, when it has an
    /// origin (Phase D: a CRM record's Tasks tab files
    /// its tasks this way).
    pub origin_item_id: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub deleted_at: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

impl From<&Task> for TaskView {
    fn from(task: &Task) -> Self {
        TaskView {
            id: task.id.to_hex(),
            title: task.title.clone(),
            description_text: task.description.plain_text(),
            status: task.status.label().to_string(),
            priority: task.priority.map(|p| p.label().to_string()),
            assignees: task
                .assignees
                .iter()
                .map(|a| TaskAssigneeView {
                    actor_id: a.actor_id.to_hex(),
                    kind: format!("{:?}", a.kind),
                })
                .collect(),
            creator_id: task.creator_id.to_hex(),
            project_id: task.project_id.map(|p| p.to_hex()),
            due_date: task.due_date.as_ref().map(|d| d.date.clone()),
            due_millis: task.due_date.as_ref().and_then(|d| d.effective_millis()),
            team_shared: task.team_shared,
            origin_item_id: task
                .origin
                .as_ref()
                .and_then(|o| o.target_item_id)
                .map(|id| id.to_hex()),
            deleted_at: task.deleted_at,
            created_at: task.created_at,
            updated_at: task.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct TaskGroupView {
    pub label: String,
    pub tasks: Vec<TaskView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct TaskPageView {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total: usize,
    pub groups: Vec<TaskGroupView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ProjectView {
    pub id: String,
    pub name: String,
    pub description_text: String,
    pub status: String,
    pub priority: Option<String>,
    pub creator_id: String,
    pub team_shared: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

impl From<&Project> for ProjectView {
    fn from(project: &Project) -> Self {
        ProjectView {
            id: project.id.to_hex(),
            name: project.name.clone(),
            description_text: project.description.plain_text(),
            status: project.status.label().to_string(),
            priority: project.priority.map(|p| p.label().to_string()),
            creator_id: project.creator_id.to_hex(),
            team_shared: project.team_shared,
            created_at: project.created_at,
            updated_at: project.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ProjectsResponse {
    pub projects: Vec<ProjectView>,
}

/// A discussion comment as the tasks surface renders it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DiscussionCommentView {
    pub id: String,
    pub author_id: String,
    pub text: String,
    pub system_ref: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub edited_at: Option<i64>,
}

/// The files linked to one CRM record (Phase D).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RecordFilesResponse {
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CommentsResponse {
    pub comments: Vec<DiscussionCommentView>,
}

/// The short shape returned when a comment is created.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CreatedCommentView {
    pub id: String,
    pub text: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SkippedItemView {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub index: usize,
    pub text: String,
}

/// The outcome of turning a checklist into tasks (bulk task
/// creation and document checklist conversion share the shape).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ChecklistOutcomeView {
    pub created: Vec<TaskView>,
    pub skipped: Vec<SkippedItemView>,
}

// ----------------------------------------------------------------
// Documents (S13)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ForkedFromView {
    pub document_id: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub version: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DocumentView {
    pub id: String,
    pub name: String,
    pub body_text: String,
    pub folder_id: Option<String>,
    pub owner_id: String,
    pub forked_from: Option<ForkedFromView>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

impl From<&DocumentRecord> for DocumentView {
    fn from(document: &DocumentRecord) -> Self {
        DocumentView {
            id: document.id.to_hex(),
            name: document.name.clone(),
            body_text: document.body.plain_text(),
            folder_id: document.folder_id.map(|f| f.to_hex()),
            owner_id: document.owner_id.to_hex(),
            forked_from: document.forked_from.map(|(src, ord)| ForkedFromView {
                document_id: src.to_hex(),
                version: ord,
            }),
            created_at: document.created_at,
            updated_at: document.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DocumentsResponse {
    pub documents: Vec<DocumentView>,
}

/// An embedded reference inside a read document, resolved
/// against the reader's access: the wire carries a `state`
/// tag, and only the live state carries a summary
/// (non-disclosure: an inaccessible target shows no more
/// than its kind).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum EmbeddedResolutionView {
    Live {
        target_id: String,
        kind: String,
        summary: String,
    },
    Inaccessible {
        target_id: String,
        kind: String,
    },
    Unavailable {
        target_id: String,
        kind: String,
    },
}

impl From<&EmbeddedResolution> for EmbeddedResolutionView {
    fn from(resolution: &EmbeddedResolution) -> Self {
        match resolution {
            EmbeddedResolution::Live {
                target_id,
                kind,
                summary,
            } => EmbeddedResolutionView::Live {
                target_id: target_id.to_hex(),
                kind: format!("{kind:?}"),
                summary: summary.clone(),
            },
            EmbeddedResolution::Inaccessible { target_id, kind } => {
                EmbeddedResolutionView::Inaccessible {
                    target_id: target_id.to_hex(),
                    kind: format!("{kind:?}"),
                }
            }
            EmbeddedResolution::Unavailable { target_id, kind } => {
                EmbeddedResolutionView::Unavailable {
                    target_id: target_id.to_hex(),
                    kind: format!("{kind:?}"),
                }
            }
        }
    }
}

/// A comment in a document's discussion (the read shape —
/// no resolution or anchor, unlike the comments surface).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DocDiscussionView {
    pub id: String,
    pub author_id: String,
    pub text: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DocumentReadView {
    pub document: DocumentView,
    pub embedded: Vec<EmbeddedResolutionView>,
    pub discussion: Vec<DocDiscussionView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommentAnchorView {
    Document,
    Selection {
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        start: usize,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        len: usize,
        detached: bool,
    },
}

impl From<&CommentAnchor> for CommentAnchorView {
    fn from(anchor: &CommentAnchor) -> Self {
        match anchor {
            CommentAnchor::Document => CommentAnchorView::Document,
            CommentAnchor::Selection {
                start,
                len,
                detached,
                ..
            } => CommentAnchorView::Selection {
                start: *start,
                len: *len,
                detached: *detached,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DocumentCommentView {
    pub id: String,
    pub author_id: String,
    pub text: String,
    pub resolved: bool,
    pub anchor: CommentAnchorView,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

impl From<&DocumentComment> for DocumentCommentView {
    fn from(comment: &DocumentComment) -> Self {
        DocumentCommentView {
            id: comment.id.to_hex(),
            author_id: comment.author_id.to_hex(),
            text: comment.body.plain_text(),
            resolved: comment.resolved,
            anchor: CommentAnchorView::from(&comment.anchor),
            created_at: comment.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DocumentCommentsResponse {
    pub comments: Vec<DocumentCommentView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct VersionView {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ordinal: u64,
    pub name: String,
    pub body_text: String,
    pub primary_editor: String,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub restored_from: Option<u64>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

impl From<&DocumentVersion> for VersionView {
    fn from(version: &DocumentVersion) -> Self {
        VersionView {
            ordinal: version.ordinal,
            name: version.name.clone(),
            body_text: version.body.plain_text(),
            primary_editor: version.primary_editor.to_hex(),
            restored_from: version.restored_from,
            created_at: version.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct VersionsResponse {
    pub versions: Vec<VersionView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RestoreResponse {
    pub restored: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ordinal: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub already_current: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MarkdownResponse {
    pub markdown: String,
}

// ----------------------------------------------------------------
// Messaging (S11)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SpaceView {
    pub id: String,
    pub kind: String,
    pub visibility: Option<String>,
    pub name: String,
    pub picture: Option<String>,
    pub archived: bool,
    pub created_by: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    /// Only the "my spaces" list carries the caller's unread
    /// count; everywhere else the key is absent, as before.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub unread_count: Option<usize>,
}

impl From<&MessagingSpace> for SpaceView {
    fn from(space: &MessagingSpace) -> Self {
        SpaceView {
            id: space.space_id.to_hex(),
            kind: format!("{:?}", space.kind),
            visibility: space.visibility.map(|v| format!("{v:?}")),
            name: space.name.clone(),
            picture: space.picture.clone(),
            archived: space.archived,
            created_by: space.created_by.to_hex(),
            created_at: space.created_at,
            unread_count: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SpacesResponse {
    pub spaces: Vec<SpaceView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct InlineReplyView {
    pub id: String,
    pub author_id: String,
    pub text: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub position: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

impl From<&Message> for InlineReplyView {
    fn from(message: &Message) -> Self {
        InlineReplyView {
            id: message.id.to_hex(),
            author_id: message.author_id.to_hex(),
            text: message.visible_text(),
            position: message.position,
            created_at: message.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ReactionView {
    pub symbol: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub count: usize,
    pub mine: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MessageView {
    pub id: String,
    pub space_id: String,
    pub author_id: String,
    pub author_kind: String,
    pub text: String,
    pub thread_root: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub position: u64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub edited_at: Option<i64>,
    pub deleted: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub reply_count: usize,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub collapsed_count: usize,
    pub inline_replies: Vec<InlineReplyView>,
    pub reactions: Vec<ReactionView>,
}

impl From<&DomainMessageView> for MessageView {
    fn from(view: &DomainMessageView) -> Self {
        let message = &view.message;
        MessageView {
            id: message.id.to_hex(),
            space_id: message.space_id.to_hex(),
            author_id: message.author_id.to_hex(),
            author_kind: format!("{:?}", message.author_kind),
            text: message.visible_text(),
            thread_root: message.thread_root.map(|r| r.to_hex()),
            position: message.position,
            edited_at: message.edited_at,
            deleted: message.deleted,
            created_at: message.created_at,
            reply_count: view.reply_count,
            collapsed_count: view.collapsed_count,
            inline_replies: view
                .inline_replies
                .iter()
                .map(InlineReplyView::from)
                .collect(),
            reactions: view
                .reactions
                .iter()
                .map(|r| ReactionView {
                    symbol: r.symbol.clone(),
                    count: r.count,
                    mine: r.mine,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MessagesPageView {
    pub messages: Vec<MessageView>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub next_cursor: Option<u64>,
}

/// A thread reply: the message fields the thread surface
/// carries (no reply/reaction aggregates).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ThreadReplyView {
    pub id: String,
    pub author_id: String,
    pub author_kind: String,
    pub text: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub position: u64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub edited_at: Option<i64>,
    pub deleted: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

impl From<&Message> for ThreadReplyView {
    fn from(message: &Message) -> Self {
        ThreadReplyView {
            id: message.id.to_hex(),
            author_id: message.author_id.to_hex(),
            author_kind: format!("{:?}", message.author_kind),
            text: message.visible_text(),
            position: message.position,
            edited_at: message.edited_at,
            deleted: message.deleted,
            created_at: message.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ThreadView {
    pub root: MessageView,
    pub replies: Vec<ThreadReplyView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct LeftResponse {
    pub left: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AddedResponse {
    pub added: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ReadPositionResponse {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub read_position: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PreferenceResponse {
    pub preference: String,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub snooze_until: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PresentResponse {
    pub present: bool,
}

// ----------------------------------------------------------------
// Inbox (S05)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct InboxEntryView {
    pub id: String,
    pub target_item_id: String,
    pub target_title: Option<String>,
    pub target_type: Option<String>,
    pub reasons: Vec<String>,
    pub triage: String,
    pub seen: String,
    pub classification: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub activity_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub snooze_wake_at: Option<i64>,
}

impl InboxEntryView {
    /// The entry's target title and type come from the Item
    /// the entry points at, looked up by the transport (the
    /// entry itself carries only the identifier).
    pub fn from_entry(
        entry: &intendant_core_domain::InboxEntry,
        item: Option<&intendant_core_domain::Item>,
    ) -> Self {
        InboxEntryView {
            id: entry.id.to_hex(),
            target_item_id: entry.target_item_id.to_hex(),
            target_title: item.map(|i| i.title.clone()),
            target_type: item.map(|i| i.item_type.clone()),
            reasons: entry
                .reasons
                .iter()
                .filter(|r| r.live)
                .map(|r| format!("{:?}", r.reason))
                .collect(),
            triage: format!("{:?}", entry.triage),
            seen: format!("{:?}", entry.seen),
            classification: format!("{:?}", entry.classification),
            activity_at: entry.activity_at,
            snooze_wake_at: entry.snooze_wake_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct InboxEntriesResponse {
    pub entries: Vec<InboxEntryView>,
}

/// The inbox counts object: one key per triage view, built
/// from the domain's (view, count) pairs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct InboxCountsView {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub default: usize,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub signal: usize,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub noise: usize,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub snoozed: usize,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub done: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ProcessedResponse {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub processed: usize,
}

// ----------------------------------------------------------------
// Search and commands (S04)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SearchResultView {
    pub item_id: String,
    pub title: String,
    pub item_type: String,
    pub snippet: Option<String>,
    pub related: bool,
    pub matched_field: String,
}

impl From<&intendant_core_domain::search::SearchResult> for SearchResultView {
    fn from(result: &intendant_core_domain::search::SearchResult) -> Self {
        SearchResultView {
            item_id: result.item.id.to_hex(),
            title: result.item.title.clone(),
            item_type: result.item.item_type.clone(),
            snippet: result.snippet.clone(),
            related: result.related,
            matched_field: result.matched_field.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SearchResponse {
    pub results: Vec<SearchResultView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CommandEntryView {
    pub id: String,
    pub label: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RecentItemView {
    pub item_id: String,
    pub title: String,
    pub item_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CommandPersonView {
    pub user_id: String,
    pub display_name: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CommandMenuView {
    pub commands: Vec<CommandEntryView>,
    pub recent: Vec<RecentItemView>,
    pub people: Vec<CommandPersonView>,
}

impl From<&intendant_core_domain::search::CommandMenu> for CommandMenuView {
    fn from(menu: &intendant_core_domain::search::CommandMenu) -> Self {
        CommandMenuView {
            commands: menu
                .commands
                .iter()
                .map(|c| CommandEntryView {
                    id: c.id.clone(),
                    label: c.label.clone(),
                    enabled: c.enabled,
                })
                .collect(),
            recent: menu
                .recent
                .iter()
                .map(|i| RecentItemView {
                    item_id: i.id.to_hex(),
                    title: i.title.clone(),
                    item_type: i.item_type.clone(),
                })
                .collect(),
            people: menu
                .people
                .iter()
                .map(|p| CommandPersonView {
                    user_id: p.user_id.to_hex(),
                    display_name: p.display_name.clone(),
                    email: p.email.clone(),
                })
                .collect(),
        }
    }
}

/// The short item reference returned when an item is created.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ItemRefView {
    pub id: String,
    pub title: String,
    pub item_type: String,
}

impl From<&intendant_core_domain::Item> for ItemRefView {
    fn from(item: &intendant_core_domain::Item) -> Self {
        ItemRefView {
            id: item.id.to_hex(),
            title: item.title.clone(),
            item_type: item.item_type.clone(),
        }
    }
}

// ----------------------------------------------------------------
// Layout and files

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct LayoutView {
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub document: serde_json::Value,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct LayoutDocumentView {
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub document: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct FilesResponse {
    pub files: Vec<intendant_core_domain::FileRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct FileResponse {
    pub file: intendant_core_domain::FileRecord,
}

// ----------------------------------------------------------------
// M5: resolution, sync, presence

/// A resolved deep link. The wire carries a `resolution`
/// tag; the indistinguishable shape deliberately carries
/// nothing else (non-disclosure).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
#[serde(tag = "resolution", rename_all = "snake_case")]
pub enum ResolutionView {
    OpenItem {
        item_id: String,
        item_type: String,
        title: String,
    },
    OpenSurface {
        surface: String,
    },
    SwitchWorkspace {
        workspace_id: String,
    },
    Indistinguishable,
    Malformed {
        notice: String,
    },
}

impl From<&intendant_core_domain::shell::DeepLinkResolution> for ResolutionView {
    fn from(resolution: &intendant_core_domain::shell::DeepLinkResolution) -> Self {
        use intendant_core_domain::shell::DeepLinkResolution as D;
        match resolution {
            D::OpenItem {
                item_id,
                item_type,
                title,
            } => ResolutionView::OpenItem {
                item_id: item_id.to_hex(),
                item_type: item_type.clone(),
                title: title.clone(),
            },
            D::OpenSurface { surface } => ResolutionView::OpenSurface {
                surface: surface.clone(),
            },
            D::SwitchWorkspace { workspace_id } => ResolutionView::SwitchWorkspace {
                workspace_id: workspace_id.to_hex(),
            },
            D::Indistinguishable => ResolutionView::Indistinguishable,
            D::Malformed { notice } => ResolutionView::Malformed {
                notice: notice.clone(),
            },
        }
    }
}

/// One sync long-poll delivery. The events are the domain's
/// event records, serialised by their own definitions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SyncPollResponse {
    pub events: Vec<intendant_core_domain::DomainEvent>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub next: u64,
    pub has_more: bool,
    pub health: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RosterResponse {
    pub roster: Vec<intendant_core_domain::presence::SharedPresence>,
}

/// The empty object returned by presence leave.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct EmptyResponse {}

// ----------------------------------------------------------------
// M3: provider connections and streams (WP14)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ConnectionResponse {
    pub connection: intendant_core_domain::syncprov::ProviderConnection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ConnectionsResponse {
    pub connections: Vec<intendant_core_domain::syncprov::ProviderConnection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct StreamResponse {
    pub stream: intendant_core_domain::syncprov::SyncStream,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct StreamsResponse {
    pub streams: Vec<intendant_core_domain::syncprov::SyncStream>,
}

// ----------------------------------------------------------------
// M3: plans, entitlements, exports (WP19)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PlansResponse {
    pub plans: Vec<intendant_core_domain::distribution::PlanDefinition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct EntitlementResponse {
    pub status: intendant_core_domain::distribution::EntitlementStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AssignmentResponse {
    pub assignment: intendant_core_domain::distribution::PlanAssignment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct UsageResponse {
    pub usage: intendant_core_domain::distribution::WorkspaceUsage,
}

/// An export record as the exports surface renders it. The
/// create response omits `created_at`; the list carries it —
/// the field is absent rather than null when omitted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ExportRecordView {
    pub item_id: String,
    pub state: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub as_of: i64,
    pub manifest: Vec<intendant_core_domain::distribution::ManifestEntry>,
    pub failure_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: Option<i64>,
}

impl From<&intendant_core_domain::distribution::ExportRecord> for ExportRecordView {
    fn from(record: &intendant_core_domain::distribution::ExportRecord) -> Self {
        ExportRecordView {
            item_id: record.item_id.to_hex(),
            state: record.state.clone(),
            as_of: record.as_of,
            manifest: record.manifest.clone(),
            failure_reason: record.failure_reason.clone(),
            created_at: Some(record.created_at),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ExportsResponse {
    pub exports: Vec<ExportRecordView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ExportResponse {
    pub export: ExportRecordView,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ArtefactResponse {
    pub artefact: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct VerifiedResponse {
    pub verified: bool,
}

// ----------------------------------------------------------------
// M3: imports (WP18)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ImportPlanResponse {
    pub plan: intendant_core_domain::imports::ImportPlan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ImportPreviewResponse {
    pub preview: Vec<intendant_core_domain::imports::PreviewEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ImportBatchResponse {
    pub batch: intendant_core_domain::imports::ImportBatch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ImportReportResponse {
    pub report: String,
}

// ----------------------------------------------------------------
// M3: CRM (WP17)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CrmSetupView {
    pub companies_object_id: String,
    pub contacts_object_id: String,
    pub opportunities_object_id: String,
    pub auto_create_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AutoCreateResponse {
    pub auto_create_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CompaniesResponse {
    pub companies: Vec<intendant_core_domain::databases::DbRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CompanyResponse {
    pub company: intendant_core_domain::databases::DbRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CompanyDetailView {
    pub record: intendant_core_domain::databases::DbRecord,
    pub stage_label: String,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub last_interaction: Option<i64>,
}

impl From<&intendant_core_domain::crm::CompanyView> for CompanyDetailView {
    fn from(view: &intendant_core_domain::crm::CompanyView) -> Self {
        CompanyDetailView {
            record: view.record.clone(),
            stage_label: view.stage_label.clone(),
            last_interaction: view.last_interaction,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ContactsResponse {
    pub contacts: Vec<intendant_core_domain::databases::DbRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ContactResponse {
    pub contact: intendant_core_domain::databases::DbRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct TimelineResponse {
    pub timeline: Vec<intendant_core_domain::crm::TimelineEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AssociationResponse {
    pub association: intendant_core_domain::databases::DbRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PipelineResponse {
    pub pipeline: intendant_core_domain::crm::CrmPipeline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PipelineListView {
    pub pipelines: Vec<intendant_core_domain::crm::CrmPipeline>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct HealthView {
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct BoardStageView {
    pub stage: intendant_core_domain::crm::PipelineStage,
    pub records: Vec<intendant_core_domain::databases::DbRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct BoardResponse {
    pub board: Vec<BoardStageView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct OpportunityResponse {
    pub opportunity: intendant_core_domain::databases::DbRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct OffersResponse {
    pub offers: Vec<intendant_core_domain::crm::EnrichmentOffer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct OfferResponse {
    pub offer: intendant_core_domain::crm::EnrichmentOffer,
}

// ----------------------------------------------------------------
// M3: calendar and booking (WP16)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct EventsResponse {
    pub events: Vec<intendant_core_domain::calendar::CalendarEventRec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct EventResponse {
    pub event: intendant_core_domain::calendar::CalendarEventRec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct IntervalsResponse {
    #[cfg_attr(feature = "ts", ts(type = "[number, number][]"))]
    pub intervals: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct BookingLinkResponse {
    pub link: intendant_core_domain::calendar::BookingLinkRec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SlotsResponse {
    #[cfg_attr(feature = "ts", ts(type = "[number, number][]"))]
    pub slots: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct BookingResponse {
    pub booking: intendant_core_domain::calendar::BookingOutcome,
}

// ----------------------------------------------------------------
// M3: mail (WP15)

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MailThreadsResponse {
    pub threads: Vec<intendant_core_domain::mail::MailThreadView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MailThreadReadResponse {
    pub thread: intendant_core_domain::mail::MailThreadRec,
    pub messages: Vec<intendant_core_domain::mail::MailMessageRec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SharedResponse {
    pub shared: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct TaskIdResponse {
    pub task_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SharedStateResponse {
    pub state: intendant_core_domain::mail::SharedThreadState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SharedOpenResponse {
    pub messages: Vec<intendant_core_domain::mail::MailMessageRec>,
    pub state: intendant_core_domain::mail::SharedThreadState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DraftsResponse {
    pub drafts: Vec<intendant_core_domain::mail::MailDraft>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DraftResponse {
    pub draft: intendant_core_domain::mail::MailDraft,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MailMessageResponse {
    pub message: intendant_core_domain::mail::MailMessageRec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SharedInboxResponse {
    pub inbox: intendant_core_domain::mail::SharedInbox,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SensitivityResponse {
    pub sensitivity: intendant_core_domain::inbox::ClassificationSensitivity,
}

// ----------------------------------------------------------------
// Comment conversions (tasks discussion and document comments
// share the short created shape; the read shapes differ).

impl From<&intendant_core_domain::tasks::DiscussionComment> for DiscussionCommentView {
    fn from(comment: &intendant_core_domain::tasks::DiscussionComment) -> Self {
        DiscussionCommentView {
            id: comment.id.to_hex(),
            author_id: comment.author_id.to_hex(),
            text: comment.body.plain_text(),
            system_ref: comment.system_ref.clone(),
            created_at: comment.created_at,
            edited_at: comment.edited_at,
        }
    }
}

impl From<&intendant_core_domain::tasks::DiscussionComment> for CreatedCommentView {
    fn from(comment: &intendant_core_domain::tasks::DiscussionComment) -> Self {
        CreatedCommentView {
            id: comment.id.to_hex(),
            text: comment.body.plain_text(),
            created_at: comment.created_at,
        }
    }
}

impl From<&DocumentComment> for CreatedCommentView {
    fn from(comment: &DocumentComment) -> Self {
        CreatedCommentView {
            id: comment.id.to_hex(),
            text: comment.body.plain_text(),
            created_at: comment.created_at,
        }
    }
}

impl From<&DocumentComment> for DocDiscussionView {
    fn from(comment: &DocumentComment) -> Self {
        DocDiscussionView {
            id: comment.id.to_hex(),
            author_id: comment.author_id.to_hex(),
            text: comment.body.plain_text(),
            created_at: comment.created_at,
        }
    }
}

// ----------------------------------------------------------------
// Agents, sessions, approvals and routines (Phase B, the
// witness layer). Ids flatten to hex and states to their Debug
// names, the conventions above. A scope renders as its surface
// map with level names. Plan params stay serde_json::Value
// deliberately: they are the runner contract's payloads, whose
// single definition is the plan template language itself (the
// same reasoning as row cell values above).

fn scope_map(scope: &intendant_core_domain::protocol::Scope) -> BTreeMap<String, String> {
    scope
        .surfaces
        .iter()
        .map(|(k, v)| (k.clone(), format!("{:?}", v)))
        .collect()
}

fn gate_class_key(class: GateClass) -> &'static str {
    match class {
        GateClass::SendMail => "send_mail",
        GateClass::MergeCodeChange => "merge_code_change",
        GateClass::SharingChange => "sharing_change",
        GateClass::DeleteItem => "delete_item",
        GateClass::ExternalAction => "external_action",
        GateClass::ActOnBehalf => "act_on_behalf",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PersonaView {
    pub id: String,
    pub name: String,
    pub scope: BTreeMap<String, String>,
    pub owner_id: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

impl From<&Persona> for PersonaView {
    fn from(p: &Persona) -> Self {
        PersonaView {
            id: p.id.to_hex(),
            name: p.name.clone(),
            scope: scope_map(&p.scope),
            owner_id: p.owner_id.to_hex(),
            created_at: p.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PersonaListView {
    pub personas: Vec<PersonaView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AgentCredentialView {
    pub id: String,
    pub holder_id: String,
    pub label: String,
    pub scope: BTreeMap<String, String>,
    pub state: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub expires_at: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub last_used_at: Option<i64>,
}

impl From<&ProtocolCredential> for AgentCredentialView {
    fn from(c: &ProtocolCredential) -> Self {
        AgentCredentialView {
            id: c.id.to_hex(),
            holder_id: c.holder_id.to_hex(),
            label: c.label.clone(),
            scope: scope_map(&c.scope),
            state: format!("{:?}", c.state),
            created_at: c.created_at,
            expires_at: c.expires_at,
            last_used_at: c.last_used_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AgentCredentialListView {
    pub credentials: Vec<AgentCredentialView>,
}

/// The create-agent response: the agent's id, its credential,
/// and the one-time secret (shown once, never stored in a view
/// again — the domain keeps only its hash).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct IssuedAgentView {
    pub agent_id: String,
    pub credential: AgentCredentialView,
    pub secret: String,
    pub consent_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PlannedCallView {
    pub method: String,
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
    pub params: serde_json::Value,
}

impl From<&PlannedCall> for PlannedCallView {
    fn from(c: &PlannedCall) -> Self {
        PlannedCallView {
            method: c.method.clone(),
            params: c.params.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct TranscriptEntryView {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub seq: u64,
    pub kind: String,
    pub text: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub at: i64,
}

impl From<&TranscriptEntry> for TranscriptEntryView {
    fn from(e: &TranscriptEntry) -> Self {
        TranscriptEntryView {
            seq: e.seq,
            kind: e.kind.clone(),
            text: e.text.clone(),
            at: e.at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AgentSessionView {
    pub id: String,
    pub agent_id: String,
    pub credential_id: String,
    pub persona_id: Option<String>,
    pub invoker_id: String,
    pub instruction: String,
    pub state: String,
    pub plan: Vec<PlannedCallView>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub plan_cursor: usize,
    pub transcript: Vec<TranscriptEntryView>,
    pub changed_items: Vec<String>,
    pub task_id: Option<String>,
    pub routine_id: Option<String>,
    pub runner: String,
    pub effective_scope: BTreeMap<String, String>,
    pub result_summary: Option<String>,
    pub failure: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub ended_at: Option<i64>,
}

impl From<&AgentSession> for AgentSessionView {
    fn from(s: &AgentSession) -> Self {
        AgentSessionView {
            id: s.id.to_hex(),
            agent_id: s.agent_id.to_hex(),
            credential_id: s.credential_id.to_hex(),
            persona_id: s.persona_id.map(|i| i.to_hex()),
            invoker_id: s.invoker_id.to_hex(),
            instruction: s.instruction.clone(),
            state: format!("{:?}", s.state),
            plan: s.plan.iter().map(PlannedCallView::from).collect(),
            plan_cursor: s.plan_cursor,
            transcript: s.transcript.iter().map(TranscriptEntryView::from).collect(),
            changed_items: s.changed_items.clone(),
            task_id: s.task_id.map(|i| i.to_hex()),
            routine_id: s.routine_id.map(|i| i.to_hex()),
            runner: s.runner.clone(),
            effective_scope: scope_map(&s.effective_scope),
            result_summary: s.result_summary.clone(),
            failure: s.failure.clone(),
            created_at: s.created_at,
            ended_at: s.ended_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AgentSessionListView {
    pub sessions: Vec<AgentSessionView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ApprovalRequestView {
    pub id: String,
    pub session_id: String,
    pub gate_class: String,
    pub gate_label: String,
    pub method: String,
    pub target: String,
    pub reason: String,
    pub state: String,
    pub decided_by: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub expires_at: i64,
}

impl From<&ApprovalRequest> for ApprovalRequestView {
    fn from(r: &ApprovalRequest) -> Self {
        ApprovalRequestView {
            id: r.id.to_hex(),
            session_id: r.session_id.to_hex(),
            gate_class: gate_class_key(r.gate_class).to_string(),
            gate_label: r.gate_class.label().to_string(),
            method: r.method.clone(),
            target: r.target.clone(),
            reason: r.reason.clone(),
            state: format!("{:?}", r.state),
            decided_by: r.decided_by.map(|i| i.to_hex()),
            created_at: r.created_at,
            expires_at: r.expires_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ApprovalListView {
    pub approvals: Vec<ApprovalRequestView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AgentStandingApprovalView {
    pub id: String,
    pub agent_id: String,
    pub gate_class: String,
    pub gate_label: String,
    pub granted_by: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub expires_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub revoked_at: Option<i64>,
}

impl From<&AgentStandingApproval> for AgentStandingApprovalView {
    fn from(a: &AgentStandingApproval) -> Self {
        AgentStandingApprovalView {
            id: a.id.to_hex(),
            agent_id: a.agent_id.to_hex(),
            gate_class: gate_class_key(a.gate_class).to_string(),
            gate_label: a.gate_class.label().to_string(),
            granted_by: a.granted_by.to_hex(),
            created_at: a.created_at,
            expires_at: a.expires_at,
            revoked_at: a.revoked_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AgentStandingApprovalListView {
    pub standing_approvals: Vec<AgentStandingApprovalView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct TriggerView {
    pub kind: String,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub interval_millis: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub next_run_at: Option<i64>,
    pub event_kind: Option<String>,
    pub object_id: Option<String>,
}

impl From<&Trigger> for TriggerView {
    fn from(tr: &Trigger) -> Self {
        match tr {
            Trigger::Schedule {
                interval_millis,
                next_run_at,
            } => TriggerView {
                kind: "schedule".to_string(),
                interval_millis: Some(*interval_millis),
                next_run_at: Some(*next_run_at),
                event_kind: None,
                object_id: None,
            },
            Trigger::Event {
                event_kind,
                object_id,
            } => TriggerView {
                kind: "event".to_string(),
                interval_millis: None,
                next_run_at: None,
                event_kind: Some(event_kind.clone()),
                object_id: object_id.map(|i| i.to_hex()),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RoutineView {
    pub id: String,
    pub name: String,
    pub instruction: String,
    pub condition: Option<String>,
    pub persona_id: Option<String>,
    pub credential_id: String,
    pub grant_scope: BTreeMap<String, String>,
    pub trigger: TriggerView,
    pub enabled: bool,
    pub disabled_reason: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub consecutive_failures: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub last_run_at: Option<i64>,
}

impl From<&Routine> for RoutineView {
    fn from(r: &Routine) -> Self {
        RoutineView {
            id: r.id.to_hex(),
            name: r.name.clone(),
            instruction: r.instruction.clone(),
            condition: r.condition.clone(),
            persona_id: r.persona_id.map(|i| i.to_hex()),
            credential_id: r.credential_id.to_hex(),
            grant_scope: scope_map(&r.grant_scope),
            trigger: TriggerView::from(&r.trigger),
            enabled: r.enabled,
            disabled_reason: r.disabled_reason.clone(),
            consecutive_failures: r.consecutive_failures,
            created_at: r.created_at,
            last_run_at: r.last_run_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RoutineListView {
    pub routines: Vec<RoutineView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RoutineRunView {
    pub id: String,
    pub routine_id: String,
    pub session_id: Option<String>,
    pub trigger_kind: String,
    pub state: String,
    pub summary: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub started_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub ended_at: Option<i64>,
}

impl From<&RoutineRun> for RoutineRunView {
    fn from(r: &RoutineRun) -> Self {
        RoutineRunView {
            id: r.id.to_hex(),
            routine_id: r.routine_id.to_hex(),
            session_id: r.session_id.map(|i| i.to_hex()),
            trigger_kind: r.trigger_kind.clone(),
            state: format!("{:?}", r.state),
            summary: r.summary.clone(),
            started_at: r.started_at,
            ended_at: r.ended_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RoutineRunListView {
    pub runs: Vec<RoutineRunView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RoutineStandingApprovalView {
    pub id: String,
    pub routine_id: String,
    pub gate_class: String,
    pub gate_label: String,
    pub granted_by: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub expires_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub revoked_at: Option<i64>,
}

impl From<&RoutineStandingApproval> for RoutineStandingApprovalView {
    fn from(a: &RoutineStandingApproval) -> Self {
        RoutineStandingApprovalView {
            id: a.id.to_hex(),
            routine_id: a.routine_id.to_hex(),
            gate_class: gate_class_key(a.gate_class).to_string(),
            gate_label: a.gate_class.label().to_string(),
            granted_by: a.granted_by.to_hex(),
            created_at: a.created_at,
            expires_at: a.expires_at,
            revoked_at: a.revoked_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct RoutineStandingApprovalListView {
    pub standing_approvals: Vec<RoutineStandingApprovalView>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(value: &impl Serialize) -> serde_json::Value {
        serde_json::to_value(value).unwrap()
    }

    #[test]
    fn error_response_matches_the_protocol_error_shape() {
        let body = parsed(&ErrorResponse {
            error: ProtocolError::new("validation", "bad input"),
        });
        assert_eq!(
            body,
            serde_json::json!({ "error": { "class": "validation", "message": "bad input" } })
        );
    }

    #[test]
    fn embedded_resolution_carries_state_tag_and_summary_only_when_live() {
        let live = parsed(&EmbeddedResolutionView::Live {
            target_id: "ab".into(),
            kind: "Task".into(),
            summary: "Ship it".into(),
        });
        assert_eq!(
            live,
            serde_json::json!({ "state": "live", "target_id": "ab", "kind": "Task", "summary": "Ship it" })
        );
        let hidden = parsed(&EmbeddedResolutionView::Inaccessible {
            target_id: "ab".into(),
            kind: "Task".into(),
        });
        assert_eq!(
            hidden,
            serde_json::json!({ "state": "inaccessible", "target_id": "ab", "kind": "Task" })
        );
    }

    #[test]
    fn resolution_indistinguishable_carries_nothing_else() {
        let body = parsed(&ResolutionView::Indistinguishable);
        assert_eq!(
            body,
            serde_json::json!({ "resolution": "indistinguishable" })
        );
    }

    #[test]
    fn restore_response_omits_the_absent_half() {
        let restored = parsed(&RestoreResponse {
            restored: true,
            ordinal: Some(3),
            already_current: None,
        });
        assert_eq!(
            restored,
            serde_json::json!({ "restored": true, "ordinal": 3 })
        );
        let current = parsed(&RestoreResponse {
            restored: false,
            ordinal: None,
            already_current: Some(true),
        });
        assert_eq!(
            current,
            serde_json::json!({ "restored": false, "already_current": true })
        );
    }

    #[test]
    fn comment_anchor_selection_shape() {
        let body = parsed(&CommentAnchorView::Selection {
            start: 2,
            len: 5,
            detached: false,
        });
        assert_eq!(
            body,
            serde_json::json!({ "kind": "selection", "start": 2, "len": 5, "detached": false })
        );
        let doc = parsed(&CommentAnchorView::Document);
        assert_eq!(doc, serde_json::json!({ "kind": "document" }));
    }

    #[test]
    fn empty_response_is_an_empty_object() {
        assert_eq!(parsed(&EmptyResponse {}), serde_json::json!({}));
    }
}

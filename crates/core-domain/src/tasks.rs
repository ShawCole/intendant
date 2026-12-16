//! WP10 — Tasks & Projects (specification pass S12), on the
//! rich-text substrate in `richtext`.
//!
//! Domain truth lives here: the Task and Project records, the
//! S12 control boundary (creator + Assignees control Status and
//! Properties; other viewers view and comment; an Assignee who
//! did not create a Task may not delete it), the team-sharing
//! switch, Discussion, soft Task deletion, the code-change
//! status-move machinery with recorded causes, agent-assignment
//! Task Session records, the three named views in list/board/
//! timeline forms, Saved Views, and the S05 inbox wiring.
//!
//! Status and Priority are also mirrored into the S06 property
//! substrate (the seeded Status/Priority definitions), so the
//! generic property surfaces read the same truth. Companies and
//! Contacts property values are filtered at this layer for
//! actors without customer-records access (S12 rule 12).

use crate::coll;
use crate::richtext::RichText;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- records

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TaskStatus {
    NotStarted,
    InProgress,
    InReview,
    Completed,
    Canceled,
}

impl TaskStatus {
    pub fn label(&self) -> &'static str {
        match self {
            TaskStatus::NotStarted => "Not Started",
            TaskStatus::InProgress => "In Progress",
            TaskStatus::InReview => "In Review",
            TaskStatus::Completed => "Completed",
            TaskStatus::Canceled => "Canceled",
        }
    }
    pub fn slug(&self) -> &'static str {
        match self {
            TaskStatus::NotStarted => "not-started",
            TaskStatus::InProgress => "in-progress",
            TaskStatus::InReview => "in-review",
            TaskStatus::Completed => "completed",
            TaskStatus::Canceled => "canceled",
        }
    }
    pub fn parse(text: &str) -> Option<TaskStatus> {
        match text {
            "Not Started" | "not-started" | "NotStarted" => Some(TaskStatus::NotStarted),
            "In Progress" | "in-progress" | "InProgress" => Some(TaskStatus::InProgress),
            "In Review" | "in-review" | "InReview" => Some(TaskStatus::InReview),
            "Completed" | "completed" => Some(TaskStatus::Completed),
            "Canceled" | "Cancelled" | "canceled" => Some(TaskStatus::Canceled),
            _ => None,
        }
    }
    /// Lifecycle rank for the no-backwards rule of the code-change
    /// machinery. Canceled stands outside the ranking.
    pub fn rank(&self) -> Option<u8> {
        match self {
            TaskStatus::NotStarted => Some(0),
            TaskStatus::InProgress => Some(1),
            TaskStatus::InReview => Some(2),
            TaskStatus::Completed => Some(3),
            TaskStatus::Canceled => None,
        }
    }
    pub fn is_open(&self) -> bool {
        !matches!(self, TaskStatus::Completed | TaskStatus::Canceled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProjectStatus {
    NotStarted,
    InProgress,
    Completed,
}

impl ProjectStatus {
    pub fn label(&self) -> &'static str {
        match self {
            ProjectStatus::NotStarted => "Not Started",
            ProjectStatus::InProgress => "In Progress",
            ProjectStatus::Completed => "Completed",
        }
    }
    pub fn slug(&self) -> &'static str {
        match self {
            ProjectStatus::NotStarted => "not-started",
            ProjectStatus::InProgress => "in-progress",
            ProjectStatus::Completed => "completed",
        }
    }
    pub fn parse(text: &str) -> Option<ProjectStatus> {
        match text {
            "Not Started" | "not-started" | "NotStarted" => Some(ProjectStatus::NotStarted),
            "In Progress" | "in-progress" | "InProgress" => Some(ProjectStatus::InProgress),
            "Completed" | "completed" => Some(ProjectStatus::Completed),
            _ => None,
        }
    }
}

/// Priority precedence is Urgent > High > Medium > Low. A Task's
/// Priority is born UNSET (None): the observation amendment's
/// established rule supersedes the pass's Medium default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Priority {
    Urgent,
    High,
    Medium,
    Low,
}

impl Priority {
    pub fn label(&self) -> &'static str {
        match self {
            Priority::Urgent => "Urgent",
            Priority::High => "High",
            Priority::Medium => "Medium",
            Priority::Low => "Low",
        }
    }
    pub fn slug(&self) -> &'static str {
        match self {
            Priority::Urgent => "urgent",
            Priority::High => "high",
            Priority::Medium => "medium",
            Priority::Low => "low",
        }
    }
    pub fn parse(text: &str) -> Option<Priority> {
        match text {
            "Urgent" | "urgent" => Some(Priority::Urgent),
            "High" | "high" => Some(Priority::High),
            "Medium" | "medium" => Some(Priority::Medium),
            "Low" | "low" => Some(Priority::Low),
            _ => None,
        }
    }
    /// Group/sort order: Urgent first.
    pub fn order(&self) -> u8 {
        match self {
            Priority::Urgent => 0,
            Priority::High => 1,
            Priority::Medium => 2,
            Priority::Low => 3,
        }
    }
}

/// A date, optionally with a time of day. A bare date runs at
/// 09:00 in the Member's own timezone (the timezone offset, in
/// minutes east of UTC, is carried with the value as supplied by
/// the creating Member's client context).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskDate {
    /// Calendar date, "YYYY-MM-DD".
    pub date: String,
    /// Time of day "HH:MM", when supplied.
    pub time: Option<String>,
    /// Minutes east of UTC for the owning Member's timezone.
    pub tz_offset_minutes: i32,
}

impl TaskDate {
    pub fn bare(date: impl Into<String>) -> TaskDate {
        TaskDate {
            date: date.into(),
            time: None,
            tz_offset_minutes: 0,
        }
    }
    /// The effective instant: the stated time, or 09:00 local for
    /// a bare date, converted to epoch milliseconds.
    pub fn effective_millis(&self) -> Option<i64> {
        let (y, m, d) = parse_ymd(&self.date)?;
        let (hh, mm) = match &self.time {
            Some(t) => {
                let mut parts = t.split(':');
                let hh: i64 = parts.next()?.parse().ok()?;
                let mm: i64 = parts.next().unwrap_or("0").parse().ok()?;
                (hh, mm)
            }
            None => (9, 0),
        };
        let days = days_from_civil(y, m, d);
        let local = days * 86_400_000 + hh * 3_600_000 + mm * 60_000;
        Some(local - (self.tz_offset_minutes as i64) * 60_000)
    }
}

fn parse_ymd(text: &str) -> Option<(i64, u32, u32)> {
    let mut parts = text.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = ((m + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn validate_task_date(value: &TaskDate) -> DomainResult<()> {
    if parse_ymd(&value.date).is_none() {
        return Err(DomainError::validation("date must be YYYY-MM-DD"));
    }
    if let Some(t) = &value.time {
        let mut parts = t.split(':');
        let hh: i64 = parts
            .next()
            .and_then(|p| p.parse().ok())
            .ok_or_else(|| DomainError::validation("time must be HH:MM"))?;
        let mm: i64 = parts
            .next()
            .and_then(|p| p.parse().ok())
            .ok_or_else(|| DomainError::validation("time must be HH:MM"))?;
        if !(0..24).contains(&hh) || !(0..60).contains(&mm) {
            return Err(DomainError::validation("time of day out of range"));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssigneeKind {
    Member,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assignee {
    pub actor_id: crate::Id,
    pub kind: AssigneeKind,
    pub assigned_at: i64,
}

/// The Origin Link kinds a Task can be born with. The Message
/// kind is consumed by the messaging package; the type is ready
/// for it here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OriginKind {
    Message,
    MailThread,
    Document,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OriginLink {
    pub kind: OriginKind,
    pub target_item_id: Option<crate::Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub title: String,
    pub description: RichText,
    pub status: TaskStatus,
    /// None is UNSET (born unset, per the observation amendment).
    pub priority: Option<Priority>,
    pub assignees: Vec<Assignee>,
    pub creator_id: crate::Id,
    pub start_date: Option<TaskDate>,
    pub due_date: Option<TaskDate>,
    pub project_id: Option<crate::Id>,
    pub origin: Option<OriginLink>,
    pub team_shared: bool,
    /// Per-composition identity for idempotent creation retries.
    pub composition_id: Option<String>,
    pub deleted_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Task {
    pub fn is_assignee(&self, user_id: crate::Id) -> bool {
        self.assignees.iter().any(|a| a.actor_id == user_id)
    }
    /// The S12 control boundary: creator and Assignees control.
    pub fn can_control(&self, user_id: crate::Id) -> bool {
        self.creator_id == user_id || self.is_assignee(user_id)
    }
    pub fn is_overdue(&self, now_millis: i64) -> bool {
        if !self.status.is_open() {
            return false;
        }
        match &self.due_date {
            Some(due) => due
                .effective_millis()
                .map(|t| t < now_millis)
                .unwrap_or(false),
            None => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub name: String,
    pub description: RichText,
    pub status: ProjectStatus,
    pub priority: Option<Priority>,
    pub assignees: Vec<Assignee>,
    pub creator_id: crate::Id,
    pub due_date: Option<TaskDate>,
    pub team_shared: bool,
    pub deleted: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Project {
    pub fn can_control(&self, user_id: crate::Id) -> bool {
        self.creator_id == user_id || self.assignees.iter().any(|a| a.actor_id == user_id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscussionComment {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    /// The Task, Project, or CRM record this Discussion
    /// belongs to.
    pub owner_item_id: crate::Id,
    pub author_id: crate::Id,
    pub body: RichText,
    /// System comments (for example a Task Session link post)
    /// carry the referenced record's identifier here.
    pub system_ref: Option<String>,
    pub created_at: i64,
    pub edited_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionState {
    Running,
    Finished,
    EndedByRemoval,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskSession {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub task_id: crate::Id,
    pub agent_id: crate::Id,
    pub state: SessionState,
    pub started_at: i64,
    pub ended_at: Option<i64>,
}

/// A recorded status move: who or what caused it, from what, to
/// what, when. The code-change machinery's causes land here with
/// their cause class; the event producer itself is a later
/// milestone, so causes arrive as values.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusHistoryEntry {
    pub task_id: crate::Id,
    pub actor_id: Option<crate::Id>,
    pub from: TaskStatus,
    pub to: TaskStatus,
    /// "human", "agent", "automatic", or "system".
    pub cause_class: String,
    /// The causing record's identifier for automatic moves.
    pub cause_ref: Option<String>,
    pub at: i64,
    pub seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodeChangeCause {
    BranchCreated,
    ChangeOpened,
    Merged,
}

impl CodeChangeCause {
    pub fn target_status(&self) -> TaskStatus {
        match self {
            CodeChangeCause::BranchCreated => TaskStatus::InProgress,
            CodeChangeCause::ChangeOpened => TaskStatus::InReview,
            CodeChangeCause::Merged => TaskStatus::Completed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskViewKind {
    MyTasks,
    CreatedByMe,
    AllTasks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupBy {
    None,
    Priority,
    Status,
    Assignee,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskSort {
    UpdatedDesc,
    CreatedDesc,
    DueDateAsc,
    PriorityOrder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskGroup {
    pub label: String,
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskPage {
    pub groups: Vec<TaskGroup>,
    pub total: usize,
    pub next_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineSpan {
    pub task: Task,
    pub start_millis: Option<i64>,
    pub end_millis: Option<i64>,
    pub plotted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTaskView {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub owner_id: crate::Id,
    pub name: String,
    /// "Tasks" or "Projects".
    pub target: String,
    pub view_kind: TaskViewKind,
    pub group_by: GroupBy,
    pub sort: TaskSort,
    pub status_filter: Option<TaskStatus>,
    pub priority_filter: Option<Priority>,
    pub team_shared: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct CreateTask {
    pub title: String,
    pub description: RichText,
    pub priority: Option<Priority>,
    pub assignees: Vec<(crate::Id, AssigneeKind)>,
    pub start_date: Option<TaskDate>,
    pub due_date: Option<TaskDate>,
    pub project_id: Option<crate::Id>,
    pub origin: Option<OriginLink>,
    /// None means: default ON in a team context, OFF without one.
    pub team_shared: Option<bool>,
    /// Whether a team context exists for this creation (the Tasks
    /// surface in a team workspace passes true).
    pub team_context: bool,
    pub composition_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BulkOutcome {
    pub created: Vec<Task>,
    /// Indices (into the selection) skipped, with their text.
    pub skipped: Vec<(usize, String)>,
}

// ---------------------------------------------------------------- helpers

fn validate_title(raw: &str) -> DomainResult<String> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count == 0 {
        return Err(DomainError::validation("task title must not be empty"));
    }
    if count > 200 {
        return Err(DomainError::validation("task title exceeds 200 characters"));
    }
    Ok(trimmed.to_string())
}

fn validate_project_name(raw: &str) -> DomainResult<String> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count == 0 {
        return Err(DomainError::validation("project name must not be empty"));
    }
    if count > 100 {
        return Err(DomainError::validation(
            "project name exceeds 100 characters",
        ));
    }
    Ok(trimmed.to_string())
}

impl<S: Store> Domain<S> {
    fn task_key(id: crate::Id) -> String {
        id.to_hex()
    }

    pub fn task_by_id(&self, id: crate::Id) -> DomainResult<Option<Task>> {
        self.load(coll::TASKS, &Self::task_key(id))
    }

    pub fn project_by_id(&self, id: crate::Id) -> DomainResult<Option<Project>> {
        self.load(coll::PROJECTS, &Self::task_key(id))
    }

    fn save_task(&self, task: &Task) -> DomainResult<()> {
        self.save(coll::TASKS, &Self::task_key(task.id), task)
    }

    fn save_project(&self, project: &Project) -> DomainResult<()> {
        self.save(coll::PROJECTS, &Self::task_key(project.id), project)
    }

    fn require_task(&self, ctx: &ActorContext, id: crate::Id) -> DomainResult<Task> {
        let task = self
            .task_by_id(id)?
            .filter(|t| t.workspace_id == ctx.workspace_id && t.deleted_at.is_none())
            .ok_or_else(|| DomainError::not_found("task not found"))?;
        if !self.can_view_task(ctx, &task)? {
            return Err(DomainError::not_found("task not found"));
        }
        Ok(task)
    }

    fn require_project(&self, ctx: &ActorContext, id: crate::Id) -> DomainResult<Project> {
        let project = self
            .project_by_id(id)?
            .filter(|p| p.workspace_id == ctx.workspace_id && !p.deleted)
            .ok_or_else(|| DomainError::not_found("project not found"))?;
        if !self.can_view_project(ctx, &project)? {
            return Err(DomainError::not_found("project not found"));
        }
        Ok(project)
    }

    /// Visibility: Item standing (owner / grants / channel
    /// sharing), or Assignee standing, or — for a team-shared
    /// Task — active workspace membership. A removed member has
    /// no active membership, so every path closes at once; their
    /// assignment record remains on the Task.
    pub fn can_view_task(&self, ctx: &ActorContext, task: &Task) -> DomainResult<bool> {
        if task.deleted_at.is_some() {
            return Ok(false);
        }
        if task.creator_id == ctx.user_id || task.is_assignee(ctx.user_id) {
            // Assignee standing still requires live membership for
            // member assignees (team removal ends access).
            if task.creator_id == ctx.user_id {
                return Ok(true);
            }
            return Ok(self
                .active_membership(ctx.workspace_id, ctx.user_id)?
                .is_some());
        }
        if let Some(item) = self.item_by_id(task.id)? {
            if self.access_level_for(ctx.user_id, &item)?.is_some() {
                return Ok(true);
            }
        }
        Ok(task.team_shared
            && self
                .active_membership(ctx.workspace_id, ctx.user_id)?
                .is_some())
    }

    pub fn can_view_project(&self, ctx: &ActorContext, project: &Project) -> DomainResult<bool> {
        if project.deleted {
            return Ok(false);
        }
        if project.creator_id == ctx.user_id {
            return Ok(true);
        }
        if project.assignees.iter().any(|a| a.actor_id == ctx.user_id)
            && self
                .active_membership(ctx.workspace_id, ctx.user_id)?
                .is_some()
        {
            return Ok(true);
        }
        if let Some(item) = self.item_by_id(project.id)? {
            if self.access_level_for(ctx.user_id, &item)?.is_some() {
                return Ok(true);
            }
        }
        Ok(project.team_shared
            && self
                .active_membership(ctx.workspace_id, ctx.user_id)?
                .is_some())
    }

    fn require_control_task(&self, ctx: &ActorContext, id: crate::Id) -> DomainResult<Task> {
        let task = self.require_task(ctx, id)?;
        if !task.can_control(ctx.user_id) && ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "only the creator and assignees control this task",
            ));
        }
        if !task.can_control(ctx.user_id) && ctx.role != crate::Role::Member {
            // Administrators hold control through their role.
            return Ok(task);
        }
        Ok(task)
    }

    fn validate_assignees(
        &self,
        ctx: &ActorContext,
        assignees: &[(crate::Id, AssigneeKind)],
    ) -> DomainResult<()> {
        for (actor_id, kind) in assignees {
            if *kind == AssigneeKind::Member
                && self
                    .active_membership(ctx.workspace_id, *actor_id)?
                    .is_none()
            {
                return Err(DomainError::validation(
                    "assignee is not a member of this workspace",
                ));
            }
        }
        Ok(())
    }

    /// Direct grant write, for callers inside the task service.
    /// Mirrors the permission service's grant record shape.
    fn grant_direct(
        &self,
        workspace_id: crate::Id,
        item_id: crate::Id,
        user_id: crate::Id,
        level: crate::AccessLevel,
        created_by: crate::Id,
    ) -> DomainResult<()> {
        let grants: Vec<crate::Grant> = self.scan(coll::GRANTS, "")?;
        if grants.iter().any(|g| {
            g.item_id == item_id
                && g.state == crate::GrantState::Active
                && g.grantee == crate::Grantee::User(user_id)
                && g.level >= level
        }) {
            return Ok(());
        }
        let grant = crate::Grant {
            id: self.new_id(),
            workspace_id,
            item_id,
            grantee: crate::Grantee::User(user_id),
            level,
            state: crate::GrantState::Active,
            created_by,
            created_at: self.now(),
        };
        self.save(coll::GRANTS, &grant.id.to_hex(), &grant)
    }

    /// Mirror a Task/Project field into the S06 substrate so the
    /// generic property surfaces read the same truth.
    fn mirror_choice_property(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
        definition_name: &str,
        slug: Option<&str>,
    ) -> DomainResult<()> {
        let item = match self.item_by_id(item_id)? {
            Some(i) => i,
            None => return Ok(()),
        };
        let definitions = self.definitions_for_item(&item)?;
        let Some(definition) = definitions.iter().find(|d| d.name == definition_name) else {
            return Ok(());
        };
        let key = format!("{}:{}", item_id.to_hex(), definition.id.to_hex());
        match slug {
            Some(slug) => {
                let value = crate::Value::Choice(vec![slug.to_string()]);
                self.save(coll::PROP_VALUES, &key, &value)?;
            }
            None => {
                self.delete_record(coll::PROP_VALUES, &key)?;
            }
        }
        let _ = ctx;
        Ok(())
    }

    fn mirror_person_property(
        &self,
        item_id: crate::Id,
        definition_name: &str,
        member_ids: &[crate::Id],
    ) -> DomainResult<()> {
        let item = match self.item_by_id(item_id)? {
            Some(i) => i,
            None => return Ok(()),
        };
        let definitions = self.definitions_for_item(&item)?;
        let Some(definition) = definitions.iter().find(|d| d.name == definition_name) else {
            return Ok(());
        };
        let key = format!("{}:{}", item_id.to_hex(), definition.id.to_hex());
        if member_ids.is_empty() {
            self.delete_record(coll::PROP_VALUES, &key)?;
        } else {
            let value = crate::Value::Person(member_ids.to_vec());
            self.save(coll::PROP_VALUES, &key, &value)?;
        }
        Ok(())
    }

    fn record_status_history(
        &self,
        task: &Task,
        actor_id: Option<crate::Id>,
        from: TaskStatus,
        to: TaskStatus,
        cause_class: &str,
        cause_ref: Option<String>,
    ) -> DomainResult<()> {
        let seq = self.next_seq("task_history")?;
        let entry = StatusHistoryEntry {
            task_id: task.id,
            actor_id,
            from,
            to,
            cause_class: cause_class.to_string(),
            cause_ref,
            at: self.now(),
            seq,
        };
        self.save(
            coll::TASK_HISTORY,
            &format!("{}:{seq:012}", task.id.to_hex()),
            &entry,
        )
    }

    pub fn task_status_history(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
    ) -> DomainResult<Vec<StatusHistoryEntry>> {
        let _ = self.require_task(ctx, task_id)?;
        let prefix = format!("{}:", task_id.to_hex());
        let mut entries: Vec<StatusHistoryEntry> = self.scan(coll::TASK_HISTORY, &prefix)?;
        entries.sort_by_key(|e| e.seq);
        Ok(entries)
    }

    // ---------------------------------------------------------- creation

    pub fn create_task(&self, ctx: &ActorContext, spec: CreateTask) -> DomainResult<Task> {
        let title = validate_title(&spec.title)?;
        if let Some(d) = &spec.start_date {
            validate_task_date(d)?;
        }
        if let Some(d) = &spec.due_date {
            validate_task_date(d)?;
        }
        self.validate_assignees(ctx, &spec.assignees)?;
        if let Some(project_id) = spec.project_id {
            let project = self
                .project_by_id(project_id)?
                .filter(|p| p.workspace_id == ctx.workspace_id && !p.deleted)
                .ok_or_else(|| DomainError::validation("project is not in this workspace"))?;
            let _ = project;
        }
        // Idempotent creation retry (S12 test 17).
        if let Some(composition_id) = &spec.composition_id {
            let existing: Vec<Task> = self.scan(coll::TASKS, "")?;
            if let Some(found) = existing.into_iter().find(|t| {
                t.workspace_id == ctx.workspace_id
                    && t.creator_id == ctx.user_id
                    && t.composition_id.as_deref() == Some(composition_id.as_str())
                    && t.deleted_at.is_none()
            }) {
                return Ok(found);
            }
        }
        let team_shared = spec.team_shared.unwrap_or(spec.team_context);
        let now = self.now();
        // The Item substrate record (mentionable, linkable).
        let item = self.create_item(ctx, "Task", &title)?;
        let mut assignees: Vec<Assignee> = Vec::new();
        for (actor_id, kind) in &spec.assignees {
            if !assignees.iter().any(|a| a.actor_id == *actor_id) {
                assignees.push(Assignee {
                    actor_id: *actor_id,
                    kind: *kind,
                    assigned_at: now,
                });
            }
        }
        let task = Task {
            id: item.id,
            workspace_id: ctx.workspace_id,
            title: title.clone(),
            description: spec.description.clone(),
            status: TaskStatus::NotStarted,
            priority: spec.priority,
            assignees,
            creator_id: ctx.user_id,
            start_date: spec.start_date.clone(),
            due_date: spec.due_date.clone(),
            project_id: spec.project_id,
            origin: spec.origin.clone(),
            team_shared,
            composition_id: spec.composition_id.clone(),
            deleted_at: None,
            created_at: now,
            updated_at: now,
        };
        self.save_task(&task)?;
        // Origin Link (S03), set at creation and never changed.
        if let Some(origin) = &spec.origin {
            if let Some(target_id) = origin.target_item_id {
                let _ = self.create_structural_link(
                    ctx,
                    crate::LinkKind::Origin,
                    crate::Endpoint::Item(task.id),
                    crate::Endpoint::Item(target_id),
                );
            }
        }
        // Sharing: assignees gain Editor standing (so the inbox
        // intake access check and generic reads agree); a
        // team-shared Task grants Viewer to current team members.
        // Removal from the team closes every path because standing
        // requires an active membership.
        for assignee in &task.assignees {
            if assignee.kind == AssigneeKind::Member {
                self.grant_direct(
                    ctx.workspace_id,
                    task.id,
                    assignee.actor_id,
                    crate::AccessLevel::Editor,
                    ctx.user_id,
                )?;
            }
        }
        if team_shared {
            let members = self.active_memberships(ctx.workspace_id)?;
            for membership in members {
                if membership.user_id != ctx.user_id {
                    self.grant_direct(
                        ctx.workspace_id,
                        task.id,
                        membership.user_id,
                        crate::AccessLevel::Viewer,
                        ctx.user_id,
                    )?;
                }
            }
        }
        self.mirror_choice_property(ctx, task.id, "Status", Some(TaskStatus::NotStarted.slug()))?;
        if let Some(priority) = task.priority {
            self.mirror_choice_property(ctx, task.id, "Priority", Some(priority.slug()))?;
        }
        let member_ids: Vec<crate::Id> = task
            .assignees
            .iter()
            .filter(|a| a.kind == AssigneeKind::Member)
            .map(|a| a.actor_id)
            .collect();
        self.mirror_person_property(task.id, "Assignees", &member_ids)?;
        self.emit(
            ctx.workspace_id,
            "task.created",
            Some(ctx.user_id),
            serde_json::json!({
                "task_id": task.id.to_hex(),
                "origin_kind": spec.origin.map(|o| format!("{:?}", o.kind)),
            }),
        )?;
        // Assignment side effects: inbox entries for members,
        // sessions for agents.
        let assignees_snapshot = task.assignees.clone();
        for assignee in &assignees_snapshot {
            self.apply_assignment_effects(ctx, &task, assignee)?;
        }
        // Project-level agent rule: a Task entering a Project
        // starts sessions for the Project's agent assignees.
        if let Some(project_id) = task.project_id {
            if let Some(project) = self.project_by_id(project_id)? {
                for assignee in project.assignees.clone() {
                    if assignee.kind == AssigneeKind::Agent
                        && !task
                            .assignees
                            .iter()
                            .any(|a| a.actor_id == assignee.actor_id)
                    {
                        self.start_task_session(ctx, &task, assignee.actor_id)?;
                    }
                }
            }
        }
        Ok(task)
    }

    /// Inbox + session effects of one assignment. Member: a Task
    /// Assignment Entry. Agent: a Task Session record plus its
    /// link posted into the Discussion.
    fn apply_assignment_effects(
        &self,
        ctx: &ActorContext,
        task: &Task,
        assignee: &Assignee,
    ) -> DomainResult<()> {
        match assignee.kind {
            AssigneeKind::Member => {
                if assignee.actor_id != ctx.user_id {
                    let seq = self.emit(
                        ctx.workspace_id,
                        "task.assigned",
                        Some(ctx.user_id),
                        serde_json::json!({
                            "task_id": task.id.to_hex(),
                            "assignee": assignee.actor_id.to_hex(),
                        }),
                    )?;
                    self.raise_inbox_entry(
                        ctx.workspace_id,
                        assignee.actor_id,
                        task.id,
                        crate::InboxReason::TaskAssignment,
                        &ctx.user_id.to_hex(),
                        seq,
                    )?;
                }
                Ok(())
            }
            AssigneeKind::Agent => self.start_task_session(ctx, task, assignee.actor_id),
        }
    }

    fn start_task_session(
        &self,
        ctx: &ActorContext,
        task: &Task,
        agent_id: crate::Id,
    ) -> DomainResult<()> {
        let session = TaskSession {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            task_id: task.id,
            agent_id,
            state: SessionState::Running,
            started_at: self.now(),
            ended_at: None,
        };
        self.save(coll::TASK_SESSIONS, &session.id.to_hex(), &session)?;
        // The session is discoverable from the Task: a system
        // comment in the Discussion links to it.
        let comment = DiscussionComment {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            owner_item_id: task.id,
            author_id: ctx.user_id,
            body: RichText::paragraph(format!("Task session started: {}", session.id.to_hex())),
            system_ref: Some(session.id.to_hex()),
            created_at: self.now(),
            edited_at: None,
        };
        self.save(coll::DISCUSSION, &comment.id.to_hex(), &comment)?;
        self.emit(
            ctx.workspace_id,
            "task.session_started",
            Some(ctx.user_id),
            serde_json::json!({
                "task_id": task.id.to_hex(),
                "session_id": session.id.to_hex(),
                "agent_id": agent_id.to_hex(),
            }),
        )?;
        Ok(())
    }

    pub fn task_sessions(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
    ) -> DomainResult<Vec<TaskSession>> {
        let _ = self.require_task(ctx, task_id)?;
        let all: Vec<TaskSession> = self.scan(coll::TASK_SESSIONS, "")?;
        Ok(all
            .into_iter()
            .filter(|s| s.task_id == task_id && s.workspace_id == ctx.workspace_id)
            .collect())
    }

    /// Bulk creation from a Document checklist (S12 Section 4.2):
    /// one Task per selected item, in selection order, Document
    /// as Origin; empty items are skipped and reported, never
    /// aborting the rest. The checklist items remain in the
    /// Document body — this API reads texts, it does not consume
    /// them.
    pub fn create_tasks_bulk_from_checklist(
        &self,
        ctx: &ActorContext,
        document_id: crate::Id,
        item_texts: &[String],
        team_context: bool,
    ) -> DomainResult<BulkOutcome> {
        // The Document must be openable by the creator.
        let _ = self.require_level(ctx, document_id, crate::AccessLevel::Viewer)?;
        let mut outcome = BulkOutcome {
            created: Vec::new(),
            skipped: Vec::new(),
        };
        for (index, text) in item_texts.iter().enumerate() {
            if text.trim().is_empty() {
                outcome.skipped.push((index, text.clone()));
                continue;
            }
            match self.create_task(
                ctx,
                CreateTask {
                    title: text.clone(),
                    origin: Some(OriginLink {
                        kind: OriginKind::Document,
                        target_item_id: Some(document_id),
                    }),
                    team_context,
                    ..Default::default()
                },
            ) {
                Ok(task) => outcome.created.push(task),
                Err(_) => outcome.skipped.push((index, text.clone())),
            }
        }
        Ok(outcome)
    }

    // ---------------------------------------------------------- projects

    #[allow(clippy::too_many_arguments)]
    pub fn create_project(
        &self,
        ctx: &ActorContext,
        name: &str,
        description: RichText,
        priority: Option<Priority>,
        assignees: Vec<(crate::Id, AssigneeKind)>,
        due_date: Option<TaskDate>,
        team_shared: bool,
    ) -> DomainResult<Project> {
        let name = validate_project_name(name)?;
        self.validate_assignees(ctx, &assignees)?;
        if let Some(d) = &due_date {
            validate_task_date(d)?;
        }
        let item = self.create_item(ctx, "Project", &name)?;
        let now = self.now();
        let mut list: Vec<Assignee> = Vec::new();
        for (actor_id, kind) in &assignees {
            if !list.iter().any(|a| a.actor_id == *actor_id) {
                list.push(Assignee {
                    actor_id: *actor_id,
                    kind: *kind,
                    assigned_at: now,
                });
            }
        }
        let project = Project {
            id: item.id,
            workspace_id: ctx.workspace_id,
            name,
            description,
            status: ProjectStatus::NotStarted,
            priority,
            assignees: list,
            creator_id: ctx.user_id,
            due_date,
            team_shared,
            deleted: false,
            created_at: now,
            updated_at: now,
        };
        self.save_project(&project)?;
        for assignee in &project.assignees {
            if assignee.kind == AssigneeKind::Member {
                self.grant_direct(
                    ctx.workspace_id,
                    project.id,
                    assignee.actor_id,
                    crate::AccessLevel::Editor,
                    ctx.user_id,
                )?;
            }
        }
        if team_shared {
            for membership in self.active_memberships(ctx.workspace_id)? {
                if membership.user_id != ctx.user_id {
                    self.grant_direct(
                        ctx.workspace_id,
                        project.id,
                        membership.user_id,
                        crate::AccessLevel::Viewer,
                        ctx.user_id,
                    )?;
                }
            }
        }
        self.mirror_choice_property(
            ctx,
            project.id,
            "Status",
            Some(ProjectStatus::NotStarted.slug()),
        )?;
        if let Some(priority) = project.priority {
            self.mirror_choice_property(ctx, project.id, "Priority", Some(priority.slug()))?;
        }
        self.emit(
            ctx.workspace_id,
            "project.created",
            Some(ctx.user_id),
            serde_json::json!({ "project_id": project.id.to_hex() }),
        )?;
        Ok(project)
    }

    pub fn set_project_status(
        &self,
        ctx: &ActorContext,
        project_id: crate::Id,
        status: ProjectStatus,
    ) -> DomainResult<Project> {
        let mut project = self.require_project(ctx, project_id)?;
        if !project.can_control(ctx.user_id) && ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "only the creator and assignees control this project",
            ));
        }
        project.status = status;
        project.updated_at = self.now();
        self.save_project(&project)?;
        self.mirror_choice_property(ctx, project.id, "Status", Some(status.slug()))?;
        Ok(project)
    }

    /// Deleting a Project never deletes its Tasks (rule 6): they
    /// become project-free, Links kept.
    pub fn delete_project(&self, ctx: &ActorContext, project_id: crate::Id) -> DomainResult<()> {
        let mut project = self.require_project(ctx, project_id)?;
        if project.creator_id != ctx.user_id && ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "only the creator may delete this project",
            ));
        }
        project.deleted = true;
        project.updated_at = self.now();
        self.save_project(&project)?;
        if let Some(mut item) = self.item_by_id(project_id)? {
            item.deleted = true;
            item.updated_at = self.now();
            self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        }
        let tasks: Vec<Task> = self.scan(coll::TASKS, "")?;
        for mut task in tasks
            .into_iter()
            .filter(|t| t.project_id == Some(project_id) && t.deleted_at.is_none())
        {
            task.project_id = None;
            task.updated_at = self.now();
            self.save_task(&task)?;
        }
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "project.deleted",
            "project",
            &project_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    // ---------------------------------------------------------- mutation

    pub fn get_task(&self, ctx: &ActorContext, task_id: crate::Id) -> DomainResult<Task> {
        self.require_task(ctx, task_id)
    }

    pub fn get_project(&self, ctx: &ActorContext, project_id: crate::Id) -> DomainResult<Project> {
        self.require_project(ctx, project_id)
    }

    pub fn rename_task(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        title: &str,
    ) -> DomainResult<Task> {
        let mut task = self.require_control_task(ctx, task_id)?;
        task.title = validate_title(title)?;
        task.updated_at = self.now();
        self.save_task(&task)?;
        if let Some(mut item) = self.item_by_id(task_id)? {
            item.title = task.title.clone();
            item.updated_at = self.now();
            self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        }
        Ok(task)
    }

    /// Explicit status change. Completion is explicit only: this
    /// (or the code-change machinery) is the sole path to
    /// Completed. Completion resolves Assignees' Assignment
    /// Entries; reopening recreates them.
    pub fn set_task_status(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        status: TaskStatus,
    ) -> DomainResult<Task> {
        let task = self.require_control_task(ctx, task_id)?;
        self.apply_status_change(ctx, task, status, "human", None, Some(ctx.user_id))
    }

    fn apply_status_change(
        &self,
        ctx: &ActorContext,
        mut task: Task,
        status: TaskStatus,
        cause_class: &str,
        cause_ref: Option<String>,
        actor_id: Option<crate::Id>,
    ) -> DomainResult<Task> {
        let from = task.status;
        if from == status {
            return Ok(task); // idempotent no-op
        }
        let was_completed = from == TaskStatus::Completed;
        task.status = status;
        task.updated_at = self.now();
        self.save_task(&task)?;
        self.mirror_choice_property(ctx, task.id, "Status", Some(status.slug()))?;
        self.record_status_history(&task, actor_id, from, status, cause_class, cause_ref)?;
        self.emit(
            ctx.workspace_id,
            "task.status_changed",
            actor_id,
            serde_json::json!({
                "task_id": task.id.to_hex(),
                "from": from.label(),
                "to": status.label(),
                "cause_class": cause_class,
            }),
        )?;
        // S05 effects.
        let member_assignees: Vec<crate::Id> = task
            .assignees
            .iter()
            .filter(|a| a.kind == AssigneeKind::Member)
            .map(|a| a.actor_id)
            .collect();
        if status == TaskStatus::Completed {
            for member in &member_assignees {
                self.resolve_inbox_reason(
                    ctx.workspace_id,
                    *member,
                    task.id,
                    crate::InboxReason::TaskAssignment,
                    None,
                )?;
            }
        } else if was_completed {
            // Reopening recreates Assignment Entries.
            for member in &member_assignees {
                if *member != ctx.user_id {
                    let seq = self.emit(
                        ctx.workspace_id,
                        "task.reopened",
                        Some(ctx.user_id),
                        serde_json::json!({ "task_id": task.id.to_hex() }),
                    )?;
                    self.raise_inbox_entry(
                        ctx.workspace_id,
                        *member,
                        task.id,
                        crate::InboxReason::TaskAssignment,
                        &ctx.user_id.to_hex(),
                        seq,
                    )?;
                }
            }
        }
        Ok(task)
    }

    /// The code-change status-move machinery (S12 Section 4.7,
    /// brief ladder): branch created -> In Progress, change
    /// opened -> In Review, merge -> Completed. Never backwards;
    /// a Canceled Task is never moved; every move (and every
    /// ignored event) records its cause. The event producer is a
    /// later milestone; causes arrive here as values.
    pub fn apply_code_change_cause(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        cause: CodeChangeCause,
        cause_ref: &str,
    ) -> DomainResult<Task> {
        let task = self.require_task(ctx, task_id)?;
        let target = cause.target_status();
        if task.status == TaskStatus::Canceled {
            self.record_status_history(
                &task,
                None,
                task.status,
                task.status,
                "automatic-ignored",
                Some(cause_ref.to_string()),
            )?;
            return Ok(task);
        }
        let current_rank = task.status.rank().unwrap_or(0);
        let target_rank = target.rank().unwrap_or(0);
        if target_rank <= current_rank {
            // Never backwards; an event at or below the current
            // status is recorded as ignored-by-rule.
            if target != task.status {
                self.record_status_history(
                    &task,
                    None,
                    task.status,
                    task.status,
                    "automatic-ignored",
                    Some(cause_ref.to_string()),
                )?;
            }
            return Ok(task);
        }
        self.apply_status_change(
            ctx,
            task,
            target,
            "automatic",
            Some(cause_ref.to_string()),
            None,
        )
    }

    /// The M5 automation producer (S19 Section 4.2): apply a
    /// computed target Status with the cause recorded as automatic
    /// and the causing reference named. The guards are the pass's:
    /// never backwards, and a Canceled Task is never moved. The
    /// manual-override rule is evaluated by the caller, which can
    /// see the host event's time; ignored applications are still
    /// recorded in the history, as the machinery requires.
    pub fn apply_automation_status(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        target: TaskStatus,
        cause_ref: &str,
    ) -> DomainResult<Task> {
        let task = self.require_task(ctx, task_id)?;
        if task.status == TaskStatus::Canceled {
            self.record_status_history(
                &task,
                None,
                task.status,
                task.status,
                "automatic-ignored",
                Some(cause_ref.to_string()),
            )?;
            return Ok(task);
        }
        let current_rank = task.status.rank().unwrap_or(0);
        let target_rank = target.rank().unwrap_or(0);
        if target_rank <= current_rank {
            if target != task.status {
                self.record_status_history(
                    &task,
                    None,
                    task.status,
                    task.status,
                    "automatic-ignored",
                    Some(cause_ref.to_string()),
                )?;
            }
            return Ok(task);
        }
        self.apply_status_change(
            ctx,
            task,
            target,
            "automatic",
            Some(cause_ref.to_string()),
            None,
        )
    }

    pub fn set_task_priority(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        priority: Option<Priority>,
    ) -> DomainResult<Task> {
        let mut task = self.require_control_task(ctx, task_id)?;
        task.priority = priority;
        task.updated_at = self.now();
        self.save_task(&task)?;
        self.mirror_choice_property(ctx, task.id, "Priority", priority.map(|p| p.slug()))?;
        Ok(task)
    }

    pub fn set_task_dates(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        start_date: Option<TaskDate>,
        due_date: Option<TaskDate>,
    ) -> DomainResult<Task> {
        if let Some(d) = &start_date {
            validate_task_date(d)?;
        }
        if let Some(d) = &due_date {
            validate_task_date(d)?;
        }
        let mut task = self.require_control_task(ctx, task_id)?;
        task.start_date = start_date;
        task.due_date = due_date;
        task.updated_at = self.now();
        self.save_task(&task)?;
        Ok(task)
    }

    pub fn set_task_description(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        description: RichText,
    ) -> DomainResult<Task> {
        let mut task = self.require_control_task(ctx, task_id)?;
        task.description = if description.is_empty() {
            RichText::default()
        } else {
            description
        };
        task.updated_at = self.now();
        self.save_task(&task)?;
        Ok(task)
    }

    /// Assign (idempotent) one actor. Member assignment raises
    /// the inbox entry; agent assignment starts a session.
    pub fn assign_task(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        actor_id: crate::Id,
        kind: AssigneeKind,
    ) -> DomainResult<Task> {
        let mut task = self.require_control_task(ctx, task_id)?;
        self.validate_assignees(ctx, &[(actor_id, kind)])?;
        if task.is_assignee(actor_id) {
            return Ok(task); // idempotent no-op
        }
        let assignee = Assignee {
            actor_id,
            kind,
            assigned_at: self.now(),
        };
        task.assignees.push(assignee.clone());
        task.updated_at = self.now();
        self.save_task(&task)?;
        if kind == AssigneeKind::Member {
            self.grant_direct(
                ctx.workspace_id,
                task.id,
                actor_id,
                crate::AccessLevel::Editor,
                ctx.user_id,
            )?;
            let member_ids: Vec<crate::Id> = task
                .assignees
                .iter()
                .filter(|a| a.kind == AssigneeKind::Member)
                .map(|a| a.actor_id)
                .collect();
            self.mirror_person_property(task.id, "Assignees", &member_ids)?;
        }
        self.apply_assignment_effects(ctx, &task, &assignee)?;
        Ok(task)
    }

    pub fn unassign_task(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        actor_id: crate::Id,
    ) -> DomainResult<Task> {
        let mut task = self.require_control_task(ctx, task_id)?;
        let removed: Vec<Assignee> = task
            .assignees
            .iter()
            .filter(|a| a.actor_id == actor_id)
            .cloned()
            .collect();
        if removed.is_empty() {
            return Ok(task); // idempotent no-op
        }
        task.assignees.retain(|a| a.actor_id != actor_id);
        task.updated_at = self.now();
        self.save_task(&task)?;
        for assignee in &removed {
            if assignee.kind == AssigneeKind::Member {
                self.resolve_inbox_reason(
                    ctx.workspace_id,
                    actor_id,
                    task.id,
                    crate::InboxReason::TaskAssignment,
                    None,
                )?;
            }
            if assignee.kind == AssigneeKind::Agent {
                let sessions: Vec<TaskSession> = self.scan(coll::TASK_SESSIONS, "")?;
                for mut session in sessions.into_iter().filter(|s| {
                    s.task_id == task.id
                        && s.agent_id == actor_id
                        && s.state == SessionState::Running
                }) {
                    session.state = SessionState::EndedByRemoval;
                    session.ended_at = Some(self.now());
                    self.save(coll::TASK_SESSIONS, &session.id.to_hex(), &session)?;
                }
            }
        }
        Ok(task)
    }

    /// Move a Task to a Project (or to no Project). At most one
    /// Project at a time; entering a Project with agent
    /// assignees starts sessions for those agents (Section 4.5
    /// step 5, applied on entry).
    pub fn set_task_project(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        project_id: Option<crate::Id>,
    ) -> DomainResult<Task> {
        let mut task = self.require_control_task(ctx, task_id)?;
        let entering = match project_id {
            Some(pid) => {
                let project = self
                    .project_by_id(pid)?
                    .filter(|p| p.workspace_id == ctx.workspace_id && !p.deleted)
                    .ok_or_else(|| DomainError::validation("project is not in this workspace"))?;
                if task.project_id == Some(pid) {
                    None
                } else {
                    Some(project)
                }
            }
            None => None,
        };
        task.project_id = project_id;
        task.updated_at = self.now();
        self.save_task(&task)?;
        if let Some(project) = entering {
            for assignee in project.assignees.clone() {
                if assignee.kind == AssigneeKind::Agent
                    && !task
                        .assignees
                        .iter()
                        .any(|a| a.actor_id == assignee.actor_id)
                {
                    self.start_task_session(ctx, &task, assignee.actor_id)?;
                }
            }
        }
        Ok(task)
    }

    /// Soft, restorable deletion: the Task moves to Trash with a
    /// deleted-at timestamp, content intact. Standing: the
    /// creator, or an Administrator; an Assignee who did not
    /// create the Task may not delete it (established).
    pub fn delete_task(&self, ctx: &ActorContext, task_id: crate::Id) -> DomainResult<Task> {
        let mut task = self
            .task_by_id(task_id)?
            .filter(|t| t.workspace_id == ctx.workspace_id && t.deleted_at.is_none())
            .ok_or_else(|| DomainError::not_found("task not found"))?;
        if task.creator_id != ctx.user_id && ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "only the creator may delete this task",
            ));
        }
        task.deleted_at = Some(self.now());
        task.updated_at = self.now();
        self.save_task(&task)?;
        if let Some(mut item) = self.item_by_id(task_id)? {
            item.deleted = true;
            item.updated_at = self.now();
            self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        }
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "task.deleted",
            "task",
            &task_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(task)
    }

    pub fn restore_task(&self, ctx: &ActorContext, task_id: crate::Id) -> DomainResult<Task> {
        let mut task = self
            .task_by_id(task_id)?
            .filter(|t| t.workspace_id == ctx.workspace_id && t.deleted_at.is_some())
            .ok_or_else(|| DomainError::not_found("task not found in trash"))?;
        if task.creator_id != ctx.user_id && ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "only the creator may restore this task",
            ));
        }
        task.deleted_at = None;
        task.updated_at = self.now();
        self.save_task(&task)?;
        if let Some(mut item) = self.item_by_id(task_id)? {
            item.deleted = false;
            item.updated_at = self.now();
            self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        }
        Ok(task)
    }

    pub fn list_trashed_tasks(&self, ctx: &ActorContext) -> DomainResult<Vec<Task>> {
        let all: Vec<Task> = self.scan(coll::TASKS, "")?;
        Ok(all
            .into_iter()
            .filter(|t| {
                t.workspace_id == ctx.workspace_id
                    && t.deleted_at.is_some()
                    && t.creator_id == ctx.user_id
            })
            .collect())
    }

    // ---------------------------------------------------------- discussion

    /// Add a Discussion comment to a Task or Project. Viewers may
    /// comment (Commenter standing is implied by view access on
    /// this surface). Member mentions in the body create S03
    /// Comment-context mention occurrences and S05 Mention
    /// Entries for members who can open the owner.
    pub fn add_discussion_comment(
        &self,
        ctx: &ActorContext,
        owner_item_id: crate::Id,
        body: RichText,
    ) -> DomainResult<DiscussionComment> {
        // Owner must be a Task or Project the actor can view,
        // or a database record in the workspace (Phase D: the
        // CRM record page's Discussion).
        let is_task = self.task_by_id(owner_item_id)?.is_some();
        let is_project = self.project_by_id(owner_item_id)?.is_some();
        if is_task {
            let _ = self.require_task(ctx, owner_item_id)?;
        } else if is_project {
            let _ = self.require_project(ctx, owner_item_id)?;
        } else if self.is_db_record(ctx, owner_item_id)? {
            // Workspace membership is the standing, as it is
            // for the record itself.
        } else {
            return Err(DomainError::not_found("discussion owner not found"));
        }
        if body.is_empty() && body.item_mentions().is_empty() {
            return Err(DomainError::validation(
                "a comment needs text, a mention, or an attachment",
            ));
        }
        let comment = DiscussionComment {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            owner_item_id,
            author_id: ctx.user_id,
            body: body.clone(),
            system_ref: None,
            created_at: self.now(),
            edited_at: None,
        };
        self.save(coll::DISCUSSION, &comment.id.to_hex(), &comment)?;
        // Mention wiring.
        for member_id in body.member_mentions() {
            if member_id == ctx.user_id {
                continue;
            }
            let _ = self.add_mention(
                ctx,
                owner_item_id,
                crate::Endpoint::Member(member_id),
                &comment.id.to_hex(),
                crate::AnchorContext::Comment,
            );
            let seq = self.emit(
                ctx.workspace_id,
                "discussion.mention",
                Some(ctx.user_id),
                serde_json::json!({
                    "owner_item_id": owner_item_id.to_hex(),
                    "mentioned": member_id.to_hex(),
                }),
            )?;
            let _ = self.raise_inbox_entry(
                ctx.workspace_id,
                member_id,
                owner_item_id,
                crate::InboxReason::Mention,
                &ctx.user_id.to_hex(),
                seq,
            );
        }
        for item_id in body.item_mentions() {
            let _ = self.add_mention(
                ctx,
                owner_item_id,
                crate::Endpoint::Item(item_id),
                &comment.id.to_hex(),
                crate::AnchorContext::Comment,
            );
        }
        Ok(comment)
    }

    pub fn list_discussion(
        &self,
        ctx: &ActorContext,
        owner_item_id: crate::Id,
    ) -> DomainResult<Vec<DiscussionComment>> {
        if self.task_by_id(owner_item_id)?.is_some() {
            let _ = self.require_task(ctx, owner_item_id)?;
        } else if self.project_by_id(owner_item_id)?.is_some() {
            let _ = self.require_project(ctx, owner_item_id)?;
        } else if self.is_db_record(ctx, owner_item_id)? {
            // As in add_discussion_comment.
        } else {
            return Err(DomainError::not_found("discussion owner not found"));
        }
        let all: Vec<DiscussionComment> = self.scan(coll::DISCUSSION, "")?;
        let mut out: Vec<DiscussionComment> = all
            .into_iter()
            .filter(|c| c.owner_item_id == owner_item_id)
            .collect();
        out.sort_by_key(|c| c.created_at);
        Ok(out)
    }

    /// Whether a Discussion thread exists for the owner. Deleting
    /// the only comment removes the thread entirely — there is
    /// no thread record apart from its comments, so this is
    /// exactly "at least one comment".
    pub fn discussion_thread_exists(
        &self,
        ctx: &ActorContext,
        owner_item_id: crate::Id,
    ) -> DomainResult<bool> {
        Ok(!self.list_discussion(ctx, owner_item_id)?.is_empty())
    }

    pub fn edit_discussion_comment(
        &self,
        ctx: &ActorContext,
        comment_id: crate::Id,
        body: RichText,
    ) -> DomainResult<DiscussionComment> {
        let mut comment: DiscussionComment = self
            .load(coll::DISCUSSION, &comment_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("comment not found"))?;
        if comment.author_id != ctx.user_id {
            return Err(DomainError::unauthorised(
                "only the author may edit this comment",
            ));
        }
        // No prior text is exposed: the body is replaced and only
        // the edited timestamp is kept.
        comment.body = body;
        comment.edited_at = Some(self.now());
        self.save(coll::DISCUSSION, &comment.id.to_hex(), &comment)?;
        Ok(comment)
    }

    pub fn delete_discussion_comment(
        &self,
        ctx: &ActorContext,
        comment_id: crate::Id,
    ) -> DomainResult<()> {
        let comment: DiscussionComment = self
            .load(coll::DISCUSSION, &comment_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("comment not found"))?;
        let owner_creator = if let Some(task) = self.task_by_id(comment.owner_item_id)? {
            Some(task.creator_id)
        } else if let Some(project) = self.project_by_id(comment.owner_item_id)? {
            Some(project.creator_id)
        } else {
            None
        };
        if comment.author_id != ctx.user_id && owner_creator != Some(ctx.user_id) {
            return Err(DomainError::unauthorised(
                "only the author or the owner creator may delete this comment",
            ));
        }
        self.delete_record(coll::DISCUSSION, &comment_id.to_hex())
    }

    // ---------------------------------------------------------- properties gate

    /// Grant customer-records access to a member (administration
    /// act; Admin/Owner only). Recorded as a build choice: the
    /// M3 customer surface will own this standing; WP10 records
    /// it at the property layer.
    pub fn grant_customer_records_access(
        &self,
        ctx: &ActorContext,
        user_id: crate::Id,
    ) -> DomainResult<()> {
        if ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "customer-records access is granted by an administrator",
            ));
        }
        self.save(
            coll::CUSTOMER_ACCESS,
            &format!("{}:{}", ctx.workspace_id.to_hex(), user_id.to_hex()),
            &true,
        )
    }

    pub fn has_customer_records_access(
        &self,
        workspace_id: crate::Id,
        user_id: crate::Id,
    ) -> DomainResult<bool> {
        if let Some(membership) = self.active_membership(workspace_id, user_id)? {
            if membership.role != crate::Role::Member {
                return Ok(true);
            }
        }
        let granted: Option<bool> = self.load(
            coll::CUSTOMER_ACCESS,
            &format!("{}:{}", workspace_id.to_hex(), user_id.to_hex()),
        )?;
        Ok(granted.unwrap_or(false))
    }

    /// Task property values with the S12 rule-12 gate applied:
    /// Companies and Contacts values are withheld from actors
    /// without customer-records access — not shown, not counted.
    pub fn read_task_property_values(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
    ) -> DomainResult<Vec<crate::PropertyValueView>> {
        let _ = self.require_task(ctx, task_id)?;
        let values = self.read_property_values(ctx, task_id)?;
        if self.has_customer_records_access(ctx.workspace_id, ctx.user_id)? {
            return Ok(values);
        }
        Ok(values
            .into_iter()
            .filter(|v| v.definition.name != "Companies" && v.definition.name != "Contacts")
            .collect())
    }

    /// Set a Task property value under the S12 control boundary
    /// (creator + Assignees), with the rule-12 gate on the
    /// customer properties.
    pub fn set_task_property_value(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
        definition_id: crate::Id,
        value: Option<crate::Value>,
    ) -> DomainResult<()> {
        let _ = self.require_control_task(ctx, task_id)?;
        if let Some(definition) = self.definition_by_id(definition_id)? {
            if (definition.name == "Companies" || definition.name == "Contacts")
                && !self.has_customer_records_access(ctx.workspace_id, ctx.user_id)?
            {
                return Err(DomainError::unauthorised(
                    "customer-records access is required for this property",
                ));
            }
        }
        // The generic setter requires Editor standing; controllers
        // who are assignees hold it by grant, and the creator by
        // ownership. A controller without Item standing (an agent
        // assignee acting as a member context is out of scope)
        // falls back to a direct write through the same
        // validation by temporarily using the creator's standing
        // is NOT done — the error stands as the boundary.
        self.set_property_value(ctx, task_id, definition_id, value)
    }

    // ---------------------------------------------------------- views

    fn visible_tasks(&self, ctx: &ActorContext) -> DomainResult<Vec<Task>> {
        let all: Vec<Task> = self.scan(coll::TASKS, "")?;
        let mut out = Vec::new();
        for task in all
            .into_iter()
            .filter(|t| t.workspace_id == ctx.workspace_id && t.deleted_at.is_none())
        {
            // S02 filtering before grouping, sorting, counting.
            if self.can_view_task(ctx, &task)? {
                out.push(task);
            }
        }
        Ok(out)
    }

    fn sort_tasks(tasks: &mut [Task], sort: TaskSort) {
        match sort {
            TaskSort::UpdatedDesc => tasks.sort_by_key(|a| std::cmp::Reverse(a.updated_at)),
            TaskSort::CreatedDesc => tasks.sort_by_key(|a| std::cmp::Reverse(a.created_at)),
            TaskSort::DueDateAsc => tasks.sort_by(|a, b| {
                let da = a.due_date.as_ref().and_then(|d| d.effective_millis());
                let db = b.due_date.as_ref().and_then(|d| d.effective_millis());
                match (da, db) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                }
            }),
            TaskSort::PriorityOrder => {
                tasks.sort_by_key(|t| t.priority.map(|p| p.order()).unwrap_or(4))
            }
        }
    }

    /// The named views (My Tasks / Created by Me / All Tasks, or
    /// one Project's Tasks) in grouped, sorted, paginated form.
    /// The continuation token is an opaque offset over the final
    /// flattened ordering.
    #[allow(clippy::too_many_arguments)]
    pub fn query_tasks(
        &self,
        ctx: &ActorContext,
        kind: TaskViewKind,
        project_id: Option<crate::Id>,
        group_by: GroupBy,
        sort: TaskSort,
        page_token: Option<&str>,
        page_size: usize,
    ) -> DomainResult<TaskPage> {
        let mut tasks = self.visible_tasks(ctx)?;
        match kind {
            TaskViewKind::MyTasks => {
                tasks.retain(|t| t.is_assignee(ctx.user_id));
            }
            TaskViewKind::CreatedByMe => {
                tasks.retain(|t| t.creator_id == ctx.user_id);
            }
            TaskViewKind::AllTasks => {}
        }
        if let Some(pid) = project_id {
            tasks.retain(|t| t.project_id == Some(pid));
        }
        let total = tasks.len();
        // Group (over the full filtered set; pagination applies
        // to the flattened ordering inside the groups).
        let mut groups: Vec<(String, Vec<Task>)> = Vec::new();
        match group_by {
            GroupBy::None => {
                Self::sort_tasks(&mut tasks, sort);
                groups.push(("All".to_string(), tasks));
            }
            GroupBy::Priority => {
                for priority in [
                    Priority::Urgent,
                    Priority::High,
                    Priority::Medium,
                    Priority::Low,
                ] {
                    let mut members: Vec<Task> = tasks
                        .iter()
                        .filter(|t| t.priority == Some(priority))
                        .cloned()
                        .collect();
                    Self::sort_tasks(&mut members, sort);
                    groups.push((priority.label().to_string(), members));
                }
                let mut unset: Vec<Task> = tasks
                    .iter()
                    .filter(|t| t.priority.is_none())
                    .cloned()
                    .collect();
                Self::sort_tasks(&mut unset, sort);
                groups.push(("Unset".to_string(), unset));
            }
            GroupBy::Status => {
                for status in [
                    TaskStatus::NotStarted,
                    TaskStatus::InProgress,
                    TaskStatus::InReview,
                    TaskStatus::Completed,
                    TaskStatus::Canceled,
                ] {
                    let mut members: Vec<Task> = tasks
                        .iter()
                        .filter(|t| t.status == status)
                        .cloned()
                        .collect();
                    Self::sort_tasks(&mut members, sort);
                    groups.push((status.label().to_string(), members));
                }
            }
            GroupBy::Assignee => {
                // Membership grouping: a multi-Assignee Task
                // appears once per Assignee group.
                let mut names: Vec<(crate::Id, String)> = Vec::new();
                for task in &tasks {
                    for assignee in &task.assignees {
                        if !names.iter().any(|(id, _)| *id == assignee.actor_id) {
                            let label = match self.user_by_id(assignee.actor_id)? {
                                Some(user) => user.display_name,
                                None => assignee.actor_id.to_hex(),
                            };
                            names.push((assignee.actor_id, label));
                        }
                    }
                }
                names.sort_by(|a, b| a.1.cmp(&b.1));
                for (actor_id, label) in names {
                    let mut members: Vec<Task> = tasks
                        .iter()
                        .filter(|t| t.is_assignee(actor_id))
                        .cloned()
                        .collect();
                    Self::sort_tasks(&mut members, sort);
                    groups.push((label, members));
                }
                let mut unassigned: Vec<Task> = tasks
                    .iter()
                    .filter(|t| t.assignees.is_empty())
                    .cloned()
                    .collect();
                Self::sort_tasks(&mut unassigned, sort);
                groups.push(("Unassigned".to_string(), unassigned));
            }
        }
        // Pagination over the flattened final ordering.
        let offset: usize = page_token
            .and_then(|t| t.strip_prefix("off:"))
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        let page_size = if page_size == 0 { 50 } else { page_size };
        let mut remaining = offset;
        let mut budget = page_size;
        let mut out_groups: Vec<TaskGroup> = Vec::new();
        for (label, members) in groups {
            if remaining >= members.len() {
                remaining -= members.len();
                continue;
            }
            let slice: Vec<Task> = members.into_iter().skip(remaining).take(budget).collect();
            budget = budget.saturating_sub(slice.len());
            remaining = 0;
            if !slice.is_empty() {
                out_groups.push(TaskGroup {
                    label,
                    tasks: slice,
                });
            }
            if budget == 0 {
                break;
            }
        }
        let consumed = offset + page_size;
        let next_token = if consumed < total {
            Some(format!("off:{consumed}"))
        } else {
            None
        };
        Ok(TaskPage {
            groups: out_groups,
            total,
            next_token,
        })
    }

    /// Board form: columns are the four non-Canceled statuses.
    pub fn board_tasks(
        &self,
        ctx: &ActorContext,
        kind: TaskViewKind,
        project_id: Option<crate::Id>,
    ) -> DomainResult<Vec<TaskGroup>> {
        let page = self.query_tasks(
            ctx,
            kind,
            project_id,
            GroupBy::Status,
            TaskSort::UpdatedDesc,
            None,
            usize::MAX / 2,
        )?;
        // Board columns are the four non-Canceled statuses,
        // present even when empty.
        let mut columns: Vec<TaskGroup> = Vec::new();
        for status in [
            TaskStatus::NotStarted,
            TaskStatus::InProgress,
            TaskStatus::InReview,
            TaskStatus::Completed,
        ] {
            let tasks = page
                .groups
                .iter()
                .find(|g| g.label == status.label())
                .map(|g| g.tasks.clone())
                .unwrap_or_default();
            columns.push(TaskGroup {
                label: status.label().to_string(),
                tasks,
            });
        }
        Ok(columns)
    }

    /// Timeline form: grouped by Priority; a Task's span runs
    /// from its Start Date (or creation) to its Due Date;
    /// dateless Tasks are listed unplotted, never omitted.
    pub fn timeline_tasks(
        &self,
        ctx: &ActorContext,
        kind: TaskViewKind,
    ) -> DomainResult<Vec<(String, Vec<TimelineSpan>)>> {
        let mut tasks = self.visible_tasks(ctx)?;
        match kind {
            TaskViewKind::MyTasks => tasks.retain(|t| t.is_assignee(ctx.user_id)),
            TaskViewKind::CreatedByMe => tasks.retain(|t| t.creator_id == ctx.user_id),
            TaskViewKind::AllTasks => {}
        }
        let mut out: Vec<(String, Vec<TimelineSpan>)> = Vec::new();
        let mut buckets: Vec<(String, Vec<Task>)> = Vec::new();
        for priority in [
            Priority::Urgent,
            Priority::High,
            Priority::Medium,
            Priority::Low,
        ] {
            buckets.push((
                priority.label().to_string(),
                tasks
                    .iter()
                    .filter(|t| t.priority == Some(priority))
                    .cloned()
                    .collect(),
            ));
        }
        buckets.push((
            "Unset".to_string(),
            tasks
                .iter()
                .filter(|t| t.priority.is_none())
                .cloned()
                .collect(),
        ));
        for (label, members) in buckets {
            let spans = members
                .into_iter()
                .map(|task| {
                    let end = task.due_date.as_ref().and_then(|d| d.effective_millis());
                    let start = task
                        .start_date
                        .as_ref()
                        .and_then(|d| d.effective_millis())
                        .or(Some(task.created_at));
                    TimelineSpan {
                        plotted: end.is_some(),
                        start_millis: if end.is_some() { start } else { None },
                        end_millis: end,
                        task,
                    }
                })
                .collect();
            out.push((label, spans));
        }
        Ok(out)
    }

    pub fn list_projects(&self, ctx: &ActorContext) -> DomainResult<Vec<Project>> {
        let all: Vec<Project> = self.scan(coll::PROJECTS, "")?;
        let mut out = Vec::new();
        for project in all
            .into_iter()
            .filter(|p| p.workspace_id == ctx.workspace_id && !p.deleted)
        {
            if self.can_view_project(ctx, &project)? {
                out.push(project);
            }
        }
        Ok(out)
    }

    // ---------------------------------------------------------- saved views

    #[allow(clippy::too_many_arguments)]
    pub fn create_saved_view(
        &self,
        ctx: &ActorContext,
        name: &str,
        target: &str,
        view_kind: TaskViewKind,
        group_by: GroupBy,
        sort: TaskSort,
        status_filter: Option<TaskStatus>,
        priority_filter: Option<Priority>,
        team_shared: bool,
    ) -> DomainResult<SavedTaskView> {
        if target != "Tasks" && target != "Projects" {
            return Err(DomainError::validation(
                "saved view target must be Tasks or Projects",
            ));
        }
        let view = SavedTaskView {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            owner_id: ctx.user_id,
            name: crate::foundation::validate_name(name, "saved view name")?,
            target: target.to_string(),
            view_kind,
            group_by,
            sort,
            status_filter,
            priority_filter,
            team_shared,
            created_at: self.now(),
        };
        self.save(coll::SAVED_VIEWS, &view.id.to_hex(), &view)?;
        Ok(view)
    }

    pub fn list_saved_views(&self, ctx: &ActorContext) -> DomainResult<Vec<SavedTaskView>> {
        let all: Vec<SavedTaskView> = self.scan(coll::SAVED_VIEWS, "")?;
        Ok(all
            .into_iter()
            .filter(|v| {
                v.workspace_id == ctx.workspace_id && (v.owner_id == ctx.user_id || v.team_shared)
            })
            .collect())
    }

    pub fn apply_saved_view(
        &self,
        ctx: &ActorContext,
        view_id: crate::Id,
    ) -> DomainResult<TaskPage> {
        let view: SavedTaskView = self
            .load(coll::SAVED_VIEWS, &view_id.to_hex())?
            .filter(|v: &SavedTaskView| {
                v.workspace_id == ctx.workspace_id && (v.owner_id == ctx.user_id || v.team_shared)
            })
            .ok_or_else(|| DomainError::not_found("saved view not found"))?;
        let mut page = self.query_tasks(
            ctx,
            view.view_kind,
            None,
            view.group_by,
            view.sort,
            None,
            usize::MAX / 2,
        )?;
        if view.status_filter.is_some() || view.priority_filter.is_some() {
            for group in page.groups.iter_mut() {
                group.tasks.retain(|t| {
                    view.status_filter.map(|s| t.status == s).unwrap_or(true)
                        && view
                            .priority_filter
                            .map(|p| t.priority == Some(p))
                            .unwrap_or(true)
                });
            }
            page.groups.retain(|g| !g.tasks.is_empty());
            page.total = page.groups.iter().map(|g| g.tasks.len()).sum();
        }
        Ok(page)
    }

    /// Live pill rendering for a Task mention: resolved at read
    /// from the current record; a viewer who cannot open the
    /// Task sees the inaccessible-reference result (None here).
    pub fn task_pill(
        &self,
        ctx: &ActorContext,
        task_id: crate::Id,
    ) -> DomainResult<Option<(String, TaskStatus, Option<Priority>)>> {
        match self.require_task(ctx, task_id) {
            Ok(task) => Ok(Some((task.title, task.status, task.priority))),
            Err(_) => Ok(None),
        }
    }
}

impl<S: Store> Domain<S> {
    /// Whether the id names a row of one of the workspace's
    /// databases (Phase D): discussions attach to records
    /// as they do to tasks and projects.
    fn is_db_record(&self, ctx: &ActorContext, id: crate::Id) -> DomainResult<bool> {
        let Some(record) = self.db_record(id)? else {
            return Ok(false);
        };
        let Some(object) = self.db_object(record.object_id)? else {
            return Ok(false);
        };
        Ok(object.workspace_id == ctx.workspace_id)
    }
}

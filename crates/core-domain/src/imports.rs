//! WP18 — Imports and migration (S25).
//!
//! No import has an effect without a Plan and a preview: the
//! Plan states the source, the target, the field mapping, the
//! importer's timezone for timezone-less source times, and the
//! duplicate policy, and staging checks the importer's standing
//! for the whole Plan before anything is classified. The
//! preview classifies every object (will-create, will-update,
//! will-skip, will-fail, each with its reason), and the Batch
//! outcome must match the preview exactly under unchanged
//! state. Batches record per-object outcomes as they go, so an
//! interrupted Batch resumes from the first object without a
//! recorded outcome. The Source Identity Map is shared across
//! Batches and Members: a source object is created once, and
//! concurrent Batches serialise on it. Undo deletes what a
//! Batch created except objects since built upon, which are
//! reported not undone with the dependency named. Imports are
//! quiet: no historical Inbox Entries, one completion
//! notification record for the importer, assignee notification
//! only when the Plan chose it. No Import artefact claims to
//! be a Sync.

use crate::databases::{CellValue, FieldType};
use crate::documents::Placement;
use crate::richtext::RichText;
use crate::tasks::{CreateTask, TaskStatus};
use crate::{coll, ActorContext, Domain, DomainError, DomainResult, Endpoint, Id, Store};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportTarget {
    Object(Id),
    Tasks,
    Documents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../../apps/ui/src/api-types.ts",
        rename_all = "snake_case"
    )
)]
pub enum DuplicatePolicy {
    Skip,
    Update,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct FieldMapping {
    pub source_field: String,
    /// A field identifier (hex) for Object targets; one of
    /// title / description / status / assignee_email / due_date
    /// for Tasks; title / body for Documents.
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ImportObject {
    pub source_id: String,
    pub fields: Vec<(String, String)>,
}

impl ImportObject {
    pub fn get(&self, field: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ImportPlan {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub created_by: Id,
    pub source_kind: String,
    #[cfg_attr(
        feature = "ts",
        ts(type = "{ \"Object\": string } | \"Tasks\" | \"Documents\"")
    )]
    pub target: ImportTarget,
    pub mapping: Vec<FieldMapping>,
    /// Target field (or built-in name) -> default raw value,
    /// applied when a source object carries no value.
    pub defaults: Vec<(String, String)>,
    /// Source fields the importer has decided to drop. Every
    /// source field must be mapped, defaulted, or ignored
    /// before a Plan stages (see the module documentation).
    pub ignored_fields: Vec<String>,
    /// The importer's stated offset from UTC, in minutes, used
    /// for timezone-less source times.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub timezone_offset_minutes: i64,
    /// The importer's IANA zone for timezone-less source
    /// times (Phase E item 34). When set, it wins over the
    /// fixed offset: local times convert through the real
    /// tz database, correctly across DST transitions.
    #[serde(default)]
    pub timezone: Option<String>,
    pub currency: String,
    pub duplicate_policy: DuplicatePolicy,
    pub notify_assignees: bool,
    pub objects: Vec<ImportObject>,
    pub executed: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub enum PreviewClass {
    Create,
    Update,
    Skip,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PreviewEntry {
    pub source_id: String,
    pub class: PreviewClass,
    pub reason: String,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub target_id: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct BatchOutcome {
    pub source_id: String,
    /// created | updated | skipped | failed | undone |
    /// not_undone
    pub outcome: String,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub target_id: Option<Id>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ImportBatch {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub item_id: Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub plan_id: Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub importer_id: Id,
    /// in_progress | completed | partially_undone | undone
    pub state: String,
    pub outcomes: Vec<BatchOutcome>,
    /// The single completion notification record for the
    /// importer, naming counts by class.
    pub notification: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub completed_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct IdentityMapEntry {
    workspace_id: Id,
    source_kind: String,
    source_id: String,
    target_id: Id,
    batch_id: Id,
    /// Field identifier (hex) -> canonical text of the value
    /// the import last wrote, the baseline the Update-conflict
    /// rule compares against.
    written: Vec<(String, String)>,
}

/// The immediate cells and deferred relation references an
/// import object parses into.
type ParsedValues = (Vec<(Id, CellValue)>, Vec<(Id, String)>);

/// An update's result: the new written baseline and the names
/// of member-edited fields that were kept.
type UpdateResult = (Vec<(String, String)>, Vec<String>);

fn canonical(value: &CellValue) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// Days from civil date (Howard Hinnant's algorithm), for the
/// small date parsers below.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn parse_date(raw: &str) -> DomainResult<(i64, i64, i64)> {
    let parts: Vec<&str> = raw.trim().split('-').collect();
    if parts.len() != 3 {
        return Err(DomainError::validation(format!(
            "not a YYYY-MM-DD date: {raw}"
        )));
    }
    let (y, m, d) = (
        parts[0].parse::<i64>(),
        parts[1].parse::<i64>(),
        parts[2].parse::<i64>(),
    );
    match (y, m, d) {
        (Ok(y), Ok(m), Ok(d)) if (1..=12).contains(&m) && (1..=31).contains(&d) => Ok((y, m, d)),
        _ => Err(DomainError::validation(format!("not a valid date: {raw}"))),
    }
}

/// Parse a source datetime for a plan: through the
/// plan's zone when it names one (real tz rules), else
/// at the plan's fixed offset. Bare epoch-millisecond
/// values are instants already and never zone-shifted.
fn parse_plan_datetime_ms(raw: &str, plan: &ImportPlan) -> DomainResult<i64> {
    if let Some(zone_name) = &plan.timezone {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit() || c == '-') {
            if let Ok(ms) = trimmed.parse::<i64>() {
                return Ok(ms);
            }
        }
        let zone = crate::tz::load_zone(zone_name)
            .ok_or_else(|| DomainError::validation(format!("unknown time zone: {zone_name}")))?;
        let local_ms = parse_local_datetime_ms(raw, 0)?;
        return Ok(crate::tz::local_to_utc_ms(&zone, local_ms));
    }
    parse_local_datetime_ms(raw, plan.timezone_offset_minutes)
}

fn parse_local_datetime_ms(raw: &str, offset_minutes: i64) -> DomainResult<i64> {
    let raw = raw.trim();
    if !raw.is_empty() && raw.chars().all(|c| c.is_ascii_digit() || c == '-') {
        if let Ok(ms) = raw.parse::<i64>() {
            return Ok(ms);
        }
    }
    // YYYY-MM-DDTHH:MM[:SS], timezone-less: read in the Plan's
    // stated timezone.
    let (date_part, time_part) = raw
        .split_once('T')
        .ok_or_else(|| DomainError::validation(format!("not an ISO datetime: {raw}")))?;
    let (y, m, d) = parse_date(date_part)?;
    let time: Vec<&str> = time_part.split(':').collect();
    if time.len() < 2 {
        return Err(DomainError::validation(format!(
            "not an ISO datetime: {raw}"
        )));
    }
    let hh: i64 = time[0]
        .parse()
        .map_err(|_| DomainError::validation("bad hour"))?;
    let mm: i64 = time[1]
        .parse()
        .map_err(|_| DomainError::validation("bad minute"))?;
    let ss: i64 = if time.len() > 2 {
        time[2]
            .parse()
            .map_err(|_| DomainError::validation("bad second"))?
    } else {
        0
    };
    let days = days_from_civil(y, m, d);
    Ok(((days * 24 + hh) * 60 + mm) * 60_000 + ss * 1000 - offset_minutes * 60_000)
}

impl<S: Store> Domain<S> {
    fn member_by_email(
        &self,
        workspace_id: Id,
        email: &str,
    ) -> DomainResult<Option<crate::Membership>> {
        for membership in self.active_memberships(workspace_id)? {
            if let Some(user) = self.user_by_id(membership.user_id)? {
                if user.email.eq_ignore_ascii_case(email) {
                    return Ok(Some(membership));
                }
            }
        }
        Ok(None)
    }

    fn rows_of(&self, object_id: Id) -> DomainResult<Vec<crate::databases::DbRecord>> {
        let rows: Vec<crate::databases::DbRecord> = self.scan(coll::DB_RECORDS, "")?;
        Ok(rows
            .into_iter()
            .filter(|r| r.object_id == object_id && !r.deleted)
            .collect())
    }

    fn map_key(workspace_id: Id, source_kind: &str, source_id: &str) -> String {
        format!("{}:{}:{}", workspace_id.to_hex(), source_kind, source_id)
    }

    fn map_entry(
        &self,
        workspace_id: Id,
        source_kind: &str,
        source_id: &str,
    ) -> DomainResult<Option<IdentityMapEntry>> {
        let key = Self::map_key(workspace_id, source_kind, source_id);
        let entry: Option<IdentityMapEntry> = self.load(coll::IMPORT_IDENTITY_MAP, &key)?;
        Ok(entry.filter(|e| e.workspace_id == workspace_id))
    }

    fn save_map_entry(&self, entry: &IdentityMapEntry) -> DomainResult<()> {
        let key = Self::map_key(entry.workspace_id, &entry.source_kind, &entry.source_id);
        self.save(coll::IMPORT_IDENTITY_MAP, &key, entry)
    }

    fn remove_map_entry(
        &self,
        workspace_id: Id,
        source_kind: &str,
        source_id: &str,
    ) -> DomainResult<()> {
        let key = Self::map_key(workspace_id, source_kind, source_id);
        self.delete_record(coll::IMPORT_IDENTITY_MAP, &key)
    }

    /// Stage a Plan. Authorisation for the whole Plan is checked
    /// here: the importer must hold creation standing on the
    /// target (Editor on the Object; membership for the Tasks
    /// and Documents targets), every mapping target must be a
    /// writable field, and every source field must be mapped,
    /// defaulted, or explicitly ignored.
    #[allow(clippy::too_many_arguments)]
    pub fn stage_import(
        &self,
        ctx: &ActorContext,
        source_kind: &str,
        target: ImportTarget,
        mapping: Vec<FieldMapping>,
        defaults: Vec<(String, String)>,
        ignored_fields: Vec<String>,
        timezone_offset_minutes: i64,
        timezone: Option<String>,
        currency: &str,
        duplicate_policy: DuplicatePolicy,
        notify_assignees: bool,
        objects: Vec<ImportObject>,
    ) -> DomainResult<ImportPlan> {
        if let Some(zone) = &timezone {
            if crate::tz::load_zone(zone).is_none() {
                return Err(DomainError::validation(format!(
                    "unknown time zone: {zone}"
                )));
            }
        }
        if objects.is_empty() {
            return Err(DomainError::validation(
                "an import plan stages at least one object",
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for object in &objects {
            if !seen.insert(object.source_id.clone()) {
                return Err(DomainError::validation(format!(
                    "duplicate source identity in the plan: {}",
                    object.source_id
                )));
            }
        }
        let mut targets_seen = std::collections::BTreeSet::new();
        for map in &mapping {
            if !targets_seen.insert(map.target.clone()) {
                return Err(DomainError::validation(format!(
                    "two source fields map to the same target: {}",
                    map.target
                )));
            }
        }
        match &target {
            ImportTarget::Object(object_id) => {
                let object = self
                    .db_object(*object_id)?
                    .filter(|o| o.workspace_id == ctx.workspace_id)
                    .ok_or_else(|| DomainError::not_found("object not found"))?;
                self.require_level(ctx, object.id, crate::AccessLevel::Editor)?;
                let fields = self.db_fields(object.id)?;
                for map in &mapping {
                    let field_id = Id::parse(&map.target).ok_or_else(|| {
                        DomainError::validation(format!("not a field identifier: {}", map.target))
                    })?;
                    let field = fields.iter().find(|f| f.id == field_id).ok_or_else(|| {
                        DomainError::validation(format!(
                            "no such field on the object: {}",
                            map.target
                        ))
                    })?;
                    if field.system
                        || matches!(field.field_type, FieldType::Formula | FieldType::FilesRef)
                    {
                        return Err(DomainError::validation(format!(
                            "field {} is computed or system-managed and cannot be imported into",
                            field.name
                        )));
                    }
                }
            }
            ImportTarget::Tasks => {
                let allowed = [
                    "title",
                    "description",
                    "status",
                    "assignee_email",
                    "due_date",
                ];
                for map in &mapping {
                    if !allowed.contains(&map.target.as_str()) {
                        return Err(DomainError::validation(format!(
                            "tasks imports map only: {}",
                            allowed.join(", ")
                        )));
                    }
                }
                if !mapping.iter().any(|m| m.target == "title") {
                    return Err(DomainError::validation("a tasks import must map a title"));
                }
            }
            ImportTarget::Documents => {
                let allowed = ["title", "body"];
                for map in &mapping {
                    if !allowed.contains(&map.target.as_str()) {
                        return Err(DomainError::validation(
                            "document imports map only: title, body",
                        ));
                    }
                }
                if !mapping.iter().any(|m| m.target == "title") {
                    return Err(DomainError::validation(
                        "a document import must map a title",
                    ));
                }
            }
        }
        // Every source field's fate is decided before staging.
        let mapped: std::collections::BTreeSet<&str> =
            mapping.iter().map(|m| m.source_field.as_str()).collect();
        let ignored: std::collections::BTreeSet<&str> =
            ignored_fields.iter().map(|f| f.as_str()).collect();
        for object in &objects {
            for (field, _) in &object.fields {
                if !mapped.contains(field.as_str()) && !ignored.contains(field.as_str()) {
                    return Err(DomainError::validation(format!(
                        "source field '{field}' is neither mapped nor ignored; \
                         an unmapped value with no declared fate refuses the plan"
                    )));
                }
            }
        }
        let plan = ImportPlan {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            created_by: ctx.user_id,
            source_kind: source_kind.to_string(),
            target,
            mapping,
            defaults,
            ignored_fields,
            timezone_offset_minutes,
            timezone,
            currency: if currency.is_empty() {
                "USD".to_string()
            } else {
                currency.to_string()
            },
            duplicate_policy,
            notify_assignees,
            objects,
            executed: false,
            created_at: self.clock.now_millis(),
        };
        self.save(coll::IMPORT_PLANS, &plan.id.to_hex(), &plan)?;
        Ok(plan)
    }

    pub fn import_plan(&self, plan_id: Id) -> DomainResult<Option<ImportPlan>> {
        self.load(coll::IMPORT_PLANS, &plan_id.to_hex())
    }

    fn mapped_value<'a>(
        plan: &'a ImportPlan,
        object: &'a ImportObject,
        target: &str,
    ) -> Option<&'a str> {
        let source_field = plan
            .mapping
            .iter()
            .find(|m| m.target == target)?
            .source_field
            .as_str();
        if let Some(value) = object.get(source_field) {
            if !value.is_empty() {
                return Some(value);
            }
        }
        plan.defaults
            .iter()
            .find(|(t, _)| t == target)
            .map(|(_, v)| v.as_str())
    }

    /// Parse one raw source value into a cell for `field`.
    /// Relation values stay raw here; they resolve in the
    /// execution's second pass.
    fn parse_cell(
        &self,
        _ctx: &ActorContext,
        plan: &ImportPlan,
        field: &crate::databases::FieldDefinition,
        raw: &str,
    ) -> DomainResult<CellValue> {
        let raw = raw.trim();
        match field.field_type {
            FieldType::Text => Ok(CellValue::Text(raw.to_string())),
            FieldType::LongText => Ok(CellValue::Text(raw.to_string())),
            FieldType::Url => Ok(CellValue::Url(raw.to_string())),
            FieldType::Email => Ok(CellValue::Email(raw.to_string())),
            FieldType::Phone => Ok(CellValue::Phone(raw.to_string())),
            FieldType::Number => raw
                .parse::<f64>()
                .map(CellValue::Number)
                .map_err(|_| DomainError::validation(format!("not a number: {raw}"))),
            FieldType::Currency => {
                let mut parts = raw.split_whitespace();
                let amount: f64 = parts
                    .next()
                    .and_then(|p| p.parse().ok())
                    .ok_or_else(|| DomainError::validation(format!("not an amount: {raw}")))?;
                let code = parts.next().unwrap_or(&plan.currency).to_string();
                Ok(CellValue::Currency {
                    micros: (amount * 1_000_000.0).round() as i64,
                    code,
                })
            }
            FieldType::Checkbox => match raw.to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" => Ok(CellValue::Bool(true)),
                "false" | "no" | "0" | "" => Ok(CellValue::Bool(false)),
                _ => Err(DomainError::validation(format!(
                    "not a checkbox value: {raw}"
                ))),
            },
            FieldType::Date => {
                parse_date(raw)?;
                Ok(CellValue::Date(raw.to_string()))
            }
            FieldType::DateTime => parse_plan_datetime_ms(raw, plan).map(CellValue::DateTime),
            FieldType::Select => {
                let option = field
                    .options
                    .iter()
                    .find(|o| o.active && (o.value == raw || o.label == raw))
                    .ok_or_else(|| {
                        DomainError::validation(format!("no active option matches: {raw}"))
                    })?;
                Ok(CellValue::Choice(option.value.clone()))
            }
            FieldType::MultiSelect => {
                let mut values = Vec::new();
                for part in raw.split(',') {
                    let part = part.trim();
                    if part.is_empty() {
                        continue;
                    }
                    let option = field
                        .options
                        .iter()
                        .find(|o| o.active && (o.value == part || o.label == part))
                        .ok_or_else(|| {
                            DomainError::validation(format!("no active option matches: {part}"))
                        })?;
                    values.push(option.value.clone());
                }
                Ok(CellValue::Choices(values))
            }
            FieldType::TextArray => Ok(CellValue::TextArray(
                raw.split(',')
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty())
                    .collect(),
            )),
            FieldType::Json => serde_json::from_str(raw)
                .map(CellValue::Json)
                .map_err(|_| DomainError::validation(format!("not JSON: {raw}"))),
            FieldType::Rating => raw
                .parse::<u8>()
                .map(CellValue::Rating)
                .map_err(|_| DomainError::validation(format!("not a rating: {raw}"))),
            FieldType::Relation => Ok(CellValue::Text(raw.to_string())),
            other => Err(DomainError::validation(format!(
                "field type {other:?} cannot be imported from text"
            ))),
        }
    }

    /// The values an object would write, split into immediate
    /// cells and deferred relation references (field, source
    /// identity of the target).
    fn object_values(
        &self,
        ctx: &ActorContext,
        plan: &ImportPlan,
        object: &ImportObject,
        object_id: Id,
    ) -> DomainResult<ParsedValues> {
        let fields = self.db_fields(object_id)?;
        let mut cells = Vec::new();
        let mut relations = Vec::new();
        for map in &plan.mapping {
            let Some(field_id) = Id::parse(&map.target) else {
                continue;
            };
            let Some(field) = fields.iter().find(|f| f.id == field_id) else {
                continue;
            };
            let raw = match object.get(&map.source_field) {
                Some(value) if !value.is_empty() => value.to_string(),
                _ => match plan.defaults.iter().find(|(t, _)| *t == map.target) {
                    Some((_, value)) => value.clone(),
                    None => continue,
                },
            };
            if field.field_type == FieldType::Relation {
                relations.push((field_id, raw));
            } else {
                cells.push((field_id, self.parse_cell(ctx, plan, field, &raw)?));
            }
        }
        Ok((cells, relations))
    }

    fn title_field_of(&self, object_id: Id) -> DomainResult<Option<Id>> {
        let fields = self.db_fields(object_id)?;
        if let Some(field) = fields.iter().find(|f| f.name == "name") {
            return Ok(Some(field.id));
        }
        Ok(fields
            .iter()
            .find(|f| matches!(f.field_type, FieldType::Text | FieldType::LongText))
            .map(|f| f.id))
    }

    /// Classify every staged object. Pure with respect to the
    /// current state: the same classification drives execution.
    pub fn preview_import(
        &self,
        ctx: &ActorContext,
        plan_id: Id,
    ) -> DomainResult<Vec<PreviewEntry>> {
        let plan = self
            .import_plan(plan_id)?
            .filter(|p| p.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("import plan not found"))?;
        let mut entries = Vec::new();
        for object in &plan.objects {
            entries.push(self.classify(ctx, &plan, object)?);
        }
        Ok(entries)
    }

    fn classify(
        &self,
        ctx: &ActorContext,
        plan: &ImportPlan,
        object: &ImportObject,
    ) -> DomainResult<PreviewEntry> {
        let fail = |reason: String| PreviewEntry {
            source_id: object.source_id.clone(),
            class: PreviewClass::Fail,
            reason,
            target_id: None,
        };
        // Relation references must resolve: a target source
        // identity in this plan or already in the map.
        if let ImportTarget::Object(object_id) = plan.target {
            match self.object_values(ctx, plan, object, object_id) {
                Ok((_, relations)) => {
                    for (_, raw) in &relations {
                        let in_plan = plan.objects.iter().any(|o| &o.source_id == raw);
                        let in_map = self
                            .map_entry(ctx.workspace_id, &plan.source_kind, raw)?
                            .is_some();
                        if !in_plan && !in_map {
                            return Ok(fail(format!(
                                "relation target '{raw}' is neither in this plan nor already imported"
                            )));
                        }
                    }
                }
                Err(error) => return Ok(fail(error.message().to_string())),
            }
        }
        if let Some(entry) =
            self.map_entry(ctx.workspace_id, &plan.source_kind, &object.source_id)?
        {
            if !matches!(plan.target, ImportTarget::Object(_)) {
                return Ok(PreviewEntry {
                    source_id: object.source_id.clone(),
                    class: PreviewClass::Skip,
                    reason:
                        "already imported (the Update policy applies to registry object imports)"
                            .to_string(),
                    target_id: Some(entry.target_id),
                });
            }
            return Ok(match plan.duplicate_policy {
                DuplicatePolicy::Skip => PreviewEntry {
                    source_id: object.source_id.clone(),
                    class: PreviewClass::Skip,
                    reason: "already imported (source identity map)".to_string(),
                    target_id: Some(entry.target_id),
                },
                DuplicatePolicy::Update => PreviewEntry {
                    source_id: object.source_id.clone(),
                    class: PreviewClass::Update,
                    reason: "already imported; source changes will be applied, member-edited fields kept".to_string(),
                    target_id: Some(entry.target_id),
                },
            });
        }
        // Natural-key duplicate against a record the import did
        // not create: skipped under both policies (member data
        // is never overwritten by a duplicate match).
        if let ImportTarget::Object(object_id) = plan.target {
            if let Some(title_field) = self.title_field_of(object_id)? {
                let title_target = title_field.to_hex();
                if let Some(title) = Self::mapped_value(plan, object, &title_target) {
                    let title = title.to_string();
                    let rows = self.rows_of(object_id)?;
                    for row in rows {
                        if row.cells.get(&title_field.to_hex())
                            == Some(&CellValue::Text(title.clone()))
                        {
                            return Ok(PreviewEntry {
                                source_id: object.source_id.clone(),
                                class: PreviewClass::Skip,
                                reason: "matches an existing record the import did not create"
                                    .to_string(),
                                target_id: Some(row.id),
                            });
                        }
                    }
                }
            }
        }
        match &plan.target {
            ImportTarget::Tasks => {
                if Self::mapped_value(plan, object, "title").is_none() {
                    return Ok(fail("no title value".to_string()));
                }
                if let Some(email) = Self::mapped_value(plan, object, "assignee_email") {
                    if self.member_by_email(ctx.workspace_id, email)?.is_none() {
                        return Ok(fail(format!("assignee is not a member: {email}")));
                    }
                }
                if let Some(status) = Self::mapped_value(plan, object, "status") {
                    if parse_task_status(status).is_none() {
                        return Ok(fail(format!("unknown task status: {status}")));
                    }
                }
            }
            ImportTarget::Documents => {
                if Self::mapped_value(plan, object, "title").is_none() {
                    return Ok(fail("no title value".to_string()));
                }
            }
            ImportTarget::Object(_) => {}
        }
        Ok(PreviewEntry {
            source_id: object.source_id.clone(),
            class: PreviewClass::Create,
            reason: "new object".to_string(),
            target_id: None,
        })
    }

    fn batch_for_plan(&self, plan_id: Id) -> DomainResult<Option<ImportBatch>> {
        let batches: Vec<ImportBatch> = self.scan(coll::IMPORT_BATCHES, "")?;
        Ok(batches
            .into_iter()
            .filter(|b| b.plan_id == plan_id)
            .max_by_key(|b| b.created_at))
    }

    pub fn import_batch(&self, batch_id: Id) -> DomainResult<Option<ImportBatch>> {
        self.load(coll::IMPORT_BATCHES, &batch_id.to_hex())
    }

    /// Execute a Plan into a Batch, resuming an interrupted
    /// Batch for the same Plan from the first object without a
    /// recorded outcome.
    pub fn execute_import(&self, ctx: &ActorContext, plan_id: Id) -> DomainResult<ImportBatch> {
        let mut plan = self
            .import_plan(plan_id)?
            .filter(|p| p.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("import plan not found"))?;
        let mut batch = match self.batch_for_plan(plan_id)? {
            Some(batch) if batch.state == "in_progress" => batch,
            Some(batch) if batch.state == "completed" => return Ok(batch),
            _ => {
                let item = self.create_item(ctx, "ImportBatch", "Import batch")?;
                let batch = ImportBatch {
                    item_id: item.id,
                    workspace_id: ctx.workspace_id,
                    plan_id,
                    importer_id: ctx.user_id,
                    state: "in_progress".to_string(),
                    outcomes: Vec::new(),
                    notification: None,
                    created_at: self.clock.now_millis(),
                    completed_at: None,
                };
                self.save(coll::IMPORT_BATCHES, &batch.item_id.to_hex(), &batch)?;
                batch
            }
        };
        // Pass 1: creates, updates, skips, failures.
        let mut created_targets: Vec<(String, Id)> = batch
            .outcomes
            .iter()
            .filter(|o| o.outcome == "created" || o.outcome == "updated")
            .filter_map(|o| o.target_id.map(|t| (o.source_id.clone(), t)))
            .collect();
        for object in &plan.objects {
            if batch
                .outcomes
                .iter()
                .any(|o| o.source_id == object.source_id)
            {
                continue;
            }
            let entry = self.classify(ctx, &plan, object)?;
            let outcome = match entry.class {
                PreviewClass::Skip => BatchOutcome {
                    source_id: object.source_id.clone(),
                    outcome: "skipped".to_string(),
                    target_id: entry.target_id,
                    reason: entry.reason.clone(),
                },
                PreviewClass::Fail => BatchOutcome {
                    source_id: object.source_id.clone(),
                    outcome: "failed".to_string(),
                    target_id: None,
                    reason: entry.reason.clone(),
                },
                PreviewClass::Create => {
                    match self.execute_create(ctx, &plan, object, batch.item_id) {
                        Ok((target_id, written)) => {
                            self.save_map_entry(&IdentityMapEntry {
                                workspace_id: ctx.workspace_id,
                                source_kind: plan.source_kind.clone(),
                                source_id: object.source_id.clone(),
                                target_id,
                                batch_id: batch.item_id,
                                written,
                            })?;
                            created_targets.push((object.source_id.clone(), target_id));
                            BatchOutcome {
                                source_id: object.source_id.clone(),
                                outcome: "created".to_string(),
                                target_id: Some(target_id),
                                reason: "created".to_string(),
                            }
                        }
                        Err(error) => BatchOutcome {
                            source_id: object.source_id.clone(),
                            outcome: "failed".to_string(),
                            target_id: None,
                            reason: error.message().to_string(),
                        },
                    }
                }
                PreviewClass::Update => {
                    let target_id = entry.target_id.unwrap_or(Id(0));
                    match self.execute_update(ctx, &plan, object, target_id) {
                        Ok((written, kept)) => {
                            if let Some(mut map) = self.map_entry(
                                ctx.workspace_id,
                                &plan.source_kind,
                                &object.source_id,
                            )? {
                                map.written = written;
                                map.batch_id = batch.item_id;
                                self.save_map_entry(&map)?;
                            }
                            created_targets.push((object.source_id.clone(), target_id));
                            BatchOutcome {
                                source_id: object.source_id.clone(),
                                outcome: "updated".to_string(),
                                target_id: Some(target_id),
                                reason: if kept.is_empty() {
                                    "updated".to_string()
                                } else {
                                    format!(
                                        "updated; member-edited fields kept: {}",
                                        kept.join(", ")
                                    )
                                },
                            }
                        }
                        Err(error) => BatchOutcome {
                            source_id: object.source_id.clone(),
                            outcome: "failed".to_string(),
                            target_id: Some(target_id),
                            reason: error.message().to_string(),
                        },
                    }
                }
            };
            batch.outcomes.push(outcome);
            self.save(coll::IMPORT_BATCHES, &batch.item_id.to_hex(), &batch)?;
        }
        // Pass 2: relation cells, now that every target exists.
        if let ImportTarget::Object(object_id) = plan.target {
            let target_by_source: std::collections::HashMap<String, Id> =
                created_targets.into_iter().collect();
            for object in &plan.objects {
                let Some(&target_id) = target_by_source.get(&object.source_id) else {
                    continue;
                };
                let (_, relations) = self
                    .object_values(ctx, &plan, object, object_id)
                    .unwrap_or_default();
                for (field_id, raw) in relations {
                    let resolved = target_by_source.get(&raw).copied().or_else(|| {
                        self.map_entry(ctx.workspace_id, &plan.source_kind, &raw)
                            .ok()
                            .flatten()
                            .map(|e| e.target_id)
                    });
                    if let Some(resolved) = resolved {
                        let _ = self.set_cell(
                            ctx,
                            target_id,
                            field_id,
                            Some(CellValue::Relation(vec![resolved])),
                        );
                    }
                }
            }
        }
        batch.state = "completed".to_string();
        batch.completed_at = Some(self.clock.now_millis());
        let count = |name: &str| batch.outcomes.iter().filter(|o| o.outcome == name).count();
        batch.notification = Some(format!(
            "Import complete: {} created, {} updated, {} skipped, {} failed.",
            count("created"),
            count("updated"),
            count("skipped"),
            count("failed")
        ));
        self.save(coll::IMPORT_BATCHES, &batch.item_id.to_hex(), &batch)?;
        plan.executed = true;
        self.save(coll::IMPORT_PLANS, &plan.id.to_hex(), &plan)?;
        Ok(batch)
    }

    fn execute_create(
        &self,
        ctx: &ActorContext,
        plan: &ImportPlan,
        object: &ImportObject,
        batch_id: Id,
    ) -> DomainResult<(Id, Vec<(String, String)>)> {
        let _ = batch_id;
        match &plan.target {
            ImportTarget::Object(object_id) => {
                let (cells, _) = self.object_values(ctx, plan, object, *object_id)?;
                let row = self.create_row(ctx, *object_id, cells.clone())?;
                let written = cells
                    .iter()
                    .map(|(field_id, value)| (field_id.to_hex(), canonical(value)))
                    .collect();
                Ok((row.id, written))
            }
            ImportTarget::Tasks => {
                let title = Self::mapped_value(plan, object, "title")
                    .unwrap_or("Imported task")
                    .to_string();
                let mut create = CreateTask {
                    title,
                    team_context: true,
                    ..Default::default()
                };
                if let Some(description) = Self::mapped_value(plan, object, "description") {
                    create.description = RichText::from_plain(description);
                }
                let wanted_status =
                    Self::mapped_value(plan, object, "status").and_then(parse_task_status);
                if let Some(email) = Self::mapped_value(plan, object, "assignee_email") {
                    if let Some(member) = self.member_by_email(ctx.workspace_id, email)? {
                        create.assignees =
                            vec![(member.user_id, crate::tasks::AssigneeKind::Member)];
                    }
                }
                if let Some(due) = Self::mapped_value(plan, object, "due_date") {
                    let (dy, dm, dd) = parse_date(due)?;
                    let tz_offset_minutes =
                        match &plan.timezone {
                            Some(zone_name) => crate::tz::local_midnight_utc_ms(
                                zone_name, dy, dm as u32, dd as u32,
                            )
                            .and_then(|midnight| crate::tz::offset_minutes_at(zone_name, midnight))
                            .unwrap_or(plan.timezone_offset_minutes),
                            None => plan.timezone_offset_minutes,
                        };
                    create.due_date = Some(crate::tasks::TaskDate {
                        date: due.to_string(),
                        time: None,
                        tz_offset_minutes: tz_offset_minutes as i32,
                    });
                }
                let task = self.create_task(ctx, create)?;
                if let Some(status) = wanted_status {
                    if status != TaskStatus::NotStarted {
                        self.set_task_status(ctx, task.id, status)?;
                    }
                }
                if !plan.notify_assignees {
                    // The Tasks substrate raises an assignment
                    // Entry on creation; S25 gives the choice to
                    // the Plan, so an unchosen notification is
                    // withdrawn before it is ever seen. When the
                    // Plan does choose notification, the
                    // substrate's own raise is the delivery —
                    // exactly one Entry either way it is asked
                    // for, none when it is not.
                    for assignee in &task.assignees {
                        let _ = self.remove_entry_for_member(
                            ctx.workspace_id,
                            assignee.actor_id,
                            task.id,
                        );
                    }
                }
                Ok((task.id, Vec::new()))
            }
            ImportTarget::Documents => {
                let title = Self::mapped_value(plan, object, "title")
                    .unwrap_or("Imported document")
                    .to_string();
                let body = Self::mapped_value(plan, object, "body")
                    .unwrap_or("")
                    .to_string();
                let document = self.create_document(
                    ctx,
                    &title,
                    Placement::Root,
                    RichText::from_plain(&body),
                )?;
                Ok((document.id, Vec::new()))
            }
        }
    }

    fn execute_update(
        &self,
        ctx: &ActorContext,
        plan: &ImportPlan,
        object: &ImportObject,
        target_id: Id,
    ) -> DomainResult<UpdateResult> {
        match &plan.target {
            ImportTarget::Object(object_id) => {
                let (cells, _) = self.object_values(ctx, plan, object, *object_id)?;
                let map = self
                    .map_entry(ctx.workspace_id, &plan.source_kind, &object.source_id)?
                    .ok_or_else(|| DomainError::not_found("identity map entry missing"))?;
                let record = self
                    .db_record(target_id)?
                    .ok_or_else(|| DomainError::not_found("record not found"))?;
                let fields = self.db_fields(*object_id)?;
                let mut written = map.written.clone();
                let mut kept = Vec::new();
                for (field_id, value) in &cells {
                    let key = field_id.to_hex();
                    let current = record.cells.get(&key);
                    let baseline = written.iter().find(|(f, _)| f == &key).map(|(_, v)| v);
                    let member_edited = match (current, baseline) {
                        (Some(current), Some(baseline)) => canonical(current) != *baseline,
                        (Some(_), None) => true,
                        _ => false,
                    };
                    if member_edited {
                        if let Some(field) = fields.iter().find(|f| f.id == *field_id) {
                            kept.push(field.name.clone());
                        }
                        continue;
                    }
                    self.set_cell(ctx, target_id, *field_id, Some(value.clone()))?;
                    written.retain(|(f, _)| f != &key);
                    written.push((key, canonical(value)));
                }
                Ok((written, kept))
            }
            _ => Err(DomainError::validation(
                "the Update duplicate policy applies to registry object imports",
            )),
        }
    }

    /// Undo a Batch: delete what it created, except objects
    /// since built upon — those are reported not undone with
    /// the dependency named.
    pub fn undo_import(&self, ctx: &ActorContext, batch_id: Id) -> DomainResult<ImportBatch> {
        let mut batch = self
            .import_batch(batch_id)?
            .filter(|b| b.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("import batch not found"))?;
        let plan = self
            .import_plan(batch.plan_id)?
            .ok_or_else(|| DomainError::not_found("import plan not found"))?;
        let created: Vec<BatchOutcome> = batch
            .outcomes
            .iter()
            .filter(|o| o.outcome == "created")
            .cloned()
            .collect();
        for outcome in created.iter().rev() {
            let Some(target_id) = outcome.target_id else {
                continue;
            };
            let blocker = self.undo_blocker(ctx, target_id)?;
            let slot = batch
                .outcomes
                .iter_mut()
                .find(|o| o.source_id == outcome.source_id)
                .expect("outcome present");
            match blocker {
                Some(reason) => {
                    slot.outcome = "not_undone".to_string();
                    slot.reason = reason;
                }
                None => {
                    let deleted = match &plan.target {
                        ImportTarget::Object(_) => self.delete_row(ctx, target_id),
                        ImportTarget::Tasks => self.delete_task(ctx, target_id).map(|_| ()),
                        ImportTarget::Documents => self.delete_document(ctx, target_id),
                    };
                    match deleted {
                        Ok(()) => {
                            self.remove_map_entry(
                                ctx.workspace_id,
                                &plan.source_kind,
                                &outcome.source_id,
                            )?;
                            slot.outcome = "undone".to_string();
                            slot.reason = "deleted by undo".to_string();
                        }
                        Err(error) => {
                            slot.outcome = "not_undone".to_string();
                            slot.reason = error.message().to_string();
                        }
                    }
                }
            }
            self.save(coll::IMPORT_BATCHES, &batch.item_id.to_hex(), &batch)?;
        }
        let any_not_undone = batch.outcomes.iter().any(|o| o.outcome == "not_undone");
        let any_undone = batch.outcomes.iter().any(|o| o.outcome == "undone");
        batch.state = if any_not_undone {
            "partially_undone".to_string()
        } else if any_undone {
            "undone".to_string()
        } else {
            batch.state.clone()
        };
        self.save(coll::IMPORT_BATCHES, &batch.item_id.to_hex(), &batch)?;
        Ok(batch)
    }

    fn undo_blocker(&self, ctx: &ActorContext, target_id: Id) -> DomainResult<Option<String>> {
        // An external Link onto the object.
        let backlinks = self.backlinks(ctx, Endpoint::Item(target_id), 0)?;
        if let Some(link) = backlinks.first() {
            return Ok(Some(format!(
                "built upon: linked from {}",
                if link.source_label.is_empty() {
                    "another item".to_string()
                } else {
                    link.source_label.clone()
                }
            )));
        }
        // A CRM association targeting it.
        if let Some(holder) = self.crm_records_referencing(ctx.workspace_id, target_id)? {
            return Ok(Some(format!(
                "built upon: on the timeline of record {}",
                holder.to_hex()
            )));
        }
        // A relation cell on another record referencing it.
        let objects: Vec<crate::databases::ObjectDefinition> = self
            .scan(coll::DB_OBJECTS, "")?
            .into_iter()
            .filter(|o: &crate::databases::ObjectDefinition| o.workspace_id == ctx.workspace_id)
            .collect();
        for object in objects {
            for row in self.rows_of(object.id)? {
                if row.id == target_id {
                    continue;
                }
                for value in row.cells.values() {
                    if let CellValue::Relation(targets) = value {
                        if targets.contains(&target_id) {
                            return Ok(Some(format!(
                                "built upon: referenced by record {}",
                                row.id.to_hex()
                            )));
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    /// The failure report: one line per failed object with its
    /// reason and original values, in a form that can be
    /// corrected and re-imported.
    pub fn import_failure_report(&self, ctx: &ActorContext, batch_id: Id) -> DomainResult<String> {
        let batch = self
            .import_batch(batch_id)?
            .filter(|b| b.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("import batch not found"))?;
        let plan = self
            .import_plan(batch.plan_id)?
            .ok_or_else(|| DomainError::not_found("import plan not found"))?;
        let mut lines = vec!["source_id\treason\tvalues".to_string()];
        for outcome in &batch.outcomes {
            if outcome.outcome != "failed" {
                continue;
            }
            let values = plan
                .objects
                .iter()
                .find(|o| o.source_id == outcome.source_id)
                .map(|o| {
                    o.fields
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .unwrap_or_default();
            lines.push(format!(
                "{}\t{}\t{}",
                outcome.source_id, outcome.reason, values
            ));
        }
        Ok(lines.join("\n"))
    }

    /// Where an imported Item came from: its Batch and source
    /// identity, or None for a native Item.
    pub fn import_provenance(
        &self,
        workspace_id: Id,
        item_id: Id,
    ) -> DomainResult<Option<(Id, String, String)>> {
        let entries: Vec<IdentityMapEntry> = self.scan(coll::IMPORT_IDENTITY_MAP, "")?;
        Ok(entries
            .into_iter()
            .find(|e| e.workspace_id == workspace_id && e.target_id == item_id)
            .map(|e| (e.batch_id, e.source_kind, e.source_id)))
    }
}

fn parse_task_status(raw: &str) -> Option<TaskStatus> {
    match raw.trim().to_ascii_lowercase().replace(' ', "_").as_str() {
        "not_started" | "todo" | "open" => Some(TaskStatus::NotStarted),
        "in_progress" | "doing" => Some(TaskStatus::InProgress),
        "in_review" | "review" => Some(TaskStatus::InReview),
        "completed" | "complete" | "done" => Some(TaskStatus::Completed),
        "canceled" | "cancelled" => Some(TaskStatus::Canceled),
        _ => None,
    }
}

// ---------------------------------------------------------------------
// Source adapters (entry 137): every source is an adapter over
// the one Plan / preview / Batch contract.
// ---------------------------------------------------------------------

/// Tabular data: headers plus rows of text cells. The source
/// identity is the value of an `id` column when present, else
/// the row number.
pub fn tabular_objects(headers: &[String], rows: Vec<Vec<String>>) -> Vec<ImportObject> {
    let id_column = headers.iter().position(|h| h.eq_ignore_ascii_case("id"));
    rows.into_iter()
        .enumerate()
        .map(|(index, row)| {
            let source_id = id_column
                .and_then(|col| row.get(col).cloned())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| format!("row-{}", index + 1));
            let fields = headers
                .iter()
                .cloned()
                .zip(row.into_iter().chain(std::iter::repeat(String::new())))
                .collect();
            ImportObject { source_id, fields }
        })
        .collect()
}

/// Markdown files become document-shaped objects: the title is
/// the first heading, or the file name without its extension.
pub fn markdown_objects(files: Vec<(String, String)>) -> Vec<ImportObject> {
    files
        .into_iter()
        .map(|(name, text)| {
            let title = text
                .lines()
                .find(|line| line.starts_with("# "))
                .map(|line| line[2..].trim().to_string())
                .unwrap_or_else(|| name.trim_end_matches(".md").to_string());
            ImportObject {
                source_id: name.clone(),
                fields: vec![("title".to_string(), title), ("body".to_string(), text)],
            }
        })
        .collect()
}

/// A document/notes source export: objects with id, title, and
/// body fields.
pub fn notes_objects(export: &[serde_json::Value]) -> Vec<ImportObject> {
    export
        .iter()
        .filter_map(|entry| {
            let id = entry["id"].as_str()?.to_string();
            Some(ImportObject {
                source_id: id,
                fields: vec![
                    (
                        "title".to_string(),
                        entry["title"].as_str().unwrap_or("").to_string(),
                    ),
                    (
                        "body".to_string(),
                        entry["body"].as_str().unwrap_or("").to_string(),
                    ),
                ],
            })
        })
        .collect()
}

/// A task-tracker source export: objects with id, title,
/// status, assignee, and due fields in the source's names,
/// ready for mapping onto the Tasks target.
pub fn task_tracker_objects(export: &[serde_json::Value]) -> Vec<ImportObject> {
    export
        .iter()
        .filter_map(|entry| {
            let id = entry["id"].as_str()?.to_string();
            let mut fields = vec![(
                "title".to_string(),
                entry["name"]
                    .as_str()
                    .or(entry["title"].as_str())
                    .unwrap_or("")
                    .to_string(),
            )];
            if let Some(status) = entry["status"].as_str() {
                fields.push(("status".to_string(), status.to_string()));
            }
            if let Some(assignee) = entry["assignee_email"].as_str() {
                fields.push(("assignee".to_string(), assignee.to_string()));
            }
            if let Some(due) = entry["due"].as_str() {
                fields.push(("due".to_string(), due.to_string()));
            }
            Some(ImportObject {
                source_id: id,
                fields,
            })
        })
        .collect()
}

/// A team-chat source export: channels become document-shaped
/// objects (name as title, the exported transcript as body).
/// The adapter imports the archive as documents; it does not
/// pretend to recreate live channels.
pub fn chat_export_objects(export: &[serde_json::Value]) -> Vec<ImportObject> {
    export
        .iter()
        .filter_map(|entry| {
            let id = entry["id"].as_str()?.to_string();
            Some(ImportObject {
                source_id: id,
                fields: vec![
                    (
                        "title".to_string(),
                        entry["name"].as_str().unwrap_or("").to_string(),
                    ),
                    (
                        "body".to_string(),
                        entry["transcript"].as_str().unwrap_or("").to_string(),
                    ),
                ],
            })
        })
        .collect()
}

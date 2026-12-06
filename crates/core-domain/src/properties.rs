//! WP4 — Properties and tags (specification pass S06).
//!
//! Definitions and values are separate records. A definition is
//! identified by its identifier, never by its name; values key off
//! the definition identifier, so a rename never retargets a value.
//! Choice values hold option identifiers; option labels live on the
//! definition. Deleting an option that is in use requires an
//! explicit remap-or-clear decision; deleting a definition removes
//! its values in the same atomic step, after a confirmation that
//! names the affected item count; built-in definitions cannot be
//! deleted at all.

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;
use serde::{Deserialize, Serialize};

/// Default text ceiling for a Text definition, in characters.
pub const DEFAULT_TEXT_CEILING: usize = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ItemTag {
    item_id: crate::Id,
    tag_id: crate::Id,
}

/// What to do with values that use an option being deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionDecision {
    /// Rewrite every affected value to this surviving option id.
    Remap(String),
    /// Remove the option from every affected value (a single-choice
    /// value is cleared entirely).
    ClearValues,
}

#[derive(Debug, Clone)]
pub struct PropertyValueView {
    pub definition: crate::PropertyDefinition,
    /// The effective value: the stored value where present, else
    /// the definition default, else None.
    pub value: Option<crate::Value>,
    /// True when the value comes from a stored record rather than
    /// the definition default.
    pub stored: bool,
}

fn slugify(label: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in label.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        out.push_str("option");
    }
    out
}

fn normalise_name(name: &str) -> String {
    name.trim().to_lowercase()
}

pub(crate) fn valid_calendar_date(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        s[0..4].parse::<i64>(),
        s[5..7].parse::<u32>(),
        s[8..10].parse::<u32>(),
    ) else {
        return false;
    };
    if !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    day <= days_in_month
}

impl<S: Store> Domain<S> {
    // ------------------------------------------------------- seeding

    /// The built-in definition registry, created with every
    /// workspace. Exactly the sets fixed by the pass and its
    /// observation amendments. The Priority label set is
    /// established by the S12 pass (Low, Medium, High, Urgent),
    /// seeded with no default: a new Task's Priority is unset
    /// until someone sets it (the S12 observation amendment).
    ///
    /// The caller holds the domain write lock (workspace creation).
    pub fn seed_builtin_definitions(
        &self,
        workspace_id: crate::Id,
        created_by: crate::Id,
    ) -> DomainResult<()> {
        type DefSpec = (
            &'static str,
            crate::ValueType,
            crate::Cardinality,
            Vec<&'static str>,
            Option<crate::Value>,
        );
        let sets: Vec<(&str, Vec<DefSpec>)> = vec![
            (
                "Task",
                vec![
                    (
                        "Status",
                        crate::ValueType::SingleChoice,
                        crate::Cardinality::Single,
                        vec![
                            "Not Started",
                            "In Progress",
                            "In Review",
                            "Completed",
                            "Canceled",
                        ],
                        Some(crate::Value::Choice(vec!["not-started".to_string()])),
                    ),
                    (
                        "Priority",
                        crate::ValueType::SingleChoice,
                        crate::Cardinality::Single,
                        vec!["Low", "Medium", "High", "Urgent"],
                        None,
                    ),
                    (
                        "Assignees",
                        crate::ValueType::Person,
                        crate::Cardinality::Multiple,
                        vec![],
                        None,
                    ),
                    (
                        "Due Date",
                        crate::ValueType::Date,
                        crate::Cardinality::Single,
                        vec![],
                        None,
                    ),
                    (
                        "Start Date",
                        crate::ValueType::Date,
                        crate::Cardinality::Single,
                        vec![],
                        None,
                    ),
                    (
                        "Companies",
                        crate::ValueType::ItemReference,
                        crate::Cardinality::Multiple,
                        vec![],
                        None,
                    ),
                    (
                        "Contacts",
                        crate::ValueType::ItemReference,
                        crate::Cardinality::Multiple,
                        vec![],
                        None,
                    ),
                ],
            ),
            (
                "Project",
                vec![
                    (
                        "Status",
                        crate::ValueType::SingleChoice,
                        crate::Cardinality::Single,
                        vec!["Not Started", "In Progress", "Completed"],
                        Some(crate::Value::Choice(vec!["not-started".to_string()])),
                    ),
                    (
                        "Priority",
                        crate::ValueType::SingleChoice,
                        crate::Cardinality::Single,
                        vec!["Low", "Medium", "High", "Urgent"],
                        None,
                    ),
                    (
                        "Assignees",
                        crate::ValueType::Person,
                        crate::Cardinality::Multiple,
                        vec![],
                        None,
                    ),
                    (
                        "Due Date",
                        crate::ValueType::Date,
                        crate::Cardinality::Single,
                        vec![],
                        None,
                    ),
                ],
            ),
            (
                "Company",
                vec![
                    (
                        "Stage",
                        crate::ValueType::SingleChoice,
                        crate::Cardinality::Single,
                        vec!["Lead", "Demo", "Customer", "Churned"],
                        None,
                    ),
                    (
                        "Owner",
                        crate::ValueType::Person,
                        crate::Cardinality::Single,
                        vec![],
                        None,
                    ),
                    (
                        "Revenue",
                        crate::ValueType::Number,
                        crate::Cardinality::Single,
                        vec![],
                        None,
                    ),
                    (
                        "Last Interaction",
                        crate::ValueType::DateTime,
                        crate::Cardinality::Single,
                        vec![],
                        None,
                    ),
                ],
            ),
            (
                "Contact",
                vec![
                    (
                        "Email",
                        crate::ValueType::Text,
                        crate::Cardinality::Single,
                        vec![],
                        None,
                    ),
                    (
                        "Phone",
                        crate::ValueType::Text,
                        crate::Cardinality::Single,
                        vec![],
                        None,
                    ),
                    (
                        "Company",
                        crate::ValueType::ItemReference,
                        crate::Cardinality::Single,
                        vec![],
                        None,
                    ),
                ],
            ),
        ];
        for (item_type, defs) in sets {
            for (name, value_type, cardinality, labels, default) in defs {
                let options = labels
                    .iter()
                    .map(|label| crate::ChoiceOption {
                        id: slugify(label),
                        label: label.to_string(),
                    })
                    .collect();
                let definition = crate::PropertyDefinition {
                    id: self.new_id(),
                    workspace_id,
                    name: name.to_string(),
                    value_type,
                    cardinality,
                    required: false,
                    default,
                    options,
                    scope: crate::DefinitionScope::ItemType,
                    scope_ref: item_type.to_string(),
                    state: crate::DefinitionState::Active,
                    built_in: true,
                    created_by,
                    created_at: self.now(),
                    text_ceiling: DEFAULT_TEXT_CEILING,
                };
                self.save(coll::DEFINITIONS, &definition.id.to_hex(), &definition)?;
            }
        }
        Ok(())
    }

    // --------------------------------------------------- definitions

    fn require_definition_manager(&self, ctx: &ActorContext) -> DomainResult<()> {
        let policy = self.policy(ctx.workspace_id)?;
        if !policy.definition_management_open && ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "definition management is restricted in this workspace",
            ));
        }
        Ok(())
    }

    fn make_options(labels: &[String]) -> DomainResult<Vec<crate::ChoiceOption>> {
        let mut seen_ids = std::collections::HashSet::new();
        let mut seen_labels = std::collections::HashSet::new();
        let mut out = Vec::new();
        for label in labels {
            let label = label.trim().to_string();
            if label.is_empty() {
                return Err(DomainError::validation("option labels must be non-empty"));
            }
            if !seen_labels.insert(normalise_name(&label)) {
                return Err(DomainError::validation("duplicate option label"));
            }
            let id = slugify(&label);
            if !seen_ids.insert(id.clone()) {
                return Err(DomainError::validation(
                    "two option labels produce the same option identifier",
                ));
            }
            out.push(crate::ChoiceOption { id, label });
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_property_definition(
        &self,
        ctx: &ActorContext,
        name: &str,
        value_type: crate::ValueType,
        cardinality: crate::Cardinality,
        scope: crate::DefinitionScope,
        scope_ref: &str,
        option_labels: Vec<String>,
        default: Option<crate::Value>,
        required: bool,
    ) -> DomainResult<crate::PropertyDefinition> {
        let _guard = self.write_guard();
        self.require_definition_manager(ctx)?;
        let name = crate::foundation::validate_name(name, "property name")?;
        let existing = self.definitions_in_scope(ctx.workspace_id, scope, scope_ref)?;
        if existing
            .iter()
            .any(|d| normalise_name(&d.name) == normalise_name(&name))
        {
            return Err(DomainError::validation(format!(
                "a property named {name} already exists in this scope"
            )));
        }
        let is_choice = matches!(
            value_type,
            crate::ValueType::SingleChoice | crate::ValueType::MultipleChoice
        );
        let options = if is_choice {
            if option_labels.is_empty() {
                return Err(DomainError::validation(
                    "a choice definition needs at least one option",
                ));
            }
            Self::make_options(&option_labels)?
        } else {
            if !option_labels.is_empty() {
                return Err(DomainError::validation(
                    "options apply only to choice definitions",
                ));
            }
            Vec::new()
        };
        let definition = crate::PropertyDefinition {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            name,
            value_type,
            cardinality,
            required,
            default: None,
            options,
            scope,
            scope_ref: scope_ref.to_string(),
            state: crate::DefinitionState::Active,
            built_in: false,
            created_by: ctx.user_id,
            created_at: self.now(),
            text_ceiling: DEFAULT_TEXT_CEILING,
        };
        if let Some(default_value) = &default {
            self.validate_value(ctx, &definition, default_value)?;
        }
        let mut definition = definition;
        definition.default = default;
        self.save(coll::DEFINITIONS, &definition.id.to_hex(), &definition)?;
        self.emit(
            ctx.workspace_id,
            "property.definition_created",
            Some(ctx.user_id),
            serde_json::json!({ "definition_id": definition.id.to_hex() }),
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "property.definition_create",
            "property_definition",
            &definition.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(definition)
    }

    pub fn definition_by_id(
        &self,
        definition_id: crate::Id,
    ) -> DomainResult<Option<crate::PropertyDefinition>> {
        self.load(coll::DEFINITIONS, &definition_id.to_hex())
    }

    fn definitions_in_scope(
        &self,
        workspace_id: crate::Id,
        scope: crate::DefinitionScope,
        scope_ref: &str,
    ) -> DomainResult<Vec<crate::PropertyDefinition>> {
        let all: Vec<crate::PropertyDefinition> = self.scan(coll::DEFINITIONS, "")?;
        Ok(all
            .into_iter()
            .filter(|d| {
                d.workspace_id == workspace_id
                    && d.state != crate::DefinitionState::Deleted
                    && d.scope == scope
                    && d.scope_ref == scope_ref
            })
            .collect())
    }

    /// Definitions that apply to an item: workspace-scope always,
    /// item-type scope on a scope_ref match. Project and Database
    /// scopes bind through their owning subsystems and do not apply
    /// at this layer.
    pub fn definitions_for_item(
        &self,
        item: &crate::Item,
    ) -> DomainResult<Vec<crate::PropertyDefinition>> {
        let all: Vec<crate::PropertyDefinition> = self.scan(coll::DEFINITIONS, "")?;
        Ok(all
            .into_iter()
            .filter(|d| {
                d.workspace_id == item.workspace_id
                    && d.state != crate::DefinitionState::Deleted
                    && match d.scope {
                        crate::DefinitionScope::Workspace => true,
                        crate::DefinitionScope::ItemType => d.scope_ref == item.item_type,
                        crate::DefinitionScope::Project | crate::DefinitionScope::Database => false,
                    }
            })
            .collect())
    }

    fn active_definition(
        &self,
        ctx: &ActorContext,
        definition_id: crate::Id,
    ) -> DomainResult<crate::PropertyDefinition> {
        let definition = self
            .definition_by_id(definition_id)?
            .ok_or_else(|| DomainError::not_found("definition not found"))?;
        if definition.workspace_id != ctx.workspace_id
            || definition.state == crate::DefinitionState::Deleted
        {
            return Err(DomainError::not_found("definition not found"));
        }
        Ok(definition)
    }

    pub fn rename_property_definition(
        &self,
        ctx: &ActorContext,
        definition_id: crate::Id,
        new_name: &str,
    ) -> DomainResult<crate::PropertyDefinition> {
        let _guard = self.write_guard();
        self.require_definition_manager(ctx)?;
        let mut definition = self.active_definition(ctx, definition_id)?;
        let new_name = crate::foundation::validate_name(new_name, "property name")?;
        let siblings =
            self.definitions_in_scope(ctx.workspace_id, definition.scope, &definition.scope_ref)?;
        if siblings
            .iter()
            .any(|d| d.id != definition_id && normalise_name(&d.name) == normalise_name(&new_name))
        {
            return Err(DomainError::validation(format!(
                "a property named {new_name} already exists in this scope"
            )));
        }
        definition.name = new_name;
        self.save(coll::DEFINITIONS, &definition.id.to_hex(), &definition)?;
        self.emit(
            ctx.workspace_id,
            "property.definition_renamed",
            Some(ctx.user_id),
            serde_json::json!({ "definition_id": definition.id.to_hex() }),
        )?;
        Ok(definition)
    }

    /// Delete a definition and, in the same atomic step, every
    /// value stored against it. The caller must confirm by naming
    /// the exact number of affected items; a mismatch refuses and
    /// reports the true count. Built-in definitions refuse outright.
    pub fn delete_property_definition(
        &self,
        ctx: &ActorContext,
        definition_id: crate::Id,
        acknowledge_affected: usize,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        self.require_definition_manager(ctx)?;
        let mut definition = self.active_definition(ctx, definition_id)?;
        if definition.built_in {
            return Err(DomainError::Unprocessable(
                "a built-in definition cannot be deleted".to_string(),
            ));
        }
        let rows = self.value_rows()?;
        let affected: Vec<String> = rows
            .iter()
            .filter(|(_, def)| *def == definition_id)
            .map(|(key, _)| key.clone())
            .collect();
        if affected.len() != acknowledge_affected {
            return Err(DomainError::Unprocessable(format!(
                "deletion affects {} items; confirm with that count",
                affected.len()
            )));
        }
        definition.state = crate::DefinitionState::Deleted;
        let mut ops = vec![Domain::<S>::put_op(
            coll::DEFINITIONS,
            definition.id.to_hex(),
            &definition,
        )];
        for key in &affected {
            ops.push(intendant_core_store::WriteOp::Remove {
                collection: coll::PROP_VALUES.to_string(),
                key: key.clone(),
            });
        }
        self.transact(&ops)?;
        self.emit(
            ctx.workspace_id,
            "property.definition_deleted",
            Some(ctx.user_id),
            serde_json::json!({
                "definition_id": definition.id.to_hex(),
                "affected_items": affected.len(),
            }),
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "property.definition_delete",
            "property_definition",
            &definition.id.to_hex(),
            "ok",
            None,
            Some(affected.len().to_string()),
        )?;
        Ok(())
    }

    /// Delete one option from a choice definition. Values using the
    /// option are never silently rewritten or orphaned: without an
    /// explicit decision the deletion is refused while any value
    /// uses the option.
    pub fn delete_option(
        &self,
        ctx: &ActorContext,
        definition_id: crate::Id,
        option_id: &str,
        decision: Option<OptionDecision>,
    ) -> DomainResult<crate::PropertyDefinition> {
        let _guard = self.write_guard();
        self.require_definition_manager(ctx)?;
        let mut definition = self.active_definition(ctx, definition_id)?;
        if !definition.options.iter().any(|o| o.id == option_id) {
            return Err(DomainError::validation("option not in this definition"));
        }
        if let Some(OptionDecision::Remap(target)) = &decision {
            if target == option_id || !definition.options.iter().any(|o| &o.id == target) {
                return Err(DomainError::validation(
                    "remap target must be another surviving option",
                ));
            }
        }
        // Collect affected values plainly.
        let mut affected: Vec<(String, crate::Value)> = Vec::new();
        for (key, def_id) in self.value_rows()?.into_iter() {
            if def_id != definition_id {
                continue;
            }
            if let Some(value) = self.load::<crate::Value>(coll::PROP_VALUES, &key)? {
                if let crate::Value::Choice(ids) = &value {
                    if ids.iter().any(|i| i == option_id) {
                        affected.push((key, value));
                    }
                }
            }
        }
        if !affected.is_empty() && decision.is_none() {
            return Err(DomainError::Unprocessable(
                "option is in use; supply a remap or clear decision".to_string(),
            ));
        }
        let mut ops: Vec<intendant_core_store::WriteOp> = Vec::new();
        for (key, value) in &affected {
            let crate::Value::Choice(ids) = value else {
                continue;
            };
            let new_value = match &decision {
                Some(OptionDecision::Remap(target)) => {
                    let mut next: Vec<String> = Vec::new();
                    for id in ids {
                        let mapped = if id == option_id {
                            target.clone()
                        } else {
                            id.clone()
                        };
                        if !next.contains(&mapped) {
                            next.push(mapped);
                        }
                    }
                    Some(crate::Value::Choice(next))
                }
                Some(OptionDecision::ClearValues) => {
                    if definition.cardinality == crate::Cardinality::Single {
                        None
                    } else {
                        let next: Vec<String> =
                            ids.iter().filter(|i| *i != option_id).cloned().collect();
                        if next.is_empty() {
                            None
                        } else {
                            Some(crate::Value::Choice(next))
                        }
                    }
                }
                None => unreachable!(),
            };
            match new_value {
                Some(v) => ops.push(Domain::<S>::put_op(coll::PROP_VALUES, key.clone(), &v)),
                None => ops.push(intendant_core_store::WriteOp::Remove {
                    collection: coll::PROP_VALUES.to_string(),
                    key: key.clone(),
                }),
            }
        }
        definition.options.retain(|o| o.id != option_id);
        ops.push(Domain::<S>::put_op(
            coll::DEFINITIONS,
            definition.id.to_hex(),
            &definition,
        ));
        self.transact(&ops)?;
        self.emit(
            ctx.workspace_id,
            "property.option_deleted",
            Some(ctx.user_id),
            serde_json::json!({
                "definition_id": definition.id.to_hex(),
                "option_id": option_id,
                "affected_items": affected.len(),
            }),
        )?;
        Ok(definition)
    }

    // -------------------------------------------------------- values

    /// All stored value rows as (store key, definition id).
    fn value_rows(&self) -> DomainResult<Vec<(String, crate::Id)>> {
        let rows = self.store.scan_prefix(coll::PROP_VALUES, "")?;
        let mut out = Vec::new();
        for (key, _) in rows {
            if let Some((_, def_hex)) = key.rsplit_once(':') {
                if let Some(def_id) = crate::Id::parse(def_hex) {
                    out.push((key, def_id));
                }
            }
        }
        Ok(out)
    }

    fn validate_value(
        &self,
        ctx: &ActorContext,
        definition: &crate::PropertyDefinition,
        value: &crate::Value,
    ) -> DomainResult<crate::Value> {
        let single = definition.cardinality == crate::Cardinality::Single;
        match (definition.value_type, value) {
            (crate::ValueType::Text, crate::Value::Text(text)) => {
                if text.chars().count() > definition.text_ceiling {
                    return Err(DomainError::validation(format!(
                        "text exceeds the ceiling of {} characters",
                        definition.text_ceiling
                    )));
                }
                Ok(value.clone())
            }
            (crate::ValueType::Number, crate::Value::Number(n)) => {
                if !n.is_finite() {
                    return Err(DomainError::validation("number must be finite"));
                }
                Ok(value.clone())
            }
            (crate::ValueType::Date, crate::Value::Date(date)) => {
                if !valid_calendar_date(date) {
                    return Err(DomainError::validation("not a valid calendar date"));
                }
                Ok(value.clone())
            }
            (crate::ValueType::DateTime, crate::Value::DateTime(_)) => Ok(value.clone()),
            (crate::ValueType::SingleChoice, crate::Value::Choice(ids)) => {
                if ids.len() > 1 {
                    return Err(DomainError::validation(
                        "a single-choice property holds at most one option",
                    ));
                }
                for id in ids {
                    if !definition.options.iter().any(|o| &o.id == id) {
                        return Err(DomainError::validation(format!(
                            "option {id} is not in this definition"
                        )));
                    }
                }
                Ok(value.clone())
            }
            (crate::ValueType::MultipleChoice, crate::Value::Choice(ids)) => {
                let mut out: Vec<String> = Vec::new();
                for id in ids {
                    if !definition.options.iter().any(|o| &o.id == id) {
                        return Err(DomainError::validation(format!(
                            "option {id} is not in this definition"
                        )));
                    }
                    if !out.contains(id) {
                        out.push(id.clone());
                    }
                }
                Ok(crate::Value::Choice(out))
            }
            (crate::ValueType::Person, crate::Value::Person(ids)) => {
                if single && ids.len() > 1 {
                    return Err(DomainError::validation(
                        "this property holds at most one person",
                    ));
                }
                for id in ids {
                    if self.active_membership(ctx.workspace_id, *id)?.is_none() {
                        return Err(DomainError::validation(
                            "person value must name an active member of the workspace",
                        ));
                    }
                }
                Ok(value.clone())
            }
            (crate::ValueType::ItemReference, crate::Value::ItemRef(ids)) => {
                if single && ids.len() > 1 {
                    return Err(DomainError::validation(
                        "this property holds at most one item reference",
                    ));
                }
                for id in ids {
                    let target = self.require_item(*id)?;
                    if target.workspace_id != ctx.workspace_id {
                        return Err(DomainError::validation(
                            "referenced item is outside the workspace",
                        ));
                    }
                    if self.access_level_for(ctx.user_id, &target)?.is_none() {
                        return Err(DomainError::validation(
                            "referenced item cannot be opened by the actor",
                        ));
                    }
                }
                Ok(value.clone())
            }
            (crate::ValueType::FileReference, crate::Value::ItemRef(ids)) => {
                if single && ids.len() > 1 {
                    return Err(DomainError::validation(
                        "this property holds at most one file reference",
                    ));
                }
                for id in ids {
                    let target = self.require_item(*id)?;
                    if target.workspace_id != ctx.workspace_id || target.item_type != "File" {
                        return Err(DomainError::validation(
                            "file reference must name a file in the workspace",
                        ));
                    }
                }
                Ok(value.clone())
            }
            (crate::ValueType::TrueOrFalse, crate::Value::Bool(_)) => Ok(value.clone()),
            (crate::ValueType::Formula, _) => Err(DomainError::validation(
                "a formula property is computed and never written",
            )),
            _ => Err(DomainError::validation(
                "value does not match the definition type",
            )),
        }
    }

    /// Set (or, with None, clear) one value. Requires Editor
    /// standing on the item. Setting the value already present is
    /// an accepted no-op: no history entry, no event. Item Reference
    /// writes maintain the corresponding Relation links.
    pub fn set_property_value(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
        definition_id: crate::Id,
        value: Option<crate::Value>,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let (item, _level) = self.require_level(ctx, item_id, crate::AccessLevel::Editor)?;
        let definition = match self.definition_by_id(definition_id)? {
            Some(d)
                if d.workspace_id == ctx.workspace_id
                    && d.state != crate::DefinitionState::Deleted =>
            {
                d
            }
            _ => return Err(DomainError::validation("the definition no longer exists")),
        };
        if !self
            .definitions_for_item(&item)?
            .iter()
            .any(|d| d.id == definition_id)
        {
            return Err(DomainError::validation(
                "definition does not apply to this item",
            ));
        }
        if definition.value_type == crate::ValueType::Formula {
            return Err(DomainError::validation(
                "a formula property is computed and never written",
            ));
        }
        // Empty text and an empty choice list both mean clear.
        let value = match value {
            Some(crate::Value::Text(text)) if text.is_empty() => None,
            Some(crate::Value::Choice(ids)) if ids.is_empty() => None,
            other => other,
        };
        if value.is_none() && definition.required {
            return Err(DomainError::validation(
                "a required property cannot be cleared",
            ));
        }
        let key = format!("{}:{}", item_id.to_hex(), definition_id.to_hex());
        let current: Option<crate::Value> = self.load(coll::PROP_VALUES, &key)?;
        let new_value = match &value {
            Some(v) => Some(self.validate_value(ctx, &definition, v)?),
            None => None,
        };
        if current == new_value {
            return Ok(()); // accepted no-op
        }
        // Item Reference link maintenance: added targets gain a
        // Relation link, removed targets lose theirs.
        if definition.value_type == crate::ValueType::ItemReference {
            let old_ids: Vec<crate::Id> = match &current {
                Some(crate::Value::ItemRef(ids)) => ids.clone(),
                _ => Vec::new(),
            };
            let new_ids: Vec<crate::Id> = match &new_value {
                Some(crate::Value::ItemRef(ids)) => ids.clone(),
                _ => Vec::new(),
            };
            for target in &new_ids {
                if !old_ids.contains(target) {
                    self.create_structural_link_locked(
                        ctx,
                        crate::LinkKind::Relation,
                        crate::Endpoint::Item(item_id),
                        crate::Endpoint::Item(*target),
                    )?;
                }
            }
            for target in &old_ids {
                if !new_ids.contains(target) {
                    self.clear_structural_link_locked(
                        ctx,
                        crate::LinkKind::Relation,
                        crate::Endpoint::Item(item_id),
                        crate::Endpoint::Item(*target),
                    )?;
                }
            }
        }
        let seq = self.next_seq("property_history")?;
        let history = crate::PropertyHistoryEntry {
            item_id,
            definition_id,
            actor_id: ctx.user_id,
            at: self.now(),
            seq,
            value_after: new_value.clone(),
        };
        let mut ops = vec![Domain::<S>::put_op(
            coll::PROP_HISTORY,
            format!("{}:{}:{seq:012}", item_id.to_hex(), definition_id.to_hex()),
            &history,
        )];
        match &new_value {
            Some(v) => ops.push(Domain::<S>::put_op(coll::PROP_VALUES, key.clone(), v)),
            None => ops.push(intendant_core_store::WriteOp::Remove {
                collection: coll::PROP_VALUES.to_string(),
                key: key.clone(),
            }),
        }
        self.transact(&ops)?;
        self.emit(
            ctx.workspace_id,
            "property.value_changed",
            Some(ctx.user_id),
            serde_json::json!({
                "item_id": item_id.to_hex(),
                "definition_id": definition_id.to_hex(),
            }),
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "property.value_change",
            "item",
            &item_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    /// Effective values for an item: stored value where present,
    /// else the definition default, else unset. Requires Viewer.
    pub fn read_property_values(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
    ) -> DomainResult<Vec<PropertyValueView>> {
        let (item, _level) = self.require_level(ctx, item_id, crate::AccessLevel::Viewer)?;
        let definitions = self.definitions_for_item(&item)?;
        let mut out = Vec::new();
        for definition in definitions {
            let key = format!("{}:{}", item_id.to_hex(), definition.id.to_hex());
            let stored: Option<crate::Value> = self.load(coll::PROP_VALUES, &key)?;
            let (value, is_stored) = match stored {
                Some(v) => (Some(v), true),
                None => (definition.default.clone(), false),
            };
            out.push(PropertyValueView {
                definition,
                value,
                stored: is_stored,
            });
        }
        Ok(out)
    }

    /// The per-property change history, in acceptance order.
    pub fn property_history(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
        definition_id: crate::Id,
    ) -> DomainResult<Vec<crate::PropertyHistoryEntry>> {
        let (_item, _level) = self.require_level(ctx, item_id, crate::AccessLevel::Viewer)?;
        let prefix = format!("{}:{}:", item_id.to_hex(), definition_id.to_hex());
        let mut entries: Vec<crate::PropertyHistoryEntry> =
            self.scan(coll::PROP_HISTORY, &prefix)?;
        entries.sort_by_key(|e| e.seq);
        Ok(entries)
    }

    // ---------------------------------------------------------- tags

    pub fn create_tag(&self, ctx: &ActorContext, label: &str) -> DomainResult<crate::Tag> {
        let _guard = self.write_guard();
        self.require_definition_manager(ctx)?;
        let label = label.trim().to_string();
        if label.is_empty() || label.chars().count() > 100 {
            return Err(DomainError::validation(
                "tag name must be 1 to 100 characters",
            ));
        }
        let normalised = normalise_name(&label);
        let all: Vec<crate::Tag> = self.scan(coll::TAGS, "")?;
        if let Some(existing) = all
            .iter()
            .find(|t| t.workspace_id == ctx.workspace_id && t.normalised == normalised)
        {
            return Err(DomainError::validation(format!(
                "tag already exists: {}",
                existing.label
            )));
        }
        let tag = crate::Tag {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            normalised,
            label,
            created_by: ctx.user_id,
            created_at: self.now(),
        };
        self.save(coll::TAGS, &tag.id.to_hex(), &tag)?;
        self.emit(
            ctx.workspace_id,
            "tag.created",
            Some(ctx.user_id),
            serde_json::json!({ "tag_id": tag.id.to_hex() }),
        )?;
        Ok(tag)
    }

    pub fn rename_tag(
        &self,
        ctx: &ActorContext,
        tag_id: crate::Id,
        label: &str,
    ) -> DomainResult<crate::Tag> {
        let _guard = self.write_guard();
        self.require_definition_manager(ctx)?;
        let mut tag: crate::Tag = self
            .load(coll::TAGS, &tag_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("tag not found"))?;
        if tag.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("tag not found"));
        }
        let label = label.trim().to_string();
        if label.is_empty() || label.chars().count() > 100 {
            return Err(DomainError::validation(
                "tag name must be 1 to 100 characters",
            ));
        }
        let normalised = normalise_name(&label);
        let all: Vec<crate::Tag> = self.scan(coll::TAGS, "")?;
        if all.iter().any(|t| {
            t.workspace_id == ctx.workspace_id && t.normalised == normalised && t.id != tag_id
        }) {
            return Err(DomainError::validation(
                "tag name collides after normalisation",
            ));
        }
        tag.label = label;
        tag.normalised = normalised;
        self.save(coll::TAGS, &tag.id.to_hex(), &tag)?;
        self.emit(
            ctx.workspace_id,
            "tag.renamed",
            Some(ctx.user_id),
            serde_json::json!({ "tag_id": tag.id.to_hex() }),
        )?;
        Ok(tag)
    }

    /// Delete a tag and remove it from every item in the same step.
    pub fn delete_tag(&self, ctx: &ActorContext, tag_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        self.require_definition_manager(ctx)?;
        let tag: crate::Tag = self
            .load(coll::TAGS, &tag_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("tag not found"))?;
        if tag.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("tag not found"));
        }
        let rows = self.store.scan_prefix(coll::ITEM_TAGS, "")?;
        let mut ops = vec![intendant_core_store::WriteOp::Remove {
            collection: coll::TAGS.to_string(),
            key: tag.id.to_hex(),
        }];
        for (key, bytes) in rows {
            let assignment: ItemTag = serde_json::from_slice(&bytes)
                .map_err(|e| DomainError::ServiceUnavailable(e.to_string()))?;
            if assignment.tag_id == tag_id {
                ops.push(intendant_core_store::WriteOp::Remove {
                    collection: coll::ITEM_TAGS.to_string(),
                    key,
                });
            }
        }
        self.transact(&ops)?;
        self.emit(
            ctx.workspace_id,
            "tag.deleted",
            Some(ctx.user_id),
            serde_json::json!({ "tag_id": tag_id.to_hex() }),
        )?;
        Ok(())
    }

    /// Write one tag assignment record directly, for callers
    /// already holding the write lock that have done their own
    /// standing checks (ingestion auto-organisation).
    pub(crate) fn tag_assignment_put(
        &self,
        item_id: crate::Id,
        tag_id: crate::Id,
    ) -> DomainResult<()> {
        let assignment = ItemTag { item_id, tag_id };
        self.save(
            coll::ITEM_TAGS,
            &format!("{}:{}", item_id.to_hex(), tag_id.to_hex()),
            &assignment,
        )
    }

    pub fn assign_tag(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
        tag_id: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let (_item, _level) = self.require_level(ctx, item_id, crate::AccessLevel::Editor)?;
        let tag: crate::Tag = self
            .load(coll::TAGS, &tag_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("tag not found"))?;
        if tag.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("tag not found"));
        }
        let assignment = ItemTag { item_id, tag_id };
        self.save(
            coll::ITEM_TAGS,
            &format!("{}:{}", item_id.to_hex(), tag_id.to_hex()),
            &assignment,
        )?;
        self.emit(
            ctx.workspace_id,
            "tag.assigned",
            Some(ctx.user_id),
            serde_json::json!({
                "item_id": item_id.to_hex(),
                "tag_id": tag_id.to_hex(),
            }),
        )
        .map(|_| ())
    }

    pub fn unassign_tag(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
        tag_id: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let (_item, _level) = self.require_level(ctx, item_id, crate::AccessLevel::Editor)?;
        self.delete_record(
            coll::ITEM_TAGS,
            &format!("{}:{}", item_id.to_hex(), tag_id.to_hex()),
        )
    }

    pub fn tags_of_item(&self, item_id: crate::Id) -> DomainResult<Vec<crate::Tag>> {
        let rows = self.store.scan_prefix(coll::ITEM_TAGS, "")?;
        let mut out = Vec::new();
        for (_, bytes) in rows {
            let assignment: ItemTag = serde_json::from_slice(&bytes)
                .map_err(|e| DomainError::ServiceUnavailable(e.to_string()))?;
            if assignment.item_id == item_id {
                if let Some(tag) = self.load(coll::TAGS, &assignment.tag_id.to_hex())? {
                    out.push(tag);
                }
            }
        }
        Ok(out)
    }
}

//! WP4 acceptance tests, drawn from the S06 Section 11 matrix.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::{
    AccessLevel, Cardinality, Config, DefinitionScope, Domain, Endpoint, LinkKind, OptionDecision,
    Role, Value, ValueType,
};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: intendant_core_domain::ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let domain = Domain::new(
        MemStore::new(),
        Arc::new(TestClock::new(T0)),
        Arc::new(TestEntropy::new(23)),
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
        owner_ctx,
        ws,
    }
}

fn add_member(
    rig: &Rig,
    email: &str,
) -> (
    intendant_core_domain::UserAccount,
    intendant_core_domain::ActorContext,
) {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, Role::Member)
        .unwrap();
    let (user, tokens) = rig
        .domain
        .complete_provider_sign_in(email, "Member")
        .unwrap();
    rig.domain
        .accept_invitation(&tokens.access_token, invitation.id)
        .unwrap();
    let ctx = rig
        .domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .unwrap();
    (user, ctx)
}

fn item(rig: &Rig, item_type: &str, title: &str) -> intendant_core_domain::Item {
    rig.domain
        .create_item(&rig.owner_ctx, item_type, title)
        .unwrap()
}

fn definition_named(
    rig: &Rig,
    it: &intendant_core_domain::Item,
    name: &str,
) -> intendant_core_domain::PropertyDefinition {
    rig.domain
        .read_property_values(&rig.owner_ctx, it.id)
        .unwrap()
        .into_iter()
        .find(|v| v.definition.name == name)
        .map(|v| v.definition)
        .unwrap_or_else(|| panic!("no definition named {name}"))
}

fn value_of(rig: &Rig, it: &intendant_core_domain::Item, name: &str) -> Option<Value> {
    rig.domain
        .read_property_values(&rig.owner_ctx, it.id)
        .unwrap()
        .into_iter()
        .find(|v| v.definition.name == name)
        .and_then(|v| v.value)
}

#[test]
fn test1_new_task_status_is_not_started_and_unstored() {
    let rig = rig();
    let task = item(&rig, "Task", "Write spec");
    let view = rig
        .domain
        .read_property_values(&rig.owner_ctx, task.id)
        .unwrap()
        .into_iter()
        .find(|v| v.definition.name == "Status")
        .unwrap();
    assert_eq!(
        view.value,
        Some(Value::Choice(vec!["not-started".to_string()]))
    );
    assert!(
        !view.stored,
        "the default is a display default, not a stored value"
    );
    assert_eq!(value_of(&rig, &task, "Due Date"), None);
}

#[test]
fn test22_task_status_option_set_is_exact_and_ordered() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = definition_named(&rig, &task, "Status");
    let labels: Vec<&str> = def.options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Not Started",
            "In Progress",
            "In Review",
            "Completed",
            "Canceled"
        ]
    );
}

#[test]
fn test2_status_writes_are_atomic_and_historied_in_order() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = definition_named(&rig, &task, "Status");
    for option in ["in-progress", "in-review", "completed"] {
        rig.domain
            .set_property_value(
                &rig.owner_ctx,
                task.id,
                def.id,
                Some(Value::Choice(vec![option.to_string()])),
            )
            .unwrap();
    }
    assert_eq!(
        value_of(&rig, &task, "Status"),
        Some(Value::Choice(vec!["completed".to_string()]))
    );
    let history = rig
        .domain
        .property_history(&rig.owner_ctx, task.id, def.id)
        .unwrap();
    assert_eq!(history.len(), 3);
    assert!(history.windows(2).all(|w| w[0].seq < w[1].seq));
}

#[test]
fn test8_single_choice_replaces_rather_than_accumulates() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = definition_named(&rig, &task, "Status");
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Choice(vec!["in-progress".to_string()])),
        )
        .unwrap();
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Choice(vec!["canceled".to_string()])),
        )
        .unwrap();
    assert_eq!(
        value_of(&rig, &task, "Status"),
        Some(Value::Choice(vec!["canceled".to_string()]))
    );
}

#[test]
fn test3_custom_text_property_round_trip() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Notes",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .unwrap();
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Text("hello".to_string())),
        )
        .unwrap();
    assert_eq!(
        value_of(&rig, &task, "Notes"),
        Some(Value::Text("hello".to_string()))
    );
}

#[test]
fn duplicate_name_in_same_scope_rejected_different_scope_allowed() {
    let rig = rig();
    rig.domain
        .create_property_definition(
            &rig.owner_ctx,
            "Notes",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .unwrap();
    assert!(rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            " notes ",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .is_err());
    assert!(rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Notes",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Project",
            vec![],
            None,
            false,
        )
        .is_ok());
}

#[test]
fn test4_company_stage_starts_unplaced() {
    let rig = rig();
    let company = item(&rig, "Company", "Acme");
    assert_eq!(value_of(&rig, &company, "Stage"), None);
    let def = definition_named(&rig, &company, "Stage");
    let labels: Vec<&str> = def.options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["Lead", "Demo", "Customer", "Churned"]);
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            company.id,
            def.id,
            Some(Value::Choice(vec!["demo".to_string()])),
        )
        .unwrap();
    assert_eq!(
        value_of(&rig, &company, "Stage"),
        Some(Value::Choice(vec!["demo".to_string()]))
    );
}

#[test]
fn test7_text_ceiling_is_exact() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Blob",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .unwrap();
    let at_ceiling = "x".repeat(10_000);
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Text(at_ceiling)),
        )
        .unwrap();
    let over = "x".repeat(10_001);
    assert!(rig
        .domain
        .set_property_value(&rig.owner_ctx, task.id, def.id, Some(Value::Text(over)),)
        .is_err());
}

#[test]
fn test9_multiple_choice_dedupes_preserving_order() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Labels",
            ValueType::MultipleChoice,
            Cardinality::Multiple,
            DefinitionScope::ItemType,
            "Task",
            vec!["Red".to_string(), "Blue".to_string()],
            None,
            false,
        )
        .unwrap();
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Choice(vec![
                "blue".to_string(),
                "red".to_string(),
                "blue".to_string(),
            ])),
        )
        .unwrap();
    assert_eq!(
        value_of(&rig, &task, "Labels"),
        Some(Value::Choice(vec!["blue".to_string(), "red".to_string()]))
    );
}

#[test]
fn test13_type_mismatch_is_rejected_and_stores_nothing() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Notes",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .unwrap();
    assert!(rig
        .domain
        .set_property_value(&rig.owner_ctx, task.id, def.id, Some(Value::Number(3.0)))
        .is_err());
    assert_eq!(value_of(&rig, &task, "Notes"), None);
}

#[test]
fn test14_formula_writes_are_rejected() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Total",
            ValueType::Formula,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .unwrap();
    let err = rig
        .domain
        .set_property_value(&rig.owner_ctx, task.id, def.id, Some(Value::Number(1.0)))
        .unwrap_err();
    assert_eq!(err.class(), "validation");
}

#[test]
fn test15_required_property_cannot_be_cleared() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Code",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            true,
        )
        .unwrap();
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Text("A1".to_string())),
        )
        .unwrap();
    assert!(rig
        .domain
        .set_property_value(&rig.owner_ctx, task.id, def.id, None)
        .is_err());
    assert_eq!(
        value_of(&rig, &task, "Code"),
        Some(Value::Text("A1".to_string()))
    );
}

#[test]
fn test16_viewer_cannot_set_a_value() {
    let rig = rig();
    let (viewer, vctx) = add_member(&rig, "v@example.com");
    let task = item(&rig, "Task", "T");
    rig.domain
        .grant_access(&rig.owner_ctx, task.id, viewer.id, AccessLevel::Viewer)
        .unwrap();
    let def = definition_named(&rig, &task, "Status");
    assert!(rig
        .domain
        .set_property_value(
            &vctx,
            task.id,
            def.id,
            Some(Value::Choice(vec!["in-progress".to_string()])),
        )
        .is_err());
    assert_eq!(
        value_of(&rig, &task, "Status"),
        Some(Value::Choice(vec!["not-started".to_string()]))
    );
}

#[test]
fn test17_write_against_deleted_definition_is_rejected() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Temp",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .unwrap();
    rig.domain
        .delete_property_definition(&rig.owner_ctx, def.id, 0)
        .unwrap();
    let err = rig
        .domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Text("x".to_string())),
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    assert!(err.message().contains("no longer exists"));
}

#[test]
fn definition_deletion_needs_the_affected_count_and_cascades() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Temp",
            ValueType::Text,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec![],
            None,
            false,
        )
        .unwrap();
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Text("x".to_string())),
        )
        .unwrap();
    let err = rig
        .domain
        .delete_property_definition(&rig.owner_ctx, def.id, 0)
        .unwrap_err();
    assert_eq!(err.class(), "unprocessable");
    assert!(err.message().contains("1"));
    // The value survives the refused deletion.
    assert_eq!(
        value_of(&rig, &task, "Temp"),
        Some(Value::Text("x".to_string()))
    );
    rig.domain
        .delete_property_definition(&rig.owner_ctx, def.id, 1)
        .unwrap();
    let views = rig
        .domain
        .read_property_values(&rig.owner_ctx, task.id)
        .unwrap();
    assert!(views.iter().all(|v| v.definition.name != "Temp"));
}

#[test]
fn builtin_definitions_cannot_be_deleted() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = definition_named(&rig, &task, "Status");
    let err = rig
        .domain
        .delete_property_definition(&rig.owner_ctx, def.id, 0)
        .unwrap_err();
    assert_eq!(err.class(), "unprocessable");
}

#[test]
fn test18_option_deletion_needs_a_decision_and_honours_it() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Phase",
            ValueType::SingleChoice,
            Cardinality::Single,
            DefinitionScope::ItemType,
            "Task",
            vec!["Alpha".to_string(), "Beta".to_string(), "Gamma".to_string()],
            None,
            false,
        )
        .unwrap();
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Choice(vec!["beta".to_string()])),
        )
        .unwrap();
    // In use, no decision: refused, value unchanged.
    assert!(rig
        .domain
        .delete_option(&rig.owner_ctx, def.id, "beta", None)
        .is_err());
    assert_eq!(
        value_of(&rig, &task, "Phase"),
        Some(Value::Choice(vec!["beta".to_string()]))
    );
    // Remap decision: the value is rewritten to the surviving option.
    rig.domain
        .delete_option(
            &rig.owner_ctx,
            def.id,
            "beta",
            Some(OptionDecision::Remap("gamma".to_string())),
        )
        .unwrap();
    assert_eq!(
        value_of(&rig, &task, "Phase"),
        Some(Value::Choice(vec!["gamma".to_string()]))
    );
    // Clear decision: the value is removed.
    rig.domain
        .delete_option(
            &rig.owner_ctx,
            def.id,
            "gamma",
            Some(OptionDecision::ClearValues),
        )
        .unwrap();
    assert_eq!(value_of(&rig, &task, "Phase"), None);
}

#[test]
fn test26_item_reference_creates_and_ends_a_relation_link() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let company = item(&rig, "Company", "Acme");
    let def = definition_named(&rig, &task, "Companies");
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::ItemRef(vec![company.id])),
        )
        .unwrap();
    let backs = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(company.id), 0)
        .unwrap();
    assert_eq!(backs.len(), 1);
    assert_eq!(backs[0].link.kind, LinkKind::Relation);
    rig.domain
        .set_property_value(&rig.owner_ctx, task.id, def.id, None)
        .unwrap();
    let backs = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(company.id), 0)
        .unwrap();
    assert_eq!(backs.len(), 0);
}

#[test]
fn test10_24_tag_uniqueness_is_normalised() {
    let rig = rig();
    let tag = rig.domain.create_tag(&rig.owner_ctx, "Alpha").unwrap();
    assert!(rig.domain.create_tag(&rig.owner_ctx, " alpha ").is_err());
    assert!(rig.domain.create_tag(&rig.owner_ctx, "ALPHA").is_err());
    let task = item(&rig, "Task", "T");
    rig.domain
        .assign_tag(&rig.owner_ctx, task.id, tag.id)
        .unwrap();
    let tags = rig.domain.tags_of_item(task.id).unwrap();
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].label, "Alpha");
    // Deleting the tag removes it from every item.
    rig.domain.delete_tag(&rig.owner_ctx, tag.id).unwrap();
    assert_eq!(rig.domain.tags_of_item(task.id).unwrap().len(), 0);
}

#[test]
fn test5_person_assignment_is_stored_and_validated() {
    let rig = rig();
    let (member, _mctx) = add_member(&rig, "m@example.com");
    let task = item(&rig, "Task", "T");
    let def = definition_named(&rig, &task, "Assignees");
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Person(vec![member.id])),
        )
        .unwrap();
    assert_eq!(
        value_of(&rig, &task, "Assignees"),
        Some(Value::Person(vec![member.id]))
    );
    // A non-member reference is rejected.
    let outsider = intendant_core_domain::Id::from_counter(4242);
    assert!(rig
        .domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Person(vec![outsider])),
        )
        .is_err());
}

#[test]
fn invalid_calendar_dates_are_rejected() {
    let rig = rig();
    let task = item(&rig, "Task", "T");
    let def = definition_named(&rig, &task, "Due Date");
    assert!(rig
        .domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Date("2023-02-29".to_string())),
        )
        .is_err());
    assert!(rig
        .domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(Value::Date("2024-02-29".to_string())),
        )
        .is_ok());
}

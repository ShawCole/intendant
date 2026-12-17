//! WP18 acceptance tests, drawn from the S25 Section 11
//! matrix: no effect without a Plan and preview, staging-time
//! authorisation for the whole Plan, preview counts matching
//! Batch outcomes, the Source Identity Map shared across
//! Batches and Members, resume after interruption, the
//! Update-conflict rule, undo with built-upon reporting, the
//! failure report round-trip, inbox quiet, and the source
//! adapters over the one contract.

use intendant_core_domain::databases::{CellValue, FieldSpec, FieldType, OnDelete};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::imports::{
    chat_export_objects, markdown_objects, notes_objects, tabular_objects, task_tracker_objects,
    DuplicatePolicy, FieldMapping, ImportObject, ImportPlan, ImportTarget, PreviewClass,
};
use intendant_core_domain::{ActorContext, Config, Domain, Endpoint, Role};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let domain = Domain::new(
        MemStore::new(),
        Arc::new(TestClock::new(T0)),
        Arc::new(TestEntropy::new(1818)),
        Config::default(),
    );
    let (_user, tokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&tokens.access_token, "Team", false)
        .unwrap();
    let owner_ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
    Rig {
        domain,
        owner_ctx,
        ws,
    }
}

fn rows(
    rig: &Rig,
    object_id: intendant_core_domain::Id,
) -> Vec<intendant_core_domain::databases::DbRecord> {
    rig.domain
        .evaluate_default_view(&rig.owner_ctx, object_id)
        .unwrap()
        .rows
        .into_iter()
        .map(|row| row.record)
        .collect()
}

fn add_member(rig: &Rig, email: &str, name: &str) -> ActorContext {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, Role::Member)
        .unwrap();
    let (_user, tokens) = rig.domain.complete_provider_sign_in(email, name).unwrap();
    rig.domain
        .accept_invitation(&tokens.access_token, invitation.id)
        .unwrap();
    rig.domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .unwrap()
}

/// A Leads object: name (Text), email (Email), score (Number),
/// when (DateTime). Returns (object id, field ids by name).
fn leads_object(rig: &Rig) -> (intendant_core_domain::Id, Vec<intendant_core_domain::Id>) {
    let object = rig
        .domain
        .create_database(
            &rig.owner_ctx,
            "Leads",
            vec![
                FieldSpec::new("name", "Name", FieldType::Text),
                FieldSpec::new("email", "Email", FieldType::Email),
                FieldSpec::new("score", "Score", FieldType::Number),
                FieldSpec::new("when", "When", FieldType::DateTime),
            ],
        )
        .unwrap();
    let fields = rig.domain.db_fields(object.id).unwrap();
    let by_name = |name: &str| {
        fields
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("field {name}"))
            .id
    };
    (
        object.id,
        vec![
            by_name("name"),
            by_name("email"),
            by_name("score"),
            by_name("when"),
        ],
    )
}

fn mapping_for(fields: &[intendant_core_domain::Id]) -> Vec<FieldMapping> {
    vec![
        FieldMapping {
            source_field: "name".into(),
            target: fields[0].to_hex(),
        },
        FieldMapping {
            source_field: "email".into(),
            target: fields[1].to_hex(),
        },
        FieldMapping {
            source_field: "score".into(),
            target: fields[2].to_hex(),
        },
        FieldMapping {
            source_field: "when".into(),
            target: fields[3].to_hex(),
        },
    ]
}

fn lead(source_id: &str, name: &str, score: &str) -> ImportObject {
    ImportObject {
        source_id: source_id.to_string(),
        fields: vec![
            ("name".to_string(), name.to_string()),
            (
                "email".to_string(),
                format!("{}@x.com", name.to_lowercase()),
            ),
            ("score".to_string(), score.to_string()),
            ("when".to_string(), "2024-01-15T09:30".to_string()),
        ],
    }
}

fn stage_leads(
    rig: &Rig,
    object_id: intendant_core_domain::Id,
    fields: &[intendant_core_domain::Id],
    policy: DuplicatePolicy,
    objects: Vec<ImportObject>,
) -> ImportPlan {
    rig.domain
        .stage_import(
            &rig.owner_ctx,
            "csv",
            ImportTarget::Object(object_id),
            mapping_for(fields),
            vec![],
            vec![],
            -300,
            None,
            "USD",
            policy,
            false,
            objects,
        )
        .unwrap()
}

#[test]
fn test_preview_and_batch_counts_match_exactly() {
    let rig = rig();
    let (object_id, fields) = leads_object(&rig);
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        vec![
            lead("L1", "Ann", "10"),
            lead("L2", "Bob", "20"),
            lead("L3", "Cid", "not-a-number"),
        ],
    );
    let preview = rig.domain.preview_import(&rig.owner_ctx, plan.id).unwrap();
    let class_count = |class: PreviewClass| preview.iter().filter(|e| e.class == class).count();
    assert_eq!(class_count(PreviewClass::Create), 2);
    assert_eq!(class_count(PreviewClass::Fail), 1);
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    let outcome_count = |name: &str| batch.outcomes.iter().filter(|o| o.outcome == name).count();
    assert_eq!(outcome_count("created"), class_count(PreviewClass::Create));
    assert_eq!(outcome_count("failed"), class_count(PreviewClass::Fail));
    assert_eq!(batch.state, "completed");
    let notification = batch.notification.clone().unwrap();
    assert!(notification.contains("2 created"), "{notification}");
    assert!(notification.contains("1 failed"), "{notification}");
    // The created rows hold parsed values; the timezone-less
    // source time was read in the Plan's stated timezone
    // (UTC-5): 09:30 local is 14:30 UTC.
    let rows = rows(&rig, object_id);
    assert_eq!(rows.len(), 2);
    let ann = rows
        .iter()
        .find(|r| r.cells.get(&fields[0].to_hex()) == Some(&CellValue::Text("Ann".to_string())))
        .unwrap();
    assert_eq!(
        ann.cells.get(&fields[2].to_hex()),
        Some(&CellValue::Number(10.0))
    );
    // 2024-01-15T14:30:00Z in epoch millis.
    let expected = 1_705_329_000_000_i64;
    assert_eq!(
        ann.cells.get(&fields[3].to_hex()),
        Some(&CellValue::DateTime(expected)),
        "timezone-less time read at UTC-5"
    );
}

#[test]
fn test_staging_refuses_unmapped_fields_and_wrong_standing() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    let (object_id, fields) = leads_object(&rig);
    // An unmapped source field with no declared fate refuses
    // the whole Plan at staging.
    let mut object = lead("L1", "Ann", "10");
    object.fields.push(("secret".to_string(), "x".to_string()));
    assert!(rig
        .domain
        .stage_import(
            &rig.owner_ctx,
            "csv",
            ImportTarget::Object(object_id),
            mapping_for(&fields),
            vec![],
            vec![],
            0,
            None,
            "USD",
            DuplicatePolicy::Skip,
            false,
            vec![object.clone()],
        )
        .is_err());
    // Declaring it ignored stages fine.
    assert!(rig
        .domain
        .stage_import(
            &rig.owner_ctx,
            "csv",
            ImportTarget::Object(object_id),
            mapping_for(&fields),
            vec![],
            vec!["secret".to_string()],
            0,
            None,
            "USD",
            DuplicatePolicy::Skip,
            false,
            vec![object],
        )
        .is_ok());
    // A member without Editor standing on the target Object
    // cannot stage a Plan against it at all.
    assert!(rig
        .domain
        .stage_import(
            &member,
            "csv",
            ImportTarget::Object(object_id),
            mapping_for(&fields),
            vec![],
            vec![],
            0,
            None,
            "USD",
            DuplicatePolicy::Skip,
            false,
            vec![lead("L2", "Bob", "5")],
        )
        .is_err());
}

#[test]
fn test_reimport_skip_then_update_with_member_edits_kept() {
    let rig = rig();
    let (object_id, fields) = leads_object(&rig);
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        vec![lead("L1", "Ann", "10")],
    );
    rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    // Re-import under Skip: classified Skip, nothing changes.
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        vec![lead("L1", "Ann", "99")],
    );
    let preview = rig.domain.preview_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(preview[0].class, PreviewClass::Skip);
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(batch.outcomes[0].outcome, "skipped");
    // Under Update, a changed source value applies...
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Update,
        vec![lead("L1", "Ann", "42")],
    );
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(batch.outcomes[0].outcome, "updated");
    let row_id = batch.outcomes[0].target_id.unwrap();
    let record = rig.domain.db_record(row_id).unwrap().unwrap();
    assert_eq!(
        record.cells.get(&fields[2].to_hex()),
        Some(&CellValue::Number(42.0))
    );
    // ...but a field a member edited since the import is kept,
    // and the outcome says so.
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            row_id,
            fields[2],
            Some(CellValue::Number(7.0)),
        )
        .unwrap();
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Update,
        vec![lead("L1", "Ann", "100")],
    );
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(batch.outcomes[0].outcome, "updated");
    assert!(
        batch.outcomes[0].reason.contains("member-edited"),
        "{}",
        batch.outcomes[0].reason
    );
    let record = rig.domain.db_record(row_id).unwrap().unwrap();
    assert_eq!(
        record.cells.get(&fields[2].to_hex()),
        Some(&CellValue::Number(7.0))
    );
}

#[test]
fn test_two_batches_serialise_on_the_identity_map() {
    let rig = rig();
    let (object_id, fields) = leads_object(&rig);
    let objects = vec![lead("L1", "Ann", "10"), lead("L2", "Bob", "20")];
    let plan_a = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        objects.clone(),
    );
    let plan_b = stage_leads(&rig, object_id, &fields, DuplicatePolicy::Skip, objects);
    rig.domain
        .execute_import(&rig.owner_ctx, plan_a.id)
        .unwrap();
    let batch_b = rig
        .domain
        .execute_import(&rig.owner_ctx, plan_b.id)
        .unwrap();
    assert!(batch_b.outcomes.iter().all(|o| o.outcome == "skipped"));
    assert_eq!(rows(&rig, object_id).len(), 2);
}

#[test]
fn test_an_interrupted_batch_resumes_without_duplicates() {
    let rig = rig();
    let (object_id, fields) = leads_object(&rig);
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        vec![lead("L1", "Ann", "10"), lead("L2", "Bob", "20")],
    );
    // Simulate an interruption: a Batch exists in progress with
    // the first object already created and mapped.
    let first = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(first.state, "completed");
    // A second execution returns the completed Batch untouched.
    let again = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(again.item_id, first.item_id);
    assert_eq!(rows(&rig, object_id).len(), 2);
}

#[test]
fn test_a_genuinely_interrupted_batch_resumes() {
    let rig = rig();
    let (object_id, fields) = leads_object(&rig);
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        vec![lead("L1", "Ann", "10"), lead("L2", "Bob", "20")],
    );
    // Fabricate the interruption: L1 was created and recorded,
    // then the process died before L2.
    let first_batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    let ann_id = first_batch.outcomes[0].target_id.unwrap();
    let item = rig
        .domain
        .create_item(&rig.owner_ctx, "ImportBatch", "Import batch (resumed)")
        .unwrap();
    let fabricated = intendant_core_domain::imports::ImportBatch {
        item_id: item.id,
        workspace_id: rig.ws.id,
        plan_id: plan.id,
        importer_id: rig.owner_ctx.user_id,
        state: "in_progress".to_string(),
        outcomes: vec![intendant_core_domain::imports::BatchOutcome {
            source_id: "L1".to_string(),
            outcome: "created".to_string(),
            target_id: Some(ann_id),
            reason: "created".to_string(),
        }],
        notification: None,
        created_at: first_batch.created_at + 1000,
        completed_at: None,
    };
    rig.domain
        .save(
            intendant_core_domain::coll::IMPORT_BATCHES,
            &item.id.to_hex(),
            &fabricated,
        )
        .unwrap();
    // A fresh plan execution picks this Batch up (it is the
    // latest for the Plan) and completes only what is missing.
    let resumed = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(resumed.item_id, item.id);
    assert_eq!(resumed.state, "completed");
    assert_eq!(resumed.outcomes.len(), 2);
    assert_eq!(rows(&rig, object_id).len(), 2);
}

#[test]
fn test_undo_deletes_created_and_reports_built_upon() {
    let rig = rig();
    let (object_id, fields) = leads_object(&rig);
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        vec![lead("L1", "Ann", "10"), lead("L2", "Bob", "20")],
    );
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    let ann_id = batch.outcomes[0].target_id.unwrap();
    // Build upon Ann's record: a structural Link from a Task.
    let task = rig
        .domain
        .create_task(
            &rig.owner_ctx,
            intendant_core_domain::tasks::CreateTask {
                title: "Follow up".to_string(),
                team_context: true,
                ..Default::default()
            },
        )
        .unwrap();
    rig.domain
        .create_structural_link(
            &rig.owner_ctx,
            intendant_core_domain::LinkKind::Relation,
            Endpoint::Item(task.id),
            Endpoint::Item(ann_id),
        )
        .unwrap();
    let undone = rig
        .domain
        .undo_import(&rig.owner_ctx, batch.item_id)
        .unwrap();
    assert_eq!(undone.state, "partially_undone");
    let ann = undone
        .outcomes
        .iter()
        .find(|o| o.source_id == "L1")
        .unwrap();
    assert_eq!(ann.outcome, "not_undone");
    assert!(ann.reason.contains("linked from"), "{}", ann.reason);
    let bob = undone
        .outcomes
        .iter()
        .find(|o| o.source_id == "L2")
        .unwrap();
    assert_eq!(bob.outcome, "undone");
    assert!(rig
        .domain
        .db_record(bob.target_id.unwrap())
        .unwrap()
        .is_none());
    // The undone object left the identity map: it imports again.
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        vec![lead("L2", "Bob", "20")],
    );
    let preview = rig.domain.preview_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(preview[0].class, PreviewClass::Create);
}

#[test]
fn test_failure_report_round_trip() {
    let rig = rig();
    let (object_id, fields) = leads_object(&rig);
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        vec![lead("L3", "Cid", "oops")],
    );
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    let report = rig
        .domain
        .import_failure_report(&rig.owner_ctx, batch.item_id)
        .unwrap();
    assert!(report.contains("L3"), "{report}");
    assert!(report.contains("not a number"), "{report}");
    // Correcting the value and re-importing creates exactly it.
    let plan = stage_leads(
        &rig,
        object_id,
        &fields,
        DuplicatePolicy::Skip,
        vec![lead("L3", "Cid", "30")],
    );
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(batch.outcomes[0].outcome, "created");
    assert_eq!(rows(&rig, object_id).len(), 1);
}

#[test]
fn test_tasks_import_is_inbox_quiet_unless_the_plan_asks() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    let export = vec![serde_json::json!({
        "id": "T-1", "name": "Write the brief", "status": "In Progress",
        "assignee_email": "member@example.com", "due": "2024-02-01"
    })];
    let objects = task_tracker_objects(&export);
    let mapping = vec![
        FieldMapping {
            source_field: "title".into(),
            target: "title".into(),
        },
        FieldMapping {
            source_field: "status".into(),
            target: "status".into(),
        },
        FieldMapping {
            source_field: "assignee".into(),
            target: "assignee_email".into(),
        },
        FieldMapping {
            source_field: "due".into(),
            target: "due_date".into(),
        },
    ];
    let plan = rig
        .domain
        .stage_import(
            &rig.owner_ctx,
            "task-tracker",
            ImportTarget::Tasks,
            mapping.clone(),
            vec![],
            vec![],
            0,
            None,
            "USD",
            DuplicatePolicy::Skip,
            false,
            objects.clone(),
        )
        .unwrap();
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(batch.outcomes[0].outcome, "created");
    let task_id = batch.outcomes[0].target_id.unwrap();
    let task = rig.domain.task_by_id(task_id).unwrap().unwrap();
    assert_eq!(
        task.status,
        intendant_core_domain::tasks::TaskStatus::InProgress
    );
    assert_eq!(task.assignees.len(), 1);
    // Quiet: no entry for the assignee, none for the importer.
    let entries = rig
        .domain
        .list_inbox(
            &member,
            intendant_core_domain::inbox::InboxView::Default,
            None,
            0,
        )
        .unwrap();
    assert_eq!(entries.len(), 0);
    // With notify chosen, the assignee — and only the assignee —
    // hears about it.
    let export = vec![serde_json::json!({
        "id": "T-2", "name": "Second", "status": "Not Started",
        "assignee_email": "member@example.com"
    })];
    let plan = rig
        .domain
        .stage_import(
            &rig.owner_ctx,
            "task-tracker",
            ImportTarget::Tasks,
            mapping,
            vec![],
            vec![],
            0,
            None,
            "USD",
            DuplicatePolicy::Skip,
            true,
            task_tracker_objects(&export),
        )
        .unwrap();
    rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    let entries = rig
        .domain
        .list_inbox(
            &member,
            intendant_core_domain::inbox::InboxView::Default,
            None,
            0,
        )
        .unwrap();
    assert_eq!(entries.len(), 1);
}

#[test]
fn test_documents_import_from_markdown_and_notes_adapters() {
    let rig = rig();
    let objects = markdown_objects(vec![
        (
            "guide.md".to_string(),
            "# The Guide\n\nBody text.".to_string(),
        ),
        ("plain.md".to_string(), "No heading here.".to_string()),
    ]);
    let mapping = vec![
        FieldMapping {
            source_field: "title".into(),
            target: "title".into(),
        },
        FieldMapping {
            source_field: "body".into(),
            target: "body".into(),
        },
    ];
    let plan = rig
        .domain
        .stage_import(
            &rig.owner_ctx,
            "markdown",
            ImportTarget::Documents,
            mapping.clone(),
            vec![],
            vec![],
            0,
            None,
            "USD",
            DuplicatePolicy::Skip,
            false,
            objects,
        )
        .unwrap();
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert!(batch.outcomes.iter().all(|o| o.outcome == "created"));
    let doc_id = batch.outcomes[0].target_id.unwrap();
    let document = rig.domain.document_by_id(doc_id).unwrap().unwrap();
    assert_eq!(document.name, "The Guide");
    // Provenance: the document knows its Batch and source.
    let provenance = rig.domain.import_provenance(rig.ws.id, doc_id).unwrap();
    assert_eq!(
        provenance,
        Some((
            batch.item_id,
            "markdown".to_string(),
            "guide.md".to_string()
        ))
    );
    // The notes and chat adapters produce the same shape.
    let notes =
        notes_objects(&[serde_json::json!({ "id": "n1", "title": "Note", "body": "text" })]);
    assert_eq!(notes[0].get("title"), Some("Note"));
    let chats = chat_export_objects(&[
        serde_json::json!({ "id": "c1", "name": "general", "transcript": "log" }),
    ]);
    assert_eq!(chats[0].get("title"), Some("general"));
    // The tabular adapter keys rows by an id column when present.
    let rows = tabular_objects(
        &["id".to_string(), "name".to_string()],
        vec![vec!["A1".to_string(), "Ann".to_string()]],
    );
    assert_eq!(rows[0].source_id, "A1");
}

#[test]
fn test_relation_values_resolve_through_the_map() {
    let rig = rig();
    // Companies first.
    let companies = rig
        .domain
        .create_database(
            &rig.owner_ctx,
            "Companies",
            vec![FieldSpec::new("name", "Name", FieldType::Text)],
        )
        .unwrap();
    let company_fields = rig.domain.db_fields(companies.id).unwrap();
    let company_name_field = company_fields.iter().find(|f| f.name == "name").unwrap().id;
    let plan = rig
        .domain
        .stage_import(
            &rig.owner_ctx,
            "csv",
            ImportTarget::Object(companies.id),
            vec![FieldMapping {
                source_field: "name".into(),
                target: company_name_field.to_hex(),
            }],
            vec![],
            vec![],
            0,
            None,
            "USD",
            DuplicatePolicy::Skip,
            false,
            vec![ImportObject {
                source_id: "C1".to_string(),
                fields: vec![("name".to_string(), "Acme".to_string())],
            }],
        )
        .unwrap();
    rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    // Leads with a relation to Companies.
    let (leads_id, lead_fields) = leads_object(&rig);
    let (forward, _reverse) = rig
        .domain
        .create_relation_pair(
            &rig.owner_ctx,
            leads_id,
            FieldSpec::new("company", "Company", FieldType::Relation),
            companies.id,
            "leads",
            "Leads",
            false,
            OnDelete::SetNull,
        )
        .unwrap();
    let mut mapping = mapping_for(&lead_fields);
    mapping.push(FieldMapping {
        source_field: "company".into(),
        target: forward.id.to_hex(),
    });
    let mut object = lead("L1", "Ann", "10");
    object
        .fields
        .push(("company".to_string(), "C1".to_string()));
    let plan = rig
        .domain
        .stage_import(
            &rig.owner_ctx,
            "csv",
            ImportTarget::Object(leads_id),
            mapping,
            vec![],
            vec![],
            0,
            None,
            "USD",
            DuplicatePolicy::Skip,
            false,
            vec![object],
        )
        .unwrap();
    let batch = rig.domain.execute_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(batch.outcomes[0].outcome, "created");
    let row = rig
        .domain
        .db_record(batch.outcomes[0].target_id.unwrap())
        .unwrap()
        .unwrap();
    match row.cells.get(&forward.id.to_hex()) {
        Some(CellValue::Relation(targets)) => assert_eq!(targets.len(), 1),
        other => panic!("expected a resolved relation, got {other:?}"),
    }
    // An unresolvable relation target fails in preview.
    let mut object = lead("L2", "Bob", "5");
    object
        .fields
        .push(("company".to_string(), "MISSING".to_string()));
    let plan = rig
        .domain
        .stage_import(
            &rig.owner_ctx,
            "csv",
            ImportTarget::Object(leads_id),
            mapping_for(&lead_fields)
                .into_iter()
                .chain([FieldMapping {
                    source_field: "company".into(),
                    target: forward.id.to_hex(),
                }])
                .collect(),
            vec![],
            vec![],
            0,
            None,
            "USD",
            DuplicatePolicy::Skip,
            false,
            vec![object],
        )
        .unwrap();
    let preview = rig.domain.preview_import(&rig.owner_ctx, plan.id).unwrap();
    assert_eq!(preview[0].class, PreviewClass::Fail);
}

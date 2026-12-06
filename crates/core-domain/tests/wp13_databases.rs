//! WP13 acceptance tests, drawn from the S15 Section 11 matrix
//! in full, plus the graft acceptance selections from the
//! companion specification (field-type immutability, Relation
//! Pair atomicity, uniqueness over duplicates including on
//! deleted Records, deactivation preservation, the 1,600-Field
//! ceiling counting deleted Fields, the Label Identifier Field
//! always searchable, micros conversion exactness, and G10).

use intendant_core_domain::databases::{
    amount_to_micros, eval_formula, CellValue, FieldSpec, FieldState, FieldType, FilterClause,
    FormulaValue, OnDelete, QuerySource, RelationRender, ViewKind, ViewScope,
};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::{
    AccessLevel, ActorContext, Config, Domain, Endpoint, Id, Role, SearchQuery,
};
use intendant_core_store::MemStore;
use std::collections::HashMap;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock,
        Arc::new(TestEntropy::new(1313)),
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

fn grant(rig: &Rig, item: Id, user: Id, level: AccessLevel) {
    rig.domain
        .grant_access(&rig.owner_ctx, item, user, level)
        .unwrap();
}

/// A Database with Name (label), Stage, Revenue, Due, Notes.
struct Db {
    id: Id,
    name: Id,
    stage: Id,
    revenue: Id,
    due: Id,
    notes: Id,
}

fn make_db(rig: &Rig, name: &str) -> Db {
    let object = rig
        .domain
        .create_database(
            &rig.owner_ctx,
            name,
            vec![
                FieldSpec::new("name", "Name", FieldType::Text),
                FieldSpec::new("stage", "Stage", FieldType::Select)
                    .options(&["Prospect", "Demo", "Closed"]),
                FieldSpec::new("revenue", "Revenue", FieldType::Number),
                FieldSpec::new("due", "Due", FieldType::Date),
                FieldSpec::new("notes", "Notes", FieldType::LongText).searchable(),
            ],
        )
        .unwrap();
    let fields = rig.domain.db_fields(object.id).unwrap();
    let fid = |n: &str| fields.iter().find(|f| f.name == n).unwrap().id;
    Db {
        id: object.id,
        name: fid("name"),
        stage: fid("stage"),
        revenue: fid("revenue"),
        due: fid("due"),
        notes: fid("notes"),
    }
}

fn row(rig: &Rig, db: &Db, name: &str, stage: &str, revenue: f64) -> Id {
    rig.domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![
                (db.name, CellValue::Text(name.to_string())),
                (db.stage, CellValue::Choice(stage.to_string())),
                (db.revenue, CellValue::Number(revenue)),
            ],
        )
        .unwrap()
        .id
}

fn cell(rig: &Rig, record: Id, field: Id) -> Option<CellValue> {
    rig.domain
        .read_row(&rig.owner_ctx, record)
        .unwrap()
        .values
        .get(&field.to_hex())
        .cloned()
        .flatten()
}

// ------------------------------------------------------------ S15 test 1

#[test]
fn test1_row_has_one_cell_per_column_appears_in_table_and_is_findable() {
    let rig = rig();
    let db = make_db(&rig, "CRM");
    let r = row(&rig, &db, "Acme Corp", "Demo", 1200.0);
    let view = rig
        .domain
        .evaluate_default_view(&rig.owner_ctx, db.id)
        .unwrap();
    assert_eq!(view.rows.len(), 1);
    let row_view = &view.rows[0];
    // One Cell per Column: every live field has an entry.
    for field in rig.domain.db_fields(db.id).unwrap() {
        if !field.system && field.state != FieldState::Deleted {
            assert!(
                row_view.values.contains_key(&field.id.to_hex()),
                "missing cell for {}",
                field.name
            );
        }
    }
    assert_eq!(
        cell(&rig, r, db.name),
        Some(CellValue::Text("Acme Corp".to_string()))
    );
    // Findable by its text Cell: the Row is an Item titled by its
    // label, and the search corpus carries the text.
    let item = rig.domain.item_by_id(r).unwrap().unwrap();
    assert_eq!(item.item_type, "DatabaseRow");
    assert_eq!(item.title, "Acme Corp");
    let corpus = rig
        .domain
        .row_search_corpus(&rig.domain.db_record(r).unwrap().unwrap())
        .unwrap();
    assert!(corpus.iter().any(|t| t.contains("Acme")));
    let found = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "Acme".to_string(),
                ..SearchQuery::default()
            },
        )
        .unwrap();
    assert!(found.results.iter().any(|res| res.item.id == r));
}

// ------------------------------------------------------------ S15 test 2 + 22

#[test]
fn test2_and_22_board_drag_is_a_cell_edit_and_pipeline_shape_holds() {
    let rig = rig();
    let db = make_db(&rig, "Pipeline");
    let acme = row(&rig, &db, "Acme", "Prospect", 500.0);
    let beta = row(&rig, &db, "Beta", "Demo", 900.0);
    let board = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Board",
            ViewKind::Board,
            ViewScope::Team,
            vec![],
            None,
            true,
            Some(db.stage),
            None,
            false,
        )
        .unwrap();
    rig.domain
        .board_move(
            &rig.owner_ctx,
            board.id,
            acme,
            Some(CellValue::Choice("Demo".to_string())),
        )
        .unwrap();
    assert_eq!(
        cell(&rig, acme, db.stage),
        Some(CellValue::Choice("Demo".to_string()))
    );
    // No other Cell changed.
    assert_eq!(cell(&rig, acme, db.revenue), Some(CellValue::Number(500.0)));
    // The filtered Team View shows only Demo companies.
    let demo_view = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Demo only",
            ViewKind::Table,
            ViewScope::Team,
            vec![FilterClause {
                field_id: db.stage,
                op: "is".to_string(),
                values: vec![CellValue::Choice("Demo".to_string())],
            }],
            None,
            true,
            None,
            None,
            false,
        )
        .unwrap();
    let result = rig
        .domain
        .evaluate_view(&rig.owner_ctx, demo_view.id)
        .unwrap();
    let ids: Vec<Id> = result.rows.iter().map(|r| r.record.id).collect();
    assert!(ids.contains(&acme) && ids.contains(&beta));
    assert_eq!(ids.len(), 2);
}

// ------------------------------------------------------------ S15 test 3

#[test]
fn test3_formula_recomputes_synchronously_in_dependency_order() {
    let rig = rig();
    let db = make_db(&rig, "Math");
    let double = rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec {
                formula: Some("revenue * 2".to_string()),
                ..FieldSpec::new("doubleRevenue", "Double Revenue", FieldType::Formula)
            },
        )
        .unwrap();
    let quadruple = rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec {
                formula: Some("doubleRevenue * 2".to_string()),
                ..FieldSpec::new("quadRevenue", "Quad Revenue", FieldType::Formula)
            },
        )
        .unwrap();
    let r = row(&rig, &db, "Acme", "Demo", 100.0);
    assert_eq!(cell(&rig, r, double.id), Some(CellValue::Number(200.0)));
    assert_eq!(cell(&rig, r, quadruple.id), Some(CellValue::Number(400.0)));
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.revenue,
            Some(CellValue::Number(250.0)),
        )
        .unwrap();
    // A reader never sees a stale value.
    assert_eq!(cell(&rig, r, double.id), Some(CellValue::Number(500.0)));
    assert_eq!(cell(&rig, r, quadruple.id), Some(CellValue::Number(1000.0)));
    // A Formula Cell is never written directly.
    assert!(rig
        .domain
        .set_cell(&rig.owner_ctx, r, double.id, Some(CellValue::Number(1.0)))
        .is_err());
}

// ------------------------------------------------------------ S15 test 4 + 23

fn projects_and_tasks(rig: &Rig) -> (Db, Db, Id) {
    let projects = make_db(rig, "Projects");
    let tasks = make_db(rig, "Tasks");
    let (holding, _derived) = rig
        .domain
        .create_relation_pair(
            &rig.owner_ctx,
            tasks.id,
            FieldSpec::new("project", "Project", FieldType::Relation),
            projects.id,
            "tasks",
            "Tasks",
            false,
            OnDelete::NoAction,
        )
        .unwrap();
    (projects, tasks, holding.id)
}

#[test]
fn test4_and_23_relation_creates_link_backlink_and_broken_reference() {
    let rig = rig();
    let (projects, tasks, rel) = projects_and_tasks(&rig);
    let proj = row(&rig, &projects, "Apollo", "Demo", 0.0);
    let task = row(&rig, &tasks, "Write spec", "Prospect", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            task,
            rel,
            Some(CellValue::Relation(vec![proj])),
        )
        .unwrap();
    // The S03 Link exists and the target's Backlinks include the source.
    let backlinks = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(proj), 0)
        .unwrap();
    assert!(backlinks
        .iter()
        .any(|b| b.source_item.as_ref().map(|i| i.id) == Some(task)));
    // The source Row is reachable from the target's derived side.
    let proj_view = rig.domain.read_row(&rig.owner_ctx, proj).unwrap();
    let derived: Vec<&Vec<RelationRender>> = proj_view
        .relations
        .values()
        .filter(|renders| {
            renders
                .iter()
                .any(|r| matches!(r, RelationRender::Live { target_id, .. } if *target_id == task))
        })
        .collect();
    assert_eq!(derived.len(), 1);
    // Deleting the Project leaves a visible broken reference.
    rig.domain.delete_row(&rig.owner_ctx, proj).unwrap();
    let task_view = rig.domain.read_row(&rig.owner_ctx, task).unwrap();
    let renders = &task_view.relations[&rel.to_hex()];
    assert!(matches!(renders[0], RelationRender::Broken { .. }));
    // Clearing ends the Link.
    rig.domain
        .set_cell(&rig.owner_ctx, task, rel, None)
        .unwrap();
    let task_view = rig.domain.read_row(&rig.owner_ctx, task).unwrap();
    assert!(task_view.relations[&rel.to_hex()].is_empty());
}

#[test]
fn test23b_unreadable_target_database_renders_inaccessible_without_leak() {
    let rig = rig();
    let (member_user, member_ctx) = add_member(&rig, "member@example.com", "Member");
    let (projects, tasks, rel) = projects_and_tasks(&rig);
    let proj = row(&rig, &projects, "Secret Project", "Demo", 0.0);
    let task = row(&rig, &tasks, "Visible Task", "Prospect", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            task,
            rel,
            Some(CellValue::Relation(vec![proj])),
        )
        .unwrap();
    // The member may read Tasks but not Projects.
    grant(&rig, tasks.id, member_user.id, AccessLevel::Viewer);
    let view = rig.domain.read_row(&member_ctx, task).unwrap();
    let renders = &view.relations[&rel.to_hex()];
    assert_eq!(renders.len(), 1);
    assert!(matches!(renders[0], RelationRender::Inaccessible));
}

// ------------------------------------------------------------ S15 test 5

#[test]
fn test5_team_view_shared_personal_view_invisible() {
    let rig = rig();
    let (_member_user, member_ctx) = add_member(&rig, "member@example.com", "Member");
    let db = make_db(&rig, "Shared");
    row(&rig, &db, "Acme", "Demo", 10.0);
    row(&rig, &db, "Beta", "Prospect", 20.0);
    grant(&rig, db.id, _member_user.id, AccessLevel::Viewer);
    let team = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Demo team",
            ViewKind::Table,
            ViewScope::Team,
            vec![FilterClause {
                field_id: db.stage,
                op: "is".to_string(),
                values: vec![CellValue::Choice("Demo".to_string())],
            }],
            Some(db.revenue),
            false,
            None,
            None,
            false,
        )
        .unwrap();
    let personal = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Mine",
            ViewKind::Table,
            ViewScope::Personal,
            vec![],
            None,
            true,
            None,
            None,
            false,
        )
        .unwrap();
    let member_views = rig.domain.list_views(&member_ctx, db.id).unwrap();
    assert!(member_views.iter().any(|v| v.id == team.id));
    assert!(!member_views.iter().any(|v| v.id == personal.id));
    // The second Member sees the same filtered, sorted Rows.
    let result = rig.domain.evaluate_view(&member_ctx, team.id).unwrap();
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0].label, "Acme");
    // Evaluating the Personal View as another actor is not-found.
    assert!(rig.domain.evaluate_view(&member_ctx, personal.id).is_err());
}

// ------------------------------------------------------------ S15 test 7 + 8

#[test]
fn test7_timeline_lists_dateless_rows_as_unscheduled() {
    let rig = rig();
    let db = make_db(&rig, "Schedule");
    let dated = row(&rig, &db, "Dated", "Demo", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            dated,
            db.due,
            Some(CellValue::Date("2026-01-15".to_string())),
        )
        .unwrap();
    let undated = row(&rig, &db, "Undated", "Demo", 0.0);
    let timeline = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Timeline",
            ViewKind::Timeline,
            ViewScope::Team,
            vec![],
            None,
            true,
            None,
            Some(db.due),
            false,
        )
        .unwrap();
    let result = rig
        .domain
        .evaluate_view(&rig.owner_ctx, timeline.id)
        .unwrap();
    assert_eq!(result.rows.len(), 2);
    assert_eq!(result.unscheduled, vec![undated]);
}

#[test]
fn test8_board_ungrouped_column_and_hidden_variant() {
    let rig = rig();
    let db = make_db(&rig, "BoardDb");
    let empty = rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![(db.name, CellValue::Text("NoStage".to_string()))],
        )
        .unwrap()
        .id;
    row(&rig, &db, "Staged", "Demo", 0.0);
    let board = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Board",
            ViewKind::Board,
            ViewScope::Team,
            vec![],
            None,
            true,
            Some(db.stage),
            None,
            false,
        )
        .unwrap();
    let result = rig.domain.evaluate_view(&rig.owner_ctx, board.id).unwrap();
    let ungrouped = result.groups.iter().find(|(g, _)| g.is_none()).unwrap();
    assert_eq!(ungrouped.1, vec![empty]);
    let hidden = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Board hidden",
            ViewKind::Board,
            ViewScope::Team,
            vec![],
            None,
            true,
            Some(db.stage),
            None,
            true,
        )
        .unwrap();
    let result = rig.domain.evaluate_view(&rig.owner_ctx, hidden.id).unwrap();
    assert!(result.groups.iter().all(|(g, _)| g.is_some()));
}

// ------------------------------------------------------------ S15 test 9 + 20 + 21

#[test]
fn test9_20_21_last_writer_wins_per_cell_never_per_row() {
    let rig = rig();
    let db = make_db(&rig, "Concurrent");
    let r = row(&rig, &db, "Acme", "Prospect", 1.0);
    // Different Cells: both edits stand.
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.stage,
            Some(CellValue::Choice("Demo".to_string())),
        )
        .unwrap();
    rig.domain
        .set_cell(&rig.owner_ctx, r, db.revenue, Some(CellValue::Number(42.0)))
        .unwrap();
    assert_eq!(
        cell(&rig, r, db.stage),
        Some(CellValue::Choice("Demo".to_string()))
    );
    assert_eq!(cell(&rig, r, db.revenue), Some(CellValue::Number(42.0)));
    // Same Cell: the later accepted edit wins.
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.revenue,
            Some(CellValue::Number(100.0)),
        )
        .unwrap();
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.revenue,
            Some(CellValue::Number(200.0)),
        )
        .unwrap();
    assert_eq!(cell(&rig, r, db.revenue), Some(CellValue::Number(200.0)));
}

// ------------------------------------------------------------ S15 test 10

#[test]
fn test10_formula_survives_rename_and_breaks_on_column_removal() {
    let rig = rig();
    let db = make_db(&rig, "Formulas");
    let total = rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec {
                formula: Some("revenue + 1".to_string()),
                ..FieldSpec::new("total", "Total", FieldType::Formula)
            },
        )
        .unwrap();
    let r = row(&rig, &db, "Acme", "Demo", 10.0);
    assert_eq!(cell(&rig, r, total.id), Some(CellValue::Number(11.0)));
    rig.domain
        .rename_field(&rig.owner_ctx, db.revenue, "Gross Revenue")
        .unwrap();
    assert_eq!(cell(&rig, r, total.id), Some(CellValue::Number(11.0)));
    rig.domain.delete_field(&rig.owner_ctx, db.revenue).unwrap();
    let view = rig.domain.read_row(&rig.owner_ctx, r).unwrap();
    assert!(view.broken_formulas.contains(&total.id));
    assert_eq!(view.values[&total.id.to_hex()], None);
}

// ------------------------------------------------------------ S15 test 11 + 17

#[test]
fn test11_and_17_saved_query_partial_standing_and_deleted_source() {
    let rig = rig();
    let (_member_user, member_ctx) = add_member(&rig, "member@example.com", "Member");
    let a = make_db(&rig, "Alpha");
    let b = make_db(&rig, "Beta");
    row(&rig, &a, "AOne", "Demo", 1.0);
    row(&rig, &b, "BOne", "Demo", 2.0);
    grant(&rig, a.id, _member_user.id, AccessLevel::Viewer);
    let query = rig
        .domain
        .create_saved_query(
            &rig.owner_ctx,
            "Both",
            "select from alpha and beta",
            vec![
                QuerySource {
                    object_id: a.id,
                    filter: vec![],
                },
                QuerySource {
                    object_id: b.id,
                    filter: vec![],
                },
            ],
        )
        .unwrap();
    let result = rig.domain.run_saved_query(&member_ctx, query.id).unwrap();
    assert_eq!(result.rows_by_source.len(), 1);
    assert_eq!(result.rows_by_source[0].0, a.id);
    assert_eq!(result.inaccessible_sources, vec![b.id]);
    // Deleting Beta: the query reports it unavailable and still
    // returns Alpha's Rows (run as the owner).
    rig.domain.delete_database(&rig.owner_ctx, b.id).unwrap();
    let result = rig
        .domain
        .run_saved_query(&rig.owner_ctx, query.id)
        .unwrap();
    assert_eq!(result.unavailable_sources, vec![b.id]);
    assert_eq!(result.rows_by_source.len(), 1);
    assert_eq!(result.rows_by_source[0].1.len(), 1);
}

// ------------------------------------------------------------ S15 test 12

#[test]
fn test12_label_change_renders_under_current_label_rule() {
    let rig = rig();
    let db = make_db(&rig, "Labels");
    let r = row(&rig, &db, "Old Name", "Demo", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.name,
            Some(CellValue::Text("New Name".to_string())),
        )
        .unwrap();
    let item = rig.domain.item_by_id(r).unwrap().unwrap();
    assert_eq!(item.title, "New Name");
    let view = rig.domain.read_row(&rig.owner_ctx, r).unwrap();
    assert_eq!(view.label, "New Name");
}

// ------------------------------------------------------------ S15 test 13 + 14

#[test]
fn test13_unreadable_database_is_not_disclosed() {
    let rig = rig();
    let (_member_user, member_ctx) = add_member(&rig, "member@example.com", "Member");
    let db = make_db(&rig, "Hidden");
    let r = row(&rig, &db, "Secret Row", "Demo", 0.0);
    assert!(rig.domain.read_row(&member_ctx, r).is_err());
    assert!(rig
        .domain
        .evaluate_default_view(&member_ctx, db.id)
        .is_err());
    let found = rig
        .domain
        .search(
            &member_ctx,
            &SearchQuery {
                text: "Secret Row".to_string(),
                ..SearchQuery::default()
            },
        )
        .unwrap();
    assert!(!found.results.iter().any(|res| res.item.id == r));
}

#[test]
fn test14_invalid_cell_value_refused_whole_and_names_column() {
    let rig = rig();
    let db = make_db(&rig, "Strict");
    let r = row(&rig, &db, "Acme", "Demo", 5.0);
    let err = rig
        .domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.revenue,
            Some(CellValue::Text("not a number".to_string())),
        )
        .unwrap_err();
    assert!(
        err.message().contains("Revenue"),
        "reason names the column: {}",
        err.message()
    );
    assert_eq!(cell(&rig, r, db.revenue), Some(CellValue::Number(5.0)));
    // A bulk write with one invalid Field stores nothing.
    let err = rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![
                (db.name, CellValue::Text("Bad".to_string())),
                (db.stage, CellValue::Choice("Nope".to_string())),
            ],
        )
        .unwrap_err();
    assert!(err.message().contains("Stage"));
    let view = rig
        .domain
        .evaluate_default_view(&rig.owner_ctx, db.id)
        .unwrap();
    assert_eq!(view.rows.len(), 1);
}

// ------------------------------------------------------------ S15 test 15

#[test]
fn test15_formula_cycle_refused_at_definition() {
    let rig = rig();
    let db = make_db(&rig, "Cycles");
    let err = rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec {
                formula: Some("loopy + 1".to_string()),
                ..FieldSpec::new("loopy", "Loopy", FieldType::Formula)
            },
        )
        .unwrap_err();
    assert!(err.message().contains("cycle") || err.message().contains("itself"));
    assert!(!rig
        .domain
        .db_fields(db.id)
        .unwrap()
        .iter()
        .any(|f| f.name == "loopy"));
}

// ------------------------------------------------------------ S15 test 16

#[test]
fn test16_row_deletion_breaks_relation_references_visibly() {
    let rig = rig();
    let (projects, tasks, rel) = projects_and_tasks(&rig);
    let proj = row(&rig, &projects, "Apollo", "Demo", 0.0);
    let task = row(&rig, &tasks, "Write spec", "Prospect", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            task,
            rel,
            Some(CellValue::Relation(vec![proj])),
        )
        .unwrap();
    rig.domain.delete_row(&rig.owner_ctx, proj).unwrap();
    // Hard and immediate: no read, no restore surface.
    assert!(rig.domain.db_record(proj).unwrap().is_none());
    assert!(rig.domain.read_row(&rig.owner_ctx, proj).is_err());
    let view = rig.domain.read_row(&rig.owner_ctx, task).unwrap();
    assert!(matches!(
        view.relations[&rel.to_hex()][0],
        RelationRender::Broken { .. }
    ));
}

// ------------------------------------------------------------ S15 test 18

#[test]
fn test18_board_drag_to_valueless_column_refused() {
    let rig = rig();
    let db = make_db(&rig, "DragDb");
    let r = row(&rig, &db, "Acme", "Demo", 0.0);
    let board = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Board",
            ViewKind::Board,
            ViewScope::Team,
            vec![],
            None,
            true,
            Some(db.stage),
            None,
            false,
        )
        .unwrap();
    assert!(rig
        .domain
        .board_move(&rig.owner_ctx, board.id, r, None)
        .is_err());
    assert_eq!(
        cell(&rig, r, db.stage),
        Some(CellValue::Choice("Demo".to_string()))
    );
    // Grouping by a non-discrete Column is refused at View creation.
    assert!(rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Bad board",
            ViewKind::Board,
            ViewScope::Team,
            vec![],
            None,
            true,
            Some(db.name),
            None,
            false,
        )
        .is_err());
}

// ------------------------------------------------------------ S15 test 19

#[test]
fn test19_schema_change_and_cell_edit_resolve_in_acceptance_order() {
    let rig = rig();
    let db = make_db(&rig, "RaceDb");
    let r = row(&rig, &db, "Acme", "Demo", 7.0);
    // A View whose filter names the Notes Column.
    let view = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Filtered",
            ViewKind::Table,
            ViewScope::Team,
            vec![FilterClause {
                field_id: db.notes,
                op: "contains".to_string(),
                values: vec![CellValue::Text("kept".to_string())],
            }],
            None,
            true,
            None,
            None,
            false,
        )
        .unwrap();
    // Edit accepted before the removal is in history.
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.notes,
            Some(CellValue::Text("kept".to_string())),
        )
        .unwrap();
    rig.domain.delete_field(&rig.owner_ctx, db.notes).unwrap();
    // An edit naming the removed Column is refused.
    assert!(rig
        .domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.notes,
            Some(CellValue::Text("late".to_string()))
        )
        .is_err());
    // The View renders with that filter clause reported as
    // broken and ignored for matching.
    let views = rig.domain.list_views(&rig.owner_ctx, db.id).unwrap();
    let stored = views.iter().find(|v| v.id == view.id).unwrap();
    assert_eq!(stored.broken_clauses.len(), 1);
    let result = rig.domain.evaluate_view(&rig.owner_ctx, view.id).unwrap();
    assert_eq!(result.rows.len(), 1);
}

// ------------------------------------------------------------ S15 test 24

#[test]
fn test24_view_independence() {
    let rig = rig();
    let db = make_db(&rig, "Views");
    let r = row(&rig, &db, "Acme", "Prospect", 1.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.due,
            Some(CellValue::Date("2026-02-01".to_string())),
        )
        .unwrap();
    let table = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "T",
            ViewKind::Table,
            ViewScope::Team,
            vec![],
            None,
            true,
            None,
            None,
            false,
        )
        .unwrap();
    let board = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "B",
            ViewKind::Board,
            ViewScope::Team,
            vec![],
            None,
            true,
            Some(db.stage),
            None,
            false,
        )
        .unwrap();
    let timeline = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "L",
            ViewKind::Timeline,
            ViewScope::Team,
            vec![],
            None,
            true,
            None,
            Some(db.due),
            false,
        )
        .unwrap();
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            r,
            db.stage,
            Some(CellValue::Choice("Closed".to_string())),
        )
        .unwrap();
    for view_id in [table.id, board.id, timeline.id] {
        let result = rig.domain.evaluate_view(&rig.owner_ctx, view_id).unwrap();
        assert_eq!(result.rows.len(), 1);
        assert_eq!(
            result.rows[0].values[&db.stage.to_hex()],
            Some(CellValue::Choice("Closed".to_string()))
        );
    }
    rig.domain.delete_view(&rig.owner_ctx, board.id).unwrap();
    assert_eq!(
        rig.domain
            .evaluate_default_view(&rig.owner_ctx, db.id)
            .unwrap()
            .rows
            .len(),
        1
    );
    assert!(rig.domain.evaluate_view(&rig.owner_ctx, table.id).is_ok());
    assert!(rig
        .domain
        .evaluate_view(&rig.owner_ctx, timeline.id)
        .is_ok());
}

// ------------------------------------------------------------ S15 test 25

#[test]
fn test25_agent_query_runs_under_narrower_standing_and_never_writes() {
    let rig = rig();
    let (agent_user, agent_ctx) = add_member(&rig, "agent@example.com", "Agent");
    let db = make_db(&rig, "AgentDb");
    row(&rig, &db, "Acme", "Demo", 100.0);
    row(&rig, &db, "Beta", "Prospect", 50.0);
    // The agent cannot read the Database: the narrower standing governs.
    assert!(rig
        .domain
        .agent_query(&rig.owner_ctx, &agent_ctx, db.id, vec![])
        .is_err());
    grant(&rig, db.id, agent_user.id, AccessLevel::Viewer);
    let rows = rig
        .domain
        .agent_query(
            &rig.owner_ctx,
            &agent_ctx,
            db.id,
            vec![FilterClause {
                field_id: db.stage,
                op: "is".to_string(),
                values: vec![CellValue::Choice("Demo".to_string())],
            }],
        )
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, "Acme");
    // The query run changed no Row.
    assert_eq!(
        rig.domain
            .evaluate_default_view(&rig.owner_ctx, db.id)
            .unwrap()
            .rows
            .len(),
        2
    );
}

// ------------------------------------------------------------ graft: G1/G9/G10

#[test]
fn graft_g1_system_fields_and_g10_projection_atomicity() {
    let rig = rig();
    let db = make_db(&rig, "Registry");
    let fields = rig.domain.db_fields(db.id).unwrap();
    for system in [
        "identifier",
        "createdAt",
        "updatedAt",
        "createdBy",
        "updatedBy",
        "position",
        "deletedAt",
    ] {
        assert!(
            fields.iter().any(|f| f.name == system && f.system),
            "missing system field {system}"
        );
    }
    // G10: after a schema change returns, every surface reflects it.
    let added = rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec::new("score", "Score", FieldType::Number),
        )
        .unwrap();
    let r = row(&rig, &db, "Acme", "Demo", 0.0);
    let view = rig.domain.read_row(&rig.owner_ctx, r).unwrap();
    assert!(view.values.contains_key(&added.id.to_hex()));
    assert_eq!(
        rig.domain.filter_operators(added.id).unwrap(),
        &["is", "is_not", "gte", "lte", "is_empty", "is_not_empty"][..]
    );
    // A failed change changes nothing.
    let before = rig.domain.db_fields(db.id).unwrap().len();
    assert!(rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec::new("score", "Score Again", FieldType::Number)
        )
        .is_err());
    assert_eq!(rig.domain.db_fields(db.id).unwrap().len(), before);
    // G6: a new Field enters at the permission baseline — a
    // Viewer of the Database reads it from creation.
    let (member_user, member_ctx) = add_member(&rig, "member@example.com", "Member");
    grant(&rig, db.id, member_user.id, AccessLevel::Viewer);
    let member_view = rig.domain.read_row(&member_ctx, r).unwrap();
    assert!(member_view.values.contains_key(&added.id.to_hex()));
}

#[test]
fn graft_field_type_is_immutable_and_names_are_validated() {
    let rig = rig();
    let db = make_db(&rig, "Immutable");
    // No type-change operation exists; a rename changes the
    // label only and the type stands.
    let renamed = rig
        .domain
        .rename_field(&rig.owner_ctx, db.revenue, "Gross")
        .unwrap();
    assert_eq!(renamed.field_type, FieldType::Number);
    // Field name rules: lowercase-initial letters and digits,
    // not reserved.
    for bad in ["Score", "type", "workflow", "has space", "9lives"] {
        assert!(
            rig.domain
                .create_field(
                    &rig.owner_ctx,
                    db.id,
                    FieldSpec::new(bad, "Whatever", FieldType::Text)
                )
                .is_err(),
            "name {bad} refused"
        );
    }
}

#[test]
fn graft_schema_changes_require_administration_standing() {
    let rig = rig();
    let (_member_user, member_ctx) = add_member(&rig, "member@example.com", "Member");
    assert!(rig
        .domain
        .create_database(
            &member_ctx,
            "Nope",
            vec![FieldSpec::new("name", "Name", FieldType::Text)]
        )
        .is_err());
    let db = make_db(&rig, "Gated");
    assert!(rig
        .domain
        .create_field(
            &member_ctx,
            db.id,
            FieldSpec::new("extra", "Extra", FieldType::Text)
        )
        .is_err());
}

// ------------------------------------------------------------ graft: pair atomicity

#[test]
fn graft_relation_pair_atomicity_forced_failure_leaves_neither_side() {
    let rig = rig();
    let a = make_db(&rig, "SideA");
    let b = make_db(&rig, "SideB");
    let result = rig.domain.create_relation_pair_inner(
        &rig.owner_ctx,
        a.id,
        FieldSpec::new("linkB", "Link B", FieldType::Relation),
        b.id,
        "linkA",
        "Link A",
        false,
        OnDelete::SetNull,
        true,
    );
    assert!(result.is_err());
    assert!(!rig
        .domain
        .db_fields(a.id)
        .unwrap()
        .iter()
        .any(|f| f.name == "linkB"));
    assert!(!rig
        .domain
        .db_fields(b.id)
        .unwrap()
        .iter()
        .any(|f| f.name == "linkA"));
}

#[test]
fn graft_relation_pair_sides_and_derived_write_refusal() {
    let rig = rig();
    let (projects, tasks, rel) = projects_and_tasks(&rig);
    let proj = row(&rig, &projects, "Apollo", "Demo", 0.0);
    let task = row(&rig, &tasks, "Spec", "Prospect", 0.0);
    // Writing the derived one-to-many side directly is refused.
    let derived = rig
        .domain
        .db_fields(projects.id)
        .unwrap()
        .into_iter()
        .find(|f| f.name == "tasks")
        .unwrap();
    assert!(rig
        .domain
        .set_cell(
            &rig.owner_ctx,
            proj,
            derived.id,
            Some(CellValue::Relation(vec![task]))
        )
        .is_err());
    // Re-pointing moves the Record between collections atomically.
    let proj2 = row(&rig, &projects, "Gemini", "Demo", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            task,
            rel,
            Some(CellValue::Relation(vec![proj])),
        )
        .unwrap();
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            task,
            rel,
            Some(CellValue::Relation(vec![proj2])),
        )
        .unwrap();
    let first = rig.domain.read_row(&rig.owner_ctx, proj).unwrap();
    assert!(first.relations.values().all(|renders| renders.is_empty()));
    let second = rig.domain.read_row(&rig.owner_ctx, proj2).unwrap();
    assert!(second.relations.values().any(|renders| renders
        .iter()
        .any(|r| matches!(r, RelationRender::Live { target_id, .. } if *target_id == task))));
    // A target of the wrong Object, or a missing target, is refused.
    let other = row(&rig, &tasks, "Other Task", "Demo", 0.0);
    assert!(rig
        .domain
        .set_cell(
            &rig.owner_ctx,
            task,
            rel,
            Some(CellValue::Relation(vec![other]))
        )
        .is_err());
    assert!(rig
        .domain
        .set_cell(
            &rig.owner_ctx,
            task,
            rel,
            Some(CellValue::Relation(vec![Id(987654)]))
        )
        .is_err());
}

// ------------------------------------------------------------ graft: on-delete actions

#[test]
fn graft_on_delete_actions_cascade_set_null_restrict() {
    let rig = rig();
    // Set null (the default): the holding Cell is cleared and
    // the Link ends.
    let parents = make_db(&rig, "Parents");
    let children = make_db(&rig, "Children");
    let (rel_null, _) = rig
        .domain
        .create_relation_pair(
            &rig.owner_ctx,
            children.id,
            FieldSpec::new("parent", "Parent", FieldType::Relation),
            parents.id,
            "children",
            "Children",
            false,
            OnDelete::SetNull,
        )
        .unwrap();
    let p = row(&rig, &parents, "P1", "Demo", 0.0);
    let c = row(&rig, &children, "C1", "Demo", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            c,
            rel_null.id,
            Some(CellValue::Relation(vec![p])),
        )
        .unwrap();
    rig.domain.delete_row(&rig.owner_ctx, p).unwrap();
    let view = rig.domain.read_row(&rig.owner_ctx, c).unwrap();
    assert!(view.relations[&rel_null.id.to_hex()].is_empty());
    assert_eq!(view.values[&rel_null.id.to_hex()], None);

    // Cascade: deleting the target deletes the holder.
    let (rel_cascade, _) = rig
        .domain
        .create_relation_pair(
            &rig.owner_ctx,
            children.id,
            FieldSpec::new("guardian", "Guardian", FieldType::Relation),
            parents.id,
            "wards",
            "Wards",
            false,
            OnDelete::Cascade,
        )
        .unwrap();
    let p2 = row(&rig, &parents, "P2", "Demo", 0.0);
    let c2 = row(&rig, &children, "C2", "Demo", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            c2,
            rel_cascade.id,
            Some(CellValue::Relation(vec![p2])),
        )
        .unwrap();
    rig.domain.delete_row(&rig.owner_ctx, p2).unwrap();
    assert!(rig.domain.db_record(c2).unwrap().is_none());

    // Restrict: deletion is refused while a holder points at it.
    let (rel_restrict, _) = rig
        .domain
        .create_relation_pair(
            &rig.owner_ctx,
            children.id,
            FieldSpec::new("anchor", "Anchor", FieldType::Relation),
            parents.id,
            "anchored",
            "Anchored",
            false,
            OnDelete::Restrict,
        )
        .unwrap();
    let p3 = row(&rig, &parents, "P3", "Demo", 0.0);
    let c3 = row(&rig, &children, "C3", "Demo", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            c3,
            rel_restrict.id,
            Some(CellValue::Relation(vec![p3])),
        )
        .unwrap();
    assert!(rig.domain.delete_row(&rig.owner_ctx, p3).is_err());
    assert!(rig.domain.db_record(p3).unwrap().is_some());
}

// ------------------------------------------------------------ graft: uniqueness

#[test]
fn graft_uniqueness_set_over_duplicates_including_deleted_records_errors() {
    let rig = rig();
    let db = make_db(&rig, "UniqueDb");
    let code = rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec::new("code", "Code", FieldType::Text),
        )
        .unwrap();
    let r1 = rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![
                (db.name, CellValue::Text("One".to_string())),
                (code.id, CellValue::Text("X1".to_string())),
            ],
        )
        .unwrap()
        .id;
    let _r2 = rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![
                (db.name, CellValue::Text("Two".to_string())),
                (code.id, CellValue::Text("X1".to_string())),
            ],
        )
        .unwrap()
        .id;
    // One duplicate is deleted; the deleted Record's value
    // still blocks setting the flag.
    rig.domain.delete_row(&rig.owner_ctx, r1).unwrap();
    let err = rig
        .domain
        .set_field_unique(&rig.owner_ctx, code.id, true)
        .unwrap_err();
    assert!(
        err.message().contains("duplicate"),
        "directs to duplicates: {}",
        err.message()
    );
    // Resolve: clear the surviving duplicate, then the flag sets.
    let live = rig
        .domain
        .evaluate_default_view(&rig.owner_ctx, db.id)
        .unwrap();
    let survivor = live.rows[0].record.id;
    rig.domain
        .set_cell(&rig.owner_ctx, survivor, code.id, None)
        .unwrap();
    // With the live duplicate resolved, only the deleted
    // Record holds X1: no duplicate pair remains, so the flag
    // now sets. Ordinary write enforcement counts live Records
    // only (the companion specification leaves that leg open;
    // the choice is recorded in the ledger).
    rig.domain
        .set_field_unique(&rig.owner_ctx, code.id, true)
        .unwrap();
    rig.domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![
                (db.name, CellValue::Text("Three".to_string())),
                (code.id, CellValue::Text("X1".to_string())),
            ],
        )
        .unwrap();
}

#[test]
fn graft_uniqueness_write_refused_on_live_duplicate() {
    let rig = rig();
    let db = make_db(&rig, "UniqueWrite");
    let code = rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec {
                unique: true,
                ..FieldSpec::new("code", "Code", FieldType::Text)
            },
        )
        .unwrap();
    rig.domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![
                (db.name, CellValue::Text("One".to_string())),
                (code.id, CellValue::Text("X1".to_string())),
            ],
        )
        .unwrap();
    assert!(rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![
                (db.name, CellValue::Text("Two".to_string())),
                (code.id, CellValue::Text("X1".to_string()))
            ],
        )
        .is_err());
}

// ------------------------------------------------------------ graft: deactivation

#[test]
fn graft_deactivation_preserves_values_and_links_store_writes_land() {
    let rig = rig();
    let (projects, tasks, rel) = projects_and_tasks(&rig);
    let proj = row(&rig, &projects, "Apollo", "Demo", 0.0);
    let task = row(&rig, &tasks, "Spec", "Prospect", 0.0);
    rig.domain
        .set_cell(
            &rig.owner_ctx,
            task,
            rel,
            Some(CellValue::Relation(vec![proj])),
        )
        .unwrap();
    rig.domain.deactivate_field(&rig.owner_ctx, rel).unwrap();
    // Stored values and existing links are preserved and readable.
    let view = rig.domain.read_row(&rig.owner_ctx, task).unwrap();
    assert!(matches!(
        view.relations[&rel.to_hex()][0],
        RelationRender::Live { .. }
    ));
    // New interface values are refused...
    let task2 = row(&rig, &tasks, "Second", "Prospect", 0.0);
    assert!(rig
        .domain
        .set_cell(
            &rig.owner_ctx,
            task2,
            rel,
            Some(CellValue::Relation(vec![proj]))
        )
        .is_err());
    // ...but store/API writes still land (ledger entry 81).
    rig.domain
        .set_cell_via_store(
            &rig.owner_ctx,
            task2,
            rel,
            Some(CellValue::Relation(vec![proj])),
        )
        .unwrap();
    let view = rig.domain.read_row(&rig.owner_ctx, task2).unwrap();
    assert!(matches!(
        view.relations[&rel.to_hex()][0],
        RelationRender::Live { .. }
    ));
    // Reactivation restores full standing.
    rig.domain.reactivate_field(&rig.owner_ctx, rel).unwrap();
    let task3 = row(&rig, &tasks, "Third", "Prospect", 0.0);
    assert!(rig
        .domain
        .set_cell(
            &rig.owner_ctx,
            task3,
            rel,
            Some(CellValue::Relation(vec![proj]))
        )
        .is_ok());
}

// ------------------------------------------------------------ graft: ceiling

#[test]
fn graft_field_ceiling_1600_counting_deleted_fields() {
    let rig = rig();
    let mut specs: Vec<FieldSpec> = vec![FieldSpec::new("name", "Name", FieldType::Text)];
    for i in 0..1589 {
        specs.push(FieldSpec::new(
            &format!("f{i}"),
            &format!("Field {i}"),
            FieldType::Number,
        ));
    }
    let object = rig
        .domain
        .create_database(&rig.owner_ctx, "Wide", specs)
        .unwrap();
    // 7 system + 1590 user = 1597.
    assert_eq!(rig.domain.db_fields(object.id).unwrap().len(), 1597);
    for i in 0..3 {
        rig.domain
            .create_field(
                &rig.owner_ctx,
                object.id,
                FieldSpec::new(&format!("g{i}"), &format!("G {i}"), FieldType::Text),
            )
            .unwrap();
    }
    assert_eq!(rig.domain.db_fields(object.id).unwrap().len(), 1600);
    assert!(rig
        .domain
        .create_field(
            &rig.owner_ctx,
            object.id,
            FieldSpec::new("overflow", "Overflow", FieldType::Text)
        )
        .is_err());
    // Deleting a Field does not free a slot: deleted Fields count.
    let victim = rig
        .domain
        .db_fields(object.id)
        .unwrap()
        .into_iter()
        .find(|f| f.name == "g0")
        .unwrap();
    rig.domain.delete_field(&rig.owner_ctx, victim.id).unwrap();
    assert!(rig
        .domain
        .create_field(
            &rig.owner_ctx,
            object.id,
            FieldSpec::new("overflow", "Overflow", FieldType::Text)
        )
        .is_err());
}

// ------------------------------------------------------------ graft: options

#[test]
fn graft_select_option_rules() {
    let rig = rig();
    let db = make_db(&rig, "Options");
    // Duplicate option values within one Field are refused.
    assert!(rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec::new("dup", "Dup", FieldType::Select).options(&["A", "A"]),
        )
        .is_err());
    let r = row(&rig, &db, "Acme", "Demo", 0.0);
    // Removing an option Records still hold is refused.
    assert!(rig
        .domain
        .remove_select_option(&rig.owner_ctx, db.stage, "Demo")
        .is_err());
    // A deactivated option is preserved on Records and not
    // offered for new picks.
    rig.domain
        .set_option_active(&rig.owner_ctx, db.stage, "Demo", false)
        .unwrap();
    assert_eq!(
        cell(&rig, r, db.stage),
        Some(CellValue::Choice("Demo".to_string()))
    );
    assert!(rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![
                (db.name, CellValue::Text("New".to_string())),
                (db.stage, CellValue::Choice("Demo".to_string())),
            ],
        )
        .is_err());
    // Removing an unheld option succeeds.
    rig.domain
        .remove_select_option(&rig.owner_ctx, db.stage, "Closed")
        .unwrap();
}

// ------------------------------------------------------------ graft: currency, dates, rating

#[test]
fn graft_currency_micros_exactness_and_completeness() {
    assert_eq!(amount_to_micros(1234.56), 1_234_560_000);
    let rig = rig();
    let db = make_db(&rig, "Money");
    let amount = rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec::new("amount", "Amount", FieldType::Currency),
        )
        .unwrap();
    let r = rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![
                (db.name, CellValue::Text("Deal".to_string())),
                (
                    amount.id,
                    CellValue::Currency {
                        micros: amount_to_micros(1234.56),
                        code: "USD".to_string(),
                    },
                ),
            ],
        )
        .unwrap()
        .id;
    assert_eq!(
        cell(&rig, r, amount.id),
        Some(CellValue::Currency {
            micros: 1_234_560_000,
            code: "USD".to_string()
        })
    );
    // An unlisted code is refused.
    assert!(rig
        .domain
        .set_cell(
            &rig.owner_ctx,
            r,
            amount.id,
            Some(CellValue::Currency {
                micros: 100,
                code: "BTC".to_string()
            }),
        )
        .is_err());
    assert!(rig
        .domain
        .set_cell(
            &rig.owner_ctx,
            r,
            amount.id,
            Some(CellValue::Currency {
                micros: 100,
                code: "US".to_string()
            }),
        )
        .is_err());
}

#[test]
fn graft_date_field_truncates_datetime_and_rating_bounds() {
    let rig = rig();
    let db = make_db(&rig, "Dates");
    let r = row(&rig, &db, "Acme", "Demo", 0.0);
    // 2026-01-15T12:00:00Z in millis.
    let ms: i64 = 1_768_478_400_000;
    rig.domain
        .set_cell(&rig.owner_ctx, r, db.due, Some(CellValue::DateTime(ms)))
        .unwrap();
    assert_eq!(
        cell(&rig, r, db.due),
        Some(CellValue::Date("2026-01-15".to_string()))
    );
    let rating = rig
        .domain
        .create_field(
            &rig.owner_ctx,
            db.id,
            FieldSpec::new("rating", "Rating", FieldType::Rating),
        )
        .unwrap();
    rig.domain
        .set_cell(&rig.owner_ctx, r, rating.id, Some(CellValue::Rating(5)))
        .unwrap();
    assert!(rig
        .domain
        .set_cell(&rig.owner_ctx, r, rating.id, Some(CellValue::Rating(6)))
        .is_err());
    assert!(rig
        .domain
        .set_cell(&rig.owner_ctx, r, rating.id, Some(CellValue::Rating(0)))
        .is_err());
}

// ------------------------------------------------------------ graft: label + corpus

#[test]
fn graft_label_identifier_always_searchable() {
    let rig = rig();
    // The label Field in make_db is NOT marked searchable.
    let db = make_db(&rig, "Corpus");
    let notes_only = rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![(db.notes, CellValue::Text("uniquesearchterm".to_string()))],
        )
        .unwrap()
        .id;
    let record = rig.domain.db_record(notes_only).unwrap().unwrap();
    let corpus = rig.domain.row_search_corpus(&record).unwrap();
    assert!(corpus.iter().any(|t| t.contains("uniquesearchterm")));
    let labelled = row(&rig, &db, "LabelVisible", "Demo", 0.0);
    let record = rig.domain.db_record(labelled).unwrap().unwrap();
    let corpus = rig.domain.row_search_corpus(&record).unwrap();
    assert!(corpus.iter().any(|t| t.contains("LabelVisible")));
    // A non-searchable, non-label Field contributes nothing.
    let rev_only = rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![(db.revenue, CellValue::Number(777777.0))],
        )
        .unwrap()
        .id;
    let record = rig.domain.db_record(rev_only).unwrap().unwrap();
    let corpus = rig.domain.row_search_corpus(&record).unwrap();
    assert!(!corpus.iter().any(|t| t.contains("777777")));
}

// ------------------------------------------------------------ graft: formula language

#[test]
fn graft_formula_expression_language_functions() {
    let mut fields: HashMap<String, FormulaValue> = HashMap::new();
    fields.insert("name".to_string(), FormulaValue::Text("Acme".to_string()));
    fields.insert("revenue".to_string(), FormulaValue::Number(50.0));
    fields.insert("missing".to_string(), FormulaValue::Empty);
    assert_eq!(
        eval_formula("LEN(name)", &fields).unwrap(),
        FormulaValue::Number(4.0)
    );
    assert_eq!(
        eval_formula("UPPER(name)", &fields).unwrap(),
        FormulaValue::Text("ACME".to_string())
    );
    assert_eq!(
        eval_formula("CONCAT(name, \"!\")", &fields).unwrap(),
        FormulaValue::Text("Acme!".to_string())
    );
    assert_eq!(
        eval_formula("ABS(0 - revenue)", &fields).unwrap(),
        FormulaValue::Number(50.0)
    );
    assert_eq!(
        eval_formula("MIN(revenue, 10)", &fields).unwrap(),
        FormulaValue::Number(10.0)
    );
    assert_eq!(
        eval_formula("MAX(revenue, 10)", &fields).unwrap(),
        FormulaValue::Number(50.0)
    );
    assert_eq!(
        eval_formula("COALESCE(missing, revenue)", &fields).unwrap(),
        FormulaValue::Number(50.0)
    );
    assert_eq!(
        eval_formula("revenue > 10", &fields).unwrap(),
        FormulaValue::Bool(true)
    );
    // Deterministic: same inputs, same result, no external calls.
    assert_eq!(
        eval_formula("revenue * 2 + 1", &fields).unwrap(),
        FormulaValue::Number(101.0)
    );
}

// ------------------------------------------------------------ ceilings and floors

#[test]
fn ceilings_definition_text_and_floors_rows_columns_views_big_cell() {
    let rig = rig();
    let db = make_db(&rig, "Floors");
    // Definition/query text ceiling: 262,144 accepted, 262,145 refused.
    let ok_text = "q".repeat(262_144);
    rig.domain
        .create_saved_query(
            &rig.owner_ctx,
            "Big query",
            &ok_text,
            vec![QuerySource {
                object_id: db.id,
                filter: vec![],
            }],
        )
        .unwrap();
    let too_big = "q".repeat(262_145);
    assert!(rig
        .domain
        .create_saved_query(
            &rig.owner_ctx,
            "Too big",
            &too_big,
            vec![QuerySource {
                object_id: db.id,
                filter: vec![]
            }]
        )
        .is_err());
    // 15 saved Views.
    for i in 0..15 {
        rig.domain
            .create_view(
                &rig.owner_ctx,
                db.id,
                &format!("View {i}"),
                ViewKind::Table,
                ViewScope::Team,
                vec![],
                None,
                true,
                None,
                None,
                false,
            )
            .unwrap();
    }
    assert!(rig.domain.list_views(&rig.owner_ctx, db.id).unwrap().len() >= 15);
    // A single text Cell of 262,043 characters.
    let big = "x".repeat(262_043);
    let r = rig
        .domain
        .create_row(
            &rig.owner_ctx,
            db.id,
            vec![(db.name, CellValue::Text(big.clone()))],
        )
        .unwrap()
        .id;
    assert_eq!(cell(&rig, r, db.name), Some(CellValue::Text(big)));
    // 2,000 Rows.
    for i in 0..2000 {
        rig.domain
            .create_row(
                &rig.owner_ctx,
                db.id,
                vec![(db.name, CellValue::Text(format!("Row {i}")))],
            )
            .unwrap();
    }
    let count = rig
        .domain
        .evaluate_default_view(&rig.owner_ctx, db.id)
        .unwrap()
        .rows
        .len();
    assert!(count >= 2000, "rows: {count}");
}

#[test]
fn floors_41_columns_and_view_name_uniqueness_per_scope_class() {
    let rig = rig();
    let mut specs: Vec<FieldSpec> = vec![FieldSpec::new("name", "Name", FieldType::Text)];
    for i in 0..45 {
        specs.push(FieldSpec::new(
            &format!("c{i}"),
            &format!("Column {i}"),
            FieldType::Number,
        ));
    }
    let object = rig
        .domain
        .create_database(&rig.owner_ctx, "Wide41", specs)
        .unwrap();
    let user_fields = rig
        .domain
        .db_fields(object.id)
        .unwrap()
        .into_iter()
        .filter(|f| !f.system)
        .count();
    assert!(user_fields >= 41, "columns: {user_fields}");
    // Team View names unique per Database per scope class; a
    // Personal View may share a Team View's name.
    let db = make_db(&rig, "Names");
    rig.domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Same",
            ViewKind::Table,
            ViewScope::Team,
            vec![],
            None,
            true,
            None,
            None,
            false,
        )
        .unwrap();
    assert!(rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Same",
            ViewKind::Table,
            ViewScope::Team,
            vec![],
            None,
            true,
            None,
            None,
            false
        )
        .is_err());
    assert!(rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Same",
            ViewKind::Table,
            ViewScope::Personal,
            vec![],
            None,
            true,
            None,
            None,
            false
        )
        .is_ok());
}

#[test]
fn positions_descend_so_default_order_is_newest_first() {
    let rig = rig();
    let db = make_db(&rig, "Order");
    let first = row(&rig, &db, "First", "Demo", 0.0);
    let second = row(&rig, &db, "Second", "Demo", 0.0);
    let third = row(&rig, &db, "Third", "Demo", 0.0);
    let p = |id: Id| rig.domain.db_record(id).unwrap().unwrap().position;
    assert!(
        p(first) > p(second) && p(second) > p(third),
        "positions descend: {} {} {}",
        p(first),
        p(second),
        p(third)
    );
    assert_eq!((p(first), p(second), p(third)), (-1, -2, -3));
}

// ------------------------------------------------------------ database deletion

#[test]
fn database_deletion_removes_rows_columns_views_and_dependent_queries() {
    let rig = rig();
    let db = make_db(&rig, "Doomed");
    let keep = make_db(&rig, "Keeper");
    row(&rig, &db, "Acme", "Demo", 0.0);
    row(&rig, &keep, "Safe", "Demo", 0.0);
    rig.domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "V",
            ViewKind::Table,
            ViewScope::Team,
            vec![],
            None,
            true,
            None,
            None,
            false,
        )
        .unwrap();
    let solo = rig
        .domain
        .create_saved_query(
            &rig.owner_ctx,
            "Solo",
            "q",
            vec![QuerySource {
                object_id: db.id,
                filter: vec![],
            }],
        )
        .unwrap();
    rig.domain.delete_database(&rig.owner_ctx, db.id).unwrap();
    assert!(rig
        .domain
        .db_object(db.id)
        .unwrap()
        .map(|o| o.deleted)
        .unwrap_or(true));
    assert!(rig
        .domain
        .evaluate_default_view(&rig.owner_ctx, db.id)
        .is_err());
    // The dependent-only Query is deleted with its Database.
    assert!(rig.domain.saved_query(solo.id).unwrap().is_none());
    // The other Database is untouched.
    assert_eq!(
        rig.domain
            .evaluate_default_view(&rig.owner_ctx, keep.id)
            .unwrap()
            .rows
            .len(),
        1
    );
}

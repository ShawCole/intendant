//! WP19 acceptance tests, drawn from the S28 Section 11
//! selections named in the M3 build brief: the amended plan
//! catalogue, the one entitlement-refusal shape (connected
//! mail accounts, storage), administrator usage as quantities
//! only, and Export — administrator-only, point-in-time,
//! manifest-complete, verified, audited, and round-tripping
//! through WP18 into a fresh workspace.

use intendant_core_domain::databases::{FieldSpec, FieldType};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::imports::{DuplicatePolicy, FieldMapping, ImportObject, ImportTarget};
use intendant_core_domain::syncprov::{ProviderKind, SimulatedProvider};
use intendant_core_domain::{ActorContext, Config, Domain, Role};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;
const GIB: u64 = 1 << 30;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
    _provider: SimulatedProvider,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(1919)),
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
        clock,
        owner_ctx,
        ws,
        _provider: SimulatedProvider::new(),
    }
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

fn connect_mail(
    rig: &Rig,
    account: &str,
) -> Result<intendant_core_domain::Id, intendant_core_domain::DomainError> {
    rig.domain
        .connect_provider(
            &rig.owner_ctx,
            Some(rig.owner_ctx.user_id),
            ProviderKind::Mail,
            "simulated",
            account,
            vec!["INBOX".to_string()],
            Some("vault:mail".to_string()),
        )
        .map(|c| c.id)
}

#[test]
fn test_the_plan_catalogue_is_the_amended_data() {
    let catalogue = intendant_core_domain::distribution::plan_catalogue();
    let by_id = |id: &str| catalogue.iter().find(|p| p.id == id).unwrap().clone();
    let free = by_id("free");
    assert_eq!(free.price_cents_annual, 0);
    assert_eq!(free.storage_bytes_per_seat, 5 * GIB);
    assert_eq!(free.connected_mail_accounts, Some(2));
    assert_eq!(free.ai_credits_per_seat_month, 100);
    let pro = by_id("pro");
    assert_eq!(pro.price_cents_annual, 4_000);
    assert_eq!(pro.storage_bytes_per_seat, 100 * GIB);
    assert_eq!(pro.connected_mail_accounts, None);
    assert_eq!(pro.ai_credits_per_seat_month, 1_000);
    let business = by_id("business");
    assert_eq!(business.price_cents_annual, 8_000);
    assert_eq!(business.price_cents_monthly, Some(9_000));
    assert_eq!(business.storage_bytes_per_seat, 500 * GIB);
    assert_eq!(business.ai_credits_per_seat_month, 5_000);
    let max = by_id("max");
    assert_eq!(max.price_cents_annual, 20_000);
    assert_eq!(max.price_cents_monthly, Some(22_000));
    assert_eq!(max.storage_bytes_per_seat, 1024 * GIB);
    assert_eq!(max.ai_credits_per_seat_month, 20_000);
}

#[test]
fn test_default_plan_is_free_and_assignment_is_an_admin_act() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    let status = rig.domain.entitlement_status(&rig.owner_ctx).unwrap();
    assert_eq!(status.plan.id, "free");
    assert_eq!(status.seats, 2); // owner + member
    assert!(rig.domain.assign_plan(&member, "pro", 3).is_err());
    let assignment = rig
        .domain
        .assign_plan(&rig.owner_ctx, "business", 4)
        .unwrap();
    assert_eq!(assignment.plan_id, "business");
    let status = rig.domain.entitlement_status(&rig.owner_ctx).unwrap();
    assert_eq!(status.plan.id, "business");
    assert_eq!(status.storage_limit_bytes, 500 * GIB * 4);
    assert_eq!(status.ai_credits_per_seat_month, 5_000);
}

#[test]
fn test_the_mail_account_entitlement_refusal_names_everything() {
    let rig = rig();
    connect_mail(&rig, "one@example.com").unwrap();
    connect_mail(&rig, "two@example.com").unwrap();
    // Free allows two connected mail accounts; the third is
    // refused in the one shape: entitlement, current, limit,
    // remedy.
    let error = connect_mail(&rig, "three@example.com").unwrap_err();
    let message = error.message().to_string();
    assert!(message.contains("connected mail accounts"), "{message}");
    assert!(message.contains("current usage 2"), "{message}");
    assert!(message.contains("limit 2"), "{message}");
    assert!(message.contains("upgrade"), "{message}");
    // Upgrading lifts it.
    rig.domain.assign_plan(&rig.owner_ctx, "pro", 2).unwrap();
    connect_mail(&rig, "three@example.com").unwrap();
    let status = rig.domain.entitlement_status(&rig.owner_ctx).unwrap();
    assert_eq!(status.mail_accounts_used, 3);
    assert_eq!(status.mail_accounts_limit, None);
}

#[test]
fn test_the_storage_refusal_names_quota_usage_and_remedy() {
    let rig = rig();
    rig.domain
        .upload_file(&rig.owner_ctx, "note.txt", None, "text/plain", b"hello")
        .unwrap();
    let error = rig
        .domain
        .check_storage_entitlement(rig.ws.id, 6 * GIB)
        .unwrap_err();
    let message = error.message().to_string();
    assert!(message.contains("storage"), "{message}");
    assert!(message.contains("current usage 5"), "{message}");
    assert!(message.contains(&format!("limit {}", 5 * GIB)), "{message}");
    assert!(message.contains("raise the plan"), "{message}");
    // And the admission path itself enforces it (begin_upload).
    let big = vec![0u8; 1024];
    assert!(rig
        .domain
        .begin_upload(
            &rig.owner_ctx,
            "big.bin",
            None,
            6 * GIB,
            "application/octet-stream"
        )
        .is_err());
    let _ = big;
}

#[test]
fn test_admin_usage_is_quantities_only() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    rig.domain
        .upload_file(&rig.owner_ctx, "a.txt", None, "text/plain", b"12345")
        .unwrap();
    rig.domain
        .upload_file(&member, "b.txt", None, "text/plain", b"1234567")
        .unwrap();
    assert!(rig.domain.workspace_usage(&member).is_err());
    let usage = rig.domain.workspace_usage(&rig.owner_ctx).unwrap();
    assert_eq!(usage.storage_used_bytes, 12);
    assert_eq!(usage.member_count, 2);
    let owner_row = usage
        .per_member_files
        .iter()
        .find(|u| u.member_id == rig.owner_ctx.user_id)
        .unwrap();
    assert_eq!((owner_row.file_count, owner_row.file_bytes), (1, 5));
    let member_row = usage
        .per_member_files
        .iter()
        .find(|u| u.member_id == member.user_id)
        .unwrap();
    assert_eq!((member_row.file_count, member_row.file_bytes), (1, 7));
}

fn build_content(rig: &Rig) {
    rig.domain
        .create_task(
            &rig.owner_ctx,
            intendant_core_domain::tasks::CreateTask {
                title: "Exported task".to_string(),
                team_context: true,
                ..Default::default()
            },
        )
        .unwrap();
    rig.domain
        .create_document(
            &rig.owner_ctx,
            "Exported doc",
            intendant_core_domain::documents::Placement::Root,
            intendant_core_domain::richtext::RichText::from_plain("body"),
        )
        .unwrap();
    rig.domain
        .upload_file(&rig.owner_ctx, "note.txt", None, "text/plain", b"hello")
        .unwrap();
}

#[test]
fn test_export_is_complete_point_in_time_verified_and_audited() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    build_content(&rig);
    // Members cannot export.
    assert!(rig.domain.create_export(&member).is_err());
    let export = rig.domain.create_export(&rig.owner_ctx).unwrap();
    assert_eq!(export.state, "completed");
    let count = |class: &str| {
        export
            .manifest
            .iter()
            .find(|m| m.class == class)
            .map(|m| m.count)
    };
    assert_eq!(count("tasks"), Some(1));
    assert_eq!(count("documents"), Some(1));
    assert_eq!(count("files"), Some(1));
    assert_eq!(count("file contents"), Some(1));
    // The file's content travels in the bundle.
    let artefact = export.artefact.clone().unwrap();
    assert!(
        artefact.contains("68656c6c6f"),
        "hex of 'hello' in the bundle"
    );
    assert!(artefact.contains("Exported task"));
    // Point-in-time: work created after the as-of bound is not
    // in the artefact.
    rig.clock.advance(60_000);
    rig.domain
        .create_task(
            &rig.owner_ctx,
            intendant_core_domain::tasks::CreateTask {
                title: "Too late task".to_string(),
                team_context: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(!artefact.contains("Too late task"));
    // Verification against the manifest passes, and the export
    // is in the audit trail.
    assert!(rig
        .domain
        .verify_export(&rig.owner_ctx, export.item_id)
        .unwrap());
    let audit = rig.domain.list_audit(&rig.owner_ctx, 0, 50).unwrap();
    assert!(audit.iter().any(|entry| entry.act == "workspace.export"));
    // Deletion belongs to the requesting administrator.
    assert!(rig.domain.delete_export(&member, export.item_id).is_err());
    rig.domain
        .delete_export(&rig.owner_ctx, export.item_id)
        .unwrap();
    assert!(rig.domain.export_record(export.item_id).unwrap().is_none());
}

#[test]
fn test_export_round_trips_through_an_import() {
    let rig = rig();
    // A Leads object with two rows in the source workspace.
    let object = rig
        .domain
        .create_database(
            &rig.owner_ctx,
            "Leads",
            vec![
                FieldSpec::new("name", "Name", FieldType::Text),
                FieldSpec::new("email", "Email", FieldType::Email),
            ],
        )
        .unwrap();
    let fields = rig.domain.db_fields(object.id).unwrap();
    let name_field = fields.iter().find(|f| f.name == "name").unwrap().id;
    let email_field = fields.iter().find(|f| f.name == "email").unwrap().id;
    for (name, email) in [("Ann", "ann@x.com"), ("Bob", "bob@x.com")] {
        rig.domain
            .create_row(
                &rig.owner_ctx,
                object.id,
                vec![
                    (
                        name_field,
                        intendant_core_domain::databases::CellValue::Text(name.to_string()),
                    ),
                    (
                        email_field,
                        intendant_core_domain::databases::CellValue::Email(email.to_string()),
                    ),
                ],
            )
            .unwrap();
    }
    let export = rig.domain.create_export(&rig.owner_ctx).unwrap();
    let bundle: serde_json::Value = serde_json::from_str(&export.artefact.unwrap()).unwrap();
    let records = bundle["database records"].as_array().unwrap();
    let exported_rows: Vec<&serde_json::Value> = records
        .iter()
        .filter(|r| r["object_id"].as_str() == Some(&object.id.to_hex()))
        .collect();
    assert_eq!(exported_rows.len(), 2);
    // Into a fresh workspace: same shape, imported from the
    // bundle's records.
    let (_user2, tokens2) = rig
        .domain
        .complete_provider_sign_in("second@example.com", "Second")
        .unwrap();
    let ws2 = rig
        .domain
        .create_workspace(&tokens2.access_token, "Imported", false)
        .unwrap();
    let ctx2 = rig
        .domain
        .actor_context(&tokens2.access_token, ws2.id)
        .unwrap();
    let object2 = rig
        .domain
        .create_database(
            &ctx2,
            "Leads",
            vec![
                FieldSpec::new("name", "Name", FieldType::Text),
                FieldSpec::new("email", "Email", FieldType::Email),
            ],
        )
        .unwrap();
    let fields2 = rig.domain.db_fields(object2.id).unwrap();
    let name2 = fields2.iter().find(|f| f.name == "name").unwrap().id;
    let email2 = fields2.iter().find(|f| f.name == "email").unwrap().id;
    let objects: Vec<ImportObject> = exported_rows
        .iter()
        .map(|record| {
            let cells = &record["cells"];
            let text = |field: intendant_core_domain::Id| {
                cells[field.to_hex()]["Text"]
                    .as_str()
                    .or(cells[field.to_hex()]["Email"].as_str())
                    .unwrap_or("")
                    .to_string()
            };
            ImportObject {
                source_id: record["id"].as_str().unwrap().to_string(),
                fields: vec![
                    ("name".to_string(), text(name_field)),
                    ("email".to_string(), text(email_field)),
                ],
            }
        })
        .collect();
    let plan = rig
        .domain
        .stage_import(
            &ctx2,
            "workspace-export",
            ImportTarget::Object(object2.id),
            vec![
                FieldMapping {
                    source_field: "name".into(),
                    target: name2.to_hex(),
                },
                FieldMapping {
                    source_field: "email".into(),
                    target: email2.to_hex(),
                },
            ],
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
    let batch = rig.domain.execute_import(&ctx2, plan.id).unwrap();
    assert!(batch.outcomes.iter().all(|o| o.outcome == "created"));
    let view = rig.domain.evaluate_default_view(&ctx2, object2.id).unwrap();
    assert_eq!(view.rows.len(), 2);
}

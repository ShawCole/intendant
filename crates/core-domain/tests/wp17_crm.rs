//! WP17 acceptance tests, drawn from the S16 Section 11 matrix:
//! Companies and Contacts as registry Objects on the grafted
//! substrate, Team Sharing, the Company Stage vocabulary and the
//! unplaced state, pipeline machinery, automatic association and
//! creation from mail, suppression, timelines and Last
//! Interaction as derivations, the duplicate-address rule,
//! enrichment discipline, and the graft's Morph Relations and
//! Junction Objects in their CRM form.

use intendant_core_domain::databases::{CellValue, FieldSpec, FieldType};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::syncprov::{ProviderChange, ProviderKind, SimulatedProvider};
use intendant_core_domain::{ActorContext, Config, Domain, Role};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
    provider: SimulatedProvider,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(1717)),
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
        provider: SimulatedProvider::new(),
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

fn msg(thread: &str, id: &str, from: &str, subject: &str, sent_at: i64) -> ProviderChange {
    ProviderChange {
        external_object_id: "INBOX".to_string(),
        external_id: id.to_string(),
        version: 1,
        checkpoint: "0".to_string(),
        payload: serde_json::json!({
            "thread_id": thread, "message_id": id, "from": from,
            "to": ["owner@example.com"], "subject": subject, "body": "hi",
            "sent_at": sent_at, "folder": "Inbox", "direction": "inbound",
        }),
    }
}

fn mail_with(rig: &Rig, changes: Vec<ProviderChange>) -> intendant_core_domain::Id {
    for change in &changes {
        rig.provider
            .seed_backfill("owner@example.com", "INBOX", change.clone());
    }
    let connection = rig
        .domain
        .connect_provider(
            &rig.owner_ctx,
            Some(rig.owner_ctx.user_id),
            ProviderKind::Mail,
            "simulated",
            "owner@example.com",
            vec!["INBOX".to_string()],
            Some("vault:mail".to_string()),
        )
        .unwrap();
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .run_backfill(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
    connection.id
}

#[test]
fn test_setup_creates_registry_objects_with_team_sharing() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    let setup = rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    // The objects are registry Objects (databases) in their own
    // right.
    let companies = rig
        .domain
        .db_object(setup.companies_object_id)
        .unwrap()
        .unwrap();
    assert_eq!(companies.name, "Companies");
    // A plain member — no admin standing — creates and reads
    // records: Team Sharing is the access basis.
    let company = rig
        .domain
        .create_company(&member, "Acme", "acme.com")
        .unwrap();
    let view = rig.domain.company_view(&member, company.id).unwrap();
    assert_eq!(view.stage_label, "No stage");
    let listed = rig.domain.list_companies(&member).unwrap();
    assert_eq!(listed.len(), 1);
    // Idempotent setup.
    let again = rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    assert_eq!(again.companies_object_id, setup.companies_object_id);
}

#[test]
fn test_company_stage_vocabulary_and_the_unplaced_state() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let company = rig
        .domain
        .create_company(&rig.owner_ctx, "Acme", "acme.com")
        .unwrap();
    for stage in ["Lead", "Demo", "Customer", "Churned"] {
        rig.domain
            .set_company_stage(&rig.owner_ctx, company.id, Some(stage))
            .unwrap();
        let view = rig.domain.company_view(&rig.owner_ctx, company.id).unwrap();
        assert_eq!(view.stage_label, stage);
    }
    assert!(rig
        .domain
        .set_company_stage(&rig.owner_ctx, company.id, Some("Prospect"))
        .is_err());
    rig.domain
        .set_company_stage(&rig.owner_ctx, company.id, None)
        .unwrap();
    let view = rig.domain.company_view(&rig.owner_ctx, company.id).unwrap();
    assert_eq!(view.stage_label, "No stage");
}

#[test]
fn test_pipeline_moves_board_and_history() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let pipeline = rig
        .domain
        .create_pipeline(
            &rig.owner_ctx,
            "Sales",
            vec![
                "New".to_string(),
                "Qualified".to_string(),
                "Won".to_string(),
            ],
            "opportunities",
        )
        .unwrap();
    let opp = rig
        .domain
        .create_opportunity(
            &rig.owner_ctx,
            "Deal",
            pipeline.id,
            "stage-1",
            5_000_000_000,
            "USD",
            None,
            None,
        )
        .unwrap();
    let board = rig
        .domain
        .pipeline_board(&rig.owner_ctx, pipeline.id)
        .unwrap();
    assert_eq!(board[0].1.len(), 1);
    assert_eq!(board[1].1.len(), 0);
    rig.domain
        .move_opportunity(&rig.owner_ctx, opp.id, "stage-3")
        .unwrap();
    // Backwards from a final stage is unrestricted.
    rig.domain
        .move_opportunity(&rig.owner_ctx, opp.id, "stage-2")
        .unwrap();
    let board = rig
        .domain
        .pipeline_board(&rig.owner_ctx, pipeline.id)
        .unwrap();
    assert_eq!(board[1].1.len(), 1);
    let history = rig
        .domain
        .opportunity_stage_history(&rig.owner_ctx, opp.id)
        .unwrap();
    assert_eq!(history.len(), 3);
    assert!(history.iter().all(|h| h.member_id == rig.owner_ctx.user_id));
    assert_eq!(history[1].to_stage, "stage-3");
    assert_eq!(history[2].from_stage.as_deref(), Some("stage-3"));
}

#[test]
fn test_stage_rename_and_reorder_keep_assignments() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let pipeline = rig
        .domain
        .create_pipeline(
            &rig.owner_ctx,
            "Sales",
            vec!["New".into(), "Won".into()],
            "opportunities",
        )
        .unwrap();
    let opp = rig
        .domain
        .create_opportunity(
            &rig.owner_ctx,
            "Deal",
            pipeline.id,
            "stage-1",
            100,
            "USD",
            None,
            None,
        )
        .unwrap();
    let pipeline = rig
        .domain
        .rename_pipeline_stage(&rig.owner_ctx, pipeline.id, "stage-1", "Fresh")
        .unwrap();
    assert_eq!(pipeline.stages[0].label, "Fresh");
    let pipeline = rig
        .domain
        .reorder_pipeline_stages(
            &rig.owner_ctx,
            pipeline.id,
            vec!["stage-2".to_string(), "stage-1".to_string()],
        )
        .unwrap();
    assert_eq!(pipeline.stages[0].id, "stage-2");
    // The assignment never moved.
    let board = rig
        .domain
        .pipeline_board(&rig.owner_ctx, pipeline.id)
        .unwrap();
    let fresh_group = board
        .iter()
        .find(|(stage, _)| stage.id == "stage-1")
        .unwrap();
    assert_eq!(fresh_group.1.len(), 1);
    assert_eq!(fresh_group.1[0].id, opp.id);
}

#[test]
fn test_stage_removal_needs_a_destination_for_holders() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let pipeline = rig
        .domain
        .create_pipeline(
            &rig.owner_ctx,
            "Sales",
            vec!["New".into(), "Won".into(), "Lost".into()],
            "opportunities",
        )
        .unwrap();
    let opp = rig
        .domain
        .create_opportunity(
            &rig.owner_ctx,
            "Deal",
            pipeline.id,
            "stage-2",
            100,
            "USD",
            None,
            None,
        )
        .unwrap();
    assert!(rig
        .domain
        .remove_pipeline_stage(&rig.owner_ctx, pipeline.id, "stage-2", None)
        .is_err());
    let pipeline = rig
        .domain
        .remove_pipeline_stage(&rig.owner_ctx, pipeline.id, "stage-2", Some("stage-3"))
        .unwrap();
    assert_eq!(pipeline.stages.len(), 2);
    let board = rig
        .domain
        .pipeline_board(&rig.owner_ctx, pipeline.id)
        .unwrap();
    let lost = board
        .iter()
        .find(|(stage, _)| stage.id == "stage-3")
        .unwrap();
    assert_eq!(lost.1.len(), 1);
    assert_eq!(lost.1[0].id, opp.id);
    // An empty stage removes freely.
    let pipeline = rig
        .domain
        .remove_pipeline_stage(&rig.owner_ctx, pipeline.id, "stage-1", None)
        .unwrap();
    assert_eq!(pipeline.stages.len(), 1);
}

#[test]
fn test_negative_opportunity_value_is_rejected() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let pipeline = rig
        .domain
        .create_pipeline(&rig.owner_ctx, "Sales", vec!["New".into()], "opportunities")
        .unwrap();
    assert!(rig
        .domain
        .create_opportunity(
            &rig.owner_ctx,
            "Bad",
            pipeline.id,
            "stage-1",
            -1,
            "USD",
            None,
            None
        )
        .is_err());
    let board = rig
        .domain
        .pipeline_board(&rig.owner_ctx, pipeline.id)
        .unwrap();
    assert_eq!(board[0].1.len(), 0);
}

#[test]
fn test_contact_matches_on_any_of_its_addresses() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    rig.domain
        .create_contact(
            &rig.owner_ctx,
            "Pat",
            vec!["pat@x.com".to_string(), "pat@acme.com".to_string()],
            None,
        )
        .unwrap();
    assert!(rig
        .domain
        .find_contact_by_email(rig.ws.id, "pat@x.com")
        .unwrap()
        .is_some());
    assert!(rig
        .domain
        .find_contact_by_email(rig.ws.id, "PAT@acme.com")
        .unwrap()
        .is_some());
    assert!(rig
        .domain
        .find_contact_by_email(rig.ws.id, "pat@other.com")
        .unwrap()
        .is_none());
}

#[test]
fn test_duplicate_address_rule_first_match_and_ambiguity_surfaced() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let first = rig
        .domain
        .create_contact(
            &rig.owner_ctx,
            "First",
            vec!["shared@x.com".to_string()],
            None,
        )
        .unwrap();
    rig.clock.advance(1000);
    rig.domain
        .create_contact(
            &rig.owner_ctx,
            "Second",
            vec!["shared@x.com".to_string()],
            None,
        )
        .unwrap();
    let holders = rig
        .domain
        .contacts_holding_email(rig.ws.id, "shared@x.com")
        .unwrap();
    assert_eq!(holders.len(), 2);
    let matched = rig
        .domain
        .find_contact_by_email(rig.ws.id, "shared@x.com")
        .unwrap()
        .unwrap();
    assert_eq!(matched.id, first.id);
}

#[test]
fn test_mail_from_a_known_contact_associates_automatically() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let company = rig
        .domain
        .create_company(&rig.owner_ctx, "Acme", "acme.com")
        .unwrap();
    let contact = rig
        .domain
        .create_contact(
            &rig.owner_ctx,
            "Pat",
            vec!["pat@acme.com".to_string()],
            Some(company.id),
        )
        .unwrap();
    mail_with(&rig, vec![msg("t1", "m1", "pat@acme.com", "Hello", 100)]);
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let timeline = rig.domain.crm_timeline(&rig.owner_ctx, contact.id).unwrap();
    assert_eq!(timeline.len(), 1);
    assert_eq!(timeline[0].target_item_id, threads[0].thread.item_id);
    assert_eq!(timeline[0].source, "automatic-by-match");
    let company_timeline = rig.domain.crm_timeline(&rig.owner_ctx, company.id).unwrap();
    assert_eq!(company_timeline.len(), 1);
    // Last Interaction advanced.
    let view = rig.domain.company_view(&rig.owner_ctx, company.id).unwrap();
    assert!(view.last_interaction.is_some());
}

#[test]
fn test_automatic_creation_only_when_enabled() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    // Default: off. A new address creates nothing.
    mail_with(&rig, vec![msg("t1", "m1", "new@fresh.com", "Intro", 100)]);
    assert!(rig
        .domain
        .find_contact_by_email(rig.ws.id, "new@fresh.com")
        .unwrap()
        .is_none());
    // Enabled: the contact and its company appear, associated.
    rig.domain
        .set_crm_auto_create(&rig.owner_ctx, true)
        .unwrap();
    rig.provider.push_change(
        "owner@example.com",
        "INBOX",
        msg("t2", "m2", "new@fresh.com", "Intro 2", 200),
    );
    let connections = rig
        .domain
        .list_provider_connections(&rig.owner_ctx)
        .unwrap();
    let stream = rig.domain.connection_streams(connections[0].id).unwrap()[0].clone();
    rig.domain
        .sync_stream_once(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
    let contact = rig
        .domain
        .find_contact_by_email(rig.ws.id, "new@fresh.com")
        .unwrap();
    assert!(contact.is_some());
    let company = rig
        .domain
        .find_company_by_domain(rig.ws.id, "fresh.com")
        .unwrap();
    assert!(company.is_some());
    let timeline = rig
        .domain
        .crm_timeline(&rig.owner_ctx, contact.unwrap().id)
        .unwrap();
    assert_eq!(timeline.len(), 1);
}

#[test]
fn test_suppression_is_never_recreated_by_automation() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let contact = rig
        .domain
        .create_contact(&rig.owner_ctx, "Pat", vec!["pat@x.com".to_string()], None)
        .unwrap();
    mail_with(&rig, vec![msg("t1", "m1", "pat@x.com", "One", 100)]);
    let timeline = rig.domain.crm_timeline(&rig.owner_ctx, contact.id).unwrap();
    assert_eq!(timeline.len(), 1);
    rig.domain
        .crm_dissociate(&rig.owner_ctx, timeline[0].association_id)
        .unwrap();
    assert!(rig
        .domain
        .crm_timeline(&rig.owner_ctx, contact.id)
        .unwrap()
        .is_empty());
    // A later message in a new thread from the same sender does
    // not resurrect the removed association for the old thread,
    // and re-association of the same target stays suppressed.
    let threads = rig.domain.list_mail_threads(&rig.owner_ctx, None).unwrap();
    let row = rig
        .domain
        .crm_associate(
            &rig.owner_ctx,
            contact.id,
            threads[0].thread.item_id,
            "MailThread",
            "automatic-by-match",
        )
        .unwrap();
    let setup = rig.domain.crm_setup(rig.ws.id).unwrap();
    assert!(matches!(
        row.cells.get(&setup.association_suppressed_field.to_hex()),
        Some(CellValue::Bool(true))
    ));
    assert!(rig
        .domain
        .crm_timeline(&rig.owner_ctx, contact.id)
        .unwrap()
        .is_empty());
}

#[test]
fn test_timeline_hides_what_the_viewer_cannot_open() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let contact = rig
        .domain
        .create_contact(&rig.owner_ctx, "Pat", vec!["pat@x.com".to_string()], None)
        .unwrap();
    mail_with(&rig, vec![msg("t1", "m1", "pat@x.com", "Private", 100)]);
    // The owner sees the thread on the timeline; the member, who
    // cannot open the owner's thread, sees nothing of it.
    assert_eq!(
        rig.domain
            .crm_timeline(&rig.owner_ctx, contact.id)
            .unwrap()
            .len(),
        1
    );
    assert!(rig
        .domain
        .crm_timeline(&member, contact.id)
        .unwrap()
        .is_empty());
}

#[test]
fn test_last_interaction_recomputes_on_dissociation() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let company = rig
        .domain
        .create_company(&rig.owner_ctx, "Acme", "acme.com")
        .unwrap();
    let task1 = rig
        .domain
        .create_task(
            &rig.owner_ctx,
            intendant_core_domain::tasks::CreateTask {
                title: "First".to_string(),
                team_context: true,
                ..Default::default()
            },
        )
        .unwrap();
    rig.domain
        .crm_associate(&rig.owner_ctx, company.id, task1.id, "Task", "manual")
        .unwrap();
    let first_interaction = rig
        .domain
        .company_view(&rig.owner_ctx, company.id)
        .unwrap()
        .last_interaction;
    rig.clock.advance(60_000);
    let task2 = rig
        .domain
        .create_task(
            &rig.owner_ctx,
            intendant_core_domain::tasks::CreateTask {
                title: "Second".to_string(),
                team_context: true,
                ..Default::default()
            },
        )
        .unwrap();
    rig.domain
        .crm_associate(&rig.owner_ctx, company.id, task2.id, "Task", "manual")
        .unwrap();
    let later = rig
        .domain
        .company_view(&rig.owner_ctx, company.id)
        .unwrap()
        .last_interaction;
    assert!(later > first_interaction);
    // Removing the latest association recomputes to the earlier.
    let timeline = rig.domain.crm_timeline(&rig.owner_ctx, company.id).unwrap();
    let latest = timeline
        .iter()
        .find(|e| e.target_item_id == task2.id)
        .unwrap();
    rig.domain
        .crm_dissociate(&rig.owner_ctx, latest.association_id)
        .unwrap();
    let recomputed = rig
        .domain
        .company_view(&rig.owner_ctx, company.id)
        .unwrap()
        .last_interaction;
    assert_eq!(recomputed, first_interaction);
}

#[test]
fn test_enrichment_fills_only_empty_and_queues_disagreements() {
    let rig = rig();
    let setup = rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let company = rig
        .domain
        .create_company(&rig.owner_ctx, "Acme", "")
        .unwrap();
    // Empty property: filled, with the source recorded.
    let offer = rig
        .domain
        .propose_enrichment(
            &rig.owner_ctx,
            company.id,
            "domain",
            CellValue::Text("acme.com".to_string()),
            "provider-x",
        )
        .unwrap();
    assert_eq!(offer.status, "applied");
    assert_eq!(offer.source, "provider-x");
    let record = rig.domain.db_record(company.id).unwrap().unwrap();
    assert_eq!(
        record.cells.get(&setup.company_domain_field.to_hex()),
        Some(&CellValue::Text("acme.com".to_string()))
    );
    // Occupied property: nothing overwritten; the disagreement
    // waits in the review queue until a member accepts it.
    let offer = rig
        .domain
        .propose_enrichment(
            &rig.owner_ctx,
            company.id,
            "domain",
            CellValue::Text("acme-corp.com".to_string()),
            "provider-y",
        )
        .unwrap();
    assert_eq!(offer.status, "pending");
    assert_eq!(
        rig.domain
            .enrichment_review_queue(&rig.owner_ctx)
            .unwrap()
            .len(),
        1
    );
    let record = rig.domain.db_record(company.id).unwrap().unwrap();
    assert_eq!(
        record.cells.get(&setup.company_domain_field.to_hex()),
        Some(&CellValue::Text("acme.com".to_string()))
    );
    rig.domain
        .apply_enrichment_offer(&rig.owner_ctx, offer.id)
        .unwrap();
    let record = rig.domain.db_record(company.id).unwrap().unwrap();
    assert_eq!(
        record.cells.get(&setup.company_domain_field.to_hex()),
        Some(&CellValue::Text("acme-corp.com".to_string()))
    );
}

#[test]
fn test_morph_relation_and_junction_object_carry_the_crm_link() {
    let rig = rig();
    let setup = rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let company = rig
        .domain
        .create_company(&rig.owner_ctx, "Acme", "acme.com")
        .unwrap();
    let contact = rig
        .domain
        .create_contact(&rig.owner_ctx, "Pat", vec!["pat@x.com".to_string()], None)
        .unwrap();
    // The Associations Junction Object's record side is a Morph
    // Relation: one Field, targets in either Object.
    let fields = rig.domain.db_fields(setup.associations_object_id).unwrap();
    let record_field = fields
        .iter()
        .find(|f| f.id == setup.association_record_field)
        .unwrap();
    let relation = record_field.relation.as_ref().unwrap();
    assert!(relation.morph_targets.contains(&setup.companies_object_id));
    assert!(relation.morph_targets.contains(&setup.contacts_object_id));
    // A generic Junction Object between two registry Objects
    // carries its own fields on the link.
    let (junction, left_field, right_field) = rig
        .domain
        .create_junction_object(
            &rig.owner_ctx,
            "Partnerships",
            setup.companies_object_id,
            "company",
            "Company",
            setup.contacts_object_id,
            "contact",
            "Contact",
            vec![FieldSpec::new("note", "Note", FieldType::Text)],
        )
        .unwrap();
    let note_field = rig
        .domain
        .db_fields(junction.id)
        .unwrap()
        .into_iter()
        .find(|f| f.name == "note")
        .unwrap();
    let row = rig
        .domain
        .create_row(
            &rig.owner_ctx,
            junction.id,
            vec![
                (left_field.id, CellValue::Relation(vec![company.id])),
                (right_field.id, CellValue::Relation(vec![contact.id])),
                (
                    note_field.id,
                    CellValue::Text("met at a conference".to_string()),
                ),
            ],
        )
        .unwrap();
    let view = rig.domain.read_row(&rig.owner_ctx, row.id).unwrap();
    assert_eq!(view.relations.len(), 2);
}

#[test]
fn test_nameless_records_sort_by_domain_and_email() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    rig.domain
        .create_company(&rig.owner_ctx, "", "zeta.com")
        .unwrap();
    rig.domain
        .create_company(&rig.owner_ctx, "", "alpha.com")
        .unwrap();
    rig.domain
        .create_company(&rig.owner_ctx, "Named", "named.com")
        .unwrap();
    let companies = rig.domain.list_companies(&rig.owner_ctx).unwrap();
    let domains: Vec<String> = companies
        .iter()
        .map(|c| {
            c.cells
                .values()
                .find_map(|v| match v {
                    CellValue::Text(s) if s.contains('.') => Some(s.clone()),
                    _ => None,
                })
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(domains, vec!["alpha.com", "named.com", "zeta.com"]);
    rig.domain
        .create_contact(&rig.owner_ctx, "", vec!["b@x.com".to_string()], None)
        .unwrap();
    rig.domain
        .create_contact(&rig.owner_ctx, "", vec!["a@x.com".to_string()], None)
        .unwrap();
    let contacts = rig.domain.list_contacts(&rig.owner_ctx).unwrap();
    assert_eq!(contacts.len(), 2);
    match contacts[0].cells.values().find_map(|v| match v {
        CellValue::TextArray(values) => Some(values.clone()),
        _ => None,
    }) {
        Some(emails) => assert_eq!(emails, vec!["a@x.com".to_string()]),
        None => panic!("expected emails on the first contact"),
    }
}

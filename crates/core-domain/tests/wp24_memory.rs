//! WP24 acceptance tests, from the S23 pass: derivation by
//! declared extractors, live rule-3 filtering at query, read,
//! and export, corrections that persist or become Disputed
//! (never silently reverted), the Privacy Review on the
//! conversational write path, exclusions, partial refresh, and
//! the protocol arms the WP20 dispatcher left refused.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::memory::{AssertionState, CorrectionKind};
use intendant_core_domain::protocol::Scope;
use intendant_core_domain::tasks::{AssigneeKind, CreateTask};
use intendant_core_domain::{ActorContext, Config, Domain, Id, Role};
use intendant_core_store::MemStore;
use serde_json::json;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: ActorContext,
    member_ctx: ActorContext,
    #[allow(dead_code)]
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock,
        Arc::new(TestEntropy::new(2424)),
        Config::default(),
    );
    let (_u, tokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&tokens.access_token, "Team", false)
        .unwrap();
    let owner_ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
    let inv = domain
        .invite_member(&owner_ctx, "member@example.com", Role::Member)
        .unwrap();
    let (_u2, t2) = domain
        .complete_provider_sign_in("member@example.com", "Member")
        .unwrap();
    domain.accept_invitation(&t2.access_token, inv.id).unwrap();
    let member_ctx = domain.actor_context(&t2.access_token, ws.id).unwrap();
    Rig {
        domain,
        owner_ctx,
        member_ctx,
        ws,
    }
}

fn task(rig: &Rig, title: &str, assignee: Id, team: bool) -> intendant_core_domain::tasks::Task {
    rig.domain
        .create_task(
            &rig.owner_ctx,
            CreateTask {
                title: title.to_string(),
                assignees: vec![(assignee, AssigneeKind::Member)],
                team_context: team,
                team_shared: Some(team),
                ..Default::default()
            },
        )
        .unwrap()
}

fn statements(answer: &intendant_core_domain::memory::MemoryAnswer) -> Vec<&str> {
    answer
        .assertions
        .iter()
        .map(|a| a.statement.as_str())
        .collect()
}

#[test]
fn derivation_produces_cited_assertions_from_structured_facts() {
    let rig = rig();
    let alpha = task(&rig, "Alpha", rig.member_ctx.user_id, true);
    let doc = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            "Roadmap",
            intendant_core_domain::documents::Placement::Root,
            intendant_core_domain::richtext::RichText::from_plain("plan"),
        )
        .unwrap();
    let record = rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    assert_eq!(record.state, "Completed");
    assert!(record.added >= 2, "added {}", record.added);
    let answer = rig.domain.memory_query(&rig.owner_ctx, "assigned").unwrap();
    assert!(answer.answerable);
    let found = answer
        .assertions
        .iter()
        .find(|a| a.statement.contains("Alpha"))
        .expect("the assignment assertion");
    assert_eq!(found.citations, vec![alpha.id]);
    let answer = rig.domain.memory_query(&rig.owner_ctx, "authored").unwrap();
    let found = answer
        .assertions
        .iter()
        .find(|a| a.statement.contains("Roadmap"))
        .expect("the authorship assertion");
    assert_eq!(found.citations, vec![doc.id]);
    assert!(answer.refreshed_at.is_some());
}

#[test]
fn rule3_hides_assertions_whose_sources_the_asker_cannot_open() {
    let rig = rig();
    task(&rig, "Alpha", rig.member_ctx.user_id, true);
    task(&rig, "SecretBeta", rig.owner_ctx.user_id, false);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    // The member sees Alpha's assertion and nothing of Beta's:
    // no statement, no count, no topic trace.
    let answer = rig
        .domain
        .memory_query(&rig.member_ctx, "assigned")
        .unwrap();
    assert!(statements(&answer).iter().any(|s| s.contains("Alpha")));
    assert!(statements(&answer)
        .iter()
        .all(|s| !s.contains("SecretBeta")));
    let docs = rig.domain.list_memory_documents(&rig.member_ctx).unwrap();
    let visible: Vec<&str> = docs
        .iter()
        .flat_map(|d| d.assertions.iter().map(|a| a.statement.as_str()))
        .collect();
    assert!(visible.iter().all(|s| !s.contains("SecretBeta")));
    // A question only Beta could answer takes the no-answer
    // form, indistinguishable from nothing existing.
    let answer = rig
        .domain
        .memory_query(&rig.member_ctx, "SecretBeta")
        .unwrap();
    assert!(!answer.answerable);
    assert!(answer.assertions.is_empty());
}

#[test]
fn revocation_takes_effect_immediately_without_a_refresh() {
    let rig = rig();
    let beta = task(&rig, "SecretBeta", rig.owner_ctx.user_id, false);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    let answer = rig
        .domain
        .memory_query(&rig.member_ctx, "SecretBeta")
        .unwrap();
    assert!(!answer.answerable);
    // Grant: visible at once, no Refresh in between.
    let grant = rig
        .domain
        .grant_access(
            &rig.owner_ctx,
            beta.id,
            rig.member_ctx.user_id,
            intendant_core_domain::AccessLevel::Viewer,
        )
        .unwrap();
    let answer = rig
        .domain
        .memory_query(&rig.member_ctx, "SecretBeta")
        .unwrap();
    assert!(answer.answerable);
    // Revoke: gone at once.
    rig.domain.revoke_grant(&rig.owner_ctx, grant.id).unwrap();
    let answer = rig
        .domain
        .memory_query(&rig.member_ctx, "SecretBeta")
        .unwrap();
    assert!(!answer.answerable);
}

#[test]
fn source_deletion_makes_assertions_unusable_then_removed() {
    let rig = rig();
    let alpha = task(&rig, "Alpha", rig.member_ctx.user_id, true);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    rig.domain.delete_task(&rig.owner_ctx, alpha.id).unwrap();
    // Unusable from the moment the deletion is known — before
    // any Refresh runs.
    let answer = rig.domain.memory_query(&rig.member_ctx, "Alpha").unwrap();
    assert!(!answer.answerable);
    // Removed at the next Refresh at the latest.
    let record = rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    assert!(record.removed >= 1, "removed {}", record.removed);
}

#[test]
fn a_correction_stands_across_a_refresh_over_unchanged_sources() {
    let rig = rig();
    task(&rig, "Alpha", rig.member_ctx.user_id, true);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    let docs = rig.domain.list_memory_documents(&rig.owner_ctx).unwrap();
    let assertion = docs
        .iter()
        .flat_map(|d| d.assertions.iter())
        .find(|a| a.statement.contains("Alpha"))
        .unwrap()
        .clone();
    rig.domain
        .correct_assertion(
            &rig.owner_ctx,
            assertion.id,
            CorrectionKind::Edit,
            Some("Member leads the Alpha delivery"),
            "the assignment is a lead role, not a plain assignment",
        )
        .unwrap();
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    let answer = rig.domain.memory_query(&rig.member_ctx, "Alpha").unwrap();
    let found = answer
        .assertions
        .iter()
        .find(|a| a.statement.contains("Alpha"))
        .expect("the corrected assertion still serves");
    assert_eq!(found.statement, "Member leads the Alpha delivery");
    assert_eq!(found.state, AssertionState::Corrected);
}

#[test]
fn a_correction_over_a_genuinely_changed_source_becomes_disputed() {
    let rig = rig();
    let alpha = task(&rig, "Alpha", rig.member_ctx.user_id, true);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    let docs = rig.domain.list_memory_documents(&rig.owner_ctx).unwrap();
    let assertion = docs
        .iter()
        .flat_map(|d| d.assertions.iter())
        .find(|a| a.statement.contains("Alpha"))
        .unwrap()
        .clone();
    rig.domain
        .correct_assertion(
            &rig.owner_ctx,
            assertion.id,
            CorrectionKind::Edit,
            Some("Member leads the Alpha delivery"),
            "lead role",
        )
        .unwrap();
    // The source genuinely changes: the task is renamed, so
    // derivation now produces a different statement.
    rig.domain
        .rename_task(&rig.owner_ctx, alpha.id, "Alpha Renamed")
        .unwrap();
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    let answer = rig.domain.memory_query(&rig.member_ctx, "Alpha").unwrap();
    let found = answer
        .assertions
        .iter()
        .find(|a| a.statement.contains("Member leads"))
        .expect("the corrected text is never silently reverted");
    assert_eq!(found.state, AssertionState::Disputed);
}

#[test]
fn conflicting_visible_assertions_are_both_presented() {
    let rig = rig();
    let alpha = task(&rig, "Alpha", rig.member_ctx.user_id, true);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    // A Member-authored Assertion that disagrees with the
    // derived one, citing the same Source.
    rig.domain
        .memory_assert(
            &rig.member_ctx,
            "Member is assigned to 'Beta' as well",
            &[alpha.id],
            Some("Tasks"),
        )
        .unwrap();
    let answer = rig
        .domain
        .memory_query(&rig.member_ctx, "assigned")
        .unwrap();
    let texts = statements(&answer);
    assert!(texts.iter().any(|s| s.contains("Alpha")));
    assert!(texts.iter().any(|s| s.contains("Beta")));
}

#[test]
fn sourceless_member_assertion_warns_and_is_visible_to_all_browsers() {
    let rig = rig();
    let outcome = rig
        .domain
        .memory_assert(&rig.owner_ctx, "The launch is on Friday", &[], None)
        .unwrap();
    assert!(outcome.warning.is_some());
    let docs = rig.domain.list_memory_documents(&rig.member_ctx).unwrap();
    assert!(docs
        .iter()
        .flat_map(|d| d.assertions.iter())
        .any(|a| a.statement.contains("Friday")));
    // An assertion WITH a source carries no such warning.
    let alpha = task(&rig, "Alpha", rig.member_ctx.user_id, true);
    let outcome = rig
        .domain
        .memory_assert(&rig.owner_ctx, "Alpha matters", &[alpha.id], None)
        .unwrap();
    assert!(outcome.warning.is_none());
}

#[test]
fn privacy_review_refuses_and_records_both_verdicts() {
    let rig = rig();
    let beta = task(&rig, "SecretBeta", rig.owner_ctx.user_id, false);
    // Credential-shaped content: refused.
    let err = rig
        .domain
        .memory_assert(
            &rig.owner_ctx,
            "the vault password: hunter2 opens it",
            &[],
            None,
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    assert!(
        err.message().contains("privacy review"),
        "{}",
        err.message()
    );
    // A source the author cannot open: refused.
    let err = rig
        .domain
        .memory_assert(&rig.member_ctx, "Beta is planned", &[beta.id], None)
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    // A clean write passes.
    rig.domain
        .memory_assert(&rig.owner_ctx, "All hands on Thursday", &[], None)
        .unwrap();
    // Both verdicts are on the record.
    let reviews = rig.domain.list_privacy_reviews(&rig.owner_ctx).unwrap();
    assert!(reviews.iter().any(|r| r.verdict == "refused"));
    assert!(reviews.iter().any(|r| r.verdict == "pass"));
    // The log itself is administrators-only.
    let err = rig
        .domain
        .list_privacy_reviews(&rig.member_ctx)
        .unwrap_err();
    assert_eq!(err.class(), "unauthorised");
}

#[test]
fn correction_of_an_invisible_assertion_is_not_found() {
    let rig = rig();
    task(&rig, "SecretBeta", rig.owner_ctx.user_id, false);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    let docs = rig.domain.list_memory_documents(&rig.owner_ctx).unwrap();
    let assertion = docs
        .iter()
        .flat_map(|d| d.assertions.iter())
        .find(|a| a.statement.contains("SecretBeta"))
        .unwrap()
        .clone();
    let err = rig
        .domain
        .correct_assertion(
            &rig.member_ctx,
            assertion.id,
            CorrectionKind::MarkWrong,
            None,
            "I should not be able to do this",
        )
        .unwrap_err();
    assert_eq!(err.class(), "not_found");
}

#[test]
fn exclusion_withdraws_immediately_and_stops_derivation() {
    let rig = rig();
    let alpha = task(&rig, "Alpha", rig.member_ctx.user_id, true);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    rig.domain
        .set_memory_exclusion(&rig.owner_ctx, alpha.id, true)
        .unwrap();
    // Withdrawn from the live filter at once.
    let answer = rig.domain.memory_query(&rig.member_ctx, "Alpha").unwrap();
    assert!(!answer.answerable);
    // And Refresh derives nothing new from it.
    let record = rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    assert!(record.removed >= 1);
    // A non-owner Member cannot exclude someone else's Item.
    let err = rig
        .domain
        .set_memory_exclusion(&rig.member_ctx, alpha.id, true)
        .unwrap_err();
    assert_eq!(err.class(), "unauthorised");
    // Un-exclude: derivation resumes.
    rig.domain
        .set_memory_exclusion(&rig.owner_ctx, alpha.id, false)
        .unwrap();
    let record = rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    assert!(record.added >= 1);
    let answer = rig.domain.memory_query(&rig.member_ctx, "Alpha").unwrap();
    assert!(answer.answerable);
}

#[test]
fn partial_refresh_names_the_down_class_and_leaves_its_assertions() {
    let rig = rig();
    task(&rig, "Alpha", rig.member_ctx.user_id, true);
    rig.domain
        .create_document(
            &rig.owner_ctx,
            "Roadmap",
            intendant_core_domain::documents::Placement::Root,
            intendant_core_domain::richtext::RichText::from_plain("plan"),
        )
        .unwrap();
    let record = rig
        .domain
        .run_refresh_reporting(&rig.owner_ctx, &["documents"])
        .unwrap();
    assert_eq!(record.state, "CompletedPartially");
    assert_eq!(record.failed_classes, vec!["documents".to_string()]);
    let answer = rig.domain.memory_query(&rig.owner_ctx, "assigned").unwrap();
    assert!(answer.answerable);
    let answer = rig.domain.memory_query(&rig.owner_ctx, "authored").unwrap();
    assert!(!answer.answerable);
}

#[test]
fn export_is_filtered_by_the_exporter_and_pause_blocks_refresh() {
    let rig = rig();
    task(&rig, "Alpha", rig.member_ctx.user_id, true);
    task(&rig, "SecretBeta", rig.owner_ctx.user_id, false);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    let member_export = rig.domain.export_memory(&rig.member_ctx).unwrap();
    assert!(member_export.contains("Alpha"));
    assert!(!member_export.contains("SecretBeta"));
    let owner_export = rig.domain.export_memory(&rig.owner_ctx).unwrap();
    assert!(owner_export.contains("SecretBeta"));
    // Pause is an administrator act; a paused build refuses.
    let err = rig
        .domain
        .set_memory_paused(&rig.member_ctx, true)
        .unwrap_err();
    assert_eq!(err.class(), "unauthorised");
    rig.domain.set_memory_paused(&rig.owner_ctx, true).unwrap();
    let err = rig.domain.run_refresh(&rig.owner_ctx).unwrap_err();
    assert_eq!(err.class(), "validation");
    rig.domain.set_memory_paused(&rig.owner_ctx, false).unwrap();
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
}

#[test]
fn protocol_memory_arms_answer_and_write_under_rule3() {
    let rig = rig();
    let alpha = task(&rig, "Alpha", rig.member_ctx.user_id, true);
    task(&rig, "SecretBeta", rig.owner_ctx.user_id, false);
    rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    // A credential held by the member: the asker is the holder.
    let issued = rig
        .domain
        .issue_credential(
            &rig.owner_ctx,
            rig.member_ctx.user_id,
            false,
            "member key",
            Scope::read_and_write(),
            None,
        )
        .unwrap();
    let answer = rig
        .domain
        .dispatch(
            &issued.secret,
            "memory.query",
            &json!({ "text": "assigned" }),
        )
        .unwrap();
    let texts: Vec<&str> = answer["assertions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["statement"].as_str().unwrap())
        .collect();
    assert!(texts.iter().any(|s| s.contains("Alpha")));
    assert!(texts.iter().all(|s| !s.contains("SecretBeta")));
    let written = rig
        .domain
        .dispatch(
            &issued.secret,
            "memory.assert",
            &json!({
                "statement": "Alpha review is Thursday",
                "source_ids": [alpha.id.to_hex()],
            }),
        )
        .unwrap();
    assert!(written["assertion_id"].is_string());
    // A credential with no Memory scope is refused by scope.
    let narrow = rig
        .domain
        .issue_credential(
            &rig.owner_ctx,
            rig.member_ctx.user_id,
            false,
            "narrow",
            Scope::custom(&[("Tasks", intendant_core_domain::protocol::ScopeLevel::Write)])
                .unwrap(),
            None,
        )
        .unwrap();
    let err = rig
        .domain
        .dispatch(&narrow.secret, "memory.query", &json!({ "text": "x" }))
        .unwrap_err();
    assert_eq!(err.class(), "scope_refused");
}

#[test]
fn empty_memory_answers_in_the_no_answer_form() {
    let rig = rig();
    let answer = rig.domain.memory_query(&rig.owner_ctx, "anything").unwrap();
    assert!(!answer.answerable);
    assert!(answer.assertions.is_empty());
    let record = rig.domain.run_refresh(&rig.owner_ctx).unwrap();
    assert_eq!(record.added, 0);
}

//! WP6 acceptance tests, drawn from the S04 Section 11 matrix.

use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::{Config, Domain, Role, SearchQuery, SearchScope, SearchSort};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: intendant_core_domain::ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(53)),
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
        clock,
        owner_ctx,
        ws,
    }
}

fn add_member(
    rig: &Rig,
    email: &str,
    name: &str,
) -> (
    intendant_core_domain::UserAccount,
    intendant_core_domain::ActorContext,
) {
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

fn search(rig: &Rig, ctx: &intendant_core_domain::ActorContext, text: &str) -> Vec<String> {
    rig.domain
        .search(
            ctx,
            &SearchQuery {
                text: text.to_string(),
                ..Default::default()
            },
        )
        .unwrap()
        .results
        .iter()
        .map(|r| r.item.title.clone())
        .collect()
}

#[test]
fn test1_24_title_match_ranks_before_body_match() {
    let rig = rig();
    // A document whose extracted text (body class) contains the word,
    // and a task whose title contains it.
    rig.domain
        .upload_file(
            &rig.owner_ctx,
            "fieldnotes.txt",
            None,
            "text/plain",
            b"the quixotic survey results",
        )
        .unwrap();
    rig.domain
        .create_item(&rig.owner_ctx, "Task", "Quixotic plans")
        .unwrap();
    let results = search(&rig, &rig.owner_ctx, "quixotic");
    assert_eq!(results, ["Quixotic plans", "fieldnotes.txt"]);
}

#[test]
fn test2_file_findable_by_extracted_text_with_snippet() {
    let rig = rig();
    rig.domain
        .upload_file(
            &rig.owner_ctx,
            "contract.txt",
            None,
            "text/plain",
            b"clause nine covers indemnification fully",
        )
        .unwrap();
    let response = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "indemnification".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(response.results.len(), 1);
    let snippet = response.results[0].snippet.clone().unwrap();
    assert!(snippet.contains("indemnification"));
    assert_eq!(response.results[0].matched_field, "extracted");
}

#[test]
fn test3_structured_status_and_tag_together() {
    let rig = rig();
    let task = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Tagged task")
        .unwrap();
    let other = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Other task")
        .unwrap();
    let tag = rig.domain.create_tag(&rig.owner_ctx, "Urgent").unwrap();
    rig.domain
        .assign_tag(&rig.owner_ctx, task.id, tag.id)
        .unwrap();
    rig.domain
        .assign_tag(&rig.owner_ctx, other.id, tag.id)
        .unwrap();
    // Complete only the first task.
    let def = rig
        .domain
        .read_property_values(&rig.owner_ctx, task.id)
        .unwrap()
        .into_iter()
        .find(|v| v.definition.name == "Status")
        .unwrap()
        .definition;
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(intendant_core_domain::Value::Choice(vec![
                "completed".to_string()
            ])),
        )
        .unwrap();
    // Both conditions together select exactly the first task.
    assert_eq!(
        search(&rig, &rig.owner_ctx, "tag:urgent status:completed"),
        ["Tagged task"]
    );
    // The tag alone selects both.
    assert_eq!(search(&rig, &rig.owner_ctx, "tag:urgent").len(), 2);
    // Multi-word options are addressable in slug form: the other
    // task still reads Not Started by default.
    assert_eq!(
        search(&rig, &rig.owner_ctx, "status:not-started"),
        ["Other task"]
    );
}

#[test]
fn test4_5_date_clauses() {
    let rig = rig();
    let task = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Dated task")
        .unwrap();
    let def = rig
        .domain
        .read_property_values(&rig.owner_ctx, task.id)
        .unwrap()
        .into_iter()
        .find(|v| v.definition.name == "Due Date")
        .unwrap()
        .definition;
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(intendant_core_domain::Value::Date("2023-11-20".to_string())),
        )
        .unwrap();
    assert_eq!(
        search(&rig, &rig.owner_ctx, "due:2023-11-20"),
        ["Dated task"]
    );
    assert_eq!(search(&rig, &rig.owner_ctx, "due:>2023-11-21").len(), 0);
    assert_eq!(
        search(&rig, &rig.owner_ctx, "due:<2023-11-21"),
        ["Dated task"]
    );
    // Created on 2023-11-14 (T0).
    assert_eq!(
        search(&rig, &rig.owner_ctx, "created:2023-11-14"),
        ["Dated task"]
    );
    assert_eq!(search(&rig, &rig.owner_ctx, "created:2023-11-15").len(), 0);
}

#[test]
fn test15_search_never_reveals_what_the_searcher_cannot_open() {
    let rig = rig();
    let (_m, mctx) = add_member(&rig, "m@example.com", "Member");
    rig.domain
        .create_item(&rig.owner_ctx, "Document", "Zebra secret plans")
        .unwrap();
    // No result, and no facet count betrays it.
    let response = rig
        .domain
        .search(
            &mctx,
            &SearchQuery {
                text: "zebra".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(response.results.len(), 0);
    for facet in &response.facets {
        assert!(facet.values.iter().all(|(_, count)| *count == 0));
    }
    // The owner finds it.
    assert_eq!(
        search(&rig, &rig.owner_ctx, "zebra"),
        ["Zebra secret plans"]
    );
}

#[test]
fn test17_18_whole_query_validation() {
    let rig = rig();
    // Unknown type value: the whole query is rejected.
    let err = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "type:bogus hello".to_string(),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    // Unparseable date: rejected, not treated as no condition.
    let err = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "due:next-friday".to_string(),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    // Unknown status value: rejected.
    assert!(rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "status:bogus".to_string(),
                ..Default::default()
            },
        )
        .is_err());
}

#[test]
fn test11_contradiction_returns_empty_with_explanation() {
    let rig = rig();
    rig.domain
        .create_item(&rig.owner_ctx, "Task", "Anything")
        .unwrap();
    let response = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "type:task -type:task".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(response.results.len(), 0);
    assert!(response.explanation.is_some());
}

#[test]
fn test12_empty_query_returns_the_recent_list() {
    let rig = rig();
    let a = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "First")
        .unwrap();
    let b = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Second")
        .unwrap();
    rig.domain.record_open(&rig.owner_ctx, a.id).unwrap();
    rig.clock.advance(1000);
    rig.domain.record_open(&rig.owner_ctx, b.id).unwrap();
    let results = search(&rig, &rig.owner_ctx, "");
    assert_eq!(results, ["Second", "First"]);
}

#[test]
fn test9_case_and_accent_insensitive_matching() {
    let rig = rig();
    rig.domain
        .create_item(&rig.owner_ctx, "Document", "Café reopening plan")
        .unwrap();
    assert_eq!(
        search(&rig, &rig.owner_ctx, "CAFE"),
        ["Café reopening plan"]
    );
    assert_eq!(
        search(&rig, &rig.owner_ctx, "cafe"),
        ["Café reopening plan"]
    );
}

#[test]
fn prefix_matching_is_start_of_word_only() {
    let rig = rig();
    rig.domain
        .create_item(&rig.owner_ctx, "Document", "Relocation guide")
        .unwrap();
    // Start-of-word prefix matches.
    assert_eq!(search(&rig, &rig.owner_ctx, "reloc"), ["Relocation guide"]);
    // A mid-word fragment does not.
    assert_eq!(search(&rig, &rig.owner_ctx, "location").len(), 0);
    // No stemming: a different word form does not match.
    assert_eq!(search(&rig, &rig.owner_ctx, "relocating").len(), 0);
}

#[test]
fn quoted_phrase_matches_contiguously() {
    let rig = rig();
    rig.domain
        .upload_file(
            &rig.owner_ctx,
            "memo.txt",
            None,
            "text/plain",
            b"the quick brown fox jumps",
        )
        .unwrap();
    rig.domain
        .upload_file(
            &rig.owner_ctx,
            "memo2.txt",
            None,
            "text/plain",
            b"the quick red herring and brown bread",
        )
        .unwrap();
    let results = search(&rig, &rig.owner_ctx, "\"quick brown\"");
    assert_eq!(results, ["memo.txt"]);
}

#[test]
fn clause_cap_is_fifty_distinct_terms() {
    let rig = rig();
    let fifty: Vec<String> = (0..50).map(|i| format!("term{i}")).collect();
    let ok = rig.domain.search(
        &rig.owner_ctx,
        &SearchQuery {
            text: fifty.join(" "),
            ..Default::default()
        },
    );
    assert!(ok.is_ok());
    let fifty_one: Vec<String> = (0..51).map(|i| format!("term{i}")).collect();
    let err = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: fifty_one.join(" "),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    assert!(err.message().contains("50"));
}

#[test]
fn people_operators_resolve_and_cap_at_five_names() {
    let rig = rig();
    let (member, _mctx) = add_member(&rig, "ada@example.com", "Ada Lovelace");
    let task = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Assigned work")
        .unwrap();
    let def = rig
        .domain
        .read_property_values(&rig.owner_ctx, task.id)
        .unwrap()
        .into_iter()
        .find(|v| v.definition.name == "Assignees")
        .unwrap()
        .definition;
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            task.id,
            def.id,
            Some(intendant_core_domain::Value::Person(vec![member.id])),
        )
        .unwrap();
    // By email (names with spaces are not single tokens).
    assert_eq!(
        search(&rig, &rig.owner_ctx, "assignee:ada@example.com"),
        ["Assigned work"]
    );
    // Six distinct people names exceed the cap of five.
    let query = "assignee:a@x.io assignee:b@x.io assignee:c@x.io assignee:d@x.io assignee:e@x.io assignee:f@x.io";
    let err = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: query.to_string(),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
}

#[test]
fn test13_27_folder_scoped_search() {
    let rig = rig();
    let folder = rig
        .domain
        .create_folder(&rig.owner_ctx, "Box", None)
        .unwrap();
    rig.domain
        .upload_file(
            &rig.owner_ctx,
            "inside.txt",
            Some(folder.id),
            "text/plain",
            b"needle",
        )
        .unwrap();
    rig.domain
        .upload_file(&rig.owner_ctx, "outside.txt", None, "text/plain", b"needle")
        .unwrap();
    let response = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "needle".to_string(),
                scope: SearchScope::Folder(folder.id),
                ..Default::default()
            },
        )
        .unwrap();
    let titles: Vec<&str> = response
        .results
        .iter()
        .map(|r| r.item.title.as_str())
        .collect();
    assert_eq!(titles, ["inside.txt"]);
    // An unknown folder scope is an error, not a silent widening.
    assert!(rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "needle".to_string(),
                scope: SearchScope::Folder(intendant_core_domain::Id::from_counter(9)),
                ..Default::default()
            },
        )
        .is_err());
}

#[test]
fn test26_one_hop_expansion_labels_related_results() {
    let rig = rig();
    // The match lives in the file's extracted text; the linked
    // task shares none of the matching fields (its only connection
    // is the link itself).
    let file = rig
        .domain
        .upload_file(
            &rig.owner_ctx,
            "notes.txt",
            None,
            "text/plain",
            b"launch window confirmed for tuesday",
        )
        .unwrap();
    let task = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Book venue")
        .unwrap();
    rig.domain
        .create_structural_link(
            &rig.owner_ctx,
            intendant_core_domain::LinkKind::Relation,
            intendant_core_domain::Endpoint::Item(file.item_id),
            intendant_core_domain::Endpoint::Item(task.id),
        )
        .unwrap();
    let plain = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "launch".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(plain.results.len(), 1);
    let expanded = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "launch".to_string(),
                include_related: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(expanded.results.len(), 2);
    assert!(!expanded.results[0].related);
    assert!(expanded.results[1].related);
    assert_eq!(expanded.results[1].item.title, "Book venue");
}

#[test]
fn test14_sort_by_modified_is_deterministic() {
    let rig = rig();
    let a = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Beta item")
        .unwrap();
    let _b = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Alpha item")
        .unwrap();
    // Both share the creation instant; label breaks the tie.
    let response = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "type:task".to_string(),
                sort: SearchSort::ModifiedDesc,
                ..Default::default()
            },
        )
        .unwrap();
    let titles: Vec<&str> = response
        .results
        .iter()
        .map(|r| r.item.title.as_str())
        .collect();
    assert_eq!(titles, ["Alpha item", "Beta item"]);
    let _ = a;
}

#[test]
fn test6_20_command_menu_filters_by_standing() {
    let rig = rig();
    let (_m, mctx) = add_member(&rig, "m@example.com", "Member");
    let owner_menu = rig.domain.command_menu(&rig.owner_ctx, "").unwrap();
    assert!(owner_menu.commands.iter().any(|c| c.id == "administration"));
    let member_menu = rig.domain.command_menu(&mctx, "").unwrap();
    assert!(!member_menu
        .commands
        .iter()
        .any(|c| c.id == "administration"));
    assert!(member_menu.commands.iter().any(|c| c.id == "create-task"));
    // Execution re-checks standing.
    assert!(rig.domain.execute_command(&mctx, "administration").is_err());
    let outcome = rig.domain.execute_command(&mctx, "create-task").unwrap();
    assert!(matches!(
        outcome,
        intendant_core_domain::CommandOutcome::CreatedItem(_)
    ));
    // Filtering by typed text.
    let filtered = rig.domain.command_menu(&rig.owner_ctx, "doc").unwrap();
    assert!(filtered
        .commands
        .iter()
        .all(|c| c.label.to_lowercase().contains("doc")));
}

#[test]
fn pagination_walks_the_full_result_set() {
    let rig = rig();
    for i in 0..5 {
        rig.domain
            .create_item(&rig.owner_ctx, "Task", &format!("Paged {i}"))
            .unwrap();
    }
    let page1 = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "paged".to_string(),
                page_size: Some(2),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(page1.results.len(), 2);
    let token = page1.next_page_token.clone().unwrap();
    let page2 = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "paged".to_string(),
                page_size: Some(2),
                page_token: Some(token),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(page2.results.len(), 2);
    let page3 = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "paged".to_string(),
                page_size: Some(2),
                page_token: page2.next_page_token.clone(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(page3.results.len(), 1);
    assert!(page3.next_page_token.is_none());
}

#[test]
fn exclusion_form_removes_matches() {
    let rig = rig();
    rig.domain
        .create_item(&rig.owner_ctx, "Task", "Red apple")
        .unwrap();
    rig.domain
        .create_item(&rig.owner_ctx, "Task", "Green apple")
        .unwrap();
    assert_eq!(search(&rig, &rig.owner_ctx, "apple -red"), ["Green apple"]);
    assert_eq!(search(&rig, &rig.owner_ctx, "apple -type:task").len(), 0);
}

#[test]
fn hyphenated_query_terms_tokenise_like_document_text() {
    let rig = rig();
    rig.domain
        .create_item(&rig.owner_ctx, "Task", "Live end-to-end task")
        .unwrap();
    // The hyphenated query term contributes one term per word,
    // matching the document's own tokenisation.
    let hits = search(&rig, &rig.owner_ctx, "end-to-end");
    assert_eq!(hits, vec!["Live end-to-end task".to_string()]);
    // A hyphenated exclusion likewise excludes by its words.
    let hits = search(&rig, &rig.owner_ctx, "task -end-to-end");
    assert!(hits.is_empty());
}

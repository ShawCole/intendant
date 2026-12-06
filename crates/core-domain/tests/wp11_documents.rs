//! WP11 acceptance tests, drawn from the S13 Section 11 matrix as
//! amended (observation amendments govern where they conflict with
//! the pass), plus the M2 brief's WP11 selection.
//!
//! S13 test 3 (Embedded Views of Databases) and the S15 test 6
//! activation landed at WP13: `test3_embedded_database_view_live_at_wp13`
//! asserts live data under the reader's standing.

use intendant_core_domain::databases::{CellValue, FieldSpec, FieldType};
use intendant_core_domain::documents::{
    CommentAnchor, CrdtDoc, EditOp, EmbeddedResolution, LocalReplica, Placement, RestoreOutcome,
    SyncOutcome,
};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::inbox::InboxView;
use intendant_core_domain::richtext::{Block, ChecklistItem, EmbeddedTargetKind, Inline, RichText};
use intendant_core_domain::tasks::{GroupBy, TaskSort, TaskViewKind};
use intendant_core_domain::{
    AccessLevel, ActorContext, Config, Domain, Endpoint, Id, InboxReason, Role, SearchQuery,
    SpaceKind,
};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;
const DAY: i64 = 86_400_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(97)),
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

fn doc(rig: &Rig, name: &str, text: &str) -> intendant_core_domain::documents::DocumentRecord {
    rig.domain
        .create_document(
            &rig.owner_ctx,
            name,
            Placement::Root,
            RichText::from_plain(text),
        )
        .unwrap()
}

fn inbox_reasons(rig: &Rig, ctx: &ActorContext, target: Id) -> Vec<InboxReason> {
    rig.domain
        .list_inbox(ctx, InboxView::Default, None, 0)
        .unwrap()
        .into_iter()
        .filter(|e| e.target_item_id == target)
        .flat_map(|e| e.reasons.into_iter().filter(|r| r.live).map(|r| r.reason))
        .collect()
}

/// Deterministic shuffling (xorshift) so randomised tests are
/// reproducible without a new dependency.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % (n.max(1) as u64)) as usize
    }
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i + 1);
            items.swap(i, j);
        }
    }
}

// ------------------------------------------------------------ S13 test 1

#[test]
fn test1_two_editors_same_sentence_converge() {
    let rig = rig();
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    let (_bob, bob_ctx) = add_member(&rig, "bob@example.com", "Bob");
    let base = "the quick fox";
    let (seed_replica, seed_ops) = LocalReplica::from_text(rig.owner_ctx.user_id, base);
    let mut a = LocalReplica::new(alice_ctx.user_id);
    let mut b = LocalReplica::new(bob_ctx.user_id);
    for op in &seed_ops {
        a.apply_remote(op);
        b.apply_remote(op);
    }
    drop(seed_replica);
    // Both type in the same sentence at the same time.
    let a_ops = a.insert_text(4, "very ");
    let b_ops = b.insert_text(10, "brown ");
    // Exchange in opposite orders.
    for op in &b_ops {
        a.apply_remote(op);
    }
    for op in a_ops.iter().rev() {
        b.apply_remote(op);
    }
    assert_eq!(a.text(), b.text());
    assert!(a.text().contains("very"));
    assert!(a.text().contains("brown"));
    assert!(a.text().contains("quick"));
    assert!(a.text().contains("fox"));
}

#[test]
fn randomised_convergence_shuffled_delivery_identical_bodies() {
    // The package's convergence proof: random operation sequences
    // from several actors, delivered to each replica in a
    // differently shuffled order, converge to identical bodies.
    let actors: Vec<Id> = (1..=3).map(Id::from_counter).collect();
    let mut rng = Rng(0x5eed);
    let mut sources: Vec<LocalReplica> = actors.iter().map(|a| LocalReplica::new(*a)).collect();
    let mut all_ops: Vec<EditOp> = Vec::new();
    for step in 0..120 {
        let src = rng.below(3);
        let replica = &mut sources[src];
        let len = replica.text().chars().count();
        if len == 0 || rng.below(3) > 0 {
            let ch = (b'a' + (step % 26) as u8) as char;
            let op = replica.insert_at(rng.below(len + 1), ch);
            all_ops.push(op);
        } else if let Some(op) = replica.delete_at(rng.below(len)) {
            all_ops.push(op);
        }
        // Sources gossip a random earlier operation now and then.
        if !all_ops.is_empty() && rng.below(2) == 0 {
            let op = all_ops[rng.below(all_ops.len())].clone();
            let dst = rng.below(3);
            if dst != src {
                sources[dst].apply_remote(&op);
            }
        }
    }
    // Fresh replicas receive the full set in shuffled orders.
    let mut finals: Vec<LocalReplica> = actors.iter().map(|a| LocalReplica::new(*a)).collect();
    for (i, replica) in finals.iter_mut().enumerate() {
        let mut ops = all_ops.clone();
        let mut r = Rng(1000 + i as u64);
        r.shuffle(&mut ops);
        for op in &ops {
            replica.apply_remote(op);
        }
        assert_eq!(replica.state.pending_count(), 0, "all operations drained");
    }
    assert_eq!(finals[0].text(), finals[1].text());
    assert_eq!(finals[1].text(), finals[2].text());
    // The sources converge too once they receive everything.
    for source in sources.iter_mut() {
        let mut ops = all_ops.clone();
        rng.shuffle(&mut ops);
        for op in &ops {
            source.apply_remote(op);
        }
        assert_eq!(source.text(), finals[0].text());
    }
}

// ------------------------------------------------------------ S13 test 2

#[test]
fn test2_mentions_open_targets_and_backlinks_include_document() {
    let rig = rig();
    let task_item = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "File the report")
        .unwrap();
    let file_item = rig
        .domain
        .create_item(&rig.owner_ctx, "File", "notes.txt")
        .unwrap();
    let body = RichText {
        blocks: vec![Block::Paragraph {
            inlines: vec![
                Inline::plain("See "),
                Inline::mention_item(task_item.id, "File the report"),
                Inline::plain(" and "),
                Inline::mention_item(file_item.id, "notes.txt"),
            ],
        }],
    };
    let created = rig
        .domain
        .create_document(&rig.owner_ctx, "Brief", Placement::Root, body)
        .unwrap();
    for target in [task_item.id, file_item.id] {
        let backlinks = rig
            .domain
            .backlinks(&rig.owner_ctx, Endpoint::Item(target), 0)
            .unwrap();
        assert!(
            backlinks.iter().any(|b| b
                .source_item
                .as_ref()
                .map(|i| i.id == created.id)
                .unwrap_or(false)),
            "backlinks of {target} include the document"
        );
    }
}

// ------------------------------------------------------------ S13 test 3 (activated at WP13)

#[test]
fn test3_embedded_database_view_live_at_wp13() {
    // S13 test 3 / S15 test 6, activated at WP13 (ledger entry
    // 96): an Embedded View of a Database renders the target's
    // CURRENT data at read, under the READER's standing, with
    // live rows per read; a deleted target renders unavailable
    // and the Document opens normally.
    let rig = rig();
    let db = rig
        .domain
        .create_database(
            &rig.owner_ctx,
            "CRM",
            vec![
                FieldSpec::new("name", "Name", FieldType::Text),
                FieldSpec::new("stage", "Stage", FieldType::Select).options(&["Demo", "Closed"]),
            ],
        )
        .unwrap();
    let fields = rig.domain.db_fields(db.id).unwrap();
    let name_field = fields.iter().find(|f| f.name == "name").unwrap().id;
    let stage_field = fields.iter().find(|f| f.name == "stage").unwrap().id;
    let add_row = |label: &str| {
        rig.domain
            .create_row(
                &rig.owner_ctx,
                db.id,
                vec![
                    (name_field, CellValue::Text(label.to_string())),
                    (stage_field, CellValue::Choice("Demo".to_string())),
                ],
            )
            .unwrap()
    };
    add_row("Acme");
    let view = rig
        .domain
        .create_view(
            &rig.owner_ctx,
            db.id,
            "Pipeline",
            intendant_core_domain::databases::ViewKind::Table,
            intendant_core_domain::databases::ViewScope::Team,
            vec![],
            None,
            true,
            None,
            None,
            false,
        )
        .unwrap();
    let body = RichText {
        blocks: vec![
            Block::Paragraph {
                inlines: vec![Inline::plain("before")],
            },
            Block::EmbeddedView {
                kind: EmbeddedTargetKind::Database,
                target_id: db.id,
                label: "CRM".to_string(),
            },
            Block::EmbeddedView {
                kind: EmbeddedTargetKind::DatabaseView,
                target_id: view.id,
                label: "Pipeline".to_string(),
            },
        ],
    };
    let created = rig
        .domain
        .create_document(&rig.owner_ctx, "Dash", Placement::Root, body)
        .unwrap();
    let read = rig
        .domain
        .read_document(&rig.owner_ctx, created.id, &rig.domain)
        .unwrap();
    assert_eq!(read.embedded.len(), 2);
    assert!(
        matches!(&read.embedded[0], EmbeddedResolution::Live { summary, .. } if summary == "CRM (1 rows)"),
        "database embed is live: {:?}",
        read.embedded[0]
    );
    assert!(
        matches!(&read.embedded[1], EmbeddedResolution::Live { summary, .. } if summary == "Pipeline (1 rows)"),
        "view embed is live: {:?}",
        read.embedded[1]
    );
    // Live at read: a Row change shows with no edit to the Document.
    add_row("Beta");
    let read = rig
        .domain
        .read_document(&rig.owner_ctx, created.id, &rig.domain)
        .unwrap();
    assert!(
        matches!(&read.embedded[0], EmbeddedResolution::Live { summary, .. } if summary == "CRM (2 rows)"),
        "live rows per read: {:?}",
        read.embedded[0]
    );
    // Under the reader's standing: a Member who can open the
    // Document but not the Database sees an inaccessible
    // reference, with nothing revealed.
    let (member_user, member_ctx) = add_member(&rig, "reader@example.com", "Reader");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            member_user.id,
            AccessLevel::Viewer,
        )
        .unwrap();
    let read = rig
        .domain
        .read_document(&member_ctx, created.id, &rig.domain)
        .unwrap();
    assert!(matches!(
        read.embedded[0],
        EmbeddedResolution::Inaccessible { .. }
    ));
    assert!(matches!(
        read.embedded[1],
        EmbeddedResolution::Inaccessible { .. }
    ));
    // A deleted target renders unavailable; the Document opens.
    rig.domain.delete_database(&rig.owner_ctx, db.id).unwrap();
    let read = rig
        .domain
        .read_document(&rig.owner_ctx, created.id, &rig.domain)
        .unwrap();
    assert!(matches!(
        read.embedded[0],
        EmbeddedResolution::Unavailable { .. }
    ));
    assert!(matches!(
        read.embedded[1],
        EmbeddedResolution::Unavailable { .. }
    ));
}

#[test]
fn embedded_saved_view_and_item_render_current_data_at_read() {
    let rig = rig();
    let view = rig
        .domain
        .create_saved_view(
            &rig.owner_ctx,
            "My board",
            "Tasks",
            TaskViewKind::AllTasks,
            GroupBy::None,
            TaskSort::UpdatedDesc,
            None,
            None,
            false,
        )
        .unwrap();
    let task_item = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Original title")
        .unwrap();
    let body = RichText {
        blocks: vec![
            Block::EmbeddedView {
                kind: EmbeddedTargetKind::SavedView,
                target_id: view.id,
                label: "My board".to_string(),
            },
            Block::EmbeddedView {
                kind: EmbeddedTargetKind::Item,
                target_id: task_item.id,
                label: "task".to_string(),
            },
        ],
    };
    let created = rig
        .domain
        .create_document(&rig.owner_ctx, "Hub", Placement::Root, body)
        .unwrap();
    let read = rig
        .domain
        .read_document(&rig.owner_ctx, created.id, &rig.domain)
        .unwrap();
    assert!(
        matches!(&read.embedded[0], EmbeddedResolution::Live { summary, .. } if summary == "My board")
    );
    assert!(
        matches!(&read.embedded[1], EmbeddedResolution::Live { summary, .. } if summary == "Original title")
    );
    // Current data at read: rename the target, re-read, the
    // rendering follows with no edit to the Document.
    rig.domain
        .update_item_title(&rig.owner_ctx, task_item.id, "Renamed title")
        .unwrap();
    let versions_before = rig
        .domain
        .list_versions(&rig.owner_ctx, created.id)
        .unwrap()
        .len();
    let read = rig
        .domain
        .read_document(&rig.owner_ctx, created.id, &rig.domain)
        .unwrap();
    assert!(
        matches!(&read.embedded[1], EmbeddedResolution::Live { summary, .. } if summary == "Renamed title")
    );
    assert_eq!(
        rig.domain
            .list_versions(&rig.owner_ctx, created.id)
            .unwrap()
            .len(),
        versions_before,
        "reading an embedded view creates no version"
    );
}

// ------------------------------------------------------------ S13 tests 4-5

#[test]
fn test4_restore_appends_new_head_and_retains_history() {
    let rig = rig();
    let created = doc(&rig, "Spec", "first body");
    rig.domain
        .edit_body(
            &rig.owner_ctx,
            created.id,
            RichText::from_plain("second body"),
        )
        .unwrap();
    let versions = rig
        .domain
        .list_versions(&rig.owner_ctx, created.id)
        .unwrap();
    assert_eq!(versions.len(), 1, "same editor, same day aggregates");
    let v1_snapshot = rig
        .domain
        .get_version(&rig.owner_ctx, created.id, 1)
        .unwrap();
    assert_eq!(v1_snapshot.body.plain_text(), "second body");
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Editor,
        )
        .unwrap();
    rig.domain
        .edit_body(&alice_ctx, created.id, RichText::from_plain("third body"))
        .unwrap();
    let outcome = rig
        .domain
        .restore_version(&rig.owner_ctx, created.id, 1)
        .unwrap();
    let head = match outcome {
        RestoreOutcome::Restored(v) => v,
        RestoreOutcome::AlreadyCurrent => panic!("expected a restore"),
    };
    assert_eq!(head.restored_from, Some(1));
    assert_eq!(head.primary_editor, rig.owner_ctx.user_id);
    let current = rig.domain.get_document(&rig.owner_ctx, created.id).unwrap();
    assert_eq!(
        current.body, v1_snapshot.body,
        "current body equals the restored version"
    );
    let versions = rig
        .domain
        .list_versions(&rig.owner_ctx, created.id)
        .unwrap();
    assert_eq!(
        versions.len(),
        3,
        "restore appends; later versions retained"
    );
    assert_eq!(versions[0].ordinal, 3);
    // Restoring the current version is an idempotent no-op.
    let again = rig
        .domain
        .restore_version(&rig.owner_ctx, created.id, 3)
        .unwrap();
    assert_eq!(again, RestoreOutcome::AlreadyCurrent);
}

#[test]
fn test5_fork_independent_with_provenance_link() {
    let rig = rig();
    let created = doc(&rig, "Source", "fork me");
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    let fork = rig.domain.fork_version(&alice_ctx, created.id, 1).unwrap();
    assert_eq!(fork.owner_id, alice_ctx.user_id);
    assert_eq!(fork.body.plain_text(), "fork me");
    assert_eq!(fork.forked_from, Some((created.id, 1)));
    let backlinks = rig
        .domain
        .backlinks(&alice_ctx, Endpoint::Item(created.id), 0)
        .unwrap();
    assert!(backlinks.iter().any(|b| b
        .source_item
        .as_ref()
        .map(|i| i.id == fork.id)
        .unwrap_or(false)));
    // Independence: edits on either side do not cross.
    rig.domain
        .edit_body(&alice_ctx, fork.id, RichText::from_plain("fork diverged"))
        .unwrap();
    rig.domain
        .edit_body(
            &rig.owner_ctx,
            created.id,
            RichText::from_plain("source diverged"),
        )
        .unwrap();
    assert_eq!(
        rig.domain
            .get_document(&alice_ctx, fork.id)
            .unwrap()
            .body
            .plain_text(),
        "fork diverged"
    );
    assert_eq!(
        rig.domain
            .get_document(&rig.owner_ctx, created.id)
            .unwrap()
            .body
            .plain_text(),
        "source diverged"
    );
}

// ------------------------------------------------------------ S13 test 6 + S05 test 24

#[test]
fn test6_comment_mention_notifies_member_who_can_open() {
    let rig = rig();
    let (alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    let created = doc(&rig, "Plan", "the rollout plan");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Commenter,
        )
        .unwrap();
    let comment_body = RichText {
        blocks: vec![Block::Paragraph {
            inlines: vec![
                Inline::plain("please review "),
                Inline::mention_member(alice.id, "Alice"),
            ],
        }],
    };
    rig.domain
        .add_comment(&rig.owner_ctx, created.id, comment_body, Some((0, 3)))
        .unwrap();
    let reasons = inbox_reasons(&rig, &alice_ctx, created.id);
    assert!(
        reasons.contains(&InboxReason::Mention),
        "comment mention raises a Mention Entry"
    );
}

#[test]
fn test9_and_s05_test24_body_mentions_inert_comment_mentions_generic() {
    let rig = rig();
    let (alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    let (mallory, mallory_ctx) = add_member(&rig, "mallory@example.com", "Mallory");
    let _ = mallory;
    // Body mention of a member with no access: no notification, no
    // access granted.
    let body = RichText {
        blocks: vec![Block::Paragraph {
            inlines: vec![
                Inline::plain("hi "),
                Inline::mention_member(mallory_ctx.user_id, "Mallory"),
            ],
        }],
    };
    let created = rig
        .domain
        .create_document(&rig.owner_ctx, "Secret plans", Placement::Root, body)
        .unwrap();
    rig.domain.pump_inbox_events(rig.ws.id).unwrap();
    assert!(inbox_reasons(&rig, &mallory_ctx, created.id).is_empty());
    assert!(rig.domain.get_document(&mallory_ctx, created.id).is_err());
    // Comment mention of the same non-opener: nothing about the
    // Document (title or content) is revealed to them.
    let comment_body = RichText {
        blocks: vec![Block::Paragraph {
            inlines: vec![Inline::mention_member(mallory_ctx.user_id, "Mallory")],
        }],
    };
    rig.domain
        .add_comment(&rig.owner_ctx, created.id, comment_body, Some((0, 2)))
        .unwrap();
    let entries = rig
        .domain
        .list_inbox(&mallory_ctx, InboxView::Default, None, 0)
        .unwrap();
    for entry in &entries {
        assert_ne!(
            entry.target_item_id, created.id,
            "no entry reveals the document"
        );
    }
    // And a comment mention of an opener notifies (the positive leg).
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    let comment_body = RichText {
        blocks: vec![Block::Paragraph {
            inlines: vec![Inline::mention_member(alice.id, "Alice")],
        }],
    };
    rig.domain
        .add_comment(&rig.owner_ctx, created.id, comment_body, None)
        .unwrap();
    assert!(inbox_reasons(&rig, &alice_ctx, created.id).contains(&InboxReason::Mention));
}

// ------------------------------------------------------------ S13 tests 7-8

#[test]
fn test7_offline_edits_merge_on_reconnect_without_loss() {
    let rig = rig();
    let created = doc(&rig, "Offline", "alpha beta");
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Editor,
        )
        .unwrap();
    // Owner edits online while Alice is offline.
    let (mut owner_replica, seed_ops) =
        LocalReplica::from_text(rig.owner_ctx.user_id, "alpha beta");
    let mut alice_replica = LocalReplica::new(alice_ctx.user_id);
    for op in &seed_ops {
        alice_replica.apply_remote(op);
    }
    let owner_ops = owner_replica.insert_text(0, "ONLINE ");
    let outcome = rig
        .domain
        .sync_offline_edits(&rig.owner_ctx, created.id, &owner_ops)
        .unwrap();
    assert!(matches!(outcome, SyncOutcome::Applied { .. }));
    // Alice's offline edits, made against the pre-online body.
    let alice_ops = alice_replica.insert_text(10, " OFFLINE");
    let outcome = rig
        .domain
        .sync_offline_edits(&alice_ctx, created.id, &alice_ops)
        .unwrap();
    assert!(matches!(outcome, SyncOutcome::Applied { .. }));
    let current = rig.domain.get_document(&rig.owner_ctx, created.id).unwrap();
    let text = current.body.plain_text();
    assert!(text.contains("ONLINE"), "online text kept: {text}");
    assert!(text.contains("OFFLINE"), "offline text kept: {text}");
    assert!(text.contains("alpha beta"), "base text kept: {text}");
}

#[test]
fn test8_anchor_follows_surviving_text_shrinks_then_detaches() {
    let rig = rig();
    let created = doc(&rig, "Anchors", "the sentence stays here");
    let comment = rig
        .domain
        .add_comment(
            &rig.owner_ctx,
            created.id,
            RichText::paragraph("on the sentence"),
            Some((4, 12)),
        )
        .unwrap();
    // Edit around the sentence: anchor follows.
    rig.domain
        .edit_body(
            &rig.owner_ctx,
            created.id,
            RichText::from_plain("well, the sentence stays here now"),
        )
        .unwrap();
    let comments = rig
        .domain
        .list_comments(&rig.owner_ctx, created.id, true)
        .unwrap();
    let found = comments.iter().find(|c| c.id == comment.id).unwrap();
    match &found.anchor {
        CommentAnchor::Selection { detached, len, .. } => {
            assert!(!detached);
            assert_eq!(*len, 8);
        }
        _ => panic!("expected a selection anchor"),
    }
    // Partial deletion shrinks the anchor.
    rig.domain
        .edit_body(
            &rig.owner_ctx,
            created.id,
            RichText::from_plain("well, the sent stays"),
        )
        .unwrap();
    let comments = rig
        .domain
        .list_comments(&rig.owner_ctx, created.id, true)
        .unwrap();
    let found = comments.iter().find(|c| c.id == comment.id).unwrap();
    match &found.anchor {
        CommentAnchor::Selection { detached, len, .. } => {
            assert!(!detached);
            assert!(*len < 8, "anchor shrank to {len}");
        }
        _ => panic!("expected a selection anchor"),
    }
    // Full deletion detaches; the comment survives.
    rig.domain
        .edit_body(
            &rig.owner_ctx,
            created.id,
            RichText::from_plain("unrelated"),
        )
        .unwrap();
    let comments = rig
        .domain
        .list_comments(&rig.owner_ctx, created.id, true)
        .unwrap();
    let found = comments.iter().find(|c| c.id == comment.id).unwrap();
    match &found.anchor {
        CommentAnchor::Selection { detached, .. } => assert!(detached),
        _ => panic!("expected a selection anchor"),
    }
}

// ------------------------------------------------------------ S13 tests 10-17

#[test]
fn test10_embedded_target_reader_cannot_open_renders_inaccessible() {
    let rig = rig();
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    let private_item = rig
        .domain
        .create_item(&rig.owner_ctx, "File", "payroll.xlsx")
        .unwrap();
    let body = RichText {
        blocks: vec![Block::EmbeddedView {
            kind: EmbeddedTargetKind::Item,
            target_id: private_item.id,
            label: "payroll".to_string(),
        }],
    };
    let created = rig
        .domain
        .create_document(&rig.owner_ctx, "Shared doc", Placement::Root, body)
        .unwrap();
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    let read = rig
        .domain
        .read_document(&alice_ctx, created.id, &rig.domain)
        .unwrap();
    assert!(matches!(
        read.embedded[0],
        EmbeddedResolution::Inaccessible { .. }
    ));
    // Nothing about the target leaks through the export either.
    let export = rig.domain.export_markdown(&alice_ctx, created.id).unwrap();
    assert!(!export.contains("payroll.xlsx"));
}

#[test]
fn test11_actor_edits_attributed_to_their_own_actor() {
    let rig = rig();
    let created = doc(&rig, "Attribution", "human text");
    let (_agent, agent_ctx) = add_member(&rig, "agent@example.com", "Agent");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            agent_ctx.user_id,
            AccessLevel::Editor,
        )
        .unwrap();
    rig.domain
        .edit_body(&agent_ctx, created.id, RichText::from_plain("agent text"))
        .unwrap();
    let versions = rig
        .domain
        .list_versions(&rig.owner_ctx, created.id)
        .unwrap();
    assert_eq!(versions[0].primary_editor, agent_ctx.user_id);
    rig.domain
        .edit_body(
            &rig.owner_ctx,
            created.id,
            RichText::from_plain("human again"),
        )
        .unwrap();
    let versions = rig
        .domain
        .list_versions(&rig.owner_ctx, created.id)
        .unwrap();
    assert_eq!(versions[0].primary_editor, rig.owner_ctx.user_id);
}

#[test]
fn test12_and_21_export_markdown_structure_and_durable_references() {
    let rig = rig();
    let task_item = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Ship it")
        .unwrap();
    let body = RichText {
        blocks: vec![
            Block::Heading {
                level: 1,
                inlines: vec![Inline::plain("Launch")],
            },
            Block::Paragraph {
                inlines: vec![
                    Inline::plain("Owner: "),
                    Inline::mention_item(task_item.id, "Ship it"),
                ],
            },
            Block::BulletList {
                items: vec![vec![Inline::plain("one")]],
            },
            Block::Checklist {
                items: vec![ChecklistItem {
                    checked: true,
                    inlines: vec![Inline::plain("done item")],
                }],
            },
            Block::EmbeddedView {
                kind: EmbeddedTargetKind::Item,
                target_id: task_item.id,
                label: "task".to_string(),
            },
        ],
    };
    let created = rig
        .domain
        .create_document(&rig.owner_ctx, "Export me", Placement::Root, body)
        .unwrap();
    let export = rig
        .domain
        .export_markdown(&rig.owner_ctx, created.id)
        .unwrap();
    assert!(export.contains("# Launch"));
    assert!(export.contains("- [x] done item"));
    assert!(export.contains("Ship it (ref: item:"));
    assert!(export.contains(&task_item.id.to_hex()));
    assert!(export.contains("[embedded view: Item:"));
    // Comments, properties, presence, history are not in the export.
    rig.domain
        .add_comment(
            &rig.owner_ctx,
            created.id,
            RichText::paragraph("secret comment"),
            None,
        )
        .unwrap();
    let export = rig
        .domain
        .export_markdown(&rig.owner_ctx, created.id)
        .unwrap();
    assert!(!export.contains("secret comment"));
}

#[test]
fn test13_viewer_and_commenter_body_edit_refusals() {
    let rig = rig();
    let created = doc(&rig, "Guarded", "body");
    let (_v, viewer_ctx) = add_member(&rig, "viewer@example.com", "Viewer");
    let (_c, commenter_ctx) = add_member(&rig, "commenter@example.com", "Commenter");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            viewer_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            commenter_ctx.user_id,
            AccessLevel::Commenter,
        )
        .unwrap();
    assert!(rig
        .domain
        .edit_body(&viewer_ctx, created.id, RichText::from_plain("nope"))
        .is_err());
    assert!(rig
        .domain
        .add_comment(&viewer_ctx, created.id, RichText::paragraph("nope"), None)
        .is_err());
    assert!(rig
        .domain
        .edit_body(&commenter_ctx, created.id, RichText::from_plain("nope"))
        .is_err());
    assert!(rig
        .domain
        .add_comment(
            &commenter_ctx,
            created.id,
            RichText::paragraph("allowed"),
            None
        )
        .is_ok());
    assert_eq!(
        rig.domain
            .get_document(&rig.owner_ctx, created.id)
            .unwrap()
            .body
            .plain_text(),
        "body"
    );
}

#[test]
fn test14_fork_by_non_reader_refused_as_not_found() {
    let rig = rig();
    let created = doc(&rig, "Private", "body");
    let (_mallory, mallory_ctx) = add_member(&rig, "mallory@example.com", "Mallory");
    let err = rig
        .domain
        .fork_version(&mallory_ctx, created.id, 1)
        .unwrap_err();
    assert_eq!(err.class(), "not_found");
}

#[test]
fn test15_embedded_deleted_target_unavailable_document_opens() {
    let rig = rig();
    let target = rig
        .domain
        .create_item(&rig.owner_ctx, "Task", "Doomed")
        .unwrap();
    let body = RichText {
        blocks: vec![Block::EmbeddedView {
            kind: EmbeddedTargetKind::Item,
            target_id: target.id,
            label: "doomed".to_string(),
        }],
    };
    let created = rig
        .domain
        .create_document(&rig.owner_ctx, "Survivor", Placement::Root, body)
        .unwrap();
    rig.domain.delete_item(&rig.owner_ctx, target.id).unwrap();
    let read = rig
        .domain
        .read_document(&rig.owner_ctx, created.id, &rig.domain)
        .unwrap();
    assert!(matches!(
        read.embedded[0],
        EmbeddedResolution::Unavailable { .. }
    ));
    assert_eq!(read.document.name, "Survivor");
}

#[test]
fn test16_revoked_offline_edits_not_applied_and_retained() {
    let rig = rig();
    let created = doc(&rig, "Revocation", "base text");
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    let grant = rig
        .domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Editor,
        )
        .unwrap();
    // Alice goes offline with a replica, edits, then is revoked.
    let (mut replica, seed_ops) = LocalReplica::from_text(rig.owner_ctx.user_id, "base text");
    let _ = &seed_ops;
    let alice_ops = replica.insert_text(9, " alice-was-here");
    rig.domain.revoke_grant(&rig.owner_ctx, grant.id).unwrap();
    let outcome = rig
        .domain
        .sync_offline_edits(&alice_ctx, created.id, &alice_ops)
        .unwrap();
    match outcome {
        SyncOutcome::RejectedRevoked {
            unapplied,
            retained_text,
        } => {
            assert_eq!(unapplied.len(), alice_ops.len());
            assert!(
                retained_text.contains("alice-was-here"),
                "local text retained: {retained_text}"
            );
        }
        other => panic!("expected revocation rejection, got {other:?}"),
    }
    let current = rig.domain.get_document(&rig.owner_ctx, created.id).unwrap();
    assert_eq!(current.body.plain_text(), "base text");
}

#[test]
fn test17_restore_then_concurrent_typing_lands_after_restore() {
    let rig = rig();
    let created = doc(&rig, "Restore race", "version one");
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Editor,
        )
        .unwrap();
    rig.domain
        .edit_body(&alice_ctx, created.id, RichText::from_plain("version two"))
        .unwrap();
    rig.domain
        .restore_version(&rig.owner_ctx, created.id, 1)
        .unwrap();
    // Typing that lands after the restore applies to the restored
    // body and is never silently discarded.
    let (_seed_replica, seed_ops) = LocalReplica::from_text(rig.owner_ctx.user_id, "version one");
    let mut replica = LocalReplica::new(alice_ctx.user_id);
    for op in &seed_ops {
        replica.apply_remote(op);
    }
    let ops = replica.insert_text(11, " plus");
    let outcome = rig
        .domain
        .apply_edit_ops(&alice_ctx, created.id, &ops)
        .unwrap();
    assert!(matches!(outcome, SyncOutcome::Applied { applied, .. } if applied > 0));
    let current = rig.domain.get_document(&rig.owner_ctx, created.id).unwrap();
    assert_eq!(current.body.plain_text(), "version one plus");
}

// ------------------------------------------------------------ S13 tests 18-20

#[test]
fn test18_concurrent_comments_on_overlapping_selections() {
    let rig = rig();
    let created = doc(&rig, "Overlap", "abcdefghij");
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Commenter,
        )
        .unwrap();
    rig.domain
        .add_comment(
            &rig.owner_ctx,
            created.id,
            RichText::paragraph("first"),
            Some((0, 6)),
        )
        .unwrap();
    rig.domain
        .add_comment(
            &alice_ctx,
            created.id,
            RichText::paragraph("second"),
            Some((4, 10)),
        )
        .unwrap();
    let comments = rig
        .domain
        .list_comments(&rig.owner_ctx, created.id, true)
        .unwrap();
    assert_eq!(comments.len(), 2);
}

#[test]
fn test19_two_forks_from_same_version_are_independent() {
    let rig = rig();
    let created = doc(&rig, "Fork source", "shared start");
    let fork_a = rig
        .domain
        .fork_version(&rig.owner_ctx, created.id, 1)
        .unwrap();
    let fork_b = rig
        .domain
        .fork_version(&rig.owner_ctx, created.id, 1)
        .unwrap();
    assert_ne!(fork_a.id, fork_b.id);
    assert_eq!(fork_a.forked_from, Some((created.id, 1)));
    assert_eq!(fork_b.forked_from, Some((created.id, 1)));
}

#[test]
fn test20_same_operation_delivered_twice_applies_once() {
    let rig = rig();
    let created = doc(&rig, "Idempotent", "base");
    let (mut replica, _seed) = LocalReplica::from_text(rig.owner_ctx.user_id, "base");
    let ops = replica.insert_text(4, "!");
    let first = rig
        .domain
        .apply_edit_ops(&rig.owner_ctx, created.id, &ops)
        .unwrap();
    assert!(matches!(
        first,
        SyncOutcome::Applied {
            applied: 1,
            duplicates: 0
        }
    ));
    let second = rig
        .domain
        .apply_edit_ops(&rig.owner_ctx, created.id, &ops)
        .unwrap();
    assert!(matches!(
        second,
        SyncOutcome::Applied {
            applied: 0,
            duplicates: 1
        }
    ));
    let current = rig.domain.get_document(&rig.owner_ctx, created.id).unwrap();
    assert_eq!(current.body.plain_text(), "base!");
    // Replica level: redelivery is a no-op too.
    let mut other = LocalReplica::new(Id::from_counter(42));
    let (seeded, seed_ops) = LocalReplica::from_text(rig.owner_ctx.user_id, "base");
    drop(seeded);
    for op in &seed_ops {
        other.apply_remote(op);
    }
    assert!(other.apply_remote(&ops[0]));
    assert!(!other.apply_remote(&ops[0]));
    assert_eq!(other.text(), "base!");
}

// ------------------------------------------------------------ S13 tests 22-26

#[test]
fn test22_history_separates_days_and_primary_editors() {
    let rig = rig();
    let created = doc(&rig, "History", "day one");
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Editor,
        )
        .unwrap();
    rig.domain
        .edit_body(
            &alice_ctx,
            created.id,
            RichText::from_plain("alice same day"),
        )
        .unwrap();
    rig.clock.advance(DAY + 1);
    rig.domain
        .edit_body(
            &rig.owner_ctx,
            created.id,
            RichText::from_plain("owner next day"),
        )
        .unwrap();
    let versions = rig
        .domain
        .list_versions(&rig.owner_ctx, created.id)
        .unwrap();
    assert_eq!(
        versions.len(),
        3,
        "day and editor boundaries separate versions"
    );
    assert_eq!(versions[0].body.plain_text(), "owner next day");
    // Every version renders read-only and the head equals the body.
    let v1 = rig
        .domain
        .get_version(&rig.owner_ctx, created.id, 1)
        .unwrap();
    assert_eq!(v1.body.plain_text(), "day one");
    let current = rig.domain.get_document(&rig.owner_ctx, created.id).unwrap();
    assert_eq!(versions[0].body, current.body);
}

#[test]
fn test24_checklist_conversion_bulk_tasks_document_origin() {
    let rig = rig();
    let body = RichText {
        blocks: vec![Block::Checklist {
            items: vec![
                ChecklistItem {
                    checked: false,
                    inlines: vec![Inline::plain("first task")],
                },
                ChecklistItem {
                    checked: false,
                    inlines: vec![Inline::plain("")],
                },
                ChecklistItem {
                    checked: false,
                    inlines: vec![Inline::plain("second task")],
                },
                ChecklistItem {
                    checked: true,
                    inlines: vec![Inline::plain("third task")],
                },
            ],
        }],
    };
    let created = rig
        .domain
        .create_document(&rig.owner_ctx, "Checklist", Placement::Root, body)
        .unwrap();
    let outcome = rig
        .domain
        .convert_checklist_to_tasks(&rig.owner_ctx, created.id, None, true)
        .unwrap();
    assert_eq!(outcome.created.len(), 3);
    assert_eq!(
        outcome.skipped.len(),
        1,
        "the empty item is reported skipped"
    );
    assert_eq!(outcome.created[0].title, "first task");
    assert_eq!(outcome.created[2].title, "third task");
    for task in &outcome.created {
        let origin = task.origin.as_ref().unwrap();
        assert_eq!(origin.target_item_id, Some(created.id));
    }
    // The checklist items remain in the body.
    let current = rig.domain.get_document(&rig.owner_ctx, created.id).unwrap();
    assert_eq!(current.body.checklist_texts().len(), 4);
}

#[test]
fn test25_no_nesting_documents() {
    let rig = rig();
    let outer = doc(&rig, "Outer", "outer");
    let inner = doc(&rig, "Inner", "inner");
    let err = rig
        .domain
        .place_document_inside_document(&rig.owner_ctx, inner.id, outer.id)
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    assert!(err.message().contains("embed or mention"));
    let inner_now = rig.domain.get_document(&rig.owner_ctx, inner.id).unwrap();
    assert_eq!(inner_now.folder_id, None, "placement remains root");
}

#[test]
fn test26_channel_sharing_comment_mention_and_viewer_fork() {
    let rig = rig();
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    let created = doc(&rig, "Channel doc", "shared through a channel");
    let space = rig
        .domain
        .create_space(&rig.owner_ctx, SpaceKind::Team, "general")
        .unwrap();
    rig.domain
        .place_item_in_space(&rig.owner_ctx, space.id, created.id, AccessLevel::Viewer)
        .unwrap();
    // Channel sharing governs the open.
    let opened = rig.domain.get_document(&alice_ctx, created.id).unwrap();
    assert_eq!(opened.name, "Channel doc");
    // A comment mentioning the Owner notifies the Owner.
    let comment_body = RichText {
        blocks: vec![Block::Paragraph {
            inlines: vec![Inline::mention_member(rig.owner_ctx.user_id, "Owner")],
        }],
    };
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Commenter,
        )
        .unwrap();
    rig.domain
        .add_comment(&alice_ctx, created.id, comment_body, None)
        .unwrap();
    assert!(inbox_reasons(&rig, &rig.owner_ctx, created.id).contains(&InboxReason::Mention));
    // A Viewer-level reader can fork on read access alone.
    let fork = rig.domain.fork_version(&alice_ctx, created.id, 1).unwrap();
    assert_eq!(fork.owner_id, alice_ctx.user_id);
}

// ------------------------------------------------------------ amendments & limits

#[test]
fn amendment_document_level_comments_returned_alongside_content() {
    // Observation amendment item 4 (ESTABLISHED): a comment with no
    // selection is a discussion thread anchored to the Document
    // itself, returned alongside the content.
    let rig = rig();
    let created = doc(&rig, "Discussed", "body text");
    rig.domain
        .add_comment(
            &rig.owner_ctx,
            created.id,
            RichText::paragraph("general remark"),
            None,
        )
        .unwrap();
    rig.domain
        .add_comment(
            &rig.owner_ctx,
            created.id,
            RichText::paragraph("anchored"),
            Some((0, 4)),
        )
        .unwrap();
    let read = rig
        .domain
        .read_document(&rig.owner_ctx, created.id, &rig.domain)
        .unwrap();
    assert_eq!(read.discussion.len(), 1);
    assert_eq!(read.discussion[0].body.plain_text(), "general remark");
    assert!(matches!(read.discussion[0].anchor, CommentAnchor::Document));
}

#[test]
fn amendment_viewer_and_commenter_can_open_history() {
    // Observation amendment item 2 (ESTABLISHED).
    let rig = rig();
    let created = doc(&rig, "History access", "body");
    let (_v, viewer_ctx) = add_member(&rig, "viewer@example.com", "Viewer");
    let (_c, commenter_ctx) = add_member(&rig, "commenter@example.com", "Commenter");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            viewer_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            commenter_ctx.user_id,
            AccessLevel::Commenter,
        )
        .unwrap();
    assert!(rig.domain.list_versions(&viewer_ctx, created.id).is_ok());
    assert!(rig.domain.list_versions(&commenter_ctx, created.id).is_ok());
}

#[test]
fn amendment_untitled_document_empty_name_body_searchable() {
    // Observation amendment item 6 (BOUNDED, OBSERVED-LOCAL): the
    // empty name is carried on backend surfaces; the body is fully
    // searchable.
    let rig = rig();
    let created = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            "",
            Placement::Root,
            RichText::from_plain("quixotic searchable body"),
        )
        .unwrap();
    assert_eq!(created.name, "");
    let listed = rig.domain.list_documents(&rig.owner_ctx).unwrap();
    assert!(listed
        .iter()
        .any(|d| d.id == created.id && d.name.is_empty()));
    let response = rig
        .domain
        .search(
            &rig.owner_ctx,
            &SearchQuery {
                text: "quixotic".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(response.results.iter().any(|r| r.item.id == created.id));
}

#[test]
fn limits_name_ceiling_exactly_200() {
    let rig = rig();
    let ok_name = "n".repeat(200);
    let created = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            &ok_name,
            Placement::Root,
            RichText::default(),
        )
        .unwrap();
    assert_eq!(created.name.chars().count(), 200);
    let too_long = "n".repeat(201);
    assert!(rig
        .domain
        .create_document(
            &rig.owner_ctx,
            &too_long,
            Placement::Root,
            RichText::default()
        )
        .is_err());
}

#[test]
fn limits_body_four_million_characters_read_back_in_full() {
    let rig = rig();
    let big = "a".repeat(4_000_000);
    let created = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            "Big",
            Placement::Root,
            RichText::from_plain(&big),
        )
        .unwrap();
    let read = rig.domain.get_document(&rig.owner_ctx, created.id).unwrap();
    assert_eq!(read.body.plain_text().chars().count(), 4_000_000);
}

#[test]
fn limits_at_least_120_discussion_comments() {
    let rig = rig();
    let created = doc(&rig, "Discussed a lot", "body");
    for i in 0..120 {
        rig.domain
            .add_comment(
                &rig.owner_ctx,
                created.id,
                RichText::paragraph(format!("comment {i}")),
                None,
            )
            .unwrap();
    }
    let comments = rig
        .domain
        .list_comments(&rig.owner_ctx, created.id, true)
        .unwrap();
    assert_eq!(comments.len(), 120);
}

#[test]
fn limits_version_counter_past_250_without_refusal() {
    let rig = rig();
    let created = doc(&rig, "Many versions", "v0");
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Editor,
        )
        .unwrap();
    // Alternating primary editors force a new Version per edit.
    for i in 0..260 {
        let ctx = if i % 2 == 0 {
            &rig.owner_ctx
        } else {
            &alice_ctx
        };
        rig.domain
            .edit_body(
                ctx,
                created.id,
                RichText::from_plain(&format!("v{}", i + 1)),
            )
            .unwrap();
    }
    let versions = rig
        .domain
        .list_versions(&rig.owner_ctx, created.id)
        .unwrap();
    assert!(versions.len() > 250, "got {}", versions.len());
    assert!(versions[0].ordinal > 250);
}

#[test]
fn property_change_creates_no_version() {
    let rig = rig();
    let created = doc(&rig, "Properties", "body");
    let definition = rig
        .domain
        .create_property_definition(
            &rig.owner_ctx,
            "Status note",
            intendant_core_domain::ValueType::Text,
            intendant_core_domain::Cardinality::Single,
            intendant_core_domain::DefinitionScope::ItemType,
            "Document",
            vec![],
            None,
            false,
        )
        .unwrap();
    let before = rig
        .domain
        .list_versions(&rig.owner_ctx, created.id)
        .unwrap()
        .len();
    rig.domain
        .set_property_value(
            &rig.owner_ctx,
            created.id,
            definition.id,
            Some(intendant_core_domain::Value::Text("draft".to_string())),
        )
        .unwrap();
    let after = rig
        .domain
        .list_versions(&rig.owner_ctx, created.id)
        .unwrap()
        .len();
    assert_eq!(before, after, "a property change is not a body version");
}

#[test]
fn comment_resolve_and_reopen_keeps_anchor_state() {
    let rig = rig();
    let created = doc(&rig, "Resolvable", "some anchored text");
    let comment = rig
        .domain
        .add_comment(
            &rig.owner_ctx,
            created.id,
            RichText::paragraph("note"),
            Some((0, 4)),
        )
        .unwrap();
    let resolved = rig
        .domain
        .resolve_comment(&rig.owner_ctx, comment.id, true)
        .unwrap();
    assert!(resolved.resolved);
    let open = rig
        .domain
        .list_comments(&rig.owner_ctx, created.id, false)
        .unwrap();
    assert!(open.is_empty());
    let reopened = rig
        .domain
        .resolve_comment(&rig.owner_ctx, comment.id, false)
        .unwrap();
    assert!(!reopened.resolved);
    match &reopened.anchor {
        CommentAnchor::Selection { detached, .. } => assert!(!detached),
        _ => panic!("anchor state intact"),
    }
    // Replies thread inside the comment.
    let with_reply = rig
        .domain
        .reply_to_comment(&rig.owner_ctx, comment.id, RichText::paragraph("reply"))
        .unwrap();
    assert_eq!(with_reply.replies.len(), 1);
}

#[test]
fn presence_ephemeral_and_only_for_openers() {
    let rig = rig();
    let created = doc(&rig, "Presence", "body");
    let (_alice, alice_ctx) = add_member(&rig, "alice@example.com", "Alice");
    let (_mallory, mallory_ctx) = add_member(&rig, "mallory@example.com", "Mallory");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            created.id,
            alice_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    let present = rig
        .domain
        .join_presence(&rig.owner_ctx, created.id, true, Some((0, 2)))
        .unwrap();
    assert_eq!(present.len(), 1);
    let seen_by_alice = rig
        .domain
        .join_presence(&alice_ctx, created.id, false, None)
        .unwrap();
    assert_eq!(seen_by_alice.len(), 2);
    // A non-opener cannot see or join presence.
    assert!(rig.domain.list_presence(&mallory_ctx, created.id).is_err());
    assert!(rig
        .domain
        .join_presence(&mallory_ctx, created.id, false, None)
        .is_err());
    rig.domain.leave_presence(&rig.owner_ctx, created.id);
    let after = rig.domain.list_presence(&alice_ctx, created.id).unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].user_id, alice_ctx.user_id);
}

#[test]
fn placement_in_folder_and_root_only() {
    let rig = rig();
    let folder = rig
        .domain
        .create_folder(&rig.owner_ctx, "Specs", None)
        .unwrap();
    let created = rig
        .domain
        .create_document(
            &rig.owner_ctx,
            "Filed",
            Placement::Folder(folder.id),
            RichText::from_plain("filed body"),
        )
        .unwrap();
    assert_eq!(created.folder_id, Some(folder.id));
    let bogus = rig.domain.create_document(
        &rig.owner_ctx,
        "Bogus",
        Placement::Folder(Id::from_counter(777)),
        RichText::default(),
    );
    assert!(bogus.is_err());
}

#[test]
fn crdt_delete_tombstones_and_out_of_order_delivery() {
    // Deletes are tombstones and operations delivered before their
    // causal parent still converge once the parent lands.
    let actor = Id::from_counter(7);
    let (mut replica, seed_ops) = LocalReplica::from_text(actor, "hello");
    let del = replica.delete_at(0).unwrap();
    assert_eq!(replica.text(), "ello");
    let mut late = CrdtDoc::new();
    // Deliver the delete and the last insert first.
    late.apply(&del);
    late.apply(&seed_ops[4]);
    for op in seed_ops.iter().take(4) {
        late.apply(op);
    }
    assert_eq!(late.text(), "ello");
    assert_eq!(late.pending_count(), 0);
}

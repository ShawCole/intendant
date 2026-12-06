//! WP28 acceptance tests, from the S14 pass Section 11 (tests
//! 1-21) and the observation amendment's numeric vectors: the
//! 100/101 edit-batch bracket, the ±1,000,000 plane bound, the
//! 300-entry read page with its truncation flag, stale-revision
//! refusal, and per-operation identity making a retried batch
//! apply once.
//!
//! The security centre is test 3/8/18's gradient (here:
//! `shared_canvas_reader_sees_inaccessible_card_without_label`):
//! a Canvas shared with a reader who cannot open a placed Item
//! shows that Item only as position and stacking — no label, no
//! type, no reference.

use intendant_core_domain::canvas::{CanvasOp, CanvasOpKind, CanvasRead, EntryKind, ObjectKind};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::{AccessLevel, ActorContext, Config, Domain, Id, Item, Role};
use intendant_core_store::MemStore;
use serde_json::json;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: ActorContext,
    member_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock,
        Arc::new(TestEntropy::new(2828)),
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

fn canvas(rig: &Rig, title: &str) -> Item {
    rig.domain.create_canvas(&rig.owner_ctx, title).unwrap()
}

fn item(rig: &Rig, ctx: &ActorContext, item_type: &str, title: &str) -> Item {
    rig.domain.create_item(ctx, item_type, title).unwrap()
}

fn read(rig: &Rig, ctx: &ActorContext, canvas_id: Id) -> CanvasRead {
    rig.domain.read_canvas(ctx, canvas_id, 0).unwrap()
}

fn op(op_id: &str, kind: CanvasOpKind) -> CanvasOp {
    CanvasOp {
        op_id: op_id.to_string(),
        kind,
    }
}

fn create_object(op_id: &str, x: i64) -> CanvasOp {
    op(
        op_id,
        CanvasOpKind::CreateObject {
            kind: ObjectKind::Shape,
            content: json!({ "shape": "rect" }),
            x,
            y: 0,
            w: 10,
            h: 10,
            endpoints: None,
            z: None,
        },
    )
}

/// S14 test 1: a Task, a Document, and a File placed on a Canvas
/// appear as three cards, each showing the Item's current label.
#[test]
fn placed_task_document_and_file_show_as_cards_with_current_labels() {
    let rig = rig();
    let board = canvas(&rig, "Plan");
    let task = item(&rig, &rig.owner_ctx, "Task", "Ship it");
    let doc = item(&rig, &rig.owner_ctx, "Document", "Plan doc");
    let file = item(&rig, &rig.owner_ctx, "File", "budget.csv");
    rig.domain
        .place_item(&rig.owner_ctx, board.id, task.id, 0, 0, 100, 60)
        .unwrap();
    rig.domain
        .place_item(&rig.owner_ctx, board.id, doc.id, 200, 0, 100, 60)
        .unwrap();
    rig.domain
        .place_item(&rig.owner_ctx, board.id, file.id, 400, 0, 100, 60)
        .unwrap();
    let view = read(&rig, &rig.owner_ctx, board.id);
    assert_eq!(view.total_entries, 3);
    assert!(!view.truncated);
    let labels: Vec<&str> = view
        .entries
        .iter()
        .filter_map(|e| e.label.as_deref())
        .collect();
    assert_eq!(labels, vec!["Ship it", "Plan doc", "budget.csv"]);
    let types: Vec<&str> = view
        .entries
        .iter()
        .filter_map(|e| e.item_type.as_deref())
        .collect();
    assert_eq!(types, vec!["Task", "Document", "File"]);
    assert!(view.entries.iter().all(|e| e.accessible));
    assert!(view
        .entries
        .iter()
        .all(|e| e.entry_kind == EntryKind::Placement));
}

/// S14 tests 2, 6, and 17: a card is a reference, not a copy —
/// renaming the placed Item changes every card of it on re-read,
/// including both cards of a duplicate placement, with no Canvas
/// edit in between.
#[test]
fn title_change_is_reflected_on_reread_for_every_duplicate_card() {
    let rig = rig();
    let board = canvas(&rig, "Plan");
    let task = item(&rig, &rig.owner_ctx, "Task", "Old name");
    rig.domain
        .place_item(&rig.owner_ctx, board.id, task.id, 0, 0, 100, 60)
        .unwrap();
    rig.domain
        .place_item(&rig.owner_ctx, board.id, task.id, 300, 300, 100, 60)
        .unwrap();
    rig.domain
        .update_item_title(&rig.owner_ctx, task.id, "New name")
        .unwrap();
    let view = read(&rig, &rig.owner_ctx, board.id);
    assert_eq!(view.total_entries, 2, "duplicate placement is permitted");
    assert!(view
        .entries
        .iter()
        .all(|e| e.label.as_deref() == Some("New name")));
}

/// S14 tests 3, 8, and 18 (the privacy gradient): a reader of a
/// shared Canvas who can open one placed Item sees its card in
/// full; a private Item they cannot open renders as an
/// inaccessible reference with no label, no type, and no Item
/// reference — only position and stacking.
#[test]
fn shared_canvas_reader_sees_inaccessible_card_without_label() {
    let rig = rig();
    let board = canvas(&rig, "Team board");
    let shared_task = item(&rig, &rig.owner_ctx, "Task", "Team task");
    let private_doc = item(&rig, &rig.owner_ctx, "Document", "Secret plan");
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            shared_task.id,
            rig.member_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            board.id,
            rig.member_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    rig.domain
        .place_item(&rig.owner_ctx, board.id, shared_task.id, 0, 0, 100, 60)
        .unwrap();
    rig.domain
        .place_item(&rig.owner_ctx, board.id, private_doc.id, 500, 500, 120, 80)
        .unwrap();
    let view = read(&rig, &rig.member_ctx, board.id);
    assert_eq!(view.total_entries, 2);
    let open = view
        .entries
        .iter()
        .find(|e| e.label.as_deref() == Some("Team task"))
        .expect("the shared task renders in full");
    assert!(open.accessible);
    assert_eq!(open.item_type.as_deref(), Some("Task"));
    let closed: Vec<_> = view.entries.iter().filter(|e| !e.accessible).collect();
    assert_eq!(closed.len(), 1);
    let closed = closed[0];
    assert_eq!(closed.label, None, "no label leaks");
    assert_eq!(closed.item_type, None, "no type leaks");
    assert_eq!(closed.item_id, None, "no item reference leaks");
    assert_eq!(closed.content, None);
    // Position and stacking are the whole rendering.
    assert_eq!(
        (closed.x, closed.y, closed.w, closed.h),
        (500, 500, 120, 80)
    );
}

/// S14 tests 7 and 19: two placements of one Item are
/// independent — moving one does not move the other — and
/// sequential moves settle deterministically: different
/// placements both stand; the same placement's last move stands.
#[test]
fn placements_are_independent_and_moves_settle_last_writer_wins() {
    let rig = rig();
    let board = canvas(&rig, "Board");
    let task = item(&rig, &rig.owner_ctx, "Task", "Wanderer");
    let p1 = rig
        .domain
        .place_item(&rig.owner_ctx, board.id, task.id, 0, 0, 10, 10)
        .unwrap();
    let p2 = rig
        .domain
        .place_item(&rig.owner_ctx, board.id, task.id, 50, 50, 10, 10)
        .unwrap();
    // Move both in one batch: both moves stand.
    let rev = read(&rig, &rig.owner_ctx, board.id).revision;
    rig.domain
        .apply_edit_batch(
            &rig.owner_ctx,
            board.id,
            rev,
            vec![
                op(
                    "m1",
                    CanvasOpKind::Move {
                        entry_id: p1.id,
                        x: 10,
                        y: 10,
                    },
                ),
                op(
                    "m2",
                    CanvasOpKind::Move {
                        entry_id: p2.id,
                        x: 60,
                        y: 60,
                    },
                ),
            ],
        )
        .unwrap();
    // Move the first placement twice more: the last move stands,
    // and the second placement is untouched by any of it.
    rig.domain
        .move_entry(&rig.owner_ctx, board.id, p1.id, 20, 20)
        .unwrap();
    rig.domain
        .move_entry(&rig.owner_ctx, board.id, p1.id, 30, 30)
        .unwrap();
    let view = read(&rig, &rig.owner_ctx, board.id);
    let at = |id: Id| {
        view.entries
            .iter()
            .find(|e| e.entry_id == id)
            .map(|e| (e.x, e.y))
    };
    assert_eq!(at(p1.id), Some((30, 30)));
    assert_eq!(at(p2.id), Some((60, 60)));
}

/// S14 tests 5 and 9: removing a Placement leaves the Item
/// unchanged and openable; deleting a Canvas ends its Placements
/// and deletes no placed Item — and a second Canvas holding the
/// same Item is intact.
#[test]
fn removal_and_canvas_deletion_never_touch_placed_items() {
    let rig = rig();
    let board = canvas(&rig, "Doomed board");
    let other = canvas(&rig, "Surviving board");
    let task = item(&rig, &rig.owner_ctx, "Task", "Survivor");
    let p1 = rig
        .domain
        .place_item(&rig.owner_ctx, board.id, task.id, 0, 0, 10, 10)
        .unwrap();
    rig.domain
        .place_item(&rig.owner_ctx, other.id, task.id, 5, 5, 10, 10)
        .unwrap();
    // Remove the placement from the first board: the card is
    // gone, the Item is unchanged.
    rig.domain
        .remove_entry(&rig.owner_ctx, board.id, p1.id)
        .unwrap();
    assert_eq!(read(&rig, &rig.owner_ctx, board.id).total_entries, 0);
    let stored = rig.domain.item_by_id(task.id).unwrap().unwrap();
    assert!(!stored.deleted);
    assert_eq!(stored.title, "Survivor");
    // Delete the first board outright: its scene record is gone
    // and the second board still holds the Item.
    rig.domain.delete_canvas(&rig.owner_ctx, board.id).unwrap();
    assert!(rig.domain.canvas_record(board.id).unwrap().is_none());
    let stored = rig.domain.item_by_id(task.id).unwrap().unwrap();
    assert!(!stored.deleted, "canvas deletion deletes no placed item");
    let view = read(&rig, &rig.owner_ctx, other.id);
    assert_eq!(view.total_entries, 1);
    assert_eq!(view.entries[0].label.as_deref(), Some("Survivor"));
    // The deleted Canvas itself reads as not found.
    let err = rig
        .domain
        .read_canvas(&rig.owner_ctx, board.id, 0)
        .unwrap_err();
    assert_eq!(err.class(), "not_found");
}

/// S14 test 10: placing a Canvas on itself is refused, and so is
/// closing a containment chain (A on B, then B on A).
#[test]
fn self_placement_and_containment_cycles_are_refused() {
    let rig = rig();
    let a = canvas(&rig, "A");
    let b = canvas(&rig, "B");
    let err = rig
        .domain
        .place_item(&rig.owner_ctx, a.id, a.id, 0, 0, 10, 10)
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    rig.domain
        .place_item(&rig.owner_ctx, b.id, a.id, 0, 0, 10, 10)
        .unwrap();
    let err = rig
        .domain
        .place_item(&rig.owner_ctx, a.id, b.id, 0, 0, 10, 10)
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    assert!(
        err.message().contains("containment cycle"),
        "{}",
        err.message()
    );
    assert_eq!(read(&rig, &rig.owner_ctx, a.id).total_entries, 0);
}

/// S14 test 11: a Member who cannot open an Item cannot place
/// it, and the refusal discloses nothing — it is the not-found
/// answer, not an authorisation answer naming the Item.
#[test]
fn cannot_place_an_item_the_actor_cannot_open() {
    let rig = rig();
    let board = rig
        .domain
        .create_canvas(&rig.member_ctx, "Member board")
        .unwrap();
    let private = item(&rig, &rig.owner_ctx, "File", "private.bin");
    let err = rig
        .domain
        .place_item(&rig.member_ctx, board.id, private.id, 0, 0, 10, 10)
        .unwrap_err();
    assert_eq!(err.class(), "not_found");
    assert_eq!(read(&rig, &rig.member_ctx, board.id).total_entries, 0);
}

/// S14 test 12: a read-only viewer of a Canvas cannot move a
/// Placement; the arrangement is unchanged.
#[test]
fn read_only_viewer_move_is_refused_and_arrangement_unchanged() {
    let rig = rig();
    let board = canvas(&rig, "Board");
    let task = item(&rig, &rig.owner_ctx, "Task", "Pinned");
    let p = rig
        .domain
        .place_item(&rig.owner_ctx, board.id, task.id, 7, 7, 10, 10)
        .unwrap();
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            board.id,
            rig.member_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    let err = rig
        .domain
        .move_entry(&rig.member_ctx, board.id, p.id, 99, 99)
        .unwrap_err();
    assert_eq!(err.class(), "not_found");
    let view = read(&rig, &rig.owner_ctx, board.id);
    assert_eq!((view.entries[0].x, view.entries[0].y), (7, 7));
}

/// S14 test 13: a placed Item deleted by its Owner leaves no
/// stale card — the read cleans the Placement (and the deletion
/// hook does the same work eagerly on other Canvases).
#[test]
fn deleted_placed_item_leaves_no_card() {
    let rig = rig();
    let board = canvas(&rig, "Board");
    let other = canvas(&rig, "Other board");
    let task = item(&rig, &rig.owner_ctx, "Task", "Short lived");
    rig.domain
        .place_item(&rig.owner_ctx, board.id, task.id, 0, 0, 10, 10)
        .unwrap();
    rig.domain
        .place_item(&rig.owner_ctx, other.id, task.id, 0, 0, 10, 10)
        .unwrap();
    rig.domain.delete_item(&rig.owner_ctx, task.id).unwrap();
    // The hook removes the Placement eagerly.
    rig.domain
        .canvas_on_item_deleted(rig.ws.id, task.id)
        .unwrap();
    let record = rig.domain.canvas_record(other.id).unwrap().unwrap();
    assert_eq!(record.entries.len(), 0, "hook removed the placement");
    // And a read of the first board shows no stale card either.
    assert_eq!(read(&rig, &rig.owner_ctx, board.id).total_entries, 0);
}

/// Amendment, item 8: a batch creating exactly 100 new items is
/// accepted; a batch creating 101 is refused whole — nothing
/// from it is applied and the revision does not move.
#[test]
fn batch_of_100_creates_accepted_101_refused_whole() {
    let rig = rig();
    let board = canvas(&rig, "Big board");
    let ops: Vec<CanvasOp> = (0..100)
        .map(|i| create_object(&format!("a-{i}"), i))
        .collect();
    let rev = rig
        .domain
        .apply_edit_batch(&rig.owner_ctx, board.id, 0, ops)
        .unwrap();
    assert_eq!(rev, 1);
    assert_eq!(read(&rig, &rig.owner_ctx, board.id).total_entries, 100);
    let ops: Vec<CanvasOp> = (0..101)
        .map(|i| create_object(&format!("b-{i}"), i))
        .collect();
    let err = rig
        .domain
        .apply_edit_batch(&rig.owner_ctx, board.id, 1, ops)
        .unwrap_err();
    assert_eq!(err.class(), "unprocessable");
    let view = read(&rig, &rig.owner_ctx, board.id);
    assert_eq!(view.total_entries, 100, "the refused batch applied nothing");
    assert_eq!(view.revision, 1, "the revision did not move");
}

/// Amendment, item 7: a coordinate at exactly 1,000,000 on an
/// axis is accepted; one beyond, in either direction, is refused
/// with a validation error naming the bound — and a batch
/// carrying an out-of-bound create commits nothing.
#[test]
fn plane_bound_is_one_million_and_refusals_name_it() {
    let rig = rig();
    let board = canvas(&rig, "Bounded");
    let task = item(&rig, &rig.owner_ctx, "Task", "Edge");
    rig.domain
        .place_item(
            &rig.owner_ctx,
            board.id,
            task.id,
            1_000_000,
            -1_000_000,
            10,
            10,
        )
        .unwrap();
    for (x, y) in [(1_000_001, 0), (0, -1_000_001)] {
        let err = rig
            .domain
            .place_item(&rig.owner_ctx, board.id, task.id, x, y, 10, 10)
            .unwrap_err();
        assert_eq!(err.class(), "validation");
        assert!(
            err.message().contains("1000000"),
            "the refusal names the bound: {}",
            err.message()
        );
    }
    // In a batch, the out-of-bound create refuses the whole
    // batch: the valid create ahead of it is not applied.
    let rev = read(&rig, &rig.owner_ctx, board.id).revision;
    let err = rig
        .domain
        .apply_edit_batch(
            &rig.owner_ctx,
            board.id,
            rev,
            vec![
                create_object("ok-1", 0),
                op(
                    "bad-1",
                    CanvasOpKind::CreateObject {
                        kind: ObjectKind::Shape,
                        content: json!({}),
                        x: 2_000_000,
                        y: 0,
                        w: 10,
                        h: 10,
                        endpoints: None,
                        z: None,
                    },
                ),
            ],
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    assert_eq!(
        read(&rig, &rig.owner_ctx, board.id).total_entries,
        1,
        "only the direct placement stands; the batch committed nothing"
    );
}

/// Amendment, item 4: a batch against a stale revision is
/// refused as a conflict naming the revision, and nothing is
/// applied.
#[test]
fn stale_revision_is_refused_naming_the_revision() {
    let rig = rig();
    let board = canvas(&rig, "Board");
    rig.domain
        .apply_edit_batch(&rig.owner_ctx, board.id, 0, vec![create_object("s-1", 0)])
        .unwrap();
    let err = rig
        .domain
        .apply_edit_batch(&rig.owner_ctx, board.id, 0, vec![create_object("s-2", 5)])
        .unwrap_err();
    assert_eq!(err.class(), "conflict");
    assert!(
        err.message().contains("stale revision"),
        "{}",
        err.message()
    );
    assert_eq!(read(&rig, &rig.owner_ctx, board.id).total_entries, 1);
}

/// Amendment, item 4 / S14 Section 6: every operation carries an
/// identity, so a client retrying a batch after a timeout never
/// applies it twice — the retry returns the current revision
/// and the scene is unchanged.
#[test]
fn retried_batch_applies_once() {
    let rig = rig();
    let board = canvas(&rig, "Board");
    let batch = vec![create_object("r-1", 0), create_object("r-2", 20)];
    let rev = rig
        .domain
        .apply_edit_batch(&rig.owner_ctx, board.id, 0, batch.clone())
        .unwrap();
    assert_eq!(rev, 1);
    // The retry: same operation identities, same (now stale)
    // base revision. It is recognised, not re-applied and not
    // refused as stale.
    let again = rig
        .domain
        .apply_edit_batch(&rig.owner_ctx, board.id, 0, batch)
        .unwrap();
    assert_eq!(again, 1, "the retry returns the current revision");
    assert_eq!(read(&rig, &rig.owner_ctx, board.id).total_entries, 2);
}

/// Amendment, item 8: a read returns at most 300 entries per
/// call, flags truncation explicitly once the Canvas exceeds
/// that, and reports the full count alongside; the next page
/// reads the remainder.
#[test]
fn read_pages_at_300_with_truncation_flag_and_full_count() {
    let rig = rig();
    let board = canvas(&rig, "Crowded");
    let mut rev = 0;
    for batch_no in 0..3 {
        let ops: Vec<CanvasOp> = (0..100)
            .map(|i| create_object(&format!("p{batch_no}-{i}"), i))
            .collect();
        rev = rig
            .domain
            .apply_edit_batch(&rig.owner_ctx, board.id, rev, ops)
            .unwrap();
    }
    let _ = rig
        .domain
        .apply_edit_batch(
            &rig.owner_ctx,
            board.id,
            rev,
            vec![create_object("last", 0)],
        )
        .unwrap();
    let first = rig.domain.read_canvas(&rig.owner_ctx, board.id, 0).unwrap();
    assert_eq!(first.entries.len(), 300);
    assert!(first.truncated, "truncation is flagged explicitly");
    assert_eq!(first.total_entries, 301, "the full count is reported");
    let rest = rig
        .domain
        .read_canvas(&rig.owner_ctx, board.id, 300)
        .unwrap();
    assert_eq!(rest.entries.len(), 1);
    assert!(!rest.truncated);
    assert_eq!(rest.total_entries, 301);
}

/// S14 test 21 (the conditional check, built): a connector joins
/// two Placements by reference — moving one endpoint leaves the
/// connector attached to it, and deleting the other endpoint's
/// Placement deletes the connector with it; it never dangles.
#[test]
fn connector_follows_moved_endpoint_and_dies_with_deleted_endpoint() {
    let rig = rig();
    let board = canvas(&rig, "Diagram");
    let a = item(&rig, &rig.owner_ctx, "Task", "Alpha");
    let b = item(&rig, &rig.owner_ctx, "Task", "Beta");
    let pa = rig
        .domain
        .place_item(&rig.owner_ctx, board.id, a.id, 0, 0, 10, 10)
        .unwrap();
    let pb = rig
        .domain
        .place_item(&rig.owner_ctx, board.id, b.id, 100, 0, 10, 10)
        .unwrap();
    let rev = read(&rig, &rig.owner_ctx, board.id).revision;
    rig.domain
        .apply_edit_batch(
            &rig.owner_ctx,
            board.id,
            rev,
            vec![op(
                "wire-1",
                CanvasOpKind::CreateObject {
                    kind: ObjectKind::Connector,
                    content: json!({ "style": "arrow" }),
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 0,
                    endpoints: Some((pa.id, pb.id)),
                    z: None,
                },
            )],
        )
        .unwrap();
    // Move one endpoint: the connector's end moves with it — the
    // stored endpoint reference is unchanged.
    rig.domain
        .move_entry(&rig.owner_ctx, board.id, pa.id, 40, 40)
        .unwrap();
    let view = read(&rig, &rig.owner_ctx, board.id);
    let connector = view
        .entries
        .iter()
        .find(|e| e.object_kind == Some(ObjectKind::Connector))
        .expect("the connector is on the canvas");
    assert_eq!(connector.endpoints, Some((pa.id, pb.id)));
    // Delete the other endpoint's Placement: the connector is
    // deleted with it.
    rig.domain
        .remove_entry(&rig.owner_ctx, board.id, pb.id)
        .unwrap();
    let view = read(&rig, &rig.owner_ctx, board.id);
    assert_eq!(view.total_entries, 1, "only the moved placement remains");
    assert!(view
        .entries
        .iter()
        .all(|e| e.object_kind != Some(ObjectKind::Connector)));
}

/// Batch atomicity beyond the numeric vectors: a batch whose
/// later operation references an unknown entry refuses whole —
/// the valid create ahead of it is not applied.
#[test]
fn batch_with_an_unknown_entry_refuses_whole() {
    let rig = rig();
    let board = canvas(&rig, "Board");
    let ghost = Id::from_counter(999_999);
    let err = rig
        .domain
        .apply_edit_batch(
            &rig.owner_ctx,
            board.id,
            0,
            vec![
                create_object("v-1", 0),
                op(
                    "v-2",
                    CanvasOpKind::Move {
                        entry_id: ghost,
                        x: 1,
                        y: 1,
                    },
                ),
            ],
        )
        .unwrap_err();
    assert_eq!(err.class(), "not_found");
    let view = read(&rig, &rig.owner_ctx, board.id);
    assert_eq!(view.total_entries, 0);
    assert_eq!(view.revision, 0);
}

/// Amendment, item 4: group, ungroup, reparent, resize, restack,
/// and content edits ride the same batch as creates.
#[test]
fn group_reparent_resize_restack_and_content_ride_the_batch() {
    let rig = rig();
    let board = canvas(&rig, "Board");
    let rev = rig
        .domain
        .apply_edit_batch(
            &rig.owner_ctx,
            board.id,
            0,
            vec![
                op(
                    "g-1",
                    CanvasOpKind::CreateObject {
                        kind: ObjectKind::Text,
                        content: json!({ "text": "hello" }),
                        x: 0,
                        y: 0,
                        w: 50,
                        h: 20,
                        endpoints: None,
                        z: None,
                    },
                ),
                create_object("g-2", 80),
            ],
        )
        .unwrap();
    let view = read(&rig, &rig.owner_ctx, board.id);
    let text = view
        .entries
        .iter()
        .find(|e| e.object_kind == Some(ObjectKind::Text))
        .unwrap()
        .entry_id;
    let shape = view
        .entries
        .iter()
        .find(|e| e.object_kind == Some(ObjectKind::Shape))
        .unwrap()
        .entry_id;
    rig.domain
        .apply_edit_batch(
            &rig.owner_ctx,
            board.id,
            rev,
            vec![
                op(
                    "g-3",
                    CanvasOpKind::Group {
                        entry_ids: vec![text, shape],
                        group: "cluster".to_string(),
                    },
                ),
                op(
                    "g-4",
                    CanvasOpKind::SetParent {
                        entry_id: shape,
                        parent: Some(text),
                    },
                ),
                op(
                    "g-5",
                    CanvasOpKind::Resize {
                        entry_id: text,
                        w: 90,
                        h: 30,
                    },
                ),
                op(
                    "g-6",
                    CanvasOpKind::Restack {
                        entry_id: shape,
                        z: 42,
                    },
                ),
                op(
                    "g-7",
                    CanvasOpKind::SetContent {
                        entry_id: text,
                        content: json!({ "text": "updated" }),
                    },
                ),
            ],
        )
        .unwrap();
    let view = read(&rig, &rig.owner_ctx, board.id);
    let text_view = view.entries.iter().find(|e| e.entry_id == text).unwrap();
    let shape_view = view.entries.iter().find(|e| e.entry_id == shape).unwrap();
    assert_eq!(text_view.group.as_deref(), Some("cluster"));
    assert_eq!(shape_view.group.as_deref(), Some("cluster"));
    assert_eq!(shape_view.parent, Some(text));
    assert_eq!((text_view.w, text_view.h), (90, 30));
    assert_eq!(shape_view.z, 42);
    assert_eq!(
        text_view.content.as_ref().unwrap()["text"],
        json!("updated")
    );
    // Ungroup clears the field on both.
    let rev = view.revision;
    rig.domain
        .apply_edit_batch(
            &rig.owner_ctx,
            board.id,
            rev,
            vec![op(
                "g-8",
                CanvasOpKind::Ungroup {
                    group: "cluster".to_string(),
                },
            )],
        )
        .unwrap();
    let view = read(&rig, &rig.owner_ctx, board.id);
    assert!(view.entries.iter().all(|e| e.group.is_none()));
}

/// S14 Section 3: the title is trimmed, at most 200 characters,
/// and an untitled Canvas is permitted.
#[test]
fn canvas_title_rules_trim_cap_and_untitled() {
    let rig = rig();
    let board = rig
        .domain
        .create_canvas(&rig.owner_ctx, "  Board  ")
        .unwrap();
    assert_eq!(board.title, "Board");
    let untitled = rig.domain.create_canvas(&rig.owner_ctx, "   ").unwrap();
    assert_eq!(untitled.title, "");
    let at_cap = rig
        .domain
        .create_canvas(&rig.owner_ctx, &"x".repeat(200))
        .unwrap();
    assert_eq!(at_cap.title.chars().count(), 200);
    let err = rig
        .domain
        .create_canvas(&rig.owner_ctx, &"x".repeat(201))
        .unwrap_err();
    assert_eq!(err.class(), "validation");
}

/// S14 tests 4 and 20 (search half): a Canvas is findable by its
/// own title and by the label of an Item placed on it — under
/// the searcher's access to that Item, so a label the searcher
/// cannot open finds nothing.
#[test]
fn find_canvases_by_canvas_title_and_placed_item_label() {
    let rig = rig();
    let board = canvas(&rig, "Roadmap");
    let task = item(&rig, &rig.owner_ctx, "Task", "Launch checklist");
    rig.domain
        .place_item(&rig.owner_ctx, board.id, task.id, 0, 0, 10, 10)
        .unwrap();
    let by_label = rig
        .domain
        .find_canvases_by_item_label(&rig.owner_ctx, "launch")
        .unwrap();
    assert_eq!(by_label.len(), 1);
    assert_eq!(by_label[0].id, board.id);
    let by_title = rig
        .domain
        .find_canvases_by_item_label(&rig.owner_ctx, "ROAD")
        .unwrap();
    assert_eq!(by_title.len(), 1, "title match is case-insensitive");
    let none = rig
        .domain
        .find_canvases_by_item_label(&rig.owner_ctx, "nonexistent")
        .unwrap();
    assert!(none.is_empty());
    // The member can open neither the Canvas nor the Task: the
    // placed label finds nothing for them.
    let blind = rig
        .domain
        .find_canvases_by_item_label(&rig.member_ctx, "launch")
        .unwrap();
    assert!(blind.is_empty());
    // Share the Canvas (but not the Task): the title now matches
    // for the member, the placed label still does not.
    rig.domain
        .grant_access(
            &rig.owner_ctx,
            board.id,
            rig.member_ctx.user_id,
            AccessLevel::Viewer,
        )
        .unwrap();
    let by_title = rig
        .domain
        .find_canvases_by_item_label(&rig.member_ctx, "roadmap")
        .unwrap();
    assert_eq!(by_title.len(), 1);
    let blind = rig
        .domain
        .find_canvases_by_item_label(&rig.member_ctx, "launch")
        .unwrap();
    assert!(blind.is_empty(), "an unopenable placed item leaks no label");
}

/// Two-board independence (S14 test 19, second half): the same
/// Item on two Canvases at different positions — deleting one
/// Canvas leaves the Item and the other Canvas intact.
#[test]
fn two_boards_holding_one_item_are_independent() {
    let rig = rig();
    let one = canvas(&rig, "One");
    let two = canvas(&rig, "Two");
    let task = item(&rig, &rig.owner_ctx, "Task", "Shared task");
    let p = rig
        .domain
        .place_item(&rig.owner_ctx, one.id, task.id, 1, 1, 10, 10)
        .unwrap();
    rig.domain
        .place_item(&rig.owner_ctx, two.id, task.id, 9, 9, 10, 10)
        .unwrap();
    rig.domain
        .move_entry(&rig.owner_ctx, one.id, p.id, 3, 3)
        .unwrap();
    let view_two = read(&rig, &rig.owner_ctx, two.id);
    assert_eq!(
        (view_two.entries[0].x, view_two.entries[0].y),
        (9, 9),
        "moving on one board does not move it on the other"
    );
    rig.domain.delete_canvas(&rig.owner_ctx, one.id).unwrap();
    let view_two = read(&rig, &rig.owner_ctx, two.id);
    assert_eq!(view_two.total_entries, 1);
    assert!(!rig.domain.item_by_id(task.id).unwrap().unwrap().deleted);
}

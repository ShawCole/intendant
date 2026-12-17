//! WP16 acceptance tests, drawn from the S17 Section 11 matrix
//! selections named in the M3 build brief: provider-authoritative
//! events, availability rules (all-day, free-marked, decline),
//! free/busy privacy, organiser-only edits, cancellation
//! concurrency, occurrence moves, search privacy, and the full
//! booking lifecycle including the disconnect pause and the CRM
//! side effects completed with WP17.

use intendant_core_domain::calendar::{AttendeeResponse, BookingLinkKind, BookingQuestion};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::syncprov::{ProviderChange, ProviderKind, SimulatedProvider};
use intendant_core_domain::{ActorContext, Config, Domain, Role, SearchQuery};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;
const DAY: i64 = 86_400_000;
/// Midnight UTC of the day containing T0 (a Tuesday).
fn day0() -> i64 {
    T0.div_euclid(DAY) * DAY
}

struct Rig {
    domain: Domain<MemStore>,
    owner_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
    provider: SimulatedProvider,
}

fn rig() -> Rig {
    let domain = Domain::new(
        MemStore::new(),
        Arc::new(TestClock::new(T0)),
        Arc::new(TestEntropy::new(1616)),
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

fn connect_calendar(rig: &Rig) -> intendant_core_domain::syncprov::ProviderConnection {
    rig.domain
        .connect_provider(
            &rig.owner_ctx,
            Some(rig.owner_ctx.user_id),
            ProviderKind::Calendar,
            "simulated",
            "owner@example.com",
            vec!["CAL1".to_string()],
            Some("vault:cal".to_string()),
        )
        .unwrap()
}

fn event_change(
    id: &str,
    title: &str,
    start: i64,
    end: i64,
    extra: serde_json::Value,
) -> ProviderChange {
    let mut payload = serde_json::json!({
        "event_id": id, "title": title, "description": "",
        "start_at": start, "end_at": end, "all_day": false, "free": false,
        "organizer_email": "owner@example.com", "attendees": [], "version": 1,
    });
    if let (Some(obj), Some(extra_obj)) = (payload.as_object_mut(), extra.as_object()) {
        for (k, v) in extra_obj {
            obj.insert(k.clone(), v.clone());
        }
    }
    ProviderChange {
        external_object_id: "CAL1".to_string(),
        external_id: id.to_string(),
        version: 1,
        checkpoint: "0".to_string(),
        payload,
    }
}

fn backfill(rig: &Rig, connection_id: intendant_core_domain::Id) {
    let stream = rig.domain.connection_streams(connection_id).unwrap()[0].clone();
    rig.domain
        .run_backfill(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
}

fn make_link(
    rig: &Rig,
    connection_id: intendant_core_domain::Id,
    kind: BookingLinkKind,
    assigned: Option<intendant_core_domain::Id>,
    questions: Vec<BookingQuestion>,
) -> intendant_core_domain::calendar::BookingLinkRec {
    rig.domain
        .create_booking_link(
            &rig.owner_ctx,
            connection_id,
            kind,
            assigned,
            "Intro call",
            60,
            540,
            1020,
            vec![2], // Tuesdays
            questions,
            "UTC",
        )
        .unwrap()
}

#[test]
fn test1_events_mirror_as_items() {
    let rig = rig();
    rig.provider.seed_backfill(
        "owner@example.com",
        "CAL1",
        event_change(
            "e1",
            "Standup",
            day0() + 9 * 3_600_000,
            day0() + 10 * 3_600_000,
            serde_json::json!({}),
        ),
    );
    let connection = connect_calendar(&rig);
    backfill(&rig, connection.id);
    let events = rig
        .domain
        .member_events(rig.ws.id, rig.owner_ctx.user_id, day0(), day0() + DAY)
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].title, "Standup");
    let item = rig.domain.item_by_id(events[0].item_id).unwrap().unwrap();
    assert_eq!(item.item_type, "CalendarEvent");
}

#[test]
fn test3_and_13_availability_rules() {
    let rig = rig();
    let day = day0();
    // An all-day event marked free still blocks the whole day.
    rig.provider.seed_backfill(
        "owner@example.com",
        "CAL1",
        event_change(
            "e1",
            "Holiday",
            day,
            day + DAY,
            serde_json::json!({ "all_day": true, "free": true }),
        ),
    );
    // A timed free-marked event does not block.
    rig.provider.seed_backfill(
        "owner@example.com",
        "CAL1",
        event_change(
            "e2",
            "Focus",
            day + DAY + 9 * 3_600_000,
            day + DAY + 10 * 3_600_000,
            serde_json::json!({ "free": true }),
        ),
    );
    // A timed busy event blocks its interval.
    rig.provider.seed_backfill(
        "owner@example.com",
        "CAL1",
        event_change(
            "e3",
            "Meeting",
            day + DAY + 11 * 3_600_000,
            day + DAY + 12 * 3_600_000,
            serde_json::json!({}),
        ),
    );
    let connection = connect_calendar(&rig);
    backfill(&rig, connection.id);
    let busy = rig
        .domain
        .availability(rig.ws.id, rig.owner_ctx.user_id, day, day + 2 * DAY)
        .unwrap();
    assert!(busy.contains(&(day, day + DAY)), "all-day blocks: {busy:?}");
    assert!(busy.contains(&(day + DAY + 11 * 3_600_000, day + DAY + 12 * 3_600_000)));
    assert!(!busy.contains(&(day + DAY + 9 * 3_600_000, day + DAY + 10 * 3_600_000)));
}

#[test]
fn test7_decline_removes_the_event_from_the_active_set() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    let day = day0();
    rig.provider.seed_backfill(
        "owner@example.com",
        "CAL1",
        event_change(
            "e1",
            "Review",
            day + 9 * 3_600_000,
            day + 10 * 3_600_000,
            serde_json::json!({ "attendees": [{ "email": "member@example.com", "response": "accepted" }] }),
        ),
    );
    let connection = connect_calendar(&rig);
    backfill(&rig, connection.id);
    let busy_before = rig
        .domain
        .availability(rig.ws.id, member.user_id, day, day + DAY)
        .unwrap();
    assert_eq!(busy_before.len(), 1);
    let events = rig
        .domain
        .member_events(rig.ws.id, rig.owner_ctx.user_id, day, day + DAY)
        .unwrap();
    let event = rig
        .domain
        .respond_to_event(&member, events[0].item_id, AttendeeResponse::Declined)
        .unwrap();
    assert_eq!(event.attendees[0].response, AttendeeResponse::Declined);
    let busy_after = rig
        .domain
        .availability(rig.ws.id, member.user_id, day, day + DAY)
        .unwrap();
    assert!(busy_after.is_empty());
}

#[test]
fn test8_instants_are_absolute_and_rendering_follows_the_zone() {
    let start = day0() + 14 * 3_600_000; // 14:00 UTC
    assert_eq!(
        intendant_core_domain::calendar::render_wall_clock(start, 0),
        "14:00"
    );
    assert_eq!(
        intendant_core_domain::calendar::render_wall_clock(start, -5 * 60),
        "09:00"
    );
    assert_eq!(
        intendant_core_domain::calendar::render_wall_clock(start, 60),
        "15:00"
    );
}

#[test]
fn test10_only_the_organiser_edits_time_and_attendees() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    let event = rig
        .domain
        .create_event(
            &rig.owner_ctx,
            "Planning",
            day0() + 9 * 3_600_000,
            day0() + 10 * 3_600_000,
            false,
            true,
            vec!["member@example.com".to_string()],
        )
        .unwrap();
    assert!(rig
        .domain
        .edit_event(
            &member,
            event.item_id,
            1,
            Some(day0() + 11 * 3_600_000),
            None,
            None
        )
        .is_err());
    // The attendee changes only their own response.
    let event = rig
        .domain
        .respond_to_event(&member, event.item_id, AttendeeResponse::Tentative)
        .unwrap();
    assert_eq!(event.attendees[0].response, AttendeeResponse::Tentative);
    assert_eq!(event.start_ms, day0() + 9 * 3_600_000);
}

#[test]
fn test11_a_response_concurrent_with_cancellation_is_recorded() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    let event = rig
        .domain
        .create_event(
            &rig.owner_ctx,
            "Sync",
            day0() + 9 * 3_600_000,
            day0() + 10 * 3_600_000,
            false,
            true,
            vec!["member@example.com".to_string()],
        )
        .unwrap();
    rig.domain
        .cancel_event(&rig.owner_ctx, event.item_id)
        .unwrap();
    let event = rig
        .domain
        .respond_to_event(&member, event.item_id, AttendeeResponse::Accepted)
        .unwrap();
    assert_eq!(
        event.state,
        intendant_core_domain::calendar::CalendarEventState::Cancelled
    );
    assert_eq!(event.attendees[0].response, AttendeeResponse::Accepted);
}

#[test]
fn test13_a_moved_occurrence_leaves_the_series_intact() {
    let rig = rig();
    let series = rig
        .domain
        .create_event(
            &rig.owner_ctx,
            "Weekly",
            day0() + 9 * 3_600_000,
            day0() + 10 * 3_600_000,
            false,
            true,
            vec![],
        )
        .unwrap();
    let moved = rig
        .domain
        .move_occurrence(
            &rig.owner_ctx,
            series.item_id,
            day0() + 7 * DAY + 9 * 3_600_000,
            day0() + 7 * DAY + 15 * 3_600_000,
            day0() + 7 * DAY + 16 * 3_600_000,
        )
        .unwrap();
    assert_eq!(moved.series_item_id, Some(series.item_id));
    assert_eq!(moved.start_ms, day0() + 7 * DAY + 15 * 3_600_000);
    let series_after = rig.domain.calendar_event(series.item_id).unwrap().unwrap();
    assert_eq!(series_after.start_ms, day0() + 9 * 3_600_000);
}

#[test]
fn test18_the_provider_version_wins_a_concurrent_edit() {
    let rig = rig();
    rig.provider.seed_backfill(
        "owner@example.com",
        "CAL1",
        event_change(
            "e1",
            "Original",
            day0() + 9 * 3_600_000,
            day0() + 10 * 3_600_000,
            serde_json::json!({}),
        ),
    );
    let connection = connect_calendar(&rig);
    backfill(&rig, connection.id);
    let events = rig
        .domain
        .member_events(rig.ws.id, rig.owner_ctx.user_id, day0(), day0() + DAY)
        .unwrap();
    let event_id = events[0].item_id;
    // The organiser edits against version 1: fine, now version 2.
    let edited = rig
        .domain
        .edit_event(
            &rig.owner_ctx,
            event_id,
            1,
            Some(day0() + 11 * 3_600_000),
            None,
            None,
        )
        .unwrap();
    assert_eq!(edited.version, 2);
    // The provider publishes version 3 with its own time.
    rig.provider.push_change(
        "owner@example.com",
        "CAL1",
        event_change(
            "e1",
            "Provider Title",
            day0() + 13 * 3_600_000,
            day0() + 14 * 3_600_000,
            serde_json::json!({ "version": 3 }),
        ),
    );
    let stream = rig.domain.connection_streams(connection.id).unwrap()[0].clone();
    rig.domain
        .sync_stream_once(&rig.owner_ctx, stream.id, &rig.provider)
        .unwrap();
    let event = rig.domain.calendar_event(event_id).unwrap().unwrap();
    assert_eq!(event.title, "Provider Title");
    assert_eq!(event.start_ms, day0() + 13 * 3_600_000);
    // A further edit based on the stale version is superseded.
    let error = rig
        .domain
        .edit_event(
            &rig.owner_ctx,
            event_id,
            2,
            Some(day0() + 15 * 3_600_000),
            None,
            None,
        )
        .unwrap_err();
    assert!(error.message().contains("superseded"));
}

#[test]
fn test24_a_non_attendee_cannot_find_an_event_by_title() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    let outsider = add_member(&rig, "outsider@example.com", "Outsider");
    rig.domain
        .create_event(
            &rig.owner_ctx,
            "Confidential Merger Review",
            day0() + 9 * 3_600_000,
            day0() + 10 * 3_600_000,
            false,
            true,
            vec!["member@example.com".to_string()],
        )
        .unwrap();
    let query = SearchQuery {
        text: "Confidential Merger Review".to_string(),
        ..Default::default()
    };
    let found = rig.domain.search(&member, &query).unwrap();
    assert!(found
        .results
        .iter()
        .any(|r| r.item.title.contains("Confidential")));
    let not_found = rig.domain.search(&outsider, &query).unwrap();
    assert!(not_found
        .results
        .iter()
        .all(|r| !r.item.title.contains("Confidential")));
}

#[test]
fn test2_and_22_booking_creates_event_contact_and_company() {
    let rig = rig();
    rig.domain.ensure_crm(&rig.owner_ctx).unwrap();
    let connection = connect_calendar(&rig);
    let link = make_link(&rig, connection.id, BookingLinkKind::Personal, None, vec![]);
    let day = day0();
    let slots = rig.domain.public_booking_slots(link.item_id, day).unwrap();
    assert!(!slots.is_empty());
    assert!(slots.iter().all(|(start, _)| {
        // No schedule details leak: slots are bare intervals.
        *start >= day + 540 * 60_000 && *start < day + 1020 * 60_000
    }));
    let start = day + 600 * 60_000;
    let outcome = rig
        .domain
        .book_slot(link.item_id, start, "Grace Guest", "grace@acme.com", vec![])
        .unwrap();
    assert!(outcome.association_flag.is_none());
    let contact_id = outcome.contact_item_id.expect("contact associated");
    // The contact exists, the company was created by domain, and
    // the event is on both timelines.
    let contact = rig.domain.db_record(contact_id).unwrap().unwrap();
    assert_eq!(
        contact.object_id,
        rig.domain.crm_setup(rig.ws.id).unwrap().contacts_object_id
    );
    let company = rig
        .domain
        .find_company_by_domain(rig.ws.id, "acme.com")
        .unwrap();
    assert!(company.is_some());
    let timeline = rig.domain.crm_timeline(&rig.owner_ctx, contact_id).unwrap();
    assert!(timeline
        .iter()
        .any(|e| e.target_item_id == outcome.event.item_id));
    let company_timeline = rig
        .domain
        .crm_timeline(&rig.owner_ctx, company.unwrap().id)
        .unwrap();
    assert!(company_timeline
        .iter()
        .any(|e| e.target_item_id == outcome.event.item_id));
    assert_eq!(outcome.event.organizer_user_id, Some(rig.owner_ctx.user_id));
}

#[test]
fn test5_booking_rechecks_the_slot_at_commit() {
    let rig = rig();
    let connection = connect_calendar(&rig);
    let link = make_link(&rig, connection.id, BookingLinkKind::Personal, None, vec![]);
    let start = day0() + 600 * 60_000;
    rig.domain
        .book_slot(link.item_id, start, "First", "first@x.com", vec![])
        .unwrap();
    // The same slot is now Busy: refused, with a nearest slot.
    let error = rig
        .domain
        .book_slot(link.item_id, start, "Second", "second@x.com", vec![])
        .unwrap_err();
    assert!(
        error.message().contains("nearest free slot"),
        "{}",
        error.message()
    );
    // The adjacent slot still books.
    let next = rig
        .domain
        .book_slot(
            link.item_id,
            start + 3_600_000,
            "Second",
            "second@x.com",
            vec![],
        )
        .unwrap();
    assert_eq!(next.event.start_ms, start + 3_600_000);
}

#[test]
fn test12_a_failed_crm_association_is_flagged_not_fatal() {
    let rig = rig();
    // No CRM setup in this workspace: association cannot run.
    let connection = connect_calendar(&rig);
    let link = make_link(&rig, connection.id, BookingLinkKind::Personal, None, vec![]);
    let outcome = rig
        .domain
        .book_slot(
            link.item_id,
            day0() + 600 * 60_000,
            "Solo",
            "solo@x.com",
            vec![],
        )
        .unwrap();
    assert!(outcome.contact_item_id.is_none());
    assert!(outcome.association_flag.is_some());
    assert!(outcome.event.association_flag.is_some());
}

#[test]
fn test15_a_team_link_books_onto_the_assigned_member() {
    let rig = rig();
    let member = add_member(&rig, "member@example.com", "Member");
    let connection = connect_calendar(&rig);
    let link = make_link(
        &rig,
        connection.id,
        BookingLinkKind::Team,
        Some(member.user_id),
        vec![],
    );
    let outcome = rig
        .domain
        .book_slot(
            link.item_id,
            day0() + 600 * 60_000,
            "Guest",
            "g@x.com",
            vec![],
        )
        .unwrap();
    assert_eq!(outcome.event.organizer_user_id, Some(member.user_id));
}

#[test]
fn test16_a_paused_link_shows_no_slots_and_takes_no_bookings() {
    let rig = rig();
    let connection = connect_calendar(&rig);
    let link = make_link(&rig, connection.id, BookingLinkKind::Personal, None, vec![]);
    rig.domain
        .set_booking_link_paused(&rig.owner_ctx, link.item_id, true)
        .unwrap();
    assert!(rig
        .domain
        .public_booking_slots(link.item_id, day0())
        .unwrap()
        .is_empty());
    assert!(rig
        .domain
        .book_slot(
            link.item_id,
            day0() + 600 * 60_000,
            "Guest",
            "g@x.com",
            vec![]
        )
        .is_err());
}

#[test]
fn test17_booking_pauses_while_the_host_calendar_is_disconnected() {
    let rig = rig();
    let connection = connect_calendar(&rig);
    let link = make_link(&rig, connection.id, BookingLinkKind::Personal, None, vec![]);
    let booked = rig
        .domain
        .book_slot(
            link.item_id,
            day0() + 600 * 60_000,
            "Early",
            "early@x.com",
            vec![],
        )
        .unwrap();
    rig.domain
        .disconnect_provider(&rig.owner_ctx, connection.id, Some(&rig.provider))
        .unwrap();
    // The link still resolves, but slots fail honestly and no
    // booking is created; the existing booking is untouched.
    assert!(rig
        .domain
        .public_booking_slots(link.item_id, day0())
        .is_err());
    assert!(rig
        .domain
        .book_slot(
            link.item_id,
            day0() + 660 * 60_000,
            "Late",
            "late@x.com",
            vec![]
        )
        .is_err());
    let event = rig
        .domain
        .calendar_event(booked.event.item_id)
        .unwrap()
        .unwrap();
    assert_eq!(
        event.state,
        intendant_core_domain::calendar::CalendarEventState::Active
    );
}

#[test]
fn test21_missing_a_required_answer_rejects_the_whole_booking() {
    let rig = rig();
    let connection = connect_calendar(&rig);
    let link = make_link(
        &rig,
        connection.id,
        BookingLinkKind::Personal,
        None,
        vec![BookingQuestion {
            id: "goal".to_string(),
            label: "What is the goal?".to_string(),
            required: true,
        }],
    );
    assert!(rig
        .domain
        .book_slot(
            link.item_id,
            day0() + 600 * 60_000,
            "Guest",
            "g@x.com",
            vec![]
        )
        .is_err());
    let outcome = rig
        .domain
        .book_slot(
            link.item_id,
            day0() + 600 * 60_000,
            "Guest",
            "g@x.com",
            vec![("goal".to_string(), "growth".to_string())],
        )
        .unwrap();
    assert_eq!(outcome.event.start_ms, day0() + 600 * 60_000);
}

#[test]
fn test_booking_link_expiry_is_the_owners_choice() {
    let rig = rig();
    let connection = connect_calendar(&rig);
    let link = make_link(&rig, connection.id, BookingLinkKind::Personal, None, vec![]);
    // No expiry by default (entry 134).
    let stored = rig.domain.booking_link(link.item_id).unwrap().unwrap();
    assert!(stored.expires_at.is_none());
    rig.domain
        .set_booking_link_expiry(&rig.owner_ctx, link.item_id, Some(T0 - 1))
        .unwrap();
    assert!(rig
        .domain
        .public_booking_slots(link.item_id, day0())
        .unwrap()
        .is_empty());
}

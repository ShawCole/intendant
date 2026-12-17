//! Phase E item 34: the tz database against known zone
//! behaviour (expected values cross-checked against
//! Python's zoneinfo on the same tzdata).

use intendant_core_domain::tz;

const JAN_15_2026_NOON_UTC: i64 = 1_768_478_400_000;
const JUL_15_2026_NOON_UTC: i64 = 1_784_116_800_000;

#[test]
fn offsets_follow_dst() {
    assert_eq!(
        tz::offset_minutes_at("America/New_York", JAN_15_2026_NOON_UTC),
        Some(-300)
    );
    assert_eq!(
        tz::offset_minutes_at("America/New_York", JUL_15_2026_NOON_UTC),
        Some(-240)
    );
    // Cancun: no DST at all.
    assert_eq!(
        tz::offset_minutes_at("America/Cancun", JAN_15_2026_NOON_UTC),
        Some(-300)
    );
    assert_eq!(
        tz::offset_minutes_at("America/Cancun", JUL_15_2026_NOON_UTC),
        Some(-300)
    );
    // Sydney: southern hemisphere, inverted seasons.
    assert_eq!(
        tz::offset_minutes_at("Australia/Sydney", JAN_15_2026_NOON_UTC),
        Some(660)
    );
    assert_eq!(
        tz::offset_minutes_at("Australia/Sydney", JUL_15_2026_NOON_UTC),
        Some(600)
    );
    assert_eq!(tz::offset_minutes_at("UTC", JAN_15_2026_NOON_UTC), Some(0));
    assert_eq!(
        tz::offset_minutes_at("Nowhere/Special", JAN_15_2026_NOON_UTC),
        None
    );
    assert_eq!(tz::offset_minutes_at("../etc/passwd", 0), None);
}

#[test]
fn local_midnights() {
    // 2026-07-01 in New York begins at 04:00 UTC (EDT).
    assert_eq!(
        tz::local_midnight_utc_ms("America/New_York", 2026, 7, 1),
        Some(1_782_878_400_000)
    );
    // 2026-01-15 in Sydney begins at 13:00 UTC the day
    // before (AEDT, +11).
    assert_eq!(
        tz::local_midnight_utc_ms("Australia/Sydney", 2026, 1, 15),
        Some(1_768_395_600_000)
    );
    assert_eq!(
        tz::local_midnight_utc_ms("UTC", 2026, 1, 15),
        Some(1_768_435_200_000)
    );
}

#[test]
fn gap_and_overlap_resolution() {
    let ny = tz::load_zone("America/New_York").expect("zone loads");
    // Spring forward 2026-03-08: 02:30 never happens; the
    // post-gap offset (EDT, -4) applies.
    let gap_wall_as_utc = 1_772_937_000_000;
    assert_eq!(
        tz::local_to_utc_ms(&ny, gap_wall_as_utc),
        gap_wall_as_utc + 240 * 60_000
    );
    // Fall back 2026-11-01: 01:30 happens twice; the
    // first occurrence (EDT, -4) wins.
    let overlap_wall_as_utc = 1_793_496_600_000;
    assert_eq!(
        tz::local_to_utc_ms(&ny, overlap_wall_as_utc),
        1_793_511_000_000
    );
}

#[test]
fn rendering_and_civil_math() {
    assert_eq!(
        tz::render_in_zone(JUL_15_2026_NOON_UTC, "America/New_York").as_deref(),
        Some("08:00")
    );
    assert_eq!(
        intendant_core_domain::calendar::render_wall_clock_in_zone(
            JUL_15_2026_NOON_UTC,
            "Australia/Sydney"
        )
        .as_deref(),
        Some("22:00")
    );
    let (y, m, d, hh, mm, _) = tz::civil_from_ms(JUL_15_2026_NOON_UTC);
    assert_eq!((y, m, d, hh, mm), (2026, 7, 15, 12, 0));
    // 2026-07-15 is a Wednesday (3).
    assert_eq!(tz::weekday_from_days(tz::days_from_civil(2026, 7, 15)), 3);
}

//! A real time-zone database for the domain (Phase E,
//! item 34): IANA zones read from the system zoneinfo
//! directory as TZif files, parsed once and cached.
//! Replaces fixed-offset reasoning wherever a zone is
//! what the user actually means — booking windows,
//! imported local times, wall-clock rendering — so
//! behaviour stays correct across DST transitions.
//!
//! Stated limits: the POSIX TZ footer string is not
//! evaluated, so instants beyond a file's last recorded
//! transition keep that transition's offset (modern
//! tzdata records transitions decades out; a booking or
//! an import never reaches there). In a spring-forward
//! gap, a nonexistent wall time resolves with the
//! post-gap offset; in a fall-back overlap, an ambiguous
//! wall time resolves to its first occurrence.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TtInfo {
    offset_seconds: i32,
    is_dst: bool,
}

#[derive(Debug, Clone)]
pub struct Zone {
    pub name: String,
    /// (transition instant in UTC seconds, type index),
    /// sorted by instant.
    transitions: Vec<(i64, usize)>,
    types: Vec<TtInfo>,
    initial_type: usize,
}

fn be_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn be_i32(bytes: &[u8], at: usize) -> i32 {
    be_u32(bytes, at) as i32
}

fn be_i64(bytes: &[u8], at: usize) -> i64 {
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&bytes[at..at + 8]);
    i64::from_be_bytes(buf)
}

struct Header {
    timecnt: usize,
    typecnt: usize,
    charcnt: usize,
    leapcnt: usize,
    isstdcnt: usize,
    isutcnt: usize,
}

fn read_header(bytes: &[u8], at: usize) -> Option<Header> {
    if bytes.len() < at + 44 || &bytes[at..at + 4] != b"TZif" {
        return None;
    }
    Some(Header {
        isutcnt: be_u32(bytes, at + 20) as usize,
        isstdcnt: be_u32(bytes, at + 24) as usize,
        leapcnt: be_u32(bytes, at + 28) as usize,
        timecnt: be_u32(bytes, at + 32) as usize,
        typecnt: be_u32(bytes, at + 36) as usize,
        charcnt: be_u32(bytes, at + 40) as usize,
    })
}

fn parse_tzif(name: &str, bytes: &[u8]) -> Option<Zone> {
    let version = if bytes.len() > 4 { bytes[4] } else { 0 };
    let first = read_header(bytes, 0)?;
    // The v1 block, used directly for v1 files and skipped
    // for v2+ (whose second block carries 64-bit times).
    let v1_block = first.timecnt * 4
        + first.timecnt
        + first.typecnt * 6
        + first.charcnt
        + first.leapcnt * 8
        + first.isstdcnt
        + first.isutcnt;
    let (header, mut cursor, wide) = if version >= b'2' {
        let second_at = 44 + v1_block;
        let second = read_header(bytes, second_at)?;
        (second, second_at + 44, true)
    } else {
        (first, 44, false)
    };
    let mut transitions = Vec::with_capacity(header.timecnt);
    if wide {
        for _ in 0..header.timecnt {
            transitions.push(be_i64(bytes, cursor));
            cursor += 8;
        }
    } else {
        for _ in 0..header.timecnt {
            transitions.push(be_i32(bytes, cursor) as i64);
            cursor += 4;
        }
    }
    let mut indices = Vec::with_capacity(header.timecnt);
    for _ in 0..header.timecnt {
        indices.push(*bytes.get(cursor)? as usize);
        cursor += 1;
    }
    let mut types = Vec::with_capacity(header.typecnt);
    for _ in 0..header.typecnt {
        let offset = be_i32(bytes, cursor);
        let is_dst = *bytes.get(cursor + 4)? != 0;
        types.push(TtInfo {
            offset_seconds: offset,
            is_dst,
        });
        cursor += 6;
    }
    if types.is_empty() {
        types.push(TtInfo {
            offset_seconds: 0,
            is_dst: false,
        });
    }
    let initial_type = types.iter().position(|t| !t.is_dst).unwrap_or(0);
    let transitions: Vec<(i64, usize)> = transitions
        .into_iter()
        .zip(indices)
        .map(|(at, idx)| (at, idx.min(types.len() - 1)))
        .collect();
    Some(Zone {
        name: name.to_string(),
        transitions,
        types,
        initial_type,
    })
}

pub fn zone_dir() -> PathBuf {
    match std::env::var("TZDIR") {
        Ok(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from("/usr/share/zoneinfo"),
    }
}

fn valid_zone_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.split('/').any(|part| part == ".." || part.is_empty())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.' | '+'))
}

static CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<Zone>>>>> = OnceLock::new();

/// Load (and cache) a zone by IANA name, e.g.
/// "America/New_York". "UTC" always loads. None when the
/// name is invalid or no such zone exists.
pub fn load_zone(name: &str) -> Option<Arc<Zone>> {
    if name == "UTC" || name == "Etc/UTC" {
        return Some(Arc::new(Zone {
            name: "UTC".to_string(),
            transitions: Vec::new(),
            types: vec![TtInfo {
                offset_seconds: 0,
                is_dst: false,
            }],
            initial_type: 0,
        }));
    }
    if !valid_zone_name(name) {
        return None;
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().unwrap().get(name) {
        return hit.clone();
    }
    let loaded = std::fs::read(zone_dir().join(name))
        .ok()
        .and_then(|bytes| parse_tzif(name, &bytes))
        .map(Arc::new);
    cache
        .lock()
        .unwrap()
        .insert(name.to_string(), loaded.clone());
    loaded
}

/// The zone's UTC offset, in seconds, at an instant.
pub fn offset_seconds_at(zone: &Zone, utc_ms: i64) -> i64 {
    let secs = utc_ms.div_euclid(1000);
    let idx = match zone.transitions.binary_search_by(|(at, _)| at.cmp(&secs)) {
        Ok(i) => zone.transitions[i].1,
        Err(0) => zone.initial_type,
        Err(i) => zone.transitions[i - 1].1,
    };
    zone.types[idx].offset_seconds as i64
}

/// Convenience: offset minutes for a zone named at call
/// time; None when the zone does not exist.
pub fn offset_minutes_at(zone_name: &str, utc_ms: i64) -> Option<i64> {
    let zone = load_zone(zone_name)?;
    Some(offset_seconds_at(&zone, utc_ms) / 60)
}

// ------------------------------------------------------------ civil time

/// Days since the epoch for a civil date (Howard
/// Hinnant's algorithm).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The civil date for a day count since the epoch.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// (year, month, day, hour, minute, second) of an
/// instant read as UTC.
pub fn civil_from_ms(ms: i64) -> (i64, u32, u32, i64, i64, i64) {
    let days = ms.div_euclid(86_400_000);
    let rest = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    (
        y,
        m,
        d,
        rest / 3_600_000,
        (rest % 3_600_000) / 60_000,
        (rest % 60_000) / 1000,
    )
}

/// Weekday of a day count: 0 = Sunday .. 6 = Saturday.
pub fn weekday_from_days(days: i64) -> u8 {
    (days + 4).rem_euclid(7) as u8
}

/// The UTC instant of a wall-clock time in a zone.
/// `local_ms` is the wall time expressed as if it were
/// UTC milliseconds. Gap and overlap resolution follow
/// the module note.
pub fn local_to_utc_ms(zone: &Zone, local_ms: i64) -> i64 {
    let local_secs = local_ms.div_euclid(1000);
    // Candidate offsets: every type in force within two
    // days of the wall time, read as UTC.
    let mut candidates: Vec<i64> = Vec::new();
    let probe = |at_ms: i64, candidates: &mut Vec<i64>| {
        let offset = offset_seconds_at(zone, at_ms);
        if !candidates.contains(&offset) {
            candidates.push(offset);
        }
    };
    probe(local_ms - 172_800_000, &mut candidates);
    probe(local_ms, &mut candidates);
    probe(local_ms + 172_800_000, &mut candidates);
    for (at, _) in &zone.transitions {
        let at_ms = at * 1000;
        if (local_ms - 172_800_000..=local_ms + 172_800_000).contains(&at_ms) {
            probe(at_ms - 1000, &mut candidates);
            probe(at_ms + 1000, &mut candidates);
        }
    }
    let mut matches: Vec<i64> = candidates
        .iter()
        .map(|offset| local_ms - offset * 1000)
        .filter(|utc| offset_seconds_at(zone, *utc) * 1000 == local_ms - utc)
        .collect();
    matches.sort_unstable();
    if let Some(first) = matches.first() {
        return *first;
    }
    // Gap: the wall time sits inside a forward jump. Use
    // the offset in force just after the jump.
    for (at, type_idx) in &zone.transitions {
        let after = zone.types[*type_idx].offset_seconds as i64;
        let before = offset_seconds_at(zone, at * 1000 - 1000);
        if after > before {
            let gap_start_local = at + before;
            let gap_end_local = at + after;
            if local_secs >= gap_start_local && local_secs < gap_end_local {
                return local_ms - after * 1000;
            }
        }
    }
    local_ms - offset_seconds_at(zone, local_ms) * 1000
}

/// The UTC instant of local midnight on a civil date in
/// a zone; None when the zone does not exist.
pub fn local_midnight_utc_ms(zone_name: &str, y: i64, m: u32, d: u32) -> Option<i64> {
    let zone = load_zone(zone_name)?;
    let local_ms = days_from_civil(y, m, d) * 86_400_000;
    Some(local_to_utc_ms(&zone, local_ms))
}

/// "HH:MM" wall-clock rendering of an instant in a
/// zone; None when the zone does not exist.
pub fn render_in_zone(utc_ms: i64, zone_name: &str) -> Option<String> {
    let zone = load_zone(zone_name)?;
    let shifted = utc_ms + offset_seconds_at(&zone, utc_ms) * 1000;
    let day = shifted.rem_euclid(86_400_000);
    Some(format!(
        "{:02}:{:02}",
        day / 3_600_000,
        (day % 3_600_000) / 60_000
    ))
}

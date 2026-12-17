//! WP16 — Calendar and booking (specification pass S17).
//!
//! Connected Calendars mirror through WP14 streams; the provider
//! is the authority for its events — a concurrent provider change
//! wins over an organiser's in-flight edit, and the organiser is
//! told their edit was superseded. Availability is the union of
//! Busy intervals across all of a member's Connected Calendars:
//! all-day Events block their whole day regardless of any
//! free/busy marking; timed Events marked free do not block.
//! Free/Busy shown to teammates is intervals only — never titles,
//! attendees, or descriptions. Events are Items; attendees hold
//! Viewer standing on the Item, so a non-attendee cannot find an
//! Event by its exact title in search (the search surface filters
//! by access before ranking).
//!
//! Booking Links publish Free slots only. A booking re-checks the
//! slot at commit; when the host calendar is disconnected the
//! page loads but slots and submissions fail honestly as
//! unavailable, and no booking is created (observation).

use crate::coll;
use crate::syncprov::{ConnectionState, ProviderChange, ProviderConnection, ProviderKind};
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../../apps/ui/src/api-types.ts",
        rename_all = "snake_case"
    )
)]
pub enum AttendeeResponse {
    Pending,
    Accepted,
    Declined,
    Tentative,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct EventAttendee {
    pub email: String,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub user_id: Option<crate::Id>,
    pub response: AttendeeResponse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../../apps/ui/src/api-types.ts",
        rename_all = "snake_case"
    )
)]
pub enum CalendarEventState {
    Active,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CalendarEventRec {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub item_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub connection_id: Option<crate::Id>,
    pub provider_event_id: Option<String>,
    pub calendar_external_id: String,
    pub title: String,
    pub description: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub start_ms: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub end_ms: i64,
    pub all_day: bool,
    /// False when the event is marked free: it does not block
    /// availability (unless it is all-day).
    pub busy: bool,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub organizer_user_id: Option<crate::Id>,
    pub organizer_email: String,
    pub attendees: Vec<EventAttendee>,
    pub state: CalendarEventState,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub version: u64,
    /// Set on a moved occurrence: the series it belongs to and the
    /// occurrence's original start.
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub series_item_id: Option<crate::Id>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub occurrence_start_ms: Option<i64>,
    /// A booking side effect that failed (CRM association) is
    /// flagged here for manual repair; the booking itself stands.
    pub association_flag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct BookingQuestion {
    pub id: String,
    pub label: String,
    pub required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../../apps/ui/src/api-types.ts",
        rename_all = "snake_case"
    )
)]
pub enum BookingLinkKind {
    Personal,
    Team,
}

fn default_link_timezone() -> String {
    "UTC".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct BookingLinkRec {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub item_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub owner_user_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub connection_id: crate::Id,
    pub kind: BookingLinkKind,
    /// For a Team link, the member the booking is assigned to
    /// (who becomes the event's organiser).
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub assigned_member_id: Option<crate::Id>,
    pub title: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub duration_minutes: i64,
    /// The host's IANA time zone (Phase E item 34). The
    /// bookable window below is wall-clock in this zone;
    /// links created before zones existed read "UTC",
    /// which reproduces their original behaviour exactly.
    #[serde(default = "default_link_timezone")]
    pub timezone: String,
    /// Bookable window within a day, minutes from midnight
    /// in the link's zone.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub window_start_minute: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub window_end_minute: i64,
    /// Weekdays the link books on, 0 = Sunday .. 6 = Saturday.
    pub weekdays: Vec<u8>,
    pub paused: bool,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub expires_at: Option<i64>,
    pub questions: Vec<BookingQuestion>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct BookingOutcome {
    pub event: CalendarEventRec,
    /// The CRM contact the guest was matched or created as, when
    /// association succeeded.
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub contact_item_id: Option<crate::Id>,
    /// Set when association failed and was flagged for manual
    /// repair instead of blocking the booking.
    pub association_flag: Option<String>,
}

const DAY_MS: i64 = 86_400_000;

pub fn weekday_of(ms: i64) -> u8 {
    let days = ms.div_euclid(DAY_MS);
    (days + 4).rem_euclid(7) as u8
}

pub fn day_start_of(ms: i64) -> i64 {
    ms.div_euclid(DAY_MS) * DAY_MS
}

/// Render an absolute instant as a wall-clock time under a UTC
/// offset (minutes). The instant never changes; only the
/// rendering follows the zone.
pub fn render_wall_clock(ms: i64, utc_offset_minutes: i64) -> String {
    let shifted = ms + utc_offset_minutes * 60_000;
    let day = shifted.rem_euclid(DAY_MS);
    let hour = day / 3_600_000;
    let minute = (day % 3_600_000) / 60_000;
    format!("{hour:02}:{minute:02}")
}

/// Render an instant as a wall-clock time in a named
/// IANA zone (Phase E item 34: the real tz database, not
/// a fixed offset). None when the zone does not exist.
pub fn render_wall_clock_in_zone(ms: i64, zone_name: &str) -> Option<String> {
    crate::tz::render_in_zone(ms, zone_name)
}

impl<S: Store + BlobStore> Domain<S> {
    fn save_event(&self, event: &CalendarEventRec) -> DomainResult<()> {
        self.save(coll::CALENDAR_EVENTS, &event.item_id.to_hex(), event)
    }

    pub fn calendar_event(
        &self,
        event_item_id: crate::Id,
    ) -> DomainResult<Option<CalendarEventRec>> {
        self.load(coll::CALENDAR_EVENTS, &event_item_id.to_hex())
    }

    fn event_by_provider(
        &self,
        connection_id: crate::Id,
        provider_event_id: &str,
    ) -> DomainResult<Option<CalendarEventRec>> {
        Ok(self
            .scan::<CalendarEventRec>(coll::CALENDAR_EVENTS, "")?
            .into_iter()
            .find(|e| {
                e.connection_id == Some(connection_id)
                    && e.provider_event_id.as_deref() == Some(provider_event_id)
            }))
    }

    fn user_id_for_email(
        &self,
        workspace_id: crate::Id,
        email: &str,
    ) -> DomainResult<Option<crate::Id>> {
        // Resolve through workspace memberships' user records.
        for membership in self.active_memberships(workspace_id)? {
            if let Some(user) = self.user_by_id(membership.user_id)? {
                if user.email.eq_ignore_ascii_case(email) {
                    return Ok(Some(membership.user_id));
                }
            }
        }
        Ok(None)
    }

    fn grant_attendee_access(
        &self,
        ctx: &ActorContext,
        event: &CalendarEventRec,
    ) -> DomainResult<()> {
        for attendee in &event.attendees {
            if let Some(user_id) = attendee.user_id {
                if user_id != ctx.user_id {
                    let _ =
                        self.grant_access(ctx, event.item_id, user_id, crate::AccessLevel::Viewer);
                }
            }
        }
        Ok(())
    }

    /// Apply one calendar change from a provider (WP14 dispatch).
    /// The provider's version wins: a change with a newer version
    /// replaces the mirrored event wholesale.
    pub fn ingest_calendar_change(
        &self,
        ctx: &ActorContext,
        connection: &ProviderConnection,
        change: &ProviderChange,
    ) -> DomainResult<()> {
        let payload = &change.payload;
        let provider_event_id = if change.external_id.is_empty() {
            payload
                .get("event_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        } else {
            change.external_id.clone()
        };
        let version = payload
            .get("version")
            .and_then(|v| v.as_u64())
            .unwrap_or(change.version);
        let get_str = |key: &str| {
            payload
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let organizer_email = get_str("organizer_email");
        let organizer_user_id = self.user_id_for_email(ctx.workspace_id, &organizer_email)?;
        let mut attendees: Vec<EventAttendee> = Vec::new();
        if let Some(list) = payload.get("attendees").and_then(|v| v.as_array()) {
            for entry in list {
                let email = entry
                    .get("email")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let response = match entry.get("response").and_then(|v| v.as_str()) {
                    Some("accepted") => AttendeeResponse::Accepted,
                    Some("declined") => AttendeeResponse::Declined,
                    Some("tentative") => AttendeeResponse::Tentative,
                    _ => AttendeeResponse::Pending,
                };
                let user_id = self.user_id_for_email(ctx.workspace_id, &email)?;
                attendees.push(EventAttendee {
                    email,
                    user_id,
                    response,
                });
            }
        }
        let cancelled = payload
            .get("cancelled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let fields = CalendarEventRec {
            item_id: crate::Id(0),
            workspace_id: ctx.workspace_id,
            connection_id: Some(connection.id),
            provider_event_id: Some(provider_event_id.clone()),
            calendar_external_id: change.external_object_id.clone(),
            title: get_str("title"),
            description: get_str("description"),
            start_ms: payload
                .get("start_at")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
            end_ms: payload.get("end_at").and_then(|v| v.as_i64()).unwrap_or(0),
            all_day: payload
                .get("all_day")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            busy: !payload
                .get("free")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            organizer_user_id,
            organizer_email,
            attendees,
            state: if cancelled {
                CalendarEventState::Cancelled
            } else {
                CalendarEventState::Active
            },
            version,
            series_item_id: None,
            occurrence_start_ms: None,
            association_flag: None,
        };
        match self.event_by_provider(connection.id, &provider_event_id)? {
            Some(mut existing) => {
                if version < existing.version {
                    return Ok(());
                }
                let item_id = existing.item_id;
                existing = CalendarEventRec { item_id, ..fields };
                self.save_event(&existing)?;
                self.grant_attendee_access(ctx, &existing)?;
                Ok(())
            }
            None => {
                let item = self.create_item(ctx, "CalendarEvent", &fields.title)?;
                let event = CalendarEventRec {
                    item_id: item.id,
                    ..fields
                };
                self.save_event(&event)?;
                self.grant_attendee_access(ctx, &event)?;
                Ok(())
            }
        }
    }

    /// Create a workspace-native event (no provider connection).
    #[allow(clippy::too_many_arguments)]
    pub fn create_event(
        &self,
        ctx: &ActorContext,
        title: &str,
        start_ms: i64,
        end_ms: i64,
        all_day: bool,
        busy: bool,
        attendee_emails: Vec<String>,
    ) -> DomainResult<CalendarEventRec> {
        let item = self.create_item(ctx, "CalendarEvent", title)?;
        let mut attendees = Vec::new();
        for email in attendee_emails {
            let user_id = self.user_id_for_email(ctx.workspace_id, &email)?;
            attendees.push(EventAttendee {
                email,
                user_id,
                response: AttendeeResponse::Pending,
            });
        }
        let organizer_email = self
            .user_by_id(ctx.user_id)?
            .map(|u| u.email)
            .unwrap_or_default();
        let event = CalendarEventRec {
            item_id: item.id,
            workspace_id: ctx.workspace_id,
            connection_id: None,
            provider_event_id: None,
            calendar_external_id: String::new(),
            title: title.to_string(),
            description: String::new(),
            start_ms,
            end_ms,
            all_day,
            busy,
            organizer_user_id: Some(ctx.user_id),
            organizer_email,
            attendees,
            state: CalendarEventState::Active,
            version: 1,
            series_item_id: None,
            occurrence_start_ms: None,
            association_flag: None,
        };
        self.save_event(&event)?;
        self.grant_attendee_access(ctx, &event)?;
        Ok(event)
    }

    /// Edit an event. Only the organiser edits time and attendees;
    /// for a connected event the edit carries the version it was
    /// based on — a newer provider version means the edit is
    /// superseded and refused, with the provider's state standing.
    pub fn edit_event(
        &self,
        ctx: &ActorContext,
        event_item_id: crate::Id,
        base_version: u64,
        new_start_ms: Option<i64>,
        new_end_ms: Option<i64>,
        new_title: Option<String>,
    ) -> DomainResult<CalendarEventRec> {
        let _guard = self.write_guard();
        let mut event = self
            .calendar_event(event_item_id)?
            .ok_or_else(|| DomainError::not_found("event not found"))?;
        if event.organizer_user_id != Some(ctx.user_id) {
            return Err(DomainError::unauthorised(
                "only the organiser may edit an event's time or attendees",
            ));
        }
        if event.connection_id.is_some() && base_version < event.version {
            return Err(DomainError::conflict(
                "the provider's newer version superseded this edit; the provider's state stands",
            ));
        }
        if let Some(start) = new_start_ms {
            event.start_ms = start;
        }
        if let Some(end) = new_end_ms {
            event.end_ms = end;
        }
        if let Some(title) = new_title {
            event.title = title;
        }
        event.version += 1;
        self.save_event(&event)?;
        Ok(event)
    }

    /// An attendee changes only their own Response. A response
    /// concurrent with cancellation is recorded against the
    /// Cancelled Event; it does not resurrect it.
    pub fn respond_to_event(
        &self,
        ctx: &ActorContext,
        event_item_id: crate::Id,
        response: AttendeeResponse,
    ) -> DomainResult<CalendarEventRec> {
        let _guard = self.write_guard();
        let mut event = self
            .calendar_event(event_item_id)?
            .ok_or_else(|| DomainError::not_found("event not found"))?;
        let position = event
            .attendees
            .iter()
            .position(|a| a.user_id == Some(ctx.user_id))
            .ok_or_else(|| DomainError::unauthorised("only an attendee may respond"))?;
        event.attendees[position].response = response;
        self.save_event(&event)?;
        Ok(event)
    }

    pub fn cancel_event(
        &self,
        ctx: &ActorContext,
        event_item_id: crate::Id,
    ) -> DomainResult<CalendarEventRec> {
        let _guard = self.write_guard();
        let mut event = self
            .calendar_event(event_item_id)?
            .ok_or_else(|| DomainError::not_found("event not found"))?;
        if event.organizer_user_id != Some(ctx.user_id) {
            return Err(DomainError::unauthorised("only the organiser may cancel"));
        }
        event.state = CalendarEventState::Cancelled;
        self.save_event(&event)?;
        Ok(event)
    }

    /// Move one occurrence of a recurring series: the override is
    /// its own event carrying the series reference; the series
    /// itself is intact.
    pub fn move_occurrence(
        &self,
        ctx: &ActorContext,
        series_item_id: crate::Id,
        occurrence_start_ms: i64,
        new_start_ms: i64,
        new_end_ms: i64,
    ) -> DomainResult<CalendarEventRec> {
        let series = self
            .calendar_event(series_item_id)?
            .ok_or_else(|| DomainError::not_found("series not found"))?;
        if series.organizer_user_id != Some(ctx.user_id) {
            return Err(DomainError::unauthorised(
                "only the organiser may move an occurrence",
            ));
        }
        let item = self.create_item(ctx, "CalendarEvent", &series.title)?;
        let event = CalendarEventRec {
            item_id: item.id,
            provider_event_id: None,
            start_ms: new_start_ms,
            end_ms: new_end_ms,
            series_item_id: Some(series_item_id),
            occurrence_start_ms: Some(occurrence_start_ms),
            version: 1,
            ..series
        };
        self.save_event(&event)?;
        Ok(event)
    }

    /// The member's events in a range (their connected calendars
    /// plus workspace-native events they organise or attend).
    pub fn member_events(
        &self,
        workspace_id: crate::Id,
        member_user_id: crate::Id,
        range_start: i64,
        range_end: i64,
    ) -> DomainResult<Vec<CalendarEventRec>> {
        let mut out = Vec::new();
        for event in self.scan::<CalendarEventRec>(coll::CALENDAR_EVENTS, "")? {
            if event.workspace_id != workspace_id || event.state != CalendarEventState::Active {
                continue;
            }
            if event.end_ms <= range_start || event.start_ms >= range_end {
                continue;
            }
            let involved = event.organizer_user_id == Some(member_user_id)
                || event.attendees.iter().any(|a| {
                    a.user_id == Some(member_user_id) && a.response != AttendeeResponse::Declined
                });
            if !involved {
                continue;
            }
            if let Some(connection_id) = event.connection_id {
                if let Some(connection) = self.provider_connection(connection_id)? {
                    if connection.state != ConnectionState::Connected {
                        continue;
                    }
                }
            }
            out.push(event);
        }
        out.sort_by_key(|e| e.start_ms);
        Ok(out)
    }

    /// Busy intervals for a member over a range: the union across
    /// their Connected Calendars. All-day events block whole days;
    /// free-marked timed events do not block.
    pub fn availability(
        &self,
        workspace_id: crate::Id,
        member_user_id: crate::Id,
        range_start: i64,
        range_end: i64,
    ) -> DomainResult<Vec<(i64, i64)>> {
        let mut intervals: Vec<(i64, i64)> = Vec::new();
        for event in self.member_events(workspace_id, member_user_id, range_start, range_end)? {
            if event.all_day {
                let mut day = day_start_of(event.start_ms);
                let last = day_start_of(event.end_ms.saturating_sub(1));
                while day <= last {
                    intervals.push((day, day + DAY_MS));
                    day += DAY_MS;
                }
            } else if event.busy {
                intervals.push((event.start_ms.max(range_start), event.end_ms.min(range_end)));
            }
        }
        intervals.sort();
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (start, end) in intervals {
            if let Some(last) = merged.last_mut() {
                if start <= last.1 {
                    last.1 = last.1.max(end);
                    continue;
                }
            }
            merged.push((start, end));
        }
        Ok(merged)
    }

    /// Free/Busy for a teammate: intervals only. No titles,
    /// attendees, or descriptions cross this surface.
    pub fn free_busy(
        &self,
        ctx: &ActorContext,
        member_user_id: crate::Id,
        range_start: i64,
        range_end: i64,
    ) -> DomainResult<Vec<(i64, i64)>> {
        if self
            .active_membership(ctx.workspace_id, member_user_id)?
            .is_none()
        {
            return Err(DomainError::not_found("member not found"));
        }
        self.availability(ctx.workspace_id, member_user_id, range_start, range_end)
    }

    // ------------------------------------------------------------ booking

    fn save_link(&self, link: &BookingLinkRec) -> DomainResult<()> {
        self.save(coll::BOOKING_LINKS, &link.item_id.to_hex(), link)
    }

    pub fn booking_link(&self, link_item_id: crate::Id) -> DomainResult<Option<BookingLinkRec>> {
        self.load(coll::BOOKING_LINKS, &link_item_id.to_hex())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_booking_link(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        kind: BookingLinkKind,
        assigned_member_id: Option<crate::Id>,
        title: &str,
        duration_minutes: i64,
        window_start_minute: i64,
        window_end_minute: i64,
        weekdays: Vec<u8>,
        questions: Vec<BookingQuestion>,
        timezone: &str,
    ) -> DomainResult<BookingLinkRec> {
        if crate::tz::load_zone(timezone).is_none() {
            return Err(DomainError::validation(format!(
                "unknown time zone: {timezone}"
            )));
        }
        let connection = self
            .provider_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("calendar connection not found"))?;
        if connection.kind != ProviderKind::Calendar {
            return Err(DomainError::validation(
                "a booking link belongs to a calendar connection",
            ));
        }
        if kind == BookingLinkKind::Team && assigned_member_id.is_none() {
            return Err(DomainError::validation(
                "a team booking link names its assigned member",
            ));
        }
        let item = self.create_item(ctx, "BookingLink", title)?;
        let link = BookingLinkRec {
            item_id: item.id,
            workspace_id: ctx.workspace_id,
            owner_user_id: ctx.user_id,
            connection_id,
            kind,
            assigned_member_id,
            title: title.to_string(),
            duration_minutes,
            timezone: timezone.to_string(),
            window_start_minute,
            window_end_minute,
            weekdays,
            paused: false,
            expires_at: None,
            questions,
        };
        self.save_link(&link)?;
        Ok(link)
    }

    pub fn set_booking_link_paused(
        &self,
        ctx: &ActorContext,
        link_item_id: crate::Id,
        paused: bool,
    ) -> DomainResult<BookingLinkRec> {
        let _guard = self.write_guard();
        let mut link = self
            .booking_link(link_item_id)?
            .ok_or_else(|| DomainError::not_found("booking link not found"))?;
        if link.owner_user_id != ctx.user_id {
            return Err(DomainError::unauthorised(
                "only the link's owner may pause it",
            ));
        }
        link.paused = paused;
        self.save_link(&link)?;
        Ok(link)
    }

    pub fn set_booking_link_expiry(
        &self,
        ctx: &ActorContext,
        link_item_id: crate::Id,
        expires_at: Option<i64>,
    ) -> DomainResult<BookingLinkRec> {
        let _guard = self.write_guard();
        let mut link = self
            .booking_link(link_item_id)?
            .ok_or_else(|| DomainError::not_found("booking link not found"))?;
        if link.owner_user_id != ctx.user_id {
            return Err(DomainError::unauthorised(
                "only the link's owner may set its expiry",
            ));
        }
        link.expires_at = expires_at;
        self.save_link(&link)?;
        Ok(link)
    }

    fn link_host(&self, link: &BookingLinkRec) -> crate::Id {
        match link.kind {
            BookingLinkKind::Personal => link.owner_user_id,
            BookingLinkKind::Team => link.assigned_member_id.unwrap_or(link.owner_user_id),
        }
    }

    fn require_host_calendar_available(
        &self,
        link: &BookingLinkRec,
    ) -> DomainResult<ProviderConnection> {
        let connection = self
            .provider_connection(link.connection_id)?
            .ok_or_else(|| DomainError::not_found("calendar connection not found"))?;
        if connection.state != ConnectionState::Connected {
            return Err(DomainError::ServiceUnavailable(
                "the host calendar is disconnected; booking is unavailable".into(),
            ));
        }
        Ok(connection)
    }

    /// The public slot view for one day: Free slots only, computed
    /// from the host's availability inside the link's window. A
    /// paused or expired link shows no slots; a disconnected host
    /// calendar fails honestly as unavailable.
    pub fn public_booking_slots(
        &self,
        link_item_id: crate::Id,
        day_start_ms: i64,
    ) -> DomainResult<Vec<(i64, i64)>> {
        let link = self
            .booking_link(link_item_id)?
            .ok_or_else(|| DomainError::not_found("booking link not found"))?;
        if link.paused {
            return Ok(Vec::new());
        }
        if let Some(expires) = link.expires_at {
            if self.now() > expires {
                return Ok(Vec::new());
            }
        }
        self.require_host_calendar_available(&link)?;
        // The caller names a calendar date (as the UTC
        // midnight of that date); the host's day is that
        // same date in the link's zone (Phase E item 34).
        // For a "UTC" link this is exactly the old
        // behaviour.
        let zone = crate::tz::load_zone(&link.timezone).ok_or_else(|| {
            DomainError::validation(format!("unknown time zone: {}", link.timezone))
        })?;
        let (y, m, d) = crate::tz::civil_from_days(day_start_ms.div_euclid(DAY_MS));
        if !link
            .weekdays
            .contains(&crate::tz::weekday_from_days(crate::tz::days_from_civil(
                y, m, d,
            )))
        {
            return Ok(Vec::new());
        }
        let day_local =
            crate::tz::local_to_utc_ms(&zone, crate::tz::days_from_civil(y, m, d) * DAY_MS);
        let host = self.link_host(&link);
        let window_start = day_local + link.window_start_minute * 60_000;
        let window_end = day_local + link.window_end_minute * 60_000;
        let busy = self.availability(link.workspace_id, host, window_start, window_end)?;
        let mut free: Vec<(i64, i64)> = Vec::new();
        let mut cursor = window_start;
        for (busy_start, busy_end) in &busy {
            if *busy_start > cursor {
                free.push((cursor, *busy_start));
            }
            cursor = cursor.max(*busy_end);
        }
        if cursor < window_end {
            free.push((cursor, window_end));
        }
        let duration = link.duration_minutes * 60_000;
        let mut slots = Vec::new();
        for (start, end) in free {
            let mut slot_start = start;
            while slot_start + duration <= end {
                slots.push((slot_start, slot_start + duration));
                slot_start += duration;
            }
        }
        Ok(slots)
    }

    /// Book a slot as a guest (no workspace standing). The slot is
    /// re-checked at commit: a slot that went Busy is refused with
    /// the nearest Free slot named. Two guests racing one slot
    /// produce exactly one booking, because the commit re-checks
    /// against committed events. CRM association failure never
    /// blocks the booking; it is flagged for manual repair.
    pub fn book_slot(
        &self,
        link_item_id: crate::Id,
        start_ms: i64,
        guest_name: &str,
        guest_email: &str,
        answers: Vec<(String, String)>,
    ) -> DomainResult<BookingOutcome> {
        let link = self
            .booking_link(link_item_id)?
            .ok_or_else(|| DomainError::not_found("booking link not found"))?;
        if link.paused {
            return Err(DomainError::ServiceUnavailable(
                "the booking link is paused".into(),
            ));
        }
        if let Some(expires) = link.expires_at {
            if self.now() > expires {
                return Err(DomainError::ServiceUnavailable(
                    "the booking link has expired".into(),
                ));
            }
        }
        self.require_host_calendar_available(&link)?;
        crate::foundation::validate_email(guest_email)
            .map_err(|_| DomainError::validation("the guest email address is malformed"))?;
        for question in &link.questions {
            if question.required {
                let answered = answers
                    .iter()
                    .any(|(id, value)| *id == question.id && !value.trim().is_empty());
                if !answered {
                    return Err(DomainError::validation(format!(
                        "required question '{}' is unanswered; the booking is rejected whole",
                        question.label
                    )));
                }
            }
        }
        let day = day_start_of(start_ms);
        let slots = self.public_booking_slots(link_item_id, day)?;
        let end_ms = start_ms + link.duration_minutes * 60_000;
        if !slots.contains(&(start_ms, end_ms)) {
            let nearest = slots
                .iter()
                .min_by_key(|(slot_start, _)| (slot_start - start_ms).abs())
                .map(|(slot_start, _)| *slot_start);
            return Err(DomainError::conflict(match nearest {
                Some(nearest) => {
                    format!("the slot is no longer free; the nearest free slot starts at {nearest}")
                }
                None => "the slot is no longer free and no free slot remains that day".to_string(),
            }));
        }
        let host = self.link_host(&link);
        let host_ctx = self.ctx_for_user(link.workspace_id, host)?;
        let host_email = self.user_by_id(host)?.map(|u| u.email).unwrap_or_default();
        let item = self.create_item(&host_ctx, "CalendarEvent", &link.title)?;
        let mut event = CalendarEventRec {
            item_id: item.id,
            workspace_id: link.workspace_id,
            connection_id: Some(link.connection_id),
            provider_event_id: None,
            calendar_external_id: String::new(),
            title: link.title.clone(),
            description: format!("Booked by {guest_name} <{guest_email}>"),
            start_ms,
            end_ms,
            all_day: false,
            busy: true,
            organizer_user_id: Some(host),
            organizer_email: host_email,
            attendees: vec![EventAttendee {
                email: guest_email.to_string(),
                user_id: None,
                response: AttendeeResponse::Accepted,
            }],
            state: CalendarEventState::Active,
            version: 1,
            series_item_id: None,
            occurrence_start_ms: None,
            association_flag: None,
        };
        self.save_event(&event)?;
        // CRM association: matched or created contact, company by
        // domain, the event on the timeline. Failure is flagged,
        // never fatal.
        let (contact_item_id, association_flag) =
            match self.crm_associate_booking(&host_ctx, guest_name, guest_email, event.item_id) {
                Ok(contact_id) => (Some(contact_id), None),
                Err(error) => (None, Some(error.message().to_string())),
            };
        if let Some(flag) = &association_flag {
            event.association_flag = Some(flag.clone());
            self.save_event(&event)?;
        }
        Ok(BookingOutcome {
            event,
            contact_item_id,
            association_flag,
        })
    }
}

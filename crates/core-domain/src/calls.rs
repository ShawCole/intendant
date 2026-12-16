//! WP29 — Calls, Recording & Transcripts (specification pass S18;
//! M5 build brief WP29, register entries 185–187).
//!
//! A Call is a live session; its durable product is the Call Record,
//! an Item that exists from the Call's start in an in-progress state
//! and receives its artifacts — Recording, then Transcript, then
//! Summary — in that order when the Call ends. Call Sharing is the
//! Record's sharing scope, initialised from the Call's origin
//! (pass rule 2) and adjustable under the standing rule stated in
//! the brief: the starter, and space participants with edit
//! standing, may end a Call for everyone, toggle recording, and
//! adjust sharing. The Summary is editable; the generated original
//! is always retained. Meeting Links are reusable until revoked.
//! Scheduled Calls nobody joins settle into first-class Missed
//! records (brief §3/WP29, governing the pass's UNKNOWN); instant
//! Calls nobody joins produce no record.
//!
//! THE MEDIA BOUNDARY (register entry 185, the M3/M4 honesty
//! pattern): no live media wire exists in this environment. Call
//! signalling, lifecycle, sharing, records, and artifacts are real
//! product behaviour; media transport and transcription sit behind
//! the declared [`CallMediaPort`] in this module, whose shipped
//! counterpart is [`SimulatedCallMedia`]. Every media output
//! carries the provenance string `"simulated"`. No live call is
//! claimed anywhere in this module or its tests.
//!
//! The simulated counterpart's rules, stated plainly:
//! - The media stream is stood in for by `note_utterance`: a test
//!   (or a future adapter) records what a participant said, at what
//!   offset from the Call's start. Transcription turns those
//!   utterances, in offset order, into Segments. A speaker reference
//!   that matches no Call Participant produces an unattributed
//!   Segment — a speaker is never guessed silently (pass rule 4).
//! - The Summary is derived deterministically from the final
//!   Segments: an attendance line naming every participant, plus
//!   every Segment whose text contains "decided" or "agreed"
//!   (case-insensitive), listed as a decision. Nothing else is
//!   inferred.
//! - A per-Call failure flag (`set_fail_transcription`) makes
//!   transcription fail, so the artifact-failure contract (one
//!   artifact's failure never fails the others) is exercisable.

use crate::coll;
use crate::foundation::{new_token, sha256_hex, validate_name};
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

// ------------------------------------------------------------ collections

/// Call session records, keyed by Call identifier.
pub const CALLS: &str = "calls";
/// Call Participant entries, keyed by participant entry identifier.
pub const CALL_PARTICIPANTS: &str = "call_participants";
/// Meeting Link records, keyed by link identifier (token hash only).
pub const MEETING_LINKS: &str = "meeting_links";
/// Transcript derivations, keyed by Call Record Item identifier.
pub const TRANSCRIPTS: &str = "call_transcripts";
/// Bodies of Documents created from Transcripts, keyed by the
/// Document Item identifier. Seam: the S13 Document body store is
/// the document subsystem's own record; this collection holds the
/// transcript text the integration wires into that body.
pub const CALL_DOC_BODIES: &str = "call_document_bodies";

/// The Call Record's Item type name. SEAM (integration): this type
/// is not yet in `Domain::known_item_types`; the parent registers
/// `"CallRecord"` there, after which `create_item` accepts it.
/// Until then every Call creation fails with the substrate's
/// "unregistered item type" validation error, plainly.
pub const CALL_RECORD_ITEM_TYPE: &str = "CallRecord";

/// Provenance carried by every artifact the simulated media
/// counterpart produces.
pub const SIMULATED_PROVENANCE: &str = "simulated";

// ------------------------------------------------------------ records

/// Where a Call came from (pass rule 9: one entity, differing only
/// in origin). `Event` carries the Calendar Event's Item reference
/// only; scheduling facts for an Event-origin Call arrive through
/// `schedule_call`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallOrigin {
    Space { space_id: crate::Id },
    Instant { invitees: Vec<crate::Id> },
    Event { event_id: crate::Id },
    MeetingLink { link_id: crate::Id },
}

/// The Call Record's sharing scope (pass §1.2, Call Sharing). The
/// Record shares as a unit: Recording, Transcript, and Summary are
/// never shared piecemeal (pass rule 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallSharing {
    ParticipantsOnly,
    Space(crate::Id),
    Team,
    PublicLink,
}

impl CallSharing {
    /// Scope-class name for audit entries (classes, not content,
    /// per pass §4.3 step 5).
    pub fn scope_name(&self) -> &'static str {
        match self {
            CallSharing::ParticipantsOnly => "participants_only",
            CallSharing::Space(_) => "space",
            CallSharing::Team => "team",
            CallSharing::PublicLink => "public_link",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallState {
    Scheduled,
    Live,
    Ended,
    Missed,
}

/// Per-artifact production state (pass §5.1). `Removed` is the
/// retention outcome: the artifact existed and retention deleted
/// it, which the Record states plainly rather than rewriting
/// history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArtifactStatus {
    Pending,
    Processing,
    Present,
    Failed,
    NotProduced,
    Removed,
}

/// The generated Summary, distinguished from human-written content
/// (pass §1.2). The generated original is retained verbatim; an
/// edit lives alongside it, never over it (the brief's rule,
/// following the no-silent-overwrite pattern).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CallSummary {
    pub generated_text: String,
    /// Producing port's provenance: `"simulated"` for the shipped
    /// counterpart.
    pub provenance: String,
    pub edited_text: Option<String>,
    pub edited_by: Option<crate::Id>,
    pub edited_at: Option<i64>,
}

impl CallSummary {
    /// The text a reader sees: the human edit where one exists,
    /// otherwise the generated original.
    pub fn text(&self) -> &str {
        self.edited_text.as_deref().unwrap_or(&self.generated_text)
    }
}

/// A recorded human speaker correction (pass rule 4), matched
/// against future derivations by Segment text and start offset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentCorrection {
    pub segment_text: String,
    pub segment_start_offset_ms: i64,
    pub new_speaker_participant_id: crate::Id,
    pub corrected_by: crate::Id,
    pub corrected_at: i64,
}

/// One Call session and its Call Record's artifact state. The Call
/// Record Item itself lives in the Item substrate under
/// `record_item_id`; this record carries everything the substrate
/// does not.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Call {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub record_item_id: crate::Id,
    pub origin: CallOrigin,
    pub starter_id: crate::Id,
    pub state: CallState,
    pub scheduled_start: Option<i64>,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    /// Capture state. The notice invariant (pass rule 1) is the
    /// pairing of this field with `recording_notice_visible`:
    /// there is no covert state.
    pub recording_on: bool,
    pub sharing: CallSharing,
    /// Members invited at creation (instant and scheduled Calls).
    /// Invitation alone grants no Call Record access; joining does.
    pub invitees: Vec<crate::Id>,
    pub title: String,
    pub recording_status: ArtifactStatus,
    pub transcript_status: ArtifactStatus,
    pub summary_status: ArtifactStatus,
    pub recording_file_id: Option<crate::Id>,
    pub summary: Option<CallSummary>,
    /// Every human correction ever recorded for this Call's
    /// Transcript, matched or not; the retention of unmatched
    /// corrections here and in `orphaned_corrections` is what
    /// "reported, not lost" means concretely (pass §4.2 step 4).
    pub corrections: Vec<SegmentCorrection>,
    pub orphaned_corrections: Vec<SegmentCorrection>,
    pub created_at: i64,
}

impl Call {
    /// The recording/transcription notice every participant —
    /// including a Guest who joins mid-Call — is shown. It is
    /// visible exactly when the Call is recording (pass rule 1):
    /// the notice state and the capture state are one fact, read
    /// off the Call record any participant can read.
    pub fn recording_notice_visible(&self) -> bool {
        self.recording_on
    }
}

/// A participant's identity class (pass §1.2). Guests are external
/// and are labelled as such everywhere they appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParticipantIdentityClass {
    Member,
    Guest,
}

/// One person's participation in one Call (pass §1.2): one entry,
/// however many times they join and leave; each join appends an
/// attendance interval to the same entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CallParticipant {
    pub id: crate::Id,
    pub call_id: crate::Id,
    pub workspace_id: crate::Id,
    pub identity_class: ParticipantIdentityClass,
    /// The Member's user identifier; `None` for a Guest, who has
    /// no account and therefore no post-Call access path at all.
    pub user_id: Option<crate::Id>,
    pub display_name: String,
    pub intervals: Vec<AttendanceInterval>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AttendanceInterval {
    pub joined_at: i64,
    pub left_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeetingLinkState {
    Active,
    Revoked,
}

/// A standalone join capability for one Call (pass §1.2). Only the
/// token's hash is stored; the token itself is shown once, at
/// creation. Links are reusable until revoked (the brief's rule).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeetingLink {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub call_id: crate::Id,
    pub created_by: crate::Id,
    pub token_hash: String,
    pub state: MeetingLinkState,
    pub created_at: i64,
}

/// What a Meeting Link is created for: an existing Call, or a
/// scheduled Call created together with the link.
#[derive(Debug, Clone)]
pub enum MeetingLinkTarget {
    ExistingCall(crate::Id),
    Scheduled {
        scheduled_start: i64,
        invitees: Vec<crate::Id>,
        title: String,
    },
}

/// Who may read a Call, Participant-side: the live state a joiner
/// sees, including the recording notice (pass rule 1, test 7).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CallParticipantView {
    pub call: Call,
    pub participant: CallParticipant,
}

/// A permission-checked read of a Call Record: the session record,
/// its participants with attendance, and its Transcript where one
/// exists. The Recording is reached through
/// `call.recording_file_id`, under exactly the same access (the
/// Record shares as a unit, pass rule 5).
/// A call as a list row (Phase D): identity, state,
/// times, and participant display names.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CallListEntry {
    pub id: String,
    pub title: String,
    pub state: String,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub participants: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CallRecordView {
    pub call: Call,
    pub participants: Vec<CallParticipant>,
    pub transcript: Option<TranscriptRecord>,
}

/// The outcome of a re-transcription (pass §4.2 step 4): how many
/// recorded corrections the new derivation reapplied, and how many
/// it could not match. The unmatched ones remain listed on the
/// Call record as `orphaned_corrections` — reported, not lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetranscriptionReport {
    pub reapplied: usize,
    pub unreapplied: usize,
}

/// Call artifact retention policy (brief register entry 187, the
/// D3 posture): operator-configurable, with retain-until-deleted
/// the shipped default on self-hosted deployments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetentionPolicy {
    RetainUntilDeleted,
    /// Remove artifacts of ended Calls whose end is more than this
    /// many milliseconds in the past.
    OlderThan(i64),
}

/// What one retention pass removed from one Call Record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionRemoval {
    pub call_id: crate::Id,
    pub record_item_id: crate::Id,
    /// Artifact names removed, in production order:
    /// "recording", "transcript", "summary".
    pub removed: Vec<String>,
}

// ------------------------------------------------------------ transcripts

/// Attribution provenance for one Segment (pass rule 4): machine
/// attribution, or a human correction with its corrector. An
/// unattributed Segment is represented by the absence of a speaker
/// on the Segment, never by a guessed speaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttributionProvenance {
    Machine,
    HumanCorrected { by: crate::Id },
}

/// One Transcript Segment (pass §2.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub id: crate::Id,
    pub ordinal: u32,
    /// The Call Participant who spoke, or `None` where the speaker
    /// is unattributed.
    pub speaker_participant_id: Option<crate::Id>,
    /// The speaker's label as presented (a Member's display name,
    /// a Guest's supplied name — Guests are labelled external in
    /// presentation by their identity class on the Participant
    /// entry). `None` exactly when unattributed.
    pub speaker_label: Option<String>,
    pub start_offset_ms: i64,
    pub end_offset_ms: i64,
    pub text: String,
    pub provenance: AttributionProvenance,
}

/// One derivation of a Call's Transcript. Re-transcription replaces
/// the record with a new derivation (the counter advances);
/// Segments of a superseded derivation are not retained, per the
/// pass's derivation rule (§6).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptRecord {
    pub record_item_id: crate::Id,
    pub call_id: crate::Id,
    pub workspace_id: crate::Id,
    pub segments: Vec<TranscriptSegment>,
    /// Producing port's provenance: `"simulated"` for the shipped
    /// counterpart.
    pub provenance: String,
    pub derivation: u32,
}

/// The body of a Document created from a Transcript, held in this
/// module's collection pending the integration seam described on
/// `CALL_DOC_BODIES`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptDocumentBody {
    pub document_item_id: crate::Id,
    pub record_item_id: crate::Id,
    pub body: String,
}

// ------------------------------------------------------------ media port

/// One utterance on the simulated media stream: what stands in for
/// captured speech until a live media adapter exists.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Utterance {
    pub call_id: crate::Id,
    /// Speaker reference as supplied on the stream: a Call
    /// Participant entry identifier or a Member's user identifier.
    /// A reference matching no Participant transcribes as
    /// unattributed.
    pub speaker_ref: Option<crate::Id>,
    pub text: String,
    pub at_offset_ms: i64,
}

/// A Segment as the media port produces it, before the domain
/// assigns identifiers, ordinals, and provenance.
#[derive(Debug, Clone)]
pub struct RawSegment {
    pub speaker_participant_id: Option<crate::Id>,
    pub speaker_label: Option<String>,
    pub start_offset_ms: i64,
    pub end_offset_ms: i64,
    pub text: String,
}

/// The declared media port (brief §2 honesty boundary (b)): media
/// transport, capture, transcription, and summary production sit
/// behind this contract. A deployment without a media counterpart
/// configured cannot start Calls; that state is a configuration
/// result at the deployment layer, not modelled as a domain error
/// here.
pub trait CallMediaPort {
    /// Record one utterance on a Call's media stream. Test-facing
    /// in the shipped counterpart: it stands in for the stream a
    /// live adapter would carry.
    fn note_utterance(
        &self,
        call_id: crate::Id,
        speaker_ref: Option<crate::Id>,
        text: &str,
        at_offset_ms: i64,
    );
    /// Remove one utterance from a Call's stream, standing in for
    /// a capture that changed between derivations (the case
    /// re-transcription must report rather than lose).
    fn drop_utterance(&self, call_id: crate::Id, at_offset_ms: i64);
    /// Every utterance recorded for a Call, in offset order.
    fn utterances(&self, call_id: crate::Id) -> Vec<Utterance>;
    /// Set (or clear) the simulated transcription-failure flag for
    /// one Call.
    fn set_fail_transcription(&self, call_id: crate::Id, fail: bool);
    /// Finalise the Recording capture for an ended Call. The bytes
    /// are the simulated counterpart's capture descriptor.
    fn capture_recording(&self, call: &Call) -> Vec<u8>;
    /// Derive Segments from the Call's captured utterances,
    /// resolving speakers against the Participant list.
    fn transcribe(
        &self,
        call_id: crate::Id,
        participants: &[CallParticipant],
    ) -> Result<Vec<RawSegment>, String>;
    /// Derive the Summary text from the final Segments, under the
    /// deterministic rule stated in this module's header.
    fn summarise(
        &self,
        call: &Call,
        participants: &[CallParticipant],
        segments: &[TranscriptSegment],
    ) -> String;
}

/// Process-local state behind the simulated counterpart. The port
/// is declared inside this module and the Domain holds no media
/// state of its own, so the counterpart's stream lives here, keyed
/// by Call — the same process-local pattern the document presence
/// registry used before WP27.
struct MediaState {
    utterances: HashMap<String, Vec<Utterance>>,
    fail_transcription: HashMap<String, bool>,
}

static MEDIA_STATE: Mutex<Option<MediaState>> = Mutex::new(None);

fn with_media_state<R>(f: impl FnOnce(&mut MediaState) -> R) -> R {
    let mut guard = MEDIA_STATE.lock().unwrap();
    let state = guard.get_or_insert_with(|| MediaState {
        utterances: HashMap::new(),
        fail_transcription: HashMap::new(),
    });
    f(state)
}

/// The shipped media counterpart: simulated, deterministic, and
/// honest about it — every output it produces is stamped with
/// [`SIMULATED_PROVENANCE`] by the domain code that consumes it.
#[derive(Debug, Clone, Copy, Default)]
pub struct SimulatedCallMedia;

impl CallMediaPort for SimulatedCallMedia {
    fn note_utterance(
        &self,
        call_id: crate::Id,
        speaker_ref: Option<crate::Id>,
        text: &str,
        at_offset_ms: i64,
    ) {
        with_media_state(|state| {
            state
                .utterances
                .entry(call_id.to_hex())
                .or_default()
                .push(Utterance {
                    call_id,
                    speaker_ref,
                    text: text.to_string(),
                    at_offset_ms,
                });
        });
    }

    fn drop_utterance(&self, call_id: crate::Id, at_offset_ms: i64) {
        with_media_state(|state| {
            if let Some(list) = state.utterances.get_mut(&call_id.to_hex()) {
                list.retain(|u| u.at_offset_ms != at_offset_ms);
            }
        });
    }

    fn utterances(&self, call_id: crate::Id) -> Vec<Utterance> {
        with_media_state(|state| {
            let mut list = state
                .utterances
                .get(&call_id.to_hex())
                .cloned()
                .unwrap_or_default();
            list.sort_by_key(|u| u.at_offset_ms);
            list
        })
    }

    fn set_fail_transcription(&self, call_id: crate::Id, fail: bool) {
        with_media_state(|state| {
            state.fail_transcription.insert(call_id.to_hex(), fail);
        });
    }

    fn capture_recording(&self, call: &Call) -> Vec<u8> {
        let duration_ms = match (call.started_at, call.ended_at) {
            (Some(start), Some(end)) => end - start,
            _ => 0,
        };
        format!(
            "simulated recording capture: call {} over {} ms, {} utterance(s) on the stream",
            call.id.to_hex(),
            duration_ms,
            self.utterances(call.id).len()
        )
        .into_bytes()
    }

    fn transcribe(
        &self,
        call_id: crate::Id,
        participants: &[CallParticipant],
    ) -> Result<Vec<RawSegment>, String> {
        let fails = with_media_state(|state| {
            state
                .fail_transcription
                .get(&call_id.to_hex())
                .copied()
                .unwrap_or(false)
        });
        if fails {
            return Err("simulated transcription failure".to_string());
        }
        let utterances = self.utterances(call_id);
        let mut segments = Vec::with_capacity(utterances.len());
        for (index, utterance) in utterances.iter().enumerate() {
            // Speaker resolution: the reference must name a Call
            // Participant (by entry identifier, or by the Member
            // user identifier behind an entry). Anything else is
            // unattributed — never guessed (pass rule 4).
            let speaker = utterance.speaker_ref.and_then(|reference| {
                participants
                    .iter()
                    .find(|p| p.id == reference || p.user_id == Some(reference))
            });
            let end = utterances
                .get(index + 1)
                .map(|next| next.at_offset_ms)
                .unwrap_or(utterance.at_offset_ms + 1_000);
            segments.push(RawSegment {
                speaker_participant_id: speaker.map(|p| p.id),
                speaker_label: speaker.map(|p| p.display_name.clone()),
                start_offset_ms: utterance.at_offset_ms,
                end_offset_ms: end,
                text: utterance.text.clone(),
            });
        }
        Ok(segments)
    }

    fn summarise(
        &self,
        _call: &Call,
        participants: &[CallParticipant],
        segments: &[TranscriptSegment],
    ) -> String {
        // The simulated counterpart's derivation rule, stated in
        // the module header: attendance, plus the Segments whose
        // text contains "decided" or "agreed" as decisions.
        let names: Vec<&str> = participants
            .iter()
            .map(|p| p.display_name.as_str())
            .collect();
        let mut out = format!("Attendance: {}.", names.join(", "));
        let decisions: Vec<&str> = segments
            .iter()
            .map(|s| s.text.as_str())
            .filter(|text| {
                let lower = text.to_lowercase();
                lower.contains("decided") || lower.contains("agreed")
            })
            .collect();
        if decisions.is_empty() {
            out.push_str(" Decisions: none recorded.");
        } else {
            out.push_str(" Decisions:");
            for decision in decisions {
                out.push_str(&format!(" {decision}"));
            }
        }
        out
    }
}

// ------------------------------------------------------------ service

impl<S: Store + BlobStore> Domain<S> {
    /// The media port this build ships: the simulated counterpart.
    /// A live adapter replaces this one binding at integration.
    pub fn call_media_port(&self) -> SimulatedCallMedia {
        SimulatedCallMedia
    }

    // ------------------------------------------------ media test-facing

    /// Record an utterance on a Call's media stream, standing in
    /// for the stream a live adapter would carry. `participant_ref`
    /// is a Call Participant entry identifier (as returned by
    /// `start_call` / `join_call` / `join_via_link`) or the
    /// speaking Member's user identifier; a reference matching no
    /// Participant transcribes as unattributed.
    pub fn note_utterance(
        &self,
        call_id: crate::Id,
        participant_ref: crate::Id,
        text: &str,
        at_offset_ms: i64,
    ) {
        self.call_media_port()
            .note_utterance(call_id, Some(participant_ref), text, at_offset_ms);
    }

    /// Record an utterance with no speaker reference at all: its
    /// Segment is unattributed.
    pub fn note_unattributed_utterance(&self, call_id: crate::Id, text: &str, at_offset_ms: i64) {
        self.call_media_port()
            .note_utterance(call_id, None, text, at_offset_ms);
    }

    /// Remove one utterance from a Call's stream (see the port).
    pub fn media_drop_utterance(&self, call_id: crate::Id, at_offset_ms: i64) {
        self.call_media_port().drop_utterance(call_id, at_offset_ms);
    }

    /// Set the simulated transcription-failure flag for one Call,
    /// so the artifact-failure contract is exercisable in tests.
    pub fn set_media_fail_transcription(&self, call_id: crate::Id, fail: bool) {
        self.call_media_port().set_fail_transcription(call_id, fail);
    }

    // ------------------------------------------------ internal helpers

    fn load_call(&self, call_id: crate::Id) -> DomainResult<Option<Call>> {
        self.load(CALLS, &call_id.to_hex())
    }

    fn require_call(&self, call_id: crate::Id) -> DomainResult<Call> {
        self.load_call(call_id)?
            .ok_or_else(|| DomainError::not_found("call not found"))
    }

    fn call_by_record_item(&self, record_item_id: crate::Id) -> DomainResult<Option<Call>> {
        let all: Vec<Call> = self.scan(CALLS, "")?;
        Ok(all.into_iter().find(|c| c.record_item_id == record_item_id))
    }

    fn require_call_by_record(&self, record_item_id: crate::Id) -> DomainResult<Call> {
        self.call_by_record_item(record_item_id)?
            .ok_or_else(|| DomainError::not_found("call record not found"))
    }

    fn save_call(&self, call: &Call) -> DomainResult<()> {
        self.save(CALLS, &call.id.to_hex(), call)
    }

    /// Participants of a Call, in first-join order.
    pub fn call_participants(&self, call_id: crate::Id) -> DomainResult<Vec<CallParticipant>> {
        let mut out: Vec<CallParticipant> = self
            .scan::<CallParticipant>(CALL_PARTICIPANTS, "")?
            .into_iter()
            .filter(|p| p.call_id == call_id)
            .collect();
        out.sort_by_key(|p| p.intervals.first().map(|i| i.joined_at).unwrap_or(i64::MAX));
        Ok(out)
    }

    fn save_participant(&self, participant: &CallParticipant) -> DomainResult<()> {
        self.save(CALL_PARTICIPANTS, &participant.id.to_hex(), participant)
    }

    fn member_display_name(&self, user_id: crate::Id) -> String {
        match self.load::<crate::UserAccount>(coll::USERS, &user_id.to_hex()) {
            Ok(Some(user)) => user.display_name,
            _ => user_id.to_hex()[..8].to_string(),
        }
    }

    /// Open a new attendance interval on a Participant entry,
    /// creating the entry where this is the first join. Rejoining
    /// appends an interval to the SAME entry (pass §1.2).
    fn join_participant(
        &self,
        call: &Call,
        identity_class: ParticipantIdentityClass,
        user_id: Option<crate::Id>,
        display_name: &str,
    ) -> DomainResult<CallParticipant> {
        let existing = self.call_participants(call.id)?.into_iter().find(|p| {
            match (identity_class, user_id) {
                (ParticipantIdentityClass::Member, Some(user)) => {
                    p.identity_class == ParticipantIdentityClass::Member && p.user_id == Some(user)
                }
                (ParticipantIdentityClass::Guest, _) => {
                    p.identity_class == ParticipantIdentityClass::Guest
                        && p.display_name == display_name
                }
                (ParticipantIdentityClass::Member, None) => false,
            }
        });
        let now = self.now();
        let mut participant = match existing {
            Some(p) => p,
            None => CallParticipant {
                id: self.new_id(),
                call_id: call.id,
                workspace_id: call.workspace_id,
                identity_class,
                user_id,
                display_name: display_name.to_string(),
                intervals: Vec::new(),
            },
        };
        let already_present = participant
            .intervals
            .last()
            .map(|i| i.left_at.is_none())
            .unwrap_or(false);
        if !already_present {
            participant.intervals.push(AttendanceInterval {
                joined_at: now,
                left_at: None,
            });
        }
        self.save_participant(&participant)?;
        Ok(participant)
    }

    fn close_open_interval(&self, participant: &mut CallParticipant) {
        let now = self.now();
        if let Some(interval) = participant
            .intervals
            .iter_mut()
            .rev()
            .find(|i| i.left_at.is_none())
        {
            interval.left_at = Some(now);
        }
    }

    /// The brief's standing rule, stated once and used for ending
    /// a Call for everyone, toggling recording, and adjusting Call
    /// Sharing: the starter, and space participants (of the
    /// origin space) with edit standing.
    fn has_edit_standing(&self, call: &Call, user_id: crate::Id) -> DomainResult<bool> {
        if user_id == call.starter_id {
            return Ok(true);
        }
        if let CallOrigin::Space { space_id } = call.origin {
            if self.is_participant(space_id, user_id)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // ------------------------------------------------ creation

    /// Start a Call now, from any origin. The Call Record Item is
    /// created at the same moment, in-progress (pass §4.1 step 4).
    /// Starting a Call in a space requires the starter to
    /// participate in it (pass §3).
    pub fn start_call(&self, ctx: &ActorContext, origin: CallOrigin) -> DomainResult<Call> {
        let invitees = match &origin {
            CallOrigin::Instant { invitees } => invitees.clone(),
            _ => Vec::new(),
        };
        self.create_call(ctx, origin, None, invitees, None)
    }

    /// Create a Call against a future start: the same entity,
    /// differing only in creation and when it begins (pass rule 9).
    /// Invitees are recorded for the missed-call sweep; they gain
    /// no access until they join.
    pub fn schedule_call(
        &self,
        ctx: &ActorContext,
        origin: CallOrigin,
        scheduled_start: i64,
        invitees: Vec<crate::Id>,
    ) -> DomainResult<Call> {
        self.create_call(ctx, origin, Some(scheduled_start), invitees, None)
    }

    fn create_call(
        &self,
        ctx: &ActorContext,
        origin: CallOrigin,
        scheduled_start: Option<i64>,
        invitees: Vec<crate::Id>,
        title_override: Option<String>,
    ) -> DomainResult<Call> {
        // Origin-derived sharing and title (pass rule 2): the
        // default follows the origin, never the topic.
        let (sharing, derived_title) = match &origin {
            CallOrigin::Space { space_id } => {
                let space = self
                    .space_by_id(*space_id)?
                    .filter(|s| s.workspace_id == ctx.workspace_id)
                    .ok_or_else(|| DomainError::not_found("space not found"))?;
                if !self.is_participant(*space_id, ctx.user_id)? {
                    return Err(DomainError::unauthorised(
                        "starting a call in a space requires participating in it",
                    ));
                }
                let sharing = match space.kind {
                    crate::SpaceKind::Team => CallSharing::Team,
                    crate::SpaceKind::Private | crate::SpaceKind::Direct => {
                        CallSharing::ParticipantsOnly
                    }
                };
                (sharing, space.name.clone())
            }
            CallOrigin::Instant { .. } => {
                (CallSharing::ParticipantsOnly, "Instant call".to_string())
            }
            CallOrigin::Event { .. } => {
                (CallSharing::ParticipantsOnly, "Scheduled call".to_string())
            }
            CallOrigin::MeetingLink { .. } => (
                CallSharing::ParticipantsOnly,
                "Meeting link call".to_string(),
            ),
        };
        for invitee in &invitees {
            if self
                .active_membership(ctx.workspace_id, *invitee)?
                .is_none()
            {
                return Err(DomainError::validation(
                    "invitee must be a workspace member",
                ));
            }
        }
        let title = title_override.unwrap_or(derived_title);
        let live = scheduled_start.is_none();
        let call = {
            let _guard = self.write_guard();
            let item = self.create_item(ctx, CALL_RECORD_ITEM_TYPE, &title)?;
            let now = self.now();
            let call = Call {
                id: self.new_id(),
                workspace_id: ctx.workspace_id,
                record_item_id: item.id,
                origin: origin.clone(),
                starter_id: ctx.user_id,
                state: if live {
                    CallState::Live
                } else {
                    CallState::Scheduled
                },
                scheduled_start,
                started_at: if live { Some(now) } else { None },
                ended_at: None,
                recording_on: true,
                sharing,
                invitees: invitees.clone(),
                title: title.clone(),
                recording_status: if live {
                    ArtifactStatus::Processing
                } else {
                    ArtifactStatus::Pending
                },
                transcript_status: ArtifactStatus::Pending,
                summary_status: ArtifactStatus::Pending,
                recording_file_id: None,
                summary: None,
                corrections: Vec::new(),
                orphaned_corrections: Vec::new(),
                created_at: now,
            };
            self.save_call(&call)?;
            if live {
                let name = self.member_display_name(ctx.user_id);
                self.join_participant(
                    &call,
                    ParticipantIdentityClass::Member,
                    Some(ctx.user_id),
                    &name,
                )?;
            }
            call
        };
        // Origin association (pass §4.4 step 1), structural and
        // best-effort: an association never widens sharing.
        match &call.origin {
            CallOrigin::Space { space_id } => {
                let _ = self.create_structural_link(
                    ctx,
                    crate::LinkKind::Association,
                    crate::Endpoint::Item(call.record_item_id),
                    crate::Endpoint::Space(*space_id),
                );
            }
            CallOrigin::Event { event_id } => {
                let _ = self.create_structural_link(
                    ctx,
                    crate::LinkKind::Association,
                    crate::Endpoint::Item(call.record_item_id),
                    crate::Endpoint::Item(*event_id),
                );
            }
            _ => {}
        }
        self.emit(
            ctx.workspace_id,
            if live {
                "call.started"
            } else {
                "call.scheduled"
            },
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "record_item_id": call.record_item_id.to_hex(),
                "origin": format!("{:?}", call.origin),
            }),
        )?;
        Ok(call)
    }

    /// Read a Call session record by its own identifier.
    pub fn get_call(&self, call_id: crate::Id) -> DomainResult<Option<Call>> {
        self.load_call(call_id)
    }

    // ------------------------------------------------ meeting links

    /// Create a Meeting Link. The token is returned once, here;
    /// only its hash is stored. Creation and revocation are
    /// audited (pass §10).
    pub fn create_meeting_link(
        &self,
        ctx: &ActorContext,
        target: MeetingLinkTarget,
    ) -> DomainResult<(MeetingLink, String)> {
        let (call, link_id) = match target {
            MeetingLinkTarget::ExistingCall(call_id) => {
                let call = self
                    .require_call(call_id)
                    .ok()
                    .filter(|c| c.workspace_id == ctx.workspace_id)
                    .ok_or_else(|| DomainError::not_found("call not found"))?;
                if !self.has_edit_standing(&call, ctx.user_id)? {
                    return Err(DomainError::unauthorised(
                        "creating a meeting link requires standing on the call",
                    ));
                }
                (call, self.new_id())
            }
            MeetingLinkTarget::Scheduled {
                scheduled_start,
                invitees,
                title,
            } => {
                let link_id = self.new_id();
                let call = self.create_call(
                    ctx,
                    CallOrigin::MeetingLink { link_id },
                    Some(scheduled_start),
                    invitees,
                    Some(title),
                )?;
                (call, link_id)
            }
        };
        let token = new_token(self.entropy.as_ref());
        let link = MeetingLink {
            id: link_id,
            workspace_id: ctx.workspace_id,
            call_id: call.id,
            created_by: ctx.user_id,
            token_hash: sha256_hex(token.as_bytes()),
            state: MeetingLinkState::Active,
            created_at: self.now(),
        };
        self.save(MEETING_LINKS, &link.id.to_hex(), &link)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "call.meeting_link_created",
            "call",
            &call.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        self.emit(
            ctx.workspace_id,
            "call.meeting_link_created",
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "link_id": link.id.to_hex(),
            }),
        )?;
        Ok((link, token))
    }

    /// Revoke a Meeting Link: its creator only. A revoked link
    /// joins nobody (pass §3, §8).
    pub fn revoke_meeting_link(
        &self,
        ctx: &ActorContext,
        link_id: crate::Id,
    ) -> DomainResult<MeetingLink> {
        let _guard = self.write_guard();
        let mut link: MeetingLink = self
            .load(MEETING_LINKS, &link_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("meeting link not found"))?;
        if link.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("meeting link not found"));
        }
        if link.created_by != ctx.user_id {
            return Err(DomainError::unauthorised(
                "only the link's creator may revoke it",
            ));
        }
        link.state = MeetingLinkState::Revoked;
        self.save(MEETING_LINKS, &link.id.to_hex(), &link)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "call.meeting_link_revoked",
            "call",
            &link.call_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(link)
    }

    /// Join a Call as a Guest by Meeting Link: no account, no
    /// Workspace access, a display name of 1–100 characters
    /// (empty refused, pass §3). The Guest's participation is
    /// scoped to this Call only, and confers no post-Call access
    /// to the Call Record (pass rules 3 and §9).
    pub fn join_via_link(&self, token: &str, display_name: &str) -> DomainResult<CallParticipant> {
        let name = validate_name(display_name, "guest display name")?;
        let hash = sha256_hex(token.as_bytes());
        let links: Vec<MeetingLink> = self.scan(MEETING_LINKS, "")?;
        let link = links
            .into_iter()
            .find(|l| l.token_hash == hash)
            .ok_or_else(|| DomainError::not_found("meeting link is not valid"))?;
        if link.state == MeetingLinkState::Revoked {
            // Refused with the link's state as the reason; nothing
            // about the Call is disclosed (pass §8).
            return Err(DomainError::unauthorised("meeting link has been revoked"));
        }
        let _guard = self.write_guard();
        let mut call = self.require_call(link.call_id)?;
        match call.state {
            CallState::Ended | CallState::Missed => {
                return Err(DomainError::conflict("the call has ended"));
            }
            CallState::Scheduled => {
                call.state = CallState::Live;
                call.started_at = Some(self.now());
                call.recording_status = ArtifactStatus::Processing;
                self.save_call(&call)?;
            }
            CallState::Live => {}
        }
        let participant =
            self.join_participant(&call, ParticipantIdentityClass::Guest, None, &name)?;
        self.emit(
            call.workspace_id,
            "call.participant_joined",
            None,
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "participant_id": participant.id.to_hex(),
                "identity_class": "Guest",
            }),
        )?;
        Ok(participant)
    }

    // ------------------------------------------------ join / leave

    /// Join a Call as a signed-in Member: the starter, an invitee,
    /// an existing participant rejoining, a participant of the
    /// origin space, or — for a team-shared Call — any Member.
    /// Channel-linked Calls require sign-in (pass §3): there is
    /// no anonymous path here.
    pub fn join_call(
        &self,
        ctx: &ActorContext,
        call_id: crate::Id,
    ) -> DomainResult<CallParticipant> {
        let _guard = self.write_guard();
        let mut call = self
            .require_call(call_id)
            .ok()
            .filter(|c| c.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("call not found"))?;
        match call.state {
            CallState::Ended | CallState::Missed => {
                return Err(DomainError::conflict("the call has ended"));
            }
            _ => {}
        }
        let already = self
            .call_participants(call_id)?
            .iter()
            .any(|p| p.user_id == Some(ctx.user_id));
        let space_ok = match call.origin {
            CallOrigin::Space { space_id } => self.is_participant(space_id, ctx.user_id)?,
            _ => false,
        };
        let eligible = already
            || call.starter_id == ctx.user_id
            || call.invitees.contains(&ctx.user_id)
            || call.sharing == CallSharing::Team
            || space_ok;
        if !eligible {
            return Err(DomainError::not_found("call not found"));
        }
        if call.state == CallState::Scheduled {
            call.state = CallState::Live;
            call.started_at = Some(self.now());
            call.recording_status = ArtifactStatus::Processing;
            self.save_call(&call)?;
        }
        let name = self.member_display_name(ctx.user_id);
        let participant = self.join_participant(
            &call,
            ParticipantIdentityClass::Member,
            Some(ctx.user_id),
            &name,
        )?;
        self.emit(
            ctx.workspace_id,
            "call.participant_joined",
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "participant_id": participant.id.to_hex(),
                "identity_class": "Member",
            }),
        )?;
        Ok(participant)
    }

    /// Leave a Call as the acting Member. The interval closes at
    /// the server's observation (pass §6); the entry remains.
    pub fn leave_call(
        &self,
        ctx: &ActorContext,
        call_id: crate::Id,
    ) -> DomainResult<CallParticipant> {
        let participant = self
            .call_participants(call_id)?
            .into_iter()
            .find(|p| p.user_id == Some(ctx.user_id))
            .ok_or_else(|| DomainError::not_found("participant not found"))?;
        self.leave_participant(call_id, participant.id)
    }

    /// Leave a Call by Participant entry — the path a Guest (who
    /// has no Actor Context) takes. Leaving never ends the Call
    /// for others in this build: finalisation is the explicit
    /// `end_call` act, so a dropped participant can always rejoin
    /// a still-live Call.
    pub fn leave_participant(
        &self,
        call_id: crate::Id,
        participant_id: crate::Id,
    ) -> DomainResult<CallParticipant> {
        let _guard = self.write_guard();
        let mut participant: CallParticipant = self
            .load(CALL_PARTICIPANTS, &participant_id.to_hex())?
            .filter(|p: &CallParticipant| p.call_id == call_id)
            .ok_or_else(|| DomainError::not_found("participant not found"))?;
        self.close_open_interval(&mut participant);
        self.save_participant(&participant)?;
        self.emit(
            participant.workspace_id,
            "call.participant_left",
            participant.user_id,
            serde_json::json!({
                "call_id": call_id.to_hex(),
                "participant_id": participant.id.to_hex(),
            }),
        )?;
        Ok(participant)
    }

    /// The live Call state as a Participant sees it — the read a
    /// Guest joining mid-Call makes, carrying the recording state
    /// and, with it, the notice (pass rule 1, test 7).
    pub fn call_state_for_participant(
        &self,
        call_id: crate::Id,
        participant_id: crate::Id,
    ) -> DomainResult<CallParticipantView> {
        let participant: CallParticipant = self
            .load(CALL_PARTICIPANTS, &participant_id.to_hex())?
            .filter(|p: &CallParticipant| p.call_id == call_id)
            .ok_or_else(|| DomainError::not_found("participant not found"))?;
        let call = self.require_call(call_id)?;
        Ok(CallParticipantView { call, participant })
    }

    // ------------------------------------------------ in-call controls

    /// Switch recording on or off. Standing: the starter or a
    /// space participant with edit standing. The resulting state
    /// is a field on the Call record, visible to every
    /// participant — the off state, where chosen, is itself
    /// visible to all (pass rule 1).
    pub fn set_recording(
        &self,
        ctx: &ActorContext,
        call_id: crate::Id,
        on: bool,
    ) -> DomainResult<Call> {
        let _guard = self.write_guard();
        let mut call = self
            .require_call(call_id)
            .ok()
            .filter(|c| c.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("call not found"))?;
        if call.state == CallState::Ended || call.state == CallState::Missed {
            return Err(DomainError::conflict("the call has ended"));
        }
        if !self.has_edit_standing(&call, ctx.user_id)? {
            return Err(DomainError::unauthorised(
                "changing the recording state requires standing on the call",
            ));
        }
        call.recording_on = on;
        self.save_call(&call)?;
        self.emit(
            ctx.workspace_id,
            "call.recording_changed",
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "recording_on": on,
            }),
        )?;
        Ok(call)
    }

    /// Adjust Call Sharing, during the Call or afterward (pass
    /// §4.3). Standing as for `set_recording`, or Owner standing
    /// on the Record. Every change is audit-logged with old and
    /// new scope classes; a refused widening to Public Link is
    /// audit-logged too (pass test 16). Narrowing never removes a
    /// signed-in participant's own access: participation is a
    /// floor in `call_record_access`, independent of scope.
    pub fn adjust_sharing(
        &self,
        ctx: &ActorContext,
        call_id: crate::Id,
        scope: CallSharing,
    ) -> DomainResult<Call> {
        let mut call = self
            .require_call(call_id)
            .ok()
            .filter(|c| c.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("call not found"))?;
        // Standing is the starter / space-participant rule, or
        // Owner standing on the Record itself. Participant-Editor
        // standing (which every participant holds for reading and
        // Summary edits) is NOT sharing standing: a participant
        // without standing who widens sharing is refused, and the
        // attempt is audit-logged below (pass test 16).
        let standing = self.has_edit_standing(&call, ctx.user_id)?
            || matches!(
                self.call_record_access(ctx, call.record_item_id)?,
                Some(level) if level >= crate::AccessLevel::Owner
            );
        if !standing {
            if scope == CallSharing::PublicLink {
                self.audit(
                    Some(ctx.workspace_id),
                    Some(ctx.user_id),
                    "call.sharing_changed",
                    "call_record",
                    &call.record_item_id.to_hex(),
                    "refused",
                    Some(call.sharing.scope_name().to_string()),
                    Some(scope.scope_name().to_string()),
                )?;
            }
            return Err(DomainError::unauthorised(
                "adjusting call sharing requires standing on the call",
            ));
        }
        let prior = call.sharing;
        {
            let _guard = self.write_guard();
            call.sharing = scope;
            self.save_call(&call)?;
        }
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "call.sharing_changed",
            "call_record",
            &call.record_item_id.to_hex(),
            "ok",
            Some(prior.scope_name().to_string()),
            Some(scope.scope_name().to_string()),
        )?;
        self.emit(
            ctx.workspace_id,
            "call.sharing_changed",
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "record_item_id": call.record_item_id.to_hex(),
                "scope": scope.scope_name(),
            }),
        )?;
        Ok(call)
    }

    // ------------------------------------------------ record access

    /// Effective access to a Call Record for a signed-in actor:
    /// the S02 decision first, then Call Sharing's own rules —
    /// participation itself is a grant (pass rule 3: a signed-in
    /// participant retains Editor access to a Call they were in,
    /// whatever the scope is later narrowed to), a Team scope
    /// reads for every workspace Member, and a Space scope reads
    /// for that space's participants. A Guest has no Actor Context
    /// and therefore no path here at all: Guests get none.
    pub fn call_record_access(
        &self,
        ctx: &ActorContext,
        record_item_id: crate::Id,
    ) -> DomainResult<Option<crate::AccessLevel>> {
        let item = match self.item_by_id(record_item_id)? {
            Some(item) if item.workspace_id == ctx.workspace_id && !item.deleted => item,
            _ => return Ok(None),
        };
        if let Some(level) = self.access_level_for(ctx.user_id, &item)? {
            return Ok(Some(level));
        }
        let call = match self.call_by_record_item(record_item_id)? {
            Some(call) => call,
            None => return Ok(None),
        };
        let is_participant = self
            .call_participants(call.id)?
            .iter()
            .any(|p| p.user_id == Some(ctx.user_id));
        if is_participant {
            return Ok(Some(crate::AccessLevel::Editor));
        }
        match call.sharing {
            CallSharing::Team => {
                if self
                    .active_membership(ctx.workspace_id, ctx.user_id)?
                    .is_some()
                {
                    return Ok(Some(crate::AccessLevel::Viewer));
                }
            }
            CallSharing::Space(space_id) => {
                if self.is_participant(space_id, ctx.user_id)? {
                    return Ok(Some(crate::AccessLevel::Viewer));
                }
            }
            CallSharing::ParticipantsOnly | CallSharing::PublicLink => {}
        }
        Ok(None)
    }

    /// Open a Call Record (pass §2.1): participants and attendance,
    /// the Recording reference, the Transcript, and the Summary
    /// (on the Call record) — one unit, under one scope.
    /// The workspace's calls, newest first (Phase D: the
    /// calls transport's list; the record page's Calls tab
    /// filters by participant match client-side until calls
    /// carry record links of their own).
    pub fn list_calls(&self, ctx: &ActorContext) -> DomainResult<Vec<Call>> {
        let mut out: Vec<Call> = self
            .scan(CALLS, "")?
            .into_iter()
            .filter(|c: &Call| c.workspace_id == ctx.workspace_id)
            .collect();
        out.sort_by_key(|c| std::cmp::Reverse(c.created_at));
        Ok(out)
    }

    /// One row of the workspace's call list (Phase D):
    /// the call, who was on it, and when — enough for a
    /// record page's Calls tab to match participants
    /// against a CRM record.
    pub fn list_call_summaries(&self, ctx: &ActorContext) -> DomainResult<Vec<CallListEntry>> {
        let mut out = Vec::new();
        for call in self.list_calls(ctx)? {
            let view = self.call_record_for_scope(ctx, call.id)?;
            let title = match &call.origin {
                CallOrigin::Instant { .. } => "Instant call",
                CallOrigin::Event { .. } => "Event call",
                CallOrigin::Space { .. } => "Space call",
                CallOrigin::MeetingLink { .. } => "Meeting call",
            };
            out.push(CallListEntry {
                id: call.id.to_hex(),
                title: title.to_string(),
                state: format!("{:?}", call.state),
                started_at: call.started_at,
                ended_at: call.ended_at,
                participants: view
                    .participants
                    .iter()
                    .map(|p| p.display_name.clone())
                    .collect(),
            });
        }
        Ok(out)
    }

    /// A call's full record, addressed by the call's own id.
    pub fn call_record_by_call(
        &self,
        ctx: &ActorContext,
        call_id: crate::Id,
    ) -> DomainResult<CallRecordView> {
        let call = self.require_call(call_id)?;
        self.get_call_record(ctx, call.record_item_id)
    }

    /// The protocol read (Phase D, ledger 260): a call's
    /// record for an agent acting under a protocol scope
    /// grant. Authorization is the credential's scope,
    /// checked by the dispatcher before this is reached;
    /// the workspace is the boundary. Member access keeps
    /// the unit-sharing rule in get_call_record.
    pub fn call_record_for_scope(
        &self,
        ctx: &ActorContext,
        call_id: crate::Id,
    ) -> DomainResult<CallRecordView> {
        let call = self.require_call(call_id)?;
        if call.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("call not found"));
        }
        let participants = self.call_participants(call.id)?;
        let transcript = self.load_transcript(call.record_item_id)?;
        Ok(CallRecordView {
            call,
            participants,
            transcript,
        })
    }

    pub fn get_call_record(
        &self,
        ctx: &ActorContext,
        record_item_id: crate::Id,
    ) -> DomainResult<CallRecordView> {
        if self.call_record_access(ctx, record_item_id)?.is_none() {
            return Err(DomainError::not_found("call record not found"));
        }
        let call = self.require_call_by_record(record_item_id)?;
        let participants = self.call_participants(call.id)?;
        let transcript = self.load_transcript(record_item_id)?;
        Ok(CallRecordView {
            call,
            participants,
            transcript,
        })
    }

    fn load_transcript(&self, record_item_id: crate::Id) -> DomainResult<Option<TranscriptRecord>> {
        self.load(TRANSCRIPTS, &record_item_id.to_hex())
    }

    /// Read a Call Record's Transcript. Readable exactly when the
    /// Record is readable (pass rule 5: the Record shares as a
    /// unit, never piecemeal).
    pub fn read_transcript(
        &self,
        ctx: &ActorContext,
        record_item_id: crate::Id,
    ) -> DomainResult<Option<TranscriptRecord>> {
        if self.call_record_access(ctx, record_item_id)?.is_none() {
            return Err(DomainError::not_found("call record not found"));
        }
        self.load_transcript(record_item_id)
    }

    /// Search within one Transcript (pass §2.1), under the Record's
    /// permissions: a searcher who cannot open the Record learns
    /// nothing from its text.
    pub fn search_transcript(
        &self,
        ctx: &ActorContext,
        record_item_id: crate::Id,
        query: &str,
    ) -> DomainResult<Vec<TranscriptSegment>> {
        let transcript = match self.read_transcript(ctx, record_item_id)? {
            Some(t) => t,
            None => return Ok(Vec::new()),
        };
        let needle = query.to_lowercase();
        Ok(transcript
            .segments
            .into_iter()
            .filter(|s| s.text.to_lowercase().contains(&needle))
            .collect())
    }

    // ------------------------------------------------ end + artifacts

    /// End a Call for everyone. Standing (the brief's rule): the
    /// starter, or a space participant with edit standing.
    /// Attendance intervals close, and the artifacts finalise in
    /// order — Recording, then Transcript, then Summary — each
    /// becoming visible as it completes; one artifact's failure
    /// leaves the others and is marked plainly on the Record
    /// (pass §4.1 steps 3–5, §8).
    pub fn end_call(&self, ctx: &ActorContext, call_id: crate::Id) -> DomainResult<Call> {
        let mut call = {
            let _guard = self.write_guard();
            let mut call = self
                .require_call(call_id)
                .ok()
                .filter(|c| c.workspace_id == ctx.workspace_id)
                .ok_or_else(|| DomainError::not_found("call not found"))?;
            if call.state == CallState::Ended || call.state == CallState::Missed {
                return Err(DomainError::conflict("the call has already ended"));
            }
            if !self.has_edit_standing(&call, ctx.user_id)? {
                return Err(DomainError::unauthorised(
                    "ending a call for everyone requires standing on the call",
                ));
            }
            call.state = CallState::Ended;
            call.ended_at = Some(self.now());
            for mut participant in self.call_participants(call_id)? {
                if participant.intervals.iter().any(|i| i.left_at.is_none()) {
                    self.close_open_interval(&mut participant);
                    self.save_participant(&participant)?;
                }
            }
            self.save_call(&call)?;
            call
        };
        self.emit(
            ctx.workspace_id,
            "call.ended",
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "record_item_id": call.record_item_id.to_hex(),
            }),
        )?;

        if !call.recording_on {
            // Recording was switched off under rule 1's open item:
            // no capture exists, and the Record says so plainly.
            let _guard = self.write_guard();
            call.recording_status = ArtifactStatus::NotProduced;
            call.transcript_status = ArtifactStatus::NotProduced;
            call.summary_status = ArtifactStatus::NotProduced;
            self.save_call(&call)?;
            return Ok(call);
        }

        let participants = self.call_participants(call_id)?;
        let port = self.call_media_port();

        // Artifact 1 of 3: the Recording, an S07 File owned by the
        // Call Record's sharing scope — expressed through the file
        // substrate's sharing inheritance: the File carries no
        // grants of its own and inherits its source (the Record).
        {
            let bytes = port.capture_recording(&call);
            let _guard = self.write_guard();
            let file_item =
                self.create_item(ctx, "File", &format!("Recording — {}", call.title))?;
            let blob_id = format!("blob:{}", self.new_id().to_hex());
            self.store.put_blob(&blob_id, &bytes)?;
            let record = crate::FileRecord {
                item_id: file_item.id,
                workspace_id: ctx.workspace_id,
                name: file_item.title.clone(),
                folder_id: None,
                origin: crate::FileOrigin::SystemGenerated,
                state: crate::FileState::Ready,
                size: bytes.len() as u64,
                fingerprint: sha256_hex(&bytes),
                version: 1,
                blob_id,
                content_type: "audio/x-simulated".to_string(),
                extracted_text: None,
                extraction_failed: false,
                preview_available: false,
                source_item_id: Some(call.record_item_id),
                source_position: None,
                inherits_source_sharing: true,
                deleted_at: None,
                created_at: self.now(),
            };
            self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
            call.recording_file_id = Some(record.item_id);
            call.recording_status = ArtifactStatus::Present;
            self.save_call(&call)?;
        }
        self.emit(
            ctx.workspace_id,
            "call.recording_ready",
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "record_item_id": call.record_item_id.to_hex(),
                "provenance": SIMULATED_PROVENANCE,
            }),
        )?;

        // Artifact 2 of 3: the Transcript, derived from the
        // Recording through the media port.
        let mut segments: Vec<TranscriptSegment> = Vec::new();
        match port.transcribe(call_id, &participants) {
            Ok(raw) => {
                segments = self.materialise_segments(&call, raw, 1)?;
                let _guard = self.write_guard();
                call.transcript_status = ArtifactStatus::Present;
                self.save_call(&call)?;
            }
            Err(_) => {
                let _guard = self.write_guard();
                call.transcript_status = ArtifactStatus::Failed;
                self.save_call(&call)?;
            }
        }
        self.emit(
            ctx.workspace_id,
            if call.transcript_status == ArtifactStatus::Present {
                "call.transcript_ready"
            } else {
                "call.transcript_failed"
            },
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "record_item_id": call.record_item_id.to_hex(),
                "provenance": SIMULATED_PROVENANCE,
            }),
        )?;

        // Artifact 3 of 3: the Summary, derived from the final
        // Transcript. Where transcription failed, the simulated
        // counterpart derives an attendance-only Summary from an
        // empty Segment set — the failure stays marked on the
        // Transcript artifact and fabricates no Transcript.
        {
            let text = port.summarise(&call, &participants, &segments);
            let _guard = self.write_guard();
            call.summary = Some(CallSummary {
                generated_text: text,
                provenance: SIMULATED_PROVENANCE.to_string(),
                edited_text: None,
                edited_by: None,
                edited_at: None,
            });
            call.summary_status = ArtifactStatus::Present;
            self.save_call(&call)?;
        }
        self.emit(
            ctx.workspace_id,
            "call.summary_ready",
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "record_item_id": call.record_item_id.to_hex(),
                "provenance": SIMULATED_PROVENANCE,
            }),
        )?;
        Ok(call)
    }

    /// Assign identifiers, ordinals, and machine provenance to raw
    /// port Segments and store them as a Transcript derivation.
    fn materialise_segments(
        &self,
        call: &Call,
        raw: Vec<RawSegment>,
        derivation: u32,
    ) -> DomainResult<Vec<TranscriptSegment>> {
        let segments: Vec<TranscriptSegment> = raw
            .into_iter()
            .enumerate()
            .map(|(index, r)| TranscriptSegment {
                id: self.new_id(),
                ordinal: (index + 1) as u32,
                speaker_participant_id: r.speaker_participant_id,
                speaker_label: r.speaker_label,
                start_offset_ms: r.start_offset_ms,
                end_offset_ms: r.end_offset_ms,
                text: r.text,
                provenance: AttributionProvenance::Machine,
            })
            .collect();
        let record = TranscriptRecord {
            record_item_id: call.record_item_id,
            call_id: call.id,
            workspace_id: call.workspace_id,
            segments: segments.clone(),
            provenance: SIMULATED_PROVENANCE.to_string(),
            derivation,
        };
        self.save(TRANSCRIPTS, &record.record_item_id.to_hex(), &record)?;
        Ok(segments)
    }

    // ------------------------------------------------ transcript acts

    /// Correct one Segment's speaker (pass rule 4). The corrector
    /// must be a participant of the Call; the new speaker must be
    /// a participant of that Call — assigning a Segment to someone
    /// who was not in the Call is refused (pass §3). The
    /// correction is recorded on the Segment (provenance flips to
    /// human-corrected, with the corrector) and on the Call, for
    /// re-transcription matching.
    pub fn correct_segment_speaker(
        &self,
        ctx: &ActorContext,
        record_item_id: crate::Id,
        segment_id: crate::Id,
        new_speaker_participant_id: crate::Id,
    ) -> DomainResult<TranscriptSegment> {
        let _guard = self.write_guard();
        let mut call = self
            .require_call_by_record(record_item_id)
            .ok()
            .filter(|c| c.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("call record not found"))?;
        let participants = self.call_participants(call.id)?;
        if !participants.iter().any(|p| p.user_id == Some(ctx.user_id)) {
            return Err(DomainError::unauthorised(
                "correcting a segment requires participating in the call",
            ));
        }
        let new_speaker = participants
            .iter()
            .find(|p| p.id == new_speaker_participant_id)
            .ok_or_else(|| {
                DomainError::validation("the corrected speaker must be a call participant")
            })?;
        let mut transcript = self
            .load_transcript(record_item_id)?
            .ok_or_else(|| DomainError::not_found("transcript not found"))?;
        let segment = transcript
            .segments
            .iter_mut()
            .find(|s| s.id == segment_id)
            .ok_or_else(|| DomainError::not_found("segment not found"))?;
        segment.speaker_participant_id = Some(new_speaker.id);
        segment.speaker_label = Some(new_speaker.display_name.clone());
        segment.provenance = AttributionProvenance::HumanCorrected { by: ctx.user_id };
        let corrected = segment.clone();
        call.corrections.push(SegmentCorrection {
            segment_text: corrected.text.clone(),
            segment_start_offset_ms: corrected.start_offset_ms,
            new_speaker_participant_id: new_speaker.id,
            corrected_by: ctx.user_id,
            corrected_at: self.now(),
        });
        self.save(TRANSCRIPTS, &record_item_id.to_hex(), &transcript)?;
        self.save_call(&call)?;
        Ok(corrected)
    }

    /// Re-derive the Transcript from the stored utterances (pass
    /// §4.2 step 4). Human corrections whose Segment text and
    /// start offset match a Segment of the new derivation are
    /// reapplied; the rest are reported in the returned report and
    /// remain listed on the Call record as orphaned corrections —
    /// never silently lost.
    pub fn retranscribe(
        &self,
        ctx: &ActorContext,
        record_item_id: crate::Id,
    ) -> DomainResult<RetranscriptionReport> {
        if self.call_record_access(ctx, record_item_id)?.is_none() {
            return Err(DomainError::not_found("call record not found"));
        }
        let mut call = self.require_call_by_record(record_item_id)?;
        let participants = self.call_participants(call.id)?;
        let port = self.call_media_port();
        let raw = port
            .transcribe(call.id, &participants)
            .map_err(DomainError::ServiceUnavailable)?;
        let previous_derivation = self
            .load_transcript(record_item_id)?
            .map(|t| t.derivation)
            .unwrap_or(0);
        let mut segments = self.materialise_segments(&call, raw, previous_derivation + 1)?;
        let mut reapplied = 0usize;
        let mut orphaned: Vec<SegmentCorrection> = Vec::new();
        for correction in &call.corrections {
            let matched = segments.iter_mut().find(|s| {
                s.text == correction.segment_text
                    && s.start_offset_ms == correction.segment_start_offset_ms
            });
            match matched {
                Some(segment) => {
                    segment.speaker_participant_id = Some(correction.new_speaker_participant_id);
                    segment.speaker_label = participants
                        .iter()
                        .find(|p| p.id == correction.new_speaker_participant_id)
                        .map(|p| p.display_name.clone());
                    segment.provenance = AttributionProvenance::HumanCorrected {
                        by: correction.corrected_by,
                    };
                    reapplied += 1;
                }
                None => orphaned.push(correction.clone()),
            }
        }
        let unreapplied = orphaned.len();
        let _guard = self.write_guard();
        // Persist the reapplied corrections onto the derivation.
        let mut transcript = self
            .load_transcript(record_item_id)?
            .ok_or_else(|| DomainError::not_found("transcript not found"))?;
        transcript.segments = segments;
        self.save(TRANSCRIPTS, &record_item_id.to_hex(), &transcript)?;
        call.orphaned_corrections = orphaned;
        call.transcript_status = ArtifactStatus::Present;
        self.save_call(&call)?;
        self.emit(
            ctx.workspace_id,
            "call.retranscribed",
            Some(ctx.user_id),
            serde_json::json!({
                "call_id": call.id.to_hex(),
                "record_item_id": record_item_id.to_hex(),
                "reapplied": reapplied,
                "unreapplied": unreapplied,
            }),
        )?;
        Ok(RetranscriptionReport {
            reapplied,
            unreapplied,
        })
    }

    /// Edit the Summary (the brief's rule): the edit is attributed
    /// and the generated original is retained verbatim. Requires
    /// Editor standing on the Record (participants hold it through
    /// `call_record_access`).
    pub fn edit_summary(
        &self,
        ctx: &ActorContext,
        record_item_id: crate::Id,
        text: &str,
    ) -> DomainResult<Call> {
        let _guard = self.write_guard();
        match self.call_record_access(ctx, record_item_id)? {
            Some(level) if level >= crate::AccessLevel::Editor => {}
            _ => return Err(DomainError::not_found("call record not found")),
        }
        let mut call = self.require_call_by_record(record_item_id)?;
        let summary = call
            .summary
            .as_mut()
            .ok_or_else(|| DomainError::not_found("summary not found"))?;
        summary.edited_text = Some(text.to_string());
        summary.edited_by = Some(ctx.user_id);
        summary.edited_at = Some(self.now());
        self.save_call(&call)?;
        Ok(call)
    }

    /// Bring a Transcript in as a Document (pass §2.1): creates a
    /// Document Item whose body is the Transcript text, associated
    /// to the Call Record. The Document thereafter has its own
    /// sharing and history, independent of the Call Record — it
    /// survives the Record's deletion by design (pass test 11).
    ///
    /// SEAM (integration): the body text is stored in this
    /// module's `CALL_DOC_BODIES` collection; integration wires it
    /// into the S13 Document record's body store, which this
    /// module does not write directly.
    pub fn transcript_as_document(
        &self,
        ctx: &ActorContext,
        record_item_id: crate::Id,
    ) -> DomainResult<crate::Id> {
        let transcript = self
            .read_transcript(ctx, record_item_id)?
            .ok_or_else(|| DomainError::validation("the call has no transcript"))?;
        let call = self.require_call_by_record(record_item_id)?;
        let mut body = String::new();
        for segment in &transcript.segments {
            let label = segment.speaker_label.as_deref().unwrap_or("Unattributed");
            body.push_str(&format!(
                "[{} ms] {}: {}\n",
                segment.start_offset_ms, label, segment.text
            ));
        }
        let document_id = {
            let _guard = self.write_guard();
            let item =
                self.create_item(ctx, "Document", &format!("Transcript — {}", call.title))?;
            let record = TranscriptDocumentBody {
                document_item_id: item.id,
                record_item_id,
                body,
            };
            self.save(CALL_DOC_BODIES, &item.id.to_hex(), &record)?;
            item.id
        };
        let _ = self.create_structural_link(
            ctx,
            crate::LinkKind::Association,
            crate::Endpoint::Item(document_id),
            crate::Endpoint::Item(record_item_id),
        );
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "call.transcript_exported_as_document",
            "call_record",
            &record_item_id.to_hex(),
            "ok",
            None,
            Some(document_id.to_hex()),
        )?;
        Ok(document_id)
    }

    /// The body stored for a Document created from a Transcript,
    /// readable under the Document's own access (not the Record's).
    pub fn transcript_document_body(
        &self,
        ctx: &ActorContext,
        document_item_id: crate::Id,
    ) -> DomainResult<Option<String>> {
        let item = match self.item_by_id(document_item_id)? {
            Some(item) if item.workspace_id == ctx.workspace_id && !item.deleted => item,
            _ => return Ok(None),
        };
        if self.access_level_for(ctx.user_id, &item)?.is_none() {
            return Ok(None);
        }
        let record: Option<TranscriptDocumentBody> =
            self.load(CALL_DOC_BODIES, &document_item_id.to_hex())?;
        Ok(record.map(|r| r.body))
    }

    // ------------------------------------------------ missed calls

    /// The missed-call sweep (brief WP29, register entry 186):
    /// scheduled Calls whose start has passed and which no
    /// participant ever joined become first-class Missed records —
    /// origin, scheduled time, invitees, no artifacts — and each
    /// invitee receives a Call Outcome inbox entry. Instant Calls
    /// are never scheduled, so an instant Call nobody joins
    /// produces nothing here. Idempotent: a settled Call is no
    /// longer Scheduled, so a second sweep finds nothing to do.
    pub fn settle_missed_calls(&self, workspace_id: crate::Id) -> DomainResult<Vec<Call>> {
        let now = self.now();
        let due: Vec<Call> = self
            .scan::<Call>(CALLS, "")?
            .into_iter()
            .filter(|c| {
                c.workspace_id == workspace_id
                    && c.state == CallState::Scheduled
                    && c.scheduled_start.map(|s| s < now).unwrap_or(false)
            })
            .collect();
        let mut missed = Vec::new();
        for mut call in due {
            if !self.call_participants(call.id)?.is_empty() {
                // Someone joined: the Call is live or ended, never
                // missed. (A join transitions it out of Scheduled;
                // this guard covers a join racing the sweep.)
                continue;
            }
            {
                let _guard = self.write_guard();
                call.state = CallState::Missed;
                call.recording_status = ArtifactStatus::NotProduced;
                call.transcript_status = ArtifactStatus::NotProduced;
                call.summary_status = ArtifactStatus::NotProduced;
                self.save_call(&call)?;
            }
            // Invitees must be able to open the Missed record for
            // the inbox intake to accept their entries (intake
            // checks access): the starter grants each invitee
            // Viewer standing on the Record, an ordinary S02 grant.
            if let Some(membership) = self.active_membership(workspace_id, call.starter_id)? {
                let starter_ctx = ActorContext {
                    user_id: call.starter_id,
                    workspace_id,
                    membership_id: membership.id,
                    role: membership.role,
                };
                for invitee in &call.invitees {
                    let _ = self.grant_access(
                        &starter_ctx,
                        call.record_item_id,
                        *invitee,
                        crate::AccessLevel::Viewer,
                    );
                }
            }
            let seq = self.emit(
                workspace_id,
                "call.missed",
                Some(call.starter_id),
                serde_json::json!({
                    "call_id": call.id.to_hex(),
                    "record_item_id": call.record_item_id.to_hex(),
                }),
            )?;
            for invitee in &call.invitees {
                self.raise_inbox_entry(
                    workspace_id,
                    *invitee,
                    call.record_item_id,
                    crate::InboxReason::CallOutcome,
                    &call.starter_id.to_hex(),
                    seq,
                )?;
            }
            missed.push(call);
        }
        Ok(missed)
    }

    // ------------------------------------------------ retention

    /// Apply the Call artifact retention policy to one Workspace
    /// (register entry 187). Live and scheduled Calls are never
    /// touched; under `OlderThan`, artifacts of Calls that ended
    /// longer ago than the bound are removed — Recording File
    /// marked deleted, Transcript derivation deleted, Summary
    /// cleared — each removal is named in the returned report and
    /// the Record's artifact statuses say `Removed` plainly.
    pub fn apply_call_retention(
        &self,
        workspace_id: crate::Id,
        policy: RetentionPolicy,
    ) -> DomainResult<Vec<RetentionRemoval>> {
        let bound = match policy {
            RetentionPolicy::RetainUntilDeleted => return Ok(Vec::new()),
            RetentionPolicy::OlderThan(millis) => millis,
        };
        let now = self.now();
        let ended: Vec<Call> = self
            .scan::<Call>(CALLS, "")?
            .into_iter()
            .filter(|c| {
                c.workspace_id == workspace_id
                    && c.state == CallState::Ended
                    && c.ended_at.map(|e| now - e > bound).unwrap_or(false)
            })
            .collect();
        let mut removals = Vec::new();
        for mut call in ended {
            let mut removed: Vec<String> = Vec::new();
            let _guard = self.write_guard();
            if call.recording_status == ArtifactStatus::Present {
                if let Some(file_id) = call.recording_file_id.take() {
                    if let Some(mut file) = self.file_by_id(file_id)? {
                        file.state = crate::FileState::Deleted;
                        file.deleted_at = Some(now);
                        let blob_id = file.blob_id.clone();
                        self.save(coll::FILES, &file.item_id.to_hex(), &file)?;
                        let _ = self.store.remove_blob(&blob_id);
                    }
                }
                call.recording_status = ArtifactStatus::Removed;
                removed.push("recording".to_string());
            }
            if call.transcript_status == ArtifactStatus::Present {
                self.delete_record(TRANSCRIPTS, &call.record_item_id.to_hex())?;
                call.transcript_status = ArtifactStatus::Removed;
                removed.push("transcript".to_string());
            }
            if call.summary_status == ArtifactStatus::Present {
                call.summary = None;
                call.summary_status = ArtifactStatus::Removed;
                removed.push("summary".to_string());
            }
            if !removed.is_empty() {
                self.save_call(&call)?;
                removals.push(RetentionRemoval {
                    call_id: call.id,
                    record_item_id: call.record_item_id,
                    removed,
                });
            }
        }
        Ok(removals)
    }
}

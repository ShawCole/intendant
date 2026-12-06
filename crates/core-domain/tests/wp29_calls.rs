//! WP29 acceptance tests, from the S18 pass Section 11, exercised
//! at the domain / media-port contract.
//!
//! HONESTY BOUNDARY (the M3/M4 pattern, register entry 185): no
//! live media wire exists in this environment and no live call is
//! placed or claimed here. Call signalling, lifecycle, sharing,
//! records, and artifacts are real product behaviour; media
//! transport and transcription sit behind the declared media port
//! in `calls.rs`, and every assertion below that touches media
//! runs against the port's simulated counterpart. The stream is
//! stood in for by `note_utterance` (what a participant said, at
//! what offset), the Summary is the counterpart's deterministic
//! derivation (attendance plus Segments containing "decided" /
//! "agreed"), and every media output carries the provenance
//! string "simulated".

use intendant_core_domain::calls::{
    ArtifactStatus, AttributionProvenance, CallOrigin, CallSharing, CallState, MeetingLinkTarget,
    ParticipantIdentityClass, RetentionPolicy,
};
use intendant_core_domain::foundation::{TestClock, TestEntropy};
use intendant_core_domain::inbox::InboxView;
use intendant_core_domain::messaging::ChannelVisibility;
use intendant_core_domain::{ActorContext, Config, Domain, Id, InboxReason, Role};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: ActorContext,
    member_ctx: ActorContext,
    outsider_ctx: ActorContext,
    ws: intendant_core_domain::Workspace,
}

fn rig() -> Rig {
    // The media port state is process-wide (as a real media
    // service state would be), keyed by call id; each rig
    // therefore draws a unique entropy seed so call ids never
    // collide across tests running in one process.
    static SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seed = 2929 + SEED.fetch_add(1, std::sync::atomic::Ordering::SeqCst) * 100_003;
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(seed)),
        Config::default(),
    );
    let (_u, tokens) = domain
        .complete_provider_sign_in("owner@example.com", "Owner")
        .unwrap();
    let ws = domain
        .create_workspace(&tokens.access_token, "Team", false)
        .unwrap();
    let owner_ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
    let join = |email: &str, name: &str| {
        let inv = domain
            .invite_member(&owner_ctx, email, Role::Member)
            .unwrap();
        let (_u, t) = domain.complete_provider_sign_in(email, name).unwrap();
        domain.accept_invitation(&t.access_token, inv.id).unwrap();
        domain.actor_context(&t.access_token, ws.id).unwrap()
    };
    let member_ctx = join("member@example.com", "Member");
    let outsider_ctx = join("outsider@example.com", "Outsider");
    Rig {
        domain,
        clock,
        owner_ctx,
        member_ctx,
        outsider_ctx,
        ws,
    }
}

/// An instant Call from the owner with the member invited, both in.
fn live_instant_call(rig: &Rig) -> intendant_core_domain::calls::Call {
    let call = rig
        .domain
        .start_call(
            &rig.owner_ctx,
            CallOrigin::Instant {
                invitees: vec![rig.member_ctx.user_id],
            },
        )
        .unwrap();
    rig.domain.join_call(&rig.member_ctx, call.id).unwrap();
    call
}

#[test]
fn origin_privacy_defaults_team_space_vs_private() {
    let rig = rig();
    // Team-visible channel: the Record is shared with the team.
    let channel = rig
        .domain
        .create_channel(
            &rig.owner_ctx,
            "general",
            ChannelVisibility::TeamVisible,
            None,
            &[rig.member_ctx.user_id],
        )
        .unwrap();
    let call = rig
        .domain
        .start_call(
            &rig.owner_ctx,
            CallOrigin::Space {
                space_id: channel.space_id,
            },
        )
        .unwrap();
    assert_eq!(call.sharing, CallSharing::Team);
    // A team member who never joined can open the Record.
    rig.domain
        .get_call_record(&rig.outsider_ctx, call.record_item_id)
        .unwrap();

    // Private channel: the Record is private to its participants.
    let private = rig
        .domain
        .create_channel(
            &rig.owner_ctx,
            "quiet",
            ChannelVisibility::Private,
            None,
            &[rig.member_ctx.user_id],
        )
        .unwrap();
    let call = rig
        .domain
        .start_call(
            &rig.owner_ctx,
            CallOrigin::Space {
                space_id: private.space_id,
            },
        )
        .unwrap();
    assert_eq!(call.sharing, CallSharing::ParticipantsOnly);
    assert!(rig
        .domain
        .get_call_record(&rig.outsider_ctx, call.record_item_id)
        .is_err());

    // Direct message: likewise private to its two participants.
    let dm = rig
        .domain
        .open_direct_message(&rig.owner_ctx, rig.member_ctx.user_id)
        .unwrap();
    let call = rig
        .domain
        .start_call(
            &rig.owner_ctx,
            CallOrigin::Space {
                space_id: dm.space_id,
            },
        )
        .unwrap();
    assert_eq!(call.sharing, CallSharing::ParticipantsOnly);
    assert!(rig
        .domain
        .get_call_record(&rig.outsider_ctx, call.record_item_id)
        .is_err());
}

#[test]
fn starting_in_a_space_requires_participation() {
    let rig = rig();
    let channel = rig
        .domain
        .create_channel(
            &rig.owner_ctx,
            "members-only",
            ChannelVisibility::Private,
            None,
            &[],
        )
        .unwrap();
    // The outsider does not participate in this space.
    assert!(rig
        .domain
        .start_call(
            &rig.outsider_ctx,
            CallOrigin::Space {
                space_id: channel.space_id
            }
        )
        .is_err());
}

#[test]
fn participant_retains_record_access_guest_has_none() {
    let rig = rig();
    let call = live_instant_call(&rig);
    rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    // The signed-in participant retains access after the Call.
    let view = rig
        .domain
        .get_call_record(&rig.member_ctx, call.record_item_id)
        .unwrap();
    assert_eq!(view.call.state, CallState::Ended);
    // A member who was not in the Call has none.
    assert!(rig
        .domain
        .get_call_record(&rig.outsider_ctx, call.record_item_id)
        .is_err());

    // A Guest by link retains nothing: their entry carries no
    // user identity, and the link joins nobody once the Call ends.
    let call = rig
        .domain
        .start_call(&rig.owner_ctx, CallOrigin::Instant { invitees: vec![] })
        .unwrap();
    let (_link, token) = rig
        .domain
        .create_meeting_link(&rig.owner_ctx, MeetingLinkTarget::ExistingCall(call.id))
        .unwrap();
    let guest = rig.domain.join_via_link(&token, "Candidate").unwrap();
    assert_eq!(guest.identity_class, ParticipantIdentityClass::Guest);
    assert_eq!(guest.user_id, None);
    rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    assert!(rig.domain.join_via_link(&token, "Candidate").is_err());
}

#[test]
fn notice_invariant_visible_to_mid_call_guest_joiner() {
    let rig = rig();
    let call = rig
        .domain
        .start_call(&rig.owner_ctx, CallOrigin::Instant { invitees: vec![] })
        .unwrap();
    let (_link, token) = rig
        .domain
        .create_meeting_link(&rig.owner_ctx, MeetingLinkTarget::ExistingCall(call.id))
        .unwrap();
    // The Guest joins ten minutes in; the notice is shown at join
    // because the recording state is readable by every participant.
    rig.clock.advance(600_000);
    let guest = rig.domain.join_via_link(&token, "Late Guest").unwrap();
    let view = rig
        .domain
        .call_state_for_participant(call.id, guest.id)
        .unwrap();
    assert!(view.call.recording_on);
    assert!(view.call.recording_notice_visible());
    // And the off state, where chosen with standing, is itself
    // visible to all.
    rig.domain
        .set_recording(&rig.owner_ctx, call.id, false)
        .unwrap();
    let view = rig
        .domain
        .call_state_for_participant(call.id, guest.id)
        .unwrap();
    assert!(!view.call.recording_on);
    assert!(!view.call.recording_notice_visible());
    // A participant without standing cannot toggle it.
    let call2 = live_instant_call(&rig);
    assert!(rig
        .domain
        .set_recording(&rig.member_ctx, call2.id, false)
        .is_err());
}

#[test]
fn meeting_link_revoked_joins_nobody_and_empty_name_refused() {
    let rig = rig();
    let call = rig
        .domain
        .start_call(&rig.owner_ctx, CallOrigin::Instant { invitees: vec![] })
        .unwrap();
    let (link, token) = rig
        .domain
        .create_meeting_link(&rig.owner_ctx, MeetingLinkTarget::ExistingCall(call.id))
        .unwrap();
    // Empty and over-long guest names are refused.
    assert!(rig.domain.join_via_link(&token, "").is_err());
    assert!(rig.domain.join_via_link(&token, "   ").is_err());
    assert!(rig.domain.join_via_link(&token, &"x".repeat(101)).is_err());
    // Only the creator may revoke.
    assert!(rig
        .domain
        .revoke_meeting_link(&rig.member_ctx, link.id)
        .is_err());
    rig.domain
        .revoke_meeting_link(&rig.owner_ctx, link.id)
        .unwrap();
    // A revoked link joins nobody and discloses nothing.
    assert!(rig.domain.join_via_link(&token, "Guest").is_err());
    assert!(rig
        .domain
        .call_participants(call.id)
        .unwrap()
        .iter()
        .all(|p| p.identity_class == ParticipantIdentityClass::Member));
}

#[test]
fn rejoin_is_one_participant_with_two_intervals() {
    let rig = rig();
    let call = rig
        .domain
        .start_call(
            &rig.owner_ctx,
            CallOrigin::Instant {
                invitees: vec![rig.member_ctx.user_id],
            },
        )
        .unwrap();
    let first = rig.domain.join_call(&rig.member_ctx, call.id).unwrap();
    rig.domain.leave_participant(call.id, first.id).unwrap();
    let second = rig.domain.join_call(&rig.member_ctx, call.id).unwrap();
    assert_eq!(first.id, second.id, "rejoin is the same participant entry");
    rig.domain.leave_participant(call.id, second.id).unwrap();
    let participants = rig.domain.call_participants(call.id).unwrap();
    let mine: Vec<_> = participants
        .iter()
        .filter(|p| p.user_id == Some(rig.member_ctx.user_id))
        .collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].intervals.len(), 2);
    assert!(mine[0].intervals.iter().all(|i| i.left_at.is_some()));
}

#[test]
fn artifacts_arrive_in_order_and_transcription_failure_is_plain() {
    let rig = rig();
    // Happy path: Recording, Transcript, Summary all present.
    let call = live_instant_call(&rig);
    let owner_entry = rig
        .domain
        .call_participants(call.id)
        .unwrap()
        .into_iter()
        .find(|p| p.user_id == Some(rig.owner_ctx.user_id))
        .unwrap();
    rig.domain
        .note_utterance(call.id, owner_entry.id, "We decided to ship it", 0);
    let ended = rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    assert_eq!(ended.recording_status, ArtifactStatus::Present);
    assert_eq!(ended.transcript_status, ArtifactStatus::Present);
    assert_eq!(ended.summary_status, ArtifactStatus::Present);
    assert!(ended.recording_file_id.is_some());
    let file = rig
        .domain
        .file_by_id(ended.recording_file_id.unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(file.source_item_id, Some(call.record_item_id));
    let summary = ended.summary.as_ref().unwrap();
    assert_eq!(summary.provenance, "simulated");
    assert!(summary.text().contains("We decided to ship it"));

    // Failure: transcription fails; the Recording still plays, the
    // Transcript is marked Failed, and no Transcript is fabricated.
    let call = live_instant_call(&rig);
    rig.domain.set_media_fail_transcription(call.id, true);
    let ended = rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    assert_eq!(ended.recording_status, ArtifactStatus::Present);
    assert!(ended.recording_file_id.is_some());
    assert_eq!(ended.transcript_status, ArtifactStatus::Failed);
    assert_eq!(ended.summary_status, ArtifactStatus::Present);
    assert!(rig
        .domain
        .read_transcript(&rig.owner_ctx, call.record_item_id)
        .unwrap()
        .is_none());
}

#[test]
fn unattributed_segments_and_speaker_correction() {
    let rig = rig();
    let call = live_instant_call(&rig);
    let member_entry = rig
        .domain
        .call_participants(call.id)
        .unwrap()
        .into_iter()
        .find(|p| p.user_id == Some(rig.member_ctx.user_id))
        .unwrap();
    // An utterance whose speaker reference matches no participant
    // is unattributed — never guessed.
    rig.domain
        .note_utterance(call.id, Id::from_counter(999_999), "mystery voice", 0);
    rig.domain
        .note_utterance(call.id, member_entry.id, "hello from member", 1_000);
    rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    let transcript = rig
        .domain
        .read_transcript(&rig.owner_ctx, call.record_item_id)
        .unwrap()
        .unwrap();
    assert_eq!(transcript.segments.len(), 2);
    assert_eq!(transcript.segments[0].speaker_participant_id, None);
    assert_eq!(transcript.segments[0].speaker_label, None);
    assert_eq!(
        transcript.segments[1].speaker_participant_id,
        Some(member_entry.id)
    );

    // Correction: a participant corrects the unattributed Segment
    // to a participant; provenance flips to human-corrected.
    let segment_id = transcript.segments[0].id;
    let corrected = rig
        .domain
        .correct_segment_speaker(
            &rig.member_ctx,
            call.record_item_id,
            segment_id,
            member_entry.id,
        )
        .unwrap();
    assert_eq!(corrected.speaker_participant_id, Some(member_entry.id));
    assert_eq!(
        corrected.provenance,
        AttributionProvenance::HumanCorrected {
            by: rig.member_ctx.user_id
        }
    );
    // Assigning to someone who was not in the Call is refused.
    assert!(rig
        .domain
        .correct_segment_speaker(
            &rig.member_ctx,
            call.record_item_id,
            segment_id,
            rig.outsider_ctx.user_id,
        )
        .is_err());
    // A non-participant cannot correct at all.
    assert!(rig
        .domain
        .correct_segment_speaker(
            &rig.outsider_ctx,
            call.record_item_id,
            segment_id,
            member_entry.id,
        )
        .is_err());
}

#[test]
fn retranscription_reapplies_matched_and_reports_unmatched() {
    let rig = rig();
    let call = live_instant_call(&rig);
    let entries = rig.domain.call_participants(call.id).unwrap();
    let owner_entry = entries
        .iter()
        .find(|p| p.user_id == Some(rig.owner_ctx.user_id))
        .unwrap()
        .clone();
    let member_entry = entries
        .iter()
        .find(|p| p.user_id == Some(rig.member_ctx.user_id))
        .unwrap()
        .clone();
    rig.domain
        .note_utterance(call.id, owner_entry.id, "first line", 0);
    rig.domain
        .note_utterance(call.id, owner_entry.id, "second line", 5_000);
    rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    let transcript = rig
        .domain
        .read_transcript(&rig.owner_ctx, call.record_item_id)
        .unwrap()
        .unwrap();
    // Correct both Segments to the member.
    for segment in &transcript.segments {
        rig.domain
            .correct_segment_speaker(
                &rig.owner_ctx,
                call.record_item_id,
                segment.id,
                member_entry.id,
            )
            .unwrap();
    }
    // The capture changes between derivations: the second
    // utterance is gone, so its correction cannot be reapplied.
    rig.domain.media_drop_utterance(call.id, 5_000);
    let report = rig
        .domain
        .retranscribe(&rig.owner_ctx, call.record_item_id)
        .unwrap();
    assert_eq!(report.reapplied, 1);
    assert_eq!(report.unreapplied, 1);
    // The unreapplied correction is reported, not lost.
    let view = rig
        .domain
        .get_call_record(&rig.owner_ctx, call.record_item_id)
        .unwrap();
    assert_eq!(view.call.orphaned_corrections.len(), 1);
    assert_eq!(
        view.call.orphaned_corrections[0].segment_text,
        "second line"
    );
    // The reapplied correction is present in the new derivation.
    let transcript = view.transcript.unwrap();
    assert_eq!(transcript.derivation, 2);
    assert_eq!(transcript.segments.len(), 1);
    assert_eq!(
        transcript.segments[0].speaker_participant_id,
        Some(member_entry.id)
    );
    assert_eq!(
        transcript.segments[0].provenance,
        AttributionProvenance::HumanCorrected {
            by: rig.owner_ctx.user_id
        }
    );
}

#[test]
fn missed_scheduled_call_is_a_record_with_inbox_entry_instant_is_not() {
    let rig = rig();
    let scheduled = rig
        .domain
        .schedule_call(
            &rig.owner_ctx,
            CallOrigin::Event {
                event_id: Id::from_counter(4242),
            },
            T0 + 60_000,
            vec![rig.member_ctx.user_id],
        )
        .unwrap();
    assert_eq!(scheduled.state, CallState::Scheduled);
    // An instant Call nobody joins produces no record from the sweep.
    let _instant = rig
        .domain
        .start_call(&rig.owner_ctx, CallOrigin::Instant { invitees: vec![] })
        .unwrap();
    rig.clock.advance(120_000);
    let missed = rig.domain.settle_missed_calls(rig.ws.id).unwrap();
    assert_eq!(missed.len(), 1);
    assert_eq!(missed[0].id, scheduled.id);
    assert_eq!(missed[0].state, CallState::Missed);
    // No artifacts on a Missed record.
    assert_eq!(missed[0].recording_status, ArtifactStatus::NotProduced);
    assert_eq!(missed[0].transcript_status, ArtifactStatus::NotProduced);
    assert_eq!(missed[0].summary_status, ArtifactStatus::NotProduced);
    assert!(missed[0].recording_file_id.is_none());
    // The invitee can open the Missed record and has a Call
    // Outcome inbox entry for it.
    rig.domain
        .get_call_record(&rig.member_ctx, scheduled.record_item_id)
        .unwrap();
    let entries = rig
        .domain
        .list_inbox(&rig.member_ctx, InboxView::Default, None, 0)
        .unwrap();
    let entry = entries
        .iter()
        .find(|e| e.target_item_id == scheduled.record_item_id)
        .expect("a Call Outcome entry for the missed call");
    assert!(entry
        .reasons
        .iter()
        .any(|r| r.reason == InboxReason::CallOutcome));
    // The sweep is idempotent.
    assert!(rig
        .domain
        .settle_missed_calls(rig.ws.id)
        .unwrap()
        .is_empty());
}

#[test]
fn sharing_widening_is_audited_and_refusal_is_audited() {
    let rig = rig();
    let call = live_instant_call(&rig);
    // A participant without standing attempts to widen to a
    // Public Link: refused, and the attempt is audit-logged.
    assert!(rig
        .domain
        .adjust_sharing(&rig.member_ctx, call.id, CallSharing::PublicLink)
        .is_err());
    // The starter widens: accepted, scope stored on the Record.
    let updated = rig
        .domain
        .adjust_sharing(&rig.owner_ctx, call.id, CallSharing::PublicLink)
        .unwrap();
    assert_eq!(updated.sharing, CallSharing::PublicLink);
    let audit = rig.domain.list_audit(&rig.owner_ctx, 0, 200).unwrap();
    let sharing_entries: Vec<_> = audit
        .iter()
        .filter(|e| e.act == "call.sharing_changed")
        .collect();
    assert!(sharing_entries.iter().any(|e| e.outcome == "refused"));
    assert!(sharing_entries
        .iter()
        .any(|e| e.outcome == "ok" && e.new_value.as_deref() == Some("public_link")));
    // Narrowing never removes a participant's own access (the
    // retention floor): back to participants-only, the member
    // still opens the Record after the Call ends.
    rig.domain
        .adjust_sharing(&rig.owner_ctx, call.id, CallSharing::ParticipantsOnly)
        .unwrap();
    rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    rig.domain
        .get_call_record(&rig.member_ctx, call.record_item_id)
        .unwrap();
}

#[test]
fn record_shares_as_a_unit() {
    let rig = rig();
    let call = live_instant_call(&rig);
    let owner_entry = rig
        .domain
        .call_participants(call.id)
        .unwrap()
        .into_iter()
        .find(|p| p.user_id == Some(rig.owner_ctx.user_id))
        .unwrap();
    rig.domain
        .note_utterance(call.id, owner_entry.id, "the budget is agreed", 0);
    rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    // Transcript readable exactly when the Record is readable.
    let found = rig
        .domain
        .search_transcript(&rig.member_ctx, call.record_item_id, "budget")
        .unwrap();
    assert_eq!(found.len(), 1);
    assert!(rig
        .domain
        .read_transcript(&rig.outsider_ctx, call.record_item_id)
        .is_err());
    assert!(rig
        .domain
        .search_transcript(&rig.outsider_ctx, call.record_item_id, "budget")
        .is_err());
}

#[test]
fn summary_is_editable_with_generated_original_retained() {
    let rig = rig();
    let call = live_instant_call(&rig);
    rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    let before = rig
        .domain
        .get_call_record(&rig.owner_ctx, call.record_item_id)
        .unwrap()
        .call
        .summary
        .unwrap();
    let generated = before.generated_text.clone();
    let edited = rig
        .domain
        .edit_summary(&rig.member_ctx, call.record_item_id, "Human summary.")
        .unwrap();
    let summary = edited.summary.unwrap();
    assert_eq!(summary.text(), "Human summary.");
    assert_eq!(
        summary.generated_text, generated,
        "original retained verbatim"
    );
    assert_eq!(summary.edited_by, Some(rig.member_ctx.user_id));
}

#[test]
fn transcript_as_document_survives_as_its_own_item() {
    let rig = rig();
    let call = live_instant_call(&rig);
    let owner_entry = rig
        .domain
        .call_participants(call.id)
        .unwrap()
        .into_iter()
        .find(|p| p.user_id == Some(rig.owner_ctx.user_id))
        .unwrap();
    rig.domain
        .note_utterance(call.id, owner_entry.id, "document me", 0);
    rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    let document_id = rig
        .domain
        .transcript_as_document(&rig.owner_ctx, call.record_item_id)
        .unwrap();
    let body = rig
        .domain
        .transcript_document_body(&rig.owner_ctx, document_id)
        .unwrap()
        .expect("the document carries the transcript body");
    assert!(body.contains("document me"));
    // The Document is its own Item: an outsider to the Call who
    // holds no grant on the Document reads nothing of it either.
    assert!(rig
        .domain
        .transcript_document_body(&rig.outsider_ctx, document_id)
        .unwrap()
        .is_none());
}

#[test]
fn retention_default_keeps_and_older_than_removes_ended_only() {
    let rig = rig();
    let call = live_instant_call(&rig);
    let owner_entry = rig
        .domain
        .call_participants(call.id)
        .unwrap()
        .into_iter()
        .find(|p| p.user_id == Some(rig.owner_ctx.user_id))
        .unwrap();
    rig.domain
        .note_utterance(call.id, owner_entry.id, "keep or remove", 0);
    rig.domain.end_call(&rig.owner_ctx, call.id).unwrap();
    // A second, still-live Call in the same workspace.
    let live = rig
        .domain
        .start_call(&rig.owner_ctx, CallOrigin::Instant { invitees: vec![] })
        .unwrap();

    // Default policy: retain until deleted — nothing removed.
    let removed = rig
        .domain
        .apply_call_retention(rig.ws.id, RetentionPolicy::RetainUntilDeleted)
        .unwrap();
    assert!(removed.is_empty());
    assert!(rig
        .domain
        .read_transcript(&rig.owner_ctx, call.record_item_id)
        .unwrap()
        .is_some());

    // OlderThan: after time passes, the ended Call's artifacts go;
    // the live Call is never touched.
    rig.clock.advance(10_000);
    let removed = rig
        .domain
        .apply_call_retention(rig.ws.id, RetentionPolicy::OlderThan(5_000))
        .unwrap();
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].call_id, call.id);
    assert_eq!(
        removed[0].removed,
        vec![
            "recording".to_string(),
            "transcript".to_string(),
            "summary".to_string()
        ]
    );
    let view = rig
        .domain
        .get_call_record(&rig.owner_ctx, call.record_item_id)
        .unwrap();
    assert_eq!(view.call.recording_status, ArtifactStatus::Removed);
    assert_eq!(view.call.transcript_status, ArtifactStatus::Removed);
    assert_eq!(view.call.summary_status, ArtifactStatus::Removed);
    assert!(view.transcript.is_none());
    let live_now = rig.domain.get_call(live.id).unwrap().unwrap();
    assert_eq!(live_now.state, CallState::Live);
    assert_eq!(live_now.recording_status, ArtifactStatus::Processing);
}

#[test]
fn scheduled_meeting_link_call_and_guest_join() {
    let rig = rig();
    let (link, token) = rig
        .domain
        .create_meeting_link(
            &rig.owner_ctx,
            MeetingLinkTarget::Scheduled {
                scheduled_start: T0 + 60_000,
                invitees: vec![rig.member_ctx.user_id],
                title: "Interview".to_string(),
            },
        )
        .unwrap();
    let call = rig.domain.get_call(link.call_id).unwrap().unwrap();
    assert_eq!(call.state, CallState::Scheduled);
    assert_eq!(call.title, "Interview");
    // The link is reusable until revoked: two guests join under
    // their own names, each labelled external.
    let first = rig.domain.join_via_link(&token, "Candidate One").unwrap();
    let second = rig.domain.join_via_link(&token, "Candidate Two").unwrap();
    assert_ne!(first.id, second.id);
    let live = rig.domain.get_call(link.call_id).unwrap().unwrap();
    assert_eq!(live.state, CallState::Live);
    let participants = rig.domain.call_participants(call.id).unwrap();
    assert_eq!(
        participants
            .iter()
            .filter(|p| p.identity_class == ParticipantIdentityClass::Guest)
            .count(),
        2
    );
}

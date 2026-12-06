//! WP5 acceptance tests, drawn from the S07 Section 11 matrix.

use intendant_core_domain::foundation::{sha256_hex, TestClock, TestEntropy};
use intendant_core_domain::{
    AccessLevel, AnchorContext, CollectionView, Config, Domain, Endpoint, FileOrigin, FileState,
    Role, SpaceKind,
};
use intendant_core_store::MemStore;
use std::sync::Arc;

const T0: i64 = 1_700_000_000_000;

struct Rig {
    domain: Domain<MemStore>,
    clock: Arc<TestClock>,
    owner_ctx: intendant_core_domain::ActorContext,
    ws: intendant_core_domain::Workspace,
    owner_token: String,
}

fn rig() -> Rig {
    let clock = Arc::new(TestClock::new(T0));
    let domain = Domain::new(
        MemStore::new(),
        clock.clone(),
        Arc::new(TestEntropy::new(31)),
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
        owner_token: token,
    }
}

fn add_member(
    rig: &Rig,
    email: &str,
) -> (
    intendant_core_domain::UserAccount,
    intendant_core_domain::ActorContext,
    String,
) {
    let invitation = rig
        .domain
        .invite_member(&rig.owner_ctx, email, Role::Member)
        .unwrap();
    let (user, tokens) = rig
        .domain
        .complete_provider_sign_in(email, "Member")
        .unwrap();
    rig.domain
        .accept_invitation(&tokens.access_token, invitation.id)
        .unwrap();
    let ctx = rig
        .domain
        .actor_context(&tokens.access_token, rig.ws.id)
        .unwrap();
    (user, ctx, tokens.access_token)
}

#[test]
fn test1_upload_into_folder_is_ready_with_text_and_preview() {
    let rig = rig();
    let folder = rig
        .domain
        .create_folder(&rig.owner_ctx, "Docs", None)
        .unwrap();
    let file = rig
        .domain
        .upload_file(
            &rig.owner_ctx,
            "notes.txt",
            Some(folder.id),
            "text/plain",
            b"hello world",
        )
        .unwrap();
    assert_eq!(file.state, FileState::Ready);
    assert_eq!(file.folder_id, Some(folder.id));
    assert_eq!(file.extracted_text.as_deref(), Some("hello world"));
    assert!(file.preview_available);
    assert_eq!(file.fingerprint, sha256_hex(b"hello world"));
    let listed = rig
        .domain
        .list_collection(&rig.owner_ctx, CollectionView::Folder, Some(folder.id), 0)
        .unwrap();
    assert_eq!(listed.len(), 1);
}

#[test]
fn test2_attachment_ingestion_is_idempotent_per_position() {
    let rig = rig();
    let message = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Mail message")
        .unwrap();
    for round in 0..2 {
        for position in 0..2 {
            rig.domain
                .ingest_attachment(
                    &rig.owner_ctx,
                    message.id,
                    position,
                    &format!("att{position}.txt"),
                    "text/plain",
                    b"data",
                    FileOrigin::MailAttachment,
                )
                .unwrap();
        }
        let _ = round;
    }
    let all = rig
        .domain
        .list_collection(&rig.owner_ctx, CollectionView::MailAttachments, None, 0)
        .unwrap();
    assert_eq!(all.len(), 2, "re-ingestion must not duplicate");
    // Each file is attachment-linked to the message.
    let backs = rig
        .domain
        .backlinks(&rig.owner_ctx, Endpoint::Item(message.id), 0)
        .unwrap();
    assert_eq!(backs.len(), 2);
}

#[test]
fn test3_10_mail_attachments_hidden_from_default_list_only() {
    let rig = rig();
    let message = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Mail message")
        .unwrap();
    rig.domain
        .ingest_attachment(
            &rig.owner_ctx,
            message.id,
            0,
            "contract.txt",
            "text/plain",
            b"terms",
            FileOrigin::MailAttachment,
        )
        .unwrap();
    rig.domain
        .upload_file(&rig.owner_ctx, "mine.txt", None, "text/plain", b"mine")
        .unwrap();
    let default = rig
        .domain
        .list_collection(&rig.owner_ctx, CollectionView::Default, None, 0)
        .unwrap();
    assert_eq!(default.len(), 1);
    assert_eq!(default[0].name, "mine.txt");
    let mail = rig
        .domain
        .list_collection(&rig.owner_ctx, CollectionView::MailAttachments, None, 0)
        .unwrap();
    assert_eq!(mail.len(), 1);
    assert_eq!(mail[0].name, "contract.txt");
}

#[test]
fn test3b_attachment_inherits_its_sources_sharing() {
    let rig = rig();
    let (member, _mctx, _mt) = add_member(&rig, "m@example.com");
    let message = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Private mail")
        .unwrap();
    let file = rig
        .domain
        .ingest_attachment(
            &rig.owner_ctx,
            message.id,
            0,
            "secret.txt",
            "text/plain",
            b"secret",
            FileOrigin::MailAttachment,
        )
        .unwrap();
    let file_item = rig.domain.require_item(file.item_id).unwrap();
    // Before the source is shared, the member sees nothing.
    assert_eq!(
        rig.domain.access_level_for(member.id, &file_item).unwrap(),
        None
    );
    // Share the source into a space the member belongs to: the file
    // follows the source's sharing exactly.
    let space = rig
        .domain
        .create_space(&rig.owner_ctx, SpaceKind::Private, "room")
        .unwrap();
    rig.domain
        .add_participant(&rig.owner_ctx, space.id, member.id)
        .unwrap();
    rig.domain
        .place_item_in_space(&rig.owner_ctx, space.id, message.id, AccessLevel::Viewer)
        .unwrap();
    assert_eq!(
        rig.domain.access_level_for(member.id, &file_item).unwrap(),
        Some(AccessLevel::Viewer)
    );
}

#[test]
fn test7_zero_byte_text_file_is_a_normal_ready_file() {
    let rig = rig();
    let file = rig
        .domain
        .upload_file(&rig.owner_ctx, "empty.txt", None, "text/plain", b"")
        .unwrap();
    assert_eq!(file.state, FileState::Ready);
    assert_eq!(file.extracted_text, None);
    assert!(!file.preview_available);
}

#[test]
fn test8_size_ceiling_is_exact() {
    let rig = rig();
    let ceiling = rig.domain.config.file_ceiling_bytes as usize;
    let at = vec![7u8; ceiling];
    let file = rig
        .domain
        .upload_file(
            &rig.owner_ctx,
            "big.bin",
            None,
            "application/octet-stream",
            &at,
        )
        .unwrap();
    assert_eq!(file.size, ceiling as u64);
    let over = vec![7u8; ceiling + 1];
    let err = rig
        .domain
        .upload_file(
            &rig.owner_ctx,
            "big.bin",
            None,
            "application/octet-stream",
            &over,
        )
        .unwrap_err();
    assert_eq!(err.class(), "validation");
    assert!(err.message().contains("limit"));
}

#[test]
fn test9_identical_uploads_are_separate_files() {
    let rig = rig();
    let a = rig
        .domain
        .upload_file(&rig.owner_ctx, "dup.txt", None, "text/plain", b"same")
        .unwrap();
    let b = rig
        .domain
        .upload_file(&rig.owner_ctx, "dup.txt", None, "text/plain", b"same")
        .unwrap();
    assert_ne!(a.item_id, b.item_id);
    assert_eq!(a.fingerprint, b.fingerprint);
}

#[test]
fn test14_interrupted_upload_creates_no_visible_file() {
    let rig = rig();
    let session = rig
        .domain
        .begin_upload(&rig.owner_ctx, "part.txt", None, 10, "text/plain")
        .unwrap();
    rig.domain
        .upload_chunk(&rig.owner_ctx, session.id, b"abc")
        .unwrap();
    assert!(rig
        .domain
        .complete_upload(&rig.owner_ctx, session.id)
        .is_err());
    let listed = rig
        .domain
        .list_collection(&rig.owner_ctx, CollectionView::Default, None, 0)
        .unwrap();
    assert_eq!(listed.len(), 0);
}

#[test]
fn test15_quarantine_blocks_everyone_and_d1_release_works() {
    let rig = rig();
    let mut content = b"payload ".to_vec();
    content.extend_from_slice(intendant_core_domain::files::TEST_SIGNATURE);
    let file = rig
        .domain
        .upload_file(&rig.owner_ctx, "evil.txt", None, "text/plain", &content)
        .unwrap();
    assert_eq!(file.state, FileState::Quarantined);
    // Not even the uploader may download it.
    assert!(rig
        .domain
        .download_file(&rig.owner_ctx, file.item_id)
        .is_err());
    // Release without re-authentication is refused.
    let err = rig
        .domain
        .release_quarantine(&rig.owner_ctx, file.item_id)
        .unwrap_err();
    assert_eq!(err.class(), "reauth_required");
    // Re-authenticate, then release while the signature still
    // matches: refused, still quarantined.
    let code = rig
        .domain
        .request_sign_in_code("owner@example.com")
        .unwrap();
    rig.domain
        .reauthenticate_with_code(&rig.owner_token, &code)
        .unwrap();
    assert!(rig
        .domain
        .release_quarantine(&rig.owner_ctx, file.item_id)
        .is_err());
    // The administrator updates the signature list; re-screening now
    // passes and the release lands.
    rig.domain
        .set_screening_signatures(&rig.owner_ctx, vec![])
        .unwrap();
    let released = rig
        .domain
        .release_quarantine(&rig.owner_ctx, file.item_id)
        .unwrap();
    assert_eq!(released.state, FileState::Ready);
    assert!(rig
        .domain
        .download_file(&rig.owner_ctx, file.item_id)
        .is_ok());
}

#[test]
fn test17_viewer_cannot_rename_move_or_delete() {
    let rig = rig();
    let (viewer, vctx, _t) = add_member(&rig, "v@example.com");
    let file = rig
        .domain
        .upload_file(&rig.owner_ctx, "doc.txt", None, "text/plain", b"data")
        .unwrap();
    rig.domain
        .grant_access(&rig.owner_ctx, file.item_id, viewer.id, AccessLevel::Viewer)
        .unwrap();
    assert!(rig
        .domain
        .rename_file(&vctx, file.item_id, "new.txt")
        .is_err());
    assert!(rig.domain.move_file(&vctx, file.item_id, None).is_err());
    assert!(rig.domain.delete_file(&vctx, file.item_id).is_err());
    let after = rig.domain.file_by_id(file.item_id).unwrap().unwrap();
    assert_eq!(after.name, "doc.txt");
    assert_eq!(after.state, FileState::Ready);
}

#[test]
fn test12_folder_deletion_replaces_files_never_deletes_them() {
    let rig = rig();
    let folder = rig
        .domain
        .create_folder(&rig.owner_ctx, "Box", None)
        .unwrap();
    let file = rig
        .domain
        .upload_file(
            &rig.owner_ctx,
            "in.txt",
            Some(folder.id),
            "text/plain",
            b"x",
        )
        .unwrap();
    rig.domain
        .delete_folder(&rig.owner_ctx, folder.id, None)
        .unwrap();
    let after = rig.domain.file_by_id(file.item_id).unwrap().unwrap();
    assert_eq!(after.folder_id, None);
    assert_eq!(after.state, FileState::Ready);
}

#[test]
fn test13_25_listings_never_reveal_unopenable_files() {
    let rig = rig();
    let (_member, mctx, _t) = add_member(&rig, "m@example.com");
    let folder = rig
        .domain
        .create_folder(&rig.owner_ctx, "Shared box", None)
        .unwrap();
    rig.domain
        .upload_file(
            &rig.owner_ctx,
            "private.txt",
            Some(folder.id),
            "text/plain",
            b"p",
        )
        .unwrap();
    // The folder is organisation, not permission: the member's
    // folder listing is empty, and so is their default list.
    let seen = rig
        .domain
        .list_collection(&mctx, CollectionView::Folder, Some(folder.id), 0)
        .unwrap();
    assert_eq!(seen.len(), 0);
    let seen = rig
        .domain
        .list_collection(&mctx, CollectionView::Default, None, 0)
        .unwrap();
    assert_eq!(seen.len(), 0);
}

#[test]
fn test18_23_trash_restore_and_byte_exact_download() {
    let rig = rig();
    let doc = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Notes")
        .unwrap();
    let file = rig
        .domain
        .upload_file(
            &rig.owner_ctx,
            "sheet.txt",
            None,
            "text/plain",
            b"exact bytes",
        )
        .unwrap();
    let (_record, bytes) = rig
        .domain
        .download_file(&rig.owner_ctx, file.item_id)
        .unwrap();
    assert_eq!(bytes, b"exact bytes");
    assert_eq!(sha256_hex(&bytes), file.fingerprint);
    // Mention, then trash: the mention renders broken.
    let (_link, occ) = rig
        .domain
        .add_mention(
            &rig.owner_ctx,
            doc.id,
            Endpoint::Item(file.item_id),
            "sheet",
            AnchorContext::Body,
        )
        .unwrap();
    rig.domain
        .delete_file(&rig.owner_ctx, file.item_id)
        .unwrap();
    let view = rig.domain.render_mention(&rig.owner_ctx, occ.id).unwrap();
    assert!(view.broken);
    assert!(rig
        .domain
        .download_file(&rig.owner_ctx, file.item_id)
        .is_err());
    // Restore brings the file back (the link stays broken).
    let restored = rig
        .domain
        .restore_file(&rig.owner_ctx, file.item_id)
        .unwrap();
    assert_eq!(restored.state, FileState::Ready);
    assert!(rig
        .domain
        .download_file(&rig.owner_ctx, file.item_id)
        .is_ok());
    // Purge after a second trashing destroys the content.
    rig.domain
        .delete_file(&rig.owner_ctx, file.item_id)
        .unwrap();
    rig.domain.purge_file(&rig.owner_ctx, file.item_id).unwrap();
    let after = rig.domain.file_by_id(file.item_id).unwrap().unwrap();
    assert_eq!(after.state, FileState::Purged);
    assert!(rig
        .domain
        .download_file(&rig.owner_ctx, file.item_id)
        .is_err());
}

#[test]
fn retention_sweep_purges_only_expired_trash() {
    let rig = rig();
    let old = rig
        .domain
        .upload_file(&rig.owner_ctx, "old.txt", None, "text/plain", b"o")
        .unwrap();
    rig.domain.delete_file(&rig.owner_ctx, old.item_id).unwrap();
    rig.clock.advance(31 * 86_400_000);
    let fresh = rig
        .domain
        .upload_file(&rig.owner_ctx, "fresh.txt", None, "text/plain", b"f")
        .unwrap();
    rig.domain
        .delete_file(&rig.owner_ctx, fresh.item_id)
        .unwrap();
    let purged = rig.domain.purge_expired_trash(&rig.owner_ctx).unwrap();
    assert_eq!(purged, 1);
    assert_eq!(
        rig.domain.file_by_id(old.item_id).unwrap().unwrap().state,
        FileState::Purged
    );
    assert_eq!(
        rig.domain.file_by_id(fresh.item_id).unwrap().unwrap().state,
        FileState::Deleted
    );
}

#[test]
fn test5_agent_reading_uses_extracted_text_or_reports_unreadable() {
    let rig = rig();
    let text = rig
        .domain
        .upload_file(&rig.owner_ctx, "a.txt", None, "text/plain", b"the answer")
        .unwrap();
    let binary = rig
        .domain
        .upload_file(
            &rig.owner_ctx,
            "a.bin",
            None,
            "application/octet-stream",
            &[0, 159, 146, 150],
        )
        .unwrap();
    assert_eq!(
        rig.domain
            .read_extracted_text(&rig.owner_ctx, text.item_id)
            .unwrap()
            .as_deref(),
        Some("the answer")
    );
    assert_eq!(
        rig.domain
            .read_extracted_text(&rig.owner_ctx, binary.item_id)
            .unwrap(),
        None
    );
}

#[test]
fn test6_files_for_a_record_gather_across_origins() {
    let rig = rig();
    let company = rig
        .domain
        .create_item(&rig.owner_ctx, "Company", "Acme")
        .unwrap();
    let uploaded = rig
        .domain
        .upload_file(&rig.owner_ctx, "deck.txt", None, "text/plain", b"d")
        .unwrap();
    // Associate by a relation link, as a record property would.
    rig.domain
        .create_structural_link(
            &rig.owner_ctx,
            intendant_core_domain::LinkKind::Relation,
            Endpoint::Item(uploaded.item_id),
            Endpoint::Item(company.id),
        )
        .unwrap();
    let message = rig
        .domain
        .create_item(&rig.owner_ctx, "Document", "Mail")
        .unwrap();
    let attached = rig
        .domain
        .ingest_attachment(
            &rig.owner_ctx,
            message.id,
            0,
            "contract.txt",
            "text/plain",
            b"c",
            FileOrigin::MailAttachment,
        )
        .unwrap();
    rig.domain
        .create_structural_link(
            &rig.owner_ctx,
            intendant_core_domain::LinkKind::Relation,
            Endpoint::Item(attached.item_id),
            Endpoint::Item(company.id),
        )
        .unwrap();
    let files = rig
        .domain
        .files_for_record(&rig.owner_ctx, company.id)
        .unwrap();
    assert_eq!(files.len(), 2);
}

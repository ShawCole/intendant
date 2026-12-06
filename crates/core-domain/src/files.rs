//! WP5 — Files and attachments (specification pass S07).
//!
//! A File is an Item plus a content record. Bytes live behind the
//! blob boundary; records behind the record boundary. The
//! processing pipeline runs synchronously at ingestion in this
//! milestone: screening, type confirmation, preview capability,
//! and text extraction settle before the ingest call returns, so a
//! File is never observable in a half-processed state. Screening
//! uses a workspace signature list whose default holds the
//! standard antivirus test signature; the list is an
//! administrator-managed deployment input, and quarantine release
//! follows decision D1: administrator release after re-screening,
//! audited either way.

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::{BlobStore, Store};

/// The standard antivirus test signature (the industry test string
/// published for verifying screening pipelines; it is not malicious
/// content). Seeded as the default screening signature.
pub const TEST_SIGNATURE: &[u8] = b"EICAR-STANDARD-ANTIVIRUS-TEST-FILE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionView {
    Default,
    MailAttachments,
    Owned,
    SharedWithMe,
    Folder,
}

fn validate_file_name(name: &str) -> DomainResult<String> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 255 {
        return Err(DomainError::validation(
            "file name must be 1 to 255 characters",
        ));
    }
    if name
        .chars()
        .any(|c| c == '/' || c == '\\' || c.is_control())
    {
        return Err(DomainError::validation(
            "file name must not contain path separators or control characters",
        ));
    }
    Ok(name)
}

fn is_textual(content_type: &str) -> bool {
    content_type.starts_with("text/")
        || matches!(
            content_type,
            "application/json"
                | "application/xml"
                | "application/javascript"
                | "application/x-yaml"
                | "application/yaml"
        )
}

fn preview_supported(content_type: &str) -> bool {
    content_type.starts_with("image/")
        || content_type.starts_with("video/")
        || content_type.starts_with("audio/")
        || content_type.starts_with("text/")
        || content_type == "application/pdf"
}

impl<S: Store + BlobStore> Domain<S> {
    // ----------------------------------------------------- screening

    fn screening_signatures(&self, workspace_id: crate::Id) -> DomainResult<Vec<Vec<u8>>> {
        let stored: Option<Vec<String>> =
            self.load("screening_signatures", &workspace_id.to_hex())?;
        match stored {
            Some(list) => Ok(list.into_iter().map(|s| s.into_bytes()).collect()),
            None => Ok(vec![TEST_SIGNATURE.to_vec()]),
        }
    }

    /// Replace the workspace screening signature list.
    /// Administrator or Owner role only; audited.
    pub fn set_screening_signatures(
        &self,
        ctx: &ActorContext,
        signatures: Vec<String>,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        if ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "screening signatures are administrator-managed",
            ));
        }
        self.save(
            "screening_signatures",
            &ctx.workspace_id.to_hex(),
            &signatures,
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "file.screening_signatures",
            "workspace",
            &ctx.workspace_id.to_hex(),
            "ok",
            None,
            Some(signatures.len().to_string()),
        )?;
        Ok(())
    }

    fn screen(&self, workspace_id: crate::Id, bytes: &[u8]) -> DomainResult<bool> {
        // Returns true when the content passes screening.
        for signature in self.screening_signatures(workspace_id)? {
            if !signature.is_empty()
                && bytes
                    .windows(signature.len())
                    .any(|window| window == signature.as_slice())
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    // ------------------------------------------------------ pipeline

    /// Run the pipeline over freshly stored content and settle the
    /// record's state. The blob must already be stored.
    fn run_pipeline(&self, record: &mut crate::FileRecord) -> DomainResult<()> {
        let bytes = self
            .store
            .get_blob(&record.blob_id)?
            .ok_or_else(|| DomainError::ServiceUnavailable("blob missing".to_string()))?;
        if bytes.is_empty() {
            // A zero-byte file is a normal Ready file with no
            // preview and no extracted text.
            record.state = crate::FileState::Ready;
            record.extracted_text = None;
            record.extraction_failed = false;
            record.preview_available = false;
            return Ok(());
        }
        if !self.screen(record.workspace_id, &bytes)? {
            record.state = crate::FileState::Quarantined;
            record.extracted_text = None;
            record.extraction_failed = false;
            record.preview_available = false;
            return Ok(());
        }
        record.preview_available = preview_supported(&record.content_type);
        if is_textual(&record.content_type) {
            match String::from_utf8(bytes) {
                Ok(text) => {
                    record.extracted_text = Some(text);
                    record.extraction_failed = false;
                }
                Err(_) => {
                    record.extracted_text = None;
                    record.extraction_failed = true;
                }
            }
        } else {
            // Types outside the text family have no extraction in
            // this milestone; that is a pipeline outcome, recorded
            // on the record, not an error.
            record.extracted_text = None;
            record.extraction_failed = false;
        }
        record.state = if record.extraction_failed {
            crate::FileState::ProcessingFailed
        } else {
            crate::FileState::Ready
        };
        Ok(())
    }

    // The record factory takes the record's fields directly;
    // bundling them would only move the same list into a struct
    // used nowhere else.
    #[allow(clippy::too_many_arguments)]
    fn create_file_record(
        &self,
        ctx: &ActorContext,
        name: String,
        folder_id: Option<crate::Id>,
        origin: crate::FileOrigin,
        content_type: &str,
        bytes: &[u8],
        source_item_id: Option<crate::Id>,
        source_position: Option<u32>,
    ) -> DomainResult<crate::FileRecord> {
        let item = self.create_item(ctx, "File", &name)?;
        let blob_id = format!("blob:{}", self.new_id().to_hex());
        self.store.put_blob(&blob_id, bytes)?;
        let mut record = crate::FileRecord {
            item_id: item.id,
            workspace_id: ctx.workspace_id,
            name,
            folder_id,
            origin,
            state: crate::FileState::Processing,
            size: bytes.len() as u64,
            fingerprint: crate::foundation::sha256_hex(bytes),
            version: 1,
            blob_id,
            content_type: content_type.to_string(),
            extracted_text: None,
            extraction_failed: false,
            preview_available: false,
            source_item_id,
            source_position,
            inherits_source_sharing: source_item_id.is_some(),
            deleted_at: None,
            created_at: self.now(),
        };
        self.run_pipeline(&mut record)?;
        self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
        if let Some(source_id) = source_item_id {
            self.create_structural_link_locked(
                ctx,
                crate::LinkKind::Attachment,
                crate::Endpoint::Item(record.item_id),
                crate::Endpoint::Item(source_id),
            )?;
            // Automatic organisation: the file inherits the source
            // item's tags (ordinary tags afterwards).
            for tag in self.tags_of_item(source_id)? {
                self.tag_assignment_put(record.item_id, tag.id)?;
            }
        }
        self.emit(
            ctx.workspace_id,
            "file.created",
            Some(ctx.user_id),
            serde_json::json!({
                "file_id": record.item_id.to_hex(),
                "origin": format!("{:?}", record.origin),
                "state": format!("{:?}", record.state),
            }),
        )?;
        if record.state == crate::FileState::Quarantined {
            self.emit(
                ctx.workspace_id,
                "file.quarantined",
                Some(ctx.user_id),
                serde_json::json!({ "file_id": record.item_id.to_hex() }),
            )?;
            self.audit(
                Some(ctx.workspace_id),
                Some(ctx.user_id),
                "file.quarantine",
                "file",
                &record.item_id.to_hex(),
                "screening_failed",
                None,
                None,
            )?;
        }
        Ok(record)
    }

    // -------------------------------------------------------- upload

    /// One-shot upload: the chunked exchange collapsed into a single
    /// call for small content and tests. Creates a separate File
    /// even for identical bytes under an identical name.
    pub fn upload_file(
        &self,
        ctx: &ActorContext,
        name: &str,
        folder_id: Option<crate::Id>,
        content_type: &str,
        bytes: &[u8],
    ) -> DomainResult<crate::FileRecord> {
        let session = self.begin_upload(ctx, name, folder_id, bytes.len() as u64, content_type)?;
        self.upload_chunk(ctx, session.id, bytes)?;
        self.complete_upload(ctx, session.id)
    }

    pub fn begin_upload(
        &self,
        ctx: &ActorContext,
        name: &str,
        folder_id: Option<crate::Id>,
        declared_size: u64,
        content_type: &str,
    ) -> DomainResult<crate::UploadSession> {
        let _guard = self.write_guard();
        let name = validate_file_name(name)?;
        // The plan storage entitlement, in the one refusal
        // shape (WP19): quota, current usage, and the remedy.
        self.check_storage_entitlement(ctx.workspace_id, declared_size)?;
        if declared_size > self.config.file_ceiling_bytes {
            return Err(DomainError::validation(format!(
                "declared size exceeds the limit of {} bytes",
                self.config.file_ceiling_bytes
            )));
        }
        if let Some(folder_id) = folder_id {
            let folder = self.folder_by_id(folder_id)?;
            match folder {
                Some(folder) if folder.workspace_id == ctx.workspace_id => {}
                _ => return Err(DomainError::validation("folder is not in this workspace")),
            }
        }
        let session = crate::UploadSession {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            uploader_id: ctx.user_id,
            name,
            folder_id,
            declared_size,
            content_type: content_type.to_string(),
            received_bytes: 0,
            blob_id: format!("staged:{}", self.new_id().to_hex()),
            created_at: self.now(),
            completed: false,
        };
        self.store.put_blob(&session.blob_id, &[])?;
        self.save(coll::UPLOADS, &session.id.to_hex(), &session)?;
        Ok(session)
    }

    pub fn upload_chunk(
        &self,
        ctx: &ActorContext,
        session_id: crate::Id,
        bytes: &[u8],
    ) -> DomainResult<crate::UploadSession> {
        let _guard = self.write_guard();
        let mut session: crate::UploadSession = self
            .load(coll::UPLOADS, &session_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("upload session not found"))?;
        if session.workspace_id != ctx.workspace_id || session.uploader_id != ctx.user_id {
            return Err(DomainError::not_found("upload session not found"));
        }
        if session.completed {
            return Err(DomainError::Conflict(
                "upload already completed".to_string(),
            ));
        }
        let new_total = session.received_bytes + bytes.len() as u64;
        if new_total > session.declared_size || new_total > self.config.file_ceiling_bytes {
            // Overflow: the staged data is discarded and no File is
            // created, per the interrupted-transfer rule.
            self.store.remove_blob(&session.blob_id)?;
            self.delete_record(coll::UPLOADS, &session.id.to_hex())?;
            return Err(DomainError::validation(format!(
                "transfer exceeds the declared size or the limit of {} bytes",
                self.config.file_ceiling_bytes
            )));
        }
        let mut staged = self.store.get_blob(&session.blob_id)?.unwrap_or_default();
        staged.extend_from_slice(bytes);
        self.store.put_blob(&session.blob_id, &staged)?;
        session.received_bytes = new_total;
        self.save(coll::UPLOADS, &session.id.to_hex(), &session)?;
        Ok(session)
    }

    pub fn complete_upload(
        &self,
        ctx: &ActorContext,
        session_id: crate::Id,
    ) -> DomainResult<crate::FileRecord> {
        let _guard = self.write_guard();
        let mut session: crate::UploadSession = self
            .load(coll::UPLOADS, &session_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("upload session not found"))?;
        if session.workspace_id != ctx.workspace_id || session.uploader_id != ctx.user_id {
            return Err(DomainError::not_found("upload session not found"));
        }
        if session.completed {
            return Err(DomainError::Conflict(
                "upload already completed".to_string(),
            ));
        }
        let bytes = self.store.get_blob(&session.blob_id)?.unwrap_or_default();
        if (bytes.len() as u64) != session.declared_size {
            self.store.remove_blob(&session.blob_id)?;
            self.delete_record(coll::UPLOADS, &session.id.to_hex())?;
            return Err(DomainError::validation(
                "received byte count does not match the declaration; no file created",
            ));
        }
        session.completed = true;
        self.save(coll::UPLOADS, &session.id.to_hex(), &session)?;
        self.store.remove_blob(&session.blob_id)?;
        let record = self.create_file_record(
            ctx,
            session.name.clone(),
            session.folder_id,
            crate::FileOrigin::DirectUpload,
            &session.content_type.clone(),
            &bytes,
            None,
            None,
        )?;
        Ok(record)
    }

    pub fn abort_upload(&self, ctx: &ActorContext, session_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let session: crate::UploadSession = self
            .load(coll::UPLOADS, &session_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("upload session not found"))?;
        if session.workspace_id != ctx.workspace_id || session.uploader_id != ctx.user_id {
            return Err(DomainError::not_found("upload session not found"));
        }
        self.store.remove_blob(&session.blob_id)?;
        self.delete_record(coll::UPLOADS, &session.id.to_hex())?;
        Ok(())
    }

    // -------------------------------------------------- ingestion

    /// Ingest one attachment from a source item. Idempotent per
    /// (source item, attachment position): re-ingesting the same
    /// attachment returns the existing File and creates nothing.
    /// The new File's sharing is initially exactly its source's,
    /// through the sharing-inheritance rule.
    // The ingestion parameters are the caller's full statement
    // of the attachment; they are not separable state.
    #[allow(clippy::too_many_arguments)]
    pub fn ingest_attachment(
        &self,
        ctx: &ActorContext,
        source_item_id: crate::Id,
        position: u32,
        name: &str,
        content_type: &str,
        bytes: &[u8],
        origin: crate::FileOrigin,
    ) -> DomainResult<crate::FileRecord> {
        let _guard = self.write_guard();
        let source = self.require_item(source_item_id)?;
        if source.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("source item not found"));
        }
        let name = validate_file_name(name)?;
        if (bytes.len() as u64) > self.config.file_ceiling_bytes {
            return Err(DomainError::validation(format!(
                "attachment exceeds the limit of {} bytes",
                self.config.file_ceiling_bytes
            )));
        }
        let existing: Vec<crate::FileRecord> = self.scan(coll::FILES, "")?;
        if let Some(found) = existing.into_iter().find(|f| {
            f.source_item_id == Some(source_item_id) && f.source_position == Some(position)
        }) {
            return Ok(found);
        }
        self.create_file_record(
            ctx,
            name,
            None,
            origin,
            content_type,
            bytes,
            Some(source_item_id),
            Some(position),
        )
    }

    // -------------------------------------------------------- reads

    pub fn file_by_id(&self, file_id: crate::Id) -> DomainResult<Option<crate::FileRecord>> {
        self.load(coll::FILES, &file_id.to_hex())
    }

    fn require_file(
        &self,
        ctx: &ActorContext,
        file_id: crate::Id,
        level: crate::AccessLevel,
    ) -> DomainResult<crate::FileRecord> {
        let (item, _level) = self.require_level(ctx, file_id, level)?;
        let record = self
            .file_by_id(file_id)?
            .ok_or_else(|| DomainError::not_found("file not found"))?;
        if item.deleted || record.state == crate::FileState::Purged {
            return Err(DomainError::not_found("file not found"));
        }
        Ok(record)
    }

    /// Download the exact ingested bytes. The fingerprint is
    /// verified against the stored bytes on every read; a mismatch
    /// is a system error, never a silent substitution. Quarantined
    /// content is refused to everyone, including the uploader.
    pub fn download_file(
        &self,
        ctx: &ActorContext,
        file_id: crate::Id,
    ) -> DomainResult<(crate::FileRecord, Vec<u8>)> {
        let record = self.require_file(ctx, file_id, crate::AccessLevel::Viewer)?;
        if record.state == crate::FileState::Deleted {
            return Err(DomainError::not_found("file not found"));
        }
        if record.state == crate::FileState::Quarantined {
            return Err(DomainError::Unprocessable(
                "content is quarantined".to_string(),
            ));
        }
        let bytes = self
            .store
            .get_blob(&record.blob_id)?
            .ok_or_else(|| DomainError::ServiceUnavailable("blob missing".to_string()))?;
        if crate::foundation::sha256_hex(&bytes) != record.fingerprint {
            return Err(DomainError::ServiceUnavailable(
                "content integrity check failed".to_string(),
            ));
        }
        let owner_id = self
            .item_by_id(record.item_id)?
            .map(|item| item.owner_id)
            .ok_or_else(|| DomainError::not_found("file not found"))?;
        if ctx.user_id != owner_id {
            self.audit(
                Some(ctx.workspace_id),
                Some(ctx.user_id),
                "file.download",
                "file",
                &file_id.to_hex(),
                "ok",
                None,
                None,
            )?;
        }
        Ok((record, bytes))
    }

    /// The extracted text, for search and agent reading. A file with
    /// no extracted text yields None: the caller reports the content
    /// as not readable rather than guessing.
    pub fn read_extracted_text(
        &self,
        ctx: &ActorContext,
        file_id: crate::Id,
    ) -> DomainResult<Option<String>> {
        let record = self.require_file(ctx, file_id, crate::AccessLevel::Viewer)?;
        if record.state == crate::FileState::Quarantined {
            return Err(DomainError::Unprocessable(
                "content is quarantined".to_string(),
            ));
        }
        if record.state == crate::FileState::Deleted {
            return Err(DomainError::not_found("file not found"));
        }
        Ok(record.extracted_text.clone())
    }

    // ---------------------------------------------------- lifecycle

    pub fn rename_file(
        &self,
        ctx: &ActorContext,
        file_id: crate::Id,
        name: &str,
    ) -> DomainResult<crate::FileRecord> {
        let _guard = self.write_guard();
        let name = validate_file_name(name)?;
        let mut record = self.require_file(ctx, file_id, crate::AccessLevel::Editor)?;
        record.name = name.clone();
        self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
        let mut item = self.require_item(file_id)?;
        item.title = name;
        item.updated_at = self.now();
        self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        self.emit(
            ctx.workspace_id,
            "file.renamed",
            Some(ctx.user_id),
            serde_json::json!({ "file_id": file_id.to_hex() }),
        )?;
        Ok(record)
    }

    pub fn move_file(
        &self,
        ctx: &ActorContext,
        file_id: crate::Id,
        folder_id: Option<crate::Id>,
    ) -> DomainResult<crate::FileRecord> {
        let _guard = self.write_guard();
        if let Some(folder_id) = folder_id {
            match self.folder_by_id(folder_id)? {
                Some(folder) if folder.workspace_id == ctx.workspace_id => {}
                _ => return Err(DomainError::validation("folder is not in this workspace")),
            }
        }
        let mut record = self.require_file(ctx, file_id, crate::AccessLevel::Editor)?;
        record.folder_id = folder_id;
        self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
        self.emit(
            ctx.workspace_id,
            "file.moved",
            Some(ctx.user_id),
            serde_json::json!({ "file_id": file_id.to_hex() }),
        )?;
        Ok(record)
    }

    /// Move a file to trash: soft deletion. Inbound links break
    /// under the linking rules; the record and content are retained
    /// for the retention window.
    pub fn delete_file(&self, ctx: &ActorContext, file_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut record = self.require_file(ctx, file_id, crate::AccessLevel::Editor)?;
        record.state = crate::FileState::Deleted;
        record.deleted_at = Some(self.now());
        self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
        self.delete_item_locked(ctx, file_id)?;
        self.emit(
            ctx.workspace_id,
            "file.deleted",
            Some(ctx.user_id),
            serde_json::json!({ "file_id": file_id.to_hex() }),
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "file.delete",
            "file",
            &file_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    /// Restore a trashed file. Links broken by the deletion stay
    /// broken; the file's own state and placement return.
    pub fn restore_file(
        &self,
        ctx: &ActorContext,
        file_id: crate::Id,
    ) -> DomainResult<crate::FileRecord> {
        let _guard = self.write_guard();
        let mut record = self
            .file_by_id(file_id)?
            .ok_or_else(|| DomainError::not_found("file not found"))?;
        if record.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("file not found"));
        }
        if record.state != crate::FileState::Deleted {
            return Err(DomainError::Conflict("file is not in trash".to_string()));
        }
        let item = self.require_item(file_id)?;
        if self.access_level_for(ctx.user_id, &item)?.is_none() {
            return Err(DomainError::not_found("file not found"));
        }
        record.deleted_at = None;
        self.run_pipeline(&mut record)?;
        self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
        let mut item = item;
        item.deleted = false;
        item.updated_at = self.now();
        self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        self.emit(
            ctx.workspace_id,
            "file.restored",
            Some(ctx.user_id),
            serde_json::json!({ "file_id": file_id.to_hex() }),
        )?;
        Ok(record)
    }

    /// Purge one trashed file now (Owner standing on the file), or
    /// every trashed file past the retention window when called by
    /// the retention sweep with file_id None.
    pub fn purge_file(&self, ctx: &ActorContext, file_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut record = self
            .file_by_id(file_id)?
            .ok_or_else(|| DomainError::not_found("file not found"))?;
        if record.workspace_id != ctx.workspace_id || record.state != crate::FileState::Deleted {
            return Err(DomainError::not_found("file not found"));
        }
        let item = self.require_item(file_id)?;
        if self.access_level_for(ctx.user_id, &item)? != Some(crate::AccessLevel::Owner) {
            return Err(DomainError::unauthorised("purge requires the file owner"));
        }
        record.state = crate::FileState::Purged;
        record.extracted_text = None;
        self.store.remove_blob(&record.blob_id)?;
        self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
        self.emit(
            ctx.workspace_id,
            "file.purged",
            Some(ctx.user_id),
            serde_json::json!({ "file_id": file_id.to_hex() }),
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "file.purge",
            "file",
            &file_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    /// The retention sweep: purge every trashed file in the
    /// workspace whose retention window has expired.
    pub fn purge_expired_trash(&self, ctx: &ActorContext) -> DomainResult<usize> {
        let _guard = self.write_guard();
        if ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "the retention sweep is administrator-run",
            ));
        }
        let cutoff = self.now() - self.config.trash_retention_millis;
        let all: Vec<crate::FileRecord> = self.scan(coll::FILES, "")?;
        let mut purged = 0;
        for mut record in all {
            if record.workspace_id != ctx.workspace_id || record.state != crate::FileState::Deleted
            {
                continue;
            }
            if record.deleted_at.map(|d| d <= cutoff).unwrap_or(false) {
                record.state = crate::FileState::Purged;
                record.extracted_text = None;
                self.store.remove_blob(&record.blob_id)?;
                self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
                purged += 1;
            }
        }
        Ok(purged)
    }

    /// D1 quarantine release: an administrator releases a
    /// quarantined file after re-screening. If the content still
    /// fails screening the release is refused; both outcomes are
    /// audited. A fresh re-authentication is required.
    pub fn release_quarantine(
        &self,
        ctx: &ActorContext,
        file_id: crate::Id,
    ) -> DomainResult<crate::FileRecord> {
        let _guard = self.write_guard();
        if ctx.role == crate::Role::Member {
            return Err(DomainError::unauthorised(
                "quarantine release is administrator-only",
            ));
        }
        self.require_reauth(ctx.user_id)?;
        let mut record = self
            .file_by_id(file_id)?
            .ok_or_else(|| DomainError::not_found("file not found"))?;
        if record.workspace_id != ctx.workspace_id || record.state != crate::FileState::Quarantined
        {
            return Err(DomainError::not_found("file not found"));
        }
        let bytes = self
            .store
            .get_blob(&record.blob_id)?
            .ok_or_else(|| DomainError::ServiceUnavailable("blob missing".to_string()))?;
        if !self.screen(ctx.workspace_id, &bytes)? {
            self.audit(
                Some(ctx.workspace_id),
                Some(ctx.user_id),
                "file.quarantine_release",
                "file",
                &file_id.to_hex(),
                "refused_still_failing",
                None,
                None,
            )?;
            return Err(DomainError::Unprocessable(
                "content still fails screening".to_string(),
            ));
        }
        record.state = crate::FileState::Processing;
        self.run_pipeline(&mut record)?;
        self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "file.quarantine_release",
            "file",
            &file_id.to_hex(),
            "released",
            None,
            None,
        )?;
        self.emit(
            ctx.workspace_id,
            "file.quarantine_released",
            Some(ctx.user_id),
            serde_json::json!({ "file_id": file_id.to_hex() }),
        )?;
        Ok(record)
    }

    // ------------------------------------------------------- folders

    pub fn folder_by_id(&self, folder_id: crate::Id) -> DomainResult<Option<crate::Folder>> {
        self.load(coll::FOLDERS, &folder_id.to_hex())
    }

    pub fn create_folder(
        &self,
        ctx: &ActorContext,
        name: &str,
        parent_id: Option<crate::Id>,
    ) -> DomainResult<crate::Folder> {
        let _guard = self.write_guard();
        let name = crate::foundation::validate_name(name, "folder name")?;
        if let Some(parent_id) = parent_id {
            match self.folder_by_id(parent_id)? {
                Some(parent) if parent.workspace_id == ctx.workspace_id => {}
                _ => {
                    return Err(DomainError::validation(
                        "parent folder is not in this workspace",
                    ))
                }
            }
        }
        let folder = crate::Folder {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            name,
            parent_id,
            owner_id: ctx.user_id,
            created_at: self.now(),
        };
        self.save(coll::FOLDERS, &folder.id.to_hex(), &folder)?;
        Ok(folder)
    }

    /// Delete a folder. Its files are never deleted: they move to
    /// the destination folder, or to the collection root.
    pub fn delete_folder(
        &self,
        ctx: &ActorContext,
        folder_id: crate::Id,
        destination: Option<crate::Id>,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let folder = self
            .folder_by_id(folder_id)?
            .ok_or_else(|| DomainError::not_found("folder not found"))?;
        if folder.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("folder not found"));
        }
        if let Some(destination) = destination {
            if destination == folder_id {
                return Err(DomainError::validation(
                    "destination cannot be the folder being deleted",
                ));
            }
            match self.folder_by_id(destination)? {
                Some(dest) if dest.workspace_id == ctx.workspace_id => {}
                _ => {
                    return Err(DomainError::validation(
                        "destination folder is not in this workspace",
                    ))
                }
            }
        }
        let all: Vec<crate::FileRecord> = self.scan(coll::FILES, "")?;
        for mut record in all {
            if record.folder_id == Some(folder_id) {
                record.folder_id = destination;
                self.save(coll::FILES, &record.item_id.to_hex(), &record)?;
            }
        }
        // Child folders re-parent to the deleted folder's parent.
        let folders: Vec<crate::Folder> = self.scan(coll::FOLDERS, "")?;
        for mut child in folders {
            if child.parent_id == Some(folder_id) {
                child.parent_id = folder.parent_id;
                self.save(coll::FOLDERS, &child.id.to_hex(), &child)?;
            }
        }
        self.delete_record(coll::FOLDERS, &folder_id.to_hex())?;
        Ok(())
    }

    // ----------------------------------------------------- collection

    /// List one collection view. Every entry is permission-filtered
    /// before it is counted or returned: a viewer never learns of a
    /// file they cannot open, including through counts.
    pub fn list_collection(
        &self,
        ctx: &ActorContext,
        view: CollectionView,
        folder_id: Option<crate::Id>,
        page: usize,
    ) -> DomainResult<Vec<crate::FileRecord>> {
        let all: Vec<crate::FileRecord> = self.scan(coll::FILES, "")?;
        let mut out = Vec::new();
        for record in all {
            if record.workspace_id != ctx.workspace_id {
                continue;
            }
            if matches!(
                record.state,
                crate::FileState::Deleted | crate::FileState::Purged
            ) {
                continue;
            }
            let item = match self.item_by_id(record.item_id)? {
                Some(item) => item,
                None => continue,
            };
            let level = self.access_level_for(ctx.user_id, &item)?;
            if level.is_none() {
                continue;
            }
            let in_view = match view {
                CollectionView::Default => record.origin != crate::FileOrigin::MailAttachment,
                CollectionView::MailAttachments => {
                    record.origin == crate::FileOrigin::MailAttachment
                }
                CollectionView::Owned => item.owner_id == ctx.user_id,
                CollectionView::SharedWithMe => item.owner_id != ctx.user_id,
                CollectionView::Folder => record.folder_id == folder_id,
            };
            if in_view {
                out.push((record, item));
            }
        }
        out.sort_by(|(a, ai), (b, bi)| {
            bi.updated_at
                .cmp(&ai.updated_at)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.item_id.cmp(&b.item_id))
        });
        let size = self.config.search_page_size;
        let start = page.saturating_mul(size);
        Ok(out
            .into_iter()
            .skip(start)
            .take(size)
            .map(|(record, _)| record)
            .collect())
    }

    /// The files associated with a record item (a company, a
    /// contact, and kin): files linked to it in either direction,
    /// plus files sharing one of its tags. Permission-filtered for
    /// the viewer.
    pub fn files_for_record(
        &self,
        ctx: &ActorContext,
        record_item_id: crate::Id,
    ) -> DomainResult<Vec<crate::FileRecord>> {
        let record_item = self.require_item(record_item_id)?;
        if record_item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("item not found"));
        }
        let record_tags: Vec<crate::Id> = self
            .tags_of_item(record_item_id)?
            .into_iter()
            .map(|t| t.id)
            .collect();
        let links: Vec<crate::Link> = self.scan(coll::LINKS, "")?;
        let mut linked_files = std::collections::HashSet::new();
        for link in links {
            if link.state != crate::LinkState::Live {
                continue;
            }
            if link.target == crate::Endpoint::Item(record_item_id) {
                if let crate::Endpoint::Item(src) = link.source {
                    linked_files.insert(src);
                }
            }
            if link.source == crate::Endpoint::Item(record_item_id) {
                if let crate::Endpoint::Item(tgt) = link.target {
                    linked_files.insert(tgt);
                }
            }
        }
        let all: Vec<crate::FileRecord> = self.scan(coll::FILES, "")?;
        let mut out = Vec::new();
        for record in all {
            if record.workspace_id != ctx.workspace_id
                || matches!(
                    record.state,
                    crate::FileState::Deleted | crate::FileState::Purged
                )
            {
                continue;
            }
            let item = match self.item_by_id(record.item_id)? {
                Some(item) => item,
                None => continue,
            };
            if self.access_level_for(ctx.user_id, &item)?.is_none() {
                continue;
            }
            let by_link = linked_files.contains(&record.item_id);
            let by_tag = !record_tags.is_empty()
                && self
                    .tags_of_item(record.item_id)?
                    .iter()
                    .any(|t| record_tags.contains(&t.id));
            if by_link || by_tag {
                out.push(record);
            }
        }
        Ok(out)
    }
}

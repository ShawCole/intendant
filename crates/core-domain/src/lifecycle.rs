//! WP32 — the Workspace deletion ceremony (S28 Sections 2.1, 4
//! rule 5, and 4 rule 9).
//!
//! Deletion is a confirmed, staged act: the Owner names the
//! Workspace back to the system, chooses immediate execution or
//! a cooling-off period (seven days, stated at the point of
//! choice), and may cancel at any time before execution. What
//! executes is a real deletion under rule 9: the Workspace's
//! content and its derivatives — items, records of every class,
//! file contents and blobs, sync events, memory assertions —
//! are removed, so nothing remains recoverable through a side
//! surface.
//!
//! What is retained is stated on the receipt, plainly: the
//! append-only audit trail (governance's own record), the plan
//! assignment (the billing record), account-level records
//! (user accounts and their sessions hold no Workspace content
//! and grant nothing once the memberships are gone), and the
//! receipt itself.

use crate::{coll, ActorContext, Domain, DomainError, DomainResult, Id, Role, Store};
use intendant_core_store::BlobStore;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const DELETION_RECEIPTS: &str = "workspace_deletion_receipts";

/// The cooling-off period for a scheduled deletion, stated at
/// the point of choice: seven days.
pub const COOLING_OFF_MILLIS: i64 = 7 * 24 * 3600 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeletionState {
    Scheduled,
    Executed,
    Canceled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceDeletionReceipt {
    pub workspace_id: Id,
    pub workspace_name: String,
    pub requested_by: Id,
    pub state: DeletionState,
    /// True when the Owner chose immediate execution.
    pub immediate: bool,
    pub requested_at: i64,
    /// For a scheduled deletion: when it will execute.
    pub execute_at: Option<i64>,
    pub executed_at: Option<i64>,
    /// Records deleted, per collection, at execution.
    pub deleted_counts: BTreeMap<String, usize>,
    pub blobs_removed: usize,
    /// What was retained, and why, in plain language.
    pub retained: Vec<String>,
}

const RETAINED_STATEMENT: &[&str] = &[
    "the append-only audit trail for this Workspace (the governance record)",
    "the plan assignment (the billing record)",
    "user accounts and their sign-in sessions (account-level records holding no Workspace content; they grant nothing once memberships are deleted)",
    "this deletion receipt",
];

/// Collections whose records belong to a Workspace when their
/// `workspace_id` field (or an anchor field) says so. Account-
/// level collections and the retained classes are absent by
/// design.
fn purge_collections() -> Vec<&'static str> {
    vec![
        coll::WORKSPACES,
        coll::POLICIES,
        coll::MEMBERSHIPS,
        coll::INVITATIONS,
        coll::GUESTS,
        coll::EXTERNAL_IDS,
        coll::ITEMS,
        coll::GRANTS,
        coll::PUBLIC_LINKS,
        coll::SPACES,
        coll::SPACE_PARTICIPANTS,
        coll::SPACE_ITEMS,
        coll::LINKS,
        coll::OCCURRENCES,
        coll::DEFINITIONS,
        coll::PROP_VALUES,
        coll::PROP_HISTORY,
        coll::TAGS,
        coll::ITEM_TAGS,
        coll::FILES,
        coll::FOLDERS,
        coll::UPLOADS,
        coll::INBOX,
        coll::INBOX_RULES,
        coll::INBOX_SETTINGS,
        coll::RECENT,
        coll::LAYOUTS,
        coll::DOCUMENTS,
        coll::DOC_VERSIONS,
        coll::DOC_COMMENTS,
        coll::TASKS,
        coll::TASK_HISTORY,
        coll::TASK_SESSIONS,
        coll::MESSAGES,
        coll::MSG_SPACES,
        coll::MSG_PARTICIPANTS,
        coll::MSG_REACTIONS,
        coll::MSG_AGENTS,
        coll::MSG_AGENT_SESSIONS,
        coll::PROJECTS,
        coll::DISCUSSION,
        coll::SAVED_VIEWS,
        coll::CUSTOMER_ACCESS,
        coll::DB_OBJECTS,
        coll::DB_FIELDS,
        coll::DB_RECORDS,
        coll::DB_VIEWS,
        coll::DB_QUERIES,
        coll::PROVIDER_CONNECTIONS,
        coll::SYNC_STREAMS,
        coll::OUTBOUND_ACTIONS,
        coll::MAIL_THREADS,
        coll::MAIL_MESSAGES,
        coll::MAIL_DRAFTS,
        coll::SHARED_INBOXES,
        coll::SHARED_THREAD_STATES,
        coll::CALENDAR_EVENTS,
        coll::BOOKING_LINKS,
        coll::CRM_PIPELINES,
        coll::CRM_ASSOCIATIONS,
        coll::CRM_ENRICHMENT,
        coll::CRM_SETUP,
        coll::IMPORT_PLANS,
        coll::IMPORT_BATCHES,
        coll::IMPORT_IDENTITY_MAP,
        coll::EXPORTS,
        coll::PROTOCOL_CREDENTIALS,
        coll::BULK_CALLS,
        coll::AGENT_PERSONAS,
        coll::AGENT_SESSIONS,
        coll::APPROVAL_REQUESTS,
        coll::ROUTINES,
        coll::ROUTINE_RUNS,
        coll::STANDING_APPROVALS,
        coll::AGENT_STANDING_APPROVALS,
        coll::SKILLS,
        coll::SKILL_ATTACHMENTS,
        coll::SKILL_LOADS,
        coll::MEMORY_DOCUMENTS,
        coll::MEMORY_SETTINGS,
        coll::MEMORY_REFRESHES,
        coll::MEMORY_EXCLUSIONS,
        coll::MEMORY_ASSERTIONS,
        coll::MEMORY_REVIEWS,
        coll::AGENT_CONNECTIONS,
        coll::MACHINES,
        coll::PAIRING_CODES,
        coll::LOCAL_AGENTS,
        coll::NOTIF_PREFS,
        coll::NOTIF_DEVICES,
        coll::NOTIF_DIGESTS,
        coll::NOTIF_DELIVERIES,
        coll::NOTIF_ITEM_RULES,
        crate::canvas::CANVASES,
        crate::calls::CALLS,
        crate::calls::CALL_PARTICIPANTS,
        crate::calls::MEETING_LINKS,
        crate::calls::TRANSCRIPTS,
        crate::calls::CALL_DOC_BODIES,
        "code_host_connections",
        "code_change_references",
        "code_review_comments",
        "code_task_links",
        "code_review_settings",
        "events",
    ]
}

impl<S: Store + BlobStore> Domain<S> {
    fn deletion_receipt_record(
        &self,
        workspace_id: Id,
    ) -> DomainResult<Option<WorkspaceDeletionReceipt>> {
        self.load(DELETION_RECEIPTS, &workspace_id.to_hex())
    }

    /// The receipt for a Workspace's deletion, readable after the
    /// Workspace itself is gone — it is a governance record, not
    /// Workspace content.
    pub fn workspace_deletion_receipt(
        &self,
        workspace_id: Id,
    ) -> DomainResult<Option<WorkspaceDeletionReceipt>> {
        self.deletion_receipt_record(workspace_id)
    }

    /// Request deletion of the acting Workspace. Owner only; the
    /// confirmation is the Workspace's exact name. With
    /// `immediate` false the act is scheduled after the
    /// cooling-off period and can be cancelled until it runs.
    pub fn request_workspace_deletion(
        &self,
        ctx: &ActorContext,
        confirm_name: &str,
        immediate: bool,
    ) -> DomainResult<WorkspaceDeletionReceipt> {
        let _guard = self.write_guard();
        if ctx.role != Role::Owner {
            return Err(DomainError::unauthorised(
                "only the Workspace Owner can delete the Workspace",
            ));
        }
        let workspace: crate::Workspace = self
            .load(coll::WORKSPACES, &ctx.workspace_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("workspace not found"))?;
        if confirm_name != workspace.name {
            return Err(DomainError::validation(
                "the confirmation must name the Workspace exactly",
            ));
        }
        if let Some(existing) = self.deletion_receipt_record(ctx.workspace_id)? {
            if existing.state == DeletionState::Scheduled {
                return Err(DomainError::conflict(
                    "a deletion is already scheduled for this Workspace",
                ));
            }
        }
        let now = self.now();
        let mut receipt = WorkspaceDeletionReceipt {
            workspace_id: ctx.workspace_id,
            workspace_name: workspace.name.clone(),
            requested_by: ctx.user_id,
            state: DeletionState::Scheduled,
            immediate,
            requested_at: now,
            execute_at: if immediate {
                None
            } else {
                Some(now + COOLING_OFF_MILLIS)
            },
            executed_at: None,
            deleted_counts: BTreeMap::new(),
            blobs_removed: 0,
            retained: RETAINED_STATEMENT.iter().map(|s| s.to_string()).collect(),
        };
        self.save(DELETION_RECEIPTS, &receipt.workspace_id.to_hex(), &receipt)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "workspace.deletion_requested",
            "workspace",
            &ctx.workspace_id.to_hex(),
            "ok",
            None,
            Some(if immediate { "immediate" } else { "scheduled" }.to_string()),
        )?;
        if immediate {
            receipt = self.execute_workspace_deletion(receipt)?;
        }
        Ok(receipt)
    }

    /// Cancel a scheduled deletion. Owner only; an executed
    /// deletion cannot be cancelled — that is the point of no
    /// return the ceremony states up front.
    pub fn cancel_workspace_deletion(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<WorkspaceDeletionReceipt> {
        let _guard = self.write_guard();
        if ctx.role != Role::Owner {
            return Err(DomainError::unauthorised(
                "only the Workspace Owner can cancel its deletion",
            ));
        }
        let mut receipt = self
            .deletion_receipt_record(ctx.workspace_id)?
            .filter(|r| r.state == DeletionState::Scheduled)
            .ok_or_else(|| DomainError::not_found("no scheduled deletion for this Workspace"))?;
        receipt.state = DeletionState::Canceled;
        self.save(DELETION_RECEIPTS, &receipt.workspace_id.to_hex(), &receipt)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "workspace.deletion_canceled",
            "workspace",
            &ctx.workspace_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(receipt)
    }

    /// Execute every scheduled deletion whose cooling-off period
    /// has elapsed. A system act: no actor context exists for it,
    /// and each execution is audited with no actor.
    pub fn run_due_deletions(&self) -> DomainResult<Vec<WorkspaceDeletionReceipt>> {
        let _guard = self.write_guard();
        let now = self.now();
        let all: Vec<WorkspaceDeletionReceipt> = self.scan(DELETION_RECEIPTS, "")?;
        let mut executed = Vec::new();
        for receipt in all {
            if receipt.state == DeletionState::Scheduled
                && receipt.execute_at.map(|t| t <= now).unwrap_or(false)
            {
                executed.push(self.execute_workspace_deletion(receipt)?);
            }
        }
        Ok(executed)
    }

    /// The purge itself. Anchor sets are collected first (items,
    /// tasks, database objects, spaces, skills, memberships), so
    /// records that belong through a parent — database fields
    /// and rows, task history, skill attachments — are deleted
    /// with their parents, not orphaned.
    fn execute_workspace_deletion(
        &self,
        mut receipt: WorkspaceDeletionReceipt,
    ) -> DomainResult<WorkspaceDeletionReceipt> {
        let ws_hex = receipt.workspace_id.to_hex();
        let belongs = |value: &serde_json::Value, anchors: &BTreeSet<String>| -> bool {
            if value.get("workspace_id").and_then(|v| v.as_str()) == Some(ws_hex.as_str()) {
                return true;
            }
            for field in [
                "item_id",
                "task_id",
                "object_id",
                "space_id",
                "skill_id",
                "membership_id",
                "document_id",
                "call_id",
                "target_item_id",
            ] {
                if let Some(v) = value.get(field).and_then(|v| v.as_str()) {
                    if anchors.contains(v) {
                        return true;
                    }
                }
            }
            false
        };

        // Anchors: ids of the Workspace's own root records.
        let mut anchors: BTreeSet<String> = BTreeSet::new();
        let mut blob_ids: Vec<String> = Vec::new();
        for collection in [
            coll::ITEMS,
            coll::TASKS,
            coll::DB_OBJECTS,
            coll::SPACES,
            coll::MSG_SPACES,
            coll::SKILLS,
            coll::DOCUMENTS,
            coll::MEMBERSHIPS,
        ] {
            for (_, bytes) in self.store.scan_all(collection)? {
                let value: serde_json::Value =
                    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
                if value.get("workspace_id").and_then(|v| v.as_str()) == Some(ws_hex.as_str()) {
                    if let Some(id) = value.get("id").and_then(|v| v.as_str()) {
                        anchors.insert(id.to_string());
                    }
                }
            }
        }
        // File blobs (live and staged) go with their records.
        for collection in [coll::FILES, coll::UPLOADS] {
            for (_, bytes) in self.store.scan_all(collection)? {
                let value: serde_json::Value =
                    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
                if belongs(&value, &anchors) {
                    if let Some(blob) = value.get("blob_id").and_then(|v| v.as_str()) {
                        blob_ids.push(blob.to_string());
                    }
                }
            }
        }

        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for collection in purge_collections() {
            let mut deleted = 0usize;
            for (key, bytes) in self.store.scan_all(collection)? {
                let value: serde_json::Value =
                    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
                let keyed_to_workspace = key == ws_hex || key.contains(&ws_hex);
                if belongs(&value, &anchors)
                    || (collection == coll::WORKSPACES && keyed_to_workspace)
                    || (collection == coll::LAYOUTS && keyed_to_workspace)
                    || (collection == coll::POLICIES && keyed_to_workspace)
                    || (collection == "code_review_settings" && keyed_to_workspace)
                    || (collection == coll::MEMORY_SETTINGS && keyed_to_workspace)
                {
                    self.store.remove(collection, &key)?;
                    deleted += 1;
                }
            }
            if deleted > 0 {
                counts.insert(collection.to_string(), deleted);
            }
        }
        let mut blobs_removed = 0usize;
        for blob in &blob_ids {
            if self.store.remove_blob(blob).is_ok() {
                blobs_removed += 1;
            }
        }

        receipt.state = DeletionState::Executed;
        receipt.executed_at = Some(self.now());
        receipt.deleted_counts = counts;
        receipt.blobs_removed = blobs_removed;
        self.save(DELETION_RECEIPTS, &ws_hex, &receipt)?;
        self.audit(
            Some(receipt.workspace_id),
            None,
            "workspace.deleted",
            "workspace",
            &ws_hex,
            "ok",
            None,
            Some(format!(
                "{} collections touched, {} records, {} blobs",
                receipt.deleted_counts.len(),
                receipt.deleted_counts.values().sum::<usize>(),
                receipt.blobs_removed
            )),
        )?;
        Ok(receipt)
    }
}

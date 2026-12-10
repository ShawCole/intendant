//! WP19 — Plans, entitlements, Export, and distribution
//! readiness (S28 remainder).
//!
//! The plan catalogue is the amended pass data: Free $0, Pro
//! $40 per seat-month, Business $80 annual / $90 monthly, Max
//! $200 annual / $220 monthly; storage 5 GB / 100 GB / 500 GB /
//! 1 TB per seat; connected mail accounts 2 on Free, unlimited
//! on paid plans. AI usage is metered in credits with absolute
//! published defaults (entry 135, decision D6): 100 / 1,000 /
//! 5,000 / 20,000 credits per seat-month; the metering
//! enforcement itself lands with the agent milestone — what
//! lands here is the published shape every surface quotes.
//!
//! Every entitlement refusal has one shape everywhere: it
//! names the entitlement, the current usage, the limit, and
//! the remedy. Administration sees quantities — file sizes and
//! owners, connection counts — never contents, and no
//! governance surface in this module opens a read path into a
//! Member's personal connection content.
//!
//! Export is administrator-only, point-in-time (the manifest
//! states its as-of bound; nothing created after it appears),
//! and honest: a class that cannot be extracted is named with
//! its reason, and a failed Export is reported Failed — never
//! a partial presented as complete. Exporting is audited.

use crate::syncprov::ProviderKind;
use crate::{coll, ActorContext, Domain, DomainError, DomainResult, Id, Role, Store};
use intendant_core_store::BlobStore;
use serde::{Deserialize, Serialize};

const GIB: u64 = 1 << 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PlanDefinition {
    pub id: String,
    pub name: String,
    /// Cents per seat-month on annual billing.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub price_cents_annual: i64,
    /// Cents per seat-month on monthly billing, when it
    /// differs.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub price_cents_monthly: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub storage_bytes_per_seat: u64,
    /// None means unlimited.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub connected_mail_accounts: Option<u64>,
    /// Decision D6 (entry 135): absolute published defaults,
    /// operator-configurable.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ai_credits_per_seat_month: u64,
}

pub fn plan_catalogue() -> Vec<PlanDefinition> {
    vec![
        PlanDefinition {
            id: "free".to_string(),
            name: "Free".to_string(),
            price_cents_annual: 0,
            price_cents_monthly: None,
            storage_bytes_per_seat: 5 * GIB,
            connected_mail_accounts: Some(2),
            ai_credits_per_seat_month: 100,
        },
        PlanDefinition {
            id: "pro".to_string(),
            name: "Pro".to_string(),
            price_cents_annual: 4_000,
            price_cents_monthly: None,
            storage_bytes_per_seat: 100 * GIB,
            connected_mail_accounts: None,
            ai_credits_per_seat_month: 1_000,
        },
        PlanDefinition {
            id: "business".to_string(),
            name: "Business".to_string(),
            price_cents_annual: 8_000,
            price_cents_monthly: Some(9_000),
            storage_bytes_per_seat: 500 * GIB,
            connected_mail_accounts: None,
            ai_credits_per_seat_month: 5_000,
        },
        PlanDefinition {
            id: "max".to_string(),
            name: "Max".to_string(),
            price_cents_annual: 20_000,
            price_cents_monthly: Some(22_000),
            storage_bytes_per_seat: GIB * 1024,
            connected_mail_accounts: None,
            ai_credits_per_seat_month: 20_000,
        },
    ]
}

pub fn plan_by_id(id: &str) -> Option<PlanDefinition> {
    plan_catalogue().into_iter().find(|p| p.id == id)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PlanAssignment {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: Id,
    pub plan_id: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub seats: u64,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub assigned_by: Id,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub assigned_at: i64,
}

/// The one entitlement-refusal shape, everywhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntitlementRefusal {
    pub entitlement: String,
    pub current: u64,
    pub limit: u64,
    pub remedy: String,
}

impl EntitlementRefusal {
    pub fn message(&self) -> String {
        format!(
            "entitlement '{}' reached: current usage {}, limit {} — {}",
            self.entitlement, self.current, self.limit, self.remedy
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct EntitlementStatus {
    pub plan: PlanDefinition,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub seats: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub storage_used_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub storage_limit_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub mail_accounts_used: u64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub mail_accounts_limit: Option<u64>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ai_credits_per_seat_month: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MemberUsage {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub member_id: Id,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub file_count: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub file_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct WorkspaceUsage {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub storage_used_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub storage_limit_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub mail_accounts_used: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub member_count: u64,
    pub per_member_files: Vec<MemberUsage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ManifestEntry {
    pub class: String,
    pub count: usize,
    pub format: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportRecord {
    pub item_id: Id,
    pub workspace_id: Id,
    pub requested_by: Id,
    /// building | completed | failed
    pub state: String,
    /// The point-in-time bound: nothing created after this
    /// instant is in the Export.
    pub as_of: i64,
    pub manifest: Vec<ManifestEntry>,
    pub failure_reason: Option<String>,
    /// The artefact itself (a JSON bundle), retained until the
    /// requesting administrator deletes it (entry 136).
    pub artefact: Option<String>,
    /// The artefact as an S07 File (WP32): the bundle also rides
    /// the file framework, so it is downloadable, shareable, and
    /// deleted through the same machinery as every other File.
    /// The manifest above is unchanged by the carrier.
    #[serde(default)]
    pub artefact_file_id: Option<Id>,
    pub created_at: i64,
}

fn require_plan_admin(ctx: &ActorContext) -> DomainResult<()> {
    if matches!(ctx.role, Role::Admin | Role::Owner) {
        Ok(())
    } else {
        Err(DomainError::unauthorised(
            "plan and export administration requires an Administrator or Owner",
        ))
    }
}

impl<S: Store> Domain<S> {
    pub fn plan_assignment(&self, workspace_id: Id) -> DomainResult<Option<PlanAssignment>> {
        self.load(coll::PLAN_ASSIGNMENTS, &workspace_id.to_hex())
    }

    /// The workspace's effective plan: the assignment when one
    /// exists, else Free with seats equal to the member count.
    pub fn effective_plan(&self, workspace_id: Id) -> DomainResult<(PlanDefinition, u64)> {
        match self.plan_assignment(workspace_id)? {
            Some(assignment) => {
                let plan = plan_by_id(&assignment.plan_id)
                    .ok_or_else(|| DomainError::validation("unknown plan in assignment"))?;
                Ok((plan, assignment.seats.max(1)))
            }
            None => {
                let members = self.active_memberships(workspace_id)?.len() as u64;
                Ok((
                    plan_by_id("free").expect("free plan exists"),
                    members.max(1),
                ))
            }
        }
    }

    pub fn assign_plan(
        &self,
        ctx: &ActorContext,
        plan_id: &str,
        seats: u64,
    ) -> DomainResult<PlanAssignment> {
        require_plan_admin(ctx)?;
        if plan_by_id(plan_id).is_none() {
            return Err(DomainError::validation(format!("unknown plan: {plan_id}")));
        }
        if seats == 0 {
            return Err(DomainError::validation(
                "a plan assignment needs at least one seat",
            ));
        }
        let assignment = PlanAssignment {
            workspace_id: ctx.workspace_id,
            plan_id: plan_id.to_string(),
            seats,
            assigned_by: ctx.user_id,
            assigned_at: self.clock.now_millis(),
        };
        self.save(
            coll::PLAN_ASSIGNMENTS,
            &ctx.workspace_id.to_hex(),
            &assignment,
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "plan.assigned",
            "workspace",
            &ctx.workspace_id.to_hex(),
            "ok",
            None,
            Some(plan_id.to_string()),
        )?;
        Ok(assignment)
    }

    fn storage_used_bytes(&self, workspace_id: Id) -> DomainResult<u64> {
        let files: Vec<crate::FileRecord> = self.scan(coll::FILES, "")?;
        Ok(files
            .iter()
            .filter(|f| f.workspace_id == workspace_id && f.deleted_at.is_none())
            .map(|f| f.size)
            .sum())
    }

    fn mail_accounts_used(&self, workspace_id: Id) -> DomainResult<u64> {
        let connections: Vec<crate::syncprov::ProviderConnection> =
            self.scan(coll::PROVIDER_CONNECTIONS, "")?;
        Ok(connections
            .iter()
            .filter(|c| c.workspace_id == workspace_id && c.kind == ProviderKind::Mail)
            .count() as u64)
    }

    pub fn entitlement_status(&self, ctx: &ActorContext) -> DomainResult<EntitlementStatus> {
        let (plan, seats) = self.effective_plan(ctx.workspace_id)?;
        Ok(EntitlementStatus {
            storage_used_bytes: self.storage_used_bytes(ctx.workspace_id)?,
            storage_limit_bytes: plan.storage_bytes_per_seat.saturating_mul(seats),
            mail_accounts_used: self.mail_accounts_used(ctx.workspace_id)?,
            mail_accounts_limit: plan.connected_mail_accounts,
            ai_credits_per_seat_month: plan.ai_credits_per_seat_month,
            plan,
            seats,
        })
    }

    /// The connected-mail-accounts entitlement, checked before
    /// a new mail connection is created (WP14 calls this).
    pub fn check_mail_account_entitlement(&self, workspace_id: Id) -> DomainResult<()> {
        let (plan, _seats) = self.effective_plan(workspace_id)?;
        if let Some(limit) = plan.connected_mail_accounts {
            let used = self.mail_accounts_used(workspace_id)?;
            if used >= limit {
                let refusal = EntitlementRefusal {
                    entitlement: "connected mail accounts".to_string(),
                    current: used,
                    limit,
                    remedy: "upgrade the plan or disconnect an account".to_string(),
                };
                return Err(DomainError::Unprocessable(refusal.message()));
            }
        }
        Ok(())
    }

    /// The storage entitlement, checked before content is
    /// admitted: the refusal names the quota, the current
    /// usage, and the path to raise it.
    pub fn check_storage_entitlement(
        &self,
        workspace_id: Id,
        additional_bytes: u64,
    ) -> DomainResult<()> {
        let (plan, seats) = self.effective_plan(workspace_id)?;
        let limit = plan.storage_bytes_per_seat.saturating_mul(seats);
        let used = self.storage_used_bytes(workspace_id)?;
        if used.saturating_add(additional_bytes) > limit {
            let refusal = EntitlementRefusal {
                entitlement: "storage".to_string(),
                current: used,
                limit,
                remedy: "raise the plan or free space".to_string(),
            };
            return Err(DomainError::Unprocessable(refusal.message()));
        }
        Ok(())
    }

    /// Administrator usage drill-down: quantities only — file
    /// sizes and owners, connection counts — never contents.
    pub fn workspace_usage(&self, ctx: &ActorContext) -> DomainResult<WorkspaceUsage> {
        require_plan_admin(ctx)?;
        let (plan, seats) = self.effective_plan(ctx.workspace_id)?;
        let files: Vec<crate::FileRecord> = self.scan(coll::FILES, "")?;
        let items: Vec<crate::Item> = self.scan(coll::ITEMS, "")?;
        let owner_of: std::collections::HashMap<Id, Id> = items
            .iter()
            .filter(|i| i.workspace_id == ctx.workspace_id)
            .map(|i| (i.id, i.owner_id))
            .collect();
        let mut per_member: std::collections::HashMap<Id, MemberUsage> =
            std::collections::HashMap::new();
        for file in files
            .iter()
            .filter(|f| f.workspace_id == ctx.workspace_id && f.deleted_at.is_none())
        {
            if let Some(owner) = owner_of.get(&file.item_id) {
                let entry = per_member.entry(*owner).or_insert(MemberUsage {
                    member_id: *owner,
                    file_count: 0,
                    file_bytes: 0,
                });
                entry.file_count += 1;
                entry.file_bytes += file.size;
            }
        }
        let mut per_member_files: Vec<MemberUsage> = per_member.into_values().collect();
        per_member_files.sort_by_key(|u| u.member_id.to_hex());
        Ok(WorkspaceUsage {
            storage_used_bytes: self.storage_used_bytes(ctx.workspace_id)?,
            storage_limit_bytes: plan.storage_bytes_per_seat.saturating_mul(seats),
            mail_accounts_used: self.mail_accounts_used(ctx.workspace_id)?,
            member_count: self.active_memberships(ctx.workspace_id)?.len() as u64,
            per_member_files,
        })
    }

    // -----------------------------------------------------------------
    // Export
    // -----------------------------------------------------------------

    /// The classes an Export covers, as (class name, collection,
    /// format). A class whose records carry no workspace marker
    /// is handled specially below.
    fn export_classes() -> Vec<(&'static str, &'static str, &'static str)> {
        vec![
            ("memberships", coll::MEMBERSHIPS, "json"),
            ("items", coll::ITEMS, "json"),
            ("links", coll::LINKS, "json"),
            ("permissions", coll::GRANTS, "json"),
            ("documents", coll::DOCUMENTS, "json"),
            ("tasks", coll::TASKS, "json"),
            ("database objects", coll::DB_OBJECTS, "json"),
            ("database fields", coll::DB_FIELDS, "json"),
            ("database records", coll::DB_RECORDS, "json"),
            ("files", coll::FILES, "json"),
            (
                "provider connections (metadata only)",
                coll::PROVIDER_CONNECTIONS,
                "json",
            ),
            ("mail threads", coll::MAIL_THREADS, "json"),
            ("mail messages", coll::MAIL_MESSAGES, "json"),
            ("calendar events", coll::CALENDAR_EVENTS, "json"),
            ("import plans", coll::IMPORT_PLANS, "json"),
            ("import identity map", coll::IMPORT_IDENTITY_MAP, "json"),
        ]
    }

    pub fn export_record(&self, export_id: Id) -> DomainResult<Option<ExportRecord>> {
        self.load(coll::EXPORTS, &export_id.to_hex())
    }

    pub fn list_exports(&self, ctx: &ActorContext) -> DomainResult<Vec<ExportRecord>> {
        require_plan_admin(ctx)?;
        let mut exports: Vec<ExportRecord> = self.scan(coll::EXPORTS, "")?;
        exports.retain(|e| e.workspace_id == ctx.workspace_id);
        exports.sort_by_key(|e| std::cmp::Reverse(e.created_at));
        Ok(exports)
    }

    /// Verify an Export against its manifest: the artefact
    /// parses and every class count matches.
    pub fn verify_export(&self, ctx: &ActorContext, export_id: Id) -> DomainResult<bool> {
        require_plan_admin(ctx)?;
        let record = self
            .export_record(export_id)?
            .filter(|e| e.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("export not found"))?;
        if record.state != "completed" {
            return Ok(false);
        }
        let Some(artefact) = &record.artefact else {
            return Ok(false);
        };
        let bundle: serde_json::Value = match serde_json::from_str(artefact) {
            Ok(value) => value,
            Err(_) => return Ok(false),
        };
        for entry in &record.manifest {
            let count = bundle[&entry.class]
                .as_array()
                .map(|a| a.len())
                .unwrap_or(0);
            if count != entry.count {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl<S: Store + BlobStore> Domain<S> {
    /// Delete an Export and, with it, its artefact: the record,
    /// the File carrier (Item, record, and blob) go together, so
    /// deleting an Export never leaves its bundle behind in the
    /// file framework.
    pub fn delete_export(&self, ctx: &ActorContext, export_id: Id) -> DomainResult<()> {
        require_plan_admin(ctx)?;
        let record = self
            .export_record(export_id)?
            .filter(|e| e.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("export not found"))?;
        if record.requested_by != ctx.user_id && ctx.role != Role::Owner {
            return Err(DomainError::unauthorised(
                "an export is deleted by its requesting administrator",
            ));
        }
        if let Some(file_id) = record.artefact_file_id {
            if let Some(file) = self.file_by_id(file_id)? {
                let _ = self.store.remove_blob(&file.blob_id);
            }
            self.delete_record(coll::FILES, &file_id.to_hex())?;
            self.delete_record(coll::ITEMS, &file_id.to_hex())?;
        }
        self.delete_record(coll::EXPORTS, &export_id.to_hex())?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "workspace.export_deleted",
            "export",
            &export_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    /// Download an Export's artefact: through its File carrier
    /// when one exists (the WP32 path), else from the record's
    /// retained bundle. Administrator or Owner only, like the
    /// Export itself.
    pub fn download_export(
        &self,
        ctx: &ActorContext,
        export_item_id: Id,
    ) -> DomainResult<(String, Vec<u8>)> {
        require_plan_admin(ctx)?;
        let record: ExportRecord = self
            .load(coll::EXPORTS, &export_item_id.to_hex())?
            .filter(|r: &ExportRecord| r.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("export not found"))?;
        let filename = format!("workspace-export-{}.json", export_item_id.to_hex());
        if let Some(file_id) = record.artefact_file_id {
            if let Some(file) = self.file_by_id(file_id)? {
                let bytes = self
                    .store
                    .get_blob(&file.blob_id)?
                    .ok_or_else(|| DomainError::not_found("export artefact missing"))?;
                return Ok((filename, bytes));
            }
        }
        let text = record
            .artefact
            .ok_or_else(|| DomainError::not_found("export artefact missing"))?;
        Ok((filename, text.into_bytes()))
    }

    /// Run an Export now: assemble the point-in-time bundle and
    /// its manifest. A class that cannot be extracted fails the
    /// whole Export, named — never a partial presented as
    /// complete.
    pub fn create_export(&self, ctx: &ActorContext) -> DomainResult<ExportRecord> {
        require_plan_admin(ctx)?;
        let item = self.create_item(ctx, "WorkspaceExport", "Workspace export")?;
        let as_of = self.clock.now_millis();
        let mut record = ExportRecord {
            item_id: item.id,
            workspace_id: ctx.workspace_id,
            requested_by: ctx.user_id,
            state: "building".to_string(),
            as_of,
            manifest: Vec::new(),
            failure_reason: None,
            artefact: None,
            artefact_file_id: None,
            created_at: as_of,
        };
        let mut bundle = serde_json::Map::new();
        bundle.insert(
            "workspace".to_string(),
            serde_json::json!({
                "id": ctx.workspace_id.to_hex(),
                "as_of": as_of,
                "format": "intendant-workspace-export/1",
            }),
        );
        // Some record classes carry no workspace marker of
        // their own (database fields and records): their
        // workspace is their parent object's.
        let parent_workspace: std::collections::HashMap<String, String> = {
            let objects: Vec<crate::databases::ObjectDefinition> =
                self.scan(coll::DB_OBJECTS, "")?;
            objects
                .iter()
                .map(|o| (o.id.to_hex(), o.workspace_id.to_hex()))
                .collect()
        };
        for (class, collection, format) in Self::export_classes() {
            match self.export_class(ctx.workspace_id, collection, as_of, &parent_workspace) {
                Ok(values) => {
                    record.manifest.push(ManifestEntry {
                        class: class.to_string(),
                        count: values.len(),
                        format: format.to_string(),
                        note: None,
                    });
                    bundle.insert(class.to_string(), serde_json::Value::Array(values));
                }
                Err(error) => {
                    record.state = "failed".to_string();
                    record.failure_reason = Some(format!(
                        "class '{class}' could not be extracted: {}",
                        error.message()
                    ));
                    record.manifest.push(ManifestEntry {
                        class: class.to_string(),
                        count: 0,
                        format: format.to_string(),
                        note: Some("extraction failed".to_string()),
                    });
                    self.save(coll::EXPORTS, &record.item_id.to_hex(), &record)?;
                    self.audit(
                        Some(ctx.workspace_id),
                        Some(ctx.user_id),
                        "workspace.export",
                        "export",
                        &record.item_id.to_hex(),
                        "failed",
                        None,
                        record.failure_reason.clone(),
                    )?;
                    return Ok(record);
                }
            }
        }
        // File contents travel hex-encoded in their own class,
        // so the bundle is self-contained.
        match self.export_file_contents(ctx.workspace_id, as_of) {
            Ok(values) => {
                record.manifest.push(ManifestEntry {
                    class: "file contents".to_string(),
                    count: values.len(),
                    format: "json (hex content)".to_string(),
                    note: None,
                });
                bundle.insert(
                    "file contents".to_string(),
                    serde_json::Value::Array(values),
                );
            }
            Err(error) => {
                record.state = "failed".to_string();
                record.failure_reason = Some(format!(
                    "class 'file contents' could not be extracted: {}",
                    error.message()
                ));
                self.save(coll::EXPORTS, &record.item_id.to_hex(), &record)?;
                return Ok(record);
            }
        }
        record.state = "completed".to_string();
        let artefact_text = serde_json::Value::Object(bundle).to_string();
        record.artefact = Some(artefact_text.clone());
        // The artefact rides the file framework (WP32): a File
        // Item and its blob, created through the same substrate
        // as every other File, so download, sharing, and
        // deletion treat the Export like any other content.
        {
            let bytes = artefact_text.as_bytes();
            let file_item = self.create_item(
                ctx,
                "File",
                &format!("Workspace export {}", record.item_id.to_hex()),
            )?;
            let blob_id = format!("blob:{}", self.new_id().to_hex());
            self.store.put_blob(&blob_id, bytes)?;
            let file_record = crate::FileRecord {
                item_id: file_item.id,
                workspace_id: ctx.workspace_id,
                name: file_item.title.clone(),
                folder_id: None,
                origin: crate::FileOrigin::SystemGenerated,
                state: crate::FileState::Ready,
                size: bytes.len() as u64,
                fingerprint: crate::foundation::sha256_hex(bytes),
                version: 1,
                blob_id,
                content_type: "application/json".to_string(),
                extracted_text: None,
                extraction_failed: false,
                preview_available: false,
                source_item_id: None,
                source_position: None,
                inherits_source_sharing: false,
                deleted_at: None,
                created_at: self.now(),
            };
            self.save(coll::FILES, &file_record.item_id.to_hex(), &file_record)?;
            record.artefact_file_id = Some(file_item.id);
        }
        self.save(coll::EXPORTS, &record.item_id.to_hex(), &record)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "workspace.export",
            "export",
            &record.item_id.to_hex(),
            "ok",
            None,
            Some(format!("{} classes", record.manifest.len())),
        )?;
        Ok(record)
    }

    fn export_class(
        &self,
        workspace_id: Id,
        collection: &str,
        as_of: i64,
        parent_workspace: &std::collections::HashMap<String, String>,
    ) -> DomainResult<Vec<serde_json::Value>> {
        let rows = self.store.scan_all(collection)?;
        let mut values = Vec::new();
        for (_key, bytes) in rows {
            let value: serde_json::Value = serde_json::from_slice(&bytes)
                .map_err(|e| DomainError::ServiceUnavailable(e.to_string()))?;
            let record_workspace = value["workspace_id"]
                .as_str()
                .map(|s| s.to_string())
                .or_else(|| {
                    value["object_id"]
                        .as_str()
                        .and_then(|object_id| parent_workspace.get(object_id).cloned())
                });
            let created = value["created_at"].as_i64().unwrap_or(0);
            if record_workspace.as_deref() == Some(workspace_id.to_hex().as_str())
                && created <= as_of
            {
                values.push(value);
            }
        }
        Ok(values)
    }

    fn export_file_contents(
        &self,
        workspace_id: Id,
        as_of: i64,
    ) -> DomainResult<Vec<serde_json::Value>> {
        let files: Vec<crate::FileRecord> = self.scan(coll::FILES, "")?;
        let mut values = Vec::new();
        for file in files.iter().filter(|f| {
            f.workspace_id == workspace_id && f.deleted_at.is_none() && f.created_at <= as_of
        }) {
            let bytes = self.store.get_blob(&file.blob_id)?.unwrap_or_default();
            // Hex encoding keeps the bundle self-contained
            // without a new dependency for this module.
            let mut hex = String::with_capacity(bytes.len() * 2);
            for byte in &bytes {
                hex.push_str(&format!("{byte:02x}"));
            }
            values.push(serde_json::json!({
                "file_id": file.item_id.to_hex(),
                "name": file.name,
                "content_type": file.content_type,
                "content_hex": hex,
            }));
        }
        Ok(values)
    }
}

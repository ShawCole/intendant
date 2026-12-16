//! WP17 — The CRM layer (specification pass S16) on the grafted
//! database substrate.
//!
//! Companies, Contacts, and Opportunities are registry Objects;
//! their Records are Items. Record access is Team Sharing: every
//! member of the workspace team may read and work the records,
//! and Guests — who hold no membership — have no CRM standing at
//! all (entry 133). Company Stage is exactly Lead, Demo,
//! Customer, or Churned, plus the distinct unplaced state the
//! product calls "No stage"; Pipeline Stage is separate
//! Opportunity machinery and the two never interact.
//!
//! Associations between a CRM Record and the rest of the
//! workspace (mail threads, events, tasks, documents) are Rows of
//! the Associations Junction Object: the record side is a Morph
//! Relation over Companies and Contacts, and the Row carries the
//! association's own Fields — its source and its suppression
//! state. A member removing an automatic association records a
//! suppression, and no later automation re-creates it. Timelines
//! are derivations over live associations, filtered by what the
//! viewer can open; Last Interaction is derived the same way.

use crate::coll;
use crate::databases::{CellValue, FieldSpec, FieldType, OnDelete, SelectOption};
use crate::mail::{MailMessageRec, MailThreadRec};
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};

pub const COMPANY_STAGES: [&str; 4] = ["Lead", "Demo", "Customer", "Churned"];

/// The lifecycle stages a fresh Contacts object carries
/// (Phase D): people move through stages too, and a
/// contacts pipeline's board groups by this field.
pub const CONTACT_STAGES: [&str; 3] = ["Lead", "Subscriber", "Customer"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrmSetup {
    pub workspace_id: crate::Id,
    pub companies_object_id: crate::Id,
    pub contacts_object_id: crate::Id,
    pub opportunities_object_id: crate::Id,
    pub associations_object_id: crate::Id,
    /// Field identifiers, resolved once at setup.
    pub company_name_field: crate::Id,
    pub company_domain_field: crate::Id,
    pub company_stage_field: crate::Id,
    pub company_last_interaction_field: crate::Id,
    pub contact_name_field: crate::Id,
    pub contact_emails_field: crate::Id,
    pub contact_company_field: crate::Id,
    pub opportunity_name_field: crate::Id,
    pub opportunity_pipeline_field: crate::Id,
    pub opportunity_stage_field: crate::Id,
    pub opportunity_value_field: crate::Id,
    pub association_record_field: crate::Id,
    pub association_target_ref_field: crate::Id,
    pub association_target_kind_field: crate::Id,
    pub association_source_field: crate::Id,
    pub association_suppressed_field: crate::Id,
    /// Automatic creation from mail (S16): when on, a new external
    /// address creates its Contact (and Company by domain).
    pub auto_create_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct PipelineStage {
    pub id: String,
    pub label: String,
}

fn default_pipeline_tracks() -> String {
    "opportunities".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct CrmPipeline {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: crate::Id,
    /// What the pipeline tracks (Phase D): "opportunities"
    /// (deals; the default every earlier pipeline has) or
    /// "contacts" (people on the People board).
    #[serde(default = "default_pipeline_tracks")]
    pub tracks: String,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    pub name: String,
    pub stages: Vec<PipelineStage>,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub created_by: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageHistoryEntry {
    pub id: crate::Id,
    /// Monotonic within the workspace (the domain sequence), so
    /// history reads in the order the moves happened even when
    /// several share a timestamp.
    #[serde(default)]
    pub seq: u64,
    pub workspace_id: crate::Id,
    pub opportunity_id: crate::Id,
    pub from_stage: Option<String>,
    pub to_stage: String,
    pub member_id: crate::Id,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct EnrichmentOffer {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub record_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub field_id: crate::Id,
    pub field_name: String,
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub value: CellValue,
    pub source: String,
    /// "applied" (filled an empty property, provenance recorded),
    /// "pending" (a disagreement waiting in the review queue).
    pub status: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct TimelineEntry {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub association_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub target_item_id: crate::Id,
    pub target_kind: String,
    pub source: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub at: i64,
    pub target_title: String,
}

#[derive(Debug, Clone)]
pub struct CompanyView {
    pub record: crate::databases::DbRecord,
    /// The stage label, or "No stage" for the unplaced state.
    pub stage_label: String,
    pub last_interaction: Option<i64>,
}

fn text_cell(record: &crate::databases::DbRecord, field_id: crate::Id) -> String {
    match record.cells.get(&field_id.to_hex()) {
        Some(CellValue::Text(s)) => s.clone(),
        _ => String::new(),
    }
}

fn emails_cell(record: &crate::databases::DbRecord, field_id: crate::Id) -> Vec<String> {
    match record.cells.get(&field_id.to_hex()) {
        Some(CellValue::TextArray(values)) => values.clone(),
        Some(CellValue::Text(s)) if !s.is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn domain_of(email: &str) -> String {
    email
        .rsplit_once('@')
        .map(|(_, d)| d.to_lowercase())
        .unwrap_or_default()
}

impl<S: Store> Domain<S> {
    fn crm_setup_record(&self, workspace_id: crate::Id) -> DomainResult<Option<CrmSetup>> {
        self.load(coll::CRM_SETUP, &workspace_id.to_hex())
    }

    /// The workspace's CRM setup; a clear refusal when the CRM has
    /// not been set up (booking association relies on this to flag
    /// rather than fabricate).
    pub fn crm_setup(&self, workspace_id: crate::Id) -> DomainResult<CrmSetup> {
        self.crm_setup_record(workspace_id)?
            .ok_or_else(|| DomainError::not_found("the CRM is not set up in this workspace"))
    }

    /// Set the CRM up in a workspace: the four registry Objects,
    /// their relations, and team sharing for every current member.
    /// Idempotent: an existing setup is returned (with team
    /// sharing refreshed by an administrator caller).
    pub fn ensure_crm(&self, ctx: &ActorContext) -> DomainResult<CrmSetup> {
        if let Some(setup) = self.crm_setup_record(ctx.workspace_id)? {
            if matches!(ctx.role, crate::Role::Admin | crate::Role::Owner) {
                self.grant_crm_team_access(ctx, &setup)?;
                // Phase D: workspaces set up before contacts
                // had stages gain the field here, so a
                // contacts pipeline can group people by it.
                let has_stage = self
                    .db_fields(setup.contacts_object_id)?
                    .iter()
                    .any(|f| f.name == "stage");
                if !has_stage {
                    let select = |options: &[&str]| {
                        options
                            .iter()
                            .map(|o| SelectOption {
                                value: o.to_string(),
                                label: o.to_string(),
                                active: true,
                            })
                            .collect::<Vec<_>>()
                    };
                    let mut spec = FieldSpec::new("stage", "Stage", FieldType::Select);
                    spec.options = select(&CONTACT_STAGES);
                    self.create_field(ctx, setup.contacts_object_id, spec)?;
                }
            }
            return Ok(setup);
        }
        let select = |options: &[&str]| {
            options
                .iter()
                .map(|o| SelectOption {
                    value: o.to_string(),
                    label: o.to_string(),
                    active: true,
                })
                .collect::<Vec<_>>()
        };
        let mut stage_spec = FieldSpec::new("stage", "Stage", FieldType::Select);
        stage_spec.options = select(&COMPANY_STAGES);
        let companies = self.create_database(
            ctx,
            "Companies",
            vec![
                FieldSpec::new("name", "Name", FieldType::Text),
                FieldSpec::new("domain", "Domain", FieldType::Text),
                stage_spec,
                FieldSpec::new("lastInteraction", "Last Interaction", FieldType::DateTime),
            ],
        )?;
        let mut contact_stage_spec = FieldSpec::new("stage", "Stage", FieldType::Select);
        contact_stage_spec.options = select(&CONTACT_STAGES);
        let contacts = self.create_database(
            ctx,
            "Contacts",
            vec![
                FieldSpec::new("name", "Name", FieldType::Text),
                FieldSpec::new("emails", "Emails", FieldType::TextArray),
                FieldSpec::new("phone", "Phone", FieldType::Phone),
                contact_stage_spec,
            ],
        )?;
        let (contact_company_field, _) = self.create_relation_pair(
            ctx,
            contacts.id,
            FieldSpec::new("company", "Company", FieldType::Relation),
            companies.id,
            "contacts",
            "Contacts",
            false,
            OnDelete::SetNull,
        )?;
        let opportunities = self.create_database(
            ctx,
            "Opportunities",
            vec![
                FieldSpec::new("name", "Name", FieldType::Text),
                FieldSpec::new("pipeline", "Pipeline", FieldType::Text),
                FieldSpec::new("stage", "Stage", FieldType::Text),
                FieldSpec::new("value", "Value", FieldType::Currency),
            ],
        )?;
        self.create_relation_pair(
            ctx,
            opportunities.id,
            FieldSpec::new("company", "Company", FieldType::Relation),
            companies.id,
            "opportunities",
            "Opportunities",
            false,
            OnDelete::SetNull,
        )?;
        self.create_relation_pair(
            ctx,
            opportunities.id,
            FieldSpec::new("contact", "Contact", FieldType::Relation),
            contacts.id,
            "opportunities",
            "Opportunities",
            false,
            OnDelete::SetNull,
        )?;
        // The Associations Junction Object: own fields first, then
        // the Morph Relation that carries the record side.
        let associations = self.create_database(
            ctx,
            "Associations",
            vec![
                FieldSpec::new("targetRef", "Target", FieldType::Text),
                FieldSpec::new("targetKind", "Target Kind", FieldType::Text),
                FieldSpec::new("source", "Source", FieldType::Text),
                FieldSpec::new("suppressed", "Suppressed", FieldType::Checkbox),
            ],
        )?;
        let record_field = self.create_morph_relation(
            ctx,
            associations.id,
            FieldSpec::new("record", "Record", FieldType::Relation),
            vec![companies.id, contacts.id],
            false,
            OnDelete::Cascade,
        )?;
        let field_id = |object_id: crate::Id, name: &str| -> DomainResult<crate::Id> {
            self.db_fields(object_id)?
                .into_iter()
                .find(|f| f.name == name)
                .map(|f| f.id)
                .ok_or_else(|| DomainError::not_found(format!("field '{name}' not found")))
        };
        let setup = CrmSetup {
            workspace_id: ctx.workspace_id,
            companies_object_id: companies.id,
            contacts_object_id: contacts.id,
            opportunities_object_id: opportunities.id,
            associations_object_id: associations.id,
            company_name_field: field_id(companies.id, "name")?,
            company_domain_field: field_id(companies.id, "domain")?,
            company_stage_field: field_id(companies.id, "stage")?,
            company_last_interaction_field: field_id(companies.id, "lastInteraction")?,
            contact_name_field: field_id(contacts.id, "name")?,
            contact_emails_field: field_id(contacts.id, "emails")?,
            contact_company_field: contact_company_field.id,
            opportunity_name_field: field_id(opportunities.id, "name")?,
            opportunity_pipeline_field: field_id(opportunities.id, "pipeline")?,
            opportunity_stage_field: field_id(opportunities.id, "stage")?,
            opportunity_value_field: field_id(opportunities.id, "value")?,
            association_record_field: record_field.id,
            association_target_ref_field: field_id(associations.id, "targetRef")?,
            association_target_kind_field: field_id(associations.id, "targetKind")?,
            association_source_field: field_id(associations.id, "source")?,
            association_suppressed_field: field_id(associations.id, "suppressed")?,
            auto_create_enabled: false,
        };
        self.save(coll::CRM_SETUP, &ctx.workspace_id.to_hex(), &setup)?;
        self.grant_crm_team_access(ctx, &setup)?;
        Ok(setup)
    }

    /// Team Sharing (entry 133): every active member holds Editor
    /// standing on the CRM objects; the registry's own read rules
    /// do the rest.
    fn grant_crm_team_access(&self, ctx: &ActorContext, setup: &CrmSetup) -> DomainResult<()> {
        for membership in self.active_memberships(ctx.workspace_id)? {
            if membership.user_id == ctx.user_id {
                continue;
            }
            for object_id in [
                setup.companies_object_id,
                setup.contacts_object_id,
                setup.opportunities_object_id,
                setup.associations_object_id,
            ] {
                let _ = self.grant_access(
                    ctx,
                    object_id,
                    membership.user_id,
                    crate::AccessLevel::Editor,
                );
            }
        }
        Ok(())
    }

    pub fn set_crm_auto_create(&self, ctx: &ActorContext, enabled: bool) -> DomainResult<CrmSetup> {
        let _guard = self.write_guard();
        let mut setup = self.crm_setup(ctx.workspace_id)?;
        setup.auto_create_enabled = enabled;
        self.save(coll::CRM_SETUP, &ctx.workspace_id.to_hex(), &setup)?;
        Ok(setup)
    }

    // ------------------------------------------------------- companies

    pub fn create_company(
        &self,
        ctx: &ActorContext,
        name: &str,
        domain: &str,
    ) -> DomainResult<crate::databases::DbRecord> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let mut values = vec![(setup.company_name_field, CellValue::Text(name.to_string()))];
        if !domain.is_empty() {
            values.push((
                setup.company_domain_field,
                CellValue::Text(domain.to_lowercase()),
            ));
        }
        self.create_row(ctx, setup.companies_object_id, values)
    }

    /// Set or clear the Company Stage. None clears it: the record
    /// returns to the unplaced "No stage" state, which is not a
    /// stage.
    pub fn set_company_stage(
        &self,
        ctx: &ActorContext,
        company_id: crate::Id,
        stage: Option<&str>,
    ) -> DomainResult<crate::databases::DbRecord> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let value = match stage {
            Some(stage) => {
                if !COMPANY_STAGES.contains(&stage) {
                    return Err(DomainError::validation(format!(
                        "'{stage}' is not a company stage"
                    )));
                }
                Some(CellValue::Choice(stage.to_string()))
            }
            None => None,
        };
        self.set_cell(ctx, company_id, setup.company_stage_field, value)
    }

    pub fn company_view(
        &self,
        ctx: &ActorContext,
        company_id: crate::Id,
    ) -> DomainResult<CompanyView> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let record = self
            .db_record(company_id)?
            .filter(|r| r.object_id == setup.companies_object_id)
            .ok_or_else(|| DomainError::not_found("company not found"))?;
        let stage_label = match record.cells.get(&setup.company_stage_field.to_hex()) {
            Some(CellValue::Choice(stage)) => stage.clone(),
            _ => "No stage".to_string(),
        };
        Ok(CompanyView {
            last_interaction: self.derived_last_interaction(ctx, &setup, company_id)?,
            record,
            stage_label,
        })
    }

    /// Companies in presentation order: named companies by name;
    /// a nameless company sorts by its domain.
    pub fn list_companies(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<Vec<crate::databases::DbRecord>> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let mut out: Vec<crate::databases::DbRecord> = self
            .scan::<crate::databases::DbRecord>(coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r| r.object_id == setup.companies_object_id && !r.deleted)
            .collect();
        out.sort_by(|a, b| {
            let key = |r: &crate::databases::DbRecord| {
                let name = text_cell(r, setup.company_name_field);
                if name.is_empty() {
                    text_cell(r, setup.company_domain_field)
                } else {
                    name
                }
            };
            key(a).to_lowercase().cmp(&key(b).to_lowercase())
        });
        Ok(out)
    }

    pub fn find_company_by_domain(
        &self,
        workspace_id: crate::Id,
        domain: &str,
    ) -> DomainResult<Option<crate::databases::DbRecord>> {
        let setup = self.crm_setup(workspace_id)?;
        let domain = domain.to_lowercase();
        Ok(self
            .scan::<crate::databases::DbRecord>(coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r| r.object_id == setup.companies_object_id && !r.deleted)
            .find(|r| text_cell(r, setup.company_domain_field).to_lowercase() == domain))
    }

    // -------------------------------------------------------- contacts

    pub fn create_contact(
        &self,
        ctx: &ActorContext,
        name: &str,
        emails: Vec<String>,
        company_id: Option<crate::Id>,
    ) -> DomainResult<crate::databases::DbRecord> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let mut values = vec![
            (setup.contact_name_field, CellValue::Text(name.to_string())),
            (setup.contact_emails_field, CellValue::TextArray(emails)),
        ];
        if let Some(company_id) = company_id {
            values.push((
                setup.contact_company_field,
                CellValue::Relation(vec![company_id]),
            ));
        }
        self.create_row(ctx, setup.contacts_object_id, values)
    }

    /// Contacts in presentation order: named by name; a nameless
    /// contact sorts by its first email address.
    pub fn list_contacts(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<Vec<crate::databases::DbRecord>> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let mut out: Vec<crate::databases::DbRecord> = self
            .scan::<crate::databases::DbRecord>(coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r| r.object_id == setup.contacts_object_id && !r.deleted)
            .collect();
        out.sort_by(|a, b| {
            let key = |r: &crate::databases::DbRecord| {
                let name = text_cell(r, setup.contact_name_field);
                if name.is_empty() {
                    emails_cell(r, setup.contact_emails_field)
                        .first()
                        .cloned()
                        .unwrap_or_default()
                } else {
                    name
                }
            };
            key(a).to_lowercase().cmp(&key(b).to_lowercase())
        });
        Ok(out)
    }

    /// The deterministic duplicate-address rule (entry 132): when
    /// several Contacts hold an address, the first match by
    /// creation time, then identifier, is the match; the ambiguity
    /// is surfaced by `contacts_holding_email`.
    pub fn find_contact_by_email(
        &self,
        workspace_id: crate::Id,
        email: &str,
    ) -> DomainResult<Option<crate::databases::DbRecord>> {
        Ok(self
            .contacts_holding_email(workspace_id, email)?
            .into_iter()
            .next())
    }

    pub fn contacts_holding_email(
        &self,
        workspace_id: crate::Id,
        email: &str,
    ) -> DomainResult<Vec<crate::databases::DbRecord>> {
        let setup = self.crm_setup(workspace_id)?;
        let email = email.to_lowercase();
        let mut out: Vec<crate::databases::DbRecord> = self
            .scan::<crate::databases::DbRecord>(coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r| r.object_id == setup.contacts_object_id && !r.deleted)
            .filter(|r| {
                emails_cell(r, setup.contact_emails_field)
                    .iter()
                    .any(|e| e.to_lowercase() == email)
            })
            .collect();
        out.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then(a.id.to_hex().cmp(&b.id.to_hex()))
        });
        Ok(out)
    }

    /// Match a contact by any of their addresses, or create one;
    /// a company is matched or created by the address's domain and
    /// linked. Returns the contact and whether it was created.
    pub fn match_or_create_contact(
        &self,
        ctx: &ActorContext,
        name: &str,
        email: &str,
    ) -> DomainResult<(crate::databases::DbRecord, bool)> {
        if let Some(contact) = self.find_contact_by_email(ctx.workspace_id, email)? {
            return Ok((contact, false));
        }
        let domain = domain_of(email);
        let company_id = if domain.is_empty() {
            None
        } else {
            match self.find_company_by_domain(ctx.workspace_id, &domain)? {
                Some(company) => Some(company.id),
                None => Some(self.create_company(ctx, "", &domain)?.id),
            }
        };
        let contact = self.create_contact(ctx, name, vec![email.to_string()], company_id)?;
        Ok((contact, true))
    }

    // ---------------------------------------------------- associations

    fn association_rows(&self, setup: &CrmSetup) -> DomainResult<Vec<crate::databases::DbRecord>> {
        Ok(self
            .scan::<crate::databases::DbRecord>(coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r| r.object_id == setup.associations_object_id && !r.deleted)
            .collect())
    }

    fn association_record_of(
        row: &crate::databases::DbRecord,
        setup: &CrmSetup,
    ) -> Option<crate::Id> {
        match row.cells.get(&setup.association_record_field.to_hex()) {
            Some(CellValue::Relation(targets)) => targets.first().copied(),
            _ => None,
        }
    }

    fn association_target(row: &crate::databases::DbRecord, setup: &CrmSetup) -> String {
        text_cell(row, setup.association_target_ref_field)
    }

    fn association_suppressed(row: &crate::databases::DbRecord, setup: &CrmSetup) -> bool {
        matches!(
            row.cells.get(&setup.association_suppressed_field.to_hex()),
            Some(CellValue::Bool(true))
        )
    }

    /// Associate a CRM record with any workspace Item. Idempotent
    /// per (record, target): a live association is returned as it
    /// stands; a suppressed one is returned suppressed and never
    /// silently re-created (the suppression rule).
    pub fn crm_associate(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
        target_item_id: crate::Id,
        target_kind: &str,
        source: &str,
    ) -> DomainResult<crate::databases::DbRecord> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        for row in self.association_rows(&setup)? {
            if Self::association_record_of(&row, &setup) == Some(record_id)
                && Self::association_target(&row, &setup) == target_item_id.to_hex()
            {
                return Ok(row);
            }
        }
        let row = self.create_row(
            ctx,
            setup.associations_object_id,
            vec![
                (
                    setup.association_record_field,
                    CellValue::Relation(vec![record_id]),
                ),
                (
                    setup.association_target_ref_field,
                    CellValue::Text(target_item_id.to_hex()),
                ),
                (
                    setup.association_target_kind_field,
                    CellValue::Text(target_kind.to_string()),
                ),
                (
                    setup.association_source_field,
                    CellValue::Text(source.to_string()),
                ),
                (setup.association_suppressed_field, CellValue::Bool(false)),
            ],
        )?;
        // Best-effort Last Interaction cell maintenance for
        // companies; the derived value (below) is authoritative.
        if let Some(record) = self.db_record(record_id)? {
            if record.object_id == setup.companies_object_id {
                if let Some(item) = self.item_by_id(target_item_id)? {
                    let _ = self.set_cell(
                        ctx,
                        record_id,
                        setup.company_last_interaction_field,
                        Some(CellValue::DateTime(item.updated_at)),
                    );
                }
            }
        }
        Ok(row)
    }

    /// Remove an association: the Row stays as a suppression
    /// record, so the association leaves every timeline and no
    /// automation re-creates it.
    pub fn crm_dissociate(
        &self,
        ctx: &ActorContext,
        association_id: crate::Id,
    ) -> DomainResult<crate::databases::DbRecord> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        self.set_cell(
            ctx,
            association_id,
            setup.association_suppressed_field,
            Some(CellValue::Bool(true)),
        )
    }

    /// A record's timeline: live associations whose targets the
    /// viewer can open (an unopenable target contributes nothing,
    /// not even its existence), newest first.
    /// The record whose timeline holds `target_id`, if any
    /// (used by import undo's built-upon check).
    pub fn crm_records_referencing(
        &self,
        workspace_id: crate::Id,
        target_id: crate::Id,
    ) -> DomainResult<Option<crate::Id>> {
        let Some(setup) = self.crm_setup_record(workspace_id)? else {
            return Ok(None);
        };
        let rows: Vec<crate::databases::DbRecord> = self
            .scan::<crate::databases::DbRecord>(crate::coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r: &crate::databases::DbRecord| {
                r.object_id == setup.associations_object_id && !r.deleted
            })
            .collect();
        for row in rows {
            let suppressed = matches!(
                row.cells.get(&setup.association_suppressed_field.to_hex()),
                Some(CellValue::Bool(true))
            );
            if suppressed {
                continue;
            }
            if row.cells.get(&setup.association_target_ref_field.to_hex())
                == Some(&CellValue::Text(target_id.to_hex()))
            {
                if let Some(CellValue::Relation(records)) =
                    row.cells.get(&setup.association_record_field.to_hex())
                {
                    if let Some(record_id) = records.first() {
                        return Ok(Some(*record_id));
                    }
                }
            }
        }
        Ok(None)
    }

    /// The record's full association history for
    /// agent answers (the crm.timeline protocol read).
    /// Unlike crm_timeline — the member-facing record
    /// timeline, which hides what the viewer cannot
    /// open — this read is bounded by the caller's
    /// workspace and the credential's CRM scope: an
    /// agent asked about a record reports its history
    /// whole, and the session transcript witnesses
    /// exactly what was read. Opening a target still
    /// goes through the target's own surface.
    pub fn crm_record_history(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
    ) -> DomainResult<Vec<TimelineEntry>> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let mut out = Vec::new();
        for row in self.association_rows(&setup)? {
            if Self::association_record_of(&row, &setup) != Some(record_id) {
                continue;
            }
            if Self::association_suppressed(&row, &setup) {
                continue;
            }
            let target_hex = Self::association_target(&row, &setup);
            let Some(target_id) = crate::Id::parse(&target_hex) else {
                continue;
            };
            let Some(item) = self.item_by_id(target_id)? else {
                continue;
            };
            if item.deleted || item.workspace_id != ctx.workspace_id {
                continue;
            }
            out.push(TimelineEntry {
                association_id: row.id,
                target_item_id: target_id,
                target_kind: text_cell(&row, setup.association_target_kind_field),
                source: text_cell(&row, setup.association_source_field),
                at: item.updated_at,
                target_title: item.title.clone(),
            });
        }
        out.sort_by_key(|entry| std::cmp::Reverse(entry.at));
        Ok(out)
    }

    pub fn crm_timeline(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
    ) -> DomainResult<Vec<TimelineEntry>> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let mut out = Vec::new();
        for row in self.association_rows(&setup)? {
            if Self::association_record_of(&row, &setup) != Some(record_id) {
                continue;
            }
            if Self::association_suppressed(&row, &setup) {
                continue;
            }
            let target_hex = Self::association_target(&row, &setup);
            let Some(target_id) = crate::Id::parse(&target_hex) else {
                continue;
            };
            let Some(item) = self.item_by_id(target_id)? else {
                continue;
            };
            if item.deleted || self.access_level_for(ctx.user_id, &item)?.is_none() {
                continue;
            }
            out.push(TimelineEntry {
                association_id: row.id,
                target_item_id: target_id,
                target_kind: text_cell(&row, setup.association_target_kind_field),
                source: text_cell(&row, setup.association_source_field),
                at: item.updated_at,
                target_title: item.title.clone(),
            });
        }
        out.sort_by_key(|entry| std::cmp::Reverse(entry.at));
        Ok(out)
    }

    /// Last Interaction is a derivation: the latest associated
    /// activity, recomputed on read — dissociation recomputes it
    /// to the next latest, or to empty.
    pub fn derived_last_interaction(
        &self,
        ctx: &ActorContext,
        setup: &CrmSetup,
        record_id: crate::Id,
    ) -> DomainResult<Option<i64>> {
        let _ = setup;
        Ok(self
            .crm_timeline(ctx, record_id)?
            .iter()
            .map(|entry| entry.at)
            .max())
    }

    /// Mail association (called from WP15 ingest): a matching
    /// Thread appears on the sender Contact's timeline — and on
    /// their Company's — sourced automatic-by-match. With
    /// automatic creation enabled, a new external address creates
    /// the Contact (and Company by domain) first.
    pub fn crm_auto_associate_mail(
        &self,
        ctx: &ActorContext,
        thread: &MailThreadRec,
        message: &MailMessageRec,
    ) -> DomainResult<()> {
        let Ok(setup) = self.crm_setup(ctx.workspace_id) else {
            return Ok(());
        };
        let contact = match self.find_contact_by_email(ctx.workspace_id, &message.from)? {
            Some(contact) => Some(contact),
            None if setup.auto_create_enabled => {
                Some(self.match_or_create_contact(ctx, "", &message.from)?.0)
            }
            None => None,
        };
        if let Some(contact) = contact {
            self.crm_associate(
                ctx,
                contact.id,
                thread.item_id,
                "MailThread",
                "automatic-by-match",
            )?;
            if let Some(CellValue::Relation(companies)) = contact
                .cells
                .get(&setup.contact_company_field.to_hex())
                .cloned()
            {
                for company_id in companies {
                    self.crm_associate(
                        ctx,
                        company_id,
                        thread.item_id,
                        "MailThread",
                        "automatic-by-match",
                    )?;
                }
            }
        }
        Ok(())
    }

    /// Booking association (called from WP16): the guest is
    /// matched or created as a Contact, their Company matched or
    /// created by domain, and the Event lands on both timelines.
    /// Returns the Contact's item identifier.
    pub fn crm_associate_booking(
        &self,
        ctx: &ActorContext,
        guest_name: &str,
        guest_email: &str,
        event_item_id: crate::Id,
    ) -> DomainResult<crate::Id> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let (contact, _) = self.match_or_create_contact(ctx, guest_name, guest_email)?;
        self.crm_associate(ctx, contact.id, event_item_id, "CalendarEvent", "booking")?;
        if let Some(CellValue::Relation(companies)) = contact
            .cells
            .get(&setup.contact_company_field.to_hex())
            .cloned()
        {
            for company_id in companies {
                self.crm_associate(ctx, company_id, event_item_id, "CalendarEvent", "booking")?;
            }
        }
        Ok(contact.id)
    }

    // ------------------------------------------------------- pipelines

    pub fn create_pipeline(
        &self,
        ctx: &ActorContext,
        name: &str,
        stage_labels: Vec<String>,
        tracks: &str,
    ) -> DomainResult<CrmPipeline> {
        let _guard = self.write_guard();
        let _ = self.crm_setup(ctx.workspace_id)?;
        if tracks != "opportunities" && tracks != "contacts" {
            return Err(DomainError::validation(
                "a pipeline tracks opportunities or contacts",
            ));
        }
        let stages = stage_labels
            .iter()
            .enumerate()
            .map(|(i, label)| PipelineStage {
                id: format!("stage-{}", i + 1),
                label: label.clone(),
            })
            .collect();
        let pipeline = CrmPipeline {
            id: self.new_id(),
            tracks: tracks.to_string(),
            workspace_id: ctx.workspace_id,
            name: name.to_string(),
            stages,
            created_by: ctx.user_id,
            created_at: self.now(),
        };
        self.save(
            coll::CRM_PIPELINES,
            &format!("pipeline:{}", pipeline.id.to_hex()),
            &pipeline,
        )?;
        Ok(pipeline)
    }

    pub fn crm_pipeline(&self, pipeline_id: crate::Id) -> DomainResult<Option<CrmPipeline>> {
        self.load(
            coll::CRM_PIPELINES,
            &format!("pipeline:{}", pipeline_id.to_hex()),
        )
    }

    /// Every pipeline in the actor's workspace, oldest first.
    pub fn list_pipelines(&self, ctx: &ActorContext) -> DomainResult<Vec<CrmPipeline>> {
        let _ = self.crm_setup(ctx.workspace_id)?;
        let mut pipelines: Vec<CrmPipeline> = self
            .scan::<CrmPipeline>(coll::CRM_PIPELINES, "pipeline:")?
            .into_iter()
            .filter(|pipeline| pipeline.workspace_id == ctx.workspace_id)
            .collect();
        pipelines.sort_by_key(|pipeline| pipeline.created_at);
        Ok(pipelines)
    }

    fn save_pipeline(&self, pipeline: &CrmPipeline) -> DomainResult<()> {
        self.save(
            coll::CRM_PIPELINES,
            &format!("pipeline:{}", pipeline.id.to_hex()),
            pipeline,
        )
    }

    /// Rename a stage: assignments hold the stage's identity, so
    /// they show the new name and are otherwise unchanged.
    pub fn rename_pipeline_stage(
        &self,
        ctx: &ActorContext,
        pipeline_id: crate::Id,
        stage_id: &str,
        new_label: &str,
    ) -> DomainResult<CrmPipeline> {
        let _guard = self.write_guard();
        let mut pipeline = self
            .crm_pipeline(pipeline_id)?
            .filter(|p| p.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("pipeline not found"))?;
        let stage = pipeline
            .stages
            .iter_mut()
            .find(|s| s.id == stage_id)
            .ok_or_else(|| DomainError::not_found("stage not found"))?;
        stage.label = new_label.to_string();
        self.save_pipeline(&pipeline)?;
        Ok(pipeline)
    }

    /// Reorder stages: the pipeline's order changes; assignments
    /// do not.
    pub fn reorder_pipeline_stages(
        &self,
        ctx: &ActorContext,
        pipeline_id: crate::Id,
        stage_ids_in_order: Vec<String>,
    ) -> DomainResult<CrmPipeline> {
        let _guard = self.write_guard();
        let mut pipeline = self
            .crm_pipeline(pipeline_id)?
            .filter(|p| p.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("pipeline not found"))?;
        if stage_ids_in_order.len() != pipeline.stages.len() {
            return Err(DomainError::validation(
                "a reorder names every stage exactly once",
            ));
        }
        let mut reordered = Vec::new();
        for id in &stage_ids_in_order {
            let stage = pipeline
                .stages
                .iter()
                .find(|s| &s.id == id)
                .cloned()
                .ok_or_else(|| {
                    DomainError::validation("a reorder names only the pipeline's stages")
                })?;
            reordered.push(stage);
        }
        pipeline.stages = reordered;
        self.save_pipeline(&pipeline)?;
        Ok(pipeline)
    }

    /// Remove a stage. A stage holding Opportunities cannot be
    /// removed without a destination: the removal is refused and
    /// nothing changes. With a destination, the holders move.
    pub fn remove_pipeline_stage(
        &self,
        ctx: &ActorContext,
        pipeline_id: crate::Id,
        stage_id: &str,
        destination_stage_id: Option<&str>,
    ) -> DomainResult<CrmPipeline> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let mut pipeline = self
            .crm_pipeline(pipeline_id)?
            .ok_or_else(|| DomainError::not_found("pipeline not found"))?;
        if !pipeline.stages.iter().any(|s| s.id == stage_id) {
            return Err(DomainError::not_found("stage not found"));
        }
        if let Some(destination) = destination_stage_id {
            if destination == stage_id || !pipeline.stages.iter().any(|s| s.id == destination) {
                return Err(DomainError::validation(
                    "the destination must be another stage of the pipeline",
                ));
            }
        }
        let holders: Vec<crate::databases::DbRecord> = self
            .scan::<crate::databases::DbRecord>(coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r| {
                r.object_id == setup.opportunities_object_id
                    && !r.deleted
                    && text_cell(r, setup.opportunity_pipeline_field) == pipeline_id.to_hex()
                    && text_cell(r, setup.opportunity_stage_field) == stage_id
            })
            .collect();
        if !holders.is_empty() && destination_stage_id.is_none() {
            return Err(DomainError::validation(
                "the stage holds opportunities; name a destination stage or leave it in place",
            ));
        }
        if let Some(destination) = destination_stage_id {
            for holder in holders {
                self.set_cell(
                    ctx,
                    holder.id,
                    setup.opportunity_stage_field,
                    Some(CellValue::Text(destination.to_string())),
                )?;
            }
        }
        let _guard = self.write_guard();
        pipeline.stages.retain(|s| s.id != stage_id);
        self.save_pipeline(&pipeline)?;
        Ok(pipeline)
    }

    /// Create an Opportunity in a pipeline stage. A negative value
    /// is rejected and no Opportunity is created.
    #[allow(clippy::too_many_arguments)]
    pub fn create_opportunity(
        &self,
        ctx: &ActorContext,
        name: &str,
        pipeline_id: crate::Id,
        stage_id: &str,
        value_micros: i64,
        currency_code: &str,
        company_id: Option<crate::Id>,
        contact_id: Option<crate::Id>,
    ) -> DomainResult<crate::databases::DbRecord> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        if value_micros < 0 {
            return Err(DomainError::validation(
                "an opportunity's value cannot be negative",
            ));
        }
        let pipeline = self
            .crm_pipeline(pipeline_id)?
            .ok_or_else(|| DomainError::not_found("pipeline not found"))?;
        if !pipeline.stages.iter().any(|s| s.id == stage_id) {
            return Err(DomainError::validation("the stage is not in the pipeline"));
        }
        let mut values = vec![
            (
                setup.opportunity_name_field,
                CellValue::Text(name.to_string()),
            ),
            (
                setup.opportunity_pipeline_field,
                CellValue::Text(pipeline_id.to_hex()),
            ),
            (
                setup.opportunity_stage_field,
                CellValue::Text(stage_id.to_string()),
            ),
            (
                setup.opportunity_value_field,
                CellValue::Currency {
                    micros: value_micros,
                    code: currency_code.to_string(),
                },
            ),
        ];
        let company_field = self
            .db_fields(setup.opportunities_object_id)?
            .into_iter()
            .find(|f| f.name == "company")
            .map(|f| f.id);
        let contact_field = self
            .db_fields(setup.opportunities_object_id)?
            .into_iter()
            .find(|f| f.name == "contact")
            .map(|f| f.id);
        if let (Some(field), Some(company_id)) = (company_field, company_id) {
            values.push((field, CellValue::Relation(vec![company_id])));
        }
        if let (Some(field), Some(contact_id)) = (contact_field, contact_id) {
            values.push((field, CellValue::Relation(vec![contact_id])));
        }
        let record = self.create_row(ctx, setup.opportunities_object_id, values)?;
        self.record_stage_history(ctx, record.id, None, stage_id)?;
        Ok(record)
    }

    fn record_stage_history(
        &self,
        ctx: &ActorContext,
        opportunity_id: crate::Id,
        from_stage: Option<String>,
        to_stage: &str,
    ) -> DomainResult<()> {
        let entry = StageHistoryEntry {
            id: self.new_id(),
            seq: self.next_seq("crm-history")?,
            workspace_id: ctx.workspace_id,
            opportunity_id,
            from_stage,
            to_stage: to_stage.to_string(),
            member_id: ctx.user_id,
            at: self.now(),
        };
        self.save(
            coll::CRM_PIPELINES,
            &format!("history:{}", entry.id.to_hex()),
            &entry,
        )
    }

    pub fn opportunity_stage_history(
        &self,
        ctx: &ActorContext,
        opportunity_id: crate::Id,
    ) -> DomainResult<Vec<StageHistoryEntry>> {
        let mut out: Vec<StageHistoryEntry> = self
            .scan::<StageHistoryEntry>(coll::CRM_PIPELINES, "history:")?
            .into_iter()
            .filter(|e| e.workspace_id == ctx.workspace_id && e.opportunity_id == opportunity_id)
            .collect();
        out.sort_by_key(|e| e.seq);
        Ok(out)
    }

    /// Move an Opportunity on the board: the Stage Property
    /// changes and the move is recorded with its member and time.
    /// Movement is unrestricted, including backwards from a final
    /// stage.
    pub fn move_opportunity(
        &self,
        ctx: &ActorContext,
        opportunity_id: crate::Id,
        stage_id: &str,
    ) -> DomainResult<crate::databases::DbRecord> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let record = self
            .db_record(opportunity_id)?
            .filter(|r| r.object_id == setup.opportunities_object_id)
            .ok_or_else(|| DomainError::not_found("opportunity not found"))?;
        let pipeline_hex = text_cell(&record, setup.opportunity_pipeline_field);
        let pipeline_id = crate::Id::parse(&pipeline_hex)
            .ok_or_else(|| DomainError::not_found("the opportunity's pipeline is gone"))?;
        let pipeline = self
            .crm_pipeline(pipeline_id)?
            .ok_or_else(|| DomainError::not_found("pipeline not found"))?;
        if !pipeline.stages.iter().any(|s| s.id == stage_id) {
            return Err(DomainError::validation("the stage is not in the pipeline"));
        }
        let from_stage = text_cell(&record, setup.opportunity_stage_field);
        let updated = self.set_cell(
            ctx,
            opportunity_id,
            setup.opportunity_stage_field,
            Some(CellValue::Text(stage_id.to_string())),
        )?;
        self.record_stage_history(
            ctx,
            opportunity_id,
            if from_stage.is_empty() {
                None
            } else {
                Some(from_stage)
            },
            stage_id,
        )?;
        Ok(updated)
    }

    /// The board: opportunities grouped by stage, in pipeline
    /// order. The list view reads the same grouping.
    pub fn pipeline_board(
        &self,
        ctx: &ActorContext,
        pipeline_id: crate::Id,
    ) -> DomainResult<Vec<(PipelineStage, Vec<crate::databases::DbRecord>)>> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let pipeline = self
            .crm_pipeline(pipeline_id)?
            .ok_or_else(|| DomainError::not_found("pipeline not found"))?;
        let records: Vec<crate::databases::DbRecord> = self
            .scan::<crate::databases::DbRecord>(coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r| {
                r.object_id == setup.opportunities_object_id
                    && !r.deleted
                    && text_cell(r, setup.opportunity_pipeline_field) == pipeline_id.to_hex()
            })
            .collect();
        let mut out = Vec::new();
        for stage in &pipeline.stages {
            let group = records
                .iter()
                .filter(|r| text_cell(r, setup.opportunity_stage_field) == stage.id)
                .cloned()
                .collect();
            out.push((stage.clone(), group));
        }
        Ok(out)
    }

    // ------------------------------------------------------ enrichment

    /// An enrichment value arrives with its source. It fills only
    /// an empty property; a disagreement with a member-entered (or
    /// previously filled) value goes to the review queue and
    /// overwrites nothing. Every filled value's source is
    /// recorded on the offer itself.
    pub fn propose_enrichment(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
        field_name: &str,
        value: CellValue,
        source: &str,
    ) -> DomainResult<EnrichmentOffer> {
        let record = self
            .db_record(record_id)?
            .ok_or_else(|| DomainError::not_found("record not found"))?;
        let field = self
            .db_fields(record.object_id)?
            .into_iter()
            .find(|f| f.name == field_name)
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        let existing = record.cells.get(&field.id.to_hex()).cloned();
        let empty = match &existing {
            None => true,
            Some(CellValue::Text(s)) => s.is_empty(),
            Some(CellValue::TextArray(v)) | Some(CellValue::Choices(v)) => v.is_empty(),
            Some(CellValue::Relation(v)) | Some(CellValue::Files(v)) => v.is_empty(),
            Some(_) => false,
        };
        let offer = EnrichmentOffer {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            record_id,
            field_id: field.id,
            field_name: field_name.to_string(),
            value: value.clone(),
            source: source.to_string(),
            status: if empty {
                "applied".to_string()
            } else {
                "pending".to_string()
            },
            created_at: self.now(),
        };
        self.save(coll::CRM_ENRICHMENT, &offer.id.to_hex(), &offer)?;
        if empty {
            self.set_cell(ctx, record_id, field.id, Some(value))?;
        }
        Ok(offer)
    }

    /// The review queue: enrichment offers that disagreed with an
    /// existing value and wait for a member's decision.
    pub fn enrichment_review_queue(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<Vec<EnrichmentOffer>> {
        Ok(self
            .scan::<EnrichmentOffer>(coll::CRM_ENRICHMENT, "")?
            .into_iter()
            .filter(|o| o.workspace_id == ctx.workspace_id && o.status == "pending")
            .collect())
    }

    /// Accept a queued offer: the member's decision applies the
    /// value (the only path by which enrichment overwrites).
    pub fn apply_enrichment_offer(
        &self,
        ctx: &ActorContext,
        offer_id: crate::Id,
    ) -> DomainResult<EnrichmentOffer> {
        let mut offer: EnrichmentOffer = self
            .load(coll::CRM_ENRICHMENT, &offer_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("enrichment offer not found"))?;
        if offer.status != "pending" {
            return Err(DomainError::conflict("the offer is not awaiting review"));
        }
        offer.status = "applied".to_string();
        self.save(coll::CRM_ENRICHMENT, &offer.id.to_hex(), &offer)?;
        let record_id = offer.record_id;
        let field_id = offer.field_id;
        let value = offer.value.clone();
        drop(offer);
        self.set_cell(ctx, record_id, field_id, Some(value))?;
        self.load(coll::CRM_ENRICHMENT, &offer_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("enrichment offer not found"))
    }
}

// ------------------------------------------------------------
// Phase D (ledger 259): the call-ended routine's domain steps —
// the gate evaluation and the outcome application the
// protocol vocabulary exposes to agent plans. Both are
// deterministic fact lookups over real records, in keeping
// with the simulated runner: no model judgement is claimed.

impl<S: Store + BlobStore> Domain<S> {
    /// The first Relation target of a cell, if any.
    fn relation_first(
        record: &crate::databases::DbRecord,
        field_id: crate::Id,
    ) -> Option<crate::Id> {
        match record.cells.get(&field_id.to_hex()) {
            Some(CellValue::Relation(targets)) => targets.first().copied(),
            _ => None,
        }
    }

    /// Match a call's participants against the workspace CRM:
    /// a participant whose name matches a company, or a
    /// contact, is a customer. Returns the matched company
    /// (through the contact's company where the match is a
    /// person; None where that contact has no company) and
    /// the basis sentence the witness layer records.
    fn match_call_customer(
        &self,
        ctx: &ActorContext,
        participants: &[crate::calls::CallParticipant],
    ) -> DomainResult<Option<(Option<crate::Id>, String)>> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let companies = self.list_companies(ctx)?;
        let contacts = self.list_contacts(ctx)?;
        for participant in participants {
            let name = participant.display_name.trim();
            if name.is_empty() {
                continue;
            }
            for company in &companies {
                let company_name = text_cell(company, setup.company_name_field);
                if !company_name.is_empty() && company_name.eq_ignore_ascii_case(name) {
                    return Ok(Some((
                        Some(company.id),
                        format!("participant {name} is the CRM company {company_name}"),
                    )));
                }
            }
            for contact in &contacts {
                let contact_name = text_cell(contact, setup.contact_name_field);
                if !contact_name.is_empty() && contact_name.eq_ignore_ascii_case(name) {
                    let company_id = Self::relation_first(contact, setup.contact_company_field);
                    return Ok(Some((
                        company_id,
                        format!("participant {name} is the CRM contact {contact_name}"),
                    )));
                }
            }
        }
        Ok(None)
    }

    /// The "only run if" gate for a call (Phase D, ledger
    /// 259): yes exactly when the call was with a customer.
    /// An unreadable or non-call object answers no, with the
    /// reason as the basis — the run log shows its working
    /// either way.
    pub fn evaluate_call_gate(
        &self,
        ctx: &ActorContext,
        call_id: crate::Id,
    ) -> DomainResult<(bool, String)> {
        let call: Option<crate::calls::Call> = self
            .scan(crate::calls::CALLS, "")?
            .into_iter()
            .find(|c: &crate::calls::Call| c.id == call_id);
        let Some(call) = call else {
            return Ok((
                false,
                "the triggering object is not a call; no gate rule covers it".to_string(),
            ));
        };
        let view = match self.get_call_record(ctx, call.record_item_id) {
            Ok(view) => view,
            Err(_) => {
                return Ok((
                    false,
                    "the call record is not readable by the routine owner".to_string(),
                ));
            }
        };
        match self.match_call_customer(ctx, &view.participants)? {
            Some((_, basis)) => Ok((true, basis)),
            None => Ok((
                false,
                "no participant matches a CRM company or contact".to_string(),
            )),
        }
    }

    /// The deal-moving step: find the company the call was
    /// with, take its opportunity, read the stage the call's
    /// summary names, and move the opportunity through
    /// move_opportunity (stage history records the mover).
    /// No stage named, or already there, is a reported
    /// no-op, never an error.
    pub fn apply_call_outcome(
        &self,
        ctx: &ActorContext,
        call_id: crate::Id,
    ) -> DomainResult<serde_json::Value> {
        let call: Option<crate::calls::Call> = self
            .scan(crate::calls::CALLS, "")?
            .into_iter()
            .find(|c: &crate::calls::Call| c.id == call_id);
        let call = call.ok_or_else(|| DomainError::not_found("call not found"))?;
        let view = self.call_record_for_scope(ctx, call.id)?;
        let (company_id, _basis) = match self.match_call_customer(ctx, &view.participants)? {
            Some((Some(company_id), basis)) => (company_id, basis),
            Some((None, _)) => {
                return Ok(serde_json::json!({
                    "moved": false,
                    "reason": "the matched contact has no company",
                }));
            }
            None => {
                return Ok(serde_json::json!({
                    "moved": false,
                    "reason": "no participant matches a CRM company",
                }));
            }
        };
        let setup = self.crm_setup(ctx.workspace_id)?;
        let companies = self.list_companies(ctx)?;
        let company_name = companies
            .iter()
            .find(|c| c.id == company_id)
            .map(|c| text_cell(c, setup.company_name_field))
            .unwrap_or_default();
        let company_field = self
            .db_fields(setup.opportunities_object_id)?
            .into_iter()
            .find(|f| f.name == "company")
            .map(|f| f.id)
            .ok_or_else(|| DomainError::not_found("opportunity company field not found"))?;
        let opportunity = self
            .scan::<crate::databases::DbRecord>(coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r| r.object_id == setup.opportunities_object_id && !r.deleted)
            .find(|r| Self::relation_first(r, company_field) == Some(company_id));
        let Some(opportunity) = opportunity else {
            return Ok(serde_json::json!({
                "moved": false,
                "company": company_name,
                "reason": "the company has no opportunity",
            }));
        };
        let pipeline_hex = text_cell(&opportunity, setup.opportunity_pipeline_field);
        let pipeline_id = crate::Id::parse(&pipeline_hex)
            .ok_or_else(|| DomainError::not_found("the opportunity's pipeline is gone"))?;
        let pipeline = self
            .crm_pipeline(pipeline_id)?
            .ok_or_else(|| DomainError::not_found("pipeline not found"))?;
        let summary_text = view
            .call
            .summary
            .as_ref()
            .map(|s| {
                s.edited_text
                    .clone()
                    .unwrap_or_else(|| s.generated_text.clone())
            })
            .unwrap_or_default();
        let transcript_text = view
            .transcript
            .as_ref()
            .map(|t| {
                t.segments
                    .iter()
                    .map(|s| s.text.clone())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let haystack = format!("{summary_text} {transcript_text}").to_lowercase();
        let stage = pipeline
            .stages
            .iter()
            .filter(|s| haystack.contains(&s.label.to_lowercase()))
            .max_by_key(|s| s.label.len());
        let Some(stage) = stage else {
            return Ok(serde_json::json!({
                "moved": false,
                "company": company_name,
                "reason": "the call outcome names no pipeline stage",
            }));
        };
        let from_id = text_cell(&opportunity, setup.opportunity_stage_field);
        let from_label = pipeline
            .stages
            .iter()
            .find(|s| s.id == from_id)
            .map(|s| s.label.clone())
            .unwrap_or_else(|| from_id.clone());
        if from_id == stage.id {
            return Ok(serde_json::json!({
                "moved": false,
                "company": company_name,
                "opportunity_id": opportunity.id.to_hex(),
                "reason": format!("already at {}", stage.label),
            }));
        }
        self.move_opportunity(ctx, opportunity.id, &stage.id)?;
        let evidence = summary_text
            .split(". ")
            .find(|sentence| {
                sentence
                    .to_lowercase()
                    .contains(&stage.label.to_lowercase())
            })
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("the call outcome names {}", stage.label));
        Ok(serde_json::json!({
            "moved": true,
            "company": company_name,
            "opportunity_id": opportunity.id.to_hex(),
            "from_stage": from_label,
            "to_stage": stage.label.clone(),
            "evidence": evidence,
        }))
    }
}

impl<S: Store + BlobStore> Domain<S> {
    /// The files linked to a CRM record (Phase D):
    /// live association rows whose target kind is
    /// "file", in link order. The association store is
    /// the link — the same rows the timeline derives
    /// from, so an attached file also appears in the
    /// record's activity.
    /// One CRM record rendered for an agent answer: its
    /// kind, its title, and every live field as text,
    /// with relations resolved to the linked records'
    /// titles. The @-mention question flow reads this
    /// together with the timeline and the discussion, so
    /// the answer is built from the record's full
    /// history rather than its current cells alone.
    pub fn crm_record_detail(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
    ) -> DomainResult<serde_json::Value> {
        let setup = self.ensure_crm(ctx)?;
        let record = self
            .db_record(record_id)?
            .ok_or_else(|| DomainError::not_found("record not found"))?;
        let kind = if record.object_id == setup.companies_object_id {
            "company"
        } else if record.object_id == setup.contacts_object_id {
            "contact"
        } else if record.object_id == setup.opportunities_object_id {
            "opportunity"
        } else {
            return Err(DomainError::not_found("not a CRM record"));
        };
        let object = self
            .db_object(record.object_id)?
            .ok_or_else(|| DomainError::not_found("record object not found"))?;
        if object.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("record not found"));
        }
        let title = record
            .cells
            .get(&object.label_field_id.to_hex())
            .map(|c| self.cell_display(c))
            .unwrap_or_default();
        let mut fields = Vec::new();
        for field in self.db_fields(record.object_id)? {
            if field.state == crate::databases::FieldState::Deleted || field.system {
                continue;
            }
            let Some(cell) = record.cells.get(&field.id.to_hex()) else {
                continue;
            };
            let value = self.cell_display(cell);
            if value.is_empty() {
                continue;
            }
            fields.push(serde_json::json!({
                "field": field.label,
                "value": value,
            }));
        }
        Ok(serde_json::json!({
            "record_id": record_id.to_hex(),
            "kind": kind,
            "title": title,
            "fields": fields,
        }))
    }

    /// A cell rendered as plain text for agent answers
    /// and record snapshots. Relations resolve to the
    /// linked CRM records' titles when they can be
    /// found, and to their identifiers when they cannot.
    fn cell_display(&self, cell: &crate::databases::CellValue) -> String {
        use crate::databases::CellValue;
        match cell {
            CellValue::Text(s)
            | CellValue::Choice(s)
            | CellValue::Url(s)
            | CellValue::Email(s)
            | CellValue::Phone(s)
            | CellValue::Date(s) => s.clone(),
            CellValue::Number(n) => n.to_string(),
            CellValue::Bool(b) => b.to_string(),
            CellValue::DateTime(ms) => ms.to_string(),
            CellValue::Choices(v) | CellValue::TextArray(v) => v.join(", "),
            CellValue::Currency { micros, code } => {
                format!("{:.2} {}", *micros as f64 / 1_000_000.0, code)
            }
            CellValue::Rating(r) => r.to_string(),
            CellValue::Json(v) => v.to_string(),
            CellValue::Files(ids) => format!("{} file(s)", ids.len()),
            CellValue::Relation(ids) => ids
                .iter()
                .map(|id| self.record_title(*id).unwrap_or_else(|| id.to_hex()))
                .collect::<Vec<_>>()
                .join(", "),
        }
    }

    /// The title of any CRM record: its object's label
    /// field rendered as text.
    fn record_title(&self, record_id: crate::Id) -> Option<String> {
        let record = self.db_record(record_id).ok()??;
        let object = self.db_object(record.object_id).ok()??;
        let cell = record.cells.get(&object.label_field_id.to_hex())?;
        let text = self.cell_display(cell);
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    pub fn record_files(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
    ) -> DomainResult<Vec<crate::Id>> {
        let setup = self.crm_setup(ctx.workspace_id)?;
        let mut out = Vec::new();
        for row in self.association_rows(&setup)? {
            if Self::association_record_of(&row, &setup) != Some(record_id)
                || Self::association_suppressed(&row, &setup)
            {
                continue;
            }
            let kind = text_cell(&row, setup.association_target_kind_field);
            if kind != "file" {
                continue;
            }
            if let Some(id) = crate::Id::parse(&Self::association_target(&row, &setup)) {
                out.push(id);
            }
        }
        Ok(out)
    }

    /// Link a workspace file to a CRM record (Phase D).
    /// The file must exist in this workspace; the link
    /// itself is crm_associate, so it is idempotent and
    /// a suppressed link is never silently re-created.
    pub fn link_record_file(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
        file_id: crate::Id,
    ) -> DomainResult<Vec<crate::Id>> {
        let _ = self.crm_setup(ctx.workspace_id)?;
        let record = self
            .db_record(record_id)?
            .ok_or_else(|| DomainError::not_found("record not found"))?;
        let object = self
            .db_object(record.object_id)?
            .ok_or_else(|| DomainError::not_found("record not found"))?;
        if object.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("record not found"));
        }
        let file = self
            .file_by_id(file_id)?
            .ok_or_else(|| DomainError::not_found("file not found"))?;
        if file.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("file not found"));
        }
        self.crm_associate(ctx, record_id, file_id, "file", "manual")?;
        self.record_files(ctx, record_id)
    }
}

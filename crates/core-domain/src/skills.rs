//! WP23 — Skills: reusable agent instruction sets (S22).
//!
//! A Skill is know-how: a named, versioned markdown instruction
//! set with a required Use-When Description (capped at exactly
//! 300 characters, per the observation amendment), an owner, and
//! a scope (Personal or Workspace — the two scopes document
//! sharing expresses, per the same amendment). Skills are
//! discovered progressively: a session's catalogue carries names
//! and Descriptions only, and a Body loads on relevance, with
//! the load recorded against the Version loaded. A session
//! always loads the CURRENT Version at load time (the amendment
//! supersedes version pinning); a Task pin pins the Skill, not
//! a Version.
//!
//! The security centre is S22 rule 2: a Skill is never a tool
//! and never a credential. Loading one changes no scope, removes
//! no gate, and grants no access — it returns text. What a
//! session may do with the procedure is decided by the session's
//! own grant and gates, exactly as if the Skill had never been
//! loaded.

use crate::agents::{AgentSession, TranscriptEntry};
use crate::{ActorContext, Domain, DomainError, DomainResult, Id, Role};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};

/// The Use-When Description cap: exactly 300 characters
/// (observed exactly: 300 accepted, 301 refused).
pub const DESCRIPTION_CAP: usize = 300;
/// Skill name bounds: 1 to 100 characters (S22 Section 3).
pub const NAME_CAP: usize = 100;

/// The three built-in Skills (the catalogue is exactly three and
/// they are not editable, per the amendment). Their names and
/// bodies are this build's inventions, recorded in the ledger;
/// their subjects are the pass's own examples (Section 1.1).
pub const BUILT_IN_SKILLS: &[(&str, &str, &str)] = &[
    (
        "code-review",
        "Use when a session is asked to review a code change: gives the review procedure, its checks, and the shape of its findings.",
        "# Code Review\n\n1. Read the change and the Items it touches.\n2. Check each hunk against the project's stated conventions.\n3. Note findings in order of severity, each with the file and the reason.\n4. Finish with a summary: what was checked, what was found, what remains unchecked.",
    ),
    (
        "follow-up-draft",
        "Use when a session is asked to draft a follow-up to a person or a thread: gives the drafting procedure and its tone checks.",
        "# Follow-Up Draft\n\n1. Read the thread being followed up and name the open question in one line.\n2. Draft a short reply that restates the open question, adds any new fact, and asks for the next step.\n3. Check the draft: no new commitments, no facts not in the thread, one clear ask.\n4. Leave the draft for the Member's approval; never send it.",
    ),
    (
        "support-triage",
        "Use when a session is asked to triage a support thread: gives the classification procedure and the routing checks.",
        "# Support Triage\n\n1. Read the whole thread before classifying anything.\n2. Classify: question, defect report, or request — and say which evidence decided it.\n3. Identify the owning area from the thread's Items and Links.\n4. Propose the handler and the next action; do not assign silently.",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillScope {
    Personal,
    Workspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillState {
    Active,
    Archived,
    Deleted,
}

/// A reference to a Supporting File. The name is captured at
/// attach time so a deleted File leaves a readable, marked
/// reference rather than a hole (S22 Section 8).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportingFileRef {
    pub file_id: Id,
    pub name: String,
}

/// One revision of a Skill. Versions are immutable once created
/// and retained for the Skill's life.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillVersionRec {
    pub version: u32,
    pub description: String,
    pub body: String,
    pub supporting_files: Vec<SupportingFileRef>,
    pub edited_by: Id,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub id: Id,
    pub workspace_id: Id,
    pub name: String,
    pub description: String,
    pub body: String,
    pub supporting_files: Vec<SupportingFileRef>,
    pub tags: Vec<String>,
    pub owner_id: Id,
    pub scope: SkillScope,
    pub state: SkillState,
    pub current_version: u32,
    pub versions: Vec<SkillVersionRec>,
    /// Provenance: true when the Skill arrived by import. Its
    /// first use in a session is reported as imported (S22
    /// Section 9).
    pub imported: bool,
    pub built_in: bool,
    /// Set when the Skill's owner left the Workspace and the
    /// departure cascade archived it (WP32, closing entry 161):
    /// the flag an administrator reviews.
    #[serde(default)]
    pub owner_departed: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// An Attachment: the binding of a Skill to one consumer
/// (persona, project, task, routine, or session). Attachments
/// are configuration, not copies.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillAttachment {
    pub id: Id,
    pub workspace_id: Id,
    pub skill_id: Id,
    pub consumer_kind: String,
    pub consumer_id: Id,
    pub attached_by: Id,
    pub created_at: i64,
    pub active: bool,
}

/// A recorded session load: which Skill, which Version, which
/// session. Load records survive the Skill's deletion (the
/// session's record must remain interpretable, S22 Section 5.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillLoad {
    pub id: Id,
    pub workspace_id: Id,
    pub skill_id: Id,
    pub skill_name: String,
    pub version: u32,
    pub session_id: Option<Id>,
    pub loaded_by: Id,
    pub at: i64,
}

/// One entry of a session's skill catalogue: name and
/// Description only (progressive disclosure), with the
/// specificity level at which the Skill reaches the session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogueSkill {
    pub skill_id: Id,
    pub name: String,
    pub description: String,
    /// "task pin" | "project baseline" | "routine" | "session pin"
    /// | "persona default" | "workspace".
    pub level: String,
    pub rank: u8,
    pub version: u32,
    pub imported: bool,
}

/// A loaded Skill Body, with its Supporting Files marked
/// available or unavailable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedSkill {
    pub skill_id: Id,
    pub name: String,
    pub version: u32,
    pub body: String,
    pub supporting_files: Vec<LoadedSupportingFile>,
    pub level: String,
    pub imported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedSupportingFile {
    pub file_id: Id,
    pub name: String,
    pub available: bool,
}

const CONSUMER_KINDS: &[&str] = &["persona", "project", "task", "routine", "session"];

fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// The credential-shape heuristic behind the save-time warning
/// (S22 Section 3: a warning, not a refusal — the text may
/// legitimately quote a token name). Declared patterns only;
/// deterministic.
fn secret_warning(body: &str) -> Option<String> {
    let lower = body.to_lowercase();
    for pattern in [
        "-----begin ",
        "private key",
        "password:",
        "passwd:",
        "api_key",
        "api-key",
        "apikey",
        "secret:",
        "bearer ",
    ] {
        if lower.contains(pattern) {
            return Some(format!(
                "the body appears to contain a credential ({pattern}); a Skill must never be used as a credential store"
            ));
        }
    }
    None
}

impl<S: Store + BlobStore> Domain<S> {
    // ------------------------------------------------ built-ins

    /// Seed the workspace's three built-in Skills if absent.
    /// Called from the library and catalogue paths; idempotent.
    /// Assumes the caller holds the write guard where it mutates.
    fn ensure_built_ins(&self, workspace_id: Id) -> DomainResult<()> {
        let all: Vec<Skill> = self.scan(crate::coll::SKILLS, "")?;
        let present: Vec<&str> = all
            .iter()
            .filter(|s| s.workspace_id == workspace_id && s.built_in)
            .map(|s| s.name.as_str())
            .collect();
        let missing: Vec<_> = BUILT_IN_SKILLS
            .iter()
            .filter(|(name, _, _)| !present.contains(name))
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        let workspace = self
            .workspace_by_id(workspace_id)?
            .ok_or_else(|| DomainError::not_found("workspace not found"))?;
        for (name, description, body) in missing {
            let now = self.now();
            let skill = Skill {
                id: self.new_id(),
                workspace_id,
                name: name.to_string(),
                description: description.to_string(),
                body: body.to_string(),
                supporting_files: Vec::new(),
                tags: vec!["built-in".to_string()],
                owner_id: workspace.created_by,
                scope: SkillScope::Workspace,
                state: SkillState::Active,
                current_version: 1,
                versions: vec![SkillVersionRec {
                    version: 1,
                    description: description.to_string(),
                    body: body.to_string(),
                    supporting_files: Vec::new(),
                    edited_by: workspace.created_by,
                    created_at: now,
                }],
                imported: false,
                built_in: true,
                owner_departed: false,
                created_at: now,
                updated_at: now,
            };
            self.save(crate::coll::SKILLS, &skill.id.to_hex(), &skill)?;
        }
        Ok(())
    }

    // ------------------------------------------------ visibility

    fn skill_visible_to(&self, skill: &Skill, ctx: &ActorContext) -> bool {
        skill.workspace_id == ctx.workspace_id
            && skill.state != SkillState::Deleted
            && (skill.scope == SkillScope::Workspace || skill.owner_id == ctx.user_id)
    }

    fn require_skill(&self, ctx: &ActorContext, skill_id: Id) -> DomainResult<Skill> {
        let skill = self
            .load::<Skill>(crate::coll::SKILLS, &skill_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("skill not found"))?;
        if !self.skill_visible_to(&skill, ctx) {
            // Non-disclosure: an invisible Skill is
            // indistinguishable from a nonexistent one.
            return Err(DomainError::not_found("skill not found"));
        }
        Ok(skill)
    }

    fn require_editable(&self, ctx: &ActorContext, skill_id: Id) -> DomainResult<Skill> {
        let skill = self.require_skill(ctx, skill_id)?;
        if skill.built_in {
            return Err(DomainError::unauthorised(
                "built-in skills are not editable; copy one to make it your own",
            ));
        }
        let may_edit = skill.owner_id == ctx.user_id
            || (skill.scope == SkillScope::Workspace && ctx.role >= Role::Admin);
        if !may_edit {
            return Err(DomainError::unauthorised(
                "editing this skill takes its owner or an administrator",
            ));
        }
        Ok(skill)
    }

    fn check_name_unique(
        &self,
        workspace_id: Id,
        scope: SkillScope,
        owner_id: Id,
        name: &str,
        exclude: Option<Id>,
    ) -> DomainResult<()> {
        let all: Vec<Skill> = self.scan(crate::coll::SKILLS, "")?;
        let key = name_key(name);
        for other in all {
            if other.workspace_id != workspace_id || other.state == SkillState::Deleted {
                continue;
            }
            if Some(other.id) == exclude {
                continue;
            }
            let same_scope = match scope {
                SkillScope::Workspace => other.scope == SkillScope::Workspace,
                SkillScope::Personal => {
                    other.scope == SkillScope::Personal && other.owner_id == owner_id
                }
            };
            if same_scope && name_key(&other.name) == key {
                return Err(DomainError::conflict(format!(
                    "a skill named '{}' already exists in this scope",
                    other.name
                )));
            }
        }
        Ok(())
    }

    fn validate_skill_fields(
        &self,
        name: &str,
        description: &str,
        body: &str,
    ) -> DomainResult<(String, String, String)> {
        let name = name.trim().to_string();
        if name.is_empty() || name.chars().count() > NAME_CAP {
            return Err(DomainError::validation(format!(
                "a skill name is 1 to {NAME_CAP} characters"
            )));
        }
        let description = description.trim().to_string();
        if description.is_empty() {
            return Err(DomainError::validation(
                "a skill needs a Use-When Description: without one it is not discoverable",
            ));
        }
        if description.chars().count() > DESCRIPTION_CAP {
            return Err(DomainError::validation(format!(
                "keep the description to {DESCRIPTION_CAP} characters or fewer"
            )));
        }
        if body.trim().is_empty() {
            return Err(DomainError::validation("a skill needs an instruction body"));
        }
        Ok((name, description, body.to_string()))
    }

    fn resolve_supporting(
        &self,
        ctx: &ActorContext,
        file_ids: &[Id],
    ) -> DomainResult<Vec<SupportingFileRef>> {
        let mut refs = Vec::new();
        for file_id in file_ids {
            let file: Option<crate::FileRecord> =
                self.load(crate::coll::FILES, &file_id.to_hex())?;
            let file = file
                .filter(|f| {
                    f.state != crate::FileState::Deleted && f.state != crate::FileState::Purged
                })
                .ok_or_else(|| {
                    DomainError::validation("a supporting file does not exist or was deleted")
                })?;
            let item = self
                .item_by_id(*file_id)?
                .ok_or_else(|| DomainError::validation("a supporting file does not exist"))?;
            if self.access_level_for(ctx.user_id, &item)?.is_none() {
                return Err(DomainError::validation(
                    "a supporting file must be one the author can open",
                ));
            }
            refs.push(SupportingFileRef {
                file_id: *file_id,
                name: file.name,
            });
        }
        Ok(refs)
    }

    // ------------------------------------------------------ CRUD

    /// Create a Skill as Version 1. Returns the Skill and the
    /// save-time credential warning, where the Body trips it.
    #[allow(clippy::too_many_arguments)]
    pub fn create_skill(
        &self,
        ctx: &ActorContext,
        name: &str,
        description: &str,
        body: &str,
        supporting_file_ids: &[Id],
        tags: &[String],
        scope: SkillScope,
    ) -> DomainResult<(Skill, Option<String>)> {
        let _guard = self.write_guard();
        self.ensure_built_ins(ctx.workspace_id)?;
        let (name, description, body) = self.validate_skill_fields(name, description, body)?;
        self.check_name_unique(ctx.workspace_id, scope, ctx.user_id, &name, None)?;
        let supporting = self.resolve_supporting(ctx, supporting_file_ids)?;
        let warning = secret_warning(&body);
        let now = self.now();
        let skill = Skill {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            name,
            description: description.clone(),
            body: body.clone(),
            supporting_files: supporting.clone(),
            tags: tags.to_vec(),
            owner_id: ctx.user_id,
            scope,
            state: SkillState::Active,
            current_version: 1,
            versions: vec![SkillVersionRec {
                version: 1,
                description,
                body,
                supporting_files: supporting,
                edited_by: ctx.user_id,
                created_at: now,
            }],
            imported: false,
            built_in: false,
            owner_departed: false,
            created_at: now,
            updated_at: now,
        };
        self.save(crate::coll::SKILLS, &skill.id.to_hex(), &skill)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "skill.created",
            "Skill",
            &skill.id.to_hex(),
            "ok",
            None,
            Some(skill.name.clone()),
        )?;
        self.emit(
            ctx.workspace_id,
            "skill.created",
            Some(ctx.user_id),
            serde_json::json!({ "skill_id": skill.id.to_hex() }),
        )?;
        Ok((skill, warning))
    }

    /// Edit a Skill: creates a new Version. Where the caller
    /// names the Version they edited from and it is no longer
    /// current, the edit is refused with the current Version
    /// shown (the pass's chosen conflict behaviour, Section 6).
    #[allow(clippy::too_many_arguments)]
    pub fn edit_skill(
        &self,
        ctx: &ActorContext,
        skill_id: Id,
        expected_version: Option<u32>,
        description: Option<&str>,
        body: Option<&str>,
        supporting_file_ids: Option<&[Id]>,
        tags: Option<&[String]>,
    ) -> DomainResult<(Skill, Option<String>)> {
        let _guard = self.write_guard();
        let mut skill = self.require_editable(ctx, skill_id)?;
        if let Some(expected) = expected_version {
            if expected != skill.current_version {
                return Err(DomainError::conflict(format!(
                    "the skill has changed: the current version is {} and this edit was based on {}",
                    skill.current_version, expected
                )));
            }
        }
        let new_description = description
            .map(|d| d.trim().to_string())
            .unwrap_or_else(|| skill.description.clone());
        let new_body = body
            .map(|b| b.to_string())
            .unwrap_or_else(|| skill.body.clone());
        let (_, new_description, new_body) =
            self.validate_skill_fields(&skill.name, &new_description, &new_body)?;
        let new_supporting = match supporting_file_ids {
            Some(ids) => self.resolve_supporting(ctx, ids)?,
            None => skill.supporting_files.clone(),
        };
        let warning = secret_warning(&new_body);
        let now = self.now();
        skill.description = new_description.clone();
        skill.body = new_body.clone();
        skill.supporting_files = new_supporting.clone();
        if let Some(tags) = tags {
            skill.tags = tags.to_vec();
        }
        skill.current_version += 1;
        skill.updated_at = now;
        let version = skill.current_version;
        skill.versions.push(SkillVersionRec {
            version,
            description: new_description,
            body: new_body,
            supporting_files: new_supporting,
            edited_by: ctx.user_id,
            created_at: now,
        });
        self.save(crate::coll::SKILLS, &skill.id.to_hex(), &skill)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "skill.edited",
            "Skill",
            &skill.id.to_hex(),
            "ok",
            None,
            Some(format!("version {version}")),
        )?;
        self.emit(
            ctx.workspace_id,
            "skill.edited",
            Some(ctx.user_id),
            serde_json::json!({
                "skill_id": skill.id.to_hex(),
                "version": version,
            }),
        )?;
        Ok((skill, warning))
    }

    /// The administrator's review list for the departure
    /// cascade: Skills archived because their owner left, still
    /// flagged for review. Administrators and the Owner only.
    pub fn departed_owner_skills(&self, ctx: &ActorContext) -> DomainResult<Vec<Skill>> {
        if !matches!(ctx.role, crate::Role::Admin | crate::Role::Owner) {
            return Err(DomainError::unauthorised(
                "the departure review list is an administrator surface",
            ));
        }
        let all: Vec<Skill> = self.scan(crate::coll::SKILLS, "")?;
        Ok(all
            .into_iter()
            .filter(|s| s.workspace_id == ctx.workspace_id && s.owner_departed)
            .collect())
    }

    pub fn archive_skill(&self, ctx: &ActorContext, skill_id: Id) -> DomainResult<Skill> {
        let _guard = self.write_guard();
        let mut skill = self.require_editable(ctx, skill_id)?;
        skill.state = SkillState::Archived;
        skill.updated_at = self.now();
        self.save(crate::coll::SKILLS, &skill.id.to_hex(), &skill)?;
        Ok(skill)
    }

    /// Delete a Skill: ends its availability; sessions that used
    /// it and the loads they recorded are untouched (rule 7).
    pub fn delete_skill(&self, ctx: &ActorContext, skill_id: Id) -> DomainResult<Skill> {
        let _guard = self.write_guard();
        let mut skill = self.require_editable(ctx, skill_id)?;
        skill.state = SkillState::Deleted;
        skill.updated_at = self.now();
        self.save(crate::coll::SKILLS, &skill.id.to_hex(), &skill)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "skill.deleted",
            "Skill",
            &skill.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        self.emit(
            ctx.workspace_id,
            "skill.deleted",
            Some(ctx.user_id),
            serde_json::json!({ "skill_id": skill.id.to_hex() }),
        )?;
        Ok(skill)
    }

    /// Copy a Skill: the copy is the copying Member's own Skill
    /// (the pattern for read-only curated content, and the only
    /// way to change a built-in).
    pub fn copy_skill(
        &self,
        ctx: &ActorContext,
        skill_id: Id,
        scope: SkillScope,
    ) -> DomainResult<Skill> {
        let _guard = self.write_guard();
        let source = self.require_skill(ctx, skill_id)?;
        let mut name = source.name.clone();
        // Find a free name in the target scope.
        for suffix in [" (copy)", " (copy 2)", " (copy 3)", " (copy 4)"] {
            if self
                .check_name_unique(ctx.workspace_id, scope, ctx.user_id, &name, None)
                .is_ok()
            {
                break;
            }
            name = format!("{}{}", source.name, suffix);
        }
        self.check_name_unique(ctx.workspace_id, scope, ctx.user_id, &name, None)?;
        let now = self.now();
        let skill = Skill {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            name,
            description: source.description.clone(),
            body: source.body.clone(),
            supporting_files: source.supporting_files.clone(),
            tags: source.tags.clone(),
            owner_id: ctx.user_id,
            scope,
            state: SkillState::Active,
            current_version: 1,
            versions: vec![SkillVersionRec {
                version: 1,
                description: source.description.clone(),
                body: source.body.clone(),
                supporting_files: source.supporting_files.clone(),
                edited_by: ctx.user_id,
                created_at: now,
            }],
            imported: source.imported,
            built_in: false,
            owner_departed: false,
            created_at: now,
            updated_at: now,
        };
        self.save(crate::coll::SKILLS, &skill.id.to_hex(), &skill)?;
        Ok(skill)
    }

    pub fn skill(&self, ctx: &ActorContext, skill_id: Id) -> DomainResult<Skill> {
        self.require_skill(ctx, skill_id)
    }

    /// The Library as this Member sees it: their Personal Skills
    /// and the Workspace's Skills, built-ins included. Another
    /// Member's Personal Skills are absent, not redacted.
    pub fn list_skills(&self, ctx: &ActorContext) -> DomainResult<Vec<Skill>> {
        let _guard = self.write_guard();
        self.ensure_built_ins(ctx.workspace_id)?;
        let all: Vec<Skill> = self.scan(crate::coll::SKILLS, "")?;
        let mut out: Vec<_> = all
            .into_iter()
            .filter(|s| self.skill_visible_to(s, ctx))
            .collect();
        out.sort_by_key(|a| a.name.to_lowercase());
        Ok(out)
    }

    /// Search the Library by name, Description, and tag — the
    /// discovery path. Visibility is the library's own: nothing
    /// invisible leaves a trace in the results.
    pub fn search_skills(&self, ctx: &ActorContext, text: &str) -> DomainResult<Vec<Skill>> {
        let terms: Vec<String> = text
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(|t| t.to_string())
            .collect();
        let library = self.list_skills(ctx)?;
        if terms.is_empty() {
            return Ok(library);
        }
        Ok(library
            .into_iter()
            .filter(|s| {
                let hay = format!(
                    "{} {} {}",
                    s.name.to_lowercase(),
                    s.description.to_lowercase(),
                    s.tags.join(" ").to_lowercase()
                );
                terms.iter().all(|t| hay.contains(t.as_str()))
            })
            .collect())
    }

    pub fn skill_versions(
        &self,
        ctx: &ActorContext,
        skill_id: Id,
    ) -> DomainResult<Vec<SkillVersionRec>> {
        let skill = self.require_skill(ctx, skill_id)?;
        Ok(skill.versions.clone())
    }

    // -------------------------------------------------- interchange

    /// Export a Skill in the open interchange form: a markdown
    /// file whose frontmatter carries the name, the Description,
    /// and the Supporting File references, and whose body is the
    /// Instruction Body.
    pub fn export_skill(&self, ctx: &ActorContext, skill_id: Id) -> DomainResult<String> {
        let skill = self.require_skill(ctx, skill_id)?;
        let files: Vec<String> = skill
            .supporting_files
            .iter()
            .map(|f| f.file_id.to_hex())
            .collect();
        Ok(format!(
            "---\nname: {}\ndescription: {}\nsupporting_files: {}\n---\n{}",
            skill.name,
            skill.description,
            files.join(","),
            skill.body
        ))
    }

    /// Import a Skill from its interchange form. The imported
    /// Skill is the importer's own, marked imported for
    /// provenance.
    pub fn import_skill(
        &self,
        ctx: &ActorContext,
        markdown: &str,
        scope: SkillScope,
    ) -> DomainResult<(Skill, Option<String>)> {
        let (name, description, file_refs, body) = parse_interchange(markdown)?;
        let _guard = self.write_guard();
        self.ensure_built_ins(ctx.workspace_id)?;
        let (name, description, body) = self.validate_skill_fields(&name, &description, &body)?;
        self.check_name_unique(ctx.workspace_id, scope, ctx.user_id, &name, None)?;
        // Supporting Files resolve where they can in this
        // Workspace; an unresolvable reference is retained by
        // name and marked unavailable at load, never dropped
        // silently.
        let mut supporting = Vec::new();
        for file_id in file_refs {
            let name =
                match self.load::<crate::FileRecord>(crate::coll::FILES, &file_id.to_hex())? {
                    Some(f) => f.name,
                    None => "(unresolved reference)".to_string(),
                };
            supporting.push(SupportingFileRef { file_id, name });
        }
        let warning = secret_warning(&body);
        let now = self.now();
        let skill = Skill {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            name,
            description: description.clone(),
            body: body.clone(),
            supporting_files: supporting.clone(),
            tags: Vec::new(),
            owner_id: ctx.user_id,
            scope,
            state: SkillState::Active,
            current_version: 1,
            versions: vec![SkillVersionRec {
                version: 1,
                description,
                body,
                supporting_files: supporting,
                edited_by: ctx.user_id,
                created_at: now,
            }],
            imported: true,
            built_in: false,
            owner_departed: false,
            created_at: now,
            updated_at: now,
        };
        self.save(crate::coll::SKILLS, &skill.id.to_hex(), &skill)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "skill.imported",
            "Skill",
            &skill.id.to_hex(),
            "ok",
            None,
            Some(skill.name.clone()),
        )?;
        Ok((skill, warning))
    }

    // ------------------------------------------------ attachments

    pub fn attach_skill(
        &self,
        ctx: &ActorContext,
        skill_id: Id,
        consumer_kind: &str,
        consumer_id: Id,
    ) -> DomainResult<SkillAttachment> {
        let _guard = self.write_guard();
        if !CONSUMER_KINDS.contains(&consumer_kind) {
            return Err(DomainError::validation(format!(
                "unknown attachment consumer: {consumer_kind}"
            )));
        }
        // The Skill must be visible to the attacher; attaching
        // another Member's Personal Skill is refused as not
        // found (rule 4).
        let skill = self.require_skill(ctx, skill_id)?;
        if skill.state != SkillState::Active {
            return Err(DomainError::conflict(
                "only an active skill can be attached",
            ));
        }
        self.require_consumer(ctx, consumer_kind, consumer_id)?;
        // One active attachment per (skill, consumer).
        let existing: Vec<SkillAttachment> = self.scan(crate::coll::SKILL_ATTACHMENTS, "")?;
        if let Some(found) = existing.iter().find(|a| {
            a.skill_id == skill_id
                && a.consumer_kind == consumer_kind
                && a.consumer_id == consumer_id
                && a.active
        }) {
            return Ok(found.clone());
        }
        let attachment = SkillAttachment {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            skill_id,
            consumer_kind: consumer_kind.to_string(),
            consumer_id,
            attached_by: ctx.user_id,
            created_at: self.now(),
            active: true,
        };
        self.save(
            crate::coll::SKILL_ATTACHMENTS,
            &attachment.id.to_hex(),
            &attachment,
        )?;
        Ok(attachment)
    }

    fn require_consumer(
        &self,
        ctx: &ActorContext,
        consumer_kind: &str,
        consumer_id: Id,
    ) -> DomainResult<()> {
        let exists = match consumer_kind {
            "persona" => self
                .persona(consumer_id)?
                .filter(|p| p.workspace_id == ctx.workspace_id)
                .is_some(),
            "project" => {
                let project: Option<crate::tasks::Project> =
                    self.load(crate::coll::PROJECTS, &consumer_id.to_hex())?;
                project
                    .filter(|p| p.workspace_id == ctx.workspace_id && !p.deleted)
                    .is_some()
            }
            "task" => {
                let task: Option<crate::tasks::Task> =
                    self.load(crate::coll::TASKS, &consumer_id.to_hex())?;
                match task.filter(|t| t.workspace_id == ctx.workspace_id && t.deleted_at.is_none())
                {
                    Some(task) => self.can_view_task(ctx, &task)?,
                    None => false,
                }
            }
            "routine" => self
                .routine(consumer_id)?
                .filter(|r| r.workspace_id == ctx.workspace_id)
                .is_some(),
            "session" => self
                .agent_session(consumer_id)?
                .filter(|s| s.workspace_id == ctx.workspace_id)
                .is_some(),
            _ => false,
        };
        if exists {
            Ok(())
        } else {
            Err(DomainError::not_found("attachment consumer not found"))
        }
    }

    pub fn detach_skill(
        &self,
        ctx: &ActorContext,
        attachment_id: Id,
    ) -> DomainResult<SkillAttachment> {
        let _guard = self.write_guard();
        let mut attachment: SkillAttachment = self
            .load(crate::coll::SKILL_ATTACHMENTS, &attachment_id.to_hex())?
            .filter(|a: &SkillAttachment| a.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("attachment not found"))?;
        attachment.active = false;
        self.save(
            crate::coll::SKILL_ATTACHMENTS,
            &attachment.id.to_hex(),
            &attachment,
        )?;
        Ok(attachment)
    }

    pub fn list_attachments(
        &self,
        ctx: &ActorContext,
        consumer_kind: &str,
        consumer_id: Id,
    ) -> DomainResult<Vec<SkillAttachment>> {
        let all: Vec<SkillAttachment> = self.scan(crate::coll::SKILL_ATTACHMENTS, "")?;
        Ok(all
            .into_iter()
            .filter(|a| {
                a.workspace_id == ctx.workspace_id
                    && a.consumer_kind == consumer_kind
                    && a.consumer_id == consumer_id
                    && a.active
            })
            .collect())
    }

    // -------------------------------------------------- sessions

    fn level_for(consumer_kind: &str) -> (&'static str, u8) {
        match consumer_kind {
            "task" => ("task pin", 3),
            "session" => ("session pin", 3),
            "routine" => ("routine", 3),
            "project" => ("project baseline", 2),
            "persona" => ("persona default", 1),
            _ => ("workspace", 0),
        }
    }

    /// The session's skill catalogue, fixed at session start
    /// (Section 5.3): names and Descriptions only, each with the
    /// most specific level at which it reaches the session.
    /// Session pins are the one exception — an explicit Member
    /// pin joins a running session (Section 4.1 step 3).
    pub fn session_skill_catalogue(&self, session_id: Id) -> DomainResult<Vec<CatalogueSkill>> {
        let _guard = self.write_guard();
        let session = self
            .agent_session(session_id)?
            .ok_or_else(|| DomainError::not_found("session not found"))?;
        self.ensure_built_ins(session.workspace_id)?;
        let skills: Vec<Skill> = self.scan(crate::coll::SKILLS, "")?;
        let mut by_id: std::collections::BTreeMap<Id, CatalogueSkill> =
            std::collections::BTreeMap::new();
        let mut offer = |skill: &Skill, level: &'static str, rank: u8| {
            let entry = CatalogueSkill {
                skill_id: skill.id,
                name: skill.name.clone(),
                description: skill.description.clone(),
                level: level.to_string(),
                rank,
                version: skill.current_version,
                imported: skill.imported,
            };
            match by_id.get(&skill.id) {
                Some(existing) if existing.rank >= rank => {}
                _ => {
                    by_id.insert(skill.id, entry);
                }
            }
        };
        // Availability (agent-chosen): Workspace Skills and the
        // invoking Member's Personal Skills, as they stood at
        // session start.
        for skill in &skills {
            if skill.workspace_id != session.workspace_id
                || skill.state != SkillState::Active
                || skill.created_at > session.created_at
            {
                continue;
            }
            if skill.scope == SkillScope::Workspace || skill.owner_id == session.invoker_id {
                offer(skill, "workspace", 0);
            }
        }
        // Attachments.
        let project_id = match session.task_id {
            Some(task_id) => {
                let task: Option<crate::tasks::Task> =
                    self.load(crate::coll::TASKS, &task_id.to_hex())?;
                task.and_then(|t| t.project_id)
            }
            None => None,
        };
        let attachments: Vec<SkillAttachment> = self.scan(crate::coll::SKILL_ATTACHMENTS, "")?;
        for attachment in &attachments {
            if !attachment.active || attachment.workspace_id != session.workspace_id {
                continue;
            }
            let matches = match attachment.consumer_kind.as_str() {
                "persona" => session.persona_id == Some(attachment.consumer_id),
                "project" => project_id == Some(attachment.consumer_id),
                "task" => session.task_id == Some(attachment.consumer_id),
                "routine" => session.routine_id == Some(attachment.consumer_id),
                "session" => session.id == attachment.consumer_id,
                _ => false,
            };
            if !matches {
                continue;
            }
            // Fixed at start — except session pins, which are
            // the explicit mid-session act.
            if attachment.consumer_kind != "session" && attachment.created_at > session.created_at {
                continue;
            }
            let Some(skill) = skills.iter().find(|s| s.id == attachment.skill_id) else {
                continue;
            };
            if skill.state != SkillState::Active {
                continue;
            }
            if skill.scope != SkillScope::Workspace && skill.owner_id != session.invoker_id {
                continue;
            }
            let (level, rank) = Self::level_for(&attachment.consumer_kind);
            offer(skill, level, rank);
        }
        let mut out: Vec<CatalogueSkill> = by_id.into_values().collect();
        out.sort_by(|a, b| b.rank.cmp(&a.rank).then(a.name.cmp(&b.name)));
        Ok(out)
    }

    /// Load a Skill's Body into a session. The CURRENT Version
    /// loads (the amendment); the load is recorded with its
    /// Version and joins the session's Transcript. Loading is
    /// idempotent per (session, Skill, Version).
    pub fn session_load_skill(&self, session_id: Id, skill_id: Id) -> DomainResult<LoadedSkill> {
        let catalogue = self.session_skill_catalogue(session_id)?;
        let entry = catalogue
            .iter()
            .find(|c| c.skill_id == skill_id)
            .ok_or_else(|| DomainError::not_found("skill not found"))?;
        let level = entry.level.clone();
        let rank = entry.rank;
        let _guard = self.write_guard();
        let skill = self
            .load::<Skill>(crate::coll::SKILLS, &skill_id.to_hex())?
            .filter(|s| s.state == SkillState::Active)
            .ok_or_else(|| DomainError::not_found("skill not found"))?;
        let mut session = self
            .agent_session(session_id)?
            .ok_or_else(|| DomainError::not_found("session not found"))?;
        let version = skill.current_version;
        let loads: Vec<SkillLoad> = self.scan(crate::coll::SKILL_LOADS, "")?;
        let already = loads.iter().any(|l| {
            l.session_id == Some(session_id) && l.skill_id == skill_id && l.version == version
        });
        if !already {
            let load = SkillLoad {
                id: self.new_id(),
                workspace_id: session.workspace_id,
                skill_id,
                skill_name: skill.name.clone(),
                version,
                session_id: Some(session_id),
                loaded_by: session.agent_id,
                at: self.now(),
            };
            self.save(crate::coll::SKILL_LOADS, &load.id.to_hex(), &load)?;
            // Precedence: where an earlier load in this session
            // sits at a different level, the more specific
            // governs where the two conflict, and the choice is
            // recorded (Section 4.1 step 4).
            let prior: Vec<&SkillLoad> = loads
                .iter()
                .filter(|l| l.session_id == Some(session_id) && l.skill_id != skill_id)
                .collect();
            self.push_skill_transcript(
                &mut session,
                "skill_load",
                &format!(
                    "loaded skill {} v{} ({}){}",
                    skill.name,
                    version,
                    level,
                    if skill.imported { " [imported]" } else { "" }
                ),
            );
            for other in prior {
                let Some(other_entry) = catalogue.iter().find(|c| c.skill_id == other.skill_id)
                else {
                    continue;
                };
                if other_entry.rank != rank {
                    let (governing, governed) = if rank > other_entry.rank {
                        (skill.name.clone(), other_entry.name.clone())
                    } else {
                        (other_entry.name.clone(), skill.name.clone())
                    };
                    self.push_skill_transcript(
                        &mut session,
                        "skill_precedence",
                        &format!(
                            "where {governing} and {governed} conflict, {governing} governs (specificity)"
                        ),
                    );
                }
            }
            self.save(crate::coll::AGENT_SESSIONS, &session.id.to_hex(), &session)?;
        }
        Ok(LoadedSkill {
            skill_id,
            name: skill.name.clone(),
            version,
            body: skill.body.clone(),
            supporting_files: skill
                .supporting_files
                .iter()
                .map(|f| LoadedSupportingFile {
                    file_id: f.file_id,
                    name: f.name.clone(),
                    available: self.supporting_available(f.file_id),
                })
                .collect(),
            level,
            imported: skill.imported,
        })
    }

    fn supporting_available(&self, file_id: Id) -> bool {
        match self.load::<crate::FileRecord>(crate::coll::FILES, &file_id.to_hex()) {
            Ok(Some(f)) => {
                f.state != crate::FileState::Deleted && f.state != crate::FileState::Purged
            }
            _ => false,
        }
    }

    fn push_skill_transcript(&self, session: &mut AgentSession, kind: &str, text: &str) {
        let seq = session.transcript.len() as u64 + 1;
        session.transcript.push(TranscriptEntry {
            seq,
            kind: kind.to_string(),
            text: text.to_string(),
            at: self.now(),
        });
    }

    /// Pin a Skill to a running session (the Member's explicit
    /// mid-session act). The pinning Member must be the session's
    /// invoker or an administrator, and the Skill must be visible
    /// to them.
    pub fn pin_skill_to_session(
        &self,
        ctx: &ActorContext,
        session_id: Id,
        skill_id: Id,
    ) -> DomainResult<SkillAttachment> {
        let session = self
            .agent_session(session_id)?
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("session not found"))?;
        if session.invoker_id != ctx.user_id && ctx.role == Role::Member {
            return Err(DomainError::unauthorised(
                "only the session's invoker or an administrator may pin a skill to it",
            ));
        }
        self.attach_skill(ctx, skill_id, "session", session_id)
    }

    /// Usage review: which sessions loaded which Versions of a
    /// Skill. The Skill's owner and administrators only; a
    /// Personal Skill's audit is its owner's alone (Section 10).
    pub fn list_skill_loads(
        &self,
        ctx: &ActorContext,
        skill_id: Id,
    ) -> DomainResult<Vec<SkillLoad>> {
        // Read the record directly, not through the visibility
        // filter: deletion ends availability, but the load
        // history survives for the owner (rule 7).
        let skill = self
            .load::<Skill>(crate::coll::SKILLS, &skill_id.to_hex())?
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("skill not found"))?;
        if skill.scope == SkillScope::Personal && skill.owner_id != ctx.user_id {
            return Err(DomainError::not_found("skill not found"));
        }
        let may_review = skill.owner_id == ctx.user_id
            || (skill.scope == SkillScope::Workspace && ctx.role >= Role::Admin);
        if !may_review {
            return Err(DomainError::unauthorised(
                "usage review belongs to the skill's owner and administrators",
            ));
        }
        let all: Vec<SkillLoad> = self.scan(crate::coll::SKILL_LOADS, "")?;
        let mut out: Vec<_> = all.into_iter().filter(|l| l.skill_id == skill_id).collect();
        out.sort_by_key(|l| l.at);
        Ok(out)
    }
}

/// Parse the interchange form: frontmatter lines of
/// `key: value` between two `---` fences, then the Body.
fn parse_interchange(markdown: &str) -> DomainResult<(String, String, Vec<Id>, String)> {
    let text = markdown.trim_start_matches('\u{feff}');
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
        .ok_or_else(|| DomainError::validation("an imported skill starts with a --- fence"))?;
    let end = rest
        .find("\n---")
        .ok_or_else(|| DomainError::validation("the frontmatter fence never closes"))?;
    let frontmatter = &rest[..end];
    let mut body = &rest[end + 4..];
    if body.starts_with('\n') {
        body = &body[1..];
    }
    if body.starts_with("\r\n") {
        body = &body[2..];
    }
    let mut name = String::new();
    let mut description = String::new();
    let mut file_refs = Vec::new();
    for line in frontmatter.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.trim() {
            "name" => name = value.trim().to_string(),
            "description" => description = value.trim().to_string(),
            "supporting_files" => {
                for part in value.split(',') {
                    let part = part.trim();
                    if part.is_empty() {
                        continue;
                    }
                    let id = Id::parse(part).ok_or_else(|| {
                        DomainError::validation(format!(
                            "a supporting file reference is malformed: {part}"
                        ))
                    })?;
                    file_refs.push(id);
                }
            }
            _ => {}
        }
    }
    if name.is_empty() {
        return Err(DomainError::validation("the frontmatter carries no name"));
    }
    Ok((name, description, file_refs, body.to_string()))
}

//! WP9 — Administration minimum (specification pass S28 slice).
//!
//! The administrative surface for one workspace: rename, branding
//! basics, the settings the other M1 packages require, member
//! management surfaced with this package's obligations (including
//! re-authentication for role changes), and the governance audit
//! mechanism.
//!
//! Administration is a role, not a back door. This module contains
//! no content-read path: nothing here can return the content of any
//! item, file, or message. Its reads are membership records, policy
//! values, and audit entries — metadata about administration, never
//! member content. That absence is deliberate and is an acceptance
//! criterion of the package.

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;

fn require_admin(ctx: &ActorContext) -> DomainResult<()> {
    if ctx.role == crate::Role::Member {
        return Err(DomainError::unauthorised(
            "administration requires an administrator or the owner",
        ));
    }
    Ok(())
}

fn valid_accent(colour: &str) -> bool {
    let hex = colour.strip_prefix('#');
    match hex {
        Some(h) => (h.len() == 3 || h.len() == 6) && h.chars().all(|c| c.is_ascii_hexdigit()),
        None => false,
    }
}

impl<S: Store> Domain<S> {
    // ------------------------------------------------------ workspace

    /// Rename the workspace. Administrator or Owner; the change is
    /// written to the audit trail as a change chain entry carrying
    /// the prior and new values.
    pub fn rename_workspace(
        &self,
        ctx: &ActorContext,
        name: &str,
    ) -> DomainResult<crate::Workspace> {
        let _guard = self.write_guard();
        require_admin(ctx)?;
        let name = crate::foundation::validate_name(name, "workspace name")?;
        let mut workspace = self
            .workspace_by_id(ctx.workspace_id)?
            .ok_or_else(|| DomainError::not_found("workspace not found"))?;
        let prior = workspace.name.clone();
        workspace.name = name.clone();
        self.save(coll::WORKSPACES, &workspace.id.to_hex(), &workspace)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "workspace.rename",
            "workspace",
            &workspace.id.to_hex(),
            "ok",
            Some(prior),
            Some(name),
        )?;
        Ok(workspace)
    }

    /// The workspace's current policy (settings and branding), for
    /// the administration surface. Administrator or Owner.
    pub fn admin_policy(&self, ctx: &ActorContext) -> DomainResult<crate::WorkspacePolicy> {
        require_admin(ctx)?;
        self.policy(ctx.workspace_id)
    }

    /// Set the branding basics: an icon file and one accent colour,
    /// stored as policy data the shell renders. Each field's change
    /// is audit-chained with prior and new values. The icon must be
    /// a file in this workspace the administrator can open.
    pub fn set_branding(
        &self,
        ctx: &ActorContext,
        icon_file_id: Option<crate::Id>,
        accent_colour: Option<String>,
    ) -> DomainResult<crate::WorkspacePolicy> {
        let _guard = self.write_guard();
        require_admin(ctx)?;
        if let Some(colour) = &accent_colour {
            if !valid_accent(colour) {
                return Err(DomainError::validation(
                    "accent colour must be a CSS hex value such as #3366cc",
                ));
            }
        }
        if let Some(icon_id) = icon_file_id {
            let item = self.require_item(icon_id)?;
            if item.workspace_id != ctx.workspace_id || item.item_type != "File" {
                return Err(DomainError::validation(
                    "the workspace icon must be a file in this workspace",
                ));
            }
            if self.access_level_for(ctx.user_id, &item)?.is_none() {
                return Err(DomainError::validation(
                    "the workspace icon file cannot be opened by the administrator",
                ));
            }
        }
        let mut policy = self.policy(ctx.workspace_id)?;
        let prior = format!(
            "icon={} accent={}",
            policy
                .branding
                .icon_file_id
                .map(|i| i.to_hex())
                .unwrap_or_else(|| "-".to_string()),
            policy
                .branding
                .accent_colour
                .clone()
                .unwrap_or_else(|| "-".to_string())
        );
        policy.branding = crate::Branding {
            icon_file_id,
            accent_colour: accent_colour.clone(),
        };
        self.save_policy(&policy)?;
        let new = format!(
            "icon={} accent={}",
            icon_file_id
                .map(|i| i.to_hex())
                .unwrap_or_else(|| "-".to_string()),
            accent_colour.unwrap_or_else(|| "-".to_string())
        );
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "workspace.branding",
            "workspace",
            &ctx.workspace_id.to_hex(),
            "ok",
            Some(prior),
            Some(new),
        )?;
        Ok(policy)
    }

    // ------------------------------------------------------- settings

    fn set_policy_field(
        &self,
        ctx: &ActorContext,
        act: &str,
        apply: impl FnOnce(&mut crate::WorkspacePolicy) -> (String, String),
    ) -> DomainResult<crate::WorkspacePolicy> {
        let _guard = self.write_guard();
        require_admin(ctx)?;
        let mut policy = self.policy(ctx.workspace_id)?;
        let (prior, new) = apply(&mut policy);
        self.save_policy(&policy)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            act,
            "workspace_policy",
            &ctx.workspace_id.to_hex(),
            "ok",
            Some(prior),
            Some(new),
        )?;
        Ok(policy)
    }

    pub fn set_members_can_invite(
        &self,
        ctx: &ActorContext,
        allowed: bool,
    ) -> DomainResult<crate::WorkspacePolicy> {
        self.set_policy_field(ctx, "workspace.policy.members_can_invite", |policy| {
            let prior = policy.members_can_invite.to_string();
            policy.members_can_invite = allowed;
            (prior, allowed.to_string())
        })
    }

    pub fn set_definition_management_open(
        &self,
        ctx: &ActorContext,
        open: bool,
    ) -> DomainResult<crate::WorkspacePolicy> {
        self.set_policy_field(
            ctx,
            "workspace.policy.definition_management_open",
            |policy| {
                let prior = policy.definition_management_open.to_string();
                policy.definition_management_open = open;
                (prior, open.to_string())
            },
        )
    }

    pub fn set_domain_join(
        &self,
        ctx: &ActorContext,
        enabled: bool,
        domain: &str,
    ) -> DomainResult<crate::WorkspacePolicy> {
        let domain = domain.trim().to_lowercase();
        if enabled && (domain.is_empty() || !domain.contains('.')) {
            return Err(DomainError::validation("domain join needs a valid domain"));
        }
        self.set_policy_field(ctx, "workspace.policy.domain_join", |policy| {
            let prior = format!(
                "{}:{}",
                policy.domain_join_enabled, policy.domain_join_domain
            );
            policy.domain_join_enabled = enabled;
            policy.domain_join_domain = domain.clone();
            (prior, format!("{}:{}", enabled, domain))
        })
    }

    // -------------------------------------------------------- members

    /// Every membership in the workspace, including removed ones
    /// (shown with their state). Metadata only: no content.
    pub fn admin_list_members(&self, ctx: &ActorContext) -> DomainResult<Vec<crate::Membership>> {
        require_admin(ctx)?;
        let all: Vec<crate::Membership> = self.scan(coll::MEMBERSHIPS, "")?;
        let mut out: Vec<crate::Membership> = all
            .into_iter()
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .collect();
        out.sort_by_key(|m| m.created_at);
        Ok(out)
    }

    pub fn admin_invite_member(
        &self,
        ctx: &ActorContext,
        email: &str,
        role: crate::Role,
    ) -> DomainResult<crate::Invitation> {
        require_admin(ctx)?;
        self.invite_member(ctx, email, role)
    }

    pub fn admin_remove_member(
        &self,
        ctx: &ActorContext,
        membership_id: crate::Id,
    ) -> DomainResult<()> {
        require_admin(ctx)?;
        self.remove_member(ctx, membership_id)
    }

    /// Role change through the administration surface: S28's
    /// surface obligation adds a fresh re-authentication
    /// requirement on top of the identity rules (Owner-only, last
    /// Owner irremovable and indemotable).
    pub fn admin_change_role(
        &self,
        ctx: &ActorContext,
        membership_id: crate::Id,
        new_role: crate::Role,
    ) -> DomainResult<()> {
        require_admin(ctx)?;
        self.require_reauth(ctx.user_id)?;
        self.change_role(ctx, membership_id, new_role)
    }

    pub fn admin_suspend_member(
        &self,
        ctx: &ActorContext,
        membership_id: crate::Id,
    ) -> DomainResult<()> {
        require_admin(ctx)?;
        let membership = self
            .membership_by_id(membership_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("membership not found"))?;
        self.set_user_suspended(membership.user_id, true)
    }

    // ---------------------------------------------------------- audit

    /// The workspace's audit trail, oldest first, paged. Entries
    /// are append-only: this surface offers no way to alter or
    /// delete one, and no domain operation writes to the trail
    /// except appending.
    pub fn list_audit(
        &self,
        ctx: &ActorContext,
        page: usize,
        page_size: usize,
    ) -> DomainResult<Vec<crate::AuditEntry>> {
        require_admin(ctx)?;
        let all: Vec<crate::AuditEntry> = self.scan("audit", "")?;
        let mut entries: Vec<crate::AuditEntry> = all
            .into_iter()
            .filter(|e| e.workspace_id == Some(ctx.workspace_id))
            .collect();
        entries.sort_by_key(|e| e.seq);
        let page_size = page_size.clamp(1, 500);
        let start = page.saturating_mul(page_size);
        Ok(entries.into_iter().skip(start).take(page_size).collect())
    }
}

//! WP2 — Permissions and channel sharing (specification pass S02),
//! plus the conversation-space substrate the sharing model stands on.
//!
//! This module is the single Item-level access authority. Every read
//! path in every later package consults `access_level` here; no
//! surface implements its own visibility rule.

use crate::coll;
use crate::foundation::{new_token, sha256_hex};
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;

/// The access levels an Item Type supports. A grant at an unsupported
/// level is rejected, never silently downgraded. Tables for types
/// owned by later milestones are theirs to fix; M1 fixes File and the
/// substrate default.
pub fn supported_levels(item_type: &str) -> &'static [crate::AccessLevel] {
    use crate::AccessLevel::*;
    match item_type {
        // The canvas surface (a later milestone) takes no Owner
        // grants in M1's registry; recorded as a build choice.
        "Canvas" => &[Viewer, Commenter, Editor],
        _ => &[Viewer, Commenter, Editor, Owner],
    }
}

impl<S: Store> Domain<S> {
    /// Rename an Item (title change requires Editor standing).
    /// Mentions of the Item render the new label immediately,
    /// because labels are read from the target at read time.
    pub fn update_item_title(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
        title: &str,
    ) -> DomainResult<crate::Item> {
        let _guard = self.write_guard();
        let title = crate::foundation::validate_name(title, "item title")?;
        let (mut item, _level) = self.require_level(ctx, item_id, crate::AccessLevel::Editor)?;
        item.title = title;
        item.updated_at = self.now();
        self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        Ok(item)
    }

    // --------------------------------------------------------- spaces

    pub fn create_space(
        &self,
        ctx: &ActorContext,
        kind: crate::SpaceKind,
        name: &str,
    ) -> DomainResult<crate::Space> {
        let _guard = self.write_guard();
        let space = crate::Space {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            kind,
            name: crate::foundation::validate_name(name, "space name")?,
            created_by: ctx.user_id,
            created_at: self.now(),
        };
        self.save(coll::SPACES, &space.id.to_hex(), &space)?;
        let participant = crate::SpaceParticipant {
            space_id: space.id,
            user_id: ctx.user_id,
            state: crate::ParticipantState::Active,
            joined_at: self.now(),
        };
        self.save(
            coll::SPACE_PARTICIPANTS,
            &format!("{}:{}", space.id.to_hex(), ctx.user_id.to_hex()),
            &participant,
        )?;
        Ok(space)
    }

    pub fn space_by_id(&self, id: crate::Id) -> DomainResult<Option<crate::Space>> {
        self.load(coll::SPACES, &id.to_hex())
    }

    fn participant(
        &self,
        space_id: crate::Id,
        user_id: crate::Id,
    ) -> DomainResult<Option<crate::SpaceParticipant>> {
        self.load(
            coll::SPACE_PARTICIPANTS,
            &format!("{}:{}", space_id.to_hex(), user_id.to_hex()),
        )
    }

    pub fn is_participant(&self, space_id: crate::Id, user_id: crate::Id) -> DomainResult<bool> {
        Ok(self
            .participant(space_id, user_id)?
            .map(|p| p.state == crate::ParticipantState::Active)
            .unwrap_or(false))
    }

    /// Join a space. Team spaces are open to every workspace member;
    /// private and direct spaces admit by invitation of a current
    /// participant (or the space creator).
    pub fn join_space(&self, ctx: &ActorContext, space_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let space = self
            .space_by_id(space_id)?
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("space not found"))?;
        if space.kind != crate::SpaceKind::Team && !self.is_participant(space_id, ctx.user_id)? {
            return Err(DomainError::not_found("space not found"));
        }
        let participant = crate::SpaceParticipant {
            space_id,
            user_id: ctx.user_id,
            state: crate::ParticipantState::Active,
            joined_at: self.now(),
        };
        self.save(
            coll::SPACE_PARTICIPANTS,
            &format!("{}:{}", space_id.to_hex(), ctx.user_id.to_hex()),
            &participant,
        )
    }

    pub fn add_participant(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        user_id: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let space = self
            .space_by_id(space_id)?
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("space not found"))?;
        if !self.is_participant(space_id, ctx.user_id)? && space.created_by != ctx.user_id {
            return Err(DomainError::not_found("space not found"));
        }
        if self.active_membership(ctx.workspace_id, user_id)?.is_none() {
            return Err(DomainError::validation(
                "participant must be a workspace member",
            ));
        }
        let participant = crate::SpaceParticipant {
            space_id,
            user_id,
            state: crate::ParticipantState::Active,
            joined_at: self.now(),
        };
        self.save(
            coll::SPACE_PARTICIPANTS,
            &format!("{}:{}", space_id.to_hex(), user_id.to_hex()),
            &participant,
        )
    }

    /// Leaving a space ends channel sharing derived from it
    /// immediately, because derived access is computed from current
    /// participation at request time.
    pub fn leave_space(&self, ctx: &ActorContext, space_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut participant = self
            .participant(space_id, ctx.user_id)?
            .ok_or_else(|| DomainError::not_found("not a participant"))?;
        participant.state = crate::ParticipantState::Left;
        self.save(
            coll::SPACE_PARTICIPANTS,
            &format!("{}:{}", space_id.to_hex(), ctx.user_id.to_hex()),
            &participant,
        )
    }

    // ------------------------------------------------- channel sharing

    /// Place an Item into a space at a channel-sharing level. The
    /// placer must be able to reach the space and must hold at least
    /// Editor standing on the Item, and may not place at a level
    /// above their own.
    pub fn place_item_in_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        item_id: crate::Id,
        level: crate::AccessLevel,
    ) -> DomainResult<crate::SpaceItem> {
        let _guard = self.write_guard();
        let space = self
            .space_by_id(space_id)?
            .filter(|s| s.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("space not found"))?;
        let can_reach =
            space.kind == crate::SpaceKind::Team || self.is_participant(space_id, ctx.user_id)?;
        if !can_reach {
            return Err(DomainError::not_found("space not found"));
        }
        let item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("item not found"));
        }
        if !supported_levels(&item.item_type).contains(&level) {
            return Err(DomainError::validation(
                "access level not supported for this item type",
            ));
        }
        let mine = self.access_level_for(ctx.user_id, &item)?;
        match mine {
            Some(l) if l >= crate::AccessLevel::Editor && level <= l => {}
            _ => {
                return Err(DomainError::unauthorised(
                    "role is not high enough to share this item at that level",
                ))
            }
        }
        let record = crate::SpaceItem {
            space_id,
            item_id,
            level,
            placed_by: ctx.user_id,
            created_at: self.now(),
        };
        self.save(
            coll::SPACE_ITEMS,
            &format!("{}:{}", space_id.to_hex(), item_id.to_hex()),
            &record,
        )?;
        self.emit(
            ctx.workspace_id,
            "item.placed_in_space",
            Some(ctx.user_id),
            serde_json::json!({
                "space_id": space_id.to_hex(),
                "item_id": item_id.to_hex(),
                "level": format!("{level:?}"),
            }),
        )?;
        Ok(record)
    }

    pub fn remove_item_from_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        item_id: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        self.delete_record(
            coll::SPACE_ITEMS,
            &format!("{}:{}", space_id.to_hex(), item_id.to_hex()),
        )?;
        let _ = ctx;
        Ok(())
    }

    // ---------------------------------------------------------- grants

    /// Create a direct grant. The grantor must hold at least Editor
    /// standing on the Item and may not grant above their own level;
    /// an Owner grant may be created only by the Item's owner.
    pub fn grant_access(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
        grantee_user: crate::Id,
        level: crate::AccessLevel,
    ) -> DomainResult<crate::Grant> {
        let _guard = self.write_guard();
        let item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("item not found"));
        }
        if !supported_levels(&item.item_type).contains(&level) {
            return Err(DomainError::validation(
                "access level not supported for this item type",
            ));
        }
        let mine = self.access_level_for(ctx.user_id, &item)?;
        let allowed = match mine {
            Some(l) if l >= crate::AccessLevel::Editor && level <= l => {
                level != crate::AccessLevel::Owner || item.owner_id == ctx.user_id
            }
            _ => false,
        };
        if !allowed {
            return Err(DomainError::unauthorised(
                "role is not high enough to grant this access",
            ));
        }
        if self
            .active_membership(ctx.workspace_id, grantee_user)?
            .is_none()
        {
            return Err(DomainError::validation(
                "grantee must be a workspace member",
            ));
        }
        let grant = crate::Grant {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            item_id,
            grantee: crate::Grantee::User(grantee_user),
            level,
            state: crate::GrantState::Active,
            created_by: ctx.user_id,
            created_at: self.now(),
        };
        self.save(coll::GRANTS, &grant.id.to_hex(), &grant)?;
        self.emit(
            ctx.workspace_id,
            "access.granted",
            Some(ctx.user_id),
            serde_json::json!({
                "item_id": item_id.to_hex(),
                "grantee_user": grantee_user.to_hex(),
                "level": format!("{level:?}"),
                "grant_id": grant.id.to_hex(),
            }),
        )?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "access.grant",
            "item",
            &item_id.to_hex(),
            "ok",
            None,
            Some(format!("{level:?}")),
        )?;
        Ok(grant)
    }

    /// Every grant on one Item, for the share panel. The
    /// caller must hold some standing on the Item — sharing
    /// state is visible to the people who can open it.
    pub fn item_grants(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
    ) -> DomainResult<Vec<crate::Grant>> {
        let item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("item not found"));
        }
        if self.access_level_for(ctx.user_id, &item)?.is_none() {
            return Err(DomainError::unauthorised("no standing on this item"));
        }
        let mut grants: Vec<crate::Grant> = self
            .scan(coll::GRANTS, "")?
            .into_iter()
            .filter(|g: &crate::Grant| g.item_id == item_id)
            .collect();
        grants.sort_by_key(|g| g.created_at);
        Ok(grants)
    }

    /// Every public link on one Item (hashes never leave the
    /// domain; the view carries no token material).
    pub fn item_public_links(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
    ) -> DomainResult<Vec<crate::PublicLink>> {
        let item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("item not found"));
        }
        if self.access_level_for(ctx.user_id, &item)?.is_none() {
            return Err(DomainError::unauthorised("no standing on this item"));
        }
        let mut links: Vec<crate::PublicLink> = self
            .scan(coll::PUBLIC_LINKS, "")?
            .into_iter()
            .filter(|l: &crate::PublicLink| l.item_id == item_id)
            .collect();
        links.sort_by_key(|l| l.created_at);
        Ok(links)
    }

    pub fn revoke_grant(&self, ctx: &ActorContext, grant_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut grant: crate::Grant = self
            .load(coll::GRANTS, &grant_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("grant not found"))?;
        let item = self.require_item(grant.item_id)?;
        if item.owner_id != ctx.user_id && grant.created_by != ctx.user_id {
            return Err(DomainError::unauthorised(
                "only the item owner or the grantor may revoke",
            ));
        }
        grant.state = crate::GrantState::Revoked;
        self.save(coll::GRANTS, &grant.id.to_hex(), &grant)?;
        self.emit(
            ctx.workspace_id,
            "access.revoked",
            Some(ctx.user_id),
            serde_json::json!({
                "item_id": grant.item_id.to_hex(),
                "grant_id": grant.id.to_hex(),
            }),
        )?;
        Ok(())
    }

    // ---------------------------------------------------- public links

    /// Create a public link for an Item. Read-only, for a person with
    /// no account. Requires Editor standing or above.
    pub fn create_public_link(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
    ) -> DomainResult<(crate::PublicLink, String)> {
        let _guard = self.write_guard();
        let item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("item not found"));
        }
        let mine = self.access_level_for(ctx.user_id, &item)?;
        if mine.map(|l| l < crate::AccessLevel::Editor).unwrap_or(true) {
            return Err(DomainError::unauthorised(
                "role is not high enough to create a public link",
            ));
        }
        let plain = new_token(self.entropy.as_ref());
        let link = crate::PublicLink {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            item_id,
            token_hash: sha256_hex(plain.as_bytes()),
            state: crate::GrantState::Active,
            created_by: ctx.user_id,
            created_at: self.now(),
        };
        self.save(coll::PUBLIC_LINKS, &link.id.to_hex(), &link)?;
        Ok((link, plain))
    }

    /// Resolve a public-link bearer value. The only capability it
    /// confers is reading the one Item, as a Viewer.
    pub fn resolve_public_link(&self, token: &str) -> DomainResult<crate::Item> {
        let links: Vec<crate::PublicLink> = self.scan(coll::PUBLIC_LINKS, "")?;
        let hash = sha256_hex(token.as_bytes());
        let link = links
            .into_iter()
            .find(|l| l.token_hash == hash && l.state == crate::GrantState::Active)
            .ok_or_else(|| DomainError::not_found("link not found"))?;
        self.require_item(link.item_id)
    }

    /// Regenerate a public link: the old bearer value stops working
    /// immediately and a new one is issued.
    pub fn regenerate_public_link(
        &self,
        ctx: &ActorContext,
        link_id: crate::Id,
    ) -> DomainResult<String> {
        let _guard = self.write_guard();
        let mut link: crate::PublicLink = self
            .load(coll::PUBLIC_LINKS, &link_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("link not found"))?;
        let item = self.require_item(link.item_id)?;
        if item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("link not found"));
        }
        let mine = self.access_level_for(ctx.user_id, &item)?;
        if mine.map(|l| l < crate::AccessLevel::Editor).unwrap_or(true) {
            return Err(DomainError::unauthorised(
                "role is not high enough to regenerate this link",
            ));
        }
        let plain = new_token(self.entropy.as_ref());
        link.token_hash = sha256_hex(plain.as_bytes());
        self.save(coll::PUBLIC_LINKS, &link.id.to_hex(), &link)?;
        Ok(plain)
    }

    pub fn revoke_public_link(&self, ctx: &ActorContext, link_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut link: crate::PublicLink = self
            .load(coll::PUBLIC_LINKS, &link_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("link not found"))?;
        link.state = crate::GrantState::Revoked;
        self.save(coll::PUBLIC_LINKS, &link.id.to_hex(), &link)?;
        let _ = ctx;
        Ok(())
    }

    // -------------------------------------------------- ownership move

    /// Transfer ownership to a person holding at least Editor
    /// standing on the Item (through any mechanism), atomically.
    /// The former owner becomes an Editor by default.
    pub fn transfer_ownership(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
        new_owner: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id || item.owner_id != ctx.user_id {
            return Err(DomainError::not_found("item not found"));
        }
        let standing = self.access_level_for(new_owner, &item)?;
        if standing
            .map(|l| l < crate::AccessLevel::Editor)
            .unwrap_or(true)
        {
            return Err(DomainError::validation(
                "the new owner must hold at least editor standing on the item",
            ));
        }
        let former = item.owner_id;
        item.owner_id = new_owner;
        item.updated_at = self.now();
        let grant = crate::Grant {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            item_id,
            grantee: crate::Grantee::User(former),
            level: crate::AccessLevel::Editor,
            state: crate::GrantState::Active,
            created_by: ctx.user_id,
            created_at: self.now(),
        };
        self.transact(&[
            Domain::<S>::put_op(coll::ITEMS, item.id.to_hex(), &item),
            Domain::<S>::put_op(coll::GRANTS, grant.id.to_hex(), &grant),
        ])?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "item.transfer_ownership",
            "item",
            &item_id.to_hex(),
            "ok",
            Some(former.to_hex()),
            Some(new_owner.to_hex()),
        )?;
        Ok(())
    }

    // --------------------------------------------- the decision itself

    /// The per-request decision procedure: the most permissive
    /// applicable standing wins, across ownership, direct grants, and
    /// space-derived (channel sharing) access. A `None` result means
    /// the actor has no access, and callers must present the Item as
    /// non-existent.
    pub fn access_level_for(
        &self,
        user_id: crate::Id,
        item: &crate::Item,
    ) -> DomainResult<Option<crate::AccessLevel>> {
        let (best, has_own_grant, has_placement) =
            self.standing_without_inheritance(user_id, item)?;
        if best.is_some() {
            return Ok(best);
        }
        // File sharing inheritance: a file extracted from a source
        // with no grants or placements of its own is visible under
        // exactly its source's sharing, as computed by this same
        // procedure without further inheritance (one hop only).
        if item.item_type == "File" && !has_own_grant && !has_placement {
            if let Some(level) = self.inherited_file_level(user_id, item)? {
                return Ok(Some(level));
            }
        }
        Ok(None)
    }

    /// Ownership, direct grants, and space-derived access, with no
    /// file inheritance. Returns the level plus whether the item
    /// carries any direct grant or placement of its own (the facts
    /// that switch inheritance off).
    fn standing_without_inheritance(
        &self,
        user_id: crate::Id,
        item: &crate::Item,
    ) -> DomainResult<(Option<crate::AccessLevel>, bool, bool)> {
        if item.owner_id == user_id {
            return Ok((Some(crate::AccessLevel::Owner), false, false));
        }
        // Workspace membership is the floor for every derived path.
        if self
            .active_membership(item.workspace_id, user_id)?
            .is_none()
        {
            return Ok((None, false, false));
        }
        let mut best: Option<crate::AccessLevel> = None;
        let mut raise = |level: crate::AccessLevel| {
            best = Some(match best {
                Some(b) if b >= level => b,
                _ => level,
            });
        };
        // Direct grants.
        let grants: Vec<crate::Grant> = self.scan(coll::GRANTS, "")?;
        let mut has_own_grant = false;
        for grant in &grants {
            if grant.item_id == item.id
                && grant.state == crate::GrantState::Active
                && grant.grantee == crate::Grantee::User(user_id)
            {
                has_own_grant = true;
                raise(grant.level);
            }
        }
        // Space-derived access (channel sharing).
        let placements: Vec<crate::SpaceItem> = self.scan(coll::SPACE_ITEMS, "")?;
        let mut has_placement = false;
        for placement in &placements {
            if placement.item_id != item.id {
                continue;
            }
            has_placement = true;
            let space = match self.space_by_id(placement.space_id)? {
                Some(s) => s,
                None => continue,
            };
            match space.kind {
                // Team-kind visibility is itself a derived grant:
                // any workspace member may read, joined or not.
                crate::SpaceKind::Team => raise(placement.level),
                crate::SpaceKind::Private | crate::SpaceKind::Direct => {
                    if self.is_participant(space.id, user_id)? {
                        raise(placement.level);
                    }
                }
            }
        }
        Ok((best, has_own_grant, has_placement))
    }

    fn inherited_file_level(
        &self,
        user_id: crate::Id,
        item: &crate::Item,
    ) -> DomainResult<Option<crate::AccessLevel>> {
        let file: Option<crate::FileRecord> = self.load(coll::FILES, &item.id.to_hex())?;
        if let Some(file) = file {
            if file.inherits_source_sharing {
                if let Some(source_id) = file.source_item_id {
                    if let Some(source) = self.item_by_id(source_id)? {
                        if !source.deleted {
                            // The source's full standing under
                            // this procedure, computed without
                            // further inheritance.
                            let (level, _, _) =
                                self.standing_without_inheritance(user_id, &source)?;
                            return Ok(level);
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    /// Require at least `min` standing on an Item. Denial is
    /// indistinguishable from non-existence.
    pub fn require_level(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
        min: crate::AccessLevel,
    ) -> DomainResult<(crate::Item, crate::AccessLevel)> {
        let item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("item not found"));
        }
        match self.access_level_for(ctx.user_id, &item)? {
            Some(level) if level >= min => Ok((item, level)),
            _ => Err(DomainError::not_found("item not found")),
        }
    }

    /// What a guest may see: only Items inside the participation's
    /// bound scope. Workspace-wide lists return nothing to a guest.
    pub fn guest_item_access(
        &self,
        participation: &crate::GuestParticipation,
        item: &crate::Item,
    ) -> DomainResult<Option<crate::AccessLevel>> {
        if participation.revoked {
            return Ok(None);
        }
        if item.id == participation.scope_ref {
            return Ok(Some(crate::AccessLevel::Viewer));
        }
        // An Item placed into the bound space is inside the scope.
        let key = format!("{}:{}", participation.scope_ref.to_hex(), item.id.to_hex());
        let placement: Option<crate::SpaceItem> = self.load(coll::SPACE_ITEMS, &key)?;
        if placement.is_some() {
            return Ok(Some(crate::AccessLevel::Viewer));
        }
        Ok(None)
    }
}

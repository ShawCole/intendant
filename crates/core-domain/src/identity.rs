//! WP1 — Identity, workspaces, membership, sessions (specification
//! pass S01), plus the Item substrate every later package stands on.

use crate::coll;
use crate::foundation::{email_domain, new_token, sha256_hex, validate_email, validate_name};
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;
use serde::{Deserialize, Serialize};

/// Tokens returned to a client on sign-in. The plaintext values exist
/// only here; the store keeps hashes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionTokens {
    pub session_id: crate::Id,
    pub access_token: String,
    pub refresh_token: String,
    pub access_expires_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcceptOutcome {
    Accepted(crate::Id),
    /// The invitation was already accepted by this same person; the
    /// terminal state is reported and no second membership exists.
    AlreadyAccepted(crate::Id),
}

impl<S: Store> Domain<S> {
    // ---------------------------------------------------------- users

    fn create_user(&self, email: String, display_name: String) -> DomainResult<crate::UserAccount> {
        let user = crate::UserAccount {
            id: self.new_id(),
            email: email.clone(),
            display_name,
            state: crate::UserState::Active,
            created_at: self.now(),
        };
        let mut ops = vec![Domain::<S>::put_op(coll::USERS, user.id.to_hex(), &user)];
        ops.push(Domain::<S>::put_op(
            coll::EMAIL_INDEX,
            email,
            &user.id.to_hex(),
        ));
        self.transact(&ops)?;
        Ok(user)
    }

    pub fn user_by_email(
        &self,
        normalised_email: &str,
    ) -> DomainResult<Option<crate::UserAccount>> {
        let id_hex: Option<String> = self.load(coll::EMAIL_INDEX, normalised_email)?;
        match id_hex {
            Some(hex) => self.load(coll::USERS, &hex),
            None => Ok(None),
        }
    }

    pub fn user_by_id(&self, id: crate::Id) -> DomainResult<Option<crate::UserAccount>> {
        self.load(coll::USERS, &id.to_hex())
    }

    fn require_user(&self, id: crate::Id) -> DomainResult<crate::UserAccount> {
        self.user_by_id(id)?
            .ok_or_else(|| DomainError::not_found("user account not found"))
    }

    // ------------------------------------------------------- sessions

    fn issue_session(&self, user_id: crate::Id) -> DomainResult<SessionTokens> {
        let now = self.now();
        let session = crate::Session {
            id: self.new_id(),
            user_id,
            created_at: now,
            last_seen_at: now,
            revoked: false,
        };
        self.save(coll::SESSIONS, &session.id.to_hex(), &session)?;
        self.issue_tokens(&session)
    }

    fn issue_tokens(&self, session: &crate::Session) -> DomainResult<SessionTokens> {
        let now = self.now();
        let access_plain = new_token(self.entropy.as_ref());
        let access = crate::AccessToken {
            session_id: session.id,
            user_id: session.user_id,
            issued_at: now,
            expires_at: now + self.config.access_token_life_millis,
        };
        self.save(
            coll::ACCESS_TOKENS,
            &sha256_hex(access_plain.as_bytes()),
            &access,
        )?;
        let refresh_plain = new_token(self.entropy.as_ref());
        let refresh = crate::RefreshToken {
            session_id: session.id,
            user_id: session.user_id,
            issued_at: now,
            expires_at: now + self.config.refresh_token_life_millis,
            used: false,
        };
        self.save(
            coll::REFRESH_TOKENS,
            &sha256_hex(refresh_plain.as_bytes()),
            &refresh,
        )?;
        Ok(SessionTokens {
            session_id: session.id,
            access_token: access_plain,
            refresh_token: refresh_plain,
            access_expires_at: access.expires_at,
        })
    }

    /// Resolve an access token to its session and user, enforcing
    /// token expiry, session revocation, idle and absolute lifetimes,
    /// and account suspension. Touches the session's last-seen time.
    pub fn authenticate(
        &self,
        access_token: &str,
    ) -> DomainResult<(crate::Session, crate::UserAccount)> {
        let record: crate::AccessToken = self
            .load(coll::ACCESS_TOKENS, &sha256_hex(access_token.as_bytes()))?
            .ok_or_else(|| DomainError::unauthorised("not signed in"))?;
        let now = self.now();
        if now >= record.expires_at {
            return Err(DomainError::unauthorised("access token expired"));
        }
        let mut session: crate::Session =
            self.load(coll::SESSIONS, &record.session_id.to_hex())?
                .ok_or_else(|| DomainError::unauthorised("session not found"))?;
        if session.revoked {
            return Err(DomainError::unauthorised("session revoked"));
        }
        if now - session.created_at > self.config.session_absolute_millis
            || now - session.last_seen_at > self.config.session_idle_millis
        {
            return Err(DomainError::unauthorised("session expired"));
        }
        let user = self.require_user(record.user_id)?;
        if user.state == crate::UserState::Suspended {
            return Err(DomainError::unauthorised("account suspended"));
        }
        session.last_seen_at = now;
        self.save(coll::SESSIONS, &session.id.to_hex(), &session)?;
        Ok((session, user))
    }

    /// Derive the Actor Context for a request against one workspace.
    /// Re-derived on every call: a removed membership invalidates the
    /// context immediately, other workspaces keep working.
    pub fn actor_context(
        &self,
        access_token: &str,
        workspace_id: crate::Id,
    ) -> DomainResult<ActorContext> {
        let (_session, user) = self.authenticate(access_token)?;
        let membership = self
            .active_membership(workspace_id, user.id)?
            .ok_or_else(|| DomainError::unauthorised("no membership in this workspace"))?;
        Ok(ActorContext {
            user_id: user.id,
            workspace_id,
            membership_id: membership.id,
            role: membership.role,
        })
    }

    /// Rotate a refresh token: the presented token is burned and a
    /// fresh pair issued. Presenting an already-used token revokes
    /// the whole session.
    pub fn refresh_session(&self, refresh_token: &str) -> DomainResult<SessionTokens> {
        let _guard = self.write_guard();
        let hash = sha256_hex(refresh_token.as_bytes());
        let mut record: crate::RefreshToken = self
            .load(coll::REFRESH_TOKENS, &hash)?
            .ok_or_else(|| DomainError::unauthorised("refresh token not accepted"))?;
        let mut session: crate::Session =
            self.load(coll::SESSIONS, &record.session_id.to_hex())?
                .ok_or_else(|| DomainError::unauthorised("session not found"))?;
        if record.used {
            session.revoked = true;
            self.save(coll::SESSIONS, &session.id.to_hex(), &session)?;
            return Err(DomainError::unauthorised(
                "refresh token already used; session revoked",
            ));
        }
        if session.revoked || self.now() >= record.expires_at {
            return Err(DomainError::unauthorised("refresh token expired"));
        }
        record.used = true;
        self.save(coll::REFRESH_TOKENS, &hash, &record)?;
        self.issue_tokens(&session)
    }

    pub fn sign_out(&self, access_token: &str) -> DomainResult<()> {
        let _guard = self.write_guard();
        let record: crate::AccessToken = self
            .load(coll::ACCESS_TOKENS, &sha256_hex(access_token.as_bytes()))?
            .ok_or_else(|| DomainError::unauthorised("not signed in"))?;
        let mut session: crate::Session =
            self.load(coll::SESSIONS, &record.session_id.to_hex())?
                .ok_or_else(|| DomainError::unauthorised("session not found"))?;
        session.revoked = true;
        self.save(coll::SESSIONS, &session.id.to_hex(), &session)
    }

    // -------------------------------------------------------- sign-in

    /// Complete a provider-delegated sign-up/sign-in. The account is
    /// resolved by normalised address, so an address differing only
    /// in domain case lands on the existing account. A cancelled
    /// provider flow never reaches this call, so it creates nothing.
    pub fn complete_provider_sign_in(
        &self,
        email_raw: &str,
        display_name_raw: &str,
    ) -> DomainResult<(crate::UserAccount, SessionTokens)> {
        let _guard = self.write_guard();
        let email = validate_email(email_raw)?;
        let user = match self.user_by_email(&email)? {
            Some(user) => {
                if user.state == crate::UserState::Suspended {
                    return Err(DomainError::unauthorised("account suspended"));
                }
                user
            }
            None => {
                let display = validate_name(display_name_raw, "display name")?;
                self.create_user(email.clone(), display)?
            }
        };
        self.domain_join(&user)?;
        let tokens = self.issue_session(user.id)?;
        Ok((user, tokens))
    }

    /// Request an email one-time sign-in code. Returns the plaintext
    /// code for the transport to deliver; only its hash is stored.
    pub fn request_sign_in_code(&self, email_raw: &str) -> DomainResult<String> {
        let _guard = self.write_guard();
        let email = validate_email(email_raw)?;
        if !self.rate_check(&format!("code:{email}"), self.config.code_requests_per_hour)? {
            return Err(DomainError::RateLimited(format!(
                "too many sign-in code requests (limit {} per hour)",
                self.config.code_requests_per_hour
            )));
        }
        let mut buf = [0u8; 4];
        self.entropy.fill(&mut buf);
        let code = format!("{:06}", u32::from_be_bytes(buf) % 1_000_000);
        let record = crate::SignInCode {
            email: email.clone(),
            code_hash: sha256_hex(code.as_bytes()),
            issued_at: self.now(),
            expires_at: self.now() + self.config.code_validity_millis,
            attempts: 0,
            consumed: false,
        };
        self.save(coll::SIGNIN_CODES, &email, &record)?;
        Ok(code)
    }

    /// Redeem a one-time code. Distinguishes "no outstanding sign-in"
    /// from "code not accepted", as the observed surface does. A code
    /// is single-use and lives three minutes.
    pub fn redeem_sign_in_code(
        &self,
        email_raw: &str,
        code: &str,
    ) -> DomainResult<(crate::UserAccount, SessionTokens)> {
        let _guard = self.write_guard();
        let email = validate_email(email_raw)?;
        let mut record: crate::SignInCode = self
            .load(coll::SIGNIN_CODES, &email)?
            .ok_or_else(|| DomainError::unauthorised("no outstanding sign-in for this address"))?;
        if record.consumed || self.now() >= record.expires_at {
            return Err(DomainError::unauthorised(
                "no outstanding sign-in for this address",
            ));
        }
        if record.attempts >= self.config.code_max_attempts {
            return Err(DomainError::unauthorised(
                "code not accepted; too many attempts",
            ));
        }
        if sha256_hex(code.as_bytes()) != record.code_hash {
            record.attempts += 1;
            self.save(coll::SIGNIN_CODES, &email, &record)?;
            return Err(DomainError::unauthorised("code not accepted"));
        }
        record.consumed = true;
        self.save(coll::SIGNIN_CODES, &email, &record)?;
        let user = match self.user_by_email(&email)? {
            Some(user) => {
                if user.state == crate::UserState::Suspended {
                    return Err(DomainError::unauthorised("account suspended"));
                }
                user
            }
            None => {
                // A first sign-in creates the account; the display
                // name defaults to the address's local part and can
                // be changed later. Recorded build choice.
                let local = email.split('@').next().unwrap_or("member").to_string();
                self.create_user(email.clone(), local)?
            }
        };
        self.domain_join(&user)?;
        let tokens = self.issue_session(user.id)?;
        Ok((user, tokens))
    }

    /// Domain-join: at sign-in, an account whose address domain
    /// matches a workspace's enabled domain-join receives a
    /// Membership directly, with no invitation record.
    fn domain_join(&self, user: &crate::UserAccount) -> DomainResult<()> {
        let domain = email_domain(&user.email).to_string();
        if domain.is_empty() {
            return Ok(());
        }
        let policies: Vec<crate::WorkspacePolicy> = self.scan(coll::POLICIES, "")?;
        for policy in policies {
            if policy.domain_join_enabled
                && policy.domain_join_domain == domain
                && self
                    .active_membership(policy.workspace_id, user.id)?
                    .is_none()
            {
                let membership = crate::Membership {
                    id: self.new_id(),
                    workspace_id: policy.workspace_id,
                    user_id: user.id,
                    role: crate::Role::Member,
                    state: crate::MembershipState::Active,
                    source: crate::MembershipSource::DomainJoin,
                    created_at: self.now(),
                };
                self.save(coll::MEMBERSHIPS, &membership.id.to_hex(), &membership)?;
            }
        }
        Ok(())
    }

    // ----------------------------------------------------- workspaces

    /// Create a workspace atomically: the workspace, the creator's
    /// Owner membership, and its policy record exist together or not
    /// at all, and the creator's context targets the new workspace.
    pub fn create_workspace(
        &self,
        access_token: &str,
        name_raw: &str,
        domain_join_enabled: bool,
    ) -> DomainResult<crate::Workspace> {
        let _guard = self.write_guard();
        let (_session, user) = self.authenticate(access_token)?;
        let name = validate_name(name_raw, "workspace name")?;
        let now = self.now();
        let workspace = crate::Workspace {
            id: self.new_id(),
            name,
            created_by: user.id,
            created_at: now,
        };
        let membership = crate::Membership {
            id: self.new_id(),
            workspace_id: workspace.id,
            user_id: user.id,
            role: crate::Role::Owner,
            state: crate::MembershipState::Active,
            source: crate::MembershipSource::Creator,
            created_at: now,
        };
        let policy = crate::WorkspacePolicy {
            workspace_id: workspace.id,
            members_can_invite: true,
            domain_join_enabled,
            domain_join_domain: email_domain(&user.email).to_string(),
            definition_management_open: true,
            branding: crate::Branding::default(),
        };
        self.transact(&[
            Domain::<S>::put_op(coll::WORKSPACES, workspace.id.to_hex(), &workspace),
            Domain::<S>::put_op(coll::MEMBERSHIPS, membership.id.to_hex(), &membership),
            Domain::<S>::put_op(coll::POLICIES, workspace.id.to_hex(), &policy),
        ])?;
        self.audit(
            Some(workspace.id),
            Some(user.id),
            "workspace.create",
            "workspace",
            &workspace.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        self.seed_builtin_definitions(workspace.id, user.id)?;
        Ok(workspace)
    }

    pub fn workspace_by_id(&self, id: crate::Id) -> DomainResult<Option<crate::Workspace>> {
        self.load(coll::WORKSPACES, &id.to_hex())
    }

    pub fn policy(&self, workspace_id: crate::Id) -> DomainResult<crate::WorkspacePolicy> {
        self.load(coll::POLICIES, &workspace_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("workspace not found"))
    }

    pub fn save_policy(&self, policy: &crate::WorkspacePolicy) -> DomainResult<()> {
        self.save(coll::POLICIES, &policy.workspace_id.to_hex(), policy)
    }

    /// The workspaces a signed-in person belongs to. Duplicate names
    /// are permitted and distinguishable by identifier.
    pub fn list_my_workspaces(&self, access_token: &str) -> DomainResult<Vec<crate::Workspace>> {
        let (_session, user) = self.authenticate(access_token)?;
        let memberships: Vec<crate::Membership> = self.scan(coll::MEMBERSHIPS, "")?;
        let mut out = Vec::new();
        for m in memberships {
            if m.user_id == user.id && m.state == crate::MembershipState::Active {
                if let Some(ws) = self.workspace_by_id(m.workspace_id)? {
                    out.push(ws);
                }
            }
        }
        out.sort_by_key(|w| w.created_at);
        Ok(out)
    }

    pub fn active_membership(
        &self,
        workspace_id: crate::Id,
        user_id: crate::Id,
    ) -> DomainResult<Option<crate::Membership>> {
        let all: Vec<crate::Membership> = self.scan(coll::MEMBERSHIPS, "")?;
        Ok(all.into_iter().find(|m| {
            m.workspace_id == workspace_id
                && m.user_id == user_id
                && m.state == crate::MembershipState::Active
        }))
    }

    pub fn membership_by_id(&self, id: crate::Id) -> DomainResult<Option<crate::Membership>> {
        self.load(coll::MEMBERSHIPS, &id.to_hex())
    }

    pub fn active_memberships(
        &self,
        workspace_id: crate::Id,
    ) -> DomainResult<Vec<crate::Membership>> {
        let all: Vec<crate::Membership> = self.scan(coll::MEMBERSHIPS, "")?;
        Ok(all
            .into_iter()
            .filter(|m| m.workspace_id == workspace_id && m.state == crate::MembershipState::Active)
            .collect())
    }

    /// The workspace's active members with their account
    /// email and display name resolved, for the settings
    /// surface. The caller is a member by construction
    /// (their ctx names the workspace).
    pub fn workspace_members(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<Vec<(crate::Membership, String, String)>> {
        let mut out = Vec::new();
        for m in self.active_memberships(ctx.workspace_id)? {
            let (email, display_name) = match self.user_by_id(m.user_id)? {
                Some(u) => (u.email, u.display_name),
                None => (String::new(), String::new()),
            };
            out.push((m, email, display_name));
        }
        Ok(out)
    }

    /// Pending invitations for the caller's workspace.
    pub fn workspace_invitations(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<Vec<crate::Invitation>> {
        let all: Vec<crate::Invitation> = self.scan(coll::INVITATIONS, "")?;
        Ok(all
            .into_iter()
            .filter(|inv| {
                inv.workspace_id == ctx.workspace_id && inv.state == crate::InvitationState::Pending
            })
            .collect())
    }

    fn owner_count(&self, workspace_id: crate::Id) -> DomainResult<usize> {
        Ok(self
            .active_memberships(workspace_id)?
            .iter()
            .filter(|m| m.role == crate::Role::Owner)
            .count())
    }

    // ----------------------------------------------------- invitations

    pub fn invite_member(
        &self,
        ctx: &ActorContext,
        email_raw: &str,
        role: crate::Role,
    ) -> DomainResult<crate::Invitation> {
        let _guard = self.write_guard();
        let policy = self.policy(ctx.workspace_id)?;
        if ctx.role == crate::Role::Member && !policy.members_can_invite {
            return Err(DomainError::unauthorised(
                "members may not invite in this workspace",
            ));
        }
        if role == crate::Role::Owner && ctx.role != crate::Role::Owner {
            return Err(DomainError::unauthorised(
                "only the owner may invite a new owner",
            ));
        }
        if !self.rate_check(
            &format!("invite:{}", ctx.user_id.to_hex()),
            self.config.invitation_creates_per_hour,
        )? {
            return Err(DomainError::RateLimited(
                "too many invitations created".into(),
            ));
        }
        let email = validate_email(email_raw)?;
        let invitation = crate::Invitation {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            email,
            role,
            state: crate::InvitationState::Pending,
            invited_by: ctx.user_id,
            created_at: self.now(),
            expires_at: self.now() + self.config.invitation_life_millis,
            accepted_membership_id: None,
        };
        self.save(coll::INVITATIONS, &invitation.id.to_hex(), &invitation)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "member.invite",
            "invitation",
            &invitation.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(invitation)
    }

    /// The signed-in user's own pending invitations, across
    /// workspaces — the list the accept flow is driven from.
    pub fn my_invitations(&self, token: &str) -> DomainResult<Vec<crate::Invitation>> {
        let (_session, user) = self.authenticate(token)?;
        let mut mine: Vec<crate::Invitation> = self
            .scan(coll::INVITATIONS, "")?
            .into_iter()
            .filter(|i: &crate::Invitation| {
                i.email == user.email && i.state == crate::InvitationState::Pending
            })
            .collect();
        mine.sort_by_key(|i| i.created_at);
        Ok(mine)
    }

    pub fn accept_invitation(
        &self,
        access_token: &str,
        invitation_id: crate::Id,
    ) -> DomainResult<AcceptOutcome> {
        let _guard = self.write_guard();
        let (_session, user) = self.authenticate(access_token)?;
        let mut invitation: crate::Invitation = self
            .load(coll::INVITATIONS, &invitation_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("invitation not found"))?;
        match invitation.state {
            crate::InvitationState::Accepted => {
                if let Some(mid) = invitation.accepted_membership_id {
                    if let Some(m) = self.membership_by_id(mid)? {
                        if m.user_id == user.id {
                            return Ok(AcceptOutcome::AlreadyAccepted(mid));
                        }
                    }
                }
                return Err(DomainError::conflict("invitation already accepted"));
            }
            crate::InvitationState::Expired | crate::InvitationState::Revoked => {
                return Err(DomainError::conflict("invitation is no longer open"));
            }
            crate::InvitationState::Pending => {}
        }
        if self.now() >= invitation.expires_at {
            invitation.state = crate::InvitationState::Expired;
            self.save(coll::INVITATIONS, &invitation.id.to_hex(), &invitation)?;
            return Err(DomainError::conflict("invitation expired"));
        }
        // A differently-addressed account is refused without
        // disclosing anything about the invited address.
        if invitation.email != user.email {
            return Err(DomainError::unauthorised(
                "this invitation was issued to a different address",
            ));
        }
        if let Some(existing) = self.active_membership(invitation.workspace_id, user.id)? {
            invitation.state = crate::InvitationState::Accepted;
            invitation.accepted_membership_id = Some(existing.id);
            self.save(coll::INVITATIONS, &invitation.id.to_hex(), &invitation)?;
            return Ok(AcceptOutcome::AlreadyAccepted(existing.id));
        }
        let membership = crate::Membership {
            id: self.new_id(),
            workspace_id: invitation.workspace_id,
            user_id: user.id,
            role: invitation.role,
            state: crate::MembershipState::Active,
            source: crate::MembershipSource::Invitation,
            created_at: self.now(),
        };
        invitation.state = crate::InvitationState::Accepted;
        invitation.accepted_membership_id = Some(membership.id);
        self.transact(&[
            Domain::<S>::put_op(coll::MEMBERSHIPS, membership.id.to_hex(), &membership),
            Domain::<S>::put_op(coll::INVITATIONS, invitation.id.to_hex(), &invitation),
        ])?;
        // The inviter receives the acceptance notice event.
        self.emit(
            invitation.workspace_id,
            "invitation.accepted",
            Some(user.id),
            serde_json::json!({
                "invitation_id": invitation.id.to_hex(),
                "invited_by": invitation.invited_by.to_hex(),
                "membership_id": membership.id.to_hex(),
            }),
        )?;
        self.audit(
            Some(invitation.workspace_id),
            Some(user.id),
            "member.accept_invitation",
            "membership",
            &membership.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(AcceptOutcome::Accepted(membership.id))
    }

    // ------------------------------------------- role change / removal

    /// Role changes are Owner-only (the three-role amendment), and the
    /// last Owner can never be demoted.
    pub fn change_role(
        &self,
        ctx: &ActorContext,
        membership_id: crate::Id,
        new_role: crate::Role,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        if ctx.role != crate::Role::Owner {
            return Err(DomainError::unauthorised(
                "role is not high enough to change roles",
            ));
        }
        let mut target: crate::Membership = self
            .membership_by_id(membership_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("membership not found"))?;
        if target.state != crate::MembershipState::Active {
            return Err(DomainError::conflict("membership is not active"));
        }
        if target.role == crate::Role::Owner
            && new_role != crate::Role::Owner
            && self.owner_count(ctx.workspace_id)? <= 1
        {
            return Err(DomainError::conflict(
                "a workspace must always have an owner",
            ));
        }
        let prior = format!("{:?}", target.role);
        target.role = new_role;
        self.save(coll::MEMBERSHIPS, &target.id.to_hex(), &target)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "member.change_role",
            "membership",
            &target.id.to_hex(),
            "ok",
            Some(prior),
            Some(format!("{new_role:?}")),
        )?;
        Ok(())
    }

    /// Removal authority (recorded build choice): an Admin may remove
    /// Members; removing an Admin or the Owner is Owner-only. The last
    /// Owner can never be removed, including by themselves. Removal
    /// ends access immediately and deletes none of the person's
    /// created content.
    pub fn remove_member(&self, ctx: &ActorContext, membership_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut target: crate::Membership = self
            .membership_by_id(membership_id)?
            .filter(|m| m.workspace_id == ctx.workspace_id)
            .ok_or_else(|| DomainError::not_found("membership not found"))?;
        if target.state != crate::MembershipState::Active {
            return Err(DomainError::conflict("membership is not active"));
        }
        let self_removal = target.user_id == ctx.user_id;
        if !self_removal {
            let allowed = match target.role {
                crate::Role::Member => ctx.role != crate::Role::Member,
                crate::Role::Admin | crate::Role::Owner => ctx.role == crate::Role::Owner,
            };
            if !allowed {
                return Err(DomainError::unauthorised(
                    "role is not high enough to remove this member",
                ));
            }
        }
        if target.role == crate::Role::Owner && self.owner_count(ctx.workspace_id)? <= 1 {
            return Err(DomainError::conflict(
                "a workspace must always have an owner",
            ));
        }
        target.state = crate::MembershipState::Removed;
        self.save(coll::MEMBERSHIPS, &target.id.to_hex(), &target)?;
        // The S22 departure cascade (WP32, closing entry 161): a
        // departing Member's own Skills are archived and flagged
        // for an administrator's review. Nothing else they made
        // is touched — removal deletes none of a person's
        // created content (above), and Skills are the pass's one
        // stated exception.
        let skills: Vec<crate::skills::Skill> = self.scan(coll::SKILLS, "")?;
        for mut skill in skills.into_iter().filter(|skill| {
            skill.workspace_id == ctx.workspace_id
                && skill.owner_id == target.user_id
                && skill.state == crate::skills::SkillState::Active
        }) {
            skill.state = crate::skills::SkillState::Archived;
            skill.owner_departed = true;
            skill.updated_at = self.now();
            self.save(coll::SKILLS, &skill.id.to_hex(), &skill)?;
        }
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "member.remove",
            "membership",
            &target.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    // ------------------------------------------------------ suspension

    /// Suspending an account revokes all of its sessions and refuses
    /// new sign-in. An operator act, surfaced by the server layer.
    pub fn set_user_suspended(&self, user_id: crate::Id, suspended: bool) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut user = self.require_user(user_id)?;
        user.state = if suspended {
            crate::UserState::Suspended
        } else {
            crate::UserState::Active
        };
        self.save(coll::USERS, &user.id.to_hex(), &user)?;
        if suspended {
            let sessions: Vec<crate::Session> = self.scan(coll::SESSIONS, "")?;
            for mut session in sessions {
                if session.user_id == user_id && !session.revoked {
                    session.revoked = true;
                    self.save(coll::SESSIONS, &session.id.to_hex(), &session)?;
                }
            }
        }
        self.audit(
            None,
            None,
            if suspended {
                "user.suspend"
            } else {
                "user.unsuspend"
            },
            "user",
            &user_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    // --------------------------------------------------------- reauth

    /// Re-authenticate with a fresh one-time code (issued through the
    /// normal code request flow for the account's own address). A
    /// successful redemption records a short-lived re-auth grant.
    pub fn reauthenticate_with_code(&self, access_token: &str, code: &str) -> DomainResult<()> {
        let (_session, user) = self.authenticate(access_token)?;
        let mut record: crate::SignInCode = self
            .load(coll::SIGNIN_CODES, &user.email)?
            .ok_or_else(|| DomainError::unauthorised("no outstanding code for this account"))?;
        if record.consumed || self.now() >= record.expires_at {
            return Err(DomainError::unauthorised(
                "no outstanding code for this account",
            ));
        }
        if sha256_hex(code.as_bytes()) != record.code_hash {
            record.attempts += 1;
            self.save(coll::SIGNIN_CODES, &user.email, &record)?;
            return Err(DomainError::unauthorised("code not accepted"));
        }
        record.consumed = true;
        self.save(coll::SIGNIN_CODES, &user.email, &record)?;
        let grant = crate::ReauthGrant {
            user_id: user.id,
            issued_at: self.now(),
            expires_at: self.now() + self.config.reauth_window_millis,
        };
        self.save(coll::REAUTH, &user.id.to_hex(), &grant)
    }

    /// Require a live re-authentication grant for the actor.
    pub fn require_reauth(&self, user_id: crate::Id) -> DomainResult<()> {
        let grant: Option<crate::ReauthGrant> = self.load(coll::REAUTH, &user_id.to_hex())?;
        match grant {
            Some(g) if self.now() < g.expires_at => Ok(()),
            _ => Err(DomainError::ReauthRequired(
                "re-authentication is required for this act".into(),
            )),
        }
    }

    // ---------------------------------------------------------- guests

    /// Create a scoped guest participation record, bound to one scope
    /// and one principal. Created by the subsystem that owns the
    /// scope (booking, meeting); M1 provides the record and its
    /// validation.
    pub fn create_guest_participation(
        &self,
        scope_kind: &str,
        scope_ref: crate::Id,
        bound_principal: crate::Id,
    ) -> DomainResult<crate::GuestParticipation> {
        let record = crate::GuestParticipation {
            id: self.new_id(),
            scope_kind: scope_kind.to_string(),
            scope_ref,
            bound_principal,
            created_at: self.now(),
            revoked: false,
        };
        self.save(coll::GUESTS, &record.id.to_hex(), &record)?;
        Ok(record)
    }

    /// Validate a guest's entry against a presented scope. A reference
    /// bound to one scope validates against no other: a booking
    /// reference for one principal's calendar used against another's
    /// is rejected.
    pub fn guest_scope_check(
        &self,
        participation_id: crate::Id,
        scope_kind: &str,
        scope_ref: crate::Id,
    ) -> DomainResult<crate::GuestParticipation> {
        let record: crate::GuestParticipation = self
            .load(coll::GUESTS, &participation_id.to_hex())?
            .ok_or_else(|| DomainError::unauthorised("guest reference not recognised"))?;
        if record.revoked || record.scope_kind != scope_kind || record.scope_ref != scope_ref {
            return Err(DomainError::unauthorised(
                "guest reference does not cover this scope",
            ));
        }
        Ok(record)
    }

    // ---------------------------------------------- external identities

    /// Connect an external identity. Creates the record and signals
    /// the sync engine to start (an event; the engine itself is a
    /// later milestone).
    pub fn connect_external_identity(
        &self,
        ctx: &ActorContext,
        provider: &str,
        external_account: &str,
        full_sync_scope: bool,
    ) -> DomainResult<crate::ConnectedIdentity> {
        let _guard = self.write_guard();
        let record = crate::ConnectedIdentity {
            id: self.new_id(),
            user_id: ctx.user_id,
            provider: provider.to_string(),
            external_account: external_account.to_string(),
            full_sync_scope,
            state: crate::ExternalIdentityState::Connected,
            created_at: self.now(),
        };
        self.save(coll::EXTERNAL_IDS, &record.id.to_hex(), &record)?;
        if full_sync_scope {
            self.emit(
                ctx.workspace_id,
                "sync.start_requested",
                Some(ctx.user_id),
                serde_json::json!({ "external_identity_id": record.id.to_hex() }),
            )?;
        }
        Ok(record)
    }

    /// Re-validate a connected identity against the provider's current
    /// report. A provider-reported revocation puts the identity in
    /// Error and stops sync; the account and memberships are
    /// unaffected.
    pub fn refresh_external_identity(
        &self,
        identity_id: crate::Id,
        provider_reports_revoked: bool,
    ) -> DomainResult<crate::ConnectedIdentity> {
        let _guard = self.write_guard();
        let mut record: crate::ConnectedIdentity = self
            .load(coll::EXTERNAL_IDS, &identity_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("connected identity not found"))?;
        if provider_reports_revoked {
            record.state = crate::ExternalIdentityState::Error;
            self.save(coll::EXTERNAL_IDS, &record.id.to_hex(), &record)?;
            self.emit(
                crate::Id(0),
                "sync.stop_requested",
                Some(record.user_id),
                serde_json::json!({ "external_identity_id": record.id.to_hex() }),
            )?;
        }
        Ok(record)
    }

    // -------------------------------------------------- item substrate

    /// Item types registered in M1. Later milestones register their
    /// own types against the same substrate.
    pub fn known_item_types() -> &'static [&'static str] {
        &[
            "File",
            "Document",
            "Task",
            "Project",
            "Company",
            "Contact",
            "Database",
            "DatabaseRow",
            "Canvas",
            "CallRecord",
            "Conversation",
            "Message",
            "MailThread",
            "MailDraft",
            "CalendarEvent",
            "BookingLink",
            "Opportunity",
            "ImportBatch",
            "WorkspaceExport",
        ]
    }

    pub fn create_item(
        &self,
        ctx: &ActorContext,
        item_type: &str,
        title: &str,
    ) -> DomainResult<crate::Item> {
        if !Self::known_item_types().contains(&item_type) {
            return Err(DomainError::validation(format!(
                "unregistered item type: {item_type}"
            )));
        }
        let now = self.now();
        let item = crate::Item {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            item_type: item_type.to_string(),
            owner_id: ctx.user_id,
            title: title.to_string(),
            created_at: now,
            updated_at: now,
            deleted: false,
        };
        self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        self.emit(
            ctx.workspace_id,
            "item.created",
            Some(ctx.user_id),
            serde_json::json!({
                "item_id": item.id.to_hex(),
                "item_type": item.item_type,
            }),
        )?;
        Ok(item)
    }

    pub fn item_by_id(&self, id: crate::Id) -> DomainResult<Option<crate::Item>> {
        self.load(coll::ITEMS, &id.to_hex())
    }

    pub fn require_item(&self, id: crate::Id) -> DomainResult<crate::Item> {
        self.item_by_id(id)?
            .ok_or_else(|| DomainError::not_found("item not found"))
    }

    pub fn items_in_workspace(&self, workspace_id: crate::Id) -> DomainResult<Vec<crate::Item>> {
        let all: Vec<crate::Item> = self.scan(coll::ITEMS, "")?;
        Ok(all
            .into_iter()
            .filter(|i| i.workspace_id == workspace_id)
            .collect())
    }

    /// Rename an item (its current label). Mention rendering resolves
    /// labels at read time, so a rename is visible everywhere at once.
    pub fn rename_item(&self, item: &mut crate::Item, new_title: &str) -> DomainResult<()> {
        item.title = new_title.to_string();
        item.updated_at = self.now();
        self.save(coll::ITEMS, &item.id.to_hex(), item)
    }
}

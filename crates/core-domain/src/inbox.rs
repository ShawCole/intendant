//! WP7 — The Unified Inbox (specification pass S05).
//!
//! One entry per (member, target), carrying the set of live
//! reasons that make the target attention-worthy for that member.
//! Triage state is exactly Pending, Done, or Snoozed; Seen is held
//! strictly separate. Classification is per-member: the member's
//! rules decide at creation (address rule over domain rule); for
//! mail, the automatic classification layer then applies under the
//! member's sensitivity setting (M3, ledger entry 130); everything
//! else takes the Signal default.
//!
//! Entries arise only through declared qualifying events. In this
//! milestone the live producers are Share (direct grants, from the
//! permission service's events) and Mention (comment-context
//! person references, from the linking service's events); the
//! engine and the full reason vocabulary are in place for the
//! remaining producers as their subsystems land. Wake evaluation
//! is lazy at read: a snoozed entry whose wake time has passed is
//! Pending in every read, whether or not the promoter has run.

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxView {
    Default,
    Signal,
    Noise,
    Snoozed,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriageOutcome {
    Applied,
    /// The entry's target no longer exists; the entry has been
    /// removed. A terminal no-op, not an error.
    AlreadyGone,
}

fn entry_key(member_id: crate::Id, target_item_id: crate::Id) -> String {
    format!("{}:{}", member_id.to_hex(), target_item_id.to_hex())
}

impl<S: Store> Domain<S> {
    // --------------------------------------------------------- intake

    /// The intake pipeline: record one qualifying event for one
    /// member on one target. No entry is created for a member who
    /// cannot open the target. Aggregation, resurrection, and
    /// snooze-waking follow the pass's rules.
    pub fn raise_inbox_entry(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        target_item_id: crate::Id,
        reason: crate::InboxReason,
        source_key: &str,
        event_seq: u64,
    ) -> DomainResult<Option<crate::InboxEntry>> {
        let _guard = self.write_guard();
        self.raise_inbox_entry_locked(
            workspace_id,
            member_id,
            target_item_id,
            reason,
            source_key,
            event_seq,
            None,
        )
    }

    /// Mail intake: the classification is computed by the caller
    /// through `classify_mail_for` (rules first, then the automatic
    /// layer under the member's sensitivity setting) and passed in,
    /// so the entry is born with its final classification.
    #[allow(clippy::too_many_arguments)]
    pub fn raise_mail_entry(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        target_item_id: crate::Id,
        reason: crate::InboxReason,
        source_key: &str,
        event_seq: u64,
        classification: crate::Classification,
    ) -> DomainResult<Option<crate::InboxEntry>> {
        let _guard = self.write_guard();
        self.raise_inbox_entry_locked(
            workspace_id,
            member_id,
            target_item_id,
            reason,
            source_key,
            event_seq,
            Some(classification),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn raise_inbox_entry_locked(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        target_item_id: crate::Id,
        reason: crate::InboxReason,
        source_key: &str,
        event_seq: u64,
        classification_override: Option<crate::Classification>,
    ) -> DomainResult<Option<crate::InboxEntry>> {
        let item = match self.item_by_id(target_item_id)? {
            Some(item) if item.workspace_id == workspace_id && !item.deleted => item,
            _ => return Ok(None),
        };
        // Intake checks access: no entry for a member who cannot
        // open the target, and the event is not queued for later.
        if self.access_level_for(member_id, &item)?.is_none() {
            return Ok(None);
        }
        let key = entry_key(member_id, target_item_id);
        let existing: Option<crate::InboxEntry> = self.load(coll::INBOX, &key)?;
        let now = self.now();
        let instance = crate::ReasonInstance {
            reason,
            at: now,
            event_seq,
            live: true,
        };
        let entry = match existing {
            Some(mut entry) => {
                entry.reasons.push(instance);
                entry.activity_at = now;
                match entry.triage {
                    crate::TriageState::Done => {
                        // Resurrection.
                        entry.triage = crate::TriageState::Pending;
                        entry.seen = crate::SeenState::Unseen;
                        entry.handled_at = None;
                    }
                    crate::TriageState::Snoozed => {
                        // Only a direct mention wakes a snoozed
                        // entry early.
                        if reason == crate::InboxReason::Mention {
                            entry.triage = crate::TriageState::Pending;
                            entry.snooze_wake_at = None;
                            entry.seen = crate::SeenState::Unseen;
                        }
                    }
                    crate::TriageState::Pending => {
                        entry.seen = crate::SeenState::Unseen;
                    }
                }
                entry
            }
            None => crate::InboxEntry {
                id: self.new_id(),
                workspace_id,
                member_id,
                target_item_id,
                reasons: vec![instance],
                triage: crate::TriageState::Pending,
                seen: crate::SeenState::Unseen,
                snooze_wake_at: None,
                classification: match classification_override {
                    Some(classification) => classification,
                    None => self.classify_for(workspace_id, member_id, source_key)?,
                },
                handled_at: None,
                activity_at: now,
                source_key: source_key.to_string(),
                created_at: now,
            },
        };
        self.save(coll::INBOX, &key, &entry)?;
        self.emit(
            workspace_id,
            "inbox.entry_raised",
            None,
            serde_json::json!({
                "member_id": member_id.to_hex(),
                "target_item_id": target_item_id.to_hex(),
                "reason": format!("{reason:?}"),
            }),
        )?;
        Ok(Some(entry))
    }

    /// Resolve one live reason on an entry (the underlying work
    /// resolved it). When the last live reason resolves, the entry
    /// becomes Done as system-caused.
    pub fn resolve_inbox_reason(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        target_item_id: crate::Id,
        reason: crate::InboxReason,
        event_seq: Option<u64>,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let key = entry_key(member_id, target_item_id);
        let entry: Option<crate::InboxEntry> = self.load(coll::INBOX, &key)?;
        let Some(mut entry) = entry else {
            return Ok(());
        };
        let mut changed = false;
        for instance in entry.reasons.iter_mut() {
            if instance.live
                && instance.reason == reason
                && event_seq
                    .map(|seq| seq == instance.event_seq)
                    .unwrap_or(true)
            {
                instance.live = false;
                changed = true;
            }
        }
        if !changed {
            return Ok(());
        }
        if entry.reasons.iter().all(|r| !r.live) && entry.triage == crate::TriageState::Pending {
            entry.triage = crate::TriageState::Done;
            entry.handled_at = Some(self.now());
            self.emit(
                workspace_id,
                "inbox.entry_done",
                None,
                serde_json::json!({
                    "member_id": member_id.to_hex(),
                    "target_item_id": target_item_id.to_hex(),
                    "system_caused": true,
                }),
            )?;
        }
        self.save(coll::INBOX, &key, &entry)?;
        Ok(())
    }

    /// Consume the domain event log for one workspace and apply
    /// the declared M1 producer mappings: direct grants raise
    /// Share entries, grant revocations resolve them, comment
    /// mentions raise Mention entries, and mention-occurrence
    /// removals resolve them. Returns the number of events
    /// processed. The cursor is per workspace.
    pub fn pump_inbox_events(&self, workspace_id: crate::Id) -> DomainResult<usize> {
        let _guard = self.write_guard();
        let cursor_key = format!("inbox_cursor:{}", workspace_id.to_hex());
        let cursor: u64 = self.load("counters", &cursor_key)?.unwrap_or(0);
        let events = self.events_since(cursor)?;
        let mut max_seq = cursor;
        let mut processed = 0;
        for event in &events {
            if event.seq > max_seq {
                max_seq = event.seq;
            }
            if event.workspace_id != workspace_id {
                continue;
            }
            processed += 1;
            match event.kind.as_str() {
                "access.granted" => {
                    if let (Some(item_id), Some(grantee)) = (
                        event
                            .data
                            .get("item_id")
                            .and_then(|v| v.as_str())
                            .and_then(crate::Id::parse),
                        event
                            .data
                            .get("grantee_user")
                            .and_then(|v| v.as_str())
                            .and_then(crate::Id::parse),
                    ) {
                        if Some(grantee) != event.actor_id {
                            let source_key = event.actor_id.map(|a| a.to_hex()).unwrap_or_default();
                            self.raise_inbox_entry_locked(
                                workspace_id,
                                grantee,
                                item_id,
                                crate::InboxReason::Share,
                                &source_key,
                                event.seq,
                                None,
                            )?;
                        }
                    }
                }
                "access.revoked" => {
                    // No pump action: revocation is enforced at
                    // read, where the entry stops being listable
                    // and stops counting, continuously. If access
                    // returns through a new grant, that grant's own
                    // event raises or aggregates the entry again.
                }
                "mention.created" => {
                    let context = event
                        .data
                        .get("context")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let target = event
                        .data
                        .get("target")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    // Body mentions produce no entry; comment
                    // mentions do, for a member who can open the
                    // source.
                    if context == "Comment" {
                        if let Some(member_hex) = target.strip_prefix("member:") {
                            if let (Some(member_id), Some(source_id)) = (
                                crate::Id::parse(member_hex),
                                event
                                    .data
                                    .get("source_item_id")
                                    .and_then(|v| v.as_str())
                                    .and_then(crate::Id::parse),
                            ) {
                                if Some(member_id) != event.actor_id {
                                    let source_key =
                                        event.actor_id.map(|a| a.to_hex()).unwrap_or_default();
                                    self.raise_inbox_entry_locked(
                                        workspace_id,
                                        member_id,
                                        source_id,
                                        crate::InboxReason::Mention,
                                        &source_key,
                                        event.seq,
                                        None,
                                    )?;
                                }
                            }
                        }
                    }
                }
                "occurrence.removed" => {
                    if let Some(link_id) = event
                        .data
                        .get("link_id")
                        .and_then(|v| v.as_str())
                        .and_then(crate::Id::parse)
                    {
                        if let Some(link) =
                            self.load::<crate::Link>(coll::LINKS, &link_id.to_hex())?
                        {
                            if let (
                                crate::Endpoint::Item(source_id),
                                crate::Endpoint::Member(member_id),
                            ) = (link.source, link.target)
                            {
                                self.resolve_inbox_reason_locked(
                                    workspace_id,
                                    member_id,
                                    source_id,
                                    crate::InboxReason::Mention,
                                    None,
                                )?;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.save("counters", &cursor_key, &max_seq)?;
        Ok(processed)
    }

    fn resolve_inbox_reason_locked(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        target_item_id: crate::Id,
        reason: crate::InboxReason,
        event_seq: Option<u64>,
    ) -> DomainResult<()> {
        let key = entry_key(member_id, target_item_id);
        let entry: Option<crate::InboxEntry> = self.load(coll::INBOX, &key)?;
        let Some(mut entry) = entry else {
            return Ok(());
        };
        let mut changed = false;
        for instance in entry.reasons.iter_mut() {
            if instance.live
                && instance.reason == reason
                && event_seq
                    .map(|seq| seq == instance.event_seq)
                    .unwrap_or(true)
            {
                instance.live = false;
                changed = true;
            }
        }
        if !changed {
            return Ok(());
        }
        if entry.reasons.iter().all(|r| !r.live) && entry.triage == crate::TriageState::Pending {
            entry.triage = crate::TriageState::Done;
            entry.handled_at = Some(self.now());
            self.emit(
                workspace_id,
                "inbox.entry_done",
                None,
                serde_json::json!({
                    "member_id": member_id.to_hex(),
                    "target_item_id": target_item_id.to_hex(),
                    "system_caused": true,
                }),
            )?;
        }
        self.save(coll::INBOX, &key, &entry)?;
        Ok(())
    }

    // -------------------------------------------------- classification

    /// Classification at entry creation: the member's address rule
    /// beats their domain rule; no rule means the Signal default.
    fn classify_for(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        source_key: &str,
    ) -> DomainResult<crate::Classification> {
        Ok(self
            .rule_classification(workspace_id, member_id, source_key)?
            .unwrap_or(crate::Classification::Signal))
    }

    /// The rule layer alone: Some(classification) when one of the
    /// member's Classification Rules matches (address over domain),
    /// None when no rule speaks — the case where the automatic
    /// layer may apply for mail.
    fn rule_classification(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        source_key: &str,
    ) -> DomainResult<Option<crate::Classification>> {
        let rules: Vec<crate::ClassificationRule> = self.scan(coll::INBOX_RULES, "")?;
        let mut domain_rule: Option<crate::Classification> = None;
        let domain = source_key.rsplit_once('@').map(|(_, d)| d.to_lowercase());
        for rule in rules {
            if rule.workspace_id != workspace_id || rule.member_id != member_id {
                continue;
            }
            match rule.kind {
                crate::RuleKind::Address => {
                    if rule.pattern == source_key.to_lowercase() {
                        return Ok(Some(rule.effect));
                    }
                }
                crate::RuleKind::Domain => {
                    if Some(&rule.pattern) == domain.as_ref() {
                        domain_rule = Some(rule.effect);
                    }
                }
            }
        }
        Ok(domain_rule)
    }

    pub fn create_classification_rule(
        &self,
        ctx: &ActorContext,
        kind: crate::RuleKind,
        pattern: &str,
        effect: crate::Classification,
    ) -> DomainResult<crate::ClassificationRule> {
        let _guard = self.write_guard();
        let pattern = pattern.trim().to_lowercase();
        match kind {
            crate::RuleKind::Address => {
                if !pattern.contains('@') || pattern.starts_with('@') {
                    return Err(DomainError::validation(
                        "an address rule needs a full address",
                    ));
                }
            }
            crate::RuleKind::Domain => {
                if pattern.is_empty() || pattern.contains('@') || !pattern.contains('.') {
                    return Err(DomainError::validation("a domain rule needs a domain"));
                }
            }
        }
        // Idempotent per (member, kind, pattern): re-creating the
        // same rule returns it, with the effect as now stated.
        let existing: Vec<crate::ClassificationRule> = self.scan(coll::INBOX_RULES, "")?;
        if let Some(mut rule) = existing.into_iter().find(|r| {
            r.workspace_id == ctx.workspace_id
                && r.member_id == ctx.user_id
                && r.kind == kind
                && r.pattern == pattern
        }) {
            rule.effect = effect;
            self.save(coll::INBOX_RULES, &rule.id.to_hex(), &rule)?;
            return Ok(rule);
        }
        let rule = crate::ClassificationRule {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            member_id: ctx.user_id,
            kind,
            pattern,
            effect,
            created_at: self.now(),
        };
        self.save(coll::INBOX_RULES, &rule.id.to_hex(), &rule)?;
        self.emit(
            ctx.workspace_id,
            "inbox.rule_created",
            Some(ctx.user_id),
            serde_json::json!({ "rule_id": rule.id.to_hex() }),
        )?;
        Ok(rule)
    }

    pub fn list_classification_rules(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<Vec<crate::ClassificationRule>> {
        let all: Vec<crate::ClassificationRule> = self.scan(coll::INBOX_RULES, "")?;
        Ok(all
            .into_iter()
            .filter(|r| r.workspace_id == ctx.workspace_id && r.member_id == ctx.user_id)
            .collect())
    }

    pub fn delete_classification_rule(
        &self,
        ctx: &ActorContext,
        rule_id: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let rule: crate::ClassificationRule = self
            .load(coll::INBOX_RULES, &rule_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("rule not found"))?;
        if rule.workspace_id != ctx.workspace_id || rule.member_id != ctx.user_id {
            return Err(DomainError::not_found("rule not found"));
        }
        self.delete_record(coll::INBOX_RULES, &rule_id.to_hex())?;
        Ok(())
    }

    // --------------------------------------------------------- reading

    /// Lazy wake promotion: a snoozed entry whose wake time has
    /// passed is Pending in every read. The transition is persisted
    /// when first observed.
    fn promote_wakes(&self, ctx: &ActorContext) -> DomainResult<()> {
        let entries: Vec<crate::InboxEntry> = self.scan(coll::INBOX, "")?;
        let now = self.now();
        for mut entry in entries {
            if entry.workspace_id == ctx.workspace_id
                && entry.member_id == ctx.user_id
                && entry.triage == crate::TriageState::Snoozed
                && entry.snooze_wake_at.map(|w| w <= now).unwrap_or(false)
            {
                entry.triage = crate::TriageState::Pending;
                entry.snooze_wake_at = None;
                self.save(
                    coll::INBOX,
                    &entry_key(entry.member_id, entry.target_item_id),
                    &entry,
                )?;
                self.emit(
                    ctx.workspace_id,
                    "inbox.entry_woken",
                    None,
                    serde_json::json!({
                        "member_id": entry.member_id.to_hex(),
                        "target_item_id": entry.target_item_id.to_hex(),
                    }),
                )?;
            }
        }
        Ok(())
    }

    /// Whether the entry is listable for its member right now: the
    /// target exists, is not deleted, and is openable by the member.
    /// Evaluated continuously, not only at intake.
    fn entry_listable(&self, ctx: &ActorContext, entry: &crate::InboxEntry) -> DomainResult<bool> {
        match self.item_by_id(entry.target_item_id)? {
            Some(item) if !item.deleted && item.workspace_id == ctx.workspace_id => {
                Ok(self.access_level_for(ctx.user_id, &item)?.is_some())
            }
            _ => Ok(false),
        }
    }

    fn entries_for_view(
        &self,
        ctx: &ActorContext,
        view: InboxView,
        kind: Option<&str>,
    ) -> DomainResult<Vec<crate::InboxEntry>> {
        self.promote_wakes(ctx)?;
        let all: Vec<crate::InboxEntry> = self.scan(coll::INBOX, "")?;
        let mut out = Vec::new();
        for entry in all {
            if entry.workspace_id != ctx.workspace_id || entry.member_id != ctx.user_id {
                continue;
            }
            if !self.entry_listable(ctx, &entry)? {
                continue;
            }
            if let Some(kind) = kind {
                let item = self.item_by_id(entry.target_item_id)?;
                let matches_kind = item
                    .as_ref()
                    .map(|i| i.item_type.as_str() == kind)
                    .unwrap_or(false);
                if !matches_kind {
                    continue;
                }
            }
            let in_view = match view {
                InboxView::Default => entry.triage == crate::TriageState::Pending,
                InboxView::Signal => {
                    entry.triage == crate::TriageState::Pending
                        && entry.classification == crate::Classification::Signal
                }
                InboxView::Noise => {
                    entry.triage == crate::TriageState::Pending
                        && entry.classification == crate::Classification::Noise
                }
                InboxView::Snoozed => entry.triage == crate::TriageState::Snoozed,
                InboxView::Done => entry.triage == crate::TriageState::Done,
            };
            if in_view {
                out.push(entry);
            }
        }
        match view {
            InboxView::Default | InboxView::Signal | InboxView::Noise => {
                out.sort_by(|a, b| {
                    let band = |e: &crate::InboxEntry| match e.classification {
                        crate::Classification::Signal => 0,
                        crate::Classification::Noise => 1,
                    };
                    band(a)
                        .cmp(&band(b))
                        .then_with(|| b.activity_at.cmp(&a.activity_at))
                        .then_with(|| b.created_at.cmp(&a.created_at))
                        .then_with(|| a.target_item_id.cmp(&b.target_item_id))
                });
            }
            InboxView::Snoozed => {
                out.sort_by(|a, b| {
                    a.snooze_wake_at
                        .cmp(&b.snooze_wake_at)
                        .then_with(|| a.target_item_id.cmp(&b.target_item_id))
                });
            }
            InboxView::Done => {
                out.sort_by(|a, b| {
                    b.handled_at
                        .cmp(&a.handled_at)
                        .then_with(|| a.target_item_id.cmp(&b.target_item_id))
                });
            }
        }
        Ok(out)
    }

    /// One page of a view. Fifty entries per batch by default.
    pub fn list_inbox(
        &self,
        ctx: &ActorContext,
        view: InboxView,
        kind: Option<&str>,
        page: usize,
    ) -> DomainResult<Vec<crate::InboxEntry>> {
        let entries = self.entries_for_view(ctx, view, kind)?;
        let size = self.config.inbox_page_size;
        let start = page.saturating_mul(size);
        Ok(entries.into_iter().skip(start).take(size).collect())
    }

    /// Counts per view, computed over exactly the entries each
    /// view would list for this member at this moment.
    pub fn inbox_counts(&self, ctx: &ActorContext) -> DomainResult<Vec<(InboxView, usize)>> {
        Ok(vec![
            (
                InboxView::Default,
                self.entries_for_view(ctx, InboxView::Default, None)?.len(),
            ),
            (
                InboxView::Signal,
                self.entries_for_view(ctx, InboxView::Signal, None)?.len(),
            ),
            (
                InboxView::Noise,
                self.entries_for_view(ctx, InboxView::Noise, None)?.len(),
            ),
            (
                InboxView::Snoozed,
                self.entries_for_view(ctx, InboxView::Snoozed, None)?.len(),
            ),
            (
                InboxView::Done,
                self.entries_for_view(ctx, InboxView::Done, None)?.len(),
            ),
        ])
    }

    // ---------------------------------------------------------- triage

    fn own_entry(
        &self,
        ctx: &ActorContext,
        entry_id: crate::Id,
    ) -> DomainResult<Option<crate::InboxEntry>> {
        let all: Vec<crate::InboxEntry> = self.scan(coll::INBOX, "")?;
        Ok(all.into_iter().find(|e| {
            e.id == entry_id && e.workspace_id == ctx.workspace_id && e.member_id == ctx.user_id
        }))
    }

    /// Shared triage prelude: resolves the member's own entry, and
    /// handles the deleted-target case as a terminal no-op that
    /// removes the entry.
    fn triage_entry(
        &self,
        ctx: &ActorContext,
        entry_id: crate::Id,
    ) -> DomainResult<Result<crate::InboxEntry, TriageOutcome>> {
        let entry = self
            .own_entry(ctx, entry_id)?
            .ok_or_else(|| DomainError::not_found("entry not found"))?;
        match self.item_by_id(entry.target_item_id)? {
            Some(item) if !item.deleted => Ok(Ok(entry)),
            _ => {
                self.delete_record(
                    coll::INBOX,
                    &entry_key(entry.member_id, entry.target_item_id),
                )?;
                Ok(Err(TriageOutcome::AlreadyGone))
            }
        }
    }

    fn save_entry(&self, entry: &crate::InboxEntry) -> DomainResult<()> {
        self.save(
            coll::INBOX,
            &entry_key(entry.member_id, entry.target_item_id),
            entry,
        )
    }

    /// Open an entry: sets Seen, leaves Triage untouched, and
    /// returns the target item.
    pub fn open_inbox_entry(
        &self,
        ctx: &ActorContext,
        entry_id: crate::Id,
    ) -> DomainResult<crate::Item> {
        let _guard = self.write_guard();
        let mut entry = self
            .own_entry(ctx, entry_id)?
            .ok_or_else(|| DomainError::not_found("entry not found"))?;
        let item = self
            .item_by_id(entry.target_item_id)?
            .filter(|i| !i.deleted)
            .ok_or_else(|| DomainError::not_found("entry not found"))?;
        if self.access_level_for(ctx.user_id, &item)?.is_none() {
            return Err(DomainError::not_found("entry not found"));
        }
        entry.seen = crate::SeenState::Seen;
        self.save_entry(&entry)?;
        Ok(item)
    }

    pub fn mark_inbox_done(
        &self,
        ctx: &ActorContext,
        entry_id: crate::Id,
    ) -> DomainResult<TriageOutcome> {
        let _guard = self.write_guard();
        let mut entry = match self.triage_entry(ctx, entry_id)? {
            Ok(entry) => entry,
            Err(outcome) => return Ok(outcome),
        };
        entry.triage = crate::TriageState::Done;
        entry.handled_at = Some(self.now());
        entry.snooze_wake_at = None;
        self.save_entry(&entry)?;
        self.emit(
            ctx.workspace_id,
            "inbox.entry_done",
            Some(ctx.user_id),
            serde_json::json!({
                "member_id": ctx.user_id.to_hex(),
                "target_item_id": entry.target_item_id.to_hex(),
                "system_caused": false,
            }),
        )?;
        Ok(TriageOutcome::Applied)
    }

    /// Multi-select done: valid entries are applied, invalid ones
    /// reported individually — partial success with an explicit
    /// report, never silent.
    pub fn mark_inbox_done_many(
        &self,
        ctx: &ActorContext,
        entry_ids: &[crate::Id],
    ) -> Vec<(crate::Id, Result<TriageOutcome, String>)> {
        entry_ids
            .iter()
            .map(|id| {
                (
                    *id,
                    self.mark_inbox_done(ctx, *id)
                        .map_err(|e| e.message().to_string()),
                )
            })
            .collect()
    }

    pub fn snooze_inbox_entry(
        &self,
        ctx: &ActorContext,
        entry_id: crate::Id,
        wake_at: i64,
    ) -> DomainResult<TriageOutcome> {
        let _guard = self.write_guard();
        if wake_at <= self.now() {
            return Err(DomainError::validation(
                "snooze wake time must be in the future",
            ));
        }
        // No wake maximum: any future representable time is
        // accepted, including the last day of year 9999.
        let mut entry = match self.triage_entry(ctx, entry_id)? {
            Ok(entry) => entry,
            Err(outcome) => return Ok(outcome),
        };
        entry.triage = crate::TriageState::Snoozed;
        entry.snooze_wake_at = Some(wake_at);
        self.save_entry(&entry)?;
        self.emit(
            ctx.workspace_id,
            "inbox.entry_snoozed",
            Some(ctx.user_id),
            serde_json::json!({
                "member_id": ctx.user_id.to_hex(),
                "target_item_id": entry.target_item_id.to_hex(),
            }),
        )?;
        Ok(TriageOutcome::Applied)
    }

    pub fn unsnooze_inbox_entry(
        &self,
        ctx: &ActorContext,
        entry_id: crate::Id,
    ) -> DomainResult<TriageOutcome> {
        let _guard = self.write_guard();
        let mut entry = match self.triage_entry(ctx, entry_id)? {
            Ok(entry) => entry,
            Err(outcome) => return Ok(outcome),
        };
        entry.triage = crate::TriageState::Pending;
        entry.snooze_wake_at = None;
        self.save_entry(&entry)?;
        Ok(TriageOutcome::Applied)
    }

    pub fn reopen_inbox_entry(
        &self,
        ctx: &ActorContext,
        entry_id: crate::Id,
    ) -> DomainResult<TriageOutcome> {
        let _guard = self.write_guard();
        let mut entry = match self.triage_entry(ctx, entry_id)? {
            Ok(entry) => entry,
            Err(outcome) => return Ok(outcome),
        };
        entry.triage = crate::TriageState::Pending;
        entry.handled_at = None;
        entry.snooze_wake_at = None;
        self.save_entry(&entry)?;
        self.emit(
            ctx.workspace_id,
            "inbox.entry_reopened",
            Some(ctx.user_id),
            serde_json::json!({
                "member_id": ctx.user_id.to_hex(),
                "target_item_id": entry.target_item_id.to_hex(),
            }),
        )?;
        Ok(TriageOutcome::Applied)
    }

    /// Flip an entry's classification. Reclassifying to the
    /// classification already held is an idempotent no-op. When
    /// `with_rule` is set and the entry's source is address-shaped,
    /// a classification rule for that source is created in the
    /// same act, applying to future entries only.
    pub fn reclassify_inbox_entry(
        &self,
        ctx: &ActorContext,
        entry_id: crate::Id,
        classification: crate::Classification,
        with_rule: bool,
    ) -> DomainResult<TriageOutcome> {
        let _guard = self.write_guard();
        let mut entry = match self.triage_entry(ctx, entry_id)? {
            Ok(entry) => entry,
            Err(outcome) => return Ok(outcome),
        };
        if entry.classification == classification {
            return Ok(TriageOutcome::Applied);
        }
        entry.classification = classification;
        self.save_entry(&entry)?;
        self.emit(
            ctx.workspace_id,
            "inbox.entry_reclassified",
            Some(ctx.user_id),
            serde_json::json!({
                "member_id": ctx.user_id.to_hex(),
                "target_item_id": entry.target_item_id.to_hex(),
            }),
        )?;
        if with_rule && entry.source_key.contains('@') {
            self.create_classification_rule_locked(
                ctx,
                crate::RuleKind::Address,
                &entry.source_key.clone(),
                classification,
            )?;
        }
        Ok(TriageOutcome::Applied)
    }

    fn create_classification_rule_locked(
        &self,
        ctx: &ActorContext,
        kind: crate::RuleKind,
        pattern: &str,
        effect: crate::Classification,
    ) -> DomainResult<crate::ClassificationRule> {
        let pattern = pattern.trim().to_lowercase();
        let existing: Vec<crate::ClassificationRule> = self.scan(coll::INBOX_RULES, "")?;
        if let Some(mut rule) = existing.into_iter().find(|r| {
            r.workspace_id == ctx.workspace_id
                && r.member_id == ctx.user_id
                && r.kind == kind
                && r.pattern == pattern
        }) {
            rule.effect = effect;
            self.save(coll::INBOX_RULES, &rule.id.to_hex(), &rule)?;
            return Ok(rule);
        }
        let rule = crate::ClassificationRule {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            member_id: ctx.user_id,
            kind,
            pattern,
            effect,
            created_at: self.now(),
        };
        self.save(coll::INBOX_RULES, &rule.id.to_hex(), &rule)?;
        Ok(rule)
    }
    // ------------------------------------- M3: automatic mail classification

    /// The member's mail classification sensitivity (their own
    /// setting; default Conservative, ledger entry 130).
    pub fn mail_classification_sensitivity(
        &self,
        ctx: &ActorContext,
    ) -> DomainResult<ClassificationSensitivity> {
        let key = entry_key(ctx.user_id, ctx.workspace_id);
        let stored: Option<ClassificationSensitivity> = self.load(coll::INBOX_SETTINGS, &key)?;
        Ok(stored.unwrap_or_default())
    }

    /// Set the member's own sensitivity. Prospective only: entries
    /// already classified keep their classification.
    pub fn set_mail_classification_sensitivity(
        &self,
        ctx: &ActorContext,
        sensitivity: ClassificationSensitivity,
    ) -> DomainResult<ClassificationSensitivity> {
        let _guard = self.write_guard();
        let key = entry_key(ctx.user_id, ctx.workspace_id);
        self.save(coll::INBOX_SETTINGS, &key, &sensitivity)?;
        Ok(sensitivity)
    }

    /// Sensitivity for an arbitrary member (mail intake classifies
    /// for the entry's owner, who is not always the actor).
    pub fn mail_sensitivity_for(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
    ) -> DomainResult<ClassificationSensitivity> {
        let key = entry_key(member_id, workspace_id);
        let stored: Option<ClassificationSensitivity> = self.load(coll::INBOX_SETTINGS, &key)?;
        Ok(stored.unwrap_or_default())
    }

    /// The full mail classification decision for one entry owner:
    /// Classification Rules first (address over domain); the
    /// automatic layer only when no rule matches; provider
    /// importance markings play no part. Any failure of the
    /// automatic layer defaults to Signal (the caller treats an
    /// error here as Signal as well).
    pub fn classify_mail_for(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        source_key: &str,
        signals: &MailSignals,
    ) -> DomainResult<crate::Classification> {
        if let Some(classification) =
            self.rule_classification(workspace_id, member_id, source_key)?
        {
            return Ok(classification);
        }
        let sensitivity = self.mail_sensitivity_for(workspace_id, member_id)?;
        Ok(automatic_mail_classification(sensitivity, signals))
    }

    // ------------------------------------- M3: shared-inbox collective ops

    /// Mark one member's entry on a target Done (shared-inbox
    /// collective triage acts on every handler's entry).
    pub fn mark_done_for_member(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        target_item_id: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let key = entry_key(member_id, target_item_id);
        if let Some(mut entry) = self.load::<crate::InboxEntry>(coll::INBOX, &key)? {
            if entry.workspace_id == workspace_id {
                entry.triage = crate::TriageState::Done;
                entry.handled_at = Some(self.now());
                self.save(coll::INBOX, &key, &entry)?;
            }
        }
        Ok(())
    }

    /// Mark one member's entry on a target Seen (collective Seen
    /// for shared inboxes).
    pub fn mark_seen_for_member(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        target_item_id: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let key = entry_key(member_id, target_item_id);
        if let Some(mut entry) = self.load::<crate::InboxEntry>(coll::INBOX, &key)? {
            if entry.workspace_id == workspace_id {
                entry.seen = crate::SeenState::Seen;
                self.save(coll::INBOX, &key, &entry)?;
            }
        }
        Ok(())
    }

    /// Remove one member's entry on a target entirely (a handler
    /// leaving a shared inbox keeps no entries for its threads).
    pub fn remove_entry_for_member(
        &self,
        workspace_id: crate::Id,
        member_id: crate::Id,
        target_item_id: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let key = entry_key(member_id, target_item_id);
        if let Some(entry) = self.load::<crate::InboxEntry>(coll::INBOX, &key)? {
            if entry.workspace_id == workspace_id {
                self.delete_record(coll::INBOX, &key)?;
            }
        }
        Ok(())
    }
}

/// One member's mail classification sensitivity: the sliding scale
/// of ledger entry 130. Three positions; the default is
/// Conservative.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../../apps/ui/src/api-types.ts",
        rename_all = "snake_case"
    )
)]
pub enum ClassificationSensitivity {
    /// No automatic classification: everything is Signal unless a
    /// Classification Rule says otherwise.
    Off,
    /// Only high-confidence bulk classes are Noise.
    #[default]
    Conservative,
    /// Bulk classes plus low-priority automated traffic are Noise.
    Aggressive,
}

/// The deterministic signal set the automatic classification layer
/// reads. Computed from the message's source and content class by
/// the mail subsystem; carries no provider importance marking.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MailSignals {
    /// Bulk sending signals (bulk headers, list machinery).
    pub bulk: bool,
    /// Newsletter / mailing-list content.
    pub newsletter: bool,
    /// Receipt or invoice from a bulk sender.
    pub receipt: bool,
    /// Promotional content.
    pub promotion: bool,
    /// Any automated (non-human) sender.
    pub automated: bool,
    /// Low-priority automated classes beyond the bulk set:
    /// delivery/shipping updates, system and calendar
    /// notifications, social digests, statements.
    pub low_priority_automated: bool,
    /// A directed request or question addressed to the member.
    pub directed: bool,
    /// A reply within a human thread.
    pub human_reply: bool,
}

/// The automatic classification layer as a pure function
/// (entry 130): directed and human-thread traffic is always
/// Signal; Off classifies nothing; Conservative takes only the
/// high-confidence bulk classes; Aggressive adds low-priority
/// automated traffic. Ambiguity resolves to Signal.
pub fn automatic_mail_classification(
    sensitivity: ClassificationSensitivity,
    signals: &MailSignals,
) -> crate::Classification {
    if signals.directed || signals.human_reply {
        return crate::Classification::Signal;
    }
    match sensitivity {
        ClassificationSensitivity::Off => crate::Classification::Signal,
        ClassificationSensitivity::Conservative => {
            if signals.bulk || signals.newsletter || signals.receipt || signals.promotion {
                crate::Classification::Noise
            } else {
                crate::Classification::Signal
            }
        }
        ClassificationSensitivity::Aggressive => {
            if signals.bulk
                || signals.newsletter
                || signals.receipt
                || signals.promotion
                || signals.low_priority_automated
                || signals.automated
            {
                crate::Classification::Noise
            } else {
                crate::Classification::Signal
            }
        }
    }
}

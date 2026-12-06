//! WP3 — The linking graph (specification pass S03).
//!
//! A Link is one stored bidirectional association, visible from both
//! ends. It lives while at least one backing occurrence or structural
//! record is live. Links never grant access by themselves; sharing
//! derivation belongs to S02, and the placements created through the
//! space flow here are S02 records whose lifetime this module binds
//! to the structural link that created them.

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;

#[derive(Debug, Clone)]
pub struct BacklinkView {
    pub link: crate::Link,
    pub source_item: Option<crate::Item>,
    pub source_label: String,
    pub latest_occurrence_at: i64,
}

#[derive(Debug, Clone)]
pub struct MentionView {
    /// The target's current label at read time; None when the target
    /// is gone, in which case at most its type is named.
    pub label: Option<String>,
    pub item_type: Option<String>,
    pub openable: bool,
    pub broken: bool,
}

fn endpoint_key(endpoint: &crate::Endpoint) -> String {
    match endpoint {
        crate::Endpoint::Item(id) => format!("item:{}", id.to_hex()),
        crate::Endpoint::Member(id) => format!("member:{}", id.to_hex()),
        crate::Endpoint::Space(id) => format!("space:{}", id.to_hex()),
        crate::Endpoint::Date(ts) => format!("date:{ts}"),
    }
}

impl<S: Store> Domain<S> {
    fn validate_endpoint(
        &self,
        ctx: &ActorContext,
        endpoint: &crate::Endpoint,
    ) -> DomainResult<()> {
        match endpoint {
            crate::Endpoint::Item(id) => {
                let item = self.require_item(*id)?;
                if item.workspace_id != ctx.workspace_id {
                    return Err(DomainError::validation(
                        "cross-workspace links are not created",
                    ));
                }
                Ok(())
            }
            crate::Endpoint::Space(id) => {
                let space = self
                    .space_by_id(*id)?
                    .ok_or_else(|| DomainError::not_found("space not found"))?;
                if space.workspace_id != ctx.workspace_id {
                    return Err(DomainError::validation(
                        "cross-workspace links are not created",
                    ));
                }
                Ok(())
            }
            crate::Endpoint::Member(id) => {
                if self.active_membership(ctx.workspace_id, *id)?.is_none() {
                    return Err(DomainError::validation(
                        "person reference target is not a workspace member",
                    ));
                }
                Ok(())
            }
            crate::Endpoint::Date(_) => Ok(()),
        }
    }

    fn find_link(
        &self,
        workspace_id: crate::Id,
        kind: crate::LinkKind,
        source: &crate::Endpoint,
        target: &crate::Endpoint,
    ) -> DomainResult<Option<crate::Link>> {
        let links: Vec<crate::Link> = self.scan(coll::LINKS, "")?;
        Ok(links.into_iter().find(|l| {
            l.workspace_id == workspace_id
                && l.kind == kind
                && &l.source == source
                && &l.target == target
                && l.state != crate::LinkState::Ended
        }))
    }

    fn live_occurrences(&self, link_id: crate::Id) -> DomainResult<Vec<crate::Occurrence>> {
        let all: Vec<crate::Occurrence> = self.scan(coll::OCCURRENCES, "")?;
        Ok(all
            .into_iter()
            .filter(|o| o.link_id == link_id && o.state == crate::LinkState::Live)
            .collect())
    }

    /// After a backing change, settle a link's state: it ends when
    /// nothing backs it, and ending it removes any space placement
    /// whose lifetime was bound to it.
    fn settle_link(&self, link: &mut crate::Link) -> DomainResult<()> {
        if link.state == crate::LinkState::Broken {
            self.save(coll::LINKS, &link.id.to_hex(), link)?;
            return Ok(());
        }
        let live = self.live_occurrences(link.id)?;
        if live.is_empty() && link.structural_backing == 0 {
            link.state = crate::LinkState::Ended;
            self.save(coll::LINKS, &link.id.to_hex(), link)?;
            self.emit(
                link.workspace_id,
                "link.ended",
                None,
                serde_json::json!({ "link_id": link.id.to_hex() }),
            )?;
            // Placements bound to this link end with it.
            let bindings: Vec<(String, String)> = self
                .store
                .scan_prefix("space_item_links", "")?
                .into_iter()
                .map(|(k, v)| (k, String::from_utf8_lossy(&v).to_string()))
                .collect();
            for (key, bound) in bindings {
                if bound == link.id.to_hex() {
                    let mut parts = key.splitn(2, ':');
                    let space_hex = parts.next().unwrap_or("");
                    let item_hex = parts.next().unwrap_or("");
                    self.delete_record(coll::SPACE_ITEMS, &format!("{space_hex}:{item_hex}"))?;
                    self.delete_record("space_item_links", &key)?;
                }
            }
        } else {
            link.state = crate::LinkState::Live;
            self.save(coll::LINKS, &link.id.to_hex(), link)?;
        }
        Ok(())
    }

    // ------------------------------------------------------ mentions

    /// Add a mention occurrence: an anchor in the source Item's
    /// content pointing at a target. Mentions of one target from one
    /// source aggregate into a single Link.
    pub fn add_mention(
        &self,
        ctx: &ActorContext,
        source_item_id: crate::Id,
        target: crate::Endpoint,
        anchor: &str,
        context: crate::AnchorContext,
    ) -> DomainResult<(crate::Link, crate::Occurrence)> {
        let _guard = self.write_guard();
        let source_item = self.require_item(source_item_id)?;
        if source_item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("item not found"));
        }
        // The mentioner must be able to open the source.
        self.require_level(ctx, source_item_id, crate::AccessLevel::Commenter)?;
        self.validate_endpoint(ctx, &target)?;
        if let crate::Endpoint::Item(target_id) = target {
            let target_item = self.require_item(target_id)?;
            if target_item.deleted {
                return Err(DomainError::validation("cannot mention a deleted item"));
            }
        }
        let source = crate::Endpoint::Item(source_item_id);
        let mut link =
            match self.find_link(ctx.workspace_id, crate::LinkKind::Mention, &source, &target)? {
                Some(link) => link,
                None => {
                    let link = crate::Link {
                        id: self.new_id(),
                        workspace_id: ctx.workspace_id,
                        kind: crate::LinkKind::Mention,
                        source,
                        target,
                        state: crate::LinkState::Live,
                        structural_backing: 0,
                        created_at: self.now(),
                    };
                    self.save(coll::LINKS, &link.id.to_hex(), &link)?;
                    self.emit(
                        ctx.workspace_id,
                        "link.created",
                        Some(ctx.user_id),
                        serde_json::json!({ "link_id": link.id.to_hex(), "kind": "Mention" }),
                    )?;
                    link
                }
            };
        if link.state == crate::LinkState::Ended {
            link.state = crate::LinkState::Live;
            self.save(coll::LINKS, &link.id.to_hex(), &link)?;
        }
        let occurrence = crate::Occurrence {
            id: self.new_id(),
            link_id: link.id,
            source_item_id,
            anchor: anchor.to_string(),
            context,
            state: crate::LinkState::Live,
            created_at: self.now(),
        };
        self.save(coll::OCCURRENCES, &occurrence.id.to_hex(), &occurrence)?;
        self.emit(
            ctx.workspace_id,
            "mention.created",
            Some(ctx.user_id),
            serde_json::json!({
                "link_id": link.id.to_hex(),
                "occurrence_id": occurrence.id.to_hex(),
                "source_item_id": source_item_id.to_hex(),
                "target": endpoint_key(&target),
                "context": format!("{context:?}"),
            }),
        )?;
        Ok((link, occurrence))
    }

    pub fn remove_occurrence(
        &self,
        ctx: &ActorContext,
        occurrence_id: crate::Id,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut occurrence: crate::Occurrence = self
            .load(coll::OCCURRENCES, &occurrence_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("occurrence not found"))?;
        occurrence.state = crate::LinkState::Ended;
        self.save(coll::OCCURRENCES, &occurrence.id.to_hex(), &occurrence)?;
        self.emit(
            ctx.workspace_id,
            "occurrence.removed",
            Some(ctx.user_id),
            serde_json::json!({
                "occurrence_id": occurrence.id.to_hex(),
                "link_id": occurrence.link_id.to_hex(),
            }),
        )?;
        let mut link: crate::Link = self
            .load(coll::LINKS, &occurrence.link_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("link not found"))?;
        self.settle_link(&mut link)
    }

    // ---------------------------------------------------- structural

    /// Create or strengthen a structural link (attachment, embedding,
    /// space reference, and kin). Structural creation is atomic with
    /// its owning operation under the domain write lock.
    pub fn create_structural_link(
        &self,
        ctx: &ActorContext,
        kind: crate::LinkKind,
        source: crate::Endpoint,
        target: crate::Endpoint,
    ) -> DomainResult<crate::Link> {
        let _guard = self.write_guard();
        self.create_structural_link_locked(ctx, kind, source, target)
    }

    /// The structural-link write itself, for callers already
    /// holding the domain write lock.
    pub(crate) fn create_structural_link_locked(
        &self,
        ctx: &ActorContext,
        kind: crate::LinkKind,
        source: crate::Endpoint,
        target: crate::Endpoint,
    ) -> DomainResult<crate::Link> {
        self.validate_endpoint(ctx, &source)?;
        self.validate_endpoint(ctx, &target)?;
        let mut link = match self.find_link(ctx.workspace_id, kind, &source, &target)? {
            Some(link) => link,
            None => crate::Link {
                id: self.new_id(),
                workspace_id: ctx.workspace_id,
                kind,
                source,
                target,
                state: crate::LinkState::Live,
                structural_backing: 0,
                created_at: self.now(),
            },
        };
        link.structural_backing += 1;
        link.state = crate::LinkState::Live;
        self.save(coll::LINKS, &link.id.to_hex(), &link)?;
        self.emit(
            ctx.workspace_id,
            "structural.created",
            Some(ctx.user_id),
            serde_json::json!({
                "link_id": link.id.to_hex(),
                "kind": format!("{kind:?}"),
            }),
        )?;
        Ok(link)
    }

    /// Strengthen an existing link with a structural backing
    /// record (for example an embedding of the target inside the
    /// source content). The link then survives the removal of
    /// every mention occurrence.
    pub fn strengthen_link(
        &self,
        ctx: &ActorContext,
        link_id: crate::Id,
    ) -> DomainResult<crate::Link> {
        let _guard = self.write_guard();
        let mut link: crate::Link = self
            .load(coll::LINKS, &link_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("link not found"))?;
        if link.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("link not found"));
        }
        link.structural_backing += 1;
        link.state = crate::LinkState::Live;
        self.save(coll::LINKS, &link.id.to_hex(), &link)?;
        Ok(link)
    }

    pub fn clear_structural_link(
        &self,
        ctx: &ActorContext,
        kind: crate::LinkKind,
        source: crate::Endpoint,
        target: crate::Endpoint,
    ) -> DomainResult<()> {
        let _guard = self.write_guard();
        self.clear_structural_link_locked(ctx, kind, source, target)
    }

    /// The structural-link clearing itself, for callers already
    /// holding the domain write lock.
    pub(crate) fn clear_structural_link_locked(
        &self,
        ctx: &ActorContext,
        kind: crate::LinkKind,
        source: crate::Endpoint,
        target: crate::Endpoint,
    ) -> DomainResult<()> {
        if let Some(mut link) = self.find_link(ctx.workspace_id, kind, &source, &target)? {
            link.structural_backing = link.structural_backing.saturating_sub(1);
            self.emit(
                ctx.workspace_id,
                "structural.cleared",
                Some(ctx.user_id),
                serde_json::json!({ "link_id": link.id.to_hex() }),
            )?;
            self.settle_link(&mut link)?;
        }
        Ok(())
    }

    /// Place an Item into a space through the link flow: the S02
    /// placement is created and a structural Space Reference link is
    /// its backing; clearing the link ends the placement, and ending
    /// the placement's link ends sharing derived solely from it.
    pub fn link_item_into_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        item_id: crate::Id,
        level: crate::AccessLevel,
    ) -> DomainResult<crate::Link> {
        let link = self.create_structural_link(
            ctx,
            crate::LinkKind::SpaceReference,
            crate::Endpoint::Item(item_id),
            crate::Endpoint::Space(space_id),
        )?;
        self.place_item_in_space(ctx, space_id, item_id, level)?;
        self.save(
            "space_item_links",
            &format!("{}:{}", space_id.to_hex(), item_id.to_hex()),
            &link.id.to_hex(),
        )?;
        Ok(link)
    }

    pub fn unlink_item_from_space(
        &self,
        ctx: &ActorContext,
        space_id: crate::Id,
        item_id: crate::Id,
    ) -> DomainResult<()> {
        self.remove_item_from_space(ctx, space_id, item_id)?;
        self.delete_record(
            "space_item_links",
            &format!("{}:{}", space_id.to_hex(), item_id.to_hex()),
        )?;
        self.clear_structural_link(
            ctx,
            crate::LinkKind::SpaceReference,
            crate::Endpoint::Item(item_id),
            crate::Endpoint::Space(space_id),
        )
    }

    // ------------------------------------------------------- deletion

    /// Delete an Item (soft): inbound Links break and the source
    /// content is left unrewritten; the Item's own outbound Links end
    /// and it leaves targets' backlink lists; placements of the Item
    /// end with it.
    pub fn delete_item(&self, ctx: &ActorContext, item_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        self.delete_item_locked(ctx, item_id)
    }

    /// The item-deletion write itself, for callers already holding
    /// the domain write lock.
    pub(crate) fn delete_item_locked(
        &self,
        ctx: &ActorContext,
        item_id: crate::Id,
    ) -> DomainResult<()> {
        let mut item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("item not found"));
        }
        item.deleted = true;
        item.updated_at = self.now();
        self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        let links: Vec<crate::Link> = self.scan(coll::LINKS, "")?;
        for mut link in links {
            if link.workspace_id != ctx.workspace_id {
                continue;
            }
            if link.target == crate::Endpoint::Item(item_id) && link.state == crate::LinkState::Live
            {
                link.state = crate::LinkState::Broken;
                self.save(coll::LINKS, &link.id.to_hex(), &link)?;
                self.emit(
                    ctx.workspace_id,
                    "link.broken",
                    Some(ctx.user_id),
                    serde_json::json!({ "link_id": link.id.to_hex() }),
                )?;
            }
            if link.source == crate::Endpoint::Item(item_id) && link.state == crate::LinkState::Live
            {
                link.state = crate::LinkState::Ended;
                self.save(coll::LINKS, &link.id.to_hex(), &link)?;
            }
        }
        // Placements of the deleted item end.
        let placements: Vec<crate::SpaceItem> = self.scan(coll::SPACE_ITEMS, "")?;
        for placement in placements {
            if placement.item_id == item_id {
                self.delete_record(
                    coll::SPACE_ITEMS,
                    &format!(
                        "{}:{}",
                        placement.space_id.to_hex(),
                        placement.item_id.to_hex()
                    ),
                )?;
            }
        }
        self.emit(
            ctx.workspace_id,
            "item.deleted",
            Some(ctx.user_id),
            serde_json::json!({ "item_id": item_id.to_hex() }),
        )?;
        Ok(())
    }

    // -------------------------------------------------------- reading

    /// Render one mention at read time. The label is the target's
    /// CURRENT label; a deleted target renders as an unavailable
    /// reference naming at most its type; an inaccessible live target
    /// renders in place as a non-opening reference.
    pub fn render_mention(
        &self,
        ctx: &ActorContext,
        occurrence_id: crate::Id,
    ) -> DomainResult<MentionView> {
        let occurrence: crate::Occurrence = self
            .load(coll::OCCURRENCES, &occurrence_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("occurrence not found"))?;
        let link: crate::Link = self
            .load(coll::LINKS, &occurrence.link_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("link not found"))?;
        match link.target {
            crate::Endpoint::Item(target_id) => {
                let target = self.require_item(target_id)?;
                if target.deleted || link.state == crate::LinkState::Broken {
                    return Ok(MentionView {
                        label: None,
                        item_type: Some(target.item_type.clone()),
                        openable: false,
                        broken: true,
                    });
                }
                let level = self.access_level_for(ctx.user_id, &target)?;
                Ok(MentionView {
                    label: Some(target.title.clone()),
                    item_type: Some(target.item_type.clone()),
                    openable: level.is_some(),
                    broken: false,
                })
            }
            crate::Endpoint::Member(member_id) => {
                let user = self.user_by_id(member_id)?;
                Ok(MentionView {
                    label: user.map(|u| u.display_name),
                    item_type: Some("Member".to_string()),
                    openable: true,
                    broken: false,
                })
            }
            crate::Endpoint::Space(space_id) => {
                let space = self.space_by_id(space_id)?;
                Ok(MentionView {
                    label: space.map(|s| s.name),
                    item_type: Some("Space".to_string()),
                    openable: true,
                    broken: false,
                })
            }
            crate::Endpoint::Date(ts) => Ok(MentionView {
                label: Some(ts.to_string()),
                item_type: Some("Date".to_string()),
                openable: false,
                broken: false,
            }),
        }
    }

    /// The permission-filtered reverse view: Live links pointing at
    /// `target`, showing only sources the actor can open, ordered by
    /// link kind, then source item type, then most recent occurrence,
    /// then source label (code-point order), then identifier.
    pub fn backlinks(
        &self,
        ctx: &ActorContext,
        target: crate::Endpoint,
        page: usize,
    ) -> DomainResult<Vec<BacklinkView>> {
        let links: Vec<crate::Link> = self.scan(coll::LINKS, "")?;
        let mut views = Vec::new();
        for link in links {
            if link.workspace_id != ctx.workspace_id
                || link.target != target
                || link.state != crate::LinkState::Live
            {
                continue;
            }
            // Self-mentions do not inflate the displayed count: a
            // member's own items mentioning themselves are excluded.
            if let (crate::Endpoint::Item(src), crate::Endpoint::Member(member)) =
                (&link.source, &link.target)
            {
                if let Some(src_item) = self.item_by_id(*src)? {
                    if src_item.owner_id == *member {
                        continue;
                    }
                }
            }
            let (source_item, source_label) = match &link.source {
                crate::Endpoint::Item(src) => {
                    let item = self.item_by_id(*src)?;
                    match item {
                        Some(item) => {
                            // Sources the actor cannot open never
                            // appear, in the list or its count.
                            if self.access_level_for(ctx.user_id, &item)?.is_none() {
                                continue;
                            }
                            let label = item.title.clone();
                            (Some(item), label)
                        }
                        None => continue,
                    }
                }
                crate::Endpoint::Member(m) => {
                    let label = self
                        .user_by_id(*m)?
                        .map(|u| u.display_name)
                        .unwrap_or_default();
                    (None, label)
                }
                crate::Endpoint::Space(s) => {
                    let label = self.space_by_id(*s)?.map(|sp| sp.name).unwrap_or_default();
                    (None, label)
                }
                crate::Endpoint::Date(_) => (None, String::new()),
            };
            let latest = self
                .live_occurrences(link.id)?
                .iter()
                .map(|o| o.created_at)
                .max()
                .unwrap_or(link.created_at);
            views.push(BacklinkView {
                link,
                source_item,
                source_label,
                latest_occurrence_at: latest,
            });
        }
        views.sort_by(|a, b| {
            let kind_ord = (a.link.kind as u8).cmp(&(b.link.kind as u8));
            if kind_ord != std::cmp::Ordering::Equal {
                return kind_ord;
            }
            let type_a = a
                .source_item
                .as_ref()
                .map(|i| i.item_type.clone())
                .unwrap_or_default();
            let type_b = b
                .source_item
                .as_ref()
                .map(|i| i.item_type.clone())
                .unwrap_or_default();
            let type_ord = type_a.cmp(&type_b);
            if type_ord != std::cmp::Ordering::Equal {
                return type_ord;
            }
            let recency = b.latest_occurrence_at.cmp(&a.latest_occurrence_at);
            if recency != std::cmp::Ordering::Equal {
                return recency;
            }
            let label = a.source_label.cmp(&b.source_label);
            if label != std::cmp::Ordering::Equal {
                return label;
            }
            a.link.id.cmp(&b.link.id)
        });
        let size = self.config.graph_page_size;
        let start = page.saturating_mul(size);
        Ok(views.into_iter().skip(start).take(size).collect())
    }

    /// Mention candidates: only Items the actor can open ever appear,
    /// in the list or in any count.
    pub fn mention_candidates(
        &self,
        ctx: &ActorContext,
        query: &str,
    ) -> DomainResult<Vec<crate::Item>> {
        let items = self.items_in_workspace(ctx.workspace_id)?;
        let q = query.to_lowercase();
        let mut out = Vec::new();
        for item in items {
            if item.deleted {
                continue;
            }
            if !q.is_empty() && !item.title.to_lowercase().contains(&q) {
                continue;
            }
            if self.access_level_for(ctx.user_id, &item)?.is_some() {
                out.push(item);
            }
        }
        out.truncate(self.config.graph_page_size);
        Ok(out)
    }

    // ------------------------------------------------ date references

    /// Resolve a date-reference form at creation. The result is an
    /// absolute instant that never re-resolves. Forms: "tomorrow"
    /// (start of the next day, UTC), "next week" (start of the next
    /// Monday, UTC), or an explicit picked instant.
    pub fn resolve_date_form(&self, form: &str) -> DomainResult<i64> {
        let now = self.now();
        let day: i64 = 86_400_000;
        let start_of_day = now - now.rem_euclid(day);
        match form {
            "tomorrow" => Ok(start_of_day + day),
            "next week" => {
                // Days since epoch 1970-01-01 (a Thursday). Advance to
                // the next Monday.
                let days = start_of_day / day;
                let weekday = (days + 4) % 7; // 0 = Sunday
                let until_monday = (8 - weekday) % 7;
                let until_monday = if until_monday == 0 { 7 } else { until_monday };
                Ok(start_of_day + until_monday * day)
            }
            other => other
                .parse::<i64>()
                .map_err(|_| DomainError::validation(format!("unknown date form: {other}"))),
        }
    }

    pub fn add_date_reference(
        &self,
        ctx: &ActorContext,
        source_item_id: crate::Id,
        form: &str,
        anchor: &str,
    ) -> DomainResult<(crate::Link, crate::Occurrence)> {
        let instant = self.resolve_date_form(form)?;
        let (link, occurrence) = self.add_mention(
            ctx,
            source_item_id,
            crate::Endpoint::Date(instant),
            anchor,
            crate::AnchorContext::Body,
        )?;
        // Date references are their own kind; re-stamp the link kind.
        let mut stored = link.clone();
        stored.kind = crate::LinkKind::DateReference;
        self.save(coll::LINKS, &stored.id.to_hex(), &stored)?;
        Ok((stored, occurrence))
    }
}

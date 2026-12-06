//! WP31 — the shell's link and restore contracts (S26, with
//! S02's non-disclosure discipline).
//!
//! Deep links have one stable, documented format:
//!
//! ```text
//! intendant://w/<workspace-id>/i/<item-id>     an Item
//! intendant://w/<workspace-id>/p/<surface>     a surface by name
//! ```
//!
//! Resolution follows the pass's rules exactly. A link to an
//! Item the Member cannot open resolves exactly as a link to an
//! Item that does not exist — the two are indistinguishable, so
//! a link never confirms that something exists. A link naming a
//! different Workspace the Member belongs to resolves as a
//! switch instruction; the shell switches and re-resolves there.
//! A malformed link lands the Member on their Inbox with a plain
//! notice; it is never an error wall, and the attempt is
//! audited.
//!
//! Restore is a re-check, not a replay: a stored layout's panes
//! are filtered against the Member's *current* access, panes
//! naming Items that are gone or no longer openable drop out,
//! and a layout with nothing left falls back to the first-run
//! layout (the Unified Inbox). The mobile device class is a
//! reduction of the same layout: one pane — the focused one, or
//! the first surviving one.

use crate::layout::{first_run_layout, DEVICE_MOBILE};
use crate::{ActorContext, Domain, DomainResult, Id, Store};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeepLinkResolution {
    OpenItem {
        item_id: Id,
        item_type: String,
        title: String,
    },
    OpenSurface {
        surface: String,
    },
    SwitchWorkspace {
        workspace_id: Id,
    },
    /// The target does not exist, or exists but is not openable
    /// by this Member. The two are the same answer, deliberately.
    Indistinguishable,
    Malformed {
        notice: String,
    },
}

const MALFORMED_NOTICE: &str =
    "That link could not be understood, so you've been taken to your Inbox.";

impl<S: Store> Domain<S> {
    /// Resolve one deep link for the acting Member.
    pub fn resolve_deep_link(
        &self,
        ctx: &ActorContext,
        link: &str,
    ) -> DomainResult<DeepLinkResolution> {
        let malformed = |domain: &Self| {
            let _ = domain.audit(
                Some(ctx.workspace_id),
                Some(ctx.user_id),
                "deeplink.malformed",
                "deep_link",
                link,
                "refused",
                None,
                None,
            );
            DeepLinkResolution::Malformed {
                notice: MALFORMED_NOTICE.to_string(),
            }
        };
        let Some(rest) = link.strip_prefix("intendant://w/") else {
            return Ok(malformed(self));
        };
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() != 3 {
            return Ok(malformed(self));
        }
        let Some(workspace_id) = Id::parse(parts[0]) else {
            return Ok(malformed(self));
        };
        if workspace_id != ctx.workspace_id {
            // A link into another of the Member's Workspaces is a
            // switch instruction; into one they do not belong to,
            // it is indistinguishable from a dead link.
            return Ok(match self.active_membership(workspace_id, ctx.user_id)? {
                Some(_) => DeepLinkResolution::SwitchWorkspace { workspace_id },
                None => DeepLinkResolution::Indistinguishable,
            });
        }
        match parts[1] {
            "i" => {
                let Some(item_id) = Id::parse(parts[2]) else {
                    return Ok(malformed(self));
                };
                let Some(item) = self.item_by_id(item_id)? else {
                    return Ok(DeepLinkResolution::Indistinguishable);
                };
                if item.workspace_id != ctx.workspace_id
                    || item.deleted
                    || self.access_level_for(ctx.user_id, &item)?.is_none()
                {
                    return Ok(DeepLinkResolution::Indistinguishable);
                }
                Ok(DeepLinkResolution::OpenItem {
                    item_id: item.id,
                    item_type: item.item_type.clone(),
                    title: item.title.clone(),
                })
            }
            "p" => {
                let surface = parts[2];
                if surface.is_empty() || surface.len() > 40 {
                    return Ok(malformed(self));
                }
                Ok(DeepLinkResolution::OpenSurface {
                    surface: surface.to_string(),
                })
            }
            _ => Ok(malformed(self)),
        }
    }

    /// Restore the Member's layout for one device class with the
    /// access re-check applied. The stored layout is not
    /// rewritten: the re-check runs on every restore, so a
    /// sharing change since the layout was saved is honoured the
    /// moment the shell comes back — and the sync channel (WP27)
    /// carries the change live to shells that are already up.
    pub fn restore_layout(
        &self,
        ctx: &ActorContext,
        device_class: &str,
    ) -> DomainResult<crate::Layout> {
        let mut layout = self.get_layout(ctx, device_class)?;
        let mut document = layout.document.clone();
        let panes = document
            .get("panes")
            .and_then(|p| p.as_array())
            .cloned()
            .unwrap_or_default();
        let focused = document
            .get("focused")
            .and_then(|f| f.as_u64())
            .unwrap_or(0) as usize;
        let mut surviving: Vec<(usize, serde_json::Value)> = Vec::new();
        for (index, pane) in panes.iter().enumerate() {
            let keep = match pane.get("item_id").and_then(|i| i.as_str()) {
                None => true,
                Some(hex) => match Id::parse(hex) {
                    Some(item_id) => match self.item_by_id(item_id)? {
                        Some(item) => {
                            item.workspace_id == ctx.workspace_id
                                && !item.deleted
                                && self.access_level_for(ctx.user_id, &item)?.is_some()
                        }
                        None => false,
                    },
                    None => false,
                },
            };
            if keep {
                surviving.push((index, pane.clone()));
            }
        }
        if surviving.is_empty() {
            document = first_run_layout();
        } else if device_class == DEVICE_MOBILE {
            // Mobile is a reduction: exactly one pane — the
            // focused one when it survived, else the first.
            let chosen = surviving
                .iter()
                .find(|(index, _)| *index == focused)
                .or_else(|| surviving.first())
                .map(|(_, pane)| pane.clone())
                .unwrap_or_default();
            document = serde_json::json!({
                "panes": [chosen],
                "focused": 0,
            });
        } else {
            let new_focused = surviving
                .iter()
                .position(|(index, _)| *index == focused)
                .unwrap_or(0);
            let panes: Vec<serde_json::Value> =
                surviving.into_iter().map(|(_, pane)| pane).collect();
            document = serde_json::json!({
                "panes": panes,
                "focused": new_focused,
            });
        }
        layout.document = document;
        Ok(layout)
    }
}

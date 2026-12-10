//! Shared presence registry (WP27, retiring ledger entry 97's
//! insufficiency).
//!
//! Presence used to live in a process-local registry inside the
//! Documents module, because no sync channel existed to carry it.
//! It now lives here, in the sync layer's domain half: one registry
//! for every surface, keyed by the context Item (a Document, a
//! Canvas, a Call), heartbeat-refreshed, expiring without a
//! goodbye. The registry is ephemeral by design — presence is
//! presentation state, never domain truth — and it is never
//! persisted.
//!
//! Access rule, uniform across surfaces: a heartbeat requires the
//! actor to be able to open the context Item, and a roster read
//! shows only actors, never anything about an Item the reader
//! cannot open — a reader without access to the context gets the
//! indistinguishable not-found result, and learns nothing from the
//! roster's shape.

use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

/// How long a heartbeat keeps an actor present without refresh.
/// Matches the Documents registry's established window.
pub const PRESENCE_EXPIRY_MILLIS: i64 = 30_000;

/// One actor's presence at one context Item.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SharedPresence {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub context_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub user_id: crate::Id,
    /// The surface the actor is present on ("document", "canvas",
    /// "call", or a shell surface name).
    pub surface: String,
    /// Surface-specific detail (for Documents: editing state and
    /// selection), carried opaquely.
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub detail: serde_json::Value,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub last_seen_at: i64,
}

static REGISTRY: Mutex<Option<HashMap<crate::Id, Vec<SharedPresence>>>> = Mutex::new(None);

fn registry() -> std::sync::MutexGuard<'static, Option<HashMap<crate::Id, Vec<SharedPresence>>>> {
    REGISTRY.lock().unwrap()
}

impl<S: Store> Domain<S> {
    /// Record or refresh the actor's presence at a context Item
    /// they can open. Returns the roster as the actor may see it.
    pub fn presence_heartbeat(
        &self,
        ctx: &ActorContext,
        context_id: crate::Id,
        surface: &str,
        detail: serde_json::Value,
    ) -> DomainResult<Vec<SharedPresence>> {
        let item = self
            .item_by_id(context_id)?
            .ok_or_else(|| DomainError::not_found("item not found"))?;
        if item.workspace_id != ctx.workspace_id
            || self.access_level_for(ctx.user_id, &item)?.is_none()
        {
            return Err(DomainError::not_found("item not found"));
        }
        let now = self.now();
        {
            let mut guard = registry();
            let map = guard.get_or_insert_with(HashMap::new);
            let list = map.entry(context_id).or_default();
            list.retain(|p| p.user_id != ctx.user_id);
            list.push(SharedPresence {
                context_id,
                workspace_id: ctx.workspace_id,
                user_id: ctx.user_id,
                surface: surface.to_string(),
                detail,
                last_seen_at: now,
            });
        }
        self.presence_roster(ctx, context_id)
    }

    /// The live roster at a context Item the actor can open.
    /// Expired heartbeats are pruned on read: a crashed client
    /// disappears without a goodbye.
    pub fn presence_roster(
        &self,
        ctx: &ActorContext,
        context_id: crate::Id,
    ) -> DomainResult<Vec<SharedPresence>> {
        let item = self
            .item_by_id(context_id)?
            .ok_or_else(|| DomainError::not_found("item not found"))?;
        if item.workspace_id != ctx.workspace_id
            || self.access_level_for(ctx.user_id, &item)?.is_none()
        {
            return Err(DomainError::not_found("item not found"));
        }
        let now = self.now();
        let mut guard = registry();
        let map = guard.get_or_insert_with(HashMap::new);
        let list = map.entry(context_id).or_default();
        list.retain(|p| now - p.last_seen_at <= PRESENCE_EXPIRY_MILLIS);
        Ok(list.clone())
    }

    /// Remove the actor's presence at a context Item, if any.
    pub fn presence_leave(&self, ctx: &ActorContext, context_id: crate::Id) {
        let mut guard = registry();
        if let Some(map) = guard.as_mut() {
            if let Some(list) = map.get_mut(&context_id) {
                list.retain(|p| p.user_id != ctx.user_id);
            }
        }
    }
}

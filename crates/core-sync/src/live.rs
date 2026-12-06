//! The live channel (WP27): the sync engine, driven as a
//! subscription.
//!
//! A subscription is a checkpoint plus the promise that polling it
//! delivers every later accepted event for its Workspace, in
//! acceptance order, with no gaps the engine knows of — the
//! catch-up contract, carried live. Delivery is at-least-once;
//! consumers are idempotent on event identity. Health is reported
//! in the engine's existing terms, and a checkpoint ahead of the
//! stream head is Diverged, exactly as catch-up finds it.
//!
//! Presence rides the same layer: heartbeats and rosters are the
//! domain's shared presence registry (the WP27 module in
//! core-domain), exposed here so a connected client uses one
//! channel for both change propagation and presence.

use crate::{Checkpoint, SyncEngine, SyncHealth};
use intendant_core_domain::{ActorContext, DomainResult, Id, SharedPresence};
use intendant_core_store::Store;

/// One delivery from a live subscription.
#[derive(Debug, Clone)]
pub struct LiveDelivery {
    /// The events delivered by this poll, in acceptance order.
    pub events: Vec<intendant_core_domain::DomainEvent>,
    /// The checkpoint to poll from next.
    pub next: Checkpoint,
    /// True when more events are already waiting.
    pub has_more: bool,
    /// The subscription's health after this delivery.
    pub health: SyncHealth,
}

/// A live subscription to one Workspace's event stream.
pub struct LiveSubscription {
    checkpoint: Checkpoint,
}

impl LiveSubscription {
    /// Open a subscription at a checkpoint (sequence zero is the
    /// beginning of the stream).
    pub fn open(workspace_id: Id, after_seq: u64) -> Self {
        LiveSubscription {
            checkpoint: Checkpoint {
                workspace_id,
                after_seq,
            },
        }
    }

    pub fn checkpoint(&self) -> Checkpoint {
        self.checkpoint
    }

    /// Poll once: deliver the next page of events after the
    /// subscription's checkpoint and advance the checkpoint past
    /// exactly what was delivered — a disconnect between polls
    /// loses nothing and re-delivers nothing the subscriber has
    /// already checkpointed.
    pub fn poll<S: Store>(&mut self, engine: &SyncEngine<'_, S>) -> DomainResult<LiveDelivery> {
        let page = engine.catch_up(self.checkpoint)?;
        self.checkpoint = page.next;
        let health = engine.health(self.checkpoint)?;
        Ok(LiveDelivery {
            events: page.events,
            next: page.next,
            has_more: page.has_more,
            health,
        })
    }
}

/// Presence over the live channel: thin, deliberate passthroughs
/// to the domain's shared registry, so a client holds one
/// subscription for events and presence alike.
impl<'a, S: Store> SyncEngine<'a, S> {
    /// Refresh the actor's presence at a context Item and return
    /// the roster as they may see it.
    pub fn presence_heartbeat(
        &self,
        ctx: &ActorContext,
        context_id: Id,
        surface: &str,
        detail: serde_json::Value,
    ) -> DomainResult<Vec<SharedPresence>> {
        self.domain
            .presence_heartbeat(ctx, context_id, surface, detail)
    }

    /// The live roster at a context Item the actor can open.
    pub fn presence_roster(
        &self,
        ctx: &ActorContext,
        context_id: Id,
    ) -> DomainResult<Vec<SharedPresence>> {
        self.domain.presence_roster(ctx, context_id)
    }

    /// Remove the actor's presence at a context Item.
    pub fn presence_leave(&self, ctx: &ActorContext, context_id: Id) {
        self.domain.presence_leave(ctx, context_id)
    }
}

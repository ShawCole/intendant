//! The sync boundary: how replicas (shells, agents, the server)
//! converge on the same domain state.
//!
//! Authority rules, fixed here and relied on everywhere:
//! - Domain state is server-authoritative. A replica's writes
//!   are proposals until the server accepts them; the accepted
//!   event stream is the order of record.
//! - Shell-owned state (layout, per-device preferences) is
//!   member-authoritative within its device class: the last
//!   accepted write for (member, workspace, device class) wins,
//!   and it never crosses device classes.
//! - Checkpoints are event-sequence positions. A replica resumes
//!   from its checkpoint and receives every later event for its
//!   workspace, in order, with no gaps the engine knows of.
//!
//! In this milestone the engine is exercised against the domain
//! event log (the stream the domain already emits for every
//! accepted change). The realtime transport that carries the
//! stream to shells is a later milestone; the stream, checkpoint,
//! and health types are the contract it will carry.

pub mod live;
pub use live::{LiveDelivery, LiveSubscription};

use intendant_core_domain::{Domain, DomainEvent, Id};
use intendant_core_store::Store;
use serde::{Deserialize, Serialize};

/// A position in a workspace's event stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub workspace_id: Id,
    /// The sequence of the last event the holder has applied.
    pub after_seq: u64,
}

/// One page of a catch-up read.
#[derive(Debug, Clone)]
pub struct EventPage {
    pub events: Vec<DomainEvent>,
    /// The checkpoint to resume from after applying this page:
    /// the sequence of the last event in the page, or the
    /// incoming checkpoint when the page is empty.
    pub next: Checkpoint,
    /// True when more events exist beyond this page.
    pub has_more: bool,
}

/// Health of a replica's synchronisation, as the shell reports
/// it: how far behind the stream head the replica is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncHealth {
    /// The replica has applied the stream head.
    Current,
    /// The replica is behind by the given number of events.
    Behind(u64),
    /// The replica's checkpoint is ahead of the stream head,
    /// which cannot happen against the authority: the replica
    /// must reset to the head and re-read.
    Diverged,
}

/// The engine over a domain's event log.
pub struct SyncEngine<'a, S: Store> {
    domain: &'a Domain<S>,
    page_size: usize,
}

impl<'a, S: Store> SyncEngine<'a, S> {
    pub fn new(domain: &'a Domain<S>) -> Self {
        SyncEngine {
            domain,
            page_size: 200,
        }
    }

    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size.max(1);
        self
    }

    /// Read one page of events for the checkpoint's workspace,
    /// strictly after the checkpoint, in acceptance order.
    pub fn catch_up(
        &self,
        checkpoint: Checkpoint,
    ) -> intendant_core_domain::DomainResult<EventPage> {
        let all = self.domain.events_since(checkpoint.after_seq)?;
        let mut events: Vec<DomainEvent> = all
            .into_iter()
            .filter(|e| e.workspace_id == checkpoint.workspace_id)
            .collect();
        let has_more = events.len() > self.page_size;
        events.truncate(self.page_size);
        let next_seq = events.last().map(|e| e.seq).unwrap_or(checkpoint.after_seq);
        Ok(EventPage {
            events,
            next: Checkpoint {
                workspace_id: checkpoint.workspace_id,
                after_seq: next_seq,
            },
            has_more,
        })
    }

    /// The stream head for a workspace: the sequence of its most
    /// recent event, or zero when the workspace has no events.
    pub fn head(&self, workspace_id: Id) -> intendant_core_domain::DomainResult<u64> {
        let all = self.domain.events_since(0)?;
        Ok(all
            .into_iter()
            .filter(|e| e.workspace_id == workspace_id)
            .map(|e| e.seq)
            .max()
            .unwrap_or(0))
    }

    /// Compare a checkpoint against the stream head.
    pub fn health(
        &self,
        checkpoint: Checkpoint,
    ) -> intendant_core_domain::DomainResult<SyncHealth> {
        let head = self.head(checkpoint.workspace_id)?;
        Ok(match checkpoint.after_seq.cmp(&head) {
            std::cmp::Ordering::Equal => SyncHealth::Current,
            std::cmp::Ordering::Less => SyncHealth::Behind(head - checkpoint.after_seq),
            std::cmp::Ordering::Greater => SyncHealth::Diverged,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use intendant_core_domain::foundation::{TestClock, TestEntropy};
    use intendant_core_domain::Config;
    use intendant_core_store::MemStore;
    use std::sync::Arc;

    fn domain_with_events() -> (Domain<MemStore>, Id) {
        let domain = Domain::new(
            MemStore::new(),
            Arc::new(TestClock::new(1_700_000_000_000)),
            Arc::new(TestEntropy::new(97)),
            Config::default(),
        );
        let (_u, tokens) = domain
            .complete_provider_sign_in("owner@example.com", "Owner")
            .unwrap();
        let ws = domain
            .create_workspace(&tokens.access_token, "Team", false)
            .unwrap();
        let ctx = domain.actor_context(&tokens.access_token, ws.id).unwrap();
        for title in ["One", "Two", "Three"] {
            domain.create_item(&ctx, "Task", title).unwrap();
        }
        (domain, ws.id)
    }

    #[test]
    fn catch_up_pages_in_order_and_resumes() {
        let (domain, ws) = domain_with_events();
        let engine = SyncEngine::new(&domain).with_page_size(2);
        let start = Checkpoint {
            workspace_id: ws,
            after_seq: 0,
        };
        let page1 = engine.catch_up(start).unwrap();
        assert!(!page1.events.is_empty());
        assert!(page1.events.windows(2).all(|w| w[0].seq < w[1].seq));
        assert!(page1.events.iter().all(|e| e.workspace_id == ws));
        if page1.has_more {
            let page2 = engine.catch_up(page1.next).unwrap();
            assert!(page2.events.iter().all(|e| e.seq > page1.next.after_seq));
        }
        let head = engine.head(ws).unwrap();
        let done = Checkpoint {
            workspace_id: ws,
            after_seq: head,
        };
        assert_eq!(engine.health(done).unwrap(), SyncHealth::Current);
        let empty = engine.catch_up(done).unwrap();
        assert!(empty.events.is_empty());
        assert!(!empty.has_more);
    }

    #[test]
    fn health_reports_behind_and_diverged() {
        let (domain, ws) = domain_with_events();
        let engine = SyncEngine::new(&domain);
        let head = engine.head(ws).unwrap();
        assert!(head > 0);
        let behind = engine
            .health(Checkpoint {
                workspace_id: ws,
                after_seq: 0,
            })
            .unwrap();
        assert!(matches!(behind, SyncHealth::Behind(_)));
        let diverged = engine
            .health(Checkpoint {
                workspace_id: ws,
                after_seq: head + 100,
            })
            .unwrap();
        assert_eq!(diverged, SyncHealth::Diverged);
    }
}

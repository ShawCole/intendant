//! In-product agent execution host (M4).
//!
//! Contract-only in M1: this crate exists so the dependency
//! rules of the stack record are enforced from the first commit,
//! and so the M4 contract is written down where the host will be
//! built. It depends on the protocol crate only — an agent
//! reaches the system exactly as an external agent does, through
//! the protocol, presenting a credential and being evaluated as
//! that credential's actor under holder access. There are no
//! protocol scopes for the host to hold: an agent's reach is its
//! standing, exactly as the protocol pass fixes it.
//!
//! What M4 adds here: discovery of the agents a workspace has,
//! delegation of a unit of work to one of them, and the run
//! lifecycle (queued, running, awaiting a decision, completed,
//! failed) reported back over the same protocol. The types below
//! are that contract; no execution happens in this milestone.

use intendant_core_protocol::{ProtocolRequest, ProtocolResponse};
use serde::{Deserialize, Serialize};

/// An agent a workspace can delegate to, as discovery reports it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentDescriptor {
    /// The agent actor's identifier (the membership it acts as).
    pub actor_id: String,
    pub display_name: String,
    /// What the agent declares it can be asked to do, in the
    /// workspace's own words (capability labels, not scopes —
    /// labels describe; standing decides).
    pub capabilities: Vec<String>,
}

/// A unit of work delegated to an agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelegationRequest {
    pub agent_actor_id: String,
    /// The work, stated by the delegating member.
    pub instruction: String,
    /// The item the work is about, when it is about one.
    pub about_item_id: Option<String>,
}

/// The lifecycle of one delegated run, as the host reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunState {
    Queued,
    Running,
    AwaitingDecision,
    Completed,
    Failed,
}

/// A run report: the run's state and, when it acted, the
/// protocol calls it made — an agent's work is auditable in the
/// same terms as any other actor's.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub run_id: String,
    pub state: RunState,
    pub protocol_calls: Vec<ProtocolRequest>,
    pub responses: Vec<ProtocolResponse>,
}

/// The host contract. M4 implements this against the fleet; M1
/// fixes the shape so surfaces and the protocol can be built
/// against it now.
pub trait AgentHost {
    fn discover(&self, workspace_id: &str) -> Vec<AgentDescriptor>;
    fn delegate(&self, request: DelegationRequest) -> Result<RunReport, String>;
    fn run_report(&self, run_id: &str) -> Option<RunReport>;
}

/// The M1 host: discovery finds no agents and delegation is
/// refused plainly, because the agentic layer is M4. The refusal
/// is the contract working, not an error path.
pub struct UnavailableHost;

impl AgentHost for UnavailableHost {
    fn discover(&self, _workspace_id: &str) -> Vec<AgentDescriptor> {
        Vec::new()
    }
    fn delegate(&self, _request: DelegationRequest) -> Result<RunReport, String> {
        Err("the agentic layer is not part of this milestone".to_string())
    }
    fn run_report(&self, _run_id: &str) -> Option<RunReport> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_host_answers_plainly() {
        let host = UnavailableHost;
        assert!(host.discover("ws").is_empty());
        let refused = host.delegate(DelegationRequest {
            agent_actor_id: "a".into(),
            instruction: "summarise".into(),
            about_item_id: None,
        });
        assert!(refused.is_err());
        assert!(host.run_report("r1").is_none());
    }
}

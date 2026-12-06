//! In-product agent execution host (M4).
//!
//! The host reaches the system exactly as an external agent
//! does: through the protocol, presenting a credential and being
//! evaluated as that credential's actor under the credential's
//! Option C scope and the ordinary permission rules. There is no
//! side channel and no wider reach for in-product agents.
//!
//! What lives here is the runner contract. A `Runner` turns a
//! session's instruction into a fixed plan of protocol calls;
//! everything around the runner — authorisation, approval gates,
//! attribution, transcripts, stop semantics — is domain
//! machinery the runner cannot influence.
//!
//! The runner in this build is simulated: no live model wire
//! exists and no credential for one may be invented. The
//! simulated runner derives its plan deterministically from the
//! instruction by the declared templates (one `DO <method>
//! <json>` line per call). The plan is fixed at invocation:
//! content a session reads while executing is data, and the
//! runner never sees it, so content cannot add, remove, or
//! re-target a call.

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

/// The host contract: discovery, delegation, and run reporting.
pub trait AgentHost {
    fn discover(&self, workspace_id: &str) -> Vec<AgentDescriptor>;
    fn delegate(&self, request: DelegationRequest) -> Result<RunReport, String>;
    fn run_report(&self, run_id: &str) -> Option<RunReport>;
}

/// The runner contract: derive the fixed plan for a session from
/// its instruction. Implementations must be deterministic for a
/// given instruction, and must derive the plan from the
/// instruction alone — never from content read during execution.
pub trait Runner {
    fn plan(&self, instruction: &str) -> Vec<ProtocolRequest>;
}

/// The simulated runner: declared templates only. Each line of
/// the instruction of the form `DO <method> <json-object>`
/// becomes one planned call, in order; every other line is prose.
pub struct SimulatedRunner;

impl Runner for SimulatedRunner {
    fn plan(&self, instruction: &str) -> Vec<ProtocolRequest> {
        let mut calls = Vec::new();
        for line in instruction.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("DO ") {
                let mut parts = rest.splitn(2, ' ');
                let method = parts.next().unwrap_or("").trim().to_string();
                if method.is_empty() {
                    continue;
                }
                let params = parts
                    .next()
                    .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
                    .unwrap_or_else(|| serde_json::json!({}));
                calls.push(ProtocolRequest {
                    id: format!("call-{}", calls.len() + 1),
                    method,
                    credential: String::new(),
                    params,
                });
            }
        }
        calls
    }
}

/// The M4 host over the simulated runner. Delegation returns the
/// plan as a run report; executing the plan against the domain —
/// with its authorisation, gates, and transcripts — is the
/// domain session engine's work, reached through the protocol.
pub struct SimulatedAgentHost {
    runner: SimulatedRunner,
}

impl Default for SimulatedAgentHost {
    fn default() -> Self {
        SimulatedAgentHost {
            runner: SimulatedRunner,
        }
    }
}

impl AgentHost for SimulatedAgentHost {
    fn discover(&self, _workspace_id: &str) -> Vec<AgentDescriptor> {
        Vec::new()
    }
    fn delegate(&self, request: DelegationRequest) -> Result<RunReport, String> {
        let calls = self.runner.plan(&request.instruction);
        Ok(RunReport {
            run_id: format!("run-{}", calls.len()),
            state: RunState::Completed,
            protocol_calls: calls,
            responses: Vec::new(),
        })
    }
    fn run_report(&self, _run_id: &str) -> Option<RunReport> {
        None
    }
}

/// The plainly-refusing host, retained for surfaces that have no
/// runner configured: discovery finds no agents and delegation
/// is refused in words.
pub struct UnavailableHost;

impl AgentHost for UnavailableHost {
    fn discover(&self, _workspace_id: &str) -> Vec<AgentDescriptor> {
        Vec::new()
    }
    fn delegate(&self, _request: DelegationRequest) -> Result<RunReport, String> {
        Err("no runner is configured for this deployment".to_string())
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

    #[test]
    fn simulated_runner_derives_a_fixed_plan_from_templates() {
        let runner = SimulatedRunner;
        let instruction = "Tidy the board.\nDO task.create {\"title\": \"One\"}\nSome prose with DO inside it.\nDO task.set_status {\"task_id\": \"x\", \"status\": \"done\"}";
        let plan = runner.plan(instruction);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].method, "task.create");
        assert_eq!(plan[0].params["title"], "One");
        assert_eq!(plan[1].method, "task.set_status");
        // Deterministic: the same instruction yields the same plan.
        assert_eq!(runner.plan(instruction).len(), 2);
    }

    #[test]
    fn simulated_host_reports_the_plan() {
        let host = SimulatedAgentHost::default();
        let report = host
            .delegate(DelegationRequest {
                agent_actor_id: "a".into(),
                instruction: "DO task.create {\"title\": \"X\"}".into(),
                about_item_id: None,
            })
            .unwrap();
        assert_eq!(report.protocol_calls.len(), 1);
        assert_eq!(report.state, RunState::Completed);
    }
}

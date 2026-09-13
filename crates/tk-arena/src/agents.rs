//! Builds [`Agent`]s for the arena from an [`AgentSpec`], dispatching to
//! external TKP processes (ADR 0013) or to [`tk_agents::build`] for every
//! other name.

use tk_agents::AgentSpec;
use tk_core::Agent;
use tk_protocol::ProcessAgent;

use crate::tournament::ArenaError;

/// Builds the agent described by `spec`.
///
/// The agent named `"tkp"` is an external process speaking TKP, built with
/// [`ProcessAgent::from_params`] from `spec`'s parameters (`cmd`, `args`,
/// `timeout`, and any other key as a `setoption`); `seed` is unused for it,
/// since external engines seed themselves. Every other name goes through
/// [`tk_agents::build`], combined with `seed` as usual.
///
/// # Errors
///
/// [`ArenaError::External`] if spawning or negotiating with a `tkp` process
/// fails; [`ArenaError::Build`] if `spec` names an unknown internal agent or
/// has invalid parameters.
pub fn build_agent(spec: &AgentSpec, seed: u64) -> Result<Box<dyn Agent>, ArenaError> {
    if spec.name == "tkp" {
        let agent = ProcessAgent::from_params(&spec.params)
            .map_err(|e| ArenaError::External(e.to_string()))?;
        Ok(Box::new(agent))
    } else {
        tk_agents::build(spec, seed).map_err(ArenaError::Build)
    }
}

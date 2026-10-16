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
/// `timeout`, and any other key as a `setoption`). Every other name goes
/// through [`tk_agents::build`], combined with `seed` as usual.
///
/// For `"tkp"`, `seed` is also sent as the TKP option `Seed` (roadmap §5) --
/// unless `spec`'s own parameters already set `Seed` explicitly, in which
/// case that value reaches the engine instead and `seed` is not sent at all:
/// an explicit spec always wins over the arena's own default. On
/// `bins/tk-engine`, the only engine `Seed` is defined for today, it drives
/// `az`'s own search (`NetFile`'s agent) exclusively; the engine-level book
/// is deterministic and uses no seed. The
/// automatic `Seed` is sent with [`ProcessAgent::try_set_option`], which
/// tolerates the engine rejecting it as an unknown option, unlike every
/// other option in `spec`'s parameters (those still fail the whole match,
/// via `from_params`, exactly as before this option existed): an engine
/// built before `Seed` existed, or one that never implements it, must keep
/// working.
///
/// # Errors
///
/// [`ArenaError::External`] if spawning or negotiating with a `tkp` process
/// fails; [`ArenaError::Build`] if `spec` names an unknown internal agent or
/// has invalid parameters.
pub fn build_agent(spec: &AgentSpec, seed: u64) -> Result<Box<dyn Agent>, ArenaError> {
    if spec.name == "tkp" {
        let mut agent = ProcessAgent::from_params(&spec.params)
            .map_err(|e| ArenaError::External(e.to_string()))?;
        if let Some((name, value)) = automatic_seed_option(spec, seed) {
            agent
                .try_set_option(name, &value)
                .map_err(|e| ArenaError::External(e.to_string()))?;
        }
        // Measurement keeps its configuration explicit: `tk-engine` defaults
        // to automatic `Threads`/`TreeMB` (roadmap 4.8) and, with the repo's
        // data present, to the v1 network, book and tablebases, so the arena
        // pins 1 thread and 1024 MiB unless the spec names them (tolerated
        // when the engine does not know the option), and clears the file
        // options the spec leaves unset, but only those the engine
        // advertised with a non-empty default.
        for (name, value) in pinned_options(spec) {
            agent
                .try_set_option(name, value)
                .map_err(|e| ArenaError::External(e.to_string()))?;
        }
        agent
            .clear_advertised_defaults(&unset_file_options(spec))
            .map_err(|e| ArenaError::External(e.to_string()))?;
        Ok(Box::new(agent))
    } else {
        tk_agents::build(spec, seed).map_err(ArenaError::Build)
    }
}

/// Decides the `Seed` option [`build_agent`] sends a `tkp` agent
/// automatically: `("Seed", seed.to_string())` unless `spec`'s own
/// parameters already set `Seed` explicitly, in which case `None` -- an
/// explicit spec always wins over the arena's own default, and `seed` is
/// then never sent at all.
///
/// A separate, pure function so this decision is testable on its own,
/// without spawning a process: [`build_agent`] itself needs a live `tkp`
/// engine to exercise past this point.
fn automatic_seed_option(spec: &AgentSpec, seed: u64) -> Option<(&'static str, String)> {
    if spec.params.iter().any(|(key, _)| key == "Seed") {
        None
    } else {
        Some(("Seed", seed.to_string()))
    }
}

/// The file options `spec` leaves unset: [`build_agent`] clears those the
/// engine advertised with a non-empty default, so an arena match never
/// inherits `tk-engine`'s v1 files (ADR 0013 addendum 2026-10-10).
fn unset_file_options(spec: &AgentSpec) -> Vec<&'static str> {
    ["NetFile", "LongNetFile", "BookFile", "TbPath"]
        .into_iter()
        .filter(|name| !spec.params.iter().any(|(key, _)| key == name))
        .collect()
}

/// The resource options [`build_agent`] pins on a `tkp` agent whose `spec`
/// does not set them: `Threads 1` and `TreeMB 1024`, the defaults of an `az:`
/// spec, so an arena match never inherits `tk-engine`'s hardware-adaptive
/// defaults (roadmap 4.8).
fn pinned_options(spec: &AgentSpec) -> Vec<(&'static str, &'static str)> {
    [("Threads", "1"), ("TreeMB", "1024")]
        .into_iter()
        .filter(|(name, _)| !spec.params.iter().any(|(key, _)| key == name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `tkp` spec with no `Seed` of its own gets the arena's per-seat
    /// `seed` sent automatically.
    #[test]
    fn automatic_seed_option_sends_the_arena_seed_when_the_spec_has_none() {
        let spec = AgentSpec::parse("tkp:cmd=tk-engine,Hash=16").unwrap();
        assert_eq!(
            automatic_seed_option(&spec, 42),
            Some(("Seed", "42".to_string()))
        );
    }

    /// A `tkp` spec that already sets `Seed` itself wins: the arena does not
    /// send its own `seed` on top of it.
    #[test]
    fn automatic_seed_option_defers_to_an_explicit_spec_seed() {
        let spec = AgentSpec::parse("tkp:cmd=tk-engine,Seed=7").unwrap();
        assert_eq!(automatic_seed_option(&spec, 42), None);
    }

    /// Unset resource options are pinned and unset file options listed for
    /// clearing; explicit ones are left alone.
    #[test]
    fn options_are_pinned_unless_the_spec_sets_them() {
        let spec = AgentSpec::parse("tkp:cmd=tk-engine").unwrap();
        assert_eq!(
            pinned_options(&spec),
            vec![("Threads", "1"), ("TreeMB", "1024")]
        );
        assert_eq!(
            unset_file_options(&spec),
            vec!["NetFile", "LongNetFile", "BookFile", "TbPath"]
        );
        let spec = AgentSpec::parse("tkp:cmd=tk-engine,Threads=4,NetFile=x.safetensors").unwrap();
        assert_eq!(pinned_options(&spec), vec![("TreeMB", "1024")]);
        assert_eq!(
            unset_file_options(&spec),
            vec!["LongNetFile", "BookFile", "TbPath"]
        );
    }
}

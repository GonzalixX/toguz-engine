//! Text specification and factory for the agents in this crate.
//!
//! An [`AgentSpec`] is the parsed form of a command-line-style string such as
//! `greedy-eval:seed=7,kazan=50`; [`build`] turns one into a boxed
//! [`Agent`](tk_core::Agent).

use std::fmt;
use std::str::FromStr;

use tk_core::Agent;
use tk_eval::Weights;
use tk_net::PolicyValueNet;
use tk_search::mcts::GumbelOptions;
use tk_search::{Algo, Options};

use crate::ab::AbAgent;
use crate::az::{
    AzAgent, DEFAULT_C_PUCT, DEFAULT_C_SCALE, DEFAULT_C_VISIT, DEFAULT_M, DEFAULT_NORMALISE_Q,
    DEFAULT_ROOT_SIMULATIONS,
};
use crate::greedy::{GreedyCapture, GreedyEval};
use crate::mcts::{MctsAgent, DEFAULT_C, DEFAULT_SIMULATIONS};
use crate::random::RandomAgent;
use crate::rng::mix;

/// The names accepted by [`build`], in the order offered on the command line.
///
/// `"mcts"` is deliberately absent, the same way `"ab-nnue"` is: it is an
/// alias accepted by [`build`] that builds the same agent as `"uct"`, which
/// is the name [`tk_core::Agent::name`] actually reports. `"gumbel-az"` is
/// absent for the same reason, an alias for `"az"`.
pub const AGENT_NAMES: &[&str] = &["random", "greedy-capture", "greedy-eval", "ab", "uct", "az"];

/// Parses a boolean parameter value (`"0"`, `"1"`, `"true"` or `"false"`).
fn parse_bool(param: &str, value: &str) -> Result<bool, BuildError> {
    match value {
        "0" | "false" => Ok(false),
        "1" | "true" => Ok(true),
        _ => Err(BuildError::BadValue {
            param: param.to_string(),
            value: value.to_string(),
        }),
    }
}

/// A parsed agent specification: a name and an ordered list of `key=value`
/// parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSpec {
    /// The agent's name, e.g. `"greedy-eval"`.
    pub name: String,
    /// Parameters in the order they were given.
    pub params: Vec<(String, String)>,
}

impl AgentSpec {
    /// Parses `text` in the form `name` or `name:k=v,k=v`.
    ///
    /// Keys and values must not contain spaces, `=` or `,`. A value *may*
    /// contain `:` (only the first `:` in the whole text splits `name` from
    /// `rest`, e.g. `tb=<path>` accepts a Windows drive path like `C:\...`),
    /// but never `,` or `=`.
    ///
    /// # Errors
    ///
    /// Returns [`BuildError::Syntax`] if `text` is empty or malformed.
    pub fn parse(text: &str) -> Result<AgentSpec, BuildError> {
        if text.is_empty() {
            return Err(BuildError::Syntax("empty agent specification".to_string()));
        }
        let (name, rest) = match text.split_once(':') {
            Some((name, rest)) => (name, Some(rest)),
            None => (text, None),
        };
        if name.is_empty() {
            return Err(BuildError::Syntax(format!(
                "missing agent name in {text:?}"
            )));
        }

        let mut params = Vec::new();
        if let Some(rest) = rest {
            if rest.is_empty() {
                return Err(BuildError::Syntax(format!(
                    "empty parameter list in {text:?}"
                )));
            }
            for pair in rest.split(',') {
                let (key, value) = pair.split_once('=').ok_or_else(|| {
                    BuildError::Syntax(format!("malformed parameter {pair:?} in {text:?}"))
                })?;
                if key.is_empty() || value.is_empty() {
                    return Err(BuildError::Syntax(format!(
                        "malformed parameter {pair:?} in {text:?}"
                    )));
                }
                params.push((key.to_string(), value.to_string()));
            }
        }

        Ok(AgentSpec {
            name: name.to_string(),
            params,
        })
    }
}

impl fmt::Display for AgentSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)?;
        if !self.params.is_empty() {
            write!(f, ":")?;
            for (i, (k, v)) in self.params.iter().enumerate() {
                if i > 0 {
                    write!(f, ",")?;
                }
                write!(f, "{k}={v}")?;
            }
        }
        Ok(())
    }
}

impl FromStr for AgentSpec {
    type Err = BuildError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        AgentSpec::parse(s)
    }
}

/// Errors from parsing an [`AgentSpec`] or building an agent from one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// No agent with this name is known.
    UnknownAgent(String),
    /// `agent` does not accept a parameter named `param`.
    UnknownParam {
        /// The agent's name.
        agent: String,
        /// The offending parameter name.
        param: String,
    },
    /// `value` could not be parsed for parameter `param`.
    BadValue {
        /// The parameter name.
        param: String,
        /// The value that failed to parse.
        value: String,
    },
    /// The specification text itself was malformed.
    Syntax(String),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::UnknownAgent(name) => write!(f, "unknown agent {name:?}"),
            BuildError::UnknownParam { agent, param } => {
                write!(f, "agent {agent:?} has no parameter {param:?}")
            }
            BuildError::BadValue { param, value } => {
                write!(f, "invalid value {value:?} for parameter {param:?}")
            }
            BuildError::Syntax(msg) => write!(f, "syntax error: {msg}"),
        }
    }
}

impl std::error::Error for BuildError {}

/// Builds an agent from `spec`, combining its `seed` parameter (default `0`)
/// with the arena-provided `seed` via [`mix`].
///
/// `greedy-eval` and `ab` (aliases `ab-classic`, `ab-nnue`) additionally
/// accept every evaluation weight of [`tk_eval::KEYS`] (plus the aliases
/// `row` and `tuzdik`, see [`Weights::set`]), overriding the matching field
/// of [`Weights::default`]. `ab` also accepts `eval=<path>` to load
/// [`Weights::load`] as the base (loose weight parameters override it
/// regardless of their position in the text), `depth` (a search-depth
/// ceiling combined with the caller's [`tk_core::Budget`], see
/// [`crate::ab::AbAgent::new`]), `hash` (transposition-table size in MB),
/// `algo` (`pvs` or `mtdf`), the boolean heuristics `tt_move`,
/// `history`, `aspiration` (`0`/`1`/`true`/`false`), `window`
/// (aspiration half-width) and `extend` (capture extension threshold) —
/// see [`tk_search::Options`] — plus `tb=<path>` (ADR 0014 Paso 4) to load
/// endgame tablebase layers from a ruleset directory via
/// [`crate::ab::AbAgent::with_tablebase`]; unlike the lazy probe itself,
/// this fails fast at build time if `<path>` is not an existing directory.
///
/// `tb=<path>` is also accepted by `az`/`gumbel-az` (Fase 6 Paso 3e), same
/// fail-fast-at-build-time criterion as `ab`'s own (a missing/non-directory
/// path is rejected here, before [`crate::az::AzAgent::with_tablebase`]'s
/// lazy load ever runs): wires a [`tk_tablebase::Probe`] into the agent's
/// [`crate::net_eval::NetworkEvaluator`] as an exact leaf value wherever a
/// position's stones in play fall inside a loaded layer, leaving the policy
/// priors to the network regardless (see that module's doc comment for the
/// stone-margin-to-`[-1, 1]` conversion).
///
/// `nnue=<path>` (Fase 4 Paso 5, ADR 0015 addendum "Paso 5") loads an NNUE
/// network via [`crate::ab::AbAgent::with_nnue`], replacing
/// [`tk_eval::evaluate`] at every leaf; it fails fast at build time if
/// `<path>` does not load as a valid network (not just a missing file: the
/// shape/metadata are validated too). `ab`, `ab-classic` and `ab-nnue` are
/// pure aliases with identical behaviour — `nnue=` is optional on all three
/// — but [`tk_core::Agent::name`] reports `"ab-nnue"` whenever a network was
/// actually loaded and `"ab"` otherwise, regardless of which alias built the
/// agent. `"ab-nnue"` is deliberately absent from [`AGENT_NAMES`]: built with
/// no parameters, it behaves like `"ab"` and reports that name instead.
///
/// `book=<path>` (Fase 6 Paso 4, ADR 0018 D3) loads an opening book via
/// [`crate::ab::AbAgent::with_book`] (also accepted by `az`/`gumbel-az`,
/// below): when the position being chosen for is covered, the agent plays a
/// weighted-random recorded move instead of searching at all. Optional and
/// explicit, same fail-fast-at-build-time criterion as `tb=`/`nnue=`.
///
/// `mcts`/`uct` (ADR 0016 D2, Fase 5 Paso 1) are pure aliases for the
/// network-free MCTS baseline agent ([`crate::mcts::MctsAgent`]):
/// [`tk_core::Agent::name`] always reports `"uct"`, the canonical name in
/// [`AGENT_NAMES`] (`"mcts"` is accepted here but not listed there, the same
/// convention as `"ab-nnue"`). They accept `simulations` (simulations per
/// move, default [`crate::mcts::DEFAULT_SIMULATIONS`]) and `c` (UCT
/// exploration constant, default [`crate::mcts::DEFAULT_C`]).
///
/// `az`/`gumbel-az` (ADR 0016 D7-D8, Fase 5 Paso 4) are pure aliases for the
/// Gumbel AlphaZero agent ([`crate::az::AzAgent`]): [`tk_core::Agent::name`]
/// always reports `"az"`, the canonical name in [`AGENT_NAMES`]
/// (`"gumbel-az"` is accepted here but not listed there, the same convention
/// as `"mcts"`). They require `net=<path.onnx>`, which loads the
/// policy/value network via [`tk_net::PolicyValueNet::load`] and fails fast
/// at build time if it does not load (shape/type validation included, same
/// criterion as `nnue=`); there is no network-free fallback, `uct` is the
/// baseline for that. They also accept `simulations` (root budget `N`,
/// default [`crate::az::DEFAULT_ROOT_SIMULATIONS`], must be at least `1`),
/// `m` (ceiling on the initial Gumbel top-*k* candidates, default
/// [`crate::az::DEFAULT_M`], must be at least `2`: ADR 0016 addendum "Paso
/// 4" fixes `m = min(16, legal_moves)`, and `m < 2` builds an agent that
/// searches nothing), `c_visit` (default [`crate::az::DEFAULT_C_VISIT`]),
/// `c_scale` (default [`crate::az::DEFAULT_C_SCALE`]), `c_puct` (PUCT
/// constant at non-root nodes, default [`crate::az::DEFAULT_C_PUCT`]) and
/// `normalise_q` (`true`/`false`, default
/// [`crate::az::DEFAULT_NORMALISE_Q`]; see
/// [`tk_search::mcts::GumbelOptions::normalise_q`]). They also accept
/// `book=<path>` (see above), loaded via [`crate::az::AzAgent::with_book`].
///
/// # Errors
///
/// See [`BuildError`].
pub fn build(spec: &AgentSpec, seed: u64) -> Result<Box<dyn Agent>, BuildError> {
    let mut spec_seed: u64 = 0;
    let mut weights = Weights::default();

    let is_greedy_eval = spec.name == "greedy-eval";
    let is_ab = spec.name == "ab" || spec.name == "ab-classic" || spec.name == "ab-nnue";
    let is_uct = spec.name == "mcts" || spec.name == "uct";
    let is_az = spec.name == "az" || spec.name == "gumbel-az";
    let accepts_weights = is_greedy_eval || is_ab;

    // `eval=` loads a weights file into the default weights; it is applied
    // first, so that any loose weight parameter given alongside it (in
    // either order in the text) overrides the file, not the other way
    // around.
    if is_ab {
        if let Some((_, path)) = spec.params.iter().find(|(k, _)| k == "eval") {
            weights = Weights::load(path).map_err(|_| BuildError::BadValue {
                param: "eval".to_string(),
                value: path.clone(),
            })?;
        }
    }

    let mut opts = Options::default();
    let mut depth_cap: Option<u8> = None;
    let mut tb_path: Option<String> = None;
    let mut nnue_path: Option<String> = None;
    let mut book_path: Option<String> = None;
    let mut uct_simulations = DEFAULT_SIMULATIONS;
    let mut uct_c = DEFAULT_C;
    let mut az_net_path: Option<String> = None;
    let mut az_root_simulations = DEFAULT_ROOT_SIMULATIONS;
    let mut az_m = DEFAULT_M;
    let mut az_c_visit = DEFAULT_C_VISIT;
    let mut az_c_scale = DEFAULT_C_SCALE;
    let mut az_c_puct = DEFAULT_C_PUCT;
    let mut az_normalise_q = DEFAULT_NORMALISE_Q;

    for (key, value) in &spec.params {
        match key.as_str() {
            "seed" => {
                spec_seed = value.parse::<u64>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "simulations" if is_uct => {
                uct_simulations = value.parse::<u32>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "c" if is_uct => {
                uct_c = value.parse::<f32>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "net" if is_az => {
                az_net_path = Some(value.clone());
            }
            "simulations" if is_az => {
                az_root_simulations = value.parse::<u32>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "m" if is_az => {
                az_m = value.parse::<usize>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "c_visit" if is_az => {
                az_c_visit = value.parse::<f32>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "c_scale" if is_az => {
                az_c_scale = value.parse::<f32>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "c_puct" if is_az => {
                az_c_puct = value.parse::<f32>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "normalise_q" if is_az => {
                az_normalise_q = value.parse::<bool>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "eval" if is_ab => {
                // Already handled above.
            }
            "depth" if is_ab => {
                depth_cap = Some(value.parse::<u8>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?);
            }
            "hash" if is_ab => {
                opts.hash_mb = value.parse::<usize>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "algo" if is_ab => {
                opts.algo = match value.as_str() {
                    "pvs" => Algo::Pvs,
                    "mtdf" => Algo::Mtdf,
                    _ => {
                        return Err(BuildError::BadValue {
                            param: key.clone(),
                            value: value.clone(),
                        })
                    }
                };
            }
            "tt_move" if is_ab => opts.tt_move = parse_bool(key, value)?,
            "history" if is_ab => opts.history = parse_bool(key, value)?,
            "aspiration" if is_ab => opts.aspiration = parse_bool(key, value)?,
            "window" if is_ab => {
                opts.aspiration_window =
                    value.parse::<i32>().map_err(|_| BuildError::BadValue {
                        param: key.clone(),
                        value: value.clone(),
                    })?;
            }
            "extend" if is_ab => {
                opts.extend_capture = value.parse::<u8>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "tb" if is_ab || is_az => {
                if !std::path::Path::new(value).is_dir() {
                    return Err(BuildError::BadValue {
                        param: key.clone(),
                        value: value.clone(),
                    });
                }
                tb_path = Some(value.clone());
            }
            "nnue" if is_ab => {
                nnue_path = Some(value.clone());
            }
            "book" if is_ab || is_az => {
                book_path = Some(value.clone());
            }
            key if accepts_weights
                && (weights.get(key).is_some() || key == "row" || key == "tuzdik") =>
            {
                weights.set(key, value).map_err(|_| BuildError::BadValue {
                    param: key.to_string(),
                    value: value.clone(),
                })?;
            }
            other => {
                return Err(BuildError::UnknownParam {
                    agent: spec.name.clone(),
                    param: other.to_string(),
                });
            }
        }
    }

    let effective_seed = mix(spec_seed ^ seed);
    match spec.name.as_str() {
        "random" => Ok(Box::new(RandomAgent::new(effective_seed))),
        "greedy-capture" => Ok(Box::new(GreedyCapture::new(effective_seed))),
        "greedy-eval" => Ok(Box::new(GreedyEval::new(effective_seed, weights))),
        "ab" | "ab-classic" | "ab-nnue" => {
            let mut agent = AbAgent::new(weights, opts, depth_cap);
            if let Some(path) = tb_path {
                agent = agent.with_tablebase(path);
            }
            if let Some(path) = nnue_path {
                agent = agent.with_nnue(&path).map_err(|_| BuildError::BadValue {
                    param: "nnue".to_string(),
                    value: path.clone(),
                })?;
            }
            if let Some(path) = book_path {
                agent =
                    agent
                        .with_book(&path, effective_seed)
                        .map_err(|_| BuildError::BadValue {
                            param: "book".to_string(),
                            value: path.clone(),
                        })?;
            }
            Ok(Box::new(agent))
        }
        "mcts" | "uct" => Ok(Box::new(MctsAgent::new(
            uct_simulations,
            uct_c,
            effective_seed,
        ))),
        "az" | "gumbel-az" => {
            // `net=` is mandatory (ADR 0016 D3: the network comes in by
            // path). There is no network-free fallback on purpose: without
            // one this agent has no policy priors to sample Gumbel
            // candidates from, so it would not be a Gumbel AlphaZero agent
            // at all — `uct` is the network-free baseline.
            let path = az_net_path.ok_or_else(|| {
                BuildError::Syntax(format!(
                    "agent {:?} requires the mandatory parameter net=<path.onnx>",
                    spec.name
                ))
            })?;
            // `m < 2` (ADR 0016 addendum "Paso 4" fixes `m = min(16,
            // legal_moves)`, which is never below 2 for a position with more
            // than one legal move) and `simulations = 0` both build an
            // agent that searches nothing: with `m_initial = 1` the phase
            // loop never runs (`nodes = 0`) and the move played is a bare
            // sample from the raw policy, not a Gumbel AlphaZero search.
            // Out of specification, rejected instead of silently accepted.
            if az_m < 2 {
                return Err(BuildError::BadValue {
                    param: "m".to_string(),
                    value: az_m.to_string(),
                });
            }
            if az_root_simulations == 0 {
                return Err(BuildError::BadValue {
                    param: "simulations".to_string(),
                    value: az_root_simulations.to_string(),
                });
            }
            let net = PolicyValueNet::load(&path).map_err(|_| BuildError::BadValue {
                param: "net".to_string(),
                value: path.clone(),
            })?;
            let gumbel = GumbelOptions {
                root_simulations: az_root_simulations,
                m: az_m,
                c_visit: az_c_visit,
                c_scale: az_c_scale,
                c_puct: az_c_puct,
                normalise_q: az_normalise_q,
            };
            let mut agent = AzAgent::new(net, gumbel, effective_seed);
            if let Some(path) = tb_path {
                agent = agent.with_tablebase(path);
            }
            if let Some(path) = book_path {
                agent = agent.with_book(&path).map_err(|_| BuildError::BadValue {
                    param: "book".to_string(),
                    value: path.clone(),
                })?;
            }
            Ok(Box::new(agent))
        }
        other => Err(BuildError::UnknownAgent(other.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reads_name_and_params() {
        let spec = AgentSpec::parse("greedy-eval:seed=7,kazan=50").unwrap();
        assert_eq!(spec.name, "greedy-eval");
        assert_eq!(
            spec.params,
            vec![
                ("seed".to_string(), "7".to_string()),
                ("kazan".to_string(), "50".to_string()),
            ]
        );
    }

    #[test]
    fn display_reproduces_the_canonical_form() {
        let text = "greedy-eval:seed=7,kazan=50";
        assert_eq!(AgentSpec::parse(text).unwrap().to_string(), text);
        assert_eq!(AgentSpec::parse("random").unwrap().to_string(), "random");
    }

    /// Extracts the error from a `build` result, panicking (with the agent
    /// alive but unnamed) if it unexpectedly succeeded.
    fn expect_build_err(spec: &AgentSpec) -> BuildError {
        match build(spec, 0) {
            Err(e) => e,
            Ok(_) => panic!("expected build({spec}) to fail"),
        }
    }

    #[test]
    fn build_rejects_unknown_agents() {
        let spec = AgentSpec::parse("nonexistent").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::UnknownAgent("nonexistent".to_string())
        );
    }

    #[test]
    fn build_rejects_unknown_params() {
        let spec = AgentSpec::parse("random:foo=1").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::UnknownParam {
                agent: "random".to_string(),
                param: "foo".to_string(),
            }
        );
    }

    #[test]
    fn build_rejects_bad_values() {
        let spec = AgentSpec::parse("random:seed=x").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "seed".to_string(),
                value: "x".to_string(),
            }
        );
    }

    #[test]
    fn build_produces_agents_with_matching_names() {
        for name in AGENT_NAMES {
            // `az` is the one name that does not build bare: `net=` is
            // mandatory (ADR 0016 D3, there is no network-free fallback),
            // so it is the only one given a parameter here.
            let text = if *name == "az" {
                format!("az:net={}", dummy_net_path())
            } else {
                (*name).to_string()
            };
            let spec = AgentSpec::parse(&text).unwrap();
            let agent = build(&spec, 0).unwrap();
            assert_eq!(agent.name(), *name);
        }
    }

    #[test]
    fn mcts_and_uct_are_aliases_reporting_the_canonical_name() {
        let mcts = build(&AgentSpec::parse("mcts").unwrap(), 0).unwrap();
        let uct = build(&AgentSpec::parse("uct").unwrap(), 0).unwrap();
        assert_eq!(mcts.name(), "uct");
        assert_eq!(uct.name(), "uct");
    }

    #[test]
    fn uct_accepts_simulations_and_c_params() {
        let spec = AgentSpec::parse("uct:simulations=32,c=1.0").unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "uct");
    }

    #[test]
    fn uct_rejects_unknown_params() {
        let spec = AgentSpec::parse("uct:foo=1").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::UnknownParam {
                agent: "uct".to_string(),
                param: "foo".to_string(),
            }
        );
    }

    #[test]
    fn ab_spec_builds_with_search_and_weight_params() {
        let spec = AgentSpec::parse("ab:depth=3,hash=8,mobility=0,algo=mtdf").unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "ab");
    }

    #[test]
    fn ab_classic_is_an_alias_for_ab() {
        let spec = AgentSpec::parse("ab-classic:depth=2").unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "ab");
    }

    #[test]
    fn ab_rejects_unknown_params() {
        let spec = AgentSpec::parse("ab:foo=1").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::UnknownParam {
                agent: "ab".to_string(),
                param: "foo".to_string(),
            }
        );
    }

    #[test]
    fn ab_rejects_a_missing_weights_file() {
        let spec = AgentSpec::parse("ab:eval=/no/existe.yaml").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "eval".to_string(),
                value: "/no/existe.yaml".to_string(),
            }
        );
    }

    #[test]
    fn ab_spec_depth_limits_a_larger_budget() {
        use tk_core::{Agent, Budget, Position, Ruleset};

        let rs = Ruleset::kazakh();
        let spec = AgentSpec::parse("ab:depth=2").unwrap();
        let mut agent = build(&spec, 0).unwrap();
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, Budget::depth(5));
        assert_eq!(report.depth, 2);
    }

    #[test]
    fn ab_accepts_an_existing_tablebase_directory() {
        // A dedicated subdirectory, not the bare `temp_dir()`: `AgentSpec`
        // values must not contain `,` or `=` (doc comment above), and a raw
        // OS temp path is not guaranteed to avoid those on every platform.
        let dir = std::env::temp_dir().join("tk-agents-spec-tb-test");
        std::fs::create_dir_all(&dir).expect("mkdir");
        let spec = AgentSpec::parse(&format!("ab:tb={}", dir.display())).unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "ab");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ab_rejects_a_missing_tablebase_directory() {
        let spec = AgentSpec::parse("ab:tb=/no/existe/directorio").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "tb".to_string(),
                value: "/no/existe/directorio".to_string(),
            }
        );
    }

    /// Path to the real Bestemshi network fixture already used by
    /// `tk-nnue`'s own tests (Fase 4 Paso 4).
    fn reference_nnue_path() -> String {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tk-nnue/tests/fixtures/reference.safetensors"
        )
        .to_string()
    }

    #[test]
    fn ab_accepts_an_existing_nnue_network() {
        let spec = AgentSpec::parse(&format!("ab:nnue={}", reference_nnue_path())).unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "ab-nnue");
    }

    #[test]
    fn ab_nnue_with_param_also_builds_and_reports_ab_nnue() {
        let spec = AgentSpec::parse(&format!("ab-nnue:nnue={}", reference_nnue_path())).unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "ab-nnue");
    }

    #[test]
    fn ab_nnue_without_param_falls_back_to_the_classic_evaluator() {
        let spec = AgentSpec::parse("ab-nnue").unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "ab");
    }

    #[test]
    fn ab_rejects_a_network_that_fails_to_load() {
        let spec = AgentSpec::parse("ab:nnue=/no/existe.safetensors").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "nnue".to_string(),
                value: "/no/existe.safetensors".to_string(),
            }
        );
    }

    #[test]
    fn ab_classic_also_accepts_nnue_and_reports_ab_nnue() {
        let spec = AgentSpec::parse(&format!("ab-classic:nnue={}", reference_nnue_path())).unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "ab-nnue");
    }

    #[test]
    fn two_ab_agents_agree_on_the_same_position() {
        use tk_core::{Agent, Budget, Position, Ruleset};

        let rs = Ruleset::kazakh();
        let spec = AgentSpec::parse("ab:depth=4").unwrap();
        let mut agent_a = build(&spec, 0).unwrap();
        let mut agent_b = build(&spec, 0).unwrap();
        agent_a.new_game(&rs);
        agent_b.new_game(&rs);
        let pos = Position::initial(&rs);
        let report_a = agent_a.choose(&pos, Budget::UNLIMITED);
        let report_b = agent_b.choose(&pos, Budget::UNLIMITED);
        assert_eq!(report_a, report_b);
    }

    /// Path to the minimal untrained network fixture already used by
    /// `tk-net`'s own tests (Fase 5 Paso 2).
    fn dummy_net_path() -> String {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tk-net/tests/fixtures/dummy.onnx"
        )
        .to_string()
    }

    #[test]
    fn az_and_gumbel_az_are_aliases_reporting_the_canonical_name() {
        let net = dummy_net_path();
        let az = build(&AgentSpec::parse(&format!("az:net={net}")).unwrap(), 0).unwrap();
        let gumbel = build(
            &AgentSpec::parse(&format!("gumbel-az:net={net}")).unwrap(),
            0,
        )
        .unwrap();
        assert_eq!(az.name(), "az");
        assert_eq!(gumbel.name(), "az");
    }

    #[test]
    fn az_requires_a_network_path() {
        // `net=` is mandatory: without priors there is nothing to sample
        // Gumbel candidates from, so there is no network-free fallback.
        let err = expect_build_err(&AgentSpec::parse("az").unwrap());
        assert!(
            matches!(err, BuildError::Syntax(ref msg) if msg.contains("net=")),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn az_rejects_a_network_that_fails_to_load() {
        let spec = AgentSpec::parse("az:net=/no/existe/red.onnx").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "net".to_string(),
                value: "/no/existe/red.onnx".to_string(),
            }
        );
    }

    #[test]
    fn az_accepts_the_gumbel_params() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!(
            "az:net={net},simulations=16,m=4,c_visit=10.0,c_scale=0.5,c_puct=2.0,normalise_q=true"
        ))
        .unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "az");
    }

    #[test]
    fn az_rejects_m_below_two() {
        // ADR 0016 addendum "Paso 4" fixes `m = min(16, legal_moves)`, never
        // below 2 for a position with more than one legal move; `m < 2`
        // would build an agent whose phase loop never runs (`nodes = 0`,
        // the move played is a bare policy sample, not a search).
        let net = dummy_net_path();
        for bad_m in ["0", "1"] {
            let spec = AgentSpec::parse(&format!("az:net={net},m={bad_m}")).unwrap();
            assert_eq!(
                expect_build_err(&spec),
                BuildError::BadValue {
                    param: "m".to_string(),
                    value: bad_m.to_string(),
                },
                "m={bad_m} should be rejected"
            );
        }
    }

    #[test]
    fn az_rejects_zero_simulations() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},simulations=0")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "simulations".to_string(),
                value: "0".to_string(),
            }
        );
    }

    #[test]
    fn az_rejects_unknown_params() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},foo=1")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::UnknownParam {
                agent: "az".to_string(),
                param: "foo".to_string(),
            }
        );
    }

    #[test]
    fn az_accepts_an_existing_tablebase_directory() {
        let net = dummy_net_path();
        let dir = std::env::temp_dir().join("tk-agents-spec-az-tb-test");
        std::fs::create_dir_all(&dir).expect("mkdir");
        let spec = AgentSpec::parse(&format!("az:net={net},tb={}", dir.display())).unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "az");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn az_rejects_a_missing_tablebase_directory() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},tb=/no/existe/directorio")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "tb".to_string(),
                value: "/no/existe/directorio".to_string(),
            }
        );
    }

    #[test]
    fn az_built_from_a_spec_plays_a_legal_move() {
        use tk_core::{Budget, Position, Ruleset};

        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},simulations=16,m=4")).unwrap();
        let mut agent = build(&spec, 0).unwrap();
        let rs = Ruleset::kazakh();
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, Budget::nodes(32));
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
    }
}

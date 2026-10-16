//! Text specification and factory for the agents in this crate.
//!
//! An [`AgentSpec`] is the parsed form of a command-line-style string such as
//! `greedy-eval:seed=7,kazan=50`; [`build`] turns one into a boxed
//! [`Agent`].

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use tk_core::{Agent, Budget, BudgetError};
use tk_eval::Weights;
use tk_net::PolicyValueNet;
use tk_search::mcts::{EarlyStopHeuristic, GumbelOptions, TreeBytes};
use tk_search::{Algo, Options};

use crate::ab::AbAgent;
use crate::az::{
    AzAgent, DEFAULT_C_BASE, DEFAULT_C_PUCT, DEFAULT_C_SCALE, DEFAULT_C_VISIT,
    DEFAULT_EARLY_STOP_SATURATION, DEFAULT_LONG_MS, DEFAULT_M, DEFAULT_NORMALISE_Q,
    DEFAULT_ROOT_SIMULATIONS, MAX_THREADS,
};
use crate::greedy::{GreedyCapture, GreedyEval};
use crate::mcts::{MctsAgent, DEFAULT_C};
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

/// Everything [`parse_params`] extracts from an [`AgentSpec`]'s `params`,
/// before any agent-specific construction happens: the single place
/// defaults and the effective seed are decided (Fase 7 Bloque 2, ADR 0016
/// addendum "Bloque 2" — the refactor that gives [`build_az`] a concrete
/// [`AzAgent`] to return without a second, drifting copy of `az`'s own
/// defaults/seed formula; see that function's own doc comment for why this
/// exists). Not every field is relevant to every agent kind (e.g. `weights`
/// means nothing to `az`) — the same way the parsing loop below already
/// tolerates a field it does not need, a caller just never reads it.
struct ParsedSpec {
    weights: Weights,
    opts: Options,
    depth_cap: Option<u8>,
    tb_path: Option<String>,
    nnue_path: Option<String>,
    book_path: Option<String>,
    uct_c: f32,
    az_net_path: Option<String>,
    /// `long_net=<path>`: the network for long time budgets
    /// ([`crate::az::AzAgent::with_long_net`]).
    az_long_net_path: Option<String>,
    /// `long_ms=<ms>` (`> 0`): the time budget from which the long network
    /// plays; `None` when not given (default [`DEFAULT_LONG_MS`]). Only
    /// valid together with `long_net=`.
    az_long_ms: Option<u64>,
    az_root_simulations: u32,
    az_m: usize,
    az_c_visit: f32,
    az_c_scale: f32,
    az_c_puct: f32,
    az_c_base: Option<f32>,
    az_normalise_q: bool,
    /// `Some(n)` when `early_stop_rounds=n` was given (`n > 0`); `None`
    /// (the default, matching [`tk_search::mcts::GumbelOptions::early_stop`])
    /// otherwise. See [`parse_params`]'s own handling of `early_stop_rounds`/
    /// `early_stop_saturation` for exactly how the two combine.
    az_early_stop_rounds: Option<u32>,
    az_early_stop_saturation: f32,
    /// `Some(d)` when `movetime=<ms>` was given (`ms > 0`), `None` (the
    /// default: the caller's own [`tk_core::Budget::time`] applies
    /// unmodified) otherwise. Caps the wall-clock time [`crate::az::AzAgent`]
    /// actually spends per move, letting an arena run a single common `--tc
    /// movetime=` for both sides while one of them is given a smaller
    /// effective budget (roadmap 1.1: `az` at budget `2T` against `az` at
    /// budget `T`, both under `--tc movetime=2T` so neither loses on time).
    az_movetime: Option<Duration>,
    /// `Some(n)` when `nodes=<n>` was given (`n > 0`), `None` (the default:
    /// the caller's own [`tk_core::Budget::nodes`] applies unmodified)
    /// otherwise. Twin of `az_movetime` for `--tc nodes=` scaling runs
    /// (roadmap 1.1): caps the number of nodes [`crate::az::AzAgent`]
    /// actually spends per move, letting an arena run a single common `--tc
    /// nodes=` for both sides while one of them is given a smaller effective
    /// budget (`az` at `2N` against `az` at `N`, both under `--tc nodes=2N`).
    az_nodes: Option<u64>,
    /// `threads=<n>` (`1..=MAX_THREADS`, default 1): total search threads
    /// [`crate::az::AzAgent`] uses for one move
    /// ([`crate::az::AzAgent::with_threads`]).
    az_threads: usize,
    /// `tree_mb=<MiB>` (default 1024): the byte cap of one search tree
    /// ([`crate::az::AzAgent::with_tree_bytes`]).
    az_tree_bytes: TreeBytes,
    /// `mix(spec_seed ^ seed)`: `spec_seed` is the spec's own `seed=`
    /// parameter (default `0`), `seed` is the caller-supplied one — the
    /// same combination every agent kind uses, computed exactly once here.
    effective_seed: u64,
}

/// Parses every parameter [`build`]/[`build_az`] recognise for `spec`,
/// gated by which agent kind `spec.name` actually is (an unrecognised
/// combination of name and parameter is [`BuildError::UnknownParam`], same
/// as before this function existed as its own thing — this is a pure
/// extraction, not a behaviour change).
///
/// # Errors
/// See [`BuildError`].
fn parse_params(spec: &AgentSpec, seed: u64) -> Result<ParsedSpec, BuildError> {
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
    let mut uct_c = DEFAULT_C;
    let mut az_net_path: Option<String> = None;
    let mut az_long_net_path: Option<String> = None;
    let mut az_long_ms: Option<u64> = None;
    let mut az_root_simulations = DEFAULT_ROOT_SIMULATIONS;
    let mut az_m = DEFAULT_M;
    let mut az_c_visit = DEFAULT_C_VISIT;
    let mut az_c_scale = DEFAULT_C_SCALE;
    let mut az_c_puct = DEFAULT_C_PUCT;
    let mut az_c_base = DEFAULT_C_BASE;
    let mut az_normalise_q = DEFAULT_NORMALISE_Q;
    let mut az_early_stop_rounds: Option<u32> = None;
    let mut az_early_stop_saturation = DEFAULT_EARLY_STOP_SATURATION;
    let mut az_movetime: Option<Duration> = None;
    let mut az_nodes: Option<u64> = None;
    let mut az_threads: usize = 1;
    let mut az_tree_bytes = TreeBytes::default();

    for (key, value) in &spec.params {
        match key.as_str() {
            "seed" => {
                spec_seed = value.parse::<u64>().map_err(|_| BuildError::BadValue {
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
            "c_base" if is_az => {
                let base = value.parse::<f32>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
                if base.is_nan() || base <= 0.0 {
                    // `c_base <= 0.0` (including NaN) makes AlphaZero's
                    // growing-exploration schedule (`Selection::Puct`'s own
                    // doc comment) divide by a non-positive number inside
                    // the logarithm: out of specification, rejected instead
                    // of silently producing NaN/negative coefficients.
                    return Err(BuildError::BadValue {
                        param: key.clone(),
                        value: value.clone(),
                    });
                }
                az_c_base = Some(base);
            }
            "normalise_q" if is_az => {
                az_normalise_q = value.parse::<bool>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "early_stop_rounds" if is_az => {
                let rounds = value.parse::<u32>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
                if rounds == 0 {
                    // `0` stable rounds is not "always stop instantly" by
                    // this crate's own convention, it is "not set" (`None`)
                    // spelled out explicitly and wrong either way it might
                    // be read: reject it rather than silently reinterpreting
                    // it as `1`.
                    return Err(BuildError::BadValue {
                        param: key.clone(),
                        value: value.clone(),
                    });
                }
                az_early_stop_rounds = Some(rounds);
            }
            "early_stop_saturation" if is_az => {
                az_early_stop_saturation =
                    value.parse::<f32>().map_err(|_| BuildError::BadValue {
                        param: key.clone(),
                        value: value.clone(),
                    })?;
            }
            "long_net" if is_az => {
                az_long_net_path = Some(value.clone());
            }
            "long_ms" if is_az => {
                let ms = value.parse::<u64>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
                if ms == 0 {
                    return Err(BuildError::BadValue {
                        param: key.clone(),
                        value: value.clone(),
                    });
                }
                az_long_ms = Some(ms);
            }
            "movetime" if is_az => {
                let ms = value.parse::<u64>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
                if ms == 0 {
                    return Err(BuildError::BadValue {
                        param: key.clone(),
                        value: value.clone(),
                    });
                }
                az_movetime = Some(Duration::from_millis(ms));
            }
            "nodes" if is_az => {
                let n = value.parse::<u64>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
                if n == 0 {
                    return Err(BuildError::BadValue {
                        param: key.clone(),
                        value: value.clone(),
                    });
                }
                az_nodes = Some(n);
            }
            "threads" if is_az => {
                let n = value.parse::<usize>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
                if !(1..=MAX_THREADS).contains(&n) {
                    return Err(BuildError::BadValue {
                        param: key.clone(),
                        value: value.clone(),
                    });
                }
                az_threads = n;
            }
            "tree_mb" if is_az => {
                let bad = || BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                };
                let mib = value.parse::<usize>().map_err(|_| bad())?;
                az_tree_bytes = TreeBytes::from_mib(mib).map_err(|_| bad())?;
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

    Ok(ParsedSpec {
        weights,
        opts,
        depth_cap,
        tb_path,
        nnue_path,
        book_path,
        uct_c,
        az_net_path,
        az_long_net_path,
        az_long_ms,
        az_root_simulations,
        az_m,
        az_c_visit,
        az_c_scale,
        az_c_puct,
        az_c_base,
        az_normalise_q,
        az_early_stop_rounds,
        az_early_stop_saturation,
        az_movetime,
        az_nodes,
        az_threads,
        az_tree_bytes,
        effective_seed: mix(spec_seed ^ seed),
    })
}

/// Builds an agent from `spec`, combining its `seed` parameter (default `0`)
/// with the arena-provided `seed` via [`mix`]. See `parse_params` for what
/// every parameter this recognises means; this function's own job is just
/// turning the parsed result into the right concrete agent kind, boxed.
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
/// convention as `"ab-nnue"`). They accept `c` (UCT exploration constant,
/// default [`crate::mcts::DEFAULT_C`]); there is no `simulations` parameter
/// (roadmap §5): the caller's [`tk_core::Budget`] must itself set a time or
/// node limit, this agent ignoring depth, same as `az`/`gumbel-az`.
///
/// `az`/`gumbel-az` (ADR 0016 D7-D8, Fase 5 Paso 4) are pure aliases for the
/// Gumbel AlphaZero agent ([`crate::az::AzAgent`]): [`tk_core::Agent::name`]
/// always reports `"az"`, the canonical name in [`AGENT_NAMES`]
/// (`"gumbel-az"` is accepted here but not listed there, the same convention
/// as `"mcts"`). They require `net=<path.safetensors>`, which loads the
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
/// constant at non-root nodes, default [`crate::az::DEFAULT_C_PUCT`]),
/// `c_base` (roadmap 4.7: AlphaZero's growing-exploration `c_base`, must
/// parse as a strictly positive `f32`; default
/// [`crate::az::DEFAULT_C_BASE`], 2000 — see [`tk_search::mcts::Selection::Puct`]'s own doc comment for
/// the formula once given) and `normalise_q` (`true`/`false`, default
/// [`crate::az::DEFAULT_NORMALISE_Q`]; see
/// [`tk_search::mcts::GumbelOptions::normalise_q`]). They also accept
/// `book=<path>` (see above), loaded via [`crate::az::AzAgent::with_book`].
///
/// `early_stop_rounds=<n>` (Fase 7 Bloque 4, ADR 0016 addendum "Bloque 4")
/// turns on [`tk_search::mcts::GumbelOptions::early_stop`] — off
/// ([`None`]) unless given, `n = 0` rejected outright (see this function's
/// own handling in `parse_params`) — with
/// [`tk_search::mcts::EarlyStopHeuristic::stable_rounds`] set to `n`.
/// `early_stop_saturation=<f32>` sets
/// [`tk_search::mcts::EarlyStopHeuristic::saturation`], default
/// [`crate::az::DEFAULT_EARLY_STOP_SATURATION`] when `early_stop_rounds` is
/// given without it; given without `early_stop_rounds`, it parses but has
/// no effect, same as any other unused knob of a feature that is off. See
/// [`tk_search::mcts::EarlyStopHeuristic`]'s own doc comment before turning
/// this on: it is a heuristic, not a proof, and this project's rule is that
/// a change of playing strength moves only behind an SPRT — nothing in this
/// crate has run one for this yet.
///
/// `movetime=<ms>` (roadmap 1.1) caps the wall-clock time `az`/`gumbel-az`
/// actually spends per move via [`crate::az::AzAgent::with_movetime_cap`],
/// regardless of the caller's own [`tk_core::Budget::time`]: it only ever
/// shrinks that budget (or supplies one, if the caller gave none), it never
/// grows it. This lets an arena run a single `--tc movetime=` for both
/// agents while one of them plays at a smaller effective budget, without
/// either side losing on time against the referee's clock, which is measured
/// against the common `--tc` value. `ms` must be greater than `0`.
///
/// This key is meant for `--tc movetime=`/`clock=` runs only. Combined with
/// `--tc nodes=` it still applies: `AzAgent::effective_budget` adds a real
/// wall-clock cut on top of the node limit, which makes the number of
/// completed simulations depend on how fast the machine happens to be at the
/// time, not just on the node count — the same reproducibility `--threads T`
/// otherwise guarantees byte-for-byte against `--threads 1`
/// (`tournament.rs`'s own test of that) stops holding for this agent once
/// `movetime=` is given under `nodes=`.
///
/// `nodes=<n>` (roadmap 1.1) is the twin of `movetime=` for `--tc nodes=`
/// scaling curves measured at fixed nodes rather than under a clock: it caps
/// the number of nodes `az`/`gumbel-az` actually spends per move via
/// [`crate::az::AzAgent::with_nodes_cap`], regardless of the caller's own
/// [`tk_core::Budget::nodes`] — it only ever shrinks that budget (or
/// supplies one, if the caller gave none), it never grows it. This lets an
/// arena run a single `--tc nodes=` for both agents while one of them plays
/// at a smaller effective node budget (`az:...,nodes=N` under `--tc
/// nodes=2N`). `n` must be greater than `0`. Combined with a clock
/// (`movetime=`/`--tc movetime=`) it acts as a node cap under time, same as
/// any other [`tk_core::Budget::nodes`] value would.
///
/// `long_net=<path.safetensors>` (roadmap §10 item 5) gives `az` a second
/// network, loaded eagerly with the same failure criterion as `net=`, that
/// plays every move whose time budget is at least `long_ms=<ms>` (default
/// [`DEFAULT_LONG_MS`], must be greater than `0`; an error without
/// `long_net=`); see [`crate::az::AzAgent::with_long_net`]. Without a caller
/// time budget (nodes or depth only) the main network plays, even with a
/// `movetime=` cap.
///
/// `threads=<n>` (roadmap 4.3, `1..=64`, default 1) is the total number of
/// search threads `az`/`gumbel-az` uses for one move
/// ([`crate::az::AzAgent::with_threads`]). At fixed nodes the result is
/// identical to `threads=1`; under a clock, more threads buy more search, so
/// a clocked match must not oversubscribe the machine ([`search_threads`]
/// tells a caller how many threads a spec asks for). It is rejected for every
/// other agent kind; `tkp:` external engines take the TKP option `Threads`
/// instead.
///
/// `tree_mb=<MiB>` (roadmap 4.8, default 1024) is the most memory, in
/// mebibytes, one search tree of `az`/`gumbel-az` may hold
/// ([`crate::az::AzAgent::with_tree_bytes`]). Below the cap it changes
/// nothing; past it the search stops growing its tree. The default is fixed
/// (not scaled to the machine) so a measurement reproduces. A size the 32-bit
/// node and edge indices cannot address, or zero, is rejected. It is rejected
/// for every other agent kind.
///
/// `az`/`gumbel-az` always keeps its tree between moves and resumes onto a
/// subtree of it whenever the position it is asked to search from is exactly
/// one covered by that subtree (roadmap 4.1, measured +15.9 Elo at fixed
/// nodes over always searching fresh): there is no parameter to turn this
/// off.
///
/// See [`build_az`] for a sibling of this function that returns the
/// concrete [`AzAgent`] instead of a boxed [`Agent`], for a caller that
/// needs more than the trait gives access to.
///
/// # Errors
///
/// See [`BuildError`].
pub fn build(spec: &AgentSpec, seed: u64) -> Result<Box<dyn Agent>, BuildError> {
    let p = parse_params(spec, seed)?;
    match spec.name.as_str() {
        "random" => Ok(Box::new(RandomAgent::new(p.effective_seed))),
        "greedy-capture" => Ok(Box::new(GreedyCapture::new(p.effective_seed))),
        "greedy-eval" => Ok(Box::new(GreedyEval::new(p.effective_seed, p.weights))),
        "ab" | "ab-classic" | "ab-nnue" => {
            let mut agent = AbAgent::new(p.weights, p.opts, p.depth_cap);
            if let Some(path) = p.tb_path {
                agent = agent.with_tablebase(path);
            }
            if let Some(path) = p.nnue_path {
                agent = agent.with_nnue(&path).map_err(|_| BuildError::BadValue {
                    param: "nnue".to_string(),
                    value: path.clone(),
                })?;
            }
            if let Some(path) = p.book_path {
                agent = agent.with_book(&path).map_err(|_| BuildError::BadValue {
                    param: "book".to_string(),
                    value: path.clone(),
                })?;
            }
            Ok(Box::new(agent))
        }
        "mcts" | "uct" => Ok(Box::new(MctsAgent::new(p.uct_c, p.effective_seed))),
        "az" | "gumbel-az" => Ok(Box::new(construct_az(spec, p)?)),
        other => Err(BuildError::UnknownAgent(other.to_string())),
    }
}

/// The `"az"`/`"gumbel-az"` arm of [`build`], extracted so [`build_az`] can
/// call it too without a second copy of the same construction (Fase 7
/// Bloque 2): this is the *only* place an [`AzAgent`] gets built from a
/// [`ParsedSpec`], regardless of whether the caller wanted a boxed
/// [`Agent`] or the concrete type back.
///
/// # Errors
/// See [`BuildError`].
fn construct_az(spec: &AgentSpec, p: ParsedSpec) -> Result<AzAgent, BuildError> {
    // `net=` is mandatory (ADR 0016 D3: the network comes in by
    // path). There is no network-free fallback on purpose: without
    // one this agent has no policy priors to sample Gumbel
    // candidates from, so it would not be a Gumbel AlphaZero agent
    // at all — `uct` is the network-free baseline.
    let path = p.az_net_path.ok_or_else(|| {
        BuildError::Syntax(format!(
            "agent {:?} requires the mandatory parameter net=<path.safetensors>",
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
    if p.az_m < 2 {
        return Err(BuildError::BadValue {
            param: "m".to_string(),
            value: p.az_m.to_string(),
        });
    }
    if p.az_root_simulations == 0 {
        return Err(BuildError::BadValue {
            param: "simulations".to_string(),
            value: p.az_root_simulations.to_string(),
        });
    }
    let net = PolicyValueNet::load(&path).map_err(|_| BuildError::BadValue {
        param: "net".to_string(),
        value: path.clone(),
    })?;
    let long_net = match p.az_long_net_path {
        Some(long_path) => {
            Some(
                PolicyValueNet::load(&long_path).map_err(|_| BuildError::BadValue {
                    param: "long_net".to_string(),
                    value: long_path.clone(),
                })?,
            )
        }
        None => {
            if p.az_long_ms.is_some() {
                return Err(BuildError::Syntax(format!(
                    "agent {:?}: long_ms= requires long_net=<path.safetensors>",
                    spec.name
                )));
            }
            None
        }
    };
    let gumbel = GumbelOptions {
        root_simulations: p.az_root_simulations,
        m: p.az_m,
        c_visit: p.az_c_visit,
        c_scale: p.az_c_scale,
        c_puct: p.az_c_puct,
        c_base: p.az_c_base,
        normalise_q: p.az_normalise_q,
        early_stop: p
            .az_early_stop_rounds
            .map(|stable_rounds| EarlyStopHeuristic {
                stable_rounds,
                saturation: p.az_early_stop_saturation,
            }),
    };
    let mut agent = AzAgent::new(net, gumbel, p.effective_seed);
    if let Some(long_net) = long_net {
        let ms = p.az_long_ms.unwrap_or(DEFAULT_LONG_MS);
        agent = agent.with_long_net(long_net, Duration::from_millis(ms));
    }
    if let Some(cap) = p.az_movetime {
        agent = agent.with_movetime_cap(cap);
    }
    if let Some(cap) = p.az_nodes {
        agent = agent.with_nodes_cap(cap);
    }
    agent = agent
        .with_threads(p.az_threads)
        .with_tree_bytes(p.az_tree_bytes);
    if let Some(path) = p.tb_path {
        agent = agent.with_tablebase(path);
    }
    if let Some(path) = p.book_path {
        agent = agent.with_book(&path).map_err(|_| BuildError::BadValue {
            param: "book".to_string(),
            value: path.clone(),
        })?;
    }
    Ok(agent)
}

/// Same as [`build`] restricted to `"az"`/`"gumbel-az"`, returning the
/// concrete [`AzAgent`] instead of a boxed [`Agent`] (Fase 7 Bloque 2):
/// `bins/tk-engine`'s `NetFile` path needs this to reach
/// [`crate::az::AzAgent::choose_with_insight`], which is not part of the
/// [`Agent`] trait and so unreachable through [`build`]'s `Box<dyn Agent>`.
///
/// Calls the exact same `parse_params`/`construct_az` [`build`] itself
/// calls for this case — there is no second copy of `az`'s defaults or
/// seed formula here, on purpose (Fase 7 Bloque 2 report: a second
/// construction path for the same agent is exactly the kind of drift the
/// unexplained +62 Elo anomaly between `bins/tk-engine` and an in-process
/// agent, `docs/history/fase-6.md` §Closing finding 3, is a standing warning
/// about).
///
/// # Errors
///
/// [`BuildError::UnknownAgent`] if `spec.name` is not `"az"`/`"gumbel-az"`;
/// otherwise the same errors [`build`] itself would return for this case.
pub fn build_az(spec: &AgentSpec, seed: u64) -> Result<AzAgent, BuildError> {
    if spec.name != "az" && spec.name != "gumbel-az" {
        return Err(BuildError::UnknownAgent(spec.name.clone()));
    }
    let p = parse_params(spec, seed)?;
    construct_az(spec, p)
}

/// The number of search threads one game of the agent `spec` would use, for
/// a caller that has to budget the machine's cores (roadmap 4.3): `threads=`
/// for `az`/`gumbel-az` (default 1), the `Threads` parameter (the TKP
/// option, case as `tk_protocol` sends it) for a `tkp:` external engine,
/// and 1 for every other agent. A missing or malformed value counts as 1:
/// building the agent is what reports it.
#[must_use]
pub fn search_threads(spec: &AgentSpec) -> usize {
    let key = match spec.name.as_str() {
        "az" | "gumbel-az" => "threads",
        "tkp" => "Threads",
        _ => return 1,
    };
    spec.params
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .map_or(1, |n| n.max(1))
}

/// Checks whether `budget` is usable by the agent `spec` would build
/// (roadmap §5), without building it: `uct`/`mcts` and `az`/`gumbel-az`
/// ignore depth (MCTS depth is emergent, not a search parameter), so a
/// depth-only budget is rejected for them ([`Budget::check`] with
/// `honours_depth = false`); every other name, including a `tkp` process
/// agent (`tk_arena` has no static agent kind for those, only a spec text),
/// accepts a depth-only budget (`honours_depth = true`).
///
/// # Errors
///
/// See [`BudgetError`].
pub fn check_budget(spec: &AgentSpec, budget: Budget) -> Result<(), BudgetError> {
    let ignores_depth = matches!(spec.name.as_str(), "uct" | "mcts" | "az" | "gumbel-az");
    budget.check(!ignores_depth)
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

    /// A path inside the OS temp directory guaranteed not to exist, unique
    /// per call: a literal `/no/existe...` is not portable (there is no
    /// `/` root on Windows), and every call needs its own path so parallel
    /// tests never collide. `tag` only has to distinguish call sites within
    /// one test run, not be globally unique on its own.
    fn missing_path(tag: &str) -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock before UNIX_EPOCH")
            .as_nanos();
        std::env::temp_dir()
            .join(format!("tk-missing-{tag}-{}-{nanos}", std::process::id()))
            .display()
            .to_string()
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
    fn uct_accepts_the_c_param() {
        let spec = AgentSpec::parse("uct:c=1.0").unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "uct");
    }

    #[test]
    fn uct_no_longer_accepts_simulations() {
        // Removed by roadmap §5: the caller's `Budget` decides the search
        // size now, not a per-agent fallback simulation count.
        let spec = AgentSpec::parse("uct:simulations=32").unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::UnknownParam {
                agent: "uct".to_string(),
                param: "simulations".to_string(),
            }
        );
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
        let path = missing_path("eval.yaml");
        let spec = AgentSpec::parse(&format!("ab:eval={path}")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "eval".to_string(),
                value: path,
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
        let report = agent.choose(&pos, &[], Budget::depth(5));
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
        let path = missing_path("ab-tb-dir");
        let spec = AgentSpec::parse(&format!("ab:tb={path}")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "tb".to_string(),
                value: path,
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
        let path = missing_path("nnue.safetensors");
        let spec = AgentSpec::parse(&format!("ab:nnue={path}")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "nnue".to_string(),
                value: path,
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
        let report_a = agent_a.choose(&pos, &[], Budget::depth(4));
        let report_b = agent_b.choose(&pos, &[], Budget::depth(4));
        assert_eq!(report_a, report_b);
    }

    /// Path to the minimal untrained network fixture already used by
    /// `tk-net`'s own tests (Fase 5 Paso 2).
    fn dummy_net_path() -> String {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tk-net/tests/fixtures/dummy.safetensors"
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
        let path = missing_path("az-net.safetensors");
        let spec = AgentSpec::parse(&format!("az:net={path}")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "net".to_string(),
                value: path,
            }
        );
    }

    #[test]
    fn az_accepts_the_gumbel_params() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!(
            "az:net={net},simulations=16,m=4,c_visit=10.0,c_scale=0.5,c_puct=2.0,c_base=19652.0,\
             normalise_q=true"
        ))
        .unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "az");
    }

    #[test]
    fn az_rejects_a_zero_c_base() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},c_base=0.0")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "c_base".to_string(),
                value: "0.0".to_string(),
            }
        );
    }

    #[test]
    fn az_rejects_a_negative_c_base() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},c_base=-1.0")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "c_base".to_string(),
                value: "-1.0".to_string(),
            }
        );
    }

    #[test]
    fn az_rejects_a_non_numeric_c_base() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},c_base=abc")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "c_base".to_string(),
                value: "abc".to_string(),
            }
        );
    }

    #[test]
    fn az_accepts_early_stop_rounds_and_saturation() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!(
            "az:net={net},early_stop_rounds=3,early_stop_saturation=0.9"
        ))
        .unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "az");
    }

    #[test]
    fn az_accepts_early_stop_rounds_alone_and_falls_back_to_the_default_saturation() {
        // No `early_stop_saturation=`: `DEFAULT_EARLY_STOP_SATURATION`
        // applies. There is no way to read `GumbelOptions::early_stop` back
        // out of a built `Box<dyn Agent>` (it is private to `AzAgent`, same
        // as every other Gumbel parameter this module's own tests already
        // only check "builds without error" for), so this checks exactly
        // that, matching `az_accepts_the_gumbel_params`'s own style.
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},early_stop_rounds=3")).unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "az");
    }

    #[test]
    fn az_early_stop_saturation_without_rounds_is_accepted_but_inert() {
        // Documented in `build`'s own doc comment: parses fine, but with no
        // `early_stop_rounds=` the heuristic itself never turns on
        // (`GumbelOptions::early_stop` stays `None`).
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},early_stop_saturation=0.9")).unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "az");
    }

    #[test]
    fn az_rejects_early_stop_rounds_of_zero() {
        // `0` is not "always stop instantly", it is a value this crate's
        // own convention reserves to mean "not set" -- rejected outright
        // rather than silently reinterpreted (`parse_params`'s own comment
        // on this arm).
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},early_stop_rounds=0")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "early_stop_rounds".to_string(),
                value: "0".to_string(),
            }
        );
    }

    #[test]
    fn az_rejects_a_non_numeric_early_stop_rounds() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},early_stop_rounds=abc")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "early_stop_rounds".to_string(),
                value: "abc".to_string(),
            }
        );
    }

    #[test]
    fn az_rejects_a_non_numeric_early_stop_saturation() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},early_stop_saturation=abc")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "early_stop_saturation".to_string(),
                value: "abc".to_string(),
            }
        );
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
    fn az_accepts_movetime() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},movetime=250")).unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "az");
    }

    #[test]
    fn az_rejects_movetime_of_zero() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},movetime=0")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "movetime".to_string(),
                value: "0".to_string(),
            }
        );
    }

    #[test]
    fn az_rejects_a_non_numeric_movetime() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},movetime=abc")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "movetime".to_string(),
                value: "abc".to_string(),
            }
        );
    }

    #[test]
    fn az_accepts_nodes() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},nodes=16")).unwrap();
        let agent = build(&spec, 0).unwrap();
        assert_eq!(agent.name(), "az");
    }

    #[test]
    fn az_rejects_nodes_of_zero() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},nodes=0")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "nodes".to_string(),
                value: "0".to_string(),
            }
        );
    }

    #[test]
    fn az_rejects_a_non_numeric_nodes() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},nodes=abc")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "nodes".to_string(),
                value: "abc".to_string(),
            }
        );
    }

    #[test]
    fn az_accepts_long_net_with_and_without_long_ms() {
        let net = dummy_net_path();
        for extra in ["", ",long_ms=250"] {
            let spec = AgentSpec::parse(&format!("az:net={net},long_net={net}{extra}")).unwrap();
            assert!(build(&spec, 0).is_ok(), "{extra}");
        }
    }

    #[test]
    fn az_rejects_long_ms_without_long_net() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},long_ms=250")).unwrap();
        assert!(
            matches!(expect_build_err(&spec), BuildError::Syntax(msg) if msg.contains("long_net"))
        );
    }

    #[test]
    fn az_rejects_a_bad_long_ms_or_a_missing_long_net_file() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},long_net={net},long_ms=0")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "long_ms".to_string(),
                value: "0".to_string(),
            }
        );
        let missing = missing_path("long-net.safetensors");
        let spec = AgentSpec::parse(&format!("az:net={net},long_net={missing}")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "long_net".to_string(),
                value: missing,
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
        let path = missing_path("az-tb-dir");
        let spec = AgentSpec::parse(&format!("az:net={net},tb={path}")).unwrap();
        assert_eq!(
            expect_build_err(&spec),
            BuildError::BadValue {
                param: "tb".to_string(),
                value: path,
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
        let report = agent.choose(&pos, &[], Budget::nodes(32));
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
    }

    // ---- `build_az` (Fase 7 Bloque 2) --------------------------------

    /// Same reason [`expect_build_err`] exists instead of `.unwrap_err()`:
    /// `Result::unwrap_err` requires the `Ok` side (`AzAgent`) to be
    /// `Debug`, which it deliberately is not (no derive anywhere asks for
    /// it), so the whole call fails to *compile*, not just to pass, if
    /// written the obvious way.
    fn expect_build_az_err(spec: &AgentSpec) -> BuildError {
        match build_az(spec, 0) {
            Err(e) => e,
            Ok(_) => panic!("expected build_az({spec}) to fail"),
        }
    }

    #[test]
    fn build_az_rejects_a_non_az_name() {
        let spec = AgentSpec::parse("uct").unwrap();
        assert_eq!(
            expect_build_az_err(&spec),
            BuildError::UnknownAgent("uct".to_string())
        );
    }

    #[test]
    fn build_az_accepts_the_gumbel_az_alias() {
        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("gumbel-az:net={net}")).unwrap();
        let agent = build_az(&spec, 0).unwrap();
        assert_eq!(agent.name(), "az");
    }

    #[test]
    fn build_az_reports_the_same_errors_as_build_for_the_same_spec() {
        let net = dummy_net_path();
        let missing_net = missing_path("build-az-net.safetensors");
        for (spec_text, expected) in [
            (
                format!("az:net={missing_net}"),
                BuildError::BadValue {
                    param: "net".to_string(),
                    value: missing_net.clone(),
                },
            ),
            (
                format!("az:net={net},m=1"),
                BuildError::BadValue {
                    param: "m".to_string(),
                    value: "1".to_string(),
                },
            ),
            (
                format!("az:net={net},foo=1"),
                BuildError::UnknownParam {
                    agent: "az".to_string(),
                    param: "foo".to_string(),
                },
            ),
        ] {
            let spec = AgentSpec::parse(&spec_text).unwrap();
            assert_eq!(expect_build_err(&spec), expected, "spec: {spec_text}");
            assert_eq!(expect_build_az_err(&spec), expected, "spec: {spec_text}");
        }
    }

    /// The regression test this refactor exists to make possible (Fase 7
    /// Bloque 2 report): `build` and `build_az`, given the exact same spec
    /// and seed, must play byte-for-byte the same game -- both go through
    /// [`parse_params`]/[`construct_az`], the single place `az`'s defaults
    /// and effective seed are decided, so a real divergence here would mean
    /// that refactor broke its own single-source-of-truth promise, not that
    /// two independent implementations drifted apart.
    #[test]
    fn build_az_matches_build_move_for_move() {
        use tk_core::{Budget, Position, Ruleset};

        let net = dummy_net_path();
        let spec = AgentSpec::parse(&format!("az:net={net},seed=7,simulations=16,m=4")).unwrap();
        let rs = Ruleset::kazakh();

        let mut boxed = build(&spec, 3).unwrap();
        let mut concrete = build_az(&spec, 3).unwrap();
        boxed.new_game(&rs);
        concrete.new_game(&rs);

        let mut pos = Position::initial(&rs);
        for _ in 0..6 {
            if pos.is_terminal(&rs).is_some() {
                break;
            }
            let report_boxed = boxed.choose(&pos, &[], Budget::nodes(32));
            let report_concrete = concrete.choose(&pos, &[], Budget::nodes(32));
            assert_eq!(report_boxed, report_concrete);
            let _ = pos.make_move(&rs, report_boxed.best_move);
        }
    }

    #[test]
    fn az_accepts_threads() {
        let net = dummy_net_path();
        for t in ["1", "4", "64"] {
            let spec = AgentSpec::parse(&format!("az:net={net},threads={t}")).unwrap();
            assert_eq!(build(&spec, 0).unwrap().name(), "az");
            assert_eq!(search_threads(&spec), t.parse::<usize>().unwrap());
        }
    }

    #[test]
    fn az_rejects_threads_outside_one_to_sixty_four_or_non_numeric() {
        let net = dummy_net_path();
        for bad in ["0", "65", "x", "-1"] {
            let spec = AgentSpec::parse(&format!("az:net={net},threads={bad}")).unwrap();
            assert_eq!(
                expect_build_err(&spec),
                BuildError::BadValue {
                    param: "threads".to_string(),
                    value: bad.to_string(),
                },
                "threads={bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn az_accepts_tree_mb() {
        let net = dummy_net_path();
        for mb in ["1", "1024", "16384"] {
            let spec = AgentSpec::parse(&format!("az:net={net},tree_mb={mb}")).unwrap();
            assert_eq!(build(&spec, 0).unwrap().name(), "az");
        }
    }

    #[test]
    fn az_rejects_a_tree_the_indices_cannot_address_or_that_is_empty() {
        let net = dummy_net_path();
        // 0, not a number, negative, and sizes past what `u32` node and edge
        // indices address (about 49,000 MiB), or past `usize`.
        for bad in ["0", "x", "-1", "60000", "99999999999999999999"] {
            let spec = AgentSpec::parse(&format!("az:net={net},tree_mb={bad}")).unwrap();
            assert_eq!(
                expect_build_err(&spec),
                BuildError::BadValue {
                    param: "tree_mb".to_string(),
                    value: bad.to_string(),
                },
                "tree_mb={bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn tree_mb_is_rejected_for_other_agent_kinds() {
        for name in ["random", "greedy-capture", "ab", "uct"] {
            let spec = AgentSpec::parse(&format!("{name}:tree_mb=64")).unwrap();
            assert_eq!(
                expect_build_err(&spec),
                BuildError::UnknownParam {
                    agent: name.to_string(),
                    param: "tree_mb".to_string(),
                }
            );
        }
    }

    #[test]
    fn threads_is_rejected_for_other_agent_kinds() {
        for name in ["random", "greedy-capture", "ab", "uct"] {
            let spec = AgentSpec::parse(&format!("{name}:threads=4")).unwrap();
            assert_eq!(
                expect_build_err(&spec),
                BuildError::UnknownParam {
                    agent: name.to_string(),
                    param: "threads".to_string(),
                }
            );
        }
    }

    #[test]
    fn search_threads_reads_az_threads_and_tkp_threads_and_defaults_to_one() {
        let threads = |text: &str| search_threads(&AgentSpec::parse(text).unwrap());
        assert_eq!(threads("az:net=x.safetensors,threads=6"), 6);
        assert_eq!(threads("gumbel-az:net=x.safetensors,threads=3"), 3);
        assert_eq!(threads("az:net=x.safetensors"), 1);
        assert_eq!(threads("tkp:cmd=tk-engine,Threads=8"), 8);
        assert_eq!(threads("tkp:cmd=tk-engine,threads=8"), 1);
        assert_eq!(threads("tkp:cmd=tk-engine"), 1);
        assert_eq!(threads("random"), 1);
        assert_eq!(threads("ab:depth=4"), 1);
    }
}

//! Text specification and factory for the agents in this crate.
//!
//! An [`AgentSpec`] is the parsed form of a command-line-style string such as
//! `greedy-eval:seed=7,kazan=50`; [`build`] turns one into a boxed
//! [`Agent`](tk_core::Agent).

use std::fmt;
use std::str::FromStr;

use tk_core::Agent;
use tk_eval::Weights;

use crate::greedy::{GreedyCapture, GreedyEval};
use crate::random::RandomAgent;
use crate::rng::mix;

/// The names accepted by [`build`], in the order offered on the command line.
pub const AGENT_NAMES: &[&str] = &["random", "greedy-capture", "greedy-eval"];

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
    /// Keys and values must not contain spaces, `:`, `=` or `,`.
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
/// `greedy-eval` additionally accepts `kazan`, `row` and `tuzdik` (all
/// `i16`), overriding the matching field of [`Weights::default`].
///
/// # Errors
///
/// See [`BuildError`].
pub fn build(spec: &AgentSpec, seed: u64) -> Result<Box<dyn Agent>, BuildError> {
    let mut spec_seed: u64 = 0;
    let mut weights = Weights::default();

    let is_greedy_eval = spec.name == "greedy-eval";
    for (key, value) in &spec.params {
        match key.as_str() {
            "seed" => {
                spec_seed = value.parse::<u64>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "kazan" if is_greedy_eval => {
                weights.kazan = value.parse::<i16>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "row" if is_greedy_eval => {
                weights.row_stones = value.parse::<i16>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
                    value: value.clone(),
                })?;
            }
            "tuzdik" if is_greedy_eval => {
                weights.tuzdik = value.parse::<i16>().map_err(|_| BuildError::BadValue {
                    param: key.clone(),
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
            let spec = AgentSpec::parse(name).unwrap();
            let agent = build(&spec, 0).unwrap();
            assert_eq!(agent.name(), *name);
        }
    }
}

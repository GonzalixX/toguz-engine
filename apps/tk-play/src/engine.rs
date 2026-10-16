//! Spawns the TKP engine process shared by `play` and `analyse`
//! (Fase 6 Paso 6), reusing `tk_protocol::ProcessAgent::from_params` — the
//! same `cmd=`/`args=`/`timeout=` plus free-form `setoption` parameters
//! `tk-arena-cli` already gives a `tkp:` agent spec (ADR 0013). No game logic
//! is duplicated here: everything about playing a move goes through
//! `ProcessAgent`.

use tk_protocol::ProcessAgent;

/// Builds the parameter list [`ProcessAgent::from_params`] expects: `cmd`,
/// an optional `args` (joined with `;`) and an optional `timeout`, followed
/// by every `Name=Value` in `opts` as a `setoption` (e.g. `NetFile=...`,
/// `Hash=256`, `TbPath=...`).
///
/// # Errors
///
/// A string error if any `opts` entry is not `Name=Value`, or any error from
/// spawning and handshaking with the process (see [`ProcessAgent::spawn`]).
pub fn spawn(
    cmd: &str,
    args: &[String],
    opts: &[String],
    timeout_ms: Option<u64>,
) -> Result<ProcessAgent, String> {
    let mut params: Vec<(String, String)> = vec![("cmd".to_string(), cmd.to_string())];
    if !args.is_empty() {
        params.push(("args".to_string(), args.join(";")));
    }
    if let Some(ms) = timeout_ms {
        params.push(("timeout".to_string(), ms.to_string()));
    }
    for opt in opts {
        let (name, value) = opt.split_once('=').ok_or_else(|| {
            format!("malformed --opt {opt:?}, expected Name=Value (e.g. NetFile=path.safetensors)")
        })?;
        params.push((name.to_string(), value.to_string()));
    }
    ProcessAgent::from_params(&params).map_err(|e| e.to_string())
}

/// [`spawn`] for the page's rival levels: every file option the level did not
/// name is cleared when the engine advertised a non-empty default for it (a
/// bare `tk-engine` plays the v1 when the repository's data is present, ADR
/// 0013 addendum 2026-10-10), so "classical" and "NNUE" stay what they say.
/// An engine that advertised no such default is sent nothing.
///
/// # Errors
///
/// As [`spawn`], plus the engine rejecting the clearing.
pub fn spawn_explicit(
    cmd: &str,
    args: &[String],
    opts: &[String],
    timeout_ms: Option<u64>,
) -> Result<ProcessAgent, String> {
    let mut agent = spawn(cmd, args, opts, timeout_ms)?;
    let unset: Vec<&str> = ["NetFile", "LongNetFile", "BookFile", "TbPath"]
        .into_iter()
        .filter(|name| {
            !opts
                .iter()
                .any(|o| o.split_once('=').is_some_and(|(k, _)| k == *name))
        })
        .collect();
    agent
        .clear_advertised_defaults(&unset)
        .map_err(|e| e.to_string())?;
    Ok(agent)
}

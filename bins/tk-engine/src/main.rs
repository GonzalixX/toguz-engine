//! `tk-engine`: the classical searcher (`tk-search` + `tk-eval`) behind the
//! TKP protocol (ADR 0013).

use std::io::{stdin, stdout};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tk_core::{AgentReport, Budget, Position, Ruleset};
use tk_eval::{Weights, WeightsError};
use tk_protocol::message::{Info, OptionDesc, OptionKind};
use tk_protocol::{serve, Engine};
use tk_search::{Iteration, Options, Searcher};

/// How often the watcher thread polls the server's stop flag.
const POLL_INTERVAL: Duration = Duration::from_millis(1);

/// The `tk-search` / `tk-eval` engine, exposed over TKP.
struct TkEngine {
    searcher: Searcher,
    weights: Weights,
    hash_mb: usize,
    eval_file: String,
    tb_path: String,
    nnue_path: String,
}

impl TkEngine {
    fn new() -> Self {
        let weights = Weights::default();
        let hash_mb = 256;
        let opts = Options {
            hash_mb,
            ..Options::default()
        };
        TkEngine {
            searcher: Searcher::new(weights, opts),
            weights,
            hash_mb,
            eval_file: String::new(),
            tb_path: String::new(),
            nnue_path: String::new(),
        }
    }
}

impl Engine for TkEngine {
    fn id(&self) -> (String, String) {
        (
            format!("tk-engine {}", env!("CARGO_PKG_VERSION")),
            "toguz project".to_string(),
        )
    }

    fn options(&self) -> Vec<OptionDesc> {
        vec![
            OptionDesc {
                name: "Hash".to_string(),
                kind: OptionKind::Spin {
                    default: 256,
                    min: 1,
                    max: 65536,
                },
            },
            OptionDesc {
                name: "EvalFile".to_string(),
                kind: OptionKind::Str {
                    default: String::new(),
                },
            },
            OptionDesc {
                name: "TbPath".to_string(),
                kind: OptionKind::Str {
                    default: String::new(),
                },
            },
            OptionDesc {
                name: "NnueFile".to_string(),
                kind: OptionKind::Str {
                    default: String::new(),
                },
            },
            OptionDesc {
                name: "Threads".to_string(),
                kind: OptionKind::Spin {
                    default: 1,
                    min: 1,
                    max: 1,
                },
            },
        ]
    }

    fn set_option(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "Hash" => {
                let mb: usize = value
                    .parse()
                    .map_err(|_| format!("bad Hash value {value:?}"))?;
                if !(1..=65536).contains(&mb) {
                    return Err(format!("Hash out of range: {mb}"));
                }
                self.hash_mb = mb;
                let opts = Options {
                    hash_mb: mb,
                    ..*self.searcher.options()
                };
                self.searcher = Searcher::new(self.weights, opts);
                if !self.tb_path.is_empty() {
                    self.searcher.load_tablebase(self.tb_path.clone());
                }
                if !self.nnue_path.is_empty() {
                    self.searcher
                        .load_nnue(self.nnue_path.clone())
                        .map_err(|e| e.to_string())?;
                }
                Ok(())
            }
            "EvalFile" => {
                let weights = Weights::load(value).map_err(|e: WeightsError| e.to_string())?;
                self.weights = weights;
                self.searcher.set_weights(weights);
                self.eval_file = value.to_string();
                Ok(())
            }
            "TbPath" => {
                if !std::path::Path::new(value).is_dir() {
                    return Err(format!("no such tablebase directory: {value:?}"));
                }
                self.searcher.load_tablebase(value);
                self.tb_path = value.to_string();
                Ok(())
            }
            "NnueFile" => {
                self.searcher.load_nnue(value).map_err(|e| e.to_string())?;
                self.nnue_path = value.to_string();
                Ok(())
            }
            "Threads" => {
                if value == "1" {
                    Ok(())
                } else {
                    Err("only 1 thread is supported in this phase".to_string())
                }
            }
            other => Err(format!("unknown option {other:?}")),
        }
    }

    fn new_game(&mut self, _rs: &Ruleset) {
        self.searcher.new_game();
    }

    fn search(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        budget: Budget,
        stop: Arc<AtomicBool>,
        info: &mut dyn FnMut(Info),
    ) -> AgentReport {
        let searcher_stop = self.searcher.stop_flag();
        let done = Arc::new(AtomicBool::new(false));
        let watcher = {
            let done = Arc::clone(&done);
            std::thread::spawn(move || {
                while !done.load(Ordering::Relaxed) {
                    if stop.load(Ordering::Relaxed) {
                        searcher_stop.store(true, Ordering::Relaxed);
                        return;
                    }
                    std::thread::sleep(POLL_INTERVAL);
                }
            })
        };

        let report = self
            .searcher
            .search(pos, rs, budget, &mut |it: &Iteration| {
                info(iteration_to_info(pos, rs, it));
            });

        done.store(true, Ordering::Relaxed);
        let _ = watcher.join();
        // The watcher checks the server's `stop` flag and, if raised, sets
        // the searcher's own flag before this search notices `done`. In
        // that narrow window a `stop` meant for the search that just ended
        // can otherwise still be pending when the next `go` starts, and
        // `Searcher::search` would abort it instantly. `Searcher::search`
        // already clears its own flag once it honours a stop, but the
        // watcher can still race past that point and store `true` again
        // after the search returned; clear it once more here so a late
        // `stop` never leaks into the following search.
        self.searcher.stop_flag().store(false, Ordering::Relaxed);
        report
    }
}

/// Converts one completed search [`Iteration`] into a TKP [`Info`] line, the
/// PV written in the two-digit notation relative to the position each move
/// is played from.
fn iteration_to_info(pos: &Position, rs: &Ruleset, it: &Iteration) -> Info {
    let mut replay = *pos;
    let mut pv = Vec::with_capacity(it.pv.len());
    for &m in &it.pv {
        pv.push(replay.move_to_notation(rs, m));
        replay.make_move(rs, m);
    }
    let time_ms = it.elapsed.as_millis() as u64;
    let nps = it.nodes.saturating_mul(1000).checked_div(time_ms);
    Info {
        depth: Some(it.depth),
        nodes: Some(it.nodes),
        time_ms: Some(time_ms),
        nps,
        score: Some(it.score.raw()),
        hashfull: Some(it.hashfull),
        pv,
        string: None,
    }
}

fn main() {
    let engine = TkEngine::new();
    if let Err(e) = serve(stdin().lock(), stdout(), Box::new(engine)) {
        eprintln!("tk-engine: {e}");
        std::process::exit(1);
    }
}

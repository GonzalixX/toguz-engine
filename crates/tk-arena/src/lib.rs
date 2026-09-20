//! Arena: referee, openings, pairing, tournaments and match statistics
//! (`docs/history/project-brief.md` §5 Fase 1, ADR 0010).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod agents;
pub mod openings;
pub mod referee;
pub mod report;
pub mod stats;
pub mod tournament;

pub use agents::build_agent;
pub use openings::{opening_notation, random_openings};
pub use referee::{play_game, Forfeit, GameRecord, GameSetup, TimeControl};
pub use report::{summary_table, to_json, to_tkn, ReportConfig};
pub use tournament::{
    run, run_match, AgentTotals, ArenaError, MatchConfig, MatchResult, PairResult, Progress,
    ProgressFn, Tournament, TournamentResult,
};

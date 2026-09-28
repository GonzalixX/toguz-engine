//! The agent contract (`docs/history/project-brief.md` §4.2, ADR 0009).
//!
//! This module holds only definitions: the [`Agent`] trait and the value
//! types it exchanges with the arena and the protocol layer. No agent is
//! implemented here; `tk-core` stays free of AI logic. The trait lives in
//! `tk-core` so that every crate that implements or drives agents depends
//! downwards only.

use std::fmt;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};
use std::time::Duration;

use crate::{Move, Position, Ruleset};

/// An evaluation: the expected final stone margin from the point of view of
/// the side to move, in hundredths of a stone (ADR 0009).
///
/// `Score::from_stones(3)` reads "the side to move expects to finish three
/// stones ahead". Arithmetic saturates, so no combination of values ever
/// wraps around. Values beyond [`Score::MAX_MARGIN`] in either direction are
/// reserved for search sentinels defined by the search crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Score(pub i16);

impl Score {
    /// Zero: an even game.
    pub const ZERO: Score = Score(0);
    /// The largest margin a real game can produce: every stone (162) to one
    /// side, expressed in hundredths.
    pub const MAX_MARGIN: Score = Score(16_200);
    /// Hundredths of a stone per stone.
    pub const PER_STONE: i16 = 100;

    /// A score of `stones` whole stones.
    #[inline]
    #[must_use]
    pub const fn from_stones(stones: i16) -> Score {
        Score(stones.saturating_mul(Self::PER_STONE))
    }

    /// Raw value in hundredths of a stone.
    #[inline]
    #[must_use]
    pub const fn raw(self) -> i16 {
        self.0
    }

    /// The score in stones, with fractional part.
    #[inline]
    #[must_use]
    pub fn stones(self) -> f32 {
        f32::from(self.0) / f32::from(Self::PER_STONE)
    }
}

impl Add for Score {
    type Output = Score;
    #[inline]
    fn add(self, rhs: Score) -> Score {
        Score(self.0.saturating_add(rhs.0))
    }
}

impl AddAssign for Score {
    #[inline]
    fn add_assign(&mut self, rhs: Score) {
        *self = *self + rhs;
    }
}

impl Sub for Score {
    type Output = Score;
    #[inline]
    fn sub(self, rhs: Score) -> Score {
        Score(self.0.saturating_sub(rhs.0))
    }
}

impl SubAssign for Score {
    #[inline]
    fn sub_assign(&mut self, rhs: Score) {
        *self = *self - rhs;
    }
}

impl Neg for Score {
    type Output = Score;
    #[inline]
    fn neg(self) -> Score {
        Score(self.0.saturating_neg())
    }
}

impl fmt::Display for Score {
    /// Signed value in stones with two decimals, e.g. `+3.25`, `-0.50`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { '-' } else { '+' };
        let abs = i32::from(self.0).abs();
        write!(
            f,
            "{sign}{}.{:02}",
            abs / i32::from(Self::PER_STONE),
            abs % i32::from(Self::PER_STONE)
        )
    }
}

/// What an agent may spend on one move. `None` means "no limit" for that
/// dimension; an agent must honour the most restrictive limit present.
///
/// A `Budget` that sets none of the three is not "unlimited": it is an error
/// (roadmap §5, decided 2026-09-20). Every construction site that turns
/// caller input (a TKP command, a CLI flag, an arena time control) into a
/// `Budget` must reject that case explicitly; every agent that receives one
/// must call [`Budget::check`] before searching. There is deliberately no
/// `Default` impl: a `Budget` field defaulting silently to "no limit" is
/// exactly the bug this type exists to make impossible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// Wall-clock time available for this move.
    pub time: Option<Duration>,
    /// Maximum number of nodes to search.
    pub nodes: Option<u64>,
    /// Maximum search depth in plies.
    pub depth: Option<u8>,
}

impl Budget {
    /// A budget limited only by wall-clock time.
    #[must_use]
    pub const fn time(time: Duration) -> Budget {
        Budget {
            time: Some(time),
            nodes: None,
            depth: None,
        }
    }

    /// A budget limited only by node count.
    #[must_use]
    pub const fn nodes(nodes: u64) -> Budget {
        Budget {
            time: None,
            nodes: Some(nodes),
            depth: None,
        }
    }

    /// A budget limited only by depth.
    #[must_use]
    pub const fn depth(depth: u8) -> Budget {
        Budget {
            time: None,
            nodes: None,
            depth: Some(depth),
        }
    }

    /// Checks that this budget is usable by an agent, given whether that
    /// agent honours [`Budget::depth`] at all (`honours_depth`).
    ///
    /// Alpha-beta accepts a depth-only budget (`honours_depth = true`): it
    /// terminates on depth alone. MCTS-family searches (`uct`/`mcts`,
    /// `az`/`gumbel-az`) do not: depth there is emergent, not a search
    /// parameter, so a depth-only budget for them is as unusable as an empty
    /// one (`honours_depth = false`).
    pub const fn check(&self, honours_depth: bool) -> Result<(), BudgetError> {
        if self.time.is_some() || self.nodes.is_some() {
            return Ok(());
        }
        if self.depth.is_some() {
            return if honours_depth {
                Ok(())
            } else {
                Err(BudgetError::DepthIgnored)
            };
        }
        Err(BudgetError::Unbounded)
    }
}

/// Why a [`Budget`] is not usable by a particular agent (`Budget::check`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetError {
    /// The budget sets no limit at all: neither time, nodes, nor depth.
    Unbounded,
    /// The budget only sets a depth, but the agent ignores depth (MCTS
    /// depth is emergent, not a search parameter).
    DepthIgnored,
}

impl fmt::Display for BudgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BudgetError::Unbounded => write!(
                f,
                "budget sets no limit: pass a time (movetime=<ms> or clock=<base_ms>[+<inc_ms>]), \
                 a node cap (nodes=<n>), or for ab a depth (depth=<d>)"
            ),
            BudgetError::DepthIgnored => write!(
                f,
                "this agent ignores depth: pass a time (movetime=<ms> or clock=<base_ms>[+<inc_ms>]) \
                 or a node cap (nodes=<n>)"
            ),
        }
    }
}

impl std::error::Error for BudgetError {}

/// What an agent reports after choosing a move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReport {
    /// The move to play. Must be legal in the position given to
    /// [`Agent::choose`]; an illegal move is a forfeit (ADR 0010).
    pub best_move: Move,
    /// Expected final stone margin for the side to move.
    pub score: Score,
    /// Principal variation, starting with `best_move`. Trivial agents report
    /// `[best_move]`.
    pub pv: Vec<Move>,
    /// Nodes visited while choosing.
    pub nodes: u64,
    /// Depth reached, in plies. Trivial agents report `0` or `1`.
    pub depth: u8,
}

impl AgentReport {
    /// A report for an agent that looked no further than the move itself.
    #[must_use]
    pub fn trivial(best_move: Move, score: Score) -> AgentReport {
        AgentReport {
            best_move,
            score,
            pv: vec![best_move],
            nodes: 1,
            depth: 1,
        }
    }
}

/// Anything that, given a position and a budget, returns a move.
///
/// Classical search, a neural network, a random player or an external
/// process behind a protocol adapter all implement this; the arena does not
/// distinguish between them (brief §1.2). Implementations must be `Send` so
/// the arena can move them into worker threads.
pub trait Agent: Send {
    /// A stable, human-readable name used in reports and TKN headers.
    fn name(&self) -> &str;

    /// Called once before the first move of every game, with the rule set
    /// every later [`Position`] belongs to (`Position` does not carry it,
    /// ADR 0002). Agents reset any per-game state here.
    fn new_game(&mut self, rs: &Ruleset);

    /// Chooses a move in `pos`, which is guaranteed to be non-terminal and to
    /// have at least one legal move under the rule set passed to
    /// [`Agent::new_game`].
    ///
    /// `history` is [`crate::Game::history`] for the game `pos` belongs to:
    /// the Zobrist keys of the positions before `pos` that can still recur
    /// (those since the last capture), oldest first. It is empty when
    /// unknown; passing more, older keys than strictly necessary is
    /// harmless, only slower (ADR 0023 D4). Agents that do not search
    /// (`random`, the greedy family) ignore it; a search agent uses it to
    /// score a position whose key already occurred as a draw, without
    /// treating that as a proof (see `tk-search`'s repetition helper).
    fn choose(&mut self, pos: &Position, history: &[u64], budget: Budget) -> AgentReport;
}

impl<A: Agent + ?Sized> Agent for Box<A> {
    fn name(&self) -> &str {
        (**self).name()
    }

    fn new_game(&mut self, rs: &Ruleset) {
        (**self).new_game(rs);
    }

    fn choose(&mut self, pos: &Position, history: &[u64], budget: Budget) -> AgentReport {
        (**self).choose(pos, history, budget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_from_stones_and_back() {
        let s = Score::from_stones(3);
        assert_eq!(s.raw(), 300);
        assert_eq!(s.stones(), 3.0);
        assert_eq!(Score(-50).stones(), -0.5);
        assert_eq!(Score::from_stones(162), Score::MAX_MARGIN);
    }

    #[test]
    fn score_arithmetic_saturates() {
        let max = Score(i16::MAX);
        assert_eq!(max + Score(1), max);
        assert_eq!(Score(i16::MIN) - Score(1), Score(i16::MIN));
        assert_eq!(-Score(i16::MIN), max);
        assert_eq!(Score::from_stones(i16::MAX), max);
        let mut s = Score::from_stones(1);
        s += Score(25);
        s -= Score(5);
        assert_eq!(s, Score(120));
    }

    #[test]
    fn score_orders_and_negates() {
        assert!(Score::from_stones(-1) < Score::ZERO);
        assert!(Score::ZERO < Score(1));
        assert_eq!(-Score(250), Score(-250));
        assert_eq!(-Score::ZERO, Score::ZERO);
    }

    #[test]
    fn score_display() {
        assert_eq!(Score(325).to_string(), "+3.25");
        assert_eq!(Score(-50).to_string(), "-0.50");
        assert_eq!(Score::ZERO.to_string(), "+0.00");
        assert_eq!(Score(-1).to_string(), "-0.01");
    }

    #[test]
    fn budget_constructors_set_exactly_one_field() {
        assert_eq!(Budget::depth(3).depth, Some(3));
        assert_eq!(Budget::nodes(10).nodes, Some(10));
        assert_eq!(
            Budget::time(Duration::from_millis(5)).time,
            Some(Duration::from_millis(5))
        );
    }

    #[test]
    fn check_accepts_time_or_nodes_regardless_of_honours_depth() {
        assert_eq!(Budget::time(Duration::from_millis(5)).check(false), Ok(()));
        assert_eq!(Budget::time(Duration::from_millis(5)).check(true), Ok(()));
        assert_eq!(Budget::nodes(10).check(false), Ok(()));
        assert_eq!(Budget::nodes(10).check(true), Ok(()));
    }

    #[test]
    fn check_accepts_depth_only_for_agents_that_honour_it() {
        assert_eq!(Budget::depth(4).check(true), Ok(()));
        assert_eq!(
            Budget::depth(4).check(false),
            Err(BudgetError::DepthIgnored)
        );
    }

    #[test]
    fn check_rejects_an_empty_budget_regardless_of_honours_depth() {
        let empty = Budget {
            time: None,
            nodes: None,
            depth: None,
        };
        assert_eq!(empty.check(true), Err(BudgetError::Unbounded));
        assert_eq!(empty.check(false), Err(BudgetError::Unbounded));
    }

    #[test]
    fn budget_error_messages_name_the_flags_to_pass() {
        assert!(BudgetError::Unbounded.to_string().contains("movetime="));
        assert!(BudgetError::Unbounded.to_string().contains("nodes="));
        assert!(BudgetError::DepthIgnored.to_string().contains("movetime="));
    }

    #[test]
    fn trivial_report() {
        let r = AgentReport::trivial(Move::new(4), Score::from_stones(10));
        assert_eq!(r.pv, vec![Move::new(4)]);
        assert_eq!(r.depth, 1);
        assert_eq!(r.nodes, 1);
    }
}

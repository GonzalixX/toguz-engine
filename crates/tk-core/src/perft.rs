//! Exhaustive game-tree enumeration (ADR 0007).
//!
//! `perft(n)` is the number of legal sequences of exactly `n` plies from a
//! position. A terminal node has no children, so a game that ends at ply
//! `k < n` contributes nothing to `perft(n)`, while a game that ends at
//! exactly ply `n` contributes one leaf.
//!
//! [`perft_stats`] walks the same tree and additionally records, for every
//! game that ends within the depth, the ply it ended at and its final score.
//! That is where the "1391 games end at ply 11, four of them 88:10" check of
//! the brief comes from.
//!
//! Everything here is single-threaded; the parallel driver lives in
//! `tk-tools`.

use crate::moves::MoveList;
use crate::position::{Outcome, Position};
use crate::ruleset::Ruleset;
use std::collections::BTreeMap;

/// Counts the legal sequences of exactly `depth` plies from `pos`.
#[must_use]
pub fn perft(pos: &Position, rs: &Ruleset, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    if pos.is_terminal(rs).is_some() {
        return 0;
    }
    let mut moves = MoveList::new();
    pos.legal_moves(rs, &mut moves);
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut total = 0;
    let mut child = *pos;
    for m in moves.iter() {
        let undo = child.make_move(rs, *m);
        total += perft(&child, rs, depth - 1);
        child.unmake_move(undo);
    }
    total
}

/// Leaf count plus the histograms of finished games collected on the way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PerftStats {
    /// Number of leaves, i.e. the plain `perft` value.
    pub leaves: u64,
    /// Positions visited, terminal ones included.
    pub nodes: u64,
    /// Games that ended at each ply, indexed by absolute ply number.
    pub games_ended_at_ply: Vec<u64>,
    /// How many finished games ended with each `(white, black)` score.
    pub final_scores: BTreeMap<(u8, u8), u64>,
}

impl PerftStats {
    /// Total number of games that ended within the searched depth.
    #[must_use]
    pub fn games_ended(&self) -> u64 {
        self.games_ended_at_ply.iter().sum()
    }

    /// Games that ended at exactly `ply`.
    #[must_use]
    pub fn ended_at(&self, ply: usize) -> u64 {
        self.games_ended_at_ply.get(ply).copied().unwrap_or(0)
    }

    /// Games that ended with exactly this score.
    #[must_use]
    pub fn with_score(&self, score: (u8, u8)) -> u64 {
        self.final_scores.get(&score).copied().unwrap_or(0)
    }

    /// Folds another partial result into this one.
    pub fn merge(&mut self, other: &PerftStats) {
        self.leaves += other.leaves;
        self.nodes += other.nodes;
        if self.games_ended_at_ply.len() < other.games_ended_at_ply.len() {
            self.games_ended_at_ply
                .resize(other.games_ended_at_ply.len(), 0);
        }
        for (slot, value) in self
            .games_ended_at_ply
            .iter_mut()
            .zip(other.games_ended_at_ply.iter())
        {
            *slot += value;
        }
        for (score, count) in &other.final_scores {
            *self.final_scores.entry(*score).or_insert(0) += count;
        }
    }

    /// Records one finished game.
    pub fn record_end(&mut self, ply: usize, outcome: &Outcome) {
        if self.games_ended_at_ply.len() <= ply {
            self.games_ended_at_ply.resize(ply + 1, 0);
        }
        self.games_ended_at_ply[ply] += 1;
        *self.final_scores.entry(outcome.score).or_insert(0) += 1;
    }
}

/// Same enumeration as [`perft`], also collecting the histograms of finished
/// games.
#[must_use]
pub fn perft_stats(pos: &Position, rs: &Ruleset, depth: u32) -> PerftStats {
    let mut stats = PerftStats::default();
    stats.leaves = walk(pos, rs, depth, &mut stats);
    stats
}

fn walk(pos: &Position, rs: &Ruleset, depth: u32, stats: &mut PerftStats) -> u64 {
    stats.nodes += 1;
    if let Some(outcome) = pos.is_terminal(rs) {
        stats.record_end(pos.ply() as usize, &outcome);
        // A terminal node has no children, but it is still a leaf of the
        // enumeration that stops exactly there.
        return u64::from(depth == 0);
    }
    if depth == 0 {
        return 1;
    }
    let mut moves = MoveList::new();
    pos.legal_moves(rs, &mut moves);
    let mut total = 0;
    let mut child = *pos;
    for m in moves.iter() {
        let undo = child.make_move(rs, *m);
        total += walk(&child, rs, depth - 1, stats);
        child.unmake_move(undo);
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shallow_kazakh_counts() {
        let rs = Ruleset::kazakh();
        let start = Position::initial(&rs);
        assert_eq!(perft(&start, &rs, 0), 1);
        assert_eq!(perft(&start, &rs, 1), 9);
        assert_eq!(perft(&start, &rs, 2), 73);
        assert_eq!(perft(&start, &rs, 3), 613);
    }

    #[test]
    fn stats_agree_with_the_plain_count() {
        let rs = Ruleset::kazakh();
        let start = Position::initial(&rs);
        for depth in 0..=5 {
            let stats = perft_stats(&start, &rs, depth);
            assert_eq!(stats.leaves, perft(&start, &rs, depth));
        }
    }

    #[test]
    fn a_finished_game_is_a_leaf_of_its_own_depth_only() {
        let rs = Ruleset::kazakh();
        // White sows two stones from pit 9, captures Black's last stone and
        // reaches 82: the game ends at ply 1.
        let mut pits = [0u8; 18];
        pits[8] = 2;
        pits[9] = 1;
        let pos = Position::from_parts(&rs, &pits, [80, 79], [0, 0], crate::Color::White, 0);
        assert_eq!(perft(&pos, &rs, 1), 1, "the finished game is one leaf");
        assert_eq!(perft(&pos, &rs, 2), 0, "and has no children");

        let stats = perft_stats(&pos, &rs, 3);
        assert_eq!(stats.games_ended(), 1);
        assert_eq!(stats.ended_at(1), 1);
        assert_eq!(stats.with_score((82, 79)), 1);
    }

    #[test]
    fn merging_partial_results_is_additive() {
        let rs = Ruleset::kazakh();
        let start = Position::initial(&rs);
        let whole = perft_stats(&start, &rs, 4);

        let mut merged = PerftStats::default();
        let mut child = start;
        for m in start.legal_move_list(&rs).iter() {
            let undo = child.make_move(&rs, *m);
            merged.merge(&perft_stats(&child, &rs, 3));
            child.unmake_move(undo);
        }
        merged.nodes += 1; // the root, which the split never visits
        assert_eq!(merged, whole);
    }
}

//! Deterministic random opening books (ADR 0010 §Aperturas y pares).

use tk_agents::rng::{mix, Rng};
use tk_core::{Move, Position, Ruleset};

/// Generates `count` random legal openings of `plies` half-moves each, from
/// the initial position of `rs`.
///
/// Deterministic: the same `seed` always produces the same openings,
/// regardless of `count` and independently of everything else in the arena.
/// `plies == 0` returns `count` empty openings.
#[must_use]
pub fn random_openings(rs: &Ruleset, plies: usize, count: usize, seed: u64) -> Vec<Vec<Move>> {
    let mut rng = Rng::new(mix(seed));
    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        result.push(random_opening(rs, plies, &mut rng));
    }
    result
}

/// Draws one random legal opening of `plies` half-moves, retrying from
/// scratch whenever the position becomes terminal before reaching `plies`
/// moves (only possible for unusually large `plies`).
fn random_opening(rs: &Ruleset, plies: usize, rng: &mut Rng) -> Vec<Move> {
    loop {
        let mut pos = Position::initial(rs);
        let mut moves = Vec::with_capacity(plies);
        let mut ok = true;
        for _ in 0..plies {
            if pos.is_terminal(rs).is_some() {
                ok = false;
                break;
            }
            let legal = pos.legal_move_list(rs);
            let choice = legal.as_slice()[rng.below(legal.as_slice().len() as u32) as usize];
            pos.make_move(rs, choice);
            moves.push(choice);
        }
        if ok {
            return moves;
        }
    }
}

/// Renders `moves` in the standard two-digit notation, space-separated
/// (e.g. `"76 43 21"`), computed from the initial position of `rs`.
#[must_use]
pub fn opening_notation(rs: &Ruleset, moves: &[Move]) -> String {
    let mut pos = Position::initial(rs);
    let mut tokens = Vec::with_capacity(moves.len());
    for &m in moves {
        tokens.push(pos.move_to_notation(rs, m));
        pos.make_move(rs, m);
    }
    tokens.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_yields_same_openings() {
        let rs = Ruleset::kazakh();
        let a = random_openings(&rs, 4, 10, 42);
        let b = random_openings(&rs, 4, 10, 42);
        assert_eq!(a, b);
    }

    #[test]
    fn different_seeds_yield_different_openings() {
        let rs = Ruleset::kazakh();
        let a = random_openings(&rs, 4, 10, 1);
        let b = random_openings(&rs, 4, 10, 2);
        assert_ne!(a, b);
    }

    #[test]
    fn every_move_in_every_opening_is_legal_when_replayed() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 5, 20, 7);
        for opening in &openings {
            assert_eq!(opening.len(), 5);
            let mut pos = Position::initial(&rs);
            for &m in opening {
                assert!(pos.legal_move_list(&rs).contains(m));
                pos.make_move(&rs, m);
            }
        }
    }

    #[test]
    fn zero_plies_yields_empty_openings() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 0, 5, 1);
        assert_eq!(openings.len(), 5);
        assert!(openings.iter().all(Vec::is_empty));
    }

    #[test]
    fn opening_notation_formats_moves() {
        let rs = Ruleset::kazakh();
        let mut pos = Position::initial(&rs);
        let m1 = pos.legal_move_list(&rs).as_slice()[0];
        let text1 = pos.move_to_notation(&rs, m1);
        pos.make_move(&rs, m1);
        let m2 = pos.legal_move_list(&rs).as_slice()[0];
        let text2 = pos.move_to_notation(&rs, m2);
        assert_eq!(opening_notation(&rs, &[m1, m2]), format!("{text1} {text2}"));
    }
}

//! Which pits gave their stones to a kazan on a move, and how many.
//!
//! In a sowing, stones can only leave the board in two ways, and both are
//! worth pointing at:
//!
//! 1. **The pit the last stone lands on**, when that leaves it an even
//!    number: the mover takes the lot.
//! 2. **A tuzdik**, which quietly collects *every* stone that falls into it
//!    along the way — so one sowing can feed both tuzdiks, the mover's and
//!    the opponent's, and a single move can therefore empty several pits at
//!    once.
//!
//! This lives on the server because the browser must not decide rules, and
//! the amounts are not visible in the boards anyway: a tuzdik is empty
//! before the sowing and empty after it, so "how many went through it" is
//! not something two board snapshots can be compared to find out.
//!
//! Even here the rules are not re-derived. The *amounts* come from the
//! kazans, which the rules themselves moved: what this does is attribute a
//! delta that already happened. The only thing it has to know is that a
//! stone falling into a tuzdik goes to that tuzdik's owner, which is what
//! lets the total be split between the tuzdiks and the landing pit. And it
//! checks itself: if the attribution does not add up exactly — the
//! opponent gaining stones nothing accounts for, or a negative remainder —
//! it reports **nothing at all** rather than a plausible guess. A mark that
//! is sometimes wrong is worse than no mark.

use tk_core::{Color, Position, Ruleset};

/// How a pit's stones left the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GainKind {
    /// The last stone landed here and the pit was taken.
    Capture,
    /// A tuzdik collected stones as the sowing passed over it.
    Tuzdik,
}

impl GainKind {
    /// The wire name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            GainKind::Capture => "capture",
            GainKind::Tuzdik => "tuzdik",
        }
    }
}

/// One pit that lost stones to a kazan on this move.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Gain {
    /// Absolute pit index: `0..pits_per_side` is White's row, the rest
    /// Black's — the same numbering [`crate::session::TuzdikInfo`] uses.
    pub pit: usize,
    /// How many stones left this pit.
    pub stones: u8,
    /// Whose kazan they went to.
    pub into: Color,
    /// Which of the two ways it happened.
    pub kind: GainKind,
}

/// Every pit that gave stones to a kazan when `mover` sowed from
/// `source` (0-based, own row) in `before`, reaching `after`.
///
/// Empty when nothing left the board, and also empty when the arithmetic
/// does not reconcile — see this module's own doc comment for why that is a
/// feature.
#[must_use]
pub(crate) fn of_move(
    rs: &Ruleset,
    before: &Position,
    after: &Position,
    mover: Color,
    source: usize,
) -> Vec<Gain> {
    let p = rs.pits_per_side as usize;
    let ring = p * 2;
    let abs = |color: Color, index: usize| match color {
        Color::White => index,
        Color::Black => p + index,
    };
    let src = abs(mover, source);
    let n = usize::from(before.row_pit(rs, mover, source));

    // The pits the stones fall on, in order. With more than one stone the
    // first goes back into the source pit; a lone stone moves on instead.
    // This is arithmetic, not a rule: it is the same path the page animates.
    let visits: Vec<usize> = if n <= 1 {
        vec![(src + 1) % ring]
    } else {
        (0..n).map(|j| (src + j) % ring).collect()
    };
    let Some(&landing) = visits.last() else {
        return Vec::new();
    };

    let mut gains = Vec::new();
    let mut taken = [0u32; 2]; // [white's kazan, black's kazan]
    for owner in [Color::White, Color::Black] {
        let Some(tuzdik) = before.tuzdik_index(rs, owner) else {
            continue;
        };
        let stones = visits.iter().filter(|&&v| v == tuzdik).count();
        if stones == 0 {
            continue;
        }
        taken[usize::from(owner == Color::Black)] += stones as u32;
        gains.push(Gain {
            pit: tuzdik,
            stones: stones as u8,
            into: owner,
            kind: GainKind::Tuzdik,
        });
    }

    let delta = |c: Color| i64::from(after.kazan(c)) - i64::from(before.kazan(c));
    let remainder = [
        delta(Color::White) - i64::from(taken[0]),
        delta(Color::Black) - i64::from(taken[1]),
    ];
    let mover_side = usize::from(mover == Color::Black);
    let other_side = 1 - mover_side;
    // Anything the opponent gained that a tuzdik of theirs does not explain,
    // or the mover somehow losing stones from a kazan, means this is not the
    // shape of move assumed here. Say nothing.
    if remainder[other_side] != 0 || remainder[mover_side] < 0 {
        return Vec::new();
    }
    if remainder[mover_side] > 0 {
        gains.push(Gain {
            pit: landing,
            stones: remainder[mover_side] as u8,
            into: mover,
            kind: GainKind::Capture,
        });
    }
    gains
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::Move;

    /// The textbook capture: nine stones from White's pit 1 reach Black's
    /// pit 2 and leave it even, so the whole pit goes to White's kazan. The
    /// count is read off the kazan, not guessed.
    #[test]
    fn a_capture_is_attributed_to_the_pit_the_last_stone_landed_on() {
        let rs = Ruleset::kazakh();
        let before = Position::initial(&rs);
        // White's third pit: sowing nine stones ends on Black's second.
        let mv = Move::new(2);
        let mut after = before;
        after.make_move(&rs, mv);
        let gains = of_move(&rs, &before, &after, Color::White, 2);
        assert_eq!(gains.len(), 1, "{gains:?}");
        assert_eq!(gains[0].kind, GainKind::Capture);
        assert_eq!(gains[0].into, Color::White);
        // Black's pit 2 is absolute index 9 + 1.
        assert_eq!(gains[0].pit, 10);
        assert_eq!(
            u32::from(gains[0].stones),
            u32::from(after.kazan(Color::White)) - u32::from(before.kazan(Color::White)),
            "every stone the kazan gained is accounted for"
        );
    }

    /// A move that takes nothing says so, rather than inventing a zero-stone
    /// mark on the pit it happened to end on.
    #[test]
    fn a_quiet_move_gains_nothing() {
        let rs = Ruleset::kazakh();
        let before = Position::initial(&rs);
        let mut after = before;
        after.make_move(&rs, Move::new(0));
        let gains = of_move(&rs, &before, &after, Color::White, 0);
        assert!(
            gains.is_empty() || gains.iter().all(|g| g.stones > 0),
            "{gains:?}"
        );
        assert_eq!(
            u32::from(after.kazan(Color::White)) - u32::from(before.kazan(Color::White)),
            gains.iter().map(|g| u32::from(g.stones)).sum::<u32>(),
        );
    }
}

//! Deterministic random opening books (ADR 0010 §Aperturas y pares), plus the
//! fixed opening suite used in measurement decisions instead of random
//! openings (roadmap 1.10): candidate generation with per-candidate lengths
//! and Zobrist-key deduplication ([`random_unique_candidates`]), and reading
//! a selected suite file back ([`parse_opening_suite`]). The suite's own file
//! format is written by `tk-tools opening-suite generate`/`select`
//! (`data/openings/README.md`).

use std::collections::HashSet;
use std::fmt;

use tk_agents::rng::{mix, Rng};
use tk_core::{Move, ParseMoveError, Position, Ruleset};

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

// -------------------------------------------------------- opening suite

/// Why [`random_unique_candidates`] could not draw as many distinct
/// candidates as requested: the reachable position space at these
/// `min_plies`/`max_plies` bounds is smaller than `requested` (the extreme
/// case being `min_plies == max_plies == 0`, where the only reachable
/// position is the initial one, so at most one candidate ever exists), or
/// collisions exhausted the redraw budget before finding `requested`
/// distinct ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandidateGenerationError {
    /// How many distinct candidates were requested.
    pub requested: usize,
    /// How many distinct candidates were actually found before the redraw
    /// budget ran out.
    pub produced: usize,
}

impl fmt::Display for CandidateGenerationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "could not draw {} distinct opening candidate(s): only {} were found before giving up \
             (widen --min-plies/--max-plies, or ask for fewer --candidates)",
            self.requested, self.produced
        )
    }
}

impl std::error::Error for CandidateGenerationError {}

/// Total redraws allowed across a whole [`random_unique_candidates`] batch,
/// as a multiple of `count`: generous enough that a genuinely large
/// reachable position space never spuriously fails, while still bounding
/// the loop when it is asked for more distinct candidates than exist (e.g.
/// `min_plies == max_plies == 0`, where only the initial position is
/// reachable at all).
const MAX_REDRAWS_PER_CANDIDATE: usize = 1000;

/// Draws `count` random legal opening candidates for `tk-tools
/// opening-suite generate` (roadmap 1.10): each candidate's own length is
/// drawn uniformly from `min_plies..=max_plies`, independently of every
/// other candidate (unlike [`random_openings`], which fixes one length for
/// the whole batch). A draw that reaches a terminal position, or whose
/// resulting position's Zobrist key was already produced earlier in this
/// same batch, is discarded and redrawn from scratch, up to
/// `MAX_REDRAWS_PER_CANDIDATE` `* count` redraws shared across the whole
/// batch; running out returns [`CandidateGenerationError`] rather than
/// looping forever (e.g. `min_plies == max_plies == 0` with `count >= 2`:
/// only the initial position is reachable, so a second distinct candidate
/// can never be found).
///
/// Deterministic: the same `seed` always produces the same sequence of
/// candidates for given `min_plies`/`max_plies`/`count`. Generation itself
/// is single-threaded and sequential on purpose — it is cheap (no search),
/// so only the network evaluation of each candidate needs to be
/// parallelised, and that stage's own determinism must not depend on this
/// one racing across threads.
///
/// # Errors
///
/// See [`CandidateGenerationError`].
///
/// # Panics
///
/// In debug builds, if `min_plies > max_plies`.
pub fn random_unique_candidates(
    rs: &Ruleset,
    min_plies: usize,
    max_plies: usize,
    count: usize,
    seed: u64,
) -> Result<Vec<Vec<Move>>, CandidateGenerationError> {
    debug_assert!(
        min_plies <= max_plies,
        "min_plies must not exceed max_plies"
    );
    let mut rng = Rng::new(mix(seed));
    let mut seen: HashSet<u64> = HashSet::new();
    let mut result = Vec::with_capacity(count);
    let mut remaining_redraws = count.saturating_mul(MAX_REDRAWS_PER_CANDIDATE);
    for _ in 0..count {
        match random_unique_candidate(
            rs,
            min_plies,
            max_plies,
            &mut rng,
            &mut seen,
            &mut remaining_redraws,
        ) {
            Some(candidate) => result.push(candidate),
            None => {
                return Err(CandidateGenerationError {
                    requested: count,
                    produced: result.len(),
                })
            }
        }
    }
    Ok(result)
}

/// Draws one candidate for [`random_unique_candidates`], retrying from
/// scratch (a fresh length draw too, not just a fresh move sequence)
/// whenever the resulting position is terminal or its Zobrist key is
/// already in `seen`. Inserts the accepted key into `seen` before
/// returning. Each attempt (successful or not) consumes one of
/// `remaining_redraws`; `None` once that budget reaches zero without a
/// distinct, non-terminal position found.
fn random_unique_candidate(
    rs: &Ruleset,
    min_plies: usize,
    max_plies: usize,
    rng: &mut Rng,
    seen: &mut HashSet<u64>,
    remaining_redraws: &mut usize,
) -> Option<Vec<Move>> {
    let span = (max_plies - min_plies + 1) as u32;
    loop {
        if *remaining_redraws == 0 {
            return None;
        }
        *remaining_redraws -= 1;
        let plies = min_plies + rng.below(span) as usize;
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
        if !ok || pos.is_terminal(rs).is_some() {
            continue;
        }
        if seen.insert(pos.zobrist()) {
            return Some(moves);
        }
    }
}

/// Why an opening-suite text file failed to parse
/// ([`parse_opening_suite`]), always naming the 1-based line that caused it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpeningSuiteError {
    /// A token before the first `;` did not parse as a move in the standard
    /// two-digit notation, from the position reached by the tokens before
    /// it on the same line.
    BadMove {
        /// 1-based line number inside the file.
        line: usize,
        /// The offending token, as written in the file.
        text: String,
        /// Why [`Position::parse_move`] rejected it.
        source: ParseMoveError,
    },
    /// A token parsed as a move but that move is not in
    /// [`Position::legal_move_list`] from the position reached by the
    /// tokens before it on the same line.
    IllegalMove {
        /// 1-based line number inside the file.
        line: usize,
        /// The offending token, as written in the file.
        text: String,
    },
    /// A line's own moves pass through, or end at, a terminal position
    /// (`Position::is_terminal`): an opening that has already decided the
    /// game before the arena's own search even starts is never what a
    /// suite line is for.
    Terminal {
        /// 1-based line number inside the file.
        line: usize,
    },
    /// The file has no non-comment, non-blank line at all: an empty suite
    /// would silently make [`Tournament`](crate::Tournament) play zero
    /// pairs, which is never what a suite file is for.
    Empty,
}

impl fmt::Display for OpeningSuiteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpeningSuiteError::BadMove { line, text, source } => {
                write!(f, "line {line}: {text:?} is not a legal move ({source})")
            }
            OpeningSuiteError::IllegalMove { line, text } => {
                write!(f, "line {line}: {text:?} is not legal there")
            }
            OpeningSuiteError::Terminal { line } => {
                write!(f, "line {line}: this opening reaches a terminal position")
            }
            OpeningSuiteError::Empty => {
                f.write_str("opening suite has no non-comment, non-blank line")
            }
        }
    }
}

impl std::error::Error for OpeningSuiteError {}

/// Reads an opening suite written by `tk-tools opening-suite generate`/
/// `select` (`data/openings/README.md`): one opening per line, `#` lines and
/// blank lines ignored, the move sequence in the standard two-digit
/// notation before the first `;` (anything from `;` onward, typically the
/// recorded evaluation, is provenance only and not read here).
///
/// Every token is parsed with [`Position::parse_move`] and then checked
/// against [`Position::legal_move_list`] from the position reached by
/// replaying the previous tokens on the same line, starting from the
/// initial position of `rs`; opening `i` in the returned vector is the
/// suite's `i`-th non-comment, non-blank line, in file order.
///
/// # Errors
///
/// See [`OpeningSuiteError`].
pub fn parse_opening_suite(rs: &Ruleset, text: &str) -> Result<Vec<Vec<Move>>, OpeningSuiteError> {
    let mut result = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let moves_part = trimmed.split(';').next().unwrap_or("").trim();
        let mut pos = Position::initial(rs);
        let mut moves = Vec::new();
        for token in moves_part.split_whitespace() {
            if pos.is_terminal(rs).is_some() {
                return Err(OpeningSuiteError::Terminal { line });
            }
            let mv = pos
                .parse_move(rs, token)
                .map_err(|source| OpeningSuiteError::BadMove {
                    line,
                    text: token.to_string(),
                    source,
                })?;
            if !pos.legal_move_list(rs).contains(mv) {
                return Err(OpeningSuiteError::IllegalMove {
                    line,
                    text: token.to_string(),
                });
            }
            pos.make_move(rs, mv);
            moves.push(mv);
        }
        if pos.is_terminal(rs).is_some() {
            return Err(OpeningSuiteError::Terminal { line });
        }
        result.push(moves);
    }
    if result.is_empty() {
        return Err(OpeningSuiteError::Empty);
    }
    Ok(result)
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

    // -------------------------------------------------- candidate suite

    #[test]
    fn random_unique_candidates_are_deterministic_and_distinct() {
        let rs = Ruleset::kazakh();
        let a = random_unique_candidates(&rs, 4, 8, 20, 7).expect("plenty of room at 4..=8 plies");
        let b = random_unique_candidates(&rs, 4, 8, 20, 7).expect("plenty of room at 4..=8 plies");
        assert_eq!(a, b);

        let mut seen = HashSet::new();
        for candidate in &a {
            assert!((4..=8).contains(&candidate.len()));
            let mut pos = Position::initial(&rs);
            for &m in candidate {
                assert!(pos.legal_move_list(&rs).contains(m));
                pos.make_move(&rs, m);
            }
            assert!(pos.is_terminal(&rs).is_none());
            assert!(seen.insert(pos.zobrist()), "duplicate candidate position");
        }
    }

    #[test]
    fn random_unique_candidates_different_seeds_differ() {
        let rs = Ruleset::kazakh();
        let a = random_unique_candidates(&rs, 4, 8, 10, 1).expect("plenty of room at 4..=8 plies");
        let b = random_unique_candidates(&rs, 4, 8, 10, 2).expect("plenty of room at 4..=8 plies");
        assert_ne!(a, b);
    }

    #[test]
    fn random_unique_candidates_accepts_a_fixed_length() {
        let rs = Ruleset::kazakh();
        let candidates =
            random_unique_candidates(&rs, 3, 3, 5, 1).expect("plenty of room at 3 plies");
        assert!(candidates.iter().all(|c| c.len() == 3));
    }

    /// `min_plies == max_plies == 0` only ever reaches the initial position:
    /// asking for 2 distinct candidates must fail cleanly (and quickly)
    /// rather than loop forever.
    #[test]
    fn random_unique_candidates_reports_exhaustion_instead_of_looping_forever() {
        let rs = Ruleset::kazakh();
        let err = random_unique_candidates(&rs, 0, 0, 2, 1)
            .expect_err("only one distinct position exists at 0 plies");
        assert_eq!(err.requested, 2);
        assert_eq!(err.produced, 1);
    }

    // --------------------------------------------------- suite parsing

    #[test]
    fn parse_opening_suite_reads_moves_before_the_semicolon() {
        let rs = Ruleset::kazakh();
        let opening = random_opening(&rs, 3, &mut Rng::new(mix(1)));
        let notation = opening_notation(&rs, &opening);
        let text = format!("# a header comment\n\n{notation} ; 0.1234\n");
        let parsed = parse_opening_suite(&rs, &text).expect("should parse");
        assert_eq!(parsed, vec![opening]);
    }

    #[test]
    fn parse_opening_suite_skips_comments_and_blank_lines() {
        let rs = Ruleset::kazakh();
        let text = "# comment one\n\n# comment two\n76 ; 0.0\n";
        let parsed = parse_opening_suite(&rs, text).expect("should parse");
        assert_eq!(parsed.len(), 1);
    }

    #[test]
    fn parse_opening_suite_rejects_a_malformed_move() {
        let rs = Ruleset::kazakh();
        let err = parse_opening_suite(&rs, "zz ; 0.0\n").unwrap_err();
        match err {
            OpeningSuiteError::BadMove { line, .. } => assert_eq!(line, 1),
            other => panic!("expected BadMove, got {other:?}"),
        }
    }

    #[test]
    fn parse_opening_suite_rejects_an_illegal_sequence() {
        let rs = Ruleset::kazakh();
        // A real 3-ply opening, correct up to its last move, whose final
        // destination digit is then corrupted to a value that does not
        // match the sowing the real position it reaches actually produces:
        // right shape, wrong content given where the earlier moves lead.
        let opening = random_opening(&rs, 3, &mut Rng::new(mix(3)));
        let prefix = opening_notation(&rs, &opening[..2]);
        let mut pos = Position::initial(&rs);
        for &m in &opening[..2] {
            pos.make_move(&rs, m);
        }
        let last_text = pos.move_to_notation(&rs, opening[2]);
        let last_bytes = last_text.as_bytes();
        let real_destination = last_bytes[1] - b'0';
        let corrupted_destination = real_destination % 9 + 1;
        let corrupted_last = format!("{}{}", last_bytes[0] as char, corrupted_destination);
        let text = format!("{prefix} {corrupted_last} ; 0.0\n");

        let err = parse_opening_suite(&rs, &text).unwrap_err();
        match err {
            OpeningSuiteError::BadMove { line, .. } => assert_eq!(line, 1),
            other => panic!("expected BadMove, got {other:?}"),
        }
    }

    #[test]
    fn parse_opening_suite_rejects_an_empty_file() {
        let rs = Ruleset::kazakh();
        let err = parse_opening_suite(&rs, "# only comments\n\n").unwrap_err();
        assert_eq!(err, OpeningSuiteError::Empty);
    }

    /// A ruleset capped to end the game after its very first ply, so a
    /// one-move line ends exactly at a terminal position.
    fn one_ply_ruleset() -> Ruleset {
        Ruleset {
            max_plies: 1,
            ..Ruleset::kazakh()
        }
    }

    #[test]
    fn parse_opening_suite_rejects_a_line_ending_at_a_terminal_position() {
        let rs = one_ply_ruleset();
        let err = parse_opening_suite(&rs, "76 ; 0.0\n").unwrap_err();
        assert_eq!(err, OpeningSuiteError::Terminal { line: 1 });
    }

    #[test]
    fn parse_opening_suite_rejects_a_line_passing_through_a_terminal_position() {
        let rs = one_ply_ruleset();
        // The first move already ends the game under this capped ruleset;
        // a second token after it must be rejected as passing through a
        // terminal position, not parsed as if the game were still live.
        let err = parse_opening_suite(&rs, "76 43 ; 0.0\n").unwrap_err();
        assert_eq!(err, OpeningSuiteError::Terminal { line: 1 });
    }

    #[test]
    fn parse_opening_suite_reports_the_right_line_number() {
        let rs = Ruleset::kazakh();
        let text = "76 ; 0.0\n# comment\nzz ; 0.0\n";
        let err = parse_opening_suite(&rs, text).unwrap_err();
        match err {
            OpeningSuiteError::BadMove { line, .. } => assert_eq!(line, 3),
            other => panic!("expected BadMove at line 3, got {other:?}"),
        }
    }
}

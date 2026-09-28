//! Rule-set parameters.
//!
//! Every rule that differs between the official Kazakh and Kyrgyz codes, and
//! between the full game and its reduced variants, is a field of [`Ruleset`]
//! rather than a constant or a type parameter (ADR 0002). Options that exist
//! only because a source is ambiguous are tracked in
//! `docs/rules-open-questions.md`.

/// Maximum number of pits per side supported by the fixed-size board arrays.
pub const MAX_PITS_PER_SIDE: usize = 9;

/// Maximum number of board pits (both rows) supported by the fixed-size board
/// arrays.
pub const MAX_PITS: usize = 2 * MAX_PITS_PER_SIDE;

/// Canonical names accepted by [`Ruleset::by_name`], in the order they are
/// offered on the command line.
pub const RULESET_NAMES: &[&str] = &["kazakh", "kyrgyz", "kozdatu", "bestemshi"];

/// Complete description of a rule set.
///
/// The struct is `Copy` and cheap to pass around; every core operation takes
/// it by reference. A [`Position`](crate::Position) does not know which
/// rule set it belongs to, so the caller must always pass the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ruleset {
    /// Pits per row (9 for the full game, 7 for kozdatu, 5 for bestemshi).
    pub pits_per_side: u8,
    /// Stones in every pit at the start of the game.
    pub initial_stones: u8,
    /// Whether tuzdik ("sacred pit") creation exists at all.
    pub tuzdik_enabled: bool,
    /// Whether creating a tuzdik is compulsory when the conditions are met.
    ///
    /// Open question Q1. With `false`, [`legal_moves`](crate::Position::legal_moves)
    /// emits both the creating and the declining move (ADR 0006).
    pub tuzdik_mandatory: bool,
    /// Number of stones the landing pit must end up with for a tuzdik.
    pub tuzdik_target_count: u8,
    /// Whether the last pit of the rival row can never become a tuzdik.
    ///
    /// Open question Q8: in reduced variants this is read as "the last pit of
    /// the row", not literally "the ninth pit".
    pub forbid_last_pit_tuzdik: bool,
    /// Whether a tuzdik mirroring the rival's tuzdik is forbidden.
    ///
    /// If the rival owns a tuzdik at index `k` of *my* row, I cannot create
    /// mine at index `k` of *theirs*.
    pub forbid_symmetric_tuzdik: bool,
    /// Whether the stones that trigger the tuzdik go to the new owner's kazan
    /// at the moment of creation.
    ///
    /// Open question Q2. Default `true`.
    pub tuzdik_captures_on_creation: bool,
    /// Whether a capture leaves one stone behind in the captured pit.
    ///
    /// Open question Q6 (the suspected Kyrgyz difference). Default `false`.
    pub capture_leaves_one: bool,
    /// Ply limit after which the game is adjudicated by giving each row to its
    /// owner (open question Q5, backstop half of it).
    pub max_plies: u16,
    /// Whether a threefold repetition of the same Zobrist key draws the game
    /// automatically (ADR 0023, closing the other half of Q5).
    ///
    /// `true` for every built-in rule set. `false` reproduces the pre-ADR
    /// 0023 behaviour exactly (cycles run to [`Ruleset::max_plies`]), for
    /// opponents or servers that do not apply the rule (PlayStrategy, ADR
    /// 0020).
    pub repetition_draw: bool,
}

impl Ruleset {
    /// Kazakh *togyzqumalaq*: the full 9x9 game, 162 stones.
    #[must_use]
    pub const fn kazakh() -> Self {
        Self {
            pits_per_side: 9,
            initial_stones: 9,
            tuzdik_enabled: true,
            tuzdik_mandatory: true,
            tuzdik_target_count: 3,
            forbid_last_pit_tuzdik: true,
            forbid_symmetric_tuzdik: true,
            tuzdik_captures_on_creation: true,
            capture_leaves_one: false,
            max_plies: 500,
            repetition_draw: true,
        }
    }

    /// Kyrgyz *toguz korgool*.
    ///
    /// Identical to [`Ruleset::kazakh`] until the Kyrgyz federation's official
    /// code settles open question Q6; the suspected difference lives in
    /// [`Ruleset::capture_leaves_one`], which stays `false` by default.
    #[must_use]
    pub const fn kyrgyz() -> Self {
        Self {
            capture_leaves_one: false,
            ..Self::kazakh()
        }
    }

    /// Kozdatu: reduced 7x7 variant (98 stones), tuzdik enabled.
    #[must_use]
    pub const fn kozdatu() -> Self {
        Self {
            pits_per_side: 7,
            initial_stones: 7,
            ..Self::kazakh()
        }
    }

    /// Bestemshi: reduced 5x5 variant (50 stones), no tuzdik.
    #[must_use]
    pub const fn bestemshi() -> Self {
        Self {
            pits_per_side: 5,
            initial_stones: 5,
            tuzdik_enabled: false,
            ..Self::kazakh()
        }
    }

    /// Looks a rule set up by name, accepting the usual synonyms.
    ///
    /// Recognised: `kazakh` / `togyzqumalaq` / `togyzkumalak`, `kyrgyz` /
    /// `toguz-korgool` / `toguzkorgool`, `kozdatu`, `bestemshi`. Matching is
    /// case-insensitive.
    #[must_use]
    pub fn by_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "kazakh" | "togyzqumalaq" | "togyzkumalak" => Some(Self::kazakh()),
            "kyrgyz" | "toguz-korgool" | "toguzkorgool" | "toguz_korgool" => Some(Self::kyrgyz()),
            "kozdatu" => Some(Self::kozdatu()),
            "bestemshi" => Some(Self::bestemshi()),
            _ => None,
        }
    }

    /// Number of board pits, both rows together.
    #[must_use]
    pub const fn total_pits(&self) -> usize {
        2 * self.pits_per_side as usize
    }

    /// Total number of stones in play: `initial_stones * 2 * pits_per_side`.
    #[must_use]
    pub const fn total_stones(&self) -> u16 {
        self.initial_stones as u16 * 2 * self.pits_per_side as u16
    }

    /// Number of stones in a kazan that wins the game outright,
    /// `total_stones / 2 + 1` (82 for the full game).
    #[must_use]
    pub const fn win_threshold(&self) -> u16 {
        self.total_stones() / 2 + 1
    }
}

impl Default for Ruleset {
    fn default() -> Self {
        Self::kazakh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_quantities() {
        assert_eq!(Ruleset::kazakh().total_stones(), 162);
        assert_eq!(Ruleset::kazakh().win_threshold(), 82);
        assert_eq!(Ruleset::kozdatu().total_stones(), 98);
        assert_eq!(Ruleset::kozdatu().win_threshold(), 50);
        assert_eq!(Ruleset::bestemshi().total_stones(), 50);
        assert_eq!(Ruleset::bestemshi().win_threshold(), 26);
    }

    #[test]
    fn kyrgyz_matches_kazakh_until_q6_is_closed() {
        assert_eq!(Ruleset::kyrgyz(), Ruleset::kazakh());
    }

    #[test]
    fn lookup_by_name() {
        assert_eq!(Ruleset::by_name("Kazakh"), Some(Ruleset::kazakh()));
        assert_eq!(Ruleset::by_name("togyzqumalaq"), Some(Ruleset::kazakh()));
        assert_eq!(Ruleset::by_name("bestemshi"), Some(Ruleset::bestemshi()));
        assert_eq!(Ruleset::by_name("nope"), None);
        for name in RULESET_NAMES {
            assert!(Ruleset::by_name(name).is_some());
        }
    }

    #[test]
    fn bestemshi_has_no_tuzdik() {
        assert!(!Ruleset::bestemshi().tuzdik_enabled);
    }
}

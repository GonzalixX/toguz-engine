//! Text rendering of a position for the interactive session (Fase 6 Paso 6).
//!
//! Reuses `Position::display` (`tk-core`'s own board renderer: both rows with
//! their pit numbers, both kazans, whose tuzdik is where, the side to move)
//! and adds only the one thing a human player needs that a generic renderer
//! cannot know: which row is theirs.

use tk_core::{Color, Position, Ruleset};

/// Renders `pos` for a human playing `human_color`.
#[must_use]
pub(crate) fn render(pos: &Position, rs: &Ruleset, human_color: Color) -> String {
    let label = match human_color {
        Color::White => "blancas",
        Color::Black => "negras",
    };
    format!("Tú juegas con {label}.\n{}\n", pos.display(rs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_the_initial_position_for_white() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let text = render(&pos, &rs, Color::White);
        let expected = "Tú juegas con blancas.\n".to_string()
            + "          9   8   7   6   5   4   3   2   1\n"
            + "black     9   9   9   9   9   9   9   9   9   kazan   0\n"
            + "white     9   9   9   9   9   9   9   9   9   kazan   0\n"
            + "          1   2   3   4   5   6   7   8   9\n"
            + "white to move, ply 0\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn labels_the_human_row_correctly_for_black() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let text = render(&pos, &rs, Color::Black);
        assert!(text.starts_with("Tú juegas con negras.\n"));
    }
}

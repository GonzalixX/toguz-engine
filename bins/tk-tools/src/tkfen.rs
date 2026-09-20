//! `tkfen` subcommand: reads a TK-FEN string, prints the board and its legal
//! moves.

use tk_core::{Position, Ruleset};

/// Prints the board a TK-FEN string describes, then every legal move in it
/// with its two-digit notation.
pub(crate) fn run(rs: &Ruleset, tkfen: &str) {
    let pos = match Position::from_tkfen(rs, tkfen) {
        Ok(pos) => pos,
        Err(err) => {
            eprintln!("invalid TK-FEN: {err}");
            std::process::exit(1);
        }
    };
    println!("{}", pos.display(rs));
    println!();
    let moves = pos.legal_move_list(rs);
    println!("{} legal move(s):", moves.len());
    for m in moves.iter() {
        println!("  {}", pos.move_to_notation(rs, *m));
    }
}

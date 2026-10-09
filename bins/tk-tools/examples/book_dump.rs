//! Dumps an opening book as JSON lines for analysis (roadmap 1.12 follow-up,
//! `experiments/log/2026-10-10-book-fb311c-gen20.md`): walks the game tree
//! from the initial position through every move the book stores, and prints
//! one line per book position reached: its ply, the moves leading to it (in
//! the standard notation), its kazans, and its entries (move, weight).
//!
//! The file is read raw, so both format versions load: version 1 weights
//! are a stone margin in hundredths of a stone, version 2 weights are
//! completed Q times 10 000 (ADR 0018 addendum 2026-10-09).
//!
//! Usage: `cargo run --release -p tk-tools --example book_dump -- <book.tkb>`

use std::collections::{HashMap, HashSet, VecDeque};

use tk_core::{Color, Move, Position, Ruleset};

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: book_dump <book.tkb>");
    let raw = std::fs::read(&path).expect("cannot read the book");
    let version = u32::from_le_bytes(raw[0..4].try_into().expect("header"));
    let count = u64::from_le_bytes(raw[9..17].try_into().expect("header")) as usize;
    let body = &raw[21..];
    let mut book: HashMap<u64, Vec<(Move, i16)>> = HashMap::new();
    for i in 0..count {
        let e = &body[i * 11..i * 11 + 11];
        let key = u64::from_le_bytes(e[0..8].try_into().expect("key"));
        let weight = i16::from_le_bytes(e[9..11].try_into().expect("weight"));
        book.entry(key)
            .or_default()
            .push((Move::from_raw(e[8]), weight));
    }
    eprintln!(
        "version {version}, {count} entries, {} positions",
        book.len()
    );

    let rs = Ruleset::kazakh();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut queue: VecDeque<(Position, Vec<String>)> = VecDeque::new();
    queue.push_back((Position::initial(&rs), Vec::new()));
    while let Some((pos, line)) = queue.pop_front() {
        let key = pos.zobrist();
        let Some(entries) = book.get(&key) else {
            continue;
        };
        if !seen.insert(key) {
            continue;
        }
        let mut items = Vec::new();
        for &(mv, w) in entries {
            let token = pos.move_to_notation(&rs, mv);
            items.push(format!("[\"{token}\",{w}]"));
            let mut child = pos;
            child.make_move(&rs, mv);
            if child.is_terminal(&rs).is_none() {
                let mut next = line.clone();
                next.push(token);
                queue.push_back((child, next));
            }
        }
        let moves: Vec<String> = line.iter().map(|m| format!("\"{m}\"")).collect();
        println!(
            "{{\"ply\":{},\"moves\":[{}],\"white_to_move\":{},\"kazan_w\":{},\"kazan_b\":{},\"entries\":[{}]}}",
            line.len(),
            moves.join(","),
            pos.side() == Color::White,
            pos.kazan(Color::White),
            pos.kazan(Color::Black),
            items.join(",")
        );
    }
    eprintln!(
        "reached {} of {} book positions from the root",
        seen.len(),
        book.len()
    );
}

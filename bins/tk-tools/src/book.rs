//! `book` subcommand (Fase 6 Paso 4, ADR 0018): best-first construction of an
//! opening book with the strongest available agent (`build`), and a summary
//! report of an existing book file (`stat`).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};
use std::path::Path;
use std::time::Instant;

use tk_agents::AgentSpec;
use tk_arena::referee::TimeControl;
use tk_core::{Agent, Move, Position, Ruleset};

/// One position waiting to be expanded, ordered by how promising it looks for
/// whoever is about to move there (ADR 0018 D2: best-first expansion, not a
/// full fixed-branching search to a fixed depth in a fixed order).
struct Frontier {
    /// The position's own evaluation, from the perspective of its side to
    /// move -- used only to order the [`BinaryHeap`], never stored.
    priority: i32,
    /// Half-moves from the root.
    ply: u32,
    pos: Position,
}

impl PartialEq for Frontier {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority
    }
}
impl Eq for Frontier {}
impl PartialOrd for Frontier {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Frontier {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority.cmp(&other.priority)
    }
}

/// Runs `book build`: a best-first expansion of the game tree from the
/// initial position of `rs`, using `agent_spec` (parsed the same way the
/// arena parses `--agent`) to score every candidate move, one fresh agent
/// built once for the whole run (its own internal RNG, if any, keeps
/// advancing across calls -- deterministic given `seed` and the fixed
/// expansion order the priority queue produces, same criterion as the rest
/// of the project's `--seed` contracts).
///
/// At every position with `ply < depth` not already visited (by Zobrist key)
/// and not terminal: every legal move is scored by searching the resulting
/// position with `budget` (or, if that position is itself terminal, with the
/// exact `tk_eval::terminal_score`, no search needed) and negating the
/// result to the mover's own perspective (standard negamax convention). The
/// best `save_per_position` (or fewer, if there are not that many legal
/// moves) are written as book entries for this position, and the best
/// `moves_per_position` of *those* have their resulting positions pushed
/// back onto the frontier (unless doing so would exceed `depth`), each with
/// its own (non-negated) evaluation as priority: a child ranked strong for
/// its own mover is a branch either player would actually steer into, so it
/// is explored first.
///
/// Saving more than is expanded costs almost nothing, which is the whole
/// reason the two numbers are separate: every legal move has already been
/// searched by the time either truncation happens, so the extra entries are
/// weights that would otherwise be computed and discarded. Expanding more,
/// on the other hand, is what makes the tree wide and the build long. The
/// two used to be one number, and every book built before they were split
/// behaves as `save_per_position == moves_per_position`.
///
/// Prints progress every 20 positions processed, since this can take a
/// while. Exits the process with status 1 (after printing to stderr) if the
/// resulting book cannot be written.
#[allow(clippy::too_many_arguments)]
pub fn run_build(
    rs: &Ruleset,
    ruleset_name: &str,
    agent_spec: &str,
    tc: TimeControl,
    depth: u32,
    moves_per_position: usize,
    save_per_position: usize,
    seed: u64,
    out: &Path,
) {
    let tag = tk_book::RulesetTag::of(rs).unwrap_or_else(|| {
        eprintln!(
            "el libro solo admite los cuatro reglamentos con constructor canónico \
             ({ruleset_name:?} no es uno de ellos)"
        );
        std::process::exit(2);
    });

    let spec = AgentSpec::parse(agent_spec).unwrap_or_else(|e| {
        eprintln!("especificación de agente inválida {agent_spec:?}: {e}");
        std::process::exit(2);
    });
    let mut agent = tk_agents::build(&spec, seed).unwrap_or_else(|e| {
        eprintln!("no se pudo construir el agente {agent_spec:?}: {e}");
        std::process::exit(2);
    });
    agent.new_game(rs);
    let budget = tc.budget();

    let mut frontier: BinaryHeap<Frontier> = BinaryHeap::new();
    frontier.push(Frontier {
        priority: 0,
        ply: 0,
        pos: Position::initial(rs),
    });

    let mut visited: HashSet<u64> = HashSet::new();
    let mut entries: Vec<tk_book::Entry> = Vec::new();
    let mut positions_done: u64 = 0;
    let mut max_ply_reached: u32 = 0;
    let start = Instant::now();

    while let Some(node) = frontier.pop() {
        let key = node.pos.zobrist();
        if !visited.insert(key) {
            continue;
        }
        debug_assert!(
            node.ply < depth,
            "a position beyond the book depth was pushed onto the frontier"
        );
        if node.pos.is_terminal(rs).is_some() {
            continue;
        }

        let legal = node.pos.legal_move_list(rs);
        let mut candidates: Vec<(Move, i16, Position, i32)> = Vec::with_capacity(legal.len());
        for &mv in legal.iter() {
            let mut child = node.pos;
            child.make_move(rs, mv);
            let child_score = match child.is_terminal(rs) {
                Some(outcome) => tk_eval::terminal_score(&outcome, child.side()),
                // Empty history: this explores the opening tree breadth-first
                // from the initial position, not a single played game, so
                // there is no real move-by-move history to give the agent
                // for a candidate reached this way (ADR 0023 D4's repetition
                // heuristic simply does not apply here).
                None => agent.choose(&child, &[], budget).score,
            };
            let weight_for_parent =
                (-i32::from(child_score.0)).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
            candidates.push((mv, weight_for_parent, child, i32::from(child_score.0)));
        }
        // Best (highest weight for the mover at `node`) first.
        candidates.sort_by_key(|c| std::cmp::Reverse(c.1));
        candidates.truncate(save_per_position);

        for (rank, (mv, weight, child, child_priority)) in candidates.into_iter().enumerate() {
            entries.push(tk_book::Entry { key, mv, weight });
            // Only the best few are followed: the rest are recorded for what
            // the search thought of them, not to be played on from.
            if rank < moves_per_position && node.ply + 1 < depth {
                frontier.push(Frontier {
                    priority: child_priority,
                    ply: node.ply + 1,
                    pos: child,
                });
            }
        }

        positions_done += 1;
        max_ply_reached = max_ply_reached.max(node.ply);
        if positions_done.is_multiple_of(20) {
            eprintln!(
                "book build: {positions_done} posición(es) procesadas, {} entrada(s), \
                 {} en cola, {:.1}s",
                entries.len(),
                frontier.len(),
                start.elapsed().as_secs_f64()
            );
        }
    }

    if let Err(err) = tk_book::write_book(out, tag, max_ply_reached, &entries) {
        eprintln!("cannot write {}: {err}", out.display());
        std::process::exit(1);
    }
    println!(
        "{positions_done} posición(es), {} entrada(s), profundidad máxima {} escritas en {}",
        entries.len(),
        max_ply_reached,
        out.display()
    );
}

/// The canonical [`Ruleset`] a [`tk_book::RulesetTag`] was tagged from
/// (inverse of [`tk_book::RulesetTag::of`]; kept here rather than in
/// `tk-book` since only tools that already depend on every ruleset
/// constructor need it).
fn ruleset_for_tag(tag: tk_book::RulesetTag) -> Ruleset {
    match tag {
        tk_book::RulesetTag::Kazakh => Ruleset::kazakh(),
        tk_book::RulesetTag::Kyrgyz => Ruleset::kyrgyz(),
        tk_book::RulesetTag::Kozdatu => Ruleset::kozdatu(),
        tk_book::RulesetTag::Bestemshi => Ruleset::bestemshi(),
    }
}

/// Runs `book stat`: prints the number of distinct positions, total entries,
/// maximum depth, and the recorded moves (with weight) for the initial
/// position of the book's own rule set. Exits the process with status 1 (to
/// stderr) if `path` does not load as a valid book.
pub fn run_stat(path: &Path) {
    let book = tk_book::Book::load(path).unwrap_or_else(|e| {
        eprintln!("cannot read {}: {e}", path.display());
        std::process::exit(1);
    });

    let mut positions = 0usize;
    let mut last_key: Option<u64> = None;
    for e in book.entries() {
        if last_key != Some(e.key) {
            positions += 1;
            last_key = Some(e.key);
        }
    }

    println!("fichero: {}", path.display());
    println!("reglamento: {:?}", book.ruleset());
    println!("posiciones: {positions}");
    println!("entradas: {}", book.len());
    println!("profundidad máxima: {}", book.max_ply());

    let rs = ruleset_for_tag(book.ruleset());
    let initial_pos = Position::initial(&rs);
    let initial_moves = book.moves(initial_pos.zobrist());
    if initial_moves.is_empty() {
        println!("posición inicial: sin entradas en el libro");
    } else {
        println!("posición inicial:");
        for e in initial_moves {
            println!(
                "  {} peso {}",
                initial_pos.move_to_notation(&rs, e.mv),
                e.weight
            );
        }
    }
}

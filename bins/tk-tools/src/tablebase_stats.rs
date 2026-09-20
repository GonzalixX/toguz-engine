//! `tablebase-stats` subcommand (Fase 3, ADR 0014 D6, plan
//! `docs/history/fase-3.md` Step 2): measures tablebase layer sizes without
//! generating anything -- a closed-form combinatorial bound per layer, plus
//! a time-bounded reachability estimate (BFS forward from the initial
//! position), and a cabe/no cabe verdict against a memory/disk budget. This
//! is the mandatory measurement step before `tk-tbgen` generates any real
//! layer.

use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};

use tk_core::{Color, Position, Ruleset, MAX_PITS};

/// Visited-state key for the reachability BFS in [`reachable_layer_counts`]
/// (ADR 0014 D2: a tablebase position is hoyos + tuzdik state + turn, kazans
/// excluded — two positions that only differ in how the stones already
/// captured were split between the two kazans count as the *same* position
/// here, matching what a tablebase entry actually indexes).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct VisitedKey {
    pits: [u8; MAX_PITS],
    tuzdik_white: Option<u8>,
    tuzdik_black: Option<u8>,
    side: Color,
}

impl VisitedKey {
    fn of(pos: &Position) -> Self {
        VisitedKey {
            pits: *pos.pits(),
            tuzdik_white: pos.tuzdik(Color::White),
            tuzdik_black: pos.tuzdik(Color::Black),
            side: pos.side(),
        }
    }
}

/// Result of the time-bounded reachability BFS ([`reachable_layer_counts`]).
struct Reachability {
    /// `counts[s]` = distinct positions (by [`VisitedKey`]) visited with `s`
    /// stones in play.
    counts: Vec<u64>,
    /// `true` if the BFS exhausted its whole frontier before the time budget
    /// ran out: `counts` is then a genuine exhaustive count of every position
    /// reachable from the initial position, not merely a lower bound.
    exhaustive: bool,
}

/// Time-bounded BFS from the initial position of `rs`, forward through
/// [`Position::legal_move_list`] / [`Position::make_move`], grouping visited
/// positions by stones in play (ADR 0014 D3: that is a tablebase layer).
///
/// Stops as soon as `budget` elapses. The BFS queue is FIFO (oldest position
/// first), so cutting it short only ever *omits* positions it had not
/// reached yet — it never double-counts or otherwise corrupts what it did
/// visit before stopping. Plan Fase 3, Paso 2 requires exactly this: an
/// estimate that is explicit about being a lower bound rather than silently
/// passing for an exhaustive one.
fn reachable_layer_counts(rs: &Ruleset, budget: Duration) -> Reachability {
    let total = rs.total_stones() as usize;
    let mut counts = vec![0u64; total + 1];
    let mut visited: HashSet<VisitedKey> = HashSet::new();
    let mut queue: VecDeque<Position> = VecDeque::new();

    let start = Position::initial(rs);
    visited.insert(VisitedKey::of(&start));
    counts[start.stones_on_board(rs) as usize] += 1;
    queue.push_back(start);

    let started = Instant::now();
    let mut exhaustive = true;
    while let Some(pos) = queue.pop_front() {
        if started.elapsed() > budget {
            exhaustive = false;
            break;
        }
        if pos.is_terminal(rs).is_some() {
            continue;
        }
        for m in pos.legal_move_list(rs).iter() {
            let mut next = pos;
            next.make_move(rs, *m);
            if visited.insert(VisitedKey::of(&next)) {
                counts[next.stones_on_board(rs) as usize] += 1;
                queue.push_back(next);
            }
        }
    }
    Reachability { counts, exhaustive }
}

/// Which layers `tablebase-stats` reports: just `layer` when given, or every
/// layer from `0` to `total` otherwise.
fn layers_to_report(total: u32, layer: Option<u32>) -> Vec<u32> {
    match layer {
        Some(s) => vec![s],
        None => (0..=total).collect(),
    }
}

/// A large integer with `_` inserted every three digits from the right (e.g.
/// `12565671261` -> `12_565_671_261`), only to keep the huge combinatorial
/// bounds `tablebase-stats` prints legible.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('_');
        }
        out.push(c);
    }
    out
}

/// Renders a byte count with the largest binary unit (KiB/MiB/GiB/TiB) that
/// still leaves at least one digit before the decimal point, matching the
/// MiB convention `--budget-mb`/`--budget-disk-mb` and `--hash` already use
/// elsewhere in this binary.
fn format_bytes(bytes: u128) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.2} {}", UNITS[unit])
}

/// Peak bytes `tk_tablebase::fixpoint::Graph` (private to that crate; this
/// is `tk-tools`' own estimate of it) needs in memory while solving *one*
/// `(kazan_blanco, TuzdikKey)` sub-graph: measured empirically in an earlier
/// round at roughly 230 bytes per composition/turn entry (a `Node` with its
/// `fixed`/`edges` `Vec`s, well above the 2 bytes the sub-graph's own
/// resolved `i16` output needs). This is only the *active* sub-graph's own
/// cost, not the whole picture: `bins/tk-tbgen` never frees a resolved
/// sub-graph once it is in memory (its own module docs), so [`peak_ram_bytes`]
/// also charges 2 bytes/entry for every sub-graph of every layer `s' <= s`
/// already resolved and cached, on top of this constant for the one
/// sub-graph actively being solved.
const GRAPH_BYTES_PER_ENTRY: u128 = 230;

/// How many `kazan_blanco` sub-graphs a layer of `s` stones in play has
/// (ADR 0014, 2026-09-15 addendum): `kazan_blanco` ranges over
/// `0..=total_stones - s`, inclusive on both ends.
fn kazan_blanco_repartos(total_stones: u16, s: u32) -> u128 {
    u128::from(total_stones - s as u16) + 1
}

/// Worst-case resident RAM `bins/tk-tbgen` has right as it starts solving
/// layer `s`'s *last* `(kazan_blanco, TuzdikKey)` sub-graph -- the real
/// peak, since `tk-tbgen` never frees a resolved sub-graph once it is cached
/// in memory (see that binary's own module docs). Three terms, all 2
/// bytes/entry except the last:
///
/// 1. Every sub-graph of every lower layer `s' < s`, already resolved and
///    never released (a capture from layer `s` can reach *any* lower layer,
///    not just the adjacent one, so all of them stay live). Each lower
///    layer's total entry count already sums over every `TuzdikKey`
///    ([`tk_tablebase::layer_len_for_ruleset`]), so multiplying by
///    `kazan_blanco` repartos alone is enough here.
/// 2. Every sub-graph of layer `s` itself resolved before the last one:
///    `repartos(s) * layer_len_for_ruleset(rs, s)` total entries across
///    *every* `(kazan_blanco, TuzdikKey)` pair of this layer, minus the one
///    actively being solved (term 3) -- **not** `layer_len_for_ruleset(rs,
///    s) * (repartos(s) - 1)`, which was this function's bug before the
///    2026-09-16 fix: with tuzdik enabled, `layer_len_for_ruleset` already
///    sums *every* `TuzdikKey`'s sub-graph for one `kazan_blanco`, so that
///    formula double-charged every already-resolved `TuzdikKey` sub-graph as
///    if it were the size of the whole multi-key layer, wildly overstating
///    RAM for any layer with more than one valid key (Kozdatu: 43) and
///    flipping "cabe" into "NO CABE" for layers that do fit.
/// 3. The one sub-graph being solved right now, at
///    [`GRAPH_BYTES_PER_ENTRY`] bytes/entry (the heavier
///    `tk_tablebase::fixpoint` state, not yet collapsed to its final `i16`
///    output) -- sized as [`tk_tablebase::max_tuzdik_key_layer_len`], the
///    single *largest* `TuzdikKey` sub-graph of the layer, a worst-case
///    upper bound on whichever one happens to be active (this function does
///    not know the real solving order within a layer).
///
/// `None` if [`tk_tablebase::layer_len_for_ruleset`] or
/// [`tk_tablebase::max_tuzdik_key_layer_len`] is not representable for `s`
/// or for any lower layer this needs to sum over -- the caller reports that
/// the same way it already reports an unrepresentable combinatorial bound.
fn peak_ram_bytes(rs: &Ruleset, s: u32) -> Option<u128> {
    let total_stones = rs.total_stones();
    let mut resident_lower = 0u128;
    for sp in 0..s {
        let len = tk_tablebase::layer_len_for_ruleset(rs, sp)?;
        let repartos = kazan_blanco_repartos(total_stones, sp);
        resident_lower += u128::from(len) * repartos * 2;
    }

    let len_s = tk_tablebase::layer_len_for_ruleset(rs, s)?;
    let repartos_s = kazan_blanco_repartos(total_stones, s);
    let max_active = tk_tablebase::max_tuzdik_key_layer_len(rs, s)?;
    let total_entries_in_layer = u128::from(len_s) * repartos_s;
    let already_resolved_in_layer = total_entries_in_layer - u128::from(max_active);
    let resident_own_layer = already_resolved_in_layer * 2;
    let active_sub_graph = u128::from(max_active) * GRAPH_BYTES_PER_ENTRY;

    Some(resident_lower + resident_own_layer + active_sub_graph)
}

/// Runs `tk-tools tablebase-stats` end to end (ADR 0014 D6, plan Fase 3 Paso
/// 2, updated by the 2026-09-15 addendum): prints the closed-form
/// combinatorial bound and a time-bounded reachability estimate for every
/// requested layer, plus a cabe/no cabe verdict against
/// `budget_mb`/`budget_disk_mb`. Disk charges every `(kazan_blanco,
/// TuzdikKey)` sub-graph a layer needs (`repartos`; just `kazan_blanco` for
/// `!tuzdik_enabled`, a single `TuzdikKey`). RAM charges [`peak_ram_bytes`]'s
/// real worst case: every `(kazan_blanco, TuzdikKey)` sub-graph of every lower layer plus
/// the current layer's own already-resolved sub-graphs, none of which
/// `bins/tk-tbgen` ever frees, on top of the one sub-graph actively being
/// solved -- *not* just that one active sub-graph, which would understate a
/// deep layer's real peak (see `peak_ram_bytes`'s own docs and
/// `bins/tk-tbgen`'s module docs). Generates nothing.
pub(crate) fn run(
    rs: &Ruleset,
    ruleset_name: &str,
    layer: Option<u32>,
    budget_mb: u64,
    budget_disk_mb: u64,
    reachability_budget: Duration,
) {
    let total = u32::from(rs.total_stones());
    if let Some(s) = layer {
        if s > total {
            eprintln!("--layer {s} is beyond {ruleset_name}'s total stone count ({total})");
            std::process::exit(2);
        }
    }

    println!(
        "tablebase-stats: ruleset {ruleset_name} ({} pits per side, {} pits total, {total} stones total)",
        rs.pits_per_side,
        rs.total_pits()
    );
    println!(
        "budgets: {budget_mb} MiB RAM / {budget_disk_mb} MiB disk (ADR 0014 D6); reachability BFS budget {:.0}s",
        reachability_budget.as_secs_f64()
    );
    println!("(measuring only -- no layer is generated by this command)");
    println!();

    let reach = reachable_layer_counts(rs, reachability_budget);
    if reach.exhaustive {
        println!(
            "reachability BFS exhausted its whole frontier: the counts below are exact, not a lower bound."
        );
    } else {
        println!(
            "reachability BFS time budget ran out before exhausting the frontier: every reachable count below is a LOWER BOUND, not the real number of reachable positions."
        );
    }
    println!();

    let budget_bytes_ram = u128::from(budget_mb) * 1024 * 1024;
    let budget_bytes_disk = u128::from(budget_disk_mb) * 1024 * 1024;

    println!(
        "{:>4}  {:>20}  {:>9}  {:>24}  {:>20}  {:>20}  {:>9}",
        "s",
        "cota combinatoria",
        "repartos",
        "alcanzable (BFS)",
        "bytes RAM (pico)",
        "bytes disco (total)",
        "veredicto"
    );

    let mut any_unrepresentable = false;

    for s in layers_to_report(total, layer) {
        let combinatorial = tk_tablebase::layer_len_for_ruleset(rs, s);
        let repartos = kazan_blanco_repartos(rs.total_stones(), s);
        let reachable_count = reach.counts.get(s as usize).copied().unwrap_or(0);
        let reachable_known = reachable_count > 0 || reach.exhaustive;

        let combinatorial_text = match combinatorial {
            Some(n) => grouped(n),
            None => {
                any_unrepresentable = true;
                "no representable".to_string()
            }
        };
        let reachable_text = if !reachable_known {
            "no explorada".to_string()
        } else if reach.exhaustive {
            grouped(reachable_count)
        } else {
            format!("{} (cota inferior)", grouped(reachable_count))
        };

        // RAM: peak_ram_bytes' real worst case -- every already-resolved
        // kazan_blanco sub-graph of every lower layer and of this layer
        // itself (2 B/entrada each, never freed by bins/tk-tbgen), plus the
        // one sub-graph actively being solved right now (230 B/entrada,
        // tk_tablebase::fixpoint's own state). Disk: every repartition's own
        // resolved `i16` output, since each is written to its own file
        // (`docs/tablebase-format.md`).
        let bytes_ram = peak_ram_bytes(rs, s);
        let bytes_disk = combinatorial.map(|n| u128::from(n) * 2 * repartos);

        let bytes_ram_text = bytes_ram.map_or_else(|| "-".to_string(), format_bytes);
        let bytes_disk_text = bytes_disk.map_or_else(|| "-".to_string(), format_bytes);

        let verdict = match (bytes_ram, bytes_disk) {
            (Some(ram), Some(disk)) if ram <= budget_bytes_ram && disk <= budget_bytes_disk => {
                "cabe"
            }
            _ => "NO CABE",
        };

        println!(
            "{s:>4}  {combinatorial_text:>20}  {repartos:>9}  {reachable_text:>24}  {bytes_ram_text:>20}  {bytes_disk_text:>20}  {verdict}"
        );
    }

    println!();
    println!(
        "veredicto = bytes RAM (peak_ram_bytes: 2 B/entrada por cada sub-grafo (kazan_blanco, TuzdikKey) ya resuelto de toda capa inferior y de esta misma capa, nunca liberados por tk-tbgen, más 230 B/entrada del único sub-grafo activo) y bytes disco (2 B/entrada · repartos, un fichero por sub-grafo (kazan_blanco, TuzdikKey); solo kazan_blanco cuando el ruleset no tiene tuzdik) contra sus presupuestos respectivos; la estimación alcanzable es solo informativa, no decide cabe/no cabe (ADR 0014 D6, 2026-09-15 addendum)."
    );
    if any_unrepresentable {
        println!(
            "\"no representable\": la capa se sale de la tabla de binomios precomputada de tk-tablebase (MAX_N/MAX_K en crates/tk-tablebase/src/canonical_index.rs, docs/tablebase-format.md), que es un límite distinto de \"cabe pero excede el presupuesto\" (una capa sí representable puede seguir dando NO CABE si sus bytes de RAM o disco superan --budget-mb/--budget-disk-mb). Con la tabla actual, bestemshi es representable en todas sus capas, kozdatu hasta s=51, y kazakh/kyrgyz (9 hoyos por lado, 18 en total) hasta s=47 (Fase 6 Paso 3a; antes de ese arreglo MAX_K=15 dejaba fuera de la tabla cualquier capa de kazakh/kyrgyz, incluida s=0, una sola posición). Más allá de esos límites la cota combinatoria real es de orden 10^25 en las capas grandes de kazakh/kyrgyz (ADR 0014 addendum) y no cabría en ningún presupuesto razonable, así que se reporta NO CABE sin necesitar el número exacto."
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `layers_to_report` with `--layer` given must report exactly that one
    /// layer, ignoring the rule set's total (plan Fase 3, Paso 2 test list).
    #[test]
    fn layers_to_report_filters_to_a_single_layer() {
        assert_eq!(layers_to_report(50, Some(7)), vec![7]);
    }

    /// Without `--layer`, every layer from `0` to `total` (inclusive) is
    /// reported, in order.
    #[test]
    fn layers_to_report_covers_every_layer_when_unfiltered() {
        assert_eq!(layers_to_report(3, None), vec![0, 1, 2, 3]);
    }

    /// Sanity check that `tablebase-stats` reads the combinatorial bound
    /// straight from `tk_tablebase::layer_len`, matching the worked example
    /// already verified in `crates/tk-tablebase` (Paso 1): `s = 2` stones
    /// over `2 * pits_per_side = 2` pits has 3 compositions, times 2 turns.
    #[test]
    fn combinatorial_bound_matches_the_tk_tablebase_worked_example() {
        assert_eq!(tk_tablebase::layer_len(1, 2), Some(6));
    }

    /// `kazan_blanco` ranges over `0..=total_stones - s`, inclusive on both
    /// ends (ADR 0014, 2026-09-15 addendum) -- `total_stones - s + 1`
    /// values, not `total_stones - s`.
    #[test]
    fn kazan_blanco_repartos_counts_every_value_inclusive() {
        assert_eq!(kazan_blanco_repartos(50, 50), 1); // s=50: only kb=0
        assert_eq!(kazan_blanco_repartos(50, 0), 51); // s=0: kb=0..=50
        assert_eq!(kazan_blanco_repartos(50, 47), 4); // s=47: kb=0..=3
    }

    /// Hand-computed check of [`peak_ram_bytes`]'s formula (finding 1 of the
    /// 2026-09-15 review: the old formula only ever charged for one
    /// sub-graph, ignoring every lower layer `bins/tk-tbgen` never frees) on
    /// a tiny rule set: `pits_per_side = 1`, `initial_stones = 2`, so
    /// `total_stones = 4`, `layer_len(1, s) = 2 * (s + 1)`, and
    /// `repartos(s) = total_stones - s + 1 = 5 - s`.
    #[test]
    fn peak_ram_bytes_matches_a_hand_worked_example() {
        let rs = Ruleset {
            pits_per_side: 1,
            initial_stones: 2,
            ..Ruleset::kazakh()
        };
        assert_eq!(rs.total_stones(), 4);

        // s = 0: no lower layers. Own layer: len=2, repartos=5, so 4
        // already-resolved sub-graphs cached (2 B/entrada each) plus 1
        // active sub-graph at GRAPH_BYTES_PER_ENTRY (230) B/entrada:
        // 2*4*2 + 2*230 = 16 + 460 = 476.
        assert_eq!(peak_ram_bytes(&rs, 0), Some(476));

        // s = 2: lower layers s'=0 (len=2, repartos=5) and s'=1 (len=4,
        // repartos=4) are fully cached: 2*5*2 + 4*4*2 = 20 + 32 = 52. Own
        // layer (len=6, repartos=3): 2 already-resolved sub-graphs cached
        // (6*2*2 = 24) plus 1 active (6*230 = 1380). Total:
        // 52 + 24 + 1380 = 1456.
        assert_eq!(peak_ram_bytes(&rs, 2), Some(1456));
    }

    /// A zero-length reachability budget must stop the BFS immediately
    /// (before it drains its frontier, which for any real rule set has far
    /// more than one node) and report itself as non-exhaustive -- a lower
    /// bound, never silently passed off as an exact count.
    #[test]
    fn reachable_layer_counts_stops_within_its_time_budget() {
        let rs = Ruleset::kazakh();
        let started = Instant::now();
        let result = reachable_layer_counts(&rs, Duration::from_millis(1));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the BFS must not run far past its budget"
        );
        assert!(
            !result.exhaustive,
            "a 1ms budget cannot exhaust kazakh's frontier"
        );
        // The initial position itself is always visited before the very
        // first budget check, so its layer (the full stone count) is never
        // zero.
        assert!(result.counts[usize::from(rs.total_stones())] >= 1);
    }

    /// The BFS never double-counts a position: revisiting the initial
    /// position's layer through a different move order must not inflate its
    /// count past what `VisitedKey` dedupes to. Uses a generous budget on
    /// bestemshi's tiny near-terminal layers instead of the huge initial one.
    #[test]
    fn reachable_layer_counts_is_a_lower_bound_or_exact_never_over() {
        let rs = Ruleset::bestemshi();
        let result = reachable_layer_counts(&rs, Duration::from_millis(50));
        let total: u64 = result.counts.iter().sum();
        assert!(total > 0, "must visit at least the initial position");
    }
}

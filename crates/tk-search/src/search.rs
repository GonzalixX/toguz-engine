//! Iterative-deepening PVS / MTD(f) driver and the negamax core (ADR 0011).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tk_core::{AgentReport, Budget, Move, MoveList, Position, Ruleset, Score};
use tk_eval::{evaluate, terminal_score, Weights};

use crate::repetition::{kazan_sum, KeyStack};
use crate::tt::{Bound, TransTable};

/// Deepest ply the search will ever reach (nominal depth plus extensions).
pub const MAX_PLY: usize = 128;

/// Sentinel above any real margin (`Score::MAX_MARGIN` is 16 200).
const INF: i32 = 30_000;

/// Nodes between two clock / stop-flag checks.
const CHECK_EVERY: u64 = 1024;

/// Root algorithm (ADR 0011).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algo {
    /// Principal variation search with aspiration windows (default).
    Pvs,
    /// MTD(f): repeated null-window searches converging on the value.
    Mtdf,
}

/// Search options. Every heuristic can be switched off so that its
/// contribution can be measured by SPRT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Transposition table size in MB.
    pub hash_mb: usize,
    /// Root algorithm.
    pub algo: Algo,
    /// Try the transposition-table move first.
    pub tt_move: bool,
    /// History heuristic.
    pub history: bool,
    /// Aspiration windows around the previous iteration's score (PVS only).
    pub aspiration: bool,
    /// Half-width of the initial aspiration window, hundredths of a stone.
    pub aspiration_window: i32,
    /// Extend by one ply after a move that captures at least this many stones
    /// or creates a tuzdik; `0` disables the extension.
    pub extend_capture: u8,
    /// Proof mode (`tk-tools solve`): transposition-table cut-offs are taken
    /// only from entries whose whole subtree ended in terminal positions, so
    /// an iteration that reports `evals == 0` has a game-theoretically exact
    /// root score.
    pub prove: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            hash_mb: 64,
            algo: Algo::Pvs,
            tt_move: true,
            history: true,
            aspiration: true,
            aspiration_window: 50,
            extend_capture: 0,
            prove: false,
        }
    }
}

/// What the search reports after every completed iteration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Iteration {
    /// Nominal depth just completed.
    pub depth: u8,
    /// Root score, side to move.
    pub score: Score,
    /// Nodes searched so far (all iterations).
    pub nodes: u64,
    /// Wall-clock time since the search started.
    pub elapsed: Duration,
    /// Principal variation.
    pub pv: Vec<Move>,
    /// Transposition-table fill, permille.
    pub hashfull: u32,
    /// Static evaluations at non-terminal leaves during this iteration alone
    /// (not cumulative; see [`Stats::evals`] for the running total). Zero
    /// means every line searched this iteration ended in a terminal
    /// position, so the root score just reported is game-theoretically
    /// exact (used by `tk-tools solve`).
    pub evals: u64,
}

/// Cumulative statistics of the last search.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    /// Nodes visited (every call to the negamax core).
    pub nodes: u64,
    /// Transposition-table probes that found the position.
    pub tt_hits: u64,
    /// Cut-offs taken directly from the transposition table.
    pub tt_cutoffs: u64,
    /// Beta cut-offs at interior nodes.
    pub cutoffs: u64,
    /// Beta cut-offs on the first move searched.
    pub first_move_cutoffs: u64,
    /// Root re-searches forced by a failed aspiration window.
    pub aspiration_fails: u32,
    /// Plies added by the domain extension.
    pub extensions: u64,
    /// Static evaluations at non-terminal leaves, accumulated over every
    /// iteration of the current search. See [`Iteration::evals`] for the
    /// per-iteration count `tk-tools solve` actually checks.
    pub evals: u64,
    /// Positions resolved by an exact tablebase lookup instead of search or
    /// evaluation (ADR 0014 Paso 4). Lets a SPRT comparing the probe on vs.
    /// off distinguish "no Elo gain" from "the probe never triggered"
    /// (e.g. a wrong `TbPath`/`tb=` path).
    pub tb_hits: u64,
}

/// A reusable searcher: holds the transposition table, history and the
/// evaluation weights across the moves of a game.
pub struct Searcher {
    weights: Weights,
    opts: Options,
    tt: TransTable,
    history: [[i32; 32]; 2],
    pv_table: [[Move; MAX_PLY]; MAX_PLY],
    pv_len: [usize; MAX_PLY],
    stats: Stats,
    stop: Arc<AtomicBool>,
    // Per-search limits.
    start: Instant,
    deadline: Option<Instant>,
    node_limit: u64,
    aborted: bool,
    root_depth: i32,
    /// Best root move found on a non-first move during the current
    /// iteration; used when the iteration is aborted.
    partial_root_best: Option<Move>,
    /// Endgame-tablebase probe (ADR 0014 Paso 4), loaded on demand via
    /// [`Searcher::load_tablebase`]. `None` when no tablebase was loaded.
    tablebase: Option<tk_tablebase::Probe>,
    /// NNUE network (Fase 4 Paso 5, ADR 0015 addendum "Paso 5"), loaded on
    /// demand via [`Searcher::load_nnue`]. When present, it replaces
    /// `tk_eval::evaluate` at every leaf; `None` keeps the classical
    /// evaluator (the default, unchanged behaviour).
    nnue: Option<tk_nnue::quant::QuantizedNetwork>,
    /// Repetition detection for the search path in progress (ADR 0023 D4).
    /// Rebuilt at the start of every [`Searcher::search`] call from the
    /// `history` argument; empty (root only) when `repetition_draw` is
    /// `false`, since nothing ever reads it in that case.
    keystack: KeyStack,
    /// `rs.repetition_draw` of the current search (ADR 0023 D4): `false`
    /// reproduces the pre-ADR-0023 search bit-for-bit, `keystack` unused.
    repetition_draw: bool,
}

impl Searcher {
    /// Creates a searcher with `weights` and `opts` (allocates the table).
    #[must_use]
    pub fn new(weights: Weights, opts: Options) -> Self {
        Searcher {
            weights,
            opts,
            tt: TransTable::new(opts.hash_mb),
            history: [[0; 32]; 2],
            pv_table: [[Move::NONE; MAX_PLY]; MAX_PLY],
            pv_len: [0; MAX_PLY],
            stats: Stats::default(),
            stop: Arc::new(AtomicBool::new(false)),
            start: Instant::now(),
            deadline: None,
            node_limit: u64::MAX,
            aborted: false,
            root_depth: 0,
            partial_root_best: None,
            tablebase: None,
            nnue: None,
            keystack: KeyStack::default(),
            repetition_draw: false,
        }
    }

    /// The options in force.
    #[must_use]
    pub fn options(&self) -> &Options {
        &self.opts
    }

    /// The evaluation weights in force.
    #[must_use]
    pub fn weights(&self) -> &Weights {
        &self.weights
    }

    /// Replaces the evaluation weights (the table is cleared: its scores were
    /// computed with the old ones).
    pub fn set_weights(&mut self, weights: Weights) {
        self.weights = weights;
        self.tt.clear();
    }

    /// Statistics of the last search.
    #[must_use]
    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    /// A flag another thread can raise to abort the running search; the
    /// search then returns the best move of the last completed iteration.
    #[must_use]
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }

    /// Forgets everything learnt in the previous game (table, history). Call
    /// it from `Agent::new_game`.
    pub fn new_game(&mut self) {
        self.tt.clear();
        self.history = [[0; 32]; 2];
    }

    /// Loads tablebase layers from `root` for `Searcher::probe_tablebase`
    /// (ADR 0014 Paso 4). Lazy: nothing is read from disk until a search
    /// actually visits a covered position.
    pub fn load_tablebase(&mut self, root: impl Into<std::path::PathBuf>) {
        self.tablebase = Some(tk_tablebase::Probe::new(root));
    }

    /// Loads an NNUE network from `path` for leaf evaluation (Fase 4 Paso 5,
    /// ADR 0015 addendum "Paso 5"), replacing `tk_eval::evaluate` at every
    /// leaf while loaded. Unlike `load_tablebase`, this fails fast: shape and
    /// metadata are validated as soon as the file is read, not lazily.
    pub fn load_nnue(
        &mut self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<(), tk_nnue::quant::NnueError> {
        self.nnue = Some(tk_nnue::quant::QuantizedNetwork::load(path)?);
        Ok(())
    }

    /// Whether an NNUE network is currently loaded (`load_nnue`).
    #[must_use]
    pub fn nnue_loaded(&self) -> bool {
        self.nnue.is_some()
    }

    /// Endgame-tablebase probe (ADR 0014 Paso 4): `None` when no tablebase
    /// was loaded, or when `pos`'s layer was never generated.
    #[inline]
    fn probe_tablebase(&mut self, rs: &Ruleset, pos: &Position) -> Option<Score> {
        self.tablebase.as_mut()?.probe(rs, pos)
    }

    /// Searches `pos` (which must be non-terminal with at least one legal
    /// move) within `budget`, calling `on_iteration` after every completed
    /// depth.
    ///
    /// `history` is the game's key history (`tk_core::Game::history`): the
    /// keys of the positions before `pos` that can still recur, oldest
    /// first. It seeds the repetition detection this search applies at every
    /// non-root node (ADR 0023 D4); pass an empty slice when unknown or when
    /// `rs.repetition_draw` is `false` (in which case it is never read).
    pub fn search(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        history: &[u64],
        budget: Budget,
        on_iteration: &mut dyn FnMut(&Iteration),
    ) -> AgentReport {
        self.start = Instant::now();
        self.deadline = budget.time.map(|t| self.start + t);
        self.node_limit = budget.nodes.unwrap_or(u64::MAX);
        self.aborted = false;
        self.stats = Stats::default();
        self.tt.new_search();
        self.age_history();
        self.repetition_draw = rs.repetition_draw;
        // `KeyStack::default()` (empty, never read) when the heuristic is
        // off: no point seeding and pushing/popping a stack `negamax` never
        // queries (the `self.repetition_draw` guard at every call site
        // below already skips reading it either way, but this also skips
        // the seeding allocation and every push/pop's own bookkeeping).
        self.keystack = if self.repetition_draw {
            KeyStack::new(history, pos)
        } else {
            KeyStack::default()
        };

        let max_depth = i32::from(budget.depth.unwrap_or(u8::MAX).min((MAX_PLY - 2) as u8));
        let mut root = *pos;
        debug_assert!(
            root.is_terminal(rs).is_none(),
            "search called on a terminal position"
        );
        let root_moves = root.legal_move_list(rs);
        assert!(
            !root_moves.is_empty(),
            "search called on a position without moves"
        );

        let mut best_move = root_moves[0];
        let mut best_score: i32 = 0;
        let mut best_pv: Vec<Move> = vec![best_move];
        let mut completed_depth: u8 = 0;

        let mut depth = 1;
        while depth <= max_depth {
            self.root_depth = depth;
            self.partial_root_best = None;
            let evals_before_iteration = self.stats.evals;
            let prev = best_score;
            let result = match self.opts.algo {
                Algo::Pvs => self.root_pvs(&mut root, rs, depth, prev, depth > 1),
                Algo::Mtdf => self.root_mtdf(&mut root, rs, depth, prev),
            };
            match result {
                Some((score, mv)) => {
                    best_score = score;
                    best_move = mv;
                    best_pv = self.pv_table[0][..self.pv_len[0]].to_vec();
                    if best_pv.first() != Some(&mv) {
                        best_pv = vec![mv];
                    }
                    completed_depth = depth as u8;
                }
                None => {
                    // Aborted mid-iteration: keep an improvement found on a
                    // fully searched root move, otherwise the previous result.
                    if let Some(mv) = self.partial_root_best.take() {
                        if mv != best_move {
                            best_move = mv;
                            best_pv = vec![mv];
                        }
                    }
                    break;
                }
            }
            on_iteration(&Iteration {
                depth: completed_depth,
                score: to_score(best_score),
                nodes: self.stats.nodes,
                elapsed: self.start.elapsed(),
                pv: best_pv.clone(),
                hashfull: self.tt.hashfull(),
                evals: self.stats.evals - evals_before_iteration,
            });
            if self.out_of_budget_for_next_iteration()
                || (root_moves.len() == 1 && !self.opts.prove)
            {
                break;
            }
            depth += 1;
        }

        // A stop raised during (or before) this search has been honoured;
        // the next search starts clean.
        self.stop.store(false, Ordering::Relaxed);
        AgentReport {
            best_move,
            score: to_score(best_score),
            pv: best_pv,
            nodes: self.stats.nodes,
            depth: completed_depth,
        }
    }

    /// Whether starting another iteration would clearly overrun the clock.
    fn out_of_budget_for_next_iteration(&self) -> bool {
        if self.stop.load(Ordering::Relaxed) || self.stats.nodes >= self.node_limit {
            return true;
        }
        match self.deadline {
            Some(deadline) => {
                let elapsed = self.start.elapsed();
                let total = deadline.saturating_duration_since(self.start);
                // The next iteration costs several times the previous one.
                elapsed.as_micros() * 2 > total.as_micros()
            }
            None => false,
        }
    }

    // ------------------------------------------------------------------ root

    /// PVS root with aspiration windows. Returns `None` when aborted.
    fn root_pvs(
        &mut self,
        root: &mut Position,
        rs: &Ruleset,
        depth: i32,
        prev: i32,
        use_aspiration: bool,
    ) -> Option<(i32, Move)> {
        let (mut alpha, mut beta, mut delta) = if self.opts.aspiration && use_aspiration {
            let d = self.opts.aspiration_window.max(1);
            ((prev - d).max(-INF), (prev + d).min(INF), d)
        } else {
            (-INF, INF, 0)
        };
        let mut fails = 0u32;
        loop {
            let score = self.negamax(root, rs, depth, 0, alpha, beta);
            if self.aborted {
                return None;
            }
            // ADR 0011: reopen x2, x4, then the full window.
            if score <= alpha && alpha > -INF {
                self.stats.aspiration_fails += 1;
                fails += 1;
                alpha = if fails >= 3 {
                    -INF
                } else {
                    (alpha - delta).max(-INF)
                };
                delta *= 2;
            } else if score >= beta && beta < INF {
                self.stats.aspiration_fails += 1;
                fails += 1;
                beta = if fails >= 3 {
                    INF
                } else {
                    (beta + delta).min(INF)
                };
                delta *= 2;
            } else {
                let mv = if self.pv_len[0] > 0 {
                    self.pv_table[0][0]
                } else {
                    self.tt_move_at(root)
                };
                return Some((score, mv));
            }
        }
    }

    /// MTD(f) root. Returns `None` when aborted.
    fn root_mtdf(
        &mut self,
        root: &mut Position,
        rs: &Ruleset,
        depth: i32,
        first_guess: i32,
    ) -> Option<(i32, Move)> {
        let mut g = first_guess;
        let mut lower = -INF;
        let mut upper = INF;
        let mut best = Move::NONE;
        while lower < upper {
            let beta = if g == lower { g + 1 } else { g };
            g = self.negamax(root, rs, depth, 0, beta - 1, beta);
            if self.aborted {
                return None;
            }
            if g < beta {
                upper = g;
            } else {
                lower = g;
                // A fail-high at the root names the move that achieved it.
                if self.pv_len[0] > 0 {
                    best = self.pv_table[0][0];
                }
            }
        }
        if best.is_none() {
            best = self.tt_move_at(root);
        }
        if best.is_none() {
            best = root.legal_move_list(rs)[0];
        }
        Some((g, best))
    }

    fn tt_move_at(&self, pos: &Position) -> Move {
        self.tt
            .probe(pos.zobrist())
            .map(|e| e.best_move())
            .unwrap_or(Move::NONE)
    }

    // --------------------------------------------------------------- negamax

    /// Fail-soft PVS negamax. Returns a meaningless value once
    /// `self.aborted` is set; callers must check the flag.
    fn negamax(
        &mut self,
        pos: &mut Position,
        rs: &Ruleset,
        depth: i32,
        ply: usize,
        mut alpha: i32,
        beta: i32,
    ) -> i32 {
        self.stats.nodes += 1;
        self.pv_len[ply] = 0;
        if self.stats.nodes >= self.node_limit
            || (self.stats.nodes.is_multiple_of(CHECK_EVERY) && self.must_stop())
        {
            self.aborted = true;
            return 0;
        }

        if let Some(outcome) = pos.is_terminal(rs) {
            return i32::from(terminal_score(&outcome, pos.side()).raw());
        }
        // ADR 0023 D4: a non-root position whose key already occurred in the
        // caller's history or earlier on this search path is scored as a
        // draw -- a heuristic, not the threefold rule itself (that lives in
        // `tk_core::Game::outcome`, which alone knows the whole game). Never
        // applied at the root (D4: "the root is never a repetition draw by
        // itself"), and skipped entirely when `repetition_draw` is `false`
        // so the search stays bit-identical to before this ADR.
        if ply > 0
            && self.repetition_draw
            && self.keystack.is_repetition(pos.zobrist(), kazan_sum(pos))
        {
            // Not a proof (D4: the rule itself lives in `tk_core::Game`,
            // this is only a heuristic): counted the same way a static
            // `evaluate` leaf is, so an ancestor whose subtree passes
            // through this node is never mistakenly marked `proven` in the
            // transposition table (`self.stats.evals == evals_before`,
            // below) or reported solved by `tk-tools solve`
            // (`Iteration::evals == 0`).
            self.stats.evals += 1;
            return 0;
        }
        // Never cut on the tablebase at the root (`ply == 0`): `root_pvs`/
        // `root_mtdf` call `negamax` directly on the root position, and a
        // probe hit here would return an exact value without ever visiting
        // a root move, leaving `pv_table[0]` empty and the report's
        // `best_move` falling back to `Move::NONE` (illegal) instead of a
        // real move. Children at `ply >= 1` still cut immediately, which is
        // where the actual node-count savings come from; the root just does
        // one ply of real move selection on top of exact child values.
        if ply > 0 {
            if let Some(tb) = self.probe_tablebase(rs, pos) {
                self.stats.tb_hits += 1;
                return i32::from(tb.raw());
            }
        }
        if depth <= 0 || ply >= MAX_PLY - 1 {
            self.stats.evals += 1;
            let score = match &self.nnue {
                Some(net) => net.evaluate_position(rs, pos),
                None => evaluate(pos, rs, &self.weights),
            };
            return i32::from(score.raw());
        }

        let alpha_orig = alpha;
        // PV nodes (open window) never cut on the table: their value must
        // come from a real search so the principal variation is complete.
        let is_pv = beta - alpha > 1;
        let key = pos.zobrist();
        let mut tt_move = Move::NONE;
        if let Some(e) = self.tt.probe(key) {
            self.stats.tt_hits += 1;
            if self.opts.tt_move {
                tt_move = e.best_move();
            }
            // A proven entry is exact at any depth (its whole subtree ended
            // in terminal positions); an unproven one still needs to have
            // been searched at least as deep as the current call.
            let depth_ok = e.proven() || i32::from(e.depth) >= depth;
            if !is_pv && depth_ok && ply > 0 && (!self.opts.prove || e.proven()) {
                let s = i32::from(e.score);
                let cut = match e.bound() {
                    Bound::Exact => true,
                    Bound::Lower => s >= beta,
                    Bound::Upper => s <= alpha,
                    Bound::None => false,
                };
                if cut {
                    self.stats.tt_cutoffs += 1;
                    return s;
                }
            }
        }

        let mut moves = MoveList::new();
        pos.legal_moves(rs, &mut moves);
        let me = pos.side();
        let kazan_before = pos.kazan(me);
        let had_tuzdik = pos.tuzdik(me).is_some();
        let ordered = self.order_moves(pos, &moves, tt_move);

        // Pushed once per node, right before generating and recursing into
        // its children, and popped right after: everything between here and
        // the matching pop can safely query `self.keystack` (ADR 0023 D4).
        // Not pushed at the root (`ply == 0`): `KeyStack::new` already seeded
        // it there, and the root itself is never checked for repetition.
        // Skipped entirely with `repetition_draw` off: nothing below this
        // point ever reads `self.keystack` in that case either (guarded the
        // same way at the check above), so pushing would only cost time.
        if ply > 0 && self.repetition_draw {
            self.keystack.push(pos.zobrist(), kazan_sum(pos));
        }

        let evals_before = self.stats.evals;
        let mut best = -INF;
        let mut best_move = Move::NONE;
        let mut aborted_mid_loop = false;
        for (i, &m) in ordered.iter().enumerate() {
            let undo = pos.make_move(rs, m);
            let ext = self.extension(pos, me, kazan_before, had_tuzdik, ply);
            let new_depth = depth - 1 + ext;
            let mut score;
            if i == 0 {
                score = -self.negamax(pos, rs, new_depth, ply + 1, -beta, -alpha);
            } else {
                score = -self.negamax(pos, rs, new_depth, ply + 1, -alpha - 1, -alpha);
                if !self.aborted && score > alpha && score < beta {
                    score = -self.negamax(pos, rs, new_depth, ply + 1, -beta, -alpha);
                }
            }
            pos.unmake_move(undo);
            if self.aborted {
                aborted_mid_loop = true;
                break;
            }
            if score > best {
                best = score;
                best_move = m;
                if score > alpha {
                    alpha = score;
                    self.update_pv(ply, m);
                    if ply == 0 && i > 0 {
                        self.partial_root_best = Some(m);
                    }
                    if alpha >= beta {
                        self.stats.cutoffs += 1;
                        if i == 0 {
                            self.stats.first_move_cutoffs += 1;
                        }
                        self.record_cutoff(me, m, depth);
                        break;
                    }
                }
            }
        }

        if ply > 0 && self.repetition_draw {
            self.keystack.pop();
        }
        if aborted_mid_loop {
            return 0;
        }

        let bound = if best <= alpha_orig {
            Bound::Upper
        } else if best >= beta {
            Bound::Lower
        } else {
            Bound::Exact
        };
        // `Entry::eval` is reserved (ADR 0011); computing a static evaluation
        // at every interior node just to fill it costs a full pass per node.
        self.tt.store(
            key,
            best.clamp(-INF, INF) as i16,
            0,
            depth.clamp(0, 255) as u8,
            bound,
            self.stats.evals == evals_before,
            best_move,
        );
        best
    }

    #[inline]
    fn must_stop(&self) -> bool {
        if self.stop.load(Ordering::Relaxed) {
            return true;
        }
        match self.deadline {
            Some(d) => Instant::now() >= d,
            None => false,
        }
    }

    /// Domain extension (ADR 0011): one extra ply after a capture of at least
    /// `extend_capture` stones or a tuzdik creation, within the ply cap.
    #[inline]
    fn extension(
        &mut self,
        pos: &Position,
        me: tk_core::Color,
        kazan_before: u8,
        had_tuzdik: bool,
        ply: usize,
    ) -> i32 {
        let k = self.opts.extend_capture;
        if k == 0 || ply as i32 >= 2 * self.root_depth {
            return 0;
        }
        let captured = pos.kazan(me).saturating_sub(kazan_before);
        if captured >= k || (!had_tuzdik && pos.tuzdik(me).is_some()) {
            self.stats.extensions += 1;
            1
        } else {
            0
        }
    }

    #[inline]
    fn update_pv(&mut self, ply: usize, m: Move) {
        self.pv_table[ply][0] = m;
        let child_len = if ply + 1 < MAX_PLY {
            self.pv_len[ply + 1]
        } else {
            0
        };
        let len = child_len.min(MAX_PLY - 1 - ply);
        for i in 0..len {
            self.pv_table[ply][i + 1] = self.pv_table[ply + 1][i];
        }
        self.pv_len[ply] = len + 1;
    }

    #[inline]
    fn record_cutoff(&mut self, me: tk_core::Color, m: Move, depth: i32) {
        if self.opts.history {
            let h = &mut self.history[me.index()][usize::from(m.raw() & 0x1F)];
            *h = (*h + depth * depth).min(1 << 20);
        }
    }

    fn age_history(&mut self) {
        for side in &mut self.history {
            for h in side.iter_mut() {
                *h /= 8;
            }
        }
    }

    // -------------------------------------------------------------- ordering

    /// Orders `moves` best-first: TT move, then history (each component
    /// optional, ADR 0011).
    fn order_moves(&self, pos: &Position, moves: &MoveList, tt_move: Move) -> MoveList {
        let n = moves.len();
        let mut keys = [0i32; MoveList::CAPACITY];
        let me = pos.side();
        for (i, &m) in moves.iter().enumerate() {
            let mut k = 0i32;
            if m == tt_move {
                k += 1 << 24;
            }
            if self.opts.history {
                k += self.history[me.index()][usize::from(m.raw() & 0x1F)].min(2047);
            }
            keys[i] = k;
        }
        // Insertion sort, stable, descending: n <= 18.
        let mut idx = [0usize; MoveList::CAPACITY];
        for (i, slot) in idx.iter_mut().enumerate().take(n) {
            *slot = i;
        }
        for i in 1..n {
            let mut j = i;
            while j > 0 && keys[idx[j - 1]] < keys[idx[j]] {
                idx.swap(j - 1, j);
                j -= 1;
            }
        }
        let mut out = MoveList::new();
        for &i in &idx[..n] {
            out.push(moves[i]);
        }
        out
    }
}

#[inline]
fn to_score(v: i32) -> Score {
    Score(v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16)
}

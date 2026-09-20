# PROJECT BRIEF — Toguz Korgool / Togyzkumalak Engine and AI Lab

> Founding document, written 2026-09-13. Superseded piece by piece: rules
> by `docs/rules-*.md` and `docs/rules-open-questions.md`; contracts by
> the code and ADR 0009; phases and closing criteria by `docs/history/`;
> methodology by ADR 0010 and ADR 0019; working rules by `CLAUDE.md`.
> Kept because citations of the form "brief §N" across the repository
> resolve here; section numbers below are unchanged.

---

## 0. Context and objective

We are building **the strongest game engine in the world for Toguz Korgool** (Kyrgyz) / **Togyzkumalak** (Kazakh), a game in the mancala family. This is not a toy: it is an applied research project with a concrete competitive goal and potential for academic publication.

**The gap we are attacking.** The public state of the art is surprisingly weak:

- The de facto reference engine is the proprietary program by **Yernar Shambayev** (Pavlodar, Kazakhstan), champion of the World Computer Togyzkumalak Championship (Pardubice, 2015 and 2019). It is a classical minimax with alpha-beta pruning, an opening book, and a database of master games. There is no code, no paper, and no reproducible strength evaluation. Just an Android binary.
- The 2026 developments (an Almaty app with a neural network and the _Toguz Arena_ platform) are AlphaZero-style networks trained on little data (from ~10,000 games to 18.4 million positions), with no open source and no independent strength measurement.
- **No one has published endgame tablebases for this game.** It is the most exploitable technical gap: related mancala games have been solved this way (Awari/Oware, solved by Romein and Bal in 2003 via retrograde analysis over 889,063,398,406 positions; Kalah, solved by Irving, Donkers and Uiterwijk with MTD(f) plus endgame databases).
- The full game **cannot** be solved: an estimated ~10³⁷ positions and ~10⁸³ games. But the branching factor is ≤9, which makes deep search very cheap and endgame tablebases very attractive.

**What we are building, in one sentence:** a fast, verified rules core, a strong classical search engine, endgame tablebases via retrograde analysis, neural agents trained by self-play, and an **experimental lab (arena)** that lets any agent play against any other and decides, with statistical rigor, which one is stronger.

---

## 1. Technical decisions already made (do not reopen without discussion)

### 1.1 Languages

- **Core, search, tablebases, self-play, and arena: Rust (2021 edition, Cargo workspace).**
  Reasons: performance on par with C/C++ (critical: self-play generation and retrograde analysis are billions-of-operations problems), memory safety without a garbage collector, convenient and safe parallelism (`rayon`), sane dependency management (`cargo`), and direct linking with Python via `PyO3`. Compared to C++, the compiler acts as a safety net and the project stays easier to maintain long-term.
- **Neural network training: Python 3.11+ with PyTorch** (this is where the GPU ecosystem lives and where the project's author is most productive).
- **Boundary between the two:** the Rust core is exposed to Python via `PyO3` + `maturin` as the `toguz` package. Networks are trained in PyTorch, exported to **`safetensors`** (for the NNUE network, whose inference we implement by hand in Rust) and to **ONNX** (for the policy/value networks, run in Rust with `ort`, the ONNX Runtime bindings).

> **Note:** the core and the training do not need to share a language with rival engines: an external engine can be used as a sparring partner by launching it as a process that speaks a text protocol, with no coupling. The external anchor is the third-party AlphaZero engine, via the TKP bridge `python/alphazero-bridge/` (ADR 0013).

### 1.2 Architecture principles

1. **The rules core knows nothing about artificial intelligence.** `tk-core` only knows the board, moves, rules, and notation. Zero heavy dependencies.
2. **Rules are a parameter, not a constant.** There are at least two distinct official rulesets (Kazakh and Kyrgyz) and several reduced variants. All code works against a ruleset abstraction.
3. **Every agent is interchangeable.** An agent is anything that, given a position and a budget (time or nodes), returns a move. Classical search, neural network, random player, or external process: the arena does not distinguish.
4. **Nothing is accepted as good without measuring it.** No improvement enters the main branch without passing a statistical test against the previous version (see §7).
5. **Reproducibility.** Fixed seeds, versioned configurations under `experiments/`, and every arena game saved with its full metadata.

---

## 2. The game: rules specification

⚠️ **Important notice for Claude Code:** what follows is my best reconstruction from secondary sources. **There are genuinely ambiguous points, marked with `[VERIFICAR]`.** Do not invent a resolution: implement what is clear, leave ambiguous points behind a configuration option with a documented default, and **log all of them in `docs/rules-open-questions.md`** so I can resolve them with the federations.

### 2.1 Common rules (Kazakh base, _togyzqumalaq_)

- Board: **two rows of 9 pits** (Kaz. _otau_, "yurt"). Each player owns their row.
- Two central stores (**kazan**, "cauldron"), one per player. A player's kazan sits physically next to the opponent's row.
- Start: **9 stones (_kumalak_) in each pit**, 162 in total. Kazans empty.
- Move: the player empties one of their pits (not a _tuzdik_) and **sows the stones one by one counterclockwise**, leaving **the first stone in the pit just emptied**. Exception: if the pit held only **one** stone, that stone goes to the **next pit** (the origin pit is left empty).
- **Capture:** if the last stone sown lands in a pit **of the opponent's** and that pit ends up with an **even number** of stones, those stones move to the capturing player's kazan.
- **Tuzdik creation:** if the last stone lands in an opponent's pit that ends up with **exactly 3** stones, that pit may become a _tuzdik_ (Kaz. "sacred place"; Kyrg. _tuz_, "salt") of the player who sowed. Restrictions:
  - each player may create **at most one tuzdik in the whole game**;
  - **the opponent's ninth pit can never** be a tuzdik;
  - it **cannot be symmetric** to the opponent's tuzdik (if the opponent has a tuzdik in their pit _k_, you cannot create yours in pit _k_).
  - `[VERIFICAR]` Is the conversion **mandatory** or **optional** when the conditions are met? Sources are not clear about it. Implement it as a `tuzdik_mandatory: bool` option, defaulting to `true`, and generate both moves if it is set to `false` (this would double the branching factor at those positions).
- **Tuzdik effect:** every stone that lands in a tuzdik goes to its owner's kazan. **A tuzdik is never skipped** during sowing. A tuzdik cannot be used as an origin pit.
- **End by atsyrau:** if a player has no stones in any of their pits and therefore cannot move, the opponent sweeps every stone left on the board into their own kazan and the game ends.
- **Result:** whoever accumulates **≥82 of the 162** stones wins. **81–81 is a draw.**
- **Time:** up to 3 hours per player in championships; as little as 7 minutes in blitz. If a player's clock runs out, **the stones not yet captured are awarded to the opponent**.
- `[VERIFICAR]` Repetitions and cycles: is there a draw-by-repetition rule or a move limit? The game admits theoretical loops. Implement repetition detection via the Zobrist key and a configurable `max_plies` rule (default 500) that forces the end, awarding the stones on the board to their owner.

### 2.2 Kyrgyz rules (_toguz korgool_)

The English Wikipedia states that the main difference is: _"when capturing stones from a pit, one stone remains"_.

`[VERIFICAR]` **I suspect this sentence is mistranslated or misinterpreted**, and that it actually describes the sowing rule (the first stone returns to the emptied pit), which is common to both rulesets. **Do not implement this as a capture rule without documentary confirmation.**

Concrete action: create `Ruleset::Kyrgyz` as a copy of `Ruleset::Kazakh` with a `capture_leaves_one: bool` field (default `false`, i.e. identical to the Kazakh one) and document the open question. Once I obtain the official rulebook from the Toguz Korgool Federation of Kyrgyzstan, we will change the configuration, not the code.

Competition under the Kyrgyz ruleset is played as a Swiss system, with teams of 5 people (2 men, 2 women, 1 coach) over 7 rounds.

### 2.3 Reduced variants (mandatory, not optional)

Implement from the start, with the same parameterized code:

| Variant           | Pits per row | Stones per pit | Tuzdik | What we need it for                                                                                       |
| ----------------- | ------------ | --------------- | ------ | ----------------------------------------------------------------------------------------------------------- |
| **Togyzqumalaq**  | 9            | 9                | yes    | the real game                                                                                                |
| **Toguz korgool** | 9            | 9                | yes    | the real game                                                                                                |
| **Kozdatu**       | 7            | 7                | yes    | fast tests, large endgame tablebases                                                                         |
| **Bestemshi**     | 5            | 5                | **no** | _fully solvable_: serves as ground truth to validate search, tablebases, and neural agents                  |

**Bestemshi is our gold-standard test bed.** With 5 pits and 5 stones it should be fully solvable by complete retrograde analysis. Any agent that plays badly there, where we know the absolute truth, has a bug. Use it to debug before spending GPU time on the full game.

### 2.4 Notation

Standard chess-like notation for the game: **a pair of digits = origin pit + pit where the last stone lands**, each numbered 1–9 **within its own row**.

- `1. 76` = move 1, own pit 7 is emptied and the last stone lands in the opponent's pit 6.
- Suffix `x` = a tuzdik was created. E.g.: `36x`.
- Figures in parentheses = stones accumulated in the kazan after the move. E.g.: `65 (10)`.

**Arithmetic check that confirms this interpretation** (use it as a test): from the starting position, moving pit _i_ with 9 stones leaves the first one in _i_ and the remaining 8 in _i+1 … i+8_, so the last one lands in _i+8_. For _i = 2…9_ that is an opponent pit going from 9 to 10 stones (even) → **capture of 10**. For _i = 1_ the last stone lands in the player's own pit 9 → **no capture**. That is why move `19` is bad and the other eight capture exactly 10.

Also define:

- **TKN (Toguz Kumalak Notation):** a PGN-like format for complete games, with headers (`[Event]`, `[White]`, `[Black]`, `[Ruleset]`, `[TimeControl]`, `[Result]`) and moves written in the notation above. We need to import and export it.
- **TK-FEN:** compact position string, for example
  `9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1`
  = White's pits / Black's pits, White's kazan, Black's kazan, White's tuzdik index (or `-`), Black's tuzdik index, side to move, move number. Document the format in `docs/notation.md`.

---

## 3. Repository structure

The repository's actual structure, by crate and directory, is in
[`docs/architecture.md`](docs/architecture.md); it is not duplicated here to avoid
having two sources of truth.

---

## 4. Key contracts (define them early, change them rarely)

### 4.1 Core (`tk-core`)

```rust
/// Configuración de reglamento. Todo el motor es genérico sobre esto.
pub struct Ruleset {
    pub pits_per_side: u8,          // 9, 7, 5
    pub initial_stones: u8,         // 9, 7, 5
    pub tuzdik_enabled: bool,
    pub tuzdik_mandatory: bool,     // [VERIFICAR]
    pub tuzdik_target_count: u8,    // 3
    pub forbid_last_pit_tuzdik: bool,
    pub forbid_symmetric_tuzdik: bool,
    pub capture_leaves_one: bool,   // [VERIFICAR] diferencia kirguisa
    pub max_plies: u16,
}

pub struct Position { /* hoyos, kazanes, tuzdiks, turno, clave Zobrist, contador de jugadas */ }

pub struct Move(u8);   // índice del hoyo de origen, compacto

pub trait PositionOps {
    fn legal_moves(&self, rs: &Ruleset, out: &mut MoveList);
    fn make_move(&mut self, rs: &Ruleset, m: Move) -> Undo;
    fn unmake_move(&mut self, u: Undo);
    fn is_terminal(&self, rs: &Ruleset) -> Option<Outcome>;
    fn zobrist(&self) -> u64;
}
```

Non-negotiable core requirements:

- **`make_move` / `unmake_move` with no memory allocation** on the hot path. Search will make hundreds of millions of calls.
- **Invariant checked in debug mode after every move:** the sum of stones in pits + kazans = `initial_stones * 2 * pits_per_side` (162 in the full game). Any violation is a fatal error.
- Compact representation (ideally `Position` ≤ 48 bytes) so it fits well in cache.
- Zobrist hash correctly updated incrementally, with a test that compares it against a full recomputation.

### 4.2 Agent

```rust
pub struct Budget { pub time: Option<Duration>, pub nodes: Option<u64>, pub depth: Option<u8> }

pub struct AgentReport {
    pub best_move: Move,
    pub score: Score,          // margen esperado de piedras, no "centipeones"
    pub pv: Vec<Move>,
    pub nodes: u64,
    pub depth: u8,
}

pub trait Agent: Send {
    fn name(&self) -> &str;
    fn new_game(&mut self, rs: &Ruleset);
    fn choose(&mut self, pos: &Position, budget: Budget) -> AgentReport;
}
```

**On scoring:** in this game the objective is a **stone margin**, not an abstract advantage. Use as the natural unit the **expected stone margin at the end** (useful range: −162 to +162). It is interpretable, connects directly with endgame tablebases, and gives neural networks a clean regression target.

### 4.3 TKP Protocol (Toguz Korgool Protocol)

Inspired by UCI (_Universal Chess Interface_, the standard text protocol of chess engines), but adapted. Document it in `docs/tkp-protocol.md`.

```
→ tkp
← id name tk-engine 0.3.0-abnnue
← id author <...>
← option name Ruleset type combo default kazakh var kazakh var kyrgyz var kozdatu var bestemshi
← option name Hash type spin default 256 min 1 max 65536
← option name TablebasePath type string default
← tkpok
→ newgame
→ position startpos moves 76 43 ...
→ position tkfen <TK-FEN> moves ...
→ go movetime 1000            (o: go nodes 100000 / go depth 20 / go wtime .. btime ..)
← info depth 18 nodes 4210332 score 14 pv 76 43 21
← bestmove 76
→ quit
```

Advantage of having a protocol: the arena can pit **any binary** against any other, including external engines. The external rival is the third-party AlphaZero engine, via the TKP bridge `python/alphazero-bridge/` (ADR 0013).

---

## 5. Phase plan with acceptance criteria

> Golden rule: **do not move to the next phase until its criteria are met**. Every phase ends with green tests, a recorded _benchmark_, and an entry in `docs/adr/`.

### Phase 0 — Scaffolding and rules (the most important phase)

Implement `tk-core` in full: position, move generation, sowing, captures, tuzdik, atsyrau, end of game, Zobrist, TKN, and TK-FEN, and the four rulesets.

**Acceptance criteria (all mandatory):**

1. **_Perft_ count** (exhaustive enumeration of the game tree up to depth _n_, the standard correctness measure for a move generator). From the starting position of **togyzqumalaq**, the number of leaves must be **exactly**:

   | Half-moves |          Leaves |
   | ---------: | ---------------: |
   |          1 |               9 |
   |          2 |              73 |
   |          3 |             613 |
   |          4 |           5,199 |
   |          5 |          43,184 |
   |          6 |         360,035 |
   |          7 |       3,003,052 |
   |          8 |      25,166,174 |
   |          9 |     210,521,787 |
   |         10 |   1,766,804,407 |
   |         11 |  14,811,651,049 |

   _(Source: Yernar Shambayev. These are third-party figures; if they do not match, the bug might be in our generator **or** in a rules nuance different from his. Investigate before "adjusting" the code to make it fit, and document the conclusion.)_
   Levels 1–8 must run in the CI tests; 9–11 in a test marked `#[ignore]` for manual execution.

2. **Short games:** exactly **1,391 games** end in 11 half-moves, and exactly **4** of them end with a score of **88:10**.

3. **Opening:** from the starting position there are 9 legal moves; **eight capture exactly 10 stones** and move `19` **captures none**.

4. **Conservation invariant:** no random sequence of 10,000 games can violate the total stone sum.

5. **Round trip:** `make_move` followed by `unmake_move` restores the position bit for bit (including the Zobrist key), verified by _fuzzing_ over 10⁶ random positions.

6. **Serialization:** TK-FEN and TKN survive a write→read→write cycle unchanged.

7. **Performance:** `benches/` records moves per second. Rough target: **> 20 million `make/unmake` per second per core**. If we don't reach it, optimize before moving on.

### Phase 1 — Arena and baseline agents

No arena, no experiment. Implement it before any ready-made agent.

- Trivial agents: `random` (seeded), `greedy-capture` (maximizes immediate capture), `greedy-eval` (static evaluation at depth 1).
- Referee: manages the clock, detects illegal moves and engine crashes, applies the loss-on-time rule, saves every game in TKN.
- Tournaments: **round-robin** (everyone against everyone) and **gauntlet** (one against a panel).
- **Fair pairing:** each opening is played **twice, with colors swapped**. White has an obvious advantage in this game (it captures 10 on the first move), so without this the measurements are worthless.
- **Statistics:** Elo with a confidence interval, **pentanomial** statistics (game pairs are scored, not individual games: this greatly reduces variance), and **SPRT** (_Sequential Probability Ratio Test_: it lets a pairing stop as soon as there is enough evidence of improvement or of no improvement, instead of fixing the number of games beforehand). Default parameters: `elo0 = 0`, `elo1 = 5`, `alpha = beta = 0.05`.
- Configurable concurrency, deterministic seeds, results saved to `experiments/results/*.json`.

**Acceptance criterion:** `greedy-capture` beats `random` by a statistically significant Elo margin and the report proves it with its confidence interval. The arena runs 10,000 fast games with no memory leaks or hangs.

### Phase 2 — Classical search engine

`tk-search` + `tk-eval`. This is the strength floor everything else is built on.

Components:

- Iterative deepening with aspiration windows.
- **PVS** (_Principal Variation Search_, an alpha-beta variant that assumes the first ordered move is the best and verifies the rest with a null window) and, as an alternative to measure, **MTD(f)** (an algorithm that applies repeated zero-window searches converging to the real value; it was the one used to solve Kalah).
- **Transposition table** (a cache indexed by the Zobrist key that stores already-evaluated positions), with depth-and-age replacement.
- Move ordering: transposition-table move, large captures, tuzdik creation, _killer_ and history heuristics.
- Domain-specific stabilization search: there are no "hanging captures" like in chess, but there are **capture chains and tuzdik threats**. Design a specific extension for it and measure it.

🔴 **Critical domain knowledge, coming from the author of the world-champion engine:**

- **The null-move heuristic does NOT work in this game.** It consists of passing the turn to detect clearly-won positions; here **giving up the turn can be advantageous**, especially in the endgame, so the pruning is unsound. Do not implement it "because it works well in chess".
- **The value of the tuzdik is the hard problem in evaluation.** It has no fixed numeric equivalent: its value "floats" depending on the pit and the phase of the game. Hierarchy observed by the masters: **pits 5, 6, and 7 are the strongest tuzdiks; then 3 and 4; then 2 and 8; pit 1 is the weakest.** (Note: the Toguz Arena platform claims pit 3 is optimal because of "traffic". A real discrepancy → we will settle it by measuring, not by opinion.)
- **The endgame is decisive** and has a _zugzwang_ nature: whoever runs out of useful moves loses stones. The number of available moves (tempo) is a first-order evaluation feature.
- **Openings:** the best first move is **`1.76`**; `1.43`, `1.87`, `1.21` are also strong. **`1.19` loses almost immediately.**

Initial evaluation features (document them in `docs/evaluation-features.md`, with weights adjustable from a file):

kazan difference; own stones in play; existence and position of each tuzdik; **parity of each opponent pit** (an odd opponent pit is a capture target); number of legal moves (mobility/tempo); proximity to the opponent's atsyrau; stones "in transit" near the end of the row; large opponent pits (threat of being emptied onto our side).

**Acceptance criteria:**

- The engine **solves Bestemshi** (the 5×5 variant) and matches the Phase 3 retrograde-analysis result once it is available.
- Beats `greedy-eval` by > 400 Elo.
- **Depth scalability:** each additional depth yields a measurable Elo gain (depth _n_ vs. depth _n−1_ test), the classic sign of a sound search.
- > 2 million nodes per second per core in the full game.
- Beats an external anchor at equal time (the third-party AlphaZero engine, via `python/alphazero-bridge/`, ADR 0013). _(If it doesn't, that is the work pending before touching neural networks.)_

### Phase 3 — Endgame tablebases via retrograde analysis

**Our competitive edge. No one has done this publicly.**

_Retrograde analysis_ consists of enumerating every position of an endgame, assigning the result to the terminal ones, and propagating it backward until the exact value of every position under perfect play is known.

Design, following the Awari pattern:

- **Index the bases by number of stones in play.** In this game stones only ever leave the board (into kazans and tuzdiks), never come back: the number of stones in play is **monotonically decreasing**, which decomposes the problem into independent layers solved from fewer to more stones.
- **Separate the score from the position.** Lesson from Awari: positional value depends on the **remaining** stones, not the ones already captured. Final result = captured stones + position value. This shrinks the space enormously.
- Domain-specific complications: the **tuzdik** state is part of the index (which ones exist and where), and **cycles** must be detected (in Awari, loops of 11 and 13 stones had to be handled).
- Store the **exact margin value**, not just win/loss/draw: it is more useful to guide search and to label training data.

Order of work:

1. **Fully solve Bestemshi.** Ground truth, and validation of the whole pipeline.
2. **Kozdatu** with a stone limit.
3. Full game, layer by layer, with as many stones as the hardware allows. Before coding, **compute and document the memory and disk estimate per layer**; if a layer does not fit, stop and report it.

**Acceptance criteria:** Bestemshi solved and cross-checked against an independent exhaustive search; probe integrated into search with an Elo gain shown by SPRT; file format documented with a checksum.

### Phase 4 — NNUE

_NNUE_ (_Efficiently Updatable Neural Network_) replaces manual evaluation with a small network evaluated on the CPU inside alpha-beta search. It is the path with the best effort-to-gain ratio.

- **Data:** positions labeled with the Phase 2 engine's evaluation at a fixed depth, plus the actual game result, plus exact endgame-tablebase values where they exist. A mix of all three targets.
- **Input:** stone count per pit (mixed encoding: normalized value + bucketed _one-hot_, because parity matters and a network does not learn it well from a scalar), tuzdik mask, kazans, side to move, and an explicit **parity** plane for each pit. Parity is the essence of the game: hand it over pre-chewed.
- **Architecture:** a small multilayer perceptron (on the order of 512→32→32→1). The board is tiny compared to chess; nothing large is needed.
- **Incremental update:** in chess, NNUE relies on a move changing few entries. Here **a single sowing can modify up to 18 pits**, so incremental updates gain little. `[DECISIÓN A MEDIR]`: compare a full SIMD recompute against a partial incremental update, and keep whichever gives more nodes per second.
- Training in PyTorch on GPU, export to `safetensors`, inference implemented by hand in Rust with integer quantization.

**Criterion:** `ab-nnue` beats `ab-classic` by SPRT with `elo1 = 20`.

### Phase 5 — Neural agents via self-play

- Baseline: **pure MCTS/UCT** (_Monte Carlo Tree Search_ with the UCT formula, no network) as a reference point.
- Main line: **Gumbel AlphaZero**. AlphaZero combines a policy-and-value network with tree search guided by PUCT; the Gumbel variant is designed to work well with **few simulations per move**, which is exactly our case since the branching factor is ≤9. 16–32 simulations should be enough, which multiplies self-play throughput on a laptop.
- **Network:** inputs as in NNUE (plus history planes if measurement shows they help); three heads: **policy** (≤9 logits), **value** (result), and **margin** (auxiliary: predicts the final score; it is a dense signal, much more informative than the plain result — make the most of it).
- **Self-play in Rust** (`tk-selfplay`), parallel, with batched inference against the GPU; data comes out in a compact columnar format that Python consumes.

🔴 **Warning documented in the literature:** in Oware, another mancala game, AlphaZero scaling studies (Neumann and Gros) found **inverse scaling**: larger networks **overfit to endgame positions**. Mitigations: use exact tablebase values as labels in the endgame instead of the game result; watch the loss separately by game phase; do not grow the network without checking the curve.

**Criterion:** the neural agent beats the best classical agent at equal wall-clock time (including inference cost), not at equal node count.

### Phase 6 — Competitive consolidation

- **Opening book** built with the strongest engine and cross-checked against master games.
- Tuning under official time controls.
- **Human data acquisition:** analyze what the terms of use of PlayOK, igGameCenter, and playstrategy.org allow. `[ASK ME before writing any scraper.]` If there is a legitimate API or export, use it; if not, we don't do it.
- Minimal user interface so I can train against the engine and analyze my own games.

---

## 6. Machine environment (laptop with GPU)

- Training runs on GPU (PyTorch, mixed precision). The networks are small; the bottleneck will be **generating self-play**, not training.
- That is why self-play runs in Rust with many threads and batched inference. **Measure the time split between simulation and inference before optimizing anything.**
- Retrograde analysis (Phase 3) is memory- and disk-intensive, not GPU-intensive. Design it to spill to disk by layers and document the requirements before launching it.
- Any heavy configuration (batch size, threads, transposition-table memory) goes in `experiments/configs/` files, never hardcoded.

---

## 7. Experimental methodology (this is what makes it a serious experiment)

1. **No improvement enters without passing SPRT** against the current reference version. If it fails, it is reverted, and the negative result is logged in `experiments/ELO.md` all the same. Negatives are information too.
2. **Fixed-node matches** for reproducibility, **and** fixed-time matches to check that the improvement survives its real cost.
3. **Balanced openings and swapped colors**, always.
4. **Live Elo ladder** in `experiments/ELO.md`: every agent with its version tag, its configuration, and its relative Elo with a confidence interval.
5. **External strength anchors**, so we are not measuring ourselves only against ourselves:
   - The third-party AlphaZero engine, via the TKP bridge `python/alphazero-bridge/` (automatable via the protocol, the main anchor, ADR 0013).
   - Shambayev's Android engine and the Toguz Arena web engine: **manual testing only**, not automatable. Document every session in `experiments/results/manual/`.
   - Human players online, in the medium term.
6. **Every experiment is a versioned YAML file.** It must be possible to reproduce any historical result with a single command.

---

## 8. Working rules for Claude Code

- **Phase by phase.** Do not start on search before the core passes every _perft_. The temptation to skip to the fun part is failure mode number one for this kind of project.
- **Tests first in the core.** The verification numbers in §5 Phase 0 are the executable specification.
- **One ADR per relevant decision** in `docs/adr/NNNN-title.md`: context, options, decision, consequences. Short, half a page.
- **`criterion` benchmarks** on every hot path, and a before/after comparison for every optimization. **Optimizing without measuring is forbidden.**
- **No `unsafe`** except at one specific hot spot, justified by a _benchmark_ that shows the gain and a comment explaining the invariant that guarantees its correctness.
- **Continuous integration:** `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `pytest`. _Perft_ up to depth 8 runs in CI; the deep ones are marked ignored.
- **Conventional commits** (`feat:`, `fix:`, `perf:`, `test:`, `docs:`), one per logical unit of work.
- **Ask before:** changing a public `tk-core` contract, adding a heavy dependency, writing anything that reaches third-party services, or "fixing" a rules test that does not match.
- **If a rules source seems contradictory to you, do not resolve it yourself.** Log it in `docs/rules-open-questions.md` and move on with what is clear.

---

## 9. References worth keeping handy

| Topic                                       | Source                                                                                                                 |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| Rules and variants                          | `mancala.fandom.com/wiki/Toguz_Kumalak` · `en.wikipedia.org/wiki/Togyzkumalak` · `en.wikipedia.org/wiki/Toguz_korgool` |
| Kyrgyz rulebook                             | `worldnomadgames.org` · `toguzkorgool.com`                                                                             |
| Champion engine's architecture              | Shambayev's article at `sports.ru/health/blogs/3229359.html` · `yernarsha.github.io` · `steveking.ru`                  |
| Awari solved (retrograde analysis)          | Romein & Bal, _Solving the Game of Awari using Parallel Retrograde Analysis_, IEEE Computer 36(10), 2003               |
| Kalah solved (MTD(f) + endgame databases)   | Irving, Donkers & Uiterwijk, _Solving Kalah_, ICGA Journal 23(3), 2000                                                 |
| AlphaZero scaling in mancala                | Neumann & Gros, arXiv:2210.00849 and arXiv:2412.11979                                                                  |
| External strength anchor                    | `third_party/alpha_zero_toguz_Qumalaq` (Eraly-ml, MIT), via the TKP bridge `python/alphazero-bridge/`                  |
| Prior reinforcement-learning environment    | `github.com/zhasulan/gym-togyzkumalak`                                                                                 |

---

## 10. What "success" is

1. **Short term (phases 0–2):** an open-source engine that beats an external anchor at equal time (the third-party AlphaZero engine, via `python/alphazero-bridge/`, ADR 0013). That alone makes us the strongest open engine that exists for this game.
2. **Medium term (phases 3–5):** published endgame tablebases (an original, publishable contribution) and a neural agent that clearly beats the classical engine.
3. **Long term (phase 6):** a training tool that makes me a strong player, and an engine that holds its own against the best Kazakh programs.

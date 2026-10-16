Keep this file and the repository docs current as the project moves. This file is the quick map only: detail lives in the documents it links to, never here.

# What this is

AI engine for Toguz Korgool / Togyzkumalak (mancala, 2x9 pits + 2 kazans, 162 stones). Vision and status: `README.md`; founding brief (historical, superseded piece by piece): `docs/history/project-brief.md`. Design decisions: `docs/adr/` (start at `docs/adr/index.md`). Per-crate architecture, kept current: `docs/architecture.md`. Rules doubts: `docs/rules-open-questions.md`. Closed phases: `docs/history/fase-N.md`; finished roadmap items: `docs/history/roadmap-closed.md`. Plans: `docs/plans/` (`paper.md` live, the rest closed plans with a status line, ADR 0022 addendum 2026-10-10). External state of the art: `docs/external-contenders.md` (rivals, program championship, competitions; §9 is the latest, 2026-10-13); who to contact and the outreach drafts: `docs/external-contacts.md` (third parties' addresses: private repo only). Paper plan (Gonza, 2026-10-09; data to keep and to collect; the draft and its reviews are in `docs/paper/`, start at `docs/paper/README.md`): `docs/plans/paper.md`; every self-play dataset is kept via `experiments/archive-datasets.sh` (hard links in `data/archive/`). Dated status reviews, each the argument behind a roadmap re-order: `docs/reviews/`.

**Live work is `docs/roadmap.md`**: pending items only, in the order of its §10, each item tagged P0-P3. Each concrete measurement lives dated in `experiments/log/YYYY-MM-DD-*.md`; `experiments/ELO.md` is only the one-screen ladder and the index to those files. Champion agent: `az` with `data/nets/kazakh/fb311c-gen20.safetensors` (407 wide) and real-game tablebases (`kazakh`, `s = 0..7`); its figures live in `experiments/ELO.md` and the logs it indexes, not here. **The v1 was reached on 2026-10-10** (roadmap header): that champion with its own opening book `data/books/kazakh-fb311c-gen20.tkb` (built by `tk-tools book build`, ADR 0018 addenda 2026-10-09/10, `.tkb` format version 2, deterministic play; the old `az-gen7` book was harmful for the champion, roadmap 1.12), the lazy-edge tree and a hardware-adaptive `tk-engine` (roadmap 4.8). A bare `tk-engine` plays this v1 when the repo's `data/` is found (ADR 0013 addendum 2026-10-10: working directory first, then the root above the executable; the classical searcher otherwise); the arena (`tkp:` agents) and `tk-play serve` pin the three file options empty, so measurements stay explicit. What is pending is roadmap §10 (state 2026-10-16): external opponents first (9Qumalaqv2 done, 49-0-1; 9qum.com needs its owners' permission; games Gonza plays himself against other programs), then the paper (`docs/plans/paper.md`; review 4 = minor revision, three machine tasks left), the network by time budget is done (adaptive agent +34.9 [-1.6, +72.1] at `clock=120000+1000`).

**Goal (Gonza, 2026-09-20): the strongest engine for this game at *every* time control** — short, medium, long and unlimited, not only at `movetime=100`, where almost all of the ladder was measured. The engine and the clock manager are separate things; the engine must be measurable without time management being part of the answer.

# How work flows

The session model is the **coordinator**: it picks the item, designs, writes closed specs, reviews and commits. Subagents in `.claude/agents/` execute. One unit of work, start to finish:

1. **Pick** the first item of `docs/roadmap.md` §10 that is still pending; each entry says in its own text whether it is done or needs Gonza's call. Read the entry whole before starting; several were re-costed.
2. **Read** `docs/adr/index.md`, `docs/architecture.md` and the ADRs the item cites. Ask only to resolve a genuine rules doubt (`docs/rules-open-questions.md`); everything else, including public contracts of `tk-core`, dependencies, on-disk formats (`.tkb`/`.tkds`/`.tksp`/`.tbz`) and TKP, the coordinator decides and records in an ADR addendum (Gonza, 2026-10-09: "don't ask things, you take the good decision").
3. **Build** in a worktree on its own branch. Closed multi-file specs go to `implementer` / `test-writer` (in parallel when they share no files); a reviewer's prescribed fix also goes to `implementer`, not to the coordinator's hands. Small edits (one file, a few lines) the coordinator does itself. Long `cargo` output goes through `verifier`. Unclear failures (perft, invariant, search diverging from reference minimax) go to `bug-hunter`.
4. **Verify**: `verifier` reports fmt, clippy and tests green; `reviewer` returns "ready to commit". Nothing from sonnet/haiku reaches a commit without the coordinator or `reviewer`.
5. **Measure** every claim about strength or search quality through `experiment-runner` under ADR 0019 (below). A speed claim goes to `perf-optimizer`'s bench first, and to `experiment-runner` only for the Elo the extra search buys at equal time. Training rounds go through `training-runner`; rules doubts and any external evidence (rival engines, platforms, techniques) through `researcher`; the closing text through `docs-writer`. A subagent prompt carries the task only (goal, files, ADRs, success criterion, what not to touch), never its role or the path to its definition.
6. **Close**: `/close-roadmap-item` (roadmap entry, ADR addendum, `docs/architecture.md`, this file's gotchas, `experiments/ELO.md`). Delete what the change superseded in the same commit (ADR 0021 D7).
7. **Commit** in Spanish conventional style, push the branch, open a PR. **The coordinator merges it itself** once the reviewer said ready, **without asking Gonza**: `gh pr merge <N> --auto --merge` lands it when the required checks (`rust` on Windows, `python`) pass, with no CI polling (2026-09-26/27: the coordinator is the project lead and works autonomously for days). Never push commits directly to `main`; merge through the PR, bringing `main` into the branch first and re-running the tests after any conflict. Remove the worktree and the branch (local and remote) after the merge. `gh pr merge` fires `.claude/hooks/premerge-ci.sh`, which builds and tests the PR with `main` merged in; a PR touching only `*.md` skips it, any other merge loads the machine, so not while a `movetime=`/`clock=` run or a bench is going.

# Mandates from Gonza (standing)

- **Decide, don't ask** (2026-09-24/26): pick by the repo's goals and record the decision where it belongs (PR body, ADR addendum, roadmap entry). Ask only for what §2 above lists (rules doubts).
- **Pilot before any multi-hour run**: ~10 minutes of the real command to check it works (caps applied, no forfeits, RAM) and to estimate the full cost per cell; only then launch the whole thing.
- **Launch long runs as independent processes** (PowerShell `Start-Process`, hidden window, `bash -lc "…"` with the log in a file; processes started from the app's shell die when the desktop app closes; template: the driver scripts in `experiments/batch/runs/ext-9q/`), not as a subagent's foreground wait: agents die with rate limits and sessions. Before launching, check with `tasklist` that the same run is not already going; when a wait loop is no longer needed, kill it. Orphaned watchers accumulate.
- **Use the machine fully, honestly**: work that is deterministic (fixed nodes, fixed simulations, fixed seeds, GPU training) may share the machine; anything under a clock, and benches, get it alone. Say which was which in every record.
- **Every number with its evidence**: say when a figure is chained, loaded, screening or decision; never round a failure into a success.

# Measuring (ADR 0019 and its 2026-09-20 addenda — read them before measuring anything)

Cheap screening with SPRT at `--tc nodes=…`, decision at fixed N without `--sprt`, and only the decision enters `experiments/ELO.md`. Seeds `1048576*K`. Openings: the balanced suite `--openings data/openings/kazakh-balanced-600.txt` (roadmap 1.10; Elo on it and on random `--opening-plies` openings are different scales). A cut match resumes by re-running the identical command (per-pair journal). On top, rules that each cost a day to learn:

- **Search quality is measured at fixed nodes**, speed with the bench, playing strength under a clock. The historical `movetime=100` ladder mixes the three.
- **A speedup is cashed as Elo or as wall-clock, never both.** Under `movetime=`/`clock=` it gives strength and returns no clock; under `nodes=` or in self-play it returns clock and gives no strength. "Pairs per minute" does not measure engine speed under `movetime=`.
- **Aggregate nodes/s over games measures nothing here**: ~1.2 % of half-moves sit in a terminal regime where a simulation skips the network and costs ~70 ns instead of ~12 µs.
- **"Machine idle" is checked by load**, not by a list of process names. Eight orphaned `yes.exe` contaminated 18 hours of measurement without any check seeing them. `Get-Counter` fails on this Spanish Windows; read `(Get-CimInstance Win32_Processor).LoadPercentage` three times, and accept < 15 % because each `powershell` start itself spikes the reading.
- **Fixed-node results are immune to load; wall-clock figures are not.** Compile, train and self-play alongside a `--tc nodes=` match freely; never alongside `movetime=`/`clock=` or a bench.
- **A curve that will outlive an engine speedup is measured in nodes**, and converted to milliseconds with the bench of each version (roadmap 1.1).
- **RAM bounds concurrency at long searches**: a Gumbel search holds ~180 bytes per simulation (12-byte edges, a 72-byte node only when visited, roadmap 4.8), capped by `az` `tree_mb=` (default 1024 MiB) per tree. `az` keeps its tree between moves (roadmap 4.1, always on), so an arena game between two `az` agents holds two trees at once and `--threads T` up to 2T.
- **Negative SPRT bounds need `=`**: `--elo0=-20`, not `--elo0 -20` (clap reads `-20` as a flag).

# Gotchas not obvious from the code

- Killing processes by a CommandLine pattern from the app's shell also matches the shell's own command line (it contains the pattern) and kills it: put the kill in a `.ps1` file and run it with `powershell -File`.
- The arena journal's header is a fingerprint of the run (pair count, hash of the selected openings, binary hash, nets); resuming with any change is refused.
- `Agent::choose` takes the calling game's key history (`history: &[u64]`, `Game::history()`) as its second argument since ADR 0023: a threefold repetition of the same Zobrist key is an automatic draw (`Termination::Repetition`), checked by `Game::outcome`, not by `Position::is_terminal` (which knows no history, ADR 0003). `Ruleset::repetition_draw` (`true` by default) gates both the rule and the search-side heuristic; `tk-engine`'s TKP option `RepetitionDraw` exposes it, and `python/playstrategy-bot` sets it to `false` (PlayStrategy does not apply the rule, ADR 0020).
- `train_az.py`'s loss is fixed since 2026-10-06: margin head (3.14: scale 12, Huber, `w_margin` 0.2, selection on policy+value) and the illegal-pit policy mask always on (3.18). A net trained before that date used an older loss.
- `az`, `ab-nnue`, `uct` and the tablebase probe are **not the default agent** of any binary except `tk-engine`: a bare engine with the repo's `data/` found is az + book + tablebases (ADR 0013 addendum 2026-10-10); everywhere else (arena specs, `tk-agents`) they are explicit opt-in via `net=`/`nnue=`/`tb=`.
- An `az` network is 237 wide (NNUE `encode`, every net up to `v35c-gen115`) or 407 wide (`encode_az`, roadmap 3.8, from `fb38-new407` on, champion included). `tk-net` infers the encoder from the first layer's width, so the older 237 panel nets still play (deferred deletion, ADR 0016 addendum 2026-10-06); `tk-selfplay` always records 407, and `python/az` rejects 237 windows and a 237 `--init`.
- `AzAgent::score` reflects the game **result**, not the stone margin: it is not centipawns.
- Under a clock (`budget.time`) `az`'s tablebase probes load a cold layer file in the background (`LoadMode::NonBlocking`, roadmap 4.9, ADR 0014 addendum 2026-10-14): for the move that first requests it the layer is unknown and its leaves use the network. At fixed nodes/depth loads block and results are unchanged. `ab` `tb=` always blocks.
- MCTS terminals (tree, plain `uct` rollouts, `UniformRollout`) are valued by the game result for the mover, +1/-1/0 (`terminal_value` in `mcts/node.rs`, roadmap 1.14, 2026-10-07), the same scale as network and tablebase leaves; the stone margin only lives in `Outcome::margin()`, self-play margin targets and the stored `Node::terminal`. Self-play data from before that date is not comparable.
- The MCTS tree **proves** wins (MCTS-Solver, ADR 0016 addendum 2026-09-24): when a root move is a proven win, `best_move` is the fastest one whatever visits or Gumbel halving say, and `best_value` is 1.0. The stone margin never ranks wins.
- Kozdatu and kyrgyz have no generated tablebases. Training and measurement target `kazakh` only (ADR 0021 D6).
- x86_64 builds use `-C target-cpu=x86-64-v3` from `.cargo/config.toml` (roadmap 1.2, NNUE 1.55×). A `RUSTFLAGS` environment variable **replaces** config `rustflags` entirely: setting it silently drops AVX2.
- A Gumbel search sends **~3.5 leaves per `evaluate_batch`**, not 16 (`m ≤ 9` in kazakh, then halving): benchmark the network at batch 1-5, where the search lives (roadmap 2.1).
- `cargo rustc --emit asm` with thin LTO shows the pre-link, unvectorised module; inspect the final binary with objdump, or emit with `CARGO_PROFILE_RELEASE_LTO=off`.
- `search_gumbel` rounds **double until one would not fit the clock, then size to what fits** (ADR 0016, addendum 2026-09-20).
- `az` searches `t - min(10 ms + 1 % of t, t/2)` of a time budget `t` (`time_after_reserve` in `tk-agents/src/az.rs`, ADR 0016 addenda 2026-10-15); `nodes=`/`depth=` budgets and the agent's own `movetime=` cap get no reserve. The tree's `Chunked` segments must stay above ~1 MiB: below the Windows heap's direct-allocation threshold they share the process heap lock, and an arena running 8 games stalled all of them together for up to 4.7 s (34/40 games lost on time at `movetime=10000`).
- `az` `long_net=` (TKP `LongNetFile`, ADR 0016 addendum 2026-10-16) switches network by the caller's time budget (>= `long_ms`, default 1000): a bare `tk-engine` plays `fb36-res3` on moves of 1 s or more. Nodes/depth budgets always use `net=`; the held tree is dropped when the network changes.
- A `Budget` with none of time/nodes/depth is an error (`Budget::check`), not "unlimited": there is no `--tc unlimited`, a bare TKP `go` is rejected, and `go infinite` is a real one-year time budget. `uct`/`mcts` and `az`/`gumbel-az` ignore depth, so a depth-only budget is rejected for them (`honours_depth = false`).
- `experiments/` holds records (measurements, campaigns, reviews); whatever a binary reads or writes (networks, datasets, tablebases, books, games) lives under `data/`.
- The only rules difference between `tk-core` and PlayStrategy's `togyzkumalak` is the 500 half-move cap (`max_plies`); their Bot API sends players as `p1`/`p2` although their own spec's example says `white`/`black` (ADR 0020).
- **Arena `--threads T` (concurrent pairs) reproduces `--threads 1` exactly** and `tournament.rs` tests it; any difference is a bug. The shared evaluation queue that would relax this is parked (`docs/roadmap.md` §9, ADR 0010 addendum 2026-09-20); do not assume it exists.
- `tk-engine` defaults to automatic resources (roadmap 4.8: `Threads 0` = `min(cores, 8)`, `TreeMB 0` = half the available RAM, the rest left to tablebase probes, OS and network); the arena pins `Threads 1`/`TreeMB 1024` on `tkp:` agents and `az:` specs keep `threads=1`, `tree_mb=1024`, so measurement stays explicit.
- `az:…,threads=N` / TKP `Threads=N` (roadmap 4.3, threads inside one game) reproduce 1 thread exactly at fixed nodes; under `movetime=`/`clock=` keep arena `--threads` × per-game threads ≤ cores (the arena only warns). With `tb=` each thread has its own probe (T× layer memory). Measured (roadmap 4.3, 2026-10-08): `threads=8` over `threads=1` is +120.1 at `movetime=100` and +65.0 at `movetime=1000`.
- The tree cap (`az` `tree_mb=`, default 1024 MiB) binds at ≈ 5.7 M simulations since roadmap 4.8 (≈ 15 s per move with 8 threads, before: ≈ 4.5 s); past it `nodes` still counts simulations that do no network call and add little, so give long searches more `tree_mb`.

# Crates

Full detail: `docs/architecture.md`. Usage of every binary: `docs/cli.md`.

- `tk-core`: rules, position, moves, Zobrist, perft, notation. Zero AI. Every crate in `crates/` has `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]`.
- `tk-eval`: classical linear-feature evaluation (weights from YAML).
- `tk-search`: alpha-beta (PVS/MTD(f)) and MCTS/PUCT/Gumbel (`mcts`), optional tablebase probe.
- `tk-agents`: agent factory by name (`random`, `greedy-*`, `ab`/`ab-classic`/`ab-nnue`, `uct`, `az`).
- `tk-arena`: referee, tournaments, statistics. `tk-protocol`: TKP protocol.
- `tk-tablebase`: retrograde tablebases, with tuzdik. `tk-nnue`: NNUE input encoding and quantisation, and the `az` network's own input (`az_encoding`, 407 wide). `tk-net`: in-process Rust inference for the AlphaZero network. `tk-book`: opening book, binary format indexed by Zobrist.
- `tk-clock`: time control (`TimeControl`, `ClockManager`, `clock_budget*`), depends only on `tk-core`; used by `tk-arena`/`tk-protocol`/`tk-play`.
- `tk-formats`: on-disk dataset formats Rust writes (NNUE and self-play), read from Python via `python/tkformats`.
- `bins/`: `tk-tools`, `tk-arena-cli`, `tk-engine`, `tk-tbgen`, `tk-selfplay`.
- `apps/tk-play`: not a thin binary, an application (play, analysis, board served in the browser).
- `python/`: `alphazero-bridge`, `nnue`, `az`, `tkformats`, `tuning`, `plots`, `playstrategy-bot` (ADR 0020; BOT account `Priapo`, plays `tk-engine` over TKP), `playok-bot` (PlayOK in a real browser via Playwright, `tk-engine` over TKP), `qum-match` (match of `tk-engine` against 9qum.com's AI through its HTTP API, resumable journal, and `tkp-9qumalaqv2` (TKP adapter for the external 9Qumalaqv2 engine). All with `uv`; each has its own `USAGE.md`.
- Trained models are versioned in `data/nets/kazakh/`; the champion is `fb311c-gen20.safetensors` (407 wide). The champion's book is versioned in `data/books/`. Datasets and tablebases stay out of git.

# Commands

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --message-format=short -- -D warnings
cargo test --workspace --quiet
cargo test --workspace -- --ignored                        # slow: perft 9-11, full fuzzing
cargo test -p tk-core test_name                            # one unit test
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
./target/release/tk-tools perft --depth 11 --stats --ruleset kazakh
./target/release/tk-arena-cli match --agent A --agent B --pairs 2000 --seed 1 --out name [--sprt] [--tc movetime=…|nodes=…|depth=…] [--threads N]
(printf 'tkp\nnewgame\nposition startpos\ngo depth 6\n'; sleep 1; printf 'quit\n') | ./target/release/tk-engine   # quit stops a running search: wait for bestmove
./target/release/tk-play serve --engine ./target/release/tk-engine   # playable board in the browser, 127.0.0.1 only
(cd python/<proj> && uv run pytest -q)                     # one Python project, from inside it; CI runs all of them
```

CI runs fmt, clippy `-D warnings`, test, bench `--no-run`, `cargo doc -D warnings` and `pytest` in the ten `python/` projects that have tests; every commit must pass them.

# Non-negotiable invariants

- Core correctness truth: perft and the exact histograms of brief §5 (ADR 0007). A red perft blocks everything.
- `Position` does not know its `Ruleset`: always pass the same one. `Undo` is a full snapshot.
- In the arena the unit is the **pair** (same opening, colours swapped).

# Working rules (brief §8)

- One ADR per relevant decision; existing ADRs are never rewritten, they get dated addenda.
- Measure with `criterion` before optimising. No `unsafe` except at a measured, justified hot spot.
- **No backward compatibility in the code** (ADR 0021 D7): when a change supersedes something, the old thing is deleted in the same commit. No deprecated variants, no compatibility flags, no two implementations of one idea, no dead code "just in case". What was measured and did not win is deleted; its record lives in the ADR and `experiments/ELO.md`. The only exceptions are on-disk formats and TKP, and breaking those is consulted.
- A genuine rules doubt goes to `docs/rules-open-questions.md`; it is never resolved unilaterally.
- Conventional commits in Spanish (`feat(core):`, `fix:`, `perf:`, `test:`, `docs:`, `chore:`). Never Claude as author or co-author (a hook enforces it).
- Project documentation in English (ADR 0021 D1); code and doc comments already were. Existing Spanish documents migrate one at a time (`docs/roadmap.md` §8.1), never two language copies of one document.

# Token economy

- `cargo` always with `--quiet` / `--message-format=short`, filtered with `grep`; never read a whole log for one line.
- Search before reading (`rg -l`, `| head`); read ranges, not whole files. Do not re-read what is already in context.
- The working directory is the repo root and persists between commands: no `cd "C:/..." &&`, relative paths.
- Never paraphrase a compiler or test error: the literal text is the working datum. Compressing the command is safe; compressing the error is not.

# Roadmap: the strongest engine at every time control

Pending work and the order to do it in (§10). Finished items keep their number
as a one-line stub (status and record); their full text is in
[`docs/history/roadmap-closed.md`](history/roadmap-closed.md). Each
measurement lives dated in `experiments/log/`, indexed from
`experiments/ELO.md`; decisions live in the ADRs.

**History of the order.** Re-ordered on 2026-09-27 from the model review,
`docs/reviews/2026-09-27-model-review.md`, which holds the argument for the
new items and the new order; the 2026-09-20 engine review
(`docs/reviews/2026-09-20-engine-review.md`) holds the argument for the
items that predate it; the 2026-10-05 network review
(`docs/reviews/2026-10-05-network-and-training-review.md`) added 3.14-3.18.
The order in force is §10 (set 2026-10-08, updated 2026-10-10). Item numbers
are stable: new items take new numbers inside their section, nothing was
renumbered.

**The goal, stated by Gonza on 2026-09-20: the strongest engine for this
game at *every* time control — short, medium, long, and unlimited.** Not
the strongest at `movetime=100`, which is where almost every rung of
`experiments/ELO.md` happens to have been measured.

**The v1 was reached on 2026-10-10.** Champion `fb311c-gen20` (407-wide
input, margin loss, policy mask, result-valued terminals, `c_base = 2000`),
the champion's own opening book, kazakh tablebases (`s = 0..7`), tree reuse,
threads in one game and a hardware-adaptive `tk-engine`. Its figures (the
champion over `fb311c-gen10`, over the previous lineage, and the book) live
in `experiments/ELO.md` and the logs it indexes.

**The end state, and where each part is recorded:**

1. **One configuration that adapts to the machine** (Gonza, 2026-10-08) -
   done 2026-10-09 (4.8). `tk-engine` with no `Threads`/`TreeMB` set uses
   the cores and RAM it finds, never overshoots a deadline and keeps
   searching usefully at any time per move (lazy edges, chunked storage, a
   configurable byte cap). Measurement contexts fix resources explicitly.
   Records: ADR 0016 addendum 2026-10-09, `benches/RESULTS.md` ("Roadmap
   4.8"), `docs/architecture.md`.
2. **The strongest network the current recipe produces** - done
   2026-10-09, `fb311c-gen20` (3.19:
   `experiments/log/2026-10-09-champion-fb311c-gen20.md`).
3. **The right network for the budget** (3.6) - measured 2026-10-09, not
   adopted: the residual net ties at 1 s and loses at 100 ms, so the v1 ships
   one network (`experiments/log/2026-10-09-roadmap-3.6-res3.md`); at 10 s it is ahead (+88.7 [+28.9, +154.2],
   `experiments/log/2026-10-15-res3-vs-gen20-10s.md`) and the switch at long controls is pending (§10 item 5); the paper's
   time fit puts the crossing near 345 ms (slope does not survive Holm, adjusted p 0.089 in revision 2's family of 46, which revision 3 replaced by declared families; §10 item 5).
4. **A sensible clock default** - done, the current one is kept (4.5).
5. **An opening book built by the champion itself** - done 2026-10-10:
   `data/books/kazakh-fb311c-gen20.tkb` (v1.1: 4 h + 2 h additive, 17,626 positions, every first move and reply covered;
   `experiments/log/2026-10-10-book-fb311c-gen20.md`, ADR 0018 addenda
   2026-10-09 and 2026-10-10).
6. **Deployed** - done 2026-10-10: `python/playstrategy-bot` defaults to the
   champion network, its book and the tablebases (`DEFAULT_NET`,
   `DEFAULT_BOOK` in `bot.py`; ADR 0020 addenda 2026-10-09 and 2026-10-10);
   `README.md`, `CLAUDE.md`, `docs/architecture.md` and `experiments/ELO.md`
   describe it.

**After the v1 (order in §10):** the paper (`docs/plans/paper.md` lists the
evidence on record, the data kept for it - every self-play dataset from
2026-10-09, `experiments/archive-datasets.sh` - and what is missing:
external validation, the remaining clock cells), then 3.20, a second book
with a broader opponent prior if the first one's
coverage hurts, and the net-by-budget question for long controls (3.6's
`fb36-res3`).

Beyond that, more strength needs a new recipe, not more of the same: the
parked items in §9 (3.17 WDL head, 3.12 reanalyse, 3.13 auxiliary heads,
parallelism inside a candidate for many-core or GPU machines). They resume
only if Gonza asks or the campaign plateaus well below expectations.

**Ordering principle.** Elo per unit of *agentic* effort, at every
control, with machine time treated as cheap and the coordinator's
attention as the scarce resource. Long unattended runs beat many short
interactive measurements. Measurement rules are ADR 0019 and its
2026-09-20 addenda: search quality at fixed nodes, speed on the bench,
strength under a clock, and only fixed-N figures enter `ELO.md`.

**Priority:** **P0** = do now, it changes how everything after it is
measured or trained; **P1** = the main Elo bets; **P2** = long controls
and follow-ups; **P3** = opportunistic. **Effort:** **S** = one session,
**M** = several, **L** = warrants its own plan and closing criteria.

---

## 1. Measure first

Full text of the done items: `docs/history/roadmap-closed.md`.

- **1.1 Time-scaling curve of `az`** - measured at fixed nodes 2026-09-27.
  The time anchors under a clock and the champion's re-measured curve are
  parked (§9). Record: `experiments/log/2026-09-25-roadmap-1.1-az-node-scaling.md`.
- **1.10 Balanced opening suite** - done 2026-09-28:
  `data/openings/kazakh-balanced-600.txt` and `tk-arena-cli --openings`. Suite
  Elo is a different scale and is never chained (ADR 0019 addendum
  2026-09-28). Record: `experiments/log/2026-09-28-roadmap-1.10-opening-suite.md`.
- **1.11 Every-control panel and joint rating** - done 2026-10-08
  (`experiments/panel.sh`, `python/plots/joint_rating.py`). Still open: a
  later champion must join `PANEL_NETS_LONG` to be rated at 64k/512k, and the
  panel was not re-run on the post-#58 / post-1.14 binary. Record:
  `experiments/log/2026-10-08-roadmap-1.11-panel.md`.
- **1.12 Book and clock portrait of the champion** - done 2026-10-07: the
  `az-gen7` book was harmful for `fb311c-gen10`, the `ab-nnue` revival trigger
  (§9) did not fire, the 5 s rows are not clean. Record:
  `experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md`.
- **1.13 Re-balance the suite for today's champion** - done 2026-10-08, not
  adopted; revisit if a future champion sees decided openings (`|v| > 0.9`)
  in the suite. Record: `experiments/log/2026-10-08-roadmap-1.13-suite-rebalance.md`.
- **1.14 MCTS terminal value scale** - done 2026-10-07: terminals are valued
  by the game result, the only path now (`terminal_value`); data and nets from
  before 2026-10-07 are on the margin scale and not comparable. ADR 0016
  addendum 2026-10-07; record: `experiments/log/2026-10-07-mcts-terminal-value-screen.md`.
- **1.15 Conversion/defence diagnostic set** - parked, §9.

---

## 2. Speed of the neural evaluation

- **2.1 In-process inference** - done 2026-09-26 (`tk-net`, safe Rust from
  `.safetensors`). ADR 0016 addendum 2026-09-26 (D3); record:
  `experiments/log/2026-09-26-roadmap-2.1-native-vs-ort-equal-time.md`. Integer
  weights were tried in 3.21 and not adopted.
- **2.2 Vectorised NNUE and 2.3 `ab-nnue` vs `az`** - parked 2026-09-27,
  §9. Revival trigger: `ab-nnue` within ~30 Elo of `az` at `movetime=20`.
  Not fired by 1.12 (2026-10-07). Design stays decided on record (ADR 0015
  addendum 2026-09-20).

---

## 3. Training

Plan and sub-item detail for 3.1-3.6: `docs/plans/training-campaign.md`.
Full text of the done items: `docs/history/roadmap-closed.md`.

**Done, measured or closed**

- **3.1 Value mix** - done 2026-09-26 (`--value-mix 0.75`). `experiments/log/2026-09-25-roadmap-3.1-value-mix.md`.
- **3.2 Record the opening** - measured 2026-09-26, not adopted. `experiments/log/2026-09-26-roadmap-3.2-record-opening.md`.
- **3.3 Long campaign (v33)** - done 2026-09-27. `experiments/log/2026-09-27-roadmap-3.3-v33-campaign.md`.
- **3.4 Warm start and a four-generation window (v34)** - done 2026-09-27. `experiments/log/2026-09-27-roadmap-3.4-v34-warm-start-campaign.md`.
- **3.5 Self-play simulations and campaign v35** - done 2026-09-28 (128 simulations). `experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md`. Playout-cap randomisation is 3.20.
- **3.6 A network per budget** - measured 2026-10-09, not adopted for the v1: `fb36-res3` is stronger per node and loses at 100 ms; it stays as the long-control candidate, settled by the paper's strength-versus-time curve (§10 item 5). `experiments/log/2026-10-09-roadmap-3.6-res3.md`.
- **3.7 Weight averaging (EMA)** - done 2026-09-27, always on. `experiments/log/2026-09-27-roadmap-3.7-ema.md`.
- **3.8 Move-consequence input features** - done 2026-10-06: the 407-wide `az` input (`docs/az-encoding.md`); `python/az` trains 407 only, `tk-net`'s 237 inference stays while 237 nets are in use (deferred deletion). `experiments/log/2026-10-06-roadmap-3.8-move-features.md`.
- **3.9 Lockstep self-play on the GPU** - parked, §9.
- **3.10 Tablebases in self-play** - closed 2026-10-05 without being built. `experiments/log/2026-10-05-roadmap-3.10-tablebase-reach.md`.
- **3.11 Continuous training without a filtering gate** - not adopted 2026-10-06; its control's last net became `fb311c-gen10`. `experiments/log/2026-10-06-roadmap-3.11-campaign-preset.md`, `experiments/log/2026-10-06-champion-fb311c-gen10.md`.
- **3.12 Reanalyse, 3.13 Auxiliary heads, 3.17 Win/draw/loss head** - parked, §9.
- **3.14 Margin loss** - done 2026-10-06, the only loss now. `experiments/log/2026-10-06-roadmap-3.14-margin-loss.md`.
- **3.15 Phase balance** - not adopted 2026-10-06, switch deleted. `experiments/log/2026-10-06-roadmap-3.15-3.18-screens.md`.
- **3.16 Replay ratio** - not adopted 2026-10-06 (measured inside 3.11's campaign), `--samples-per-new-row` deleted. ADR 0016 addendum 2026-10-06.
- **3.18 Mask illegal pits in the policy loss** - done 2026-10-06, always on. Same log as 3.15.
- **3.19 Continue the champion's campaign** - done 2026-10-09: `fb311c-gen20` crowned. `experiments/log/2026-10-09-champion-fb311c-gen20.md`.
- **3.21 Integer inference of the `az` network** - measured 2026-10-09, not adopted (no faster, and −7.2 [−22.6, +8.1] at `movetime=100`; code deleted). `experiments/log/2026-10-09-roadmap-3.21-int8.md`.
- **3.22 More training per generation** - measured 2026-10-13 at generation 20 only, not adopted: 12 epochs against 6 on the same window and warm start (`fb311c-gen20-e12`), 0.0 [−16.7, +16.7] at `nodes=1000` (600 pairs, suite, fixed N); an effect above about 17 Elo is excluded at this generation. It is one generation, so it does not say what a 12-epoch campaign would gain. `experiments/log/2026-10-13-paper-queues-part2.md`.

The ten findings of `docs/reviews/2026-10-05-network-and-training-review.md`
all landed: 3.14, 3.8, 3.15, 3.16 and 3.18 closed, 3.17 parked in §9, finding
10 in §6, finding 9 needs no action.

**Pending**

### 3.20 Randomised search budget in self-play (P2, S-M) — deferred to the future (Gonza, 2026-10-14)

KataGo's playout cap randomization: most self-play moves get a cheap search
that trains only value and margin; a minority get the full search and also
train policy. More games per machine hour, and self-play is the loop's
bottleneck. Can come out worse, so one decision: a campaign with it against
the control at equal machine time (Elo per self-play hour). Source: Wu 2019,
arXiv 1902.10565.

### Architecture note (2026-10-09): why not a transformer now

No published comparison of MLP, 1-D CNN and transformer exists for any
mancala game; the only published Togyz AlphaZero is a 41M-parameter
30-block CNN. The 407-wide input already hands the network the non-local
sowing structure (landing pit, captures, tuzdik per move) that attention
would otherwise learn, and at about 12 us per CPU evaluation at batch 1-5
an attention layer over 20 tokens likely costs more per node. Transformer
gains in chess (Lc0 BT nets, Chessformer, arXiv 2409.12272) come at 64
tokens, 10^8 parameters and GPUs. What decides here is strength per
microsecond of inference, hence 3.6, 3.20 and 3.21 first. A transformer stays a possible screening candidate, offline, only
if those stall.


---

## 4. Long time controls

Full text of the done items: `docs/history/roadmap-closed.md`.

- **4.1 Reuse the tree between moves** - done 2026-09-27, always on for `az` and `tk-engine` (not self-play). ADR 0016 addendum 2026-09-27; `experiments/log/2026-09-27-roadmap-4.1-tree-reuse.md`. Two follow-ups are parked in §9.
- **4.2 Smaller node and memory cap** - done 2026-09-27 (`Node` 232 to 72 bytes, 1 GiB cap). ADR 0016 addendum 2026-09-26.
- **4.3 Threads for a single game** - done 2026-10-08; threads became the engine default with 4.8. Plan `docs/plans/single-game-threads.md`; ADR 0016 addendum 2026-10-08; `experiments/log/2026-10-08-roadmap-4.3-threads.md`. Confirmed on the champion 2026-10-13 for the paper: `threads=8` over `threads=1` at `movetime=100`, +140.0 [+109.2, +173.0] (200 pairs, `experiments/log/2026-10-13-paper-queues-part2.md`).
- **4.4 Pondering** - parked, §9.
- **4.5 Time manager default** - done 2026-10-09, kept as is (`clock_budget_trivial`). `docs/plans/time-management.md`.
- **4.6 Long-control pipeline** - parked, §9.
- **4.7 PUCT exploration that grows with visits** - done 2026-10-07, `c_base = 2000` is the `az` default. `experiments/log/2026-09-28-roadmap-4.7-puct-growth.md`, `experiments/log/2026-10-07-roadmap-4.7-confirmation.md`.
- **4.8 Tree memory and a hardware-adaptive engine** - done 2026-10-09 (lazy 12-byte edges, chunked storage, `TreeMB`, automatic `Threads`/`TreeMB`). ADR 0016 addendum 2026-10-09, `benches/RESULTS.md` ("Roadmap 4.8"), `docs/architecture.md`. Later, not now: beyond about 8-9 threads, more cores need parallelism inside a candidate (virtual loss, or bigger batches for a GPU), §9.
- **4.9 Tablebase probe latency at short clocks** - done 2026-10-15: cold layer reads (27-38 ms after the drive idled) overshot `movetime=100`; `az` probes now load in the background under a clock (`LoadMode::NonBlocking`), blocking at fixed nodes. Forfeits on the tablebase side 3 to 0 in the paper cell; Elo -17.4 [-43.2, +8.2] against -7.8 [-32.9, +17.1], overlapping, no strength claim. ADR 0014 addendum 2026-10-14; `experiments/log/2026-10-15-roadmap-4.9-nonblocking-tb.md`.


---

## 5. Decided, pending implementation

Q5 (repetition draw) closed 2026-09-28 in ADR 0023 (its in-tree parity bug
fixed 2026-10-06, ADR 0023 addendum); distance in the
tablebases was cut the same day (§9).

- **Round-sizing mechanism, optional (P3, S).** Count completed halving
  rounds before and after `d6d24cf` at 100 and 1600 ms with
  `gumbel_round_waste.rs`; if the tail adds about the same number of
  rounds at both, the constant-per-round model stands.

---

## 6. Measurement credibility and data hygiene (P3)

- **YAML reproducibility (M).** New subcommand and dependency, ask
  first. Every experiment is already a literal command line; demoted.
- **Tablebase probe hit-rate (S).** Counters in `AgentReport`. The
  2026-10-05 reach count (3.10's closing) already bounds it: 0.14 % of
  self-play positions.

---

## 7. Waiting on Gonza

- **Master Pro.** Manual protocol ready in
  `experiments/results/manual/master-pro-protocol.md`; needs an Android
  device.
- **PlayStrategy.** Running the bot passively so opponents challenge it.
- **Outreach to other program authors (Gonza, 2026-10-13).** Started on
  LinkedIn on 2026-10-14 (Nurske, Noga, Kotinová); next steps and triggers
  in `docs/external-contacts.md` §"Next steps". Send the remaining
  messages there, starting with the
  Czech federation and AVE CHESS (the program championship, next Czech Open
  expected July 2027), then Shambayev and 9Qumalaqv2. 9qum.com only if the research in
  `docs/reviews/2026-10-14-9qum-access.md` shows contact is needed. Once anyone
  agrees, open a roadmap item to bridge their program to the arena; 9qum's
  AI is also a candidate anchor to pilot by hand first
  (`docs/external-contenders.md` §9.2).

---

## 8. Repository health (P3)

### 8.1 Finish the English migration

Documents done 2026-10-14 (branch `docs-english-migration`): `THIRD_PARTY_NOTICES.md`, `benches/RESULTS.md`
(translated; not split), the `.github` templates, the four files of `experiments/results/manual/` (renamed to
`master-pro-protocol.md`, `human-data-acquisition.md`, `2026-09-18_win-vs-togyzqumalaq-pro.md`,
`2026-09-18_external-anchor-toguz-arena.md`), the two fixture `NOTES.md` and the `.gitignore` comments.

Still in Spanish (ADR 0021 D1):

- Comments and printed strings in code: about 350 lines with accents, mostly `python/az/train_az.py` (138),
  `apps/tk-play/src/session.rs` (44), `python/az/tests/test_train_stats.py` (20), `python/nnue/train_nnue.py` (13),
  `bins/tk-selfplay/src/main.rs` (12); the rest are a few lines per file in `apps/tk-play`, `bins/`, `crates/`.
- The comment block of `.gitattributes`.
- Optional: split `benches/RESULTS.md` into a live table and the dated history (needs deciding which figures are
  current; not mechanical).

### 8.3 tk-play polish for the public (P3, Gonza 2026-10-16: low priority)

P0 done 2026-10-15 (#114: concurrent server, engine-to-move flows, English UI with error codes, no personal content, saves in
`data/games/tk-play/`). Remaining from the audit (`docs/reviews/2026-10-15-tk-play-audit.md`): keyboard play and labels (pits
are `div`s), a "play against the engine" guide with screenshots (setup per OS, AVX2, rules, notation, troubleshooting), report
what was found at startup and a `--root` option (started outside the repo it silently offers only the classical engine), a light
theme, a download link for the finished game, and fixes in `play`/`analyse` (two-digit move input, own clock, analyse thresholds).

### 8.2 Delete what was measured and not adopted

- **Kept on purpose:** `ClockManager::Adaptive` (Gonza, 2026-10-14), an explicit exception to ADR 0021 D7 (addendum 2026-10-14).
- **`EarlyStopHeuristic`** — run as a throughput experiment (test-bench
  wall-clock saved at `movetime=`), then delete or adopt.

---

## 9. Parked or out of scope

Kept so nothing is silently forgotten; none of it is scheduled:

**Cut on 2026-09-28 to close the project sooner** (Gonza asked to
finish faster; the coordinator chose by Elo per effort). Parked with
their reasons, not deleted from memory:

- **3.9 lockstep GPU self-play** (M-L): 3.6 measured a larger network
  (`fb36-res3`, 407 wide): stronger per node (+98.4 at `nodes=1000`) but not
  at play time (−19.4 at `movetime=100`, +8.7 at 1 s), so no larger network
  is in the loop, and self-play throughput is not the bottleneck at the
  current size. Resume only if a larger network is adopted. Design and the
  Amdahl ceiling (about 2.1× with today's network): the 3.9 section of
  `docs/history/roadmap-closed.md`.
- **3.12 reanalyse, 3.13 auxiliary heads** (P2): no measured motive yet (see the 2026-10-08 list below).
- **4.4 pondering** (P3, S-M, optional, no measurement): `ponder`/`ponderhit`
  in TKP and `tk-engine` (ADR 0013 addendum). Only pays against a human or a
  clocked opponent over TKP; no such opponent is scheduled.
- **Distance in the tablebases** (§5, L, `.tbz` break authorised):
  proofs at tablebase leaves buy conversion speed, not results; the
  repetition rule (ADR 0023) already stops cycling in won positions.
- **Playout-cap randomisation** (3.5 follow-up; superseded by 3.20, raised
  again on 2026-10-09) and **§6** (YAML reproducibility, tablebase hit-rate).

**Parked 2026-10-08 as measurement-only (Gonza: measure only what decides
what ships and could come out worse):**

- **1.1 time anchors (P2):** two points under a clock (400 vs 800 ms, 3200
  vs 6400 ms), and re-measuring the node-doubling curve with the current
  champion (`fb311c-gen10`, 407 wide; the 750k `cell11` with `az-p7-gen6`
  was dropped 2026-10-07). The champion's doubling curve (2N over N, suite,
  fixed N) was measured 2026-10-13 at 1k/8k/64k: +119.8, +118.5, +110.1
  (`experiments/log/2026-10-13-paper-final-data.md`); only the clock anchors
  remain here.
- **4.6 long-control pipeline (P2):** the champion (network + tablebases; no
  book) at `clock=420000+0`, then a small series at `clock=3600000` for
  forfeits and memory, against `ab-nnue` and `ab-classic`. The 1000 and 5000
  ms cells are in 1.12's portrait. Former item 2.2.
- **1.15 conversion/defence diagnostic set (P3, S):** about 100 openings,
  `|v|` 0.40-0.80 by the champion, from the 1.13 re-scored pool
  `kazakh-candidates-fb311c-gen10.txt` (command in the 1.13 record); report
  the per-side score of a champion-vs-rival match on it. Never in a
  decision's Elo (decided openings carry no strength signal between two
  nets).
- **4.1 follow-ups (P2):** the effective visits per move at two controls
  (the `tree_reuse_visits` example, clock-bound, machine alone), and whether
  self-play should reuse the tree too (it changes the training targets;
  measure as a campaign variant).
- **3.17 Win/draw/loss value head (P2, M):** three logits with
  cross-entropy instead of `tanh` + MSE; the search reads `P(win) - P(loss)`;
  changes `tk-net`'s output contract (ADR 0016 D3 addendum). Resume if the
  3.19 campaign plateaus. Review finding 7.
- **3.12 Reanalyse (P2, M):** re-label stored positions with the current
  network and a deeper search; done when a reanalysed window beats the raw
  one at fixed N.
- **3.13 Auxiliary heads (P2, S-M):** opponent's reply policy and
  short-horizon value (KataGo), plus the discounted value `sign(z)*gamma^plies`
  as an auxiliary target; dropped at play time. Done when each screens at
  fixed N.
- **Vectorised NNUE and `ab-nnue` vs `az` at equal time** (former 2.2
  and 2.3, parked 2026-09-27; trigger in §2, not fired by 1.12 on 2026-10-07: `az` +636.4 at
  100 ms, +683.5 at 20 ms).
- **Cross-game evaluation queue at play time** (former 1.8,
  `docs/plans/evaluation-queue.md`). Distinct from 3.9, which batches
  across self-play games in lockstep and keeps determinism.
- **Adjudication and per-move evaluations in `.tkn`** (former 1.9).
- **Tablebase expansion beyond `s = 7`**, Kozdatu and kyrgyz generation.
- **GPU inference at play time.** Only if 3.6 grows the network by an
  order of magnitude and the CPU forward pass dominates the budget.
- **Lazy SMP / shared TT for alpha-beta.** Only if §2's trigger fires.
- **`uct`/`greedy-*`/`random`/external-anchor panel rows at `movetime=1000`/`5000`.**
  Not planned: at the Elo gap already established at `movetime=100`
  (`experiments/ELO.md`'s champion ladder), a 1 s or 5 s cell for these
  rows carries no information the shorter control doesn't already give.
- **Any `kyrgyz` or other secondary-ruleset self-play campaign.**
- **Code-quality backlog:** magic numbers in `.tkb`/`.tkds`/`.tbz`
  (breaks those formats: ask first), `missing_docs` in `bins/`, CPU-only
  Torch in CI, `tablebase-stats` RAM model, renaming `.tksp` files on
  disk (decided in the ADR 0016 addendum of 2026-09-20). Done since the
  list was written: one `TimeControl` (2026-10-05, `tk-play` uses
  `tk-clock`'s), `python/plots` tests, the MCTS/Gumbel benchmarks
  (`benches/mcts.rs`).

---

## 10. Order

Lean order (Gonza, 2026-10-08): measure only what decides what ships and
could come out worse; no Elo for improvements that are monotone by
construction.

The final measurement batch closed on 2026-10-08 and the v1 steps are all
done (end state in the header); the runbook is `docs/plans/final-batch.md`
and the records are indexed from `experiments/ELO.md`.

Order from here:

1. **External opponents (c2, P0, Gonza, 2026-10-13/14).** Play third-party programs under ADR 0019 on `kazakh-balanced-600`; the paper's §7.6.1 carries the `TODO(data)` for 9Q and 9qum.com. Operational notes: `docs/external-contenders.md` §10.
   - **9Qumalaqv2: done 2026-10-14.** Champion 49-0-1 in 25 pairs at `movetime=1000` (registered 200, stopped at 25 after the champion won every pair played; game score 0.98, Wilson 95 % lower bound 0.895, Elo >= +372; 0 forfeits, no adapter fallback games; 48 of 50 games reach a row-empty position, sensitivity 1 = 50-0-0). Record: `experiments/log/2026-10-14-ext-9qumalaqv2-match.md`, paper §7.6.1. Next rival: 9qum.com (contact).
   - **9qum.com: permission granted (Gonza, 2026-10-16).** `python/qum-match` plays its AI through the public API as 9qum's own web client does (`game/new` with a guest or account token, `ai/think` then `game/move` with the server's `best`: the server accepts only its own choice for the AI side, so the AI plays as served, with its level's sims, `mix`/`drop` randomisation and book; games start from the initial position, pairs colour-swapped). Every move and state is checked against our rules; a systematic mismatch stops the run. Headline: per-game Wilson interval; pentanomial secondary. Level I (90 sims, the strongest free level), 20 pairs: **40-0-0**, Wilson lower bound 0.912 (Elo >= +407), 0 void, 0 disagreements (`experiments/log/2026-10-16-ext-9qum-level-i.md`, paper §7.6.1). Paid levels (КМС 160 … ЗМС 1280 sims, 200-500 coins per game) need an account token with coins (`QUM_TOKEN`). Next: the match at the strongest level available.
   - **Games Gonza plays himself against other programs (confirmed 2026-10-16, next days):** record each game as a `.tkn` (a hand-transcribed game like `experiments/results/manual/2026-09-18_win-vs-togyzqumalaq-pro.md`), check it with `tk-tools tkn check`, log it in `experiments/log/` and add it to the paper's external-validation section (§7.6/§7.6.1, descriptive: program, version/level, time per move, colours, W-D-L).
   - **Abylai (Abylai Nurske's AI, section 9.4 of `docs/external-contenders.md`) on PlayOK (Gonza, 2026-10-16):** a consensual bot-vs-bot game on playok.com, which has no API. `python/playok-bot` drives the installed Chrome (Playwright, Gonza logs in by hand), mirrors PlayOK's WebSocket frames, checks every move with our rules and plays `tk-engine` (v1 + long net) on the real clocks; each game is written as `.tkn` with PlayOK's game id. Calibrated live as a spectator (a 178-ply game tracked, `.tkn` accepted). **2026-10-18: 0-3 against `pkk1316g`** (a guest nick, believed to be Abylai's AI, unconfirmed) at 5m+2s, v1 with automatic resources; two more games it resigned at ply 3 do not count (`experiments/log/2026-10-18-playok-pkk1316g.md`, `docs/external-contenders.md` §9.4). What follows from it is item 9.
   - **ansarzeinulla/9Q:** optional, after a rules check (perft at depth 2, 73, agrees with ours; deeper depths unverified).
2. **The paper (P0).** Target: ICGA Journal, after an arXiv preprint. Checklist: `docs/plans/paper.md` §"Revision 2". It is not submitted until at least one more external rival is measured (target: the strong AI of 9qum.com). If none is reachable within about 2-3 weeks (by 2026-11-04), submit with 9Qumalaqv2 and leave further rivals for a v2.
   - **Done:** revisions 1 and 2 (#87, #88, #90); training-machine queues and integration (`experiments/log/2026-10-13-paper-final-data.md`); review 3 answered (#100, `docs/paper/review-3-response.md`, audit `docs/paper/audit-rev3.md`); main text condensed (#102; about 8,200 words of prose against the 7,500 target, `docs/paper/README.md`).
   - **Remaining (2026-10-16):** review 4 = minor revision, answered (#110, `docs/paper/review-4-response.md`). Review-4 machine tasks all done 2026-10-16: the idle re-run of pairs 20-25 (12-0-0), the `tk-core` replay of the 50 games (all accepted), 9Qumalaqv2's perft (matches Appendix B to depth 8), Fig. 3 with the 10 s point. Also: the external games of Gonza (item 1), then Gonza's items (Zenodo deposit, contacts) and submission (LaTeX, arXiv, journal).
3. 3.20 is deferred to the future (Gonza, 2026-10-14). 3.22 is closed (2026-10-13: 12 epochs against 6 at generation 20, 0.0 [-16.7, +16.7]).
4. Deeper or wider books if needed: v1.1 already covers every first move and reply (at least 33 positions under each) (`experiments/log/2026-10-10-book-fb311c-gen20.md`, follow-up).
5. **Network by time budget (decision: switch at long controls; implementation pending).** `fb36-res3` against `fb311c-gen20` (`experiments/log/2026-10-13-paper-queues-part2.md`, `experiments/log/2026-10-15-res3-vs-gen20-10s.md`): -19.4 at 100 ms, +19.1 at 300 ms, +8.7 at 1 s, +45.4 at 3 s (100 pairs), **+88.7 [+28.9, +154.2] at 10 s** (50 pairs, machine alone, 0 forfeits). The residual net is ahead at 10 s with an interval clear of zero, and the curve supports switching to it at long time controls (five-cell post hoc fit: crossing near 0.32 s; it differs in training recipe and data). Next: implement network-by-budget in `tk-engine`, with the threshold set from the curve (around 1 s per move) and verified by a match at the chosen budgets. A residual net trained with the champion's recipe stays optional.
   **Implemented 2026-10-16** (ADR 0016 addendum 2026-10-16): `az` `long_net=`/`long_ms=` (default 1000 ms), TKP `LongNetFile`/`LongNetMs`, `fb36-res3` discovered by a bare `tk-engine`. Verified 2026-10-16: adaptive vs champion at `clock=120000+1000` (budgets straddling the threshold), 100 pairs, machine alone, **+34.9 [-1.6, +72.1]**, 0 forfeits (`experiments/log/2026-10-16-netbudget-verify.md`). Done. Optional: a residual net trained with the champion's recipe; moving the bot to the new binary (`--long-net`).
6. **Compact the endgame tablebases, then extend them (P3, Gonza, 2026-10-18).** Today `data/tablebases/kazakh` (`s = 0..7`) takes 5.9 GB, and more than 95 % of it is zeros: one file per `(s, kazan_blanco, TuzdikKey)`, and a sub-graph where either kazan has reached 82 is terminal for every board (ADR 0014, `docs/tablebase-format.md` "Trivial sub-graphs by threshold"), yet `tk-tbgen` still writes it in full. Only `s + 1` of the `163 - s` kazan values of a layer are open (layer 7: 8 of 156), and each entry is an uncompressed `i16` where the remaining margin (`-s..s`) fits in one byte. Plan: (a) a new `.tbz` format version that omits trivial sub-graphs (the probe answers "terminal by threshold" without a file), stores `i8`, and optionally compresses (estimate: about 145 MB for `s = 0..7` before compression); breaking `.tbz` is authorised (memory 2026-09-27) but goes through an ADR 0014 addendum; (b) adapt `tk-tablebase::probe` (layer loading, `LoadMode::NonBlocking`, the per-thread probes) and every consumer (`az` `tb=`, `ab` `tb=`, `tk-engine` `TbPath`, the arena, `tk-play`, `tk-tools`), with the existing consistency tests (`tablebase_layer_matches_tk_tools_solve_*`, `*_consistent_with_tk_core_successors`) green on the new files and probe results identical to the old ones on a sample; (c) then generate `s = 8, 9, ...` while disk and generation time allow (pilot each layer first). Expected strength change: small (self-play reaches the 7-stone tables in 0.14 % of positions, `experiments/log/2026-10-05-roadmap-3.10-tablebase-reach.md`); the gain is disk, RAM, cold-load time and deeper exact play in close endgames.
7. **The opening book at long controls (P3, Gonza, 2026-10-18; not started).** Claim to check: the v1.1 book (17,626 positions, each searched at 1,000,000 simulations with `fb311c-gen20` + tablebases, deepest ply 59, `experiments/log/2026-10-10-book-fb311c-gen20.md`) may lower the quality of the first moves at 5m+2s / 5m+5s, where a live move gets `remaining/20 + inc/2` (≈ 17 s → 5 s per move at 5m+5s, searched with the long net `fb36-res3` from 1 s on, whose speed is only roughly known, see below); in exchange it saves about 2-3 minutes of clock. Initial exploration (2026-10-18): the figures hold (the PlayOK bot also subtracts 800 ms, not 300, from its clock); the book was only validated at `movetime=100` (+285, 37 pairs, initial position, stopped early); no measurement at long controls exists, and the long net's simulations per second have only a rough figure (below), no bench. Evidence from real games (2026-10-18, `experiments/log/2026-10-18-playok-pkk1316g.md`, values before our moves at 4M simulations): of three 5m+2s losses on PlayOK, one (G1, White) left the book clearly worse, at about −0.5 by both networks; neither network prefers the book's last move `63` (ply 21, both prefer `78`), but only `fb311c-gen20` puts the loss there (−0.45 over that move pair), while `fb36-res3` sees the white line slide from its first move (it prefers `76`, +0.24, to the book's `65`). The black line the other two games followed exits at −0.19/−0.20, `fb311c-gen20` preferring every book move and `fb36-res3` another move at three of nine; those two games were lost in the middle game. The same run gives a rough `fb36-res3` figure of 196-225 k simulations/s with 8 threads (4M-node searches, shared machine, not a bench; `fb311c-gen20` 430-525 k/s), so at 5m+2s a live move searched about 0.7-3.6 M simulations with the long net. Position check done (2026-10-18, `experiments/batch/runs/book-check/`, `check.py` and `results.jsonl`; fixed nodes, not a games match): for each book position, the engine without book searched 2 M simulations with `fb36-res3` (a 5m+5s move); where it disagreed with the book, both resulting positions were searched 6 M simulations by `fb36-res3` and by `fb311c-gen20`. On the 213 most-played positions (each move one of its parent's two best entries, up to ply 10): agreement 84 %, book worse by both referees 12 (5.6 %, mean loss 0.16 / 0.08 on the result scale, all at plies 6-10), book better by both 8, split 15 (the initial position among them: `65` kept). On 131 further positions of the 2,041 our engine can consult, the rate fell (about 2-3 % worse). The PlayOK analysis of the pkk1316g losses (2026-10-18) flagged the same kind of entry (`63` at ply 21 of `65 65 99 89 ...`, both nets prefer `78`). **Decision (Gonza, 2026-10-18): do not patch the v1.1 book; rebuild the book properly in one long run instead (pending, not started: start only when Gonza says so).** Plan: rebuild with the network the engine actually plays at long controls (`fb36-res3`, or the network by budget) and more simulations per position than a live move gets (more than ~5 M), weighted by the lines real opponents play (human games from PlayOK, PlayStrategy and 9qum as extra roots); pilot first and keep the old book until the new one wins a fixed-N match at a long control. `tk-tools book patch` (#134) remains for targeted fixes.
8. **Live view of a bot game (P3, Gonza, 2026-10-18; not started).** While `python/playok-bot` plays (and the PlayStrategy bot, which shares `tkp_engine.py`), Gonza sees only the board: no evaluation, no search size, no expected lines. Everything needed is already computed and sent by `tk-engine` over TKP and today discarded (`tkp_engine.py` keeps only `last_info`): per move, the final `info` (`report_to_info` in `bins/tk-engine/src/main.rs`: `score` = expected result for the side to move scaled to stones, `nodes`, `time`, `nps`, `pv`, `resumed`, and `policy` = per legal move prior logit, improved target, visits and q); book moves (`nodes 0`); and, while it thinks, one `info nodes … pv <best>` per Gumbel round. No extra search. Plan: (a) the bot writes one JSONL record per ply to `data/games/playok/live-<table>.jsonl` (moves, kazans, clocks from the `90` frame, and for our plies the final `info` plus the round lines), and prints a one-line summary per move in its log (`eval −0.42 (29 %) · 3.1 M sims 13.4 s 231 k/s ~560 MB · PV 68 34 91 · top 3 with visits and q`, and whether the opponent played the reply the PV expected); (b) a read-only watch mode in `tk-play serve` (`--watch <file>`, its own route polled by the page) that reuses the existing board, evaluation bar, move list and the policy display it already draws from `Info::policy` during `/api/thinking/poll`, plus an evaluation-by-move graph; no new dependency, `127.0.0.1` only, nothing computed by `tk-play` itself. The same record format serves the PlayStrategy bot. Interim (2026-10-18): a scratch status line every 30 s from the `90` frames (kazans, clocks, move number), without the engine's numbers.
9. **Beat Abylai's AI (P1, Gonza, 2026-10-18; loss analysis in, nothing else started).** On 2026-10-18 the v1 played `pkk1316g` on PlayOK (believed to be Abylai Nurske's AI, `docs/external-contenders.md` 3.3; its author says it is a neural network in C++) at 5m+2s through `python/playok-bot`: 0 of 3 games actually played (73-89; 46-62 resigned after a mid-game bot restart; 53-83 with the full configuration: 8 threads, TreeMB 2300, book v1.1, long net); the two wins were resignations at ply 3. Three games say nothing about the gap or its cause. Order, decided by Gonza: **no work starts until the loss analysis is in** (`experiments/log/2026-10-18-playok-pkk1316g.md`), because each cause has a different fix: leaving the book in a bad position (item 7), middle-game errors (capacity or search depth), or the endgame at 3-4 s per move (clock allocation). **Analysis in (2026-10-18), read at 4M simulations with both networks:** the clock is ruled out (allocation exact, every game decided below −0.9 at plies 39-48 while we still thought 8.8-11.8 s per move, before the 3-4 s endgame); the book contributed in G1 (left at about −0.5); G2 and G3 left the book at −0.19/−0.20 and were lost in the middle game, our engine playing its own long network's 4M choice at 11 of 13-14 plies while the value fell about 0.06 per move pair. That points at (b) more than at the book. Candidates:
   - (a) **Measurement first:** ask the author for a match of 20-40 games at one fixed time control, colours alternating (like 9Qumalaqv2, item 1), ideally his engine runnable locally (binary or endpoint) so every change can be measured against it under ADR 0019; and his network's facts (architecture, parameters, GPU or CPU, simulations per move).
   - (b) **More capacity along the time axis**, the lever with evidence: `fb36-res3` (about 3x the champion's parameters, three residual blocks, another recipe and data) is +88.7 [+28.9, +154.2] at 10 s per move, and at 5m+2s our moves last 3-17 s. Train a larger residual net (more blocks, wider) with the champion's recipe as the long net; decide at equal time.
   - (c) **Transformer screening, offline and cheap** (the 2026-10-09 architecture note above stands): supervised on the archived self-play datasets (no new self-play), a small model over the 20 tokens (18 pits, 2 kazans) against (b) at equal nodes (quality) and at equal time (what plays); adopted only if it wins at equal time, given about 12 µs per evaluation today at batch 1-5 on CPU.
10. Opportunistic: section 5's round-sizing, sections 6 and 8.

Parked as measurement-only (Gonza, 2026-10-08), in section 9: 1.1's time
anchors, 4.6, 1.15, the 4.1 follow-ups, 3.17 (resume if the campaign
plateaus), 3.12, 3.13. Pondering (4.4) and the other 2026-09-28 cuts are in
section 9 too. Old numbers cited in ADRs, plans and code comments, and where
they went: `docs/history/roadmap-closed.md` ("Old numbering").

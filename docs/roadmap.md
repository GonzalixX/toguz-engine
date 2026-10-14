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
   one network (`experiments/log/2026-10-09-roadmap-3.6-res3.md`); the paper's
   time fit puts the crossing near 345 ms (slope does not survive Holm, adjusted p 0.089 in revision 2's family of 46, which revision 3 replaced by declared families; §10 item 4).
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
- **3.6 A network per budget** - measured 2026-10-09, not adopted for the v1: `fb36-res3` is stronger per node and loses at 100 ms; it stays as the long-control candidate, settled by the paper's strength-versus-time curve (§10 item 4). `experiments/log/2026-10-09-roadmap-3.6-res3.md`.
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

### 3.20 Randomised search budget in self-play (P2, S-M)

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

**Pending**

- **4.9 Tablebase probe latency at short clocks (P2, S).** The paper's re-run of tablebases on over off at `movetime=100` (champion, 200 pairs, machine alone, `experiments/log/2026-10-13-paper-queues-part2.md` §9) measured -7.8 [-32.9, +17.1] and included **3 losses on time by the tablebase side** (none by the other); the 5 s cells of 2026-10-07 had six more, four on the tablebase side (Appendix F of the paper). Likely cause: the first access to a layer file (disk or page cache) inside a search under a 100 ms clock. To do: instrument the probe (time of the first and later probes per layer, with cold and warm page cache), find whether the three timeouts are first accesses, and if so warm the layers at start-up or bound the probe's time; then re-check with the same cell (200 pairs, `movetime=100`, K 7221) that forfeits drop to 0. A fix is a speed matter (bench first), not an Elo claim.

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
  `experiments/results/manual/master-pro-protocolo.md`; needs an Android
  device.
- **PlayStrategy.** Running the bot passively so opponents challenge it.
- **Outreach to other program authors (Gonza, 2026-10-13).** Started on
  LinkedIn on 2026-10-14 (Nurske, Noga, Kotinová); next steps and triggers
  in `docs/external-contacts.md` §"Next steps". Send the remaining
  messages there, starting with the
  Czech federation and AVE CHESS (the program championship, next Czech Open
  expected July 2027), then Shambayev, 9qum.com and 9Qumalaqv2. Once anyone
  agrees, open a roadmap item to bridge their program to the arena; 9qum's
  AI is also a candidate anchor to pilot by hand first
  (`docs/external-contenders.md` §9.2).

---

## 8. Repository health (P3)

### 8.1 Finish the English migration

Documents still in Spanish (ADR 0021 D1: `git mv` and translate in one commit,
never two language copies of one document, then `rg` for citations of the old
headings):

- `THIRD_PARTY_NOTICES.md`.
- `benches/RESULTS.md` (split: the live table and the dated history).
- `.github/PULL_REQUEST_TEMPLATE.md`, `.github/ISSUE_TEMPLATE/bug.md` and
  `.github/ISSUE_TEMPLATE/feature.md`.
- `experiments/results/manual/`: `master-pro-protocolo.md`,
  `adquisicion-datos-humanos.md`,
  `2026-09-18_victoria-vs-togyzqumalaq-pro.md`,
  `2026-09-18_ancla-externa-toguz-arena.md`.
- `crates/tk-nnue/tests/fixtures/NOTES.md` and `python/az/tests/fixtures/NOTES.md`.
- The comments in `.gitignore`.
- Dangling citations in Rust and Python comments, and what the binaries print.

`CONTRIBUTING.md` was migrated on 2026-10-10. The dated logs in
`experiments/log/` are already in English.

### 8.2 Delete what was measured and not adopted

- **`ClockManager::Adaptive`** - unblocked by 4.5 (closed 2026-10-09, the
  trivial manager stays): the variant and its option are pending deletion, no
  longer entangled with anything.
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

1. **The paper (P0).** Gonza, 2026-10-10: keep going until it is final. Target: ICGA Journal, after an arXiv preprint. The full checklist with commands and specifications is `docs/plans/paper.md` §"Revision 2"; in short:
   - **Done:** revision 1 (#87, #88) and the text of revision 2 (#90: `docs/paper/review-2.md` answered, `audit-rev2.md` applied, bibliography verified).
   - **(a) Training machine only.** Done 2026-10-13: every queue of `experiments/batch/runs/paper-todo/` is collected (`experiments/log/2026-10-10-paper-todo-measurements.md`, `experiments/log/2026-10-13-paper-queues-part2.md`), including the clock cells and the panel binary check.
   - **(b) Integrate (anywhere).** Done 2026-10-13: `docs/paper/draft.md` is filled, Appendix H recomputed (49 comparisons after the champion's doubling cells, 21 survive), Fig. 3 regenerated. The champion's node-doubling curve, the tuzdik frequency and the tablebase generation time were filled the same day (`experiments/log/2026-10-13-paper-final-data.md`). Left in the draft: `TODO(data)` for the games against the mobile application (Gonza), the external-opponent matches (c2 below) and the Zenodo DOI.
   - **(c) Review 3 (anywhere).** Review 3 is answered (#100, `docs/paper/review-3-response.md`; the audit is `docs/paper/audit-rev3.md`); the response is pending its own re-review. Repeat the referee review and the number audit until minor revision or acceptance.
   - **(c2) External opponents before publication (P0, Gonza, 2026-10-13/14).** Play third-party programs under ADR 0019 on `kazakh-balanced-600` before the paper is submitted; the draft's §7.6.1 carries the `TODO(data)`. Order: (1) a Python TKP-to-`serve` adapter for 9Qumalaqv2 (usable as `tkp:cmd=...`), a pilot, then the match under a clock, always without its book, counting separately the games where its row-empty termination differs from ours; (2) ansarzeinulla/9Q after a rules check (its perft at depth 2, 73, agrees with ours; deeper depths unverified); (3) 9qum.com once its owners have been contacted and agree (`docs/external-contacts.md`). Operational notes: `docs/external-contenders.md` §10. **Status 2026-10-14:** adapter merged (#101); 9Qumalaqv2 pilot 20-0 (not a result); the match runs, cut by Gonza from 200 to 25 pairs after 9 pairs (amendment and full record: `experiments/log/2026-10-14-ext-9qumalaqv2-match.md`). 9qum.com waits for contact (Gonza); 9Q optional.
   - **(d) Condense** the main text towards the venue's norm. First pass done 2026-10-14 (branch `docs-paper-condense`): about 8,200 words of prose (10,503 counting tables and captions; the 7,500 target is not met, excess in Sections 5, 6, 7.7 and 8, `docs/paper/review-3-response.md` M7); the abstract is 248 words. Provenance, side-tests and anecdotes moved to Appendices A, F, G, H, I, J, K, L and M (`docs/paper/README.md`).
   - **(e) Gonza.** (The author data are filled: Gonzalo Bobillo Rincón, independent researcher.) Check whether `kz.enu` has four levels; optionally play 5 to 10 games against TogyzQumalaq Pro; optionally e-mail Zhussupova; the Zenodo deposit.
   - **(f) Submit.** LaTeX in the venue's template, arXiv, then the journal.
2. **3.20** (one decision), then **4.9** (probe latency). 3.22 is closed (2026-10-13: 12 epochs against 6 at generation 20, 0.0 [−16.7, +16.7]).
3. Deeper or wider books if needed: v1.1 already covers every first move and
   reply (at least 33 positions under each) (`experiments/log/2026-10-10-book-fb311c-gen20.md`,
   follow-up).
4. The long-control net-by-budget question: `fb36-res3` against
   `fb311c-gen20` at the long controls, settled with the paper's
   strength-versus-time curve (section 3.6). The 300 ms and 3 s cells are
   measured and the post hoc fit (paper §7.5, revision 3) suggests the answer
   (2026-10-13, `experiments/log/2026-10-13-paper-queues-part2.md`): +35.2 Elo
   per decade of time [+11.5, +58.9], zero crossing at 345 ms (148 to 802 ms,
   delta method), residual chi-square 1.46 on 2 degrees of freedom. The fit
   was chosen after the data were seen and lies outside every confirmatory
   family of paper Appendix H (the single family of 46 comparisons, where
   its slope had adjusted p = 0.089, was replaced in revision 3), and the
   residual network is confounded with its training data and recipe. Whether it changes the network per
   budget for the long controls is the coordinator's call.
5. Opportunistic: section 5's round-sizing, sections 6 and 8.

Parked as measurement-only (Gonza, 2026-10-08), in section 9: 1.1's time
anchors, 4.6, 1.15, the 4.1 follow-ups, 3.17 (resume if the campaign
plateaus), 3.12, 3.13. Pondering (4.4) and the other 2026-09-28 cuts are in
section 9 too. Old numbers cited in ADRs, plans and code comments, and where
they went: `docs/history/roadmap-closed.md` ("Old numbering").

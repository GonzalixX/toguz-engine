# Plan: a paper on the engine and its training process

**Status 2026-10-16:** review 4 = minor revision, answered (#110). Before submission: the three machine tasks of review 4 (roadmap §10 item 2: idle re-run of the six openings of pairs 20-25, Rust-core replay of the 50 games, 9Qumalaqv2 perft), Fig. 3 with the 10 s point, the external games Gonza plays in the coming days (roadmap §10 item 1), 9qum.com if its owners agree (fallback date 2026-11-04), Zenodo, LaTeX. The 10 s cell (+88.7, 50 pairs) is in Table 4.

**Status 2026-10-13: revision 1 merged; the TEXT items of `docs/paper/review-2.md` are applied in the draft (`docs/paper/review-2-response.md`); the DATA items are integrated (`experiments/log/2026-10-10-paper-todo-measurements.md`, `experiments/log/2026-10-13-paper-queues-part2.md`) including the clock cells and the panel check (2026-10-13, `experiments/log/2026-10-13-paper-queues-part2.md`). Next: review 3, condense, Gonza's items.** The draft is `docs/paper/draft.md` (`docs/paper/README.md` explains how to build it). §"Revision 2" below gives the next steps in order, every pending item, where it runs, what each result must show, and what was decided not to do.

Gonza, 2026-10-09: write up the model and the process for a serious
peer-reviewed venue, and keep every piece of data that needs. This plan
says what the paper would claim, what evidence already exists, what is
missing, and how the missing data is collected without slowing the v1
(roadmap, end state).

## Candidate venues

**Chosen 2026-10-10: the ICGA Journal, with an arXiv preprint first.** Both critical reviews (`docs/paper/review-1.md`, `review-2.md`) judge it the better fit once the generality claim was withdrawn; IEEE Transactions on Games would want more novelty. Others considered: Entertainment Computing; a Computers and Games / Advances in Computer Games conference paper.

## Candidate contributions

1. **The strongest documented engine for Toguz Korgool**, with a verified
   rules core (perft, ADR 0007) and an open implementation.
2. **A small-network AlphaZero recipe for a mancala game on a CPU budget**:
   a ~130k-parameter MLP on a 407-wide hand-crafted input (move-outcome
   features), Gumbel MCTS at 128 simulations, margin auxiliary loss, EMA,
   result-valued terminals, tablebases; against the only published Togyz
   AlphaZero (a 41M-parameter 30-block ResNet, `docs/external-contenders.md`).
3. **Measured ablations with confidence intervals** (pairs, pentanomial,
   fixed N, ADR 0019): each design choice's Elo.
4. **Measurement methodology for a game with strongly unbalanced openings**:
   78 % of random 6-10-ply openings are judged > 0.4 by the engine; a
   balanced suite raises signal-to-noise 1.59× (1.10, 1.13).

## Evidence that already exists (records in `experiments/log/`)

| Claim | Figure | Record |
| --- | --- | --- |
| 407-wide input vs 237 | +167.3 (`nodes=1000`), +182.8 (`movetime=100`) | 2026-10-06 roadmap 3.8 |
| Margin loss | +18.3 | 2026-10-06 roadmap 3.14 |
| EMA | +14.5 [+3.6, +25.4] | roadmap 3.7 |
| Result-valued MCTS terminals | +22.0 [+7.8, +36.3] | 2026-10-07 terminal value |
| PUCT `c_base = 2000` | +68.0 (180k), +59.6 (750k) | 2026-10-07 roadmap 4.7 |
| Tree reuse between moves | +15.9 [+6.1, +25.8] | 2026-09-27 roadmap 4.1 |
| 8 threads in one game | +120.1 (100 ms), +65.0 (1000 ms) | 2026-10-08 roadmap 4.3 |
| Old opening book | −292.9 | 2026-10-07 roadmap 1.12 |
| Versus classical engines | `ab-classic` +627.6, `ab-nnue` +699.6 (100 ms) | 2026-10-07 roadmap 1.12 |
| Joint rating of 8 nets at 1k-512k nodes | same ranking at every budget | 2026-10-08 roadmap 1.11 |
| Negative results | 3.11 campaign preset −31.6; 3.15; 1.13 | roadmap §3 list, 1.13 |
| Champion lineage | v34 → v35b → v35c → fb311c (+197.9) → 3.19 | champion logs |

Every net of every campaign is kept in `data/nets/kazakh/` (`.safetensors`,
`.pt`, `.train.json` with the training curves), every gate and decision
JSON in `experiments/results/`, every campaign's per-generation CSV and
config in `experiments/`.

## Data kept for the paper (from 2026-10-09)

- **Every self-play dataset.** `az-campaign.sh` deletes datasets that leave
  its four-generation window; `experiments/archive-datasets.sh` keeps a hard
  link of each in `data/archive/datasets/` (no extra space while both
  exist; ~3.5 GB per 407-wide generation). Datasets deleted before that
  date (most of v33-v35 and fb311c gens 1-9) are gone; the nets that made
  them are kept, so they can be regenerated deterministically if needed.
- **Hardware and compute.** Per-generation seconds are in the campaign CSVs;
  the batch `machine.json`/`monitor.csv` files record CPU, RAM and GPU use.

## Revision 2: state of every pending item (2026-10-10)

**Where the paper stands.**
- Revision 1 is merged (#87, with the indirect comparison in #88).
- The text of revision 2 is merged (#90). It answers `docs/paper/review-2.md` in `docs/paper/review-2-response.md` and fixes everything `docs/paper/audit-rev2.md` found. The bibliography is fully verified, so no `TODO(ref)` is left.
- Data integrated 2026-10-13 (steps 1 and 2 below), clock cells and panel check included. Appendix H: 49 comparisons, 21 survive (the champion's doubling cells, tuzdik frequency and tablebase generation time were filled later on 2026-10-13: `experiments/log/2026-10-13-paper-final-data.md`). `TODO(data)` markers left in the draft: the games against the mobile application (§7.6, Gonza), the matches against external programs (§7.6.1, step 3b) and the Zenodo DOI (Appendix A).
- Gonza, 2026-10-10: **keep going until the paper is final.**
- Target venue: ICGA Journal, preceded by an arXiv preprint. Both reviews judge IEEE ToG a weaker fit once the generality claim is withdrawn.

**Next steps, in order.** Each is done by whoever is available. Steps 1 and 2 need the training machine (the queues and their result files live there); the paper text can be edited there too (Gonza, 2026-10-13).

**Not on the training machine** (for example a cloud session): only text work on the existing text, steps 3 and 4, since the queue results are not reachable until committed.

1. **On the training machine: collect.** Done 2026-10-13, clock cells included.
   - Read `experiments/batch/runs/paper-todo/*.log` and `paper-curves/chain.log`.
   - If a queue died (the laptop slept or rebooted), relaunch its script with `nohup`. Every script skips cells whose JSON exists. Check the chain order below and confirm with `tasklist` that nothing is already running.
   - When everything has finished, commit what "What the training machine must commit or deposit" lists; integrating them into the paper (step 2) may follow in the same session (Gonza, 2026-10-13: the earlier "do not edit the paper there" came from a cloud session and is withdrawn). Record each finished cell as a dated log in `experiments/log/` with its `ELO.md` row.
2. **Anywhere: integrate (revision 2 data).** Done 2026-10-13 (Appendix H recomputed, Fig. 3 regenerated; Fig. 2, 4 and 5 are unchanged because their data did not change; the fit line is not drawn in Fig. 3, which would need a change in `paper_figures.py`).
   - Fill every `TODO(data)` of `docs/paper/draft.md` to the specification of "What each running result must show".
   - Regenerate the figures with `python/plots/paper_figures.py`; Fig. 3 and Fig. 4 change.
   - Recompute Holm's procedure in Appendix H.
   - Update `docs/paper/README.md`.
3. **Anywhere: review 3.**
   - An independent referee review (`docs/paper/review-3.md`) and an audit of the new numbers against their JSONs, as in `audit-rev2.md`.
   - Answer them in `review-3-response.md`, and repeat until the referee recommends minor revision or acceptance.
   - Review 4 (`docs/paper/review-4.md`, 2026-10-15): minor revision; answered in `review-4-response.md`. Remaining: the two coordinator runs (idle re-run of pairs 20 to 25 of the 9Qumalaqv2 match; replay through `tk-core` and 9Qumalaqv2's perft), Gonza's items (public URL and DOI, Table 1 re-run on tag `v1.0`), and the 9qum.com contact.
3b. **External opponents (Gonza, 2026-10-13/14): submission waits for these matches.**
   - 9Qumalaqv2: done 2026-10-14, champion 49-0-1 in 25 pairs at `movetime=1000` (`experiments/log/2026-10-14-ext-9qumalaqv2-match.md`, draft §7.6.1). Pending: ansarzeinulla/9Q (after a rules check) and 9qum.com (next rival, after contacting its owners), under ADR 0019 on `kazakh-balanced-600`; the draft's §7.6.1 holds the `TODO(data)`.
   - Details: `docs/roadmap.md` §10 (c2), `docs/external-contenders.md` §10, `docs/external-contacts.md`.
4. **Anywhere: condense.** First pass done 2026-10-14 (branch `docs-paper-condense`, plan `docs/paper/review-3.md` §4, response M7): main text 8,239 prose words (10,503 counting tables and captions; the 7,500 target is not met) by the script of `docs/paper/README.md`, abstract 248; detail moved to Appendices A, F, G, H, I, J, K, L and M; Tables 3 and 4 merged, Fig. 4 and Fig. 5 dropped from the text (files kept).
5. **Gonza (optional, strengthens §7.6):**
   - Check whether the Android app `kz.enu` has difficulty levels and how many.
   - Play 5 to 10 games of the v1 against TogyzQumalaq Pro's top level, transcribed as on 2026-09-18.
   - E-mail Zhussupova asking which application and level she used.
6. **Submission:**
   - Author: Gonzalo Bobillo Rincón (Gonza, 2026-10-13), sole author, independent researcher (personal project), contact gonzalobobillo@gmail.com.
   - The Zenodo deposit with Gonza's account (code tag, nets, suite, book, final training window), whose DOI goes into Appendix A.
   - A LaTeX version in the venue's template, the arXiv preprint, then the journal.

### Provisional figures (integrated 2026-10-13): strength versus time, the cells and the fit

Status 2026-10-13: both result JSONs are committed with `experiments/log/2026-10-10-paper-todo-measurements.md` and the draft carries them (Table 4, §7.5; Table 5 before the 2026-10-14 condensation). The post hoc fit (revision 3) gave +35.2 Elo per decade of time [+11.5, +58.9], zero crossing 345 ms (delta method 148 to 802 ms, Fieller 125 ms to 1.25 s), residual chi-square 1.46 on 2 degrees of freedom; in the single family of 49 of revision 2 the slope's adjusted p was 0.089; revision 3 replaced that family and the fit is descriptive. Figure 3 is regenerated (four clock points).

Strength versus time, residual network `fb36-res3` against the champion `fb311c-gen20`. Balanced suite, 100 pairs, tablebases on both sides, machine alone. These figures fill Table 4 (§7.5) and inform roadmap §10 item 5.

| Time per move | Elo of the residual net | Result file |
| --- | --- | --- |
| 300 ms | +19.1 [−28.8, +67.8] | `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime300.json` |
| 3 s | +45.4 [+2.7, +89.5] | `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime3000.json` |

With the 100 ms (−19.4) and 1 s (+8.7) points already in the draft, no reading was drawn from the cells one by one: `review-2.md` showed that "from about 3 s the large one is better" rests on one 100-pair cell at z ≈ 2.05 and would not survive the paper's multiplicity rule. The draft (§7.5) fixes the analysis in advance: a weighted linear fit of Elo against log(time) over the four clock cells, with the slope and the zero crossing each with a 95 % interval. 

### Queues on the training machine (state 2026-10-13)

All cells below are collected and integrated (2026-10-13). The clock cells ran from 17:44 to 21:25 local, machine alone: `clock.sh` was stopped at 18:48 before the 1 s book cell and relaunched as `clock2.sh` (the threads match resumed from its journal; the 1 s cell uses `book-diverse-100-strat.txt`, every third line of the 300, because the first 100 lines of the sorted file are plies 4 and 5 only). `panelcheck.sh` re-ran one 2026-10-05 panel pairing on `target/v1`: -188.2 against -184.3 on `952a23f`. Results: threads +140.0 [+109.2, +173.0]; tablebases -7.8 [-32.9, +17.1] with 3 time forfeits by the tablebase side (roadmap 4.9); book +9.3 [-5.1, +23.6] at 100 ms and +17.4 [+0.3, +34.5] at 1 s. The other session (2026-10-10, cut off) launched them as independent processes. They live in `experiments/batch/runs/paper-todo/` (not in git: scripts, logs and inputs). Each script skips a cell whose JSON already exists, so relaunching one resumes it. The dependency chain is:

- `paper-curves/chain.log` (the 3 s match) gates `fixed.sh`, `train.sh` and `bot.sh`.
- `train.sh` gates `train237.sh`.
- All of them gate `clock.sh`, which also waits for `bot.done` and an idle machine.

| Script (log) | Kind | Cells, result name `2026-10-10-paper-…` | Paper section |
| --- | --- | --- | --- |
| `fixed.sh` (`fixed.log`) | fixed nodes, shares the machine | `terminal-result-vs-margin-gen20-n1000`: result-valued vs margin terminals on the champion. It uses the old binary of commit `bf1117f`, built into `target/oldterm` from a worktree `../toguz-oldterm`, because the option was later removed. 600 pairs, seed K 7200. | §7.4, Table 3 |
| | | `suite2-…-n1000`: a second suite, `data/openings/kazakh-balanced-600-fb311c.txt`, selected by the champion's generation 10 from `kazakh-candidates-fb311c-gen10.txt`. On it, the input ablation (`fb38-new407` vs `fb38-control237`, K 7201) and the generation 10 to 20 step (K 7202). | §6, §7.1, §7.3 |
| | | `opening65-` / `opening76-gen20-selfplay-n8000`: champion self-play, with tablebases, from each first move, 200 pairs each (K 7203, 7204). The White score comes from the TKN. | §7.7 (`65` vs `76`) |
| | | Joint panel with the champion added, 1k/8k/64k nodes, `DATE=2026-10-05`, log `panel.log` | §7.2 |
| `train.sh` (`train.log`) | GPU training, then fixed nodes | T1, roadmap 3.22: generation 20 retrained with 12 epochs (`fb311c-gen20-e12`), against generation 20 (K 7210) | §7.1 (epochs per generation) |
| | | T2: a second seed of the 407-wide arm (`fb38-new407-s1`), against both arms (K 7211) | §7.3 |
| `train237.sh` (`train237.log`) | GPU training with the trainer of commit `88c7412` (worktree `../toguz-old237`), then fixed nodes | A second seed of the 237-wide arm (`fb38-control237-s1`), and an equal-parameter control (`fb38-control237-w344`, first layer 344, about the 407 net's size). Four matches, K 7230 to 7233. | §7.3 (seed variance; capacity vs features) |
| `bot.sh` (`bot-runner.log`, `bot.log`) | PlayStrategy | Two hours of rated matchmaking at 5+2 with the v1 engine, then `bot.done` | §7.6 (rated series, if any game is played) |
| `clock.sh`, then `clock2.sh` (`clock.log`) | under a clock, machine alone | `threads8-vs-1-gen20-movetime100` (K 7220) and `tb-on-vs-off-gen20-movetime100` (K 7221) on the champion. Then `book-diverse-gen20-movetime100` / `-movetime1000` (K 7222, 7223) from `book-diverse-300.txt` (300 in-book positions at plies 4 to 8 of the v1.1 book; the 1 s cell, `clock2.sh`, from `book-diverse-100-strat.txt`, every third line). | §7.4, §7.7 |

Changes of 2026-10-13:
- `train-par.sh` replaced `train.sh` and `train237.sh` (same cells and commands, a memory-aware order: the four-generation window of T1 is 14.3 GB memory-mapped and thrashed on the 15.3 GB machine, so the two 237-wide trainings ran in parallel on their shared window first).
- `firstmove.sh` replaced the one-ply `65`/`76` self-play (uninformative) with a rerun from every v1.1 book position at plies 4 to 6; it was not a valid test either (§7.7 of the draft). No further first-move test is planned.
- `bot.sh` ran 2 hours at 5+2 on 2026-10-13: 22 challenges, 0 games.

Also done there, but not in git:
- `references-verified.md`: the verified bibliography, also copied below.
- `training-hours.txt`: 49.1 GPU hours of training, summed from every net's `.train.json` by `training_hours.py`.

Commit the scripts and these two files with the records, so the queue is reproducible.

**What the training machine must commit or deposit** (the paper's Appendix A says these are not in git). Status 2026-10-13: branch `data-paper-queues-1` committed the nets of curve generations 2 to 18 and `fb38-control237`, both suites and the candidate pool, `fixed.sh`/`train.sh`/`train237.sh`/`bot.sh`/`clock.sh`, `book-diverse-300.txt`, `chain.log`, `training-hours.txt`, `training_hours.py`, and the finished cells (300 ms, 3 s, terminals, second suite and its disjoint re-run, `65`/`76`). The branch of 2026-10-13 (`docs-paper-int2`) commits the rest: the new nets (`fb38-new407-s1`, `fb38-control237-s1`, `fb38-control237-w344`, `fb311c-gen20-e12`), the logs and scripts (`train-par.sh`, `firstmove.sh`, `panel.log`, `bot.log`), the book-position files, and the results of the joint panel, the trainings, the first-move rerun and the PlayStrategy window. The clock cells and the panel check were committed afterwards.
- The networks that are not versioned: curve generations 2, 4, 6, 8, 12, 14, 16 and 18 (`fb311c-genN`), `fb38-control237`, and every new network of the queues (`fb38-new407-s1`, `fb38-control237-s1`, `fb38-control237-w344`, `fb311c-gen20-e12`), each with its `.train.json`. About 0.7 MB each: commit them, or deposit them with the archive.
- The queue scripts and logs of `experiments/batch/runs/paper-todo/` (`fixed.sh`, `train.sh`, `train237.sh`, `bot.sh`, `clock.sh` and their logs, `book-diverse-300.txt`) and `paper-curves/chain.log`.
- `training-hours.txt` (49.1 GPU hours) and `training_hours.py`, so Appendix D can cite the figure.
- The result JSONs and the log of the 300 ms and 3 s cells, and of every other finished cell.
- The second opening suite: `data/openings/kazakh-balanced-600-fb311c.txt` and the candidate pool `data/openings/kazakh-candidates-fb311c-gen10.txt` it was selected from (both are untracked until committed; `.gitignore` now has an exception for each). Without them the §6 and §7.3 second-suite results cannot be reproduced.
- The trainer commit of each arm of the input ablation (`88c7412` for the 237-wide arms, the current one for the 407-wide second seed).

### What each running result must show

Taken from `review-2.md`; the draft's `TODO(data)` slots are filled to these specifications.

1. **300 ms and 3 s cells.** Pentanomial, forfeits and the per-cell interval of each, and the pre-specified fit (slope per decade of time and the zero crossing, each with a 95 % interval, the residual chi-square). No statement about a crossover from a single cell.
2. **Input controls.** The seed-to-seed head-to-head of each arm (`fb38-new407` against `-s1`, `fb38-control237` against `-s1`); the cross-arm effect at the second seed reported next to the first, not pooled; 407 against the 344-unit control at 1,000 nodes (and at 100 ms only if a clock claim is made), with the control's cost per evaluation; the trainer commit per arm and a statement that loss and recipe are identical. The claim stands as written if the second-seed effect falls inside the first seed's interval and the seed spread is small next to +167.
3. **Core re-runs.** Name the binary (`bf1117f` for terminals). The terminal re-run is at 1,000 nodes, where the historical effect was smallest: say so. Report the 200-pair tablebase and threads re-runs as intervals; a null is given as an upper bound ("no effect above about X Elo"), not as "no effect".
4. **Second suite.** The overlap with the original suite (same 30,000 candidates), its signal-to-noise ratio, the difference between suites with its interval for both comparisons, and the caveat that the selector (generation 10) plays in the generation 10 to 20 comparison.
5. **Joint panel with the champion.** Either every pairing re-run on one binary at 1,000 and 8,000 nodes, or the binary mix stated plus one existing pairing re-run on the new binary as a check.
6. **Two-ply `65`/`76` matches.** White's per-game score from each first move with a bootstrap-over-pairs interval and a pre-stated decision rule; say the budget is 8,000 nodes, not "a long control".
7. **Book from 300 in-book positions.** Both controls with their pentanomials; how the 300 positions were drawn (uniform over the book's positions at those plies, or reach-weighted); the result framed as the practical value of precomputation at that control, not as book quality.
8. **12 epochs.** A one-generation result (it shows whether the lever exists, not what a 12-epoch campaign would gain), with the opening subset paired with its comparison point.
9. **PlayStrategy window.** Game count, time control and opponents' ratings whatever the outcome, and no rating claim beyond what the count supports.
10. **Multiplicity.** Add every new comparison to the family of the draft's Appendix H and recompute Holm's procedure.

### Decisions on the remaining items (Gonza and the coordinator, 2026-10-10)

- **The 41-million-parameter AlphaZero (Zhussupova 2026)** publishes no weights, so it gets no direct match. Retraining it would take 172 GPU hours, which is not worth it. The paper keeps one indirect comparison through the four-level mobile application, stated conditionally and as an anecdote, with the contrary evidence disclosed (their README links `kz.enu`, `playok.com` and `iggamecenter.com`, not `com.togyzqumalaq.mobile`); it is out of the abstract (§7.6, revision 2). Pending: a few games of the champion against the application's top level, transcribed by hand like the 2026-09-18 game, reported with W-D-L by colour, time per move, application version, device and a legality replay. Gonza plays them; 5 to 10 games would make the point solid. Asking Zhussupova which application, level and number of games she used would turn the assumption into a fact.
- **Zenodo.** Deposit the code, nets, suite, book and final training window right before submission, with Gonza's account, to get a DOI for Appendix A. It is not needed earlier.
- **PlayStrategy:** try the bot for a while (`bot.sh`), without spending resources if nobody plays.
- **Old code is not an excuse.** Removed options come back from git history. Each item is judged on its value to the paper:
  - *Worth doing:* the 237-wide arm's second seed and the equal-parameter control. Together they answer the reviewer's central objection, capacity against features (`train237.sh`).
  - *Declined, with the reason stated in the paper:*
    - Kozdatu ablation: a new campaign for a generality claim the paper does not need, so the claim is removed.
    - Re-running tree reuse, the solver and `c_base` on the champion: established techniques already measured with intervals, and `c_base` only shows above 180k simulations (about a day).
    - A binary hash per table: first declined on the ground that each record names its commit, which `review-2.md` showed false for several records. Revision 2 instead adds a binary-commit column to Appendix A ("unrecorded" where a log names none) and reconciles tag `v1.0` with the measured build `f7f3205`; a build field in every result JSON is a code change for later.

The verified bibliography (researcher, 2026-10-10, completed and re-checked against Crossref, PMLR and the sources in revision 2) now lives only in the draft's References. The fishtest claim is sourced from fishtest's own code: its default book is `UHO_Lichess_4852_v1.epd`.

# Plan: a paper on the engine and its training process

**Status 2026-10-10: revision 1 merged; the TEXT items of `docs/paper/review-2.md` are applied in the draft (`docs/paper/review-2-response.md`); the DATA items wait on the queues of the training machine.** The draft is `docs/paper/draft.md` (`docs/paper/README.md` explains how to build it). §"Revision 2" below lists every pending item, where it runs, what each result must show, and what was decided not to do.

Gonza, 2026-10-09: write up the model and the process for a serious
peer-reviewed venue, and keep every piece of data that needs. This plan
says what the paper would claim, what evidence already exists, what is
missing, and how the missing data is collected without slowing the v1
(roadmap, end state).

## Candidate venues

IEEE Transactions on Games; ICGA Journal; Entertainment Computing; a
Computers and Games / Advances in Computer Games conference paper. An arXiv
preprint first. Choice deferred until the v1 numbers exist.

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
| Negative results | 3.11 campaign preset −31.6; 3.15; 1.13 | §3 Closed, 1.13 |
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

Revision 1 is merged (`docs/paper/draft.md`, #87; the indirect external comparison, #88). It answers `docs/paper/review-1.md`, and every measurement it still lacks is marked `TODO(data)` in the draft. Gonza, 2026-10-10: **keep going until the paper is final**; do not stop at revision 2.

**How the next session picks this up.**
1. On the training machine, read the queue logs (table below) to see what has finished. Each finished cell leaves its JSON in `experiments/results/`.
2. Record what finished: log, `ELO.md` row, and the paper section named in the table.
3. Write revision 2 of `docs/paper/draft.md`, folding everything in.
4. Run a new critical review (`docs/paper/review-2.md`) and answer it, as revision 1 did.
5. Repeat until no `TODO(data)` remains, or each remaining one is declined in the text with its reason.

### Provisional figures (result files on the training machine, not yet in git)

Strength versus time, residual network `fb36-res3` against the champion `fb311c-gen20`. Balanced suite, 100 pairs, tablebases on both sides, machine alone. These figures fill Table 5 (§7.5) and settle roadmap §10 item 4.

| Time per move | Elo of the residual net | Result file |
| --- | --- | --- |
| 300 ms | +19.1 [−28.8, +67.8] | `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime300.json` |
| 3 s | +45.4 [+2.7, +89.5] | `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime3000.json` |

With the 100 ms (−19.4) and 1 s (+8.7) points already in the draft, no reading is drawn from the cells one by one: `review-2.md` showed that "from about 3 s the large one is better" rests on one 100-pair cell at z ≈ 2.05 and would not survive the paper's multiplicity rule. The draft (§7.5) fixes the analysis in advance: a weighted linear fit of Elo against log(time) over the four clock cells, with the slope and the zero crossing each with a 95 % interval. Commit both JSONs together with the log before the figures enter the paper, and do not put these provisional numbers in the draft until then.

### Queues left running on the training machine

The other session (2026-10-10, cut off) launched them as independent processes. They live in `experiments/batch/runs/paper-todo/` (not in git: scripts, logs and inputs). Each script skips a cell whose JSON already exists, so relaunching one resumes it. The dependency chain is:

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
| `clock.sh` (`clock.log`) | under a clock, machine alone | `threads8-vs-1-gen20-movetime100` (K 7220) and `tb-on-vs-off-gen20-movetime100` (K 7221) on the champion. Then `book-diverse-gen20-movetime100` / `-movetime1000` (K 7222, 7223) from `book-diverse-300.txt`: 300 in-book positions at plies 4 to 8 of the v1.1 book. | §7.4, §7.7 |

Also done there, but not in git:
- `references-verified.md`: the verified bibliography, also copied below.
- `training-hours.txt`: 49.1 GPU hours of training, summed from every net's `.train.json` by `training_hours.py`.

Commit the scripts and these two files with the records, so the queue is reproducible.

**What the training machine must commit or deposit** (the paper's Appendix A says these are not in git):
- The networks that are not versioned: curve generations 2, 4, 6, 8, 12, 14, 16 and 18 (`fb311c-genN`), `fb38-control237`, and every new network of the queues (`fb38-new407-s1`, `fb38-control237-s1`, `fb38-control237-w344`, `fb311c-gen20-e12`), each with its `.train.json`. About 0.7 MB each: commit them, or deposit them with the archive.
- The queue scripts and logs of `experiments/batch/runs/paper-todo/` (`fixed.sh`, `train.sh`, `train237.sh`, `bot.sh`, `clock.sh` and their logs, `book-diverse-300.txt`) and `paper-curves/chain.log`.
- `training-hours.txt` (49.1 GPU hours) and `training_hours.py`, so Appendix D can cite the figure.
- The result JSONs and the log of the 300 ms and 3 s cells, and of every other finished cell.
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

### Verified references (researcher, 2026-10-10)

These replace the `TODO(ref)` entries of the draft. Caveats are kept inline.

1. I. Danihelka, A. Guez, J. Schrittwieser, D. Silver, "Policy improvement by planning with Gumbel," ICLR 2022 (poster), OpenReview `bERaNdoegnO`. No DOI.
2. M. H. M. Winands, Y. Björnsson, J.-T. Saito, "Monte-Carlo Tree Search Solver," Computers and Games 2008, LNCS 5131, pp. 25-36, doi:10.1007/978-3-540-87608-3_3.
3. J. W. Romein, H. E. Bal, "Solving awari with parallel retrograde analysis," Computer 36(10):26-33, 2003, doi:10.1109/MC.2003.1236468.
4. G. Irving, J. Donkers, J. Uiterwijk, "Solving Kalah," ICGA Journal 23(3):139-147, 2000, doi:10.3233/ICG-2000-23303.
5. O. Neumann, C. Gros: "Scaling laws for a multi-agent reinforcement learning model," arXiv:2210.00849, 2022 (ICLR 2023 poster, probable); and "AlphaZero neural scaling and Zipf's law: a tale of board games and power laws," arXiv:2412.11979, 2024 (NeurIPS 2025 poster, unconfirmed).
6. D. J. Wu, "Accelerating self-play learning in Go," arXiv:1902.10565, 2019 (AAAI-20 RLG workshop). Its §4.2 covers the game-specific features: liberties, ladders, pass-alive, komi parity.
7. A. L. Jones, "Scaling scaling laws with board games," arXiv:2104.03113, 2021.
8. D. Silver et al., Science 362(6419):1140-1144, 2018, doi:10.1126/science.aar6404.
9. D. Silver et al., Nature 550(7676):354-359, 2017, doi:10.1038/nature24270.
10. D. Silver et al., Nature 529(7587):484-489, 2016, doi:10.1038/nature16961. The input features detail (Extended Data Table 2) is unverified.
11. D. Zhussupova, "Applying self-play reinforcement learning to Kazakh national board games: a case study on Togyzkumalak," JPCSIT 4(2):3-13, 2026, doi:10.26577/jpcsit4220261. Mismatch: the journal pages also list it as vol. 3 no. 4, 2025.
12. A. Wald, "Sequential tests of statistical hypotheses," Ann. Math. Statist. 16(2):117-186, 1945, doi:10.1214/aoms/1177731118.
13. Fishtest, `https://github.com/official-stockfish/fishtest`; M. Van den Bergh, "Normalized Elo," `http://hardy.uhasselt.be/Fishtest/normalized_elo.pdf` (pentanomial; fetch before printing).
14. Y. Nasu, "Efficiently updatable neural-network-based evaluation functions for computer shogi," Ziosoft Computer Shogi Club, 2018, `https://github.com/ynasu87/nnue/blob/master/docs/nnue.pdf`.
15. Leela Chess Zero, `https://lczero.org/` and `https://github.com/LeelaChessZero/lc0` (cite through its `CITATION.cff`).
16. S. Pohl, "UHO 2024 (Unbalanced Human Openings)," `https://www.sp-cc.de/uho_2024.htm`. No source was found that fishtest adopted UHO, so soften that claim in §3 and §6.

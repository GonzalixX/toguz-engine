# Audit of `draft.md` (revision 1 text, worktree `wt-rev2`, HEAD `e077299`): reproducibility and numerical accuracy

Audited 2026-10-10. Read-only except this file. Sources: `experiments/results/*.json` (`matches[0]`: `elo`, `elo_ci95`, `pairs`, W-D-L, `pentanomial`, `forfeits`, `config`), `experiments/log/*.md`, `experiments/*-campaign-kazakh.csv`, `experiments/ELO.md`, `experiments/paper/*`, net headers and `.train.json`, and the code where a claim is about the code.

## Summary

- **Records (Section 1).** Every file and glob named in Table A2 and in the "Other records used" paragraph exists. The two R16 "pending" JSONs (`2026-10-10-paper-time-…-movetime{300,3000}.json`) are absent, as expected for pending rows. One citation is broken: "A:R, solver record" (§7.4) has no number and no Table A2 row. R27, R29 and R30 are never cited as A:R*n*. Several cited figures come from records that Table A2 does not list (crowning logs, noise-floor log, the network review, `experiments/az-training.md`, `docs/roadmap.md`).
- **Numbers (Section 2).** About 230 numeric claims were checked. Almost all of them match their result JSON or log exactly, including all of Tables 1, 2 (also refit with `joint_rating.py`), 3, 4, 5, 6 (Wilson intervals recomputed), 7, Appendices B and E, the gate sums, the campaign hours and the parameter count (173,067 from the safetensors header and the `.train.json`; the 237-wide net has 129,547 parameters and the residual net 502,027; the draft states neither). There are **10 MISMATCH** rows and **2 UNSOURCED** rows; the important ones are listed below. No PENDING value has data yet.
- **Figures (Section 3).** `paper_figures.py` and `paper_stats.py` exist. Every input `paper_figures.py` reads is tracked in git. `paper_figures.py` runs offline in about 3 s, and the five regenerated SVGs are **identical** to the shipped ones once matplotlib's random ids and timestamps are normalised. `paper_stats.py --skip-selfplay` regenerates the compute tables. Its self-play half needs `data/archive/datasets/kazakh/`, which is not in git and not present here. Several captions do not match their figures (Fig. 1, 3 and 4).
- **Internal consistency (Section 4).** The most serious issue is that **caveat (b) of §7.1 is contradicted by the code**. `tk-arena-cli` truncates the suite to its first `--pairs` openings (`openings.truncate(pairs)`, `bins/tk-arena-cli/src/main.rs:332`), so every 300-pair row of Table 1 used the *same* first 300 openings, not a different subset per seed. Second, "champion" is used for `fb311c-gen10` (Table 6, §7.5 last sentence, the §6 re-scoring) and for `v35b-gen75` (§4, "300 champion games"). Third, the book that was measured (v1, 12,073 positions) is not the file that ships at `data/books/kazakh-fb311c-gen20.tkb` or in tag `v1.0`, which hold v1.1 (17,626 positions; SHA-256 checked against the journal).

### MISMATCH items

1. **Appendix C totals**: the draft gives "45 files, 769,000 games, 82,334,375 positions". The committed `experiments/paper/selfplay-stats.md` gives 50 files, 859,000 games, 93,000,467 positions (the old totals plus generations 16-20).
2. **Appendix D, arena line**: the draft gives "428 result files, 104.6 h". Regenerating at HEAD gives 441 files and 104.72 h (the 13 curve JSONs were added afterwards). The claim that the committed compute table is "stale", made in Appendix D and in Table A2 R29 (and in `docs/paper/README.md`), is itself out of date: the committed `compute.md` already has 170 generations, 47.6 h and 53.4 h. In the same way, `selfplay-stats.md` already contains generations 16-20, which README says are missing.
3. **External anchor, Wilson interval** (§7.6): the draft gives [0.925, 0.999] for 59-0-1 in 60 games. Recomputed Wilson 95 % on games: **[0.911, 0.997]**.
4. **Tree reuse at the clock** (Appendix F): the draft gives "+8.3 (about ±25)" and "+5.2 (about ±50)", copied from the log. The JSONs give **+8.3 [−5.0, +21.6]** (±13) and **+5.2 [−22.3, +32.7]** (±27) (`2026-09-27-reuse-vs-fresh-mt{100,1600}.json`).
5. **Gate sum of the v33 campaign** (§7.1, Appendix F): the draft says "about +204 over 30 generations". `v33-campaign-kazakh.csv` sums to **+183.1** over 30 generations and to +204.3 over the 29 accepted ones.
6. **Input-ablation control data** (§7.3 (ii)): the draft says the data was played by "generations (92 to 95)". The log says the files are `selfplay-v35b-gen92..95` but were "self-played by … generations 91-94".
7. **Earlier margin loss share** (§5.3): the draft gives "55 %". 55 % is the 2026-10-05 review's figure for the champion of the time. The 3.14 log measured `margin_share` **0.57** for the legacy loss. Both are sourced; they disagree.
8. **"A champion about 500 Elo stronger"** (§6): this is the 1.13 log's phrase for `fb311c-gen10`. The draft's own single-scale Table 2 puts `fb311c-gen10` at +297 to +373 over `v34-gen60`, the network that selected the suite.
9. **Spearman, older book against Shambayev** (§7.7): the draft gives +0.27, which ranks Shambayev's tied categories in an arbitrary order (`HUMAN_ORDER` in `paper_figures.py`). With tied ranks averaged it is **+0.40**; book against Shambayev changes only to +0.376.
10. **"Draws are only 2 to 6 % of games"** (§6): this holds for the median match (3.5 % over 398 result files), but matches the paper itself cites exceed it: residual vs champion at 1 s 9.5 %, `t8` vs `t1` at 100 ms 8.7 %, `fb311c-gen20` vs `gen10` 6.9 %, terminals 7.2 %, int8 7.1 %.

### UNSOURCED items

1. "We ran about 25 comparisons" (§6 (iii)): no enumeration exists. Counting Tables 3-5 and the input ablation gives 21 cells.
2. "Two of them [the open rules questions] would force redoing perft, tablebases, network and book" (§8 Limitations 5): there is no statement to this effect in `docs/rules-open-questions.md` or elsewhere.

---

## 1. Records (Table A2 and in-text citations)

### 1a. Problems first

| Item | Status | Detail |
| --- | --- | --- |
| "A:R, solver record" (§7.4 reading notes) | **CITED, NOT IN TABLE** | No number. The solver log `2026-09-24-mcts-solver-proven-wins` appears only in "Other records used". |
| R27 Campaign table, gate figures | **NEVER CITED** | `experiments/fb311c-campaign-kazakh.csv` exists. It is the source of Table 1's hours, the gate sums (§7.1, Appendix F), the 2.04-2.15 M positions and the best epoch (§5.3, §7.1). Those passages should cite A:R27. |
| R29 Compute | **NEVER CITED** | The file exists. The note "(stale; regenerate …)" is out of date: the committed file was regenerated at `1b5791a`. |
| R30 Self-play statistics | **NEVER CITED as A:R30** | Appendix C names the path directly. The file exists. |
| R16 pending rows | Expected absent | `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime{300,3000}.json` do not exist yet. |
| Numbering gaps | Note | R5-R15, R17-R20, R24, R25 are unused. This is harmless but looks like an artefact. |
| Records used but not listed | Note | Crowning decisions `2026-10-06-champion-fb311c-gen10`, `2026-10-09-champion-fb311c-gen20` (+197.9, +52.8). Noise floor `2026-09-18-phase7-blockA-validating-instrument` (±15.45 at 400 and ±12.61 at 600 pairs). Loss shares `docs/reviews/2026-10-05-network-and-training-review.md` (55 %, 1.5 %). `experiments/az-training.md` (+221.1). `docs/reviews/2026-09-20-engine-review.md` (`ab-nnue` 15-25× below speed). `docs/roadmap.md` 3.21 (2.85 against 2.68 µs, and 2.7 µs in §5.1). `docs/external-contenders.md` §8.1 (Zhussupova figures, §3). ADR 0023 (164,000 games, Appendix G). `docs/history/fase-3.md` (Bestemshi `s = 0..20`). `docs/cli.md` and `docs/history/fase-6.md` (5.75 GiB, 7.65 GiB). |
| Suite SHA-256 | Note | Appendix A gives `5b3866be...`, which matches every result file. It is the hash of the **CRLF** checkout. A Linux (LF) checkout hashes to `b23a2dd8…`. `.gitattributes` does not pin `*.txt` endings, so a reader on Linux will not reproduce the printed hash. |

### 1b. Existence check

| Ref | Cited at | Files | Exists |
| --- | --- | --- | --- |
| R1 | §2, §4 | ADR 0007 (addendum 2026-09-13 present), `docs/rules-kazakh.md`, `docs/rules-open-questions.md` | yes |
| R2 | §4 | `2026-10-05-roadmap-3.10-tablebase-reach.md` | yes |
| R3 | §5.1 | `2026-09-27-roadmap-3.8-step0-encoding-diagnostic.md` | yes |
| R4 | §7.3 | `2026-10-06-roadmap-3.8-move-features.md` | yes |
| R16 | §7.5 (x2) | `2026-09-28-roadmap-3.5-v35-and-size-screen`, `2026-10-07-roadmap-3.6-movetime1600`, `2026-10-09-roadmap-3.6-res3` | yes (the pending JSONs are absent) |
| R21 | §6 | `2026-09-28-roadmap-1.10-opening-suite`, `2026-10-08-roadmap-1.13-suite-rebalance` | yes |
| R22 | §7.2 | `2026-10-08-roadmap-1.11-panel` | yes |
| R23 | §7.6, §7.7 | `2026-10-07-roadmap-1.12-book-and-portrait` | yes |
| R26 | §7.1 | `2026-10-10-paper-curve-*-vs-fb38-new407-n1000.json` (13 files), `experiments/batch/runs/paper-curves/chain.sh` | yes, 13 of 13; `chain.sh` tracked |
| R27 | none | `experiments/fb311c-campaign-kazakh.csv` | yes |
| R28 | §5.5, §7.7 | `2026-10-10-book-fb311c-gen20`, `experiments/paper/book/` | yes |
| R29 | none | `experiments/paper/compute.md` | yes |
| R30 | none | `experiments/paper/selfplay-stats.md` | yes |
| R31 | §7.6 | `experiments/results/manual/2026-09-18_victoria-vs-togyzqumalaq-pro.md`, `.tkn`, `docs/external-contenders.md` §8.1-8.2 | yes |
| Other records (24 logs, int8 JSON) | Appendix A | all 24 `experiments/log/*.md` and `2026-10-09-3.21-int8-vs-f32-movetime100.json` | yes, all |
| Code and data | Appendix A | `python/plots/paper_figures.py`, `paper_stats.py`, `docs/paper/README.md`, `data/openings/kazakh-balanced-600.txt` (tracked), `data/books/kazakh-fb311c-gen20.tkb` (tracked), all Table A1 nets with `.train.json` (tracked), tag `v1.0` → `9b0e98c` (matches), `rust-toolchain.toml` 1.98.1 (matches), GPL-3.0-only (matches) | yes |

---

## 2. Numbers

Abbreviations: J = result JSON in `experiments/results/`, L = log in `experiments/log/`.

### 2a. MISMATCH and UNSOURCED

| Claim (section) | Draft | Source value | File | Status |
| --- | --- | --- | --- | --- |
| Self-play archive totals (App. C) | 45 files, 769,000 games, 82,334,375 positions | 50 files, 859,000 games, 93,000,467 positions | `experiments/paper/selfplay-stats.md` | **MISMATCH** |
| Arena compute (App. D) | 428 files, 104.6 h | 441 files, 104.72 h at HEAD (regenerated; committed file says 428 / 104.58) | `paper_stats.py --skip-selfplay` | **MISMATCH** (drift) |
| "committed compute table … stale" (App. D, R29) | stale | committed `compute.md` already shows 170 gens, 47.6 h and 53.4 h | `experiments/paper/compute.md` | **MISMATCH** |
| External anchor Wilson (§7.6) | [0.925, 0.999] | [0.911, 0.997] for 59-0-1 of 60 | computed | **MISMATCH** |
| Tree reuse 100 ms (App. F) | +8.3 (about ±25) | +8.3 [−5.0, +21.6] | J `2026-09-27-reuse-vs-fresh-mt100` (the log has "≈±25") | **MISMATCH** |
| Tree reuse 1.6 s (App. F) | +5.2 (about ±50) | +5.2 [−22.3, +32.7] | J `2026-09-27-reuse-vs-fresh-mt1600` (the log has "≈±50") | **MISMATCH** |
| v33 gate sum (§7.1, App. F) | about +204 over 30 generations | +183.1 over 30; +204.3 over the 29 accepted | `experiments/v33-campaign-kazakh.csv` | **MISMATCH** (wording) |
| Control-arm data generations (§7.3) | played by generations 92 to 95 | played by gens 91-94 (files named 92..95) | L `2026-10-06-roadmap-3.8-move-features` | **MISMATCH** |
| Legacy margin share (§5.3) | 55 % (value 1.5 %) | review: 55 % / 1.5 %; 3.14 log: 0.57 | `docs/reviews/2026-10-05-network-and-training-review.md`, L 3.14 | **MISMATCH** (two sources disagree) |
| Champion "about 500 Elo stronger" than the suite selector (§6) | ≈500 | `fb311c-gen10` over `v34-gen60`: +297 to +373 (Table 2) | L 1.11 vs L 1.13 | **MISMATCH** |
| Spearman older book vs Shambayev (§7.7) | +0.27 | +0.27 with arbitrary order inside Shambayev's categories; +0.40 with tied ranks | computed | **MISMATCH** (method) |
| Draw rate (§6) | 2 to 6 % | median 3.5 %; cited matches reach 6.9-9.5 % | J (398 files) | **MISMATCH** (soft) |
| "about 25 comparisons" (§6) | ~25 | no list; 21 cells in Tables 3-5 and §7.3 | none | **UNSOURCED** |
| Two rules questions force redoing perft/TB/net/book (§8) | two | not stated in any record | `docs/rules-open-questions.md` | **UNSOURCED** |

### 2b. MATCH (by section)

| Claim | Draft | Source | Status |
| --- | --- | --- | --- |
| **Abstract** perft depth, TB `s ≤ 7`, 173,067 params | as stated | ADR 0007; `fb311c-gen20.safetensors` header and `.train.json` `num_parameters` = 173,067 (407·256+256 + 256·256+256 + 9·256+9 + 2·(256+1)) | MATCH |
| Input gain at 100 ms | +182.8 [+162.0, +205.0] | J `2026-10-05-fb-3.8-new407-vs-control237-movetime100` | MATCH |
| 77.6 % of 30,000 with \|v\| > 0.4 | 23,275 | L 1.10 | MATCH |
| SNR factor | 1.59 | 3.70 / 2.33 = 1.588 | MATCH |
| Curve +80 (gen 2 → 20), champion +153 [+124, +185] | | J curve: 153.4 − 73.5 = 79.9; +153.4 [+124.3, +184.8] | MATCH |
| Zhussupova 41 M params, 30 blocks, 172 GPU h, levels 1-3, level 4 | | `docs/external-contenders.md` §8.1 (41,100,362) | MATCH |
| **§2** pit 1 first move `19`, eight of nine first moves capture 10 | | rules; book: `19` is the only non-capturing first move | MATCH |
| Eight of nine rules questions open | 8 / 9 | Q3 closed, Q5 half-closed (ADR 0023), Q1, Q2, Q4, Q6-Q9 open | MATCH (note: none has a federation ruling; Q3 and Q5 were closed by ADRs) |
| **§4** Position 33 bytes | | ADR 0003 | MATCH |
| Perft depths 1-11, 14,811,651,049 | App. B | ADR 0007 addendum 2026-09-13 | MATCH (all 11) |
| 1,391 eleven-ply games, 4 with 88:10 | | ADR 0007 addendum | MATCH |
| TB 5.75 GiB disk, 7.65 GiB RAM | | `docs/cli.md`, `docs/history/fase-6.md` | MATCH |
| TB reach 45 / 32,349 (0.14 %), 300 games, kazans ≥ 155 | | L 3.10 | MATCH (but see 4: "champion" was `v35b-gen75`) |
| **§5.1** base 200 = 18 × 10 + 2 × 9 + 2; move 9 × 23 | | `crates/tk-nnue/src/az_encoding.rs` (`PIT_FEATURES`, `MOVE_FEATURES = 18 + 5`) | MATCH |
| Diagnostic 187,584 records; top-1 0.479 / 0.777; loss 1.441 / 1.008 | | L 3.8 step 0 | MATCH |
| MLP 407 → 256 → 256, 3 heads | | safetensors shapes | MATCH |
| Forward pass ≈2.7 µs at batch 1 | | `docs/roadmap.md` 3.21: f32 2.68 µs | MATCH |
| **§5.2** `c_visit = 50`, `c_scale = 1`, `c_puct = 1.5`, `c_base = 2000` | | `crates/tk-agents/src/az.rs` consts; L 1.3 ("c_scale falsified both directions") | MATCH |
| Schedule at 128 sims adds ≈0.06 | | ln(2129/2000) = 0.0625 | MATCH |
| Self-play uses constant coefficient | | `bins/tk-selfplay` `c_base: None` | MATCH |
| Tree cap 1 GiB | | `tree_mb` default 1024 | MATCH |
| **§5.3** 18,000 games, 128 sims, 4 random plies, temperature 1 to ply 12 | | `experiments/fb311c-campaign-config.json` | MATCH |
| 2.04-2.15 M positions per gen; window 8.2-8.5 M | | campaign CSV: 2,042,749-2,149,064; 8,228,144-8,541,732 | MATCH |
| AdamW 0.01, batch 1,024, lr 3e-4 cosine, EMA 0.9995, 6 epochs, 10 % val, warm start from previous gen | | `fb311c-gen20.train.json` | MATCH |
| Loss shares 90.6 / 3.2 / 6.2 % (gen 20) | | `.train.json` val `policy_share` 0.9059, `value_share` 0.0318, `margin_share` 0.0623 | MATCH |
| Gate 1,000 nodes, 100-600 pairs, `elo0 = −20`, `elo1 = 0` | | config JSON; gate JSONs | MATCH (but see 4: v33 and v34 gated on random 8-ply) |
| Gate accepted 79 / 80 (29 / 30, 30 / 30, 20 / 20) | | v33, v34, fb311c CSVs | MATCH |
| **§5.4** eight feature families, Texel | | `crates/tk-eval/src/weights.rs` (kazan, row_stones, tuzdik_pit, parity, mobility, atsyrau, transit, big_pit) | MATCH |
| `ab-nnue` 15-25× below reachable speed | | `docs/reviews/2026-09-20-engine-review.md:69` | MATCH |
| **§5.5** 1 M nodes, τ = 0.05, reach 1e-4, waves of 64, 4 h, 12,073; +2 h, 17,626 | | L book; ADR 0018 (`--wave` default 64) | MATCH |
| **§6** Hardware (8845HS, 15.3 GB, RTX 4060 8 GB) | | `compute.md` machine line | MATCH |
| Interval formula | | recomputing the book check from its journal gives [+204.8, +403.8] exactly | MATCH |
| Noise floor ±15 at 400, ±13 at 600 | | L phase7-blockA: ±15.45, ±12.61 | MATCH |
| Suite table: three rows (Elo, CI, width, middle cell, ratio) | | L 1.10 and J `2026-09-28-suite-{random,balanced,moderate}-v34-vs-v33-n1000` | MATCH (all 15 cells) |
| 6-10 plies, 20,000 nodes, 1,488 \|v\| ≤ 0.10 | | L 1.10; `tk-tools` `--min-plies` 6, `--max-plies` 10 | MATCH |
| 2.5× pairs | | 1.59² = 2.53 | MATCH |
| Re-scoring 2.73 → 2.85 (+4.4 %), none above 0.9 | | L 1.13; J `2026-10-08-suite-{old,new}` | MATCH |
| Screen +18.0, decision −2.3 [−13.8, +9.1] | | J `fase7-B2-normaliseq`, `fase7-E3-normaliseq` | MATCH (note: different nets and controls, see 4) |
| +190.8 in 32 pairs; +46.6 [−16.8, +113.3] in 60 | | J `az-gen13-vs-abnnue`, `playoff-az-gen13-vs-abnnue` | MATCH |
| Bonferroni 0.002, retained / lost lists | | z from the reported CIs (crit 3.09): retained items z ≥ 3.16; terminals 3.03, margin 2.85, EMA 2.61, 750k 2.77 lost | MATCH (incomplete: 128 vs 64, 1 s threads and residual 100 ms are also "lost" but not named) |
| **Table 1** all 13 rows (Elo, CI) | | J `2026-10-10-paper-curve-*` | MATCH (13 / 13) |
| Table 1 cumulative hours (0.28 … 8.37) | | cumulative `segundos`, campaign CSV | MATCH (10 / 10) |
| Curve: 300 pairs, 1,000 nodes, suite, no TB, 0 forfeits; seeds K = 7001..7013 | | J config; `chain.sh` | MATCH |
| Gen 10 → 20 on curve +47.8 vs decision +52.8 [+35.9, +70.0] | | J `2026-10-09-champion-fb311c-gen20-vs-fb311c-gen10-movetime100` | MATCH |
| Gen 10 over seed +105.6 vs +92.5 (panel) | | L 1.11 gap table | MATCH |
| Gate sums +285.6 / +54.1; factor 2.7 | | CSV: 285.60, 54.07; 285.6 / 105.6 = 2.70 | MATCH |
| Best epoch 6 of 6 in all 20 gens | | CSV `best_epoch` | MATCH |
| v34 gate sum ≈ +294 vs +76.5 | | CSV 293.6 | MATCH |
| **Table 2** all 26 cells; pairs 600 / 300 / 150 / 50 | | L 1.11; refit with `joint_rating.py --anchor v34-gen60` over `2026-10-05-panel-*.json`: identical | MATCH (refit also prints off-lineage 64k rows, e.g. seed net +219.9, which the draft shows as "−") |
| Lead over C: +187, +202, +242, +238 | | L 1.11 | MATCH |
| **§7.3** +167.3 [+145.9, +190.0]; +182.8 [+162.0, +205.0] | | J `2026-10-05-fb-3.8-new407-vs-control237-*` | MATCH |
| Validation 0.666 / 0.636, 0.103 / 0.112, 8.33 / 8.73 | | L 3.8 | MATCH |
| 407 arm data played by `v35b-gen75` | | L 3.8 | MATCH |
| Step C → gen 10: +197.9 [+177.1, +220.0] | | J `2026-10-06-champion-fb311c-gen10-vs-v35c-gen115-movetime100` | MATCH |
| **Table 3** terminals +22.0 [+7.8, +36.3]; +13.9 [−0.1, +27.9] | | J `2026-10-07-terminal-result-vs-margin-{movetime100,n1000}` | MATCH |
| `c_base` +68.0 [+32.7, +104.8] (150 p); +59.6 [+18.4, +102.6] (100 p) | | J `2026-10-05-fb-4.7-cbase2000-vs-const-n{180k,750k}` | MATCH |
| Tree reuse +15.9 [+6.1, +25.8], 8,600 nodes, 600 p, random 8-ply, TB | | J `2026-09-27-reuse-vs-fresh-n8600` (net `v34-gen60`) | MATCH |
| Threads +120.1 [+89.4, +152.6] (200 p); +65.0 [+23.8, +108.1] (100 p, 81 reconstructed) | | J `2026-10-05-fb-4.3-t8-vs-t1-movetime100`; L 4.3 | MATCH |
| Solver +4.6 [−0.9, +10.2], 2,000 nodes, 150 pairs; 679 in 134 / 200; 648 in 113 | | L solver | MATCH |
| TB +22.6 [−1.3, +46.7] (200 p); −1.7 [−25.6, +22.1] (100 p) | | J `2026-10-05-fb-1.12-portrait-movetime{100,1000}` | MATCH |
| **Table 4** value mix +26.1 [+12.1, +40.2] | | J `2026-09-26-roadmap-3.1-stage2-v31mix075-vs-champion` | MATCH |
| Warm start +76.5 [+63.4, +89.8] | | J `2026-09-27-v34-gen60-vs-v33-gen30-mt100` | MATCH |
| Margin loss +18.3 [+5.7, +30.9], 1,200 pairs, extended | | L 3.14 (combined) | MATCH |
| EMA +14.5 [+3.6, +25.4] | | J `2026-09-27-ema-vs-raw-n1000` | MATCH |
| 128 vs 64 sims +14.8 [+2.8, +26.8] | | J `2026-09-27-v35b-gen65-vs-v35a-gen65-n1000` | MATCH |
| Mask −0.6 [−16.7, +15.5] | | J `2026-10-05-fb-3.18-mask-vs-base-n1000` | MATCH |
| **Table 5** +98.4 [+79.7, +117.7] (600); −19.4 [−36.9, −2.0] (600); +8.7 [−14.6, +32.0] (300) | | J `2026-10-09-3.6-fb36-res3-vs-fb311c-gen20-*` | MATCH |
| Residual ≈2.4× cost per node; 256 stem + 3 blocks | | L 3.6 res3 | MATCH |
| 237 family: +43.7, −10.4, +8.7 (1.6 s), 512 × 512 +37.8, −26.7 | | J `2026-09-28-v36-*`, `res3/mlp512-vs-mlp256-mt100`, `2026-10-05-fb-3.6-res3-vs-mlp256-movetime1600` | MATCH (100 ms and 1.6 s rows are on the suite, only the 1,000-node rows on random 8-ply) |
| **Table 6** six cells: score, Wilson CI, W-D-L | | L 1.12 and J `2026-10-05-fb-1.12-portrait-*`; Wilson recomputed | MATCH (all 6; but see 4: the net is `fb311c-gen10`) |
| `uct` / greedy / random 399-1-0 or 400-0-0 | | L 1.12 | MATCH |
| 7 timeout forfeits at 5 s | | L 1.12 | MATCH |
| Anchor 4,800 steps; classical 399 / 400; 59-0-1 in 30 pairs | | L criterion5; J `2026-09-18_fase6-cierre-ancla-externa` | MATCH |
| App game 2026-09-18, White, 91-71, 135 plies, 10 s, book, no TB, `az-gen7` | | R31 record | MATCH |
| Eight crownings older | | App. E rows after `az-gen7`: 8 | MATCH |
| **§7.7** +285.2 [+204.8, +403.8], score 0.838, 37 pairs | | L book; recomputed from the journal's first 37 pairs: +285.3, same CI | MATCH (the journal holds 39 complete pairs: 0.833, +279.6 [+201.7, +391.9]) |
| Old book −292.9 [−339.3, −253.8], 200 pairs | | J `2026-10-05-fb-1.12-book-vs-nobook-movetime100` | MATCH |
| **Table 7** 9 × 2 values and ranks | | `experiments/paper/book/fb311c-gen20{,-v1.1}.jsonl` root (identical), L book | MATCH |
| Spearman +0.53, +0.38 | | computed | MATCH |
| 65 over 76 by 0.32; 98 only good reply; others −0.44 to −0.95 | | 0.116 + 0.206 = 0.322; L book | MATCH |
| Coverage 9,858 / 12,073 under 65; 32 under 76; 73 pairs ≥ 33 | | L book | MATCH |
| Critical Spearman value ≈0.68 (n = 9) | | standard tables 0.683-0.700 | MATCH |
| **App. C** gens 10-15 rows (8 columns × 6) | | `selfplay-stats.md` | MATCH (48 / 48) |
| Gens 16-20: white 67.2-68.2 %, draws 2.5-2.9 %, length 122.0-123.4 | | `selfplay-stats.md` | MATCH |
| Early draws 5.1-5.7 %; Black 0.920 | | `selfplay-az-v2/v3`, `selfplay-az-gen14` | MATCH |
| **App. D** all 9 campaign rows; totals 170, 47.6, 53.4, 2,820,000, 329,313,712 | | `compute.md` (committed and regenerated) | MATCH |
| 25-30 min per generation from gen 4 | | CSV: 24.6-30.6 min | MATCH |
| **App. E** all 9 rows (Elo, CI, protocol) and gen 20 pentanomial | | J crowning files (see 2b above; `fase5-paso7-az-vs-abnnue`, `fase7-E1-gen6-vs-gen7`, `v33-gen30-vs-v31`, `v35b-gen75-vs-v34-gen60-mt100-tb`, `champion-v35c-…`) | MATCH |
| **App. F** gate list (20 values), rounding note 285.8 / 54.2 | | CSV (18.65 printed as 18.7) | MATCH |
| `c_base` sweep +41.9, −2.6, −9.8 | | J `2026-09-28-puct-cbase2000-n{64000,1000,8000}` | MATCH |
| Native vs ONNX +22.0, +52.5 | | J `2026-09-26-roadmap-2.1-native-vs-ort-*` | MATCH |
| +221.1 [+124.6, +364.1] in 24 pairs; null ±91 | | `experiments/az-training.md` (+34 = 7 − 7); ADR 0019 | MATCH |
| `ab-nnue` over `ab-classic` +194.3 | | J `2026-09-16_paso7-ab-nnue-vs-ab-classic-confirmacion` | MATCH |
| TB other cells −6.9 (6 forfeits), +16.5, +6.5 | | J portrait-5000, `fase6-paso3e-*` | MATCH (the last two are SPRT runs, not marked) |
| Node doubling +42.5, +53.7, +28.7, −13.9; 40 / 50 split | | J `az-node-scaling_N{100,400,1600,6400}` (signs flipped correctly) | MATCH |
| int8 −7.2 [−22.6, +8.1]; 2.85 vs 2.68 µs | | J 3.21; `docs/roadmap.md:292` | MATCH |
| Preset −31.6, −4.6; late-keep +0.6 | | J `2026-10-05/06-fb-3.11-*`, `fb-3.15-latekeep` | MATCH |
| `c_puct` grid, 4.0 −74.3 [−108.4, −41.5] | | L 1.3 | MATCH (SPRT screen, not marked) |
| **App. G** 7 of ≈164,000 at cap; Bestemshi `s = 0..20`, 21 / 51 layers | | ADR 0023; `docs/history/fase-3.md` | MATCH |
| **App. A** seeds `20260918 + gen × 7919`; tag `v1.0` = `9b0e98c` | | campaign config; `git rev-parse v1.0^{commit}` | MATCH |

### 2c. PENDING (`TODO(data)`)

Table 3 re-run column (6 rows), Table 5 300 ms and 3 s, the second suite, the second input seed and capacity control, the champion in the panel, the champion's node doubling, epochs per generation, the book from diverse positions, the 65 / 76 two-ply match, tuzdik statistics, GPU hours, tablebase generation time, the binary hash per table, the DOI archive, and the champion against the application. None of these has data in the repository yet.

---

## 3. Figures

| Item | Finding |
| --- | --- |
| **Fig. 1 caption vs figure** | **MISMATCH.** The caption says "The worked example is White's move `76`". `fig_board()` draws only a schematic: pits, numbering, kazans and the sowing arrow. There is no `76` example. |
| **Fig. 3 caption vs figure** | **MISMATCH (pending).** The caption lists 300 ms and 3 s. The figure has only the 1,000-node, 100 ms and 1,000 ms points, because the two `paper-time` JSONs do not exist yet. |
| **Fig. 4 vs §7.4 text** | **MISMATCH.** The text says Fig. 4 shows "both blocks" of Tables 3 and 4. The figure has 13 rows grouped by fixed nodes vs clock, not by core vs historical block. It **omits** the solver, tablebases, terminals at 1,000 nodes, the mixed value target, warm start, 128 vs 64 sims and the policy mask. It **adds** rows that are in neither table: the input (both controls), the campaign preset, the int8 trunk and the residual net at 100 ms. |
| `paper_figures.py`, `paper_stats.py` | Both exist. `paper_figures.py --help` takes only `--out`. |
| `paper_figures.py` inputs | 13 curve JSONs; `2026-10-09-3.6-fb36-res3-vs-fb311c-gen20-{n1000,movetime100,movetime1000}.json`; the optional `2026-10-10-paper-time-…-movetime{300,3000}.json` (absent, pending); 10 ablation JSONs; `experiments/paper/book/fb311c-gen20-v1.1.jsonl` and `analysis.txt`. **All present ones are tracked in git.** Two ablation values are hard-coded literals (margin loss 1,200-pair combined; threads at 1 s), each traced to its log. |
| `paper_stats.py` inputs | Campaign CSVs, `experiments/results/*.json`, `experiments/batch/runs/*/*/machine.json` (tracked), and for self-play **`data/archive/datasets/kazakh/*.tksp` — not in git and absent here**, so Appendix C cannot be regenerated from a clone. |
| Regeneration | `uv run python paper_figures.py --out <scratch>` ran offline in 3.5 s. **All five SVGs are textually identical** to `docs/paper/figures/*.svg` after normalising matplotlib ids and `<dc:date>`. The figures are reproducible and agree with the JSONs. PDFs were not compared byte for byte; they come from the same figure objects. `paper_stats.py --skip-selfplay --out-dir <scratch>` reproduces the committed `compute.csv` and `compute.md` except the 2026-10 measurement row (152 files and 59.50 h against 139 and 59.36 h: the 13 curve JSONs). |
| Fig. 5 data | It is read from the v1.1 dump. The root values are identical to the v1 dump and to Table 7. The human order inside Shambayev's tied categories is arbitrary (`HUMAN_ORDER`), and Fig. 5's "human *k*" labels and the Spearman values depend on it (see 2a). |
| Fig. 2 | The points and the three reference bands equal Table 1. The top axis "cumulative self-play games" assumes 18,000 games per generation, which matches the config. |
| Side effect | `uv run` created `python/plots/.venv` (gitignored). It was removed after the run. Nothing under `docs/paper/figures` was written. |

---

## 4. Internal consistency

| Issue | Where | Detail |
| --- | --- | --- |
| **Caveat (b) contradicted by the code** | §7.1 caveat (b) | "Each row used a different seed and therefore a different 300-pair subset of the 600 suite openings." `tk-arena-cli` does `openings.truncate(pairs)` (`bins/tk-arena-cli/src/main.rs:332`; the same at `f7f3205` and `952a23f`), and pair *i* plays `openings[i]`. Every Table 1 row therefore played the **same first 300 openings**; the seed changes only the agents' randomness. The rows are positively correlated through the openings, so the `sqrt(2)` statement is wrong in its premise. The same applies to every suite match with fewer than 600 pairs (panel 300 / 150 / 50, Table 5, Table 6). |
| "Champion" = `fb311c-gen10` | Table 6 and its lead-in ("The champion (tablebases, no book)") | All six cells are the 1.12 portrait of **`fb311c-gen10`** (generation-10 net), on the pre-#58 binary `952a23f`, not `fb311c-gen20`. §7.7 calls the same run's book cell the "champion's predecessor", which contradicts Table 6. |
| "Champion" = `fb311c-gen10` | §7.5 last sentence | "The joint panel of Section 7.2 shows that the champion's lead … does not shrink." The panel has the generation-10 net, and §7.2 itself says "the champion is not in it". |
| "Champion" = `fb311c-gen10` | §6 suite re-scoring | "re-scoring it with a champion about 500 Elo stronger": the net is `fb311c-gen10`, and Table 2 makes it +297 to +373 over the selector `v34-gen60`, not about 500. |
| "Champion" = `v35b-gen75` | §4 | "in 300 champion games": the reach study used `v35b-gen75` (previous champion B), at 128 nodes, argmax after 4 random plies, not the champion of Table A1. |
| "Early" naming | §7.6, App. E, Table A1 | Table A1 has "Early networks 1, 2, 3" = `az-p7-gen6`, `v31-mix075`, `v33-gen30`. App. E row 1 "Early (237)", row 2's "against: early", and §7.6's "the 237-wide network that opens Appendix E" all mean `az-gen7`, which A1 calls "Early network that played the application". §6 also calls `az-gen13` "an early campaign network". |
| App. E header vs row 1 | App. E | "Each network was crowned by a fixed-N decision" against row 1, which is "SPRT, 200 pairs … (screen)". §7.6's "each crowning a fixed-N win" is still true for the 8 crownings counted. |
| Gate protocol | §5.3 | The gate is described "on the balanced suite", and the 79 / 80 count includes v33 and v34, whose gates ran on **random 8-ply openings** (`opening_plies: 8`, no `openings_file`). The count also omits the other gated campaigns (v35a 5 / 5, v35b 35 / 35, v35c 20 / 20, fb311t 10 / 10, az-p7 5 / 8). |
| Cross-protocol comparison | §7.1, App. F | Gate sums (1,000 nodes, SPRT) are set against "+24.4 and +76.5", which are `movetime=100`, random 8-ply decisions. The draft says elsewhere that figures from different protocols are never compared. |
| Screen vs decision pair | §6, App. F | "+18.0 at screening, −2.3 at decision" uses different networks and controls: `az-gen7` at 1,000 nodes (SPRT), then `az-p7-gen6` at 100 ms. "Sign reversal" is a stronger claim than the record supports. |
| "We did not measure" later-generation strength | §7.3 (ii) | A record exists: `v35b-gen95` vs `v35b-gen75` +18.3 [−0.2, +36.8], 1,000 nodes, suite, 600 pairs (`2026-09-28-v35b-gen95-vs-v35b-gen75-n1000-suite.json`). |
| Book measured ≠ book shipped | §5.5, §7.7, App. A | The +285.2 check's journal records book SHA-256 `fd48d81d…` = v1 (commit `597cfc1`, 12,073 positions). `data/books/kazakh-fb311c-gen20.tkb` at HEAD and at tag `v1.0` is `511c5469…` = v1.1 (17,626 positions, 135,152 entries). Appendix A should name the v1 commit for the measured book. |
| Unmarked sequential figures | App. F | `c_puct` grid (SPRT, 95-200 pairs) and TB cells +16.5 / +6.5 (SPRT) are not marked "(screen)", contrary to §6's convention. |
| Draws 2-6 % vs cited matches | §6 | See 2a. |
| Version label | header | The header says "revision 1" in the rev-2 worktree. `docs/paper/README.md` section numbers (7.1 joint rating, 7.2 ablations, 7.5 curve, …) no longer match the draft's sections, and its "Known staleness" paragraph is out of date (see 2a). |
| Panel regeneration | §7.2, README | The README's `joint_rating.py` command over `2026-10-05-panel-*.json` also fits off-lineage 64k matches (seed net +219.9, early nets) that the log says stay "out of the rating". The lineage cells are unchanged, but a reader re-running it gets extra 64k rows that Table 2 shows as "−". |

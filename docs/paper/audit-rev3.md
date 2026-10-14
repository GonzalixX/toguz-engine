# Audit of `draft.md` (revision 2 data integration, 2026-10-13/14): numerical accuracy

Audited 2026-10-14. Worktree `toguz-rev3`, HEAD `215fb40`. Read-only except this file. Scope: numbers added or changed by revision 2's data integration in §6 (second suite, Holm paragraph), §7.1 (12 epochs), §7.2 (panel, Table 2, panel check), §7.3 (Table 2b), §7.4 (Table 3 re-runs), §7.5 (Table 5, weighted fit, Table 5b), §7.6 (PlayStrategy, R36), §7.7 (book cells), Appendices A (R31-R37, seeds), C (tuzdik), D (tablebase timing, GPU hours), F, H. Sources: `experiments/results/*.json` (`matches[0]`: `elo`, `elo_ci95`, `pairs`, W-D-L, `pentanomial`, `forfeits`; `config.seed`, `time_control`, `threads`, agents, openings file), the logs named in the task, `experiments/paper/tuzdik-fb311c/selfplay-stats.md`, `experiments/batch/runs/paper-final/tbgen-time.log`, `experiments/playstrategy-games.md`. Recomputations (weighted fit, Fieller, Holm, SNR, difference intervals) were done independently in Python from the JSON values and, where the draft says so, from the printed intervals.

Convention: "checks" means the stated value equals the source to the printed precision. A discrepancy row gives location, stated value, correct value and source.

## Summary

- **Result files.** Every revision 2 match figure in the draft matches its JSON exactly: the 27 non-curve `2026-10-1[03]-paper-*` files, the 20 champion panel pairings and the older twins used for comparison, covering Elo, interval, pentanomial, W-D-L, pair count, forfeits, seed block, control and arena threads. That includes Tables 2b, 3 (re-run column), 5 and 5b, the second-suite and disjoint cells, the 12-epoch screen, the panel check and its older twin, the book cells and the champion's 20 panel pairings. All 27 cells of Table 2 match `2026-10-13-panel-with-gen20.md`, and the 512,000-node column matches `2026-10-05-panel.md`.
- **Recomputations.** I recomputed the weighted Elo-vs-log10(time) fit independently: slope +35.22 [+11.53, +58.92], z 2.914, p 0.0036, intercept +16.30, fitted values, chi-square 1.464 (p 0.481), standardised residuals, crossing 344.5 ms, delta-method interval 147.9-802.5 ms, Fieller interval 125.1-1250.1 ms. Every printed fit number checks. I also recomputed Holm over the 49 rows of Table H1. All z, p and thresholds check, 21 survive, m = 46 gives 18 survivors and m = 26 gives 0.030 and 0.036. The one exception is the slope row's adjusted p (below). The suite overlap (202), the disjoint subset (398), the book-population counts and the first-move bootstrap (from the `.tkn` files of the main checkout) all check.
- **10 discrepancies.** 5 matter, 5 are minor. None changes a conclusion, an Elo figure, an interval or a Holm verdict.

### Discrepancies that matter

1. **§6, draw rate "up to 9.5 % in the matches reported here".** The new Table 5 cells exceed it: 300 ms 21/200 = **10.5 %**, 3 s 20/200 = 10.0 %. It should read "up to about 10.5 %".
2. **Appendix C, "The median creation ply is 11 for White and 16 to 18 for Black".** Two sentences earlier, the same paragraph defines the tabulated ply as creation ply + 1. The median *creation* plies are therefore **10 and 15-17**; 11 and 16-18 are the first-visible plies. The final-data log §3 states this correctly.
3. **Appendix A, "of 444 result files … one contains a `commit` key".** This is stale: HEAD has **491** `.json` files (488 match results), still with one `commit` key.
4. **Appendix A, "a build commit will be written into every result file from now on".** None of the 47 result files added since then (all revision 2 cells) has one. The sentence is contradicted by the paper's own new data.
5. **Appendix D, arena line ("428 result files, 104.6 h …; … 441 files and 104.7 h").** This is stale after revision 2: 488 match files and about 115 h of summed `elapsed_s` (my own sum).

### Minor discrepancies

6. **§6, disjoint SNR "4.04 scaled to 600 pairs".** Scaling the unrounded 3.284 by sqrt(600/398) gives **4.03**; 4.04 comes from the rounded 3.29.
7. **Table H1 rank 25 (time-fit slope), adjusted p 0.0904.** It should be **0.0901** from the printed interval (0.0892 from the unrounded fit). The text's "0.090" is fine.
8. **§7.6 R36, "with its older book".** The book was `az-gen7`'s, not early network 1's. Appendix A R36 says so correctly.
9. **Appendix D, "6,179,408,708 bytes (5.75 GiB)".** That is 5.755 GiB, which rounds to **5.76**.
10. **§8 (outside the listed sections), "the 407 network's extra 33 % of parameters".** 173,067 / 129,547 = 1.336, so it is **34 %**.

### Notes (not counted)

- **§7.1, 12-epoch losses.** The draft quotes the non-EMA validation losses (1.2255 vs 1.2260). §5.3 exports and selects on the EMA network, whose losses are 1.2252 vs 1.2255.
- **Rounding in derived figures.** The §7.2 panel-check difference (-3.9, -34.4 to +26.6) and the §6 disjoint difference interval (-25.4 to +44.0) were computed from the printed (rounded) values. The unrounded results are -3.81 (-34.3 to +26.7) and -25.5 to +44.1. Either is defensible.
- **Log-only figures.** The 148-network GPU-hour total and the "3 to 6 positions" near-best subtree come only from the logs. I re-derived the GPU-hour increment of the four new networks from their `.train.json` files: 3.715 h, which gives 52.86 h.
- **The R36 game used the ONNX export** of `az-p7-gen6`, not the native inference. The draft does not say this.

---

## 1. Result files of the revision 2 cells (all values against `matches[0]`)

Seeds are `config.seed / 1,048,576`. All files listed have 0 forfeits unless stated.

| File (`experiments/results/2026-10-1x-paper-…`) | K | Control, arena threads | Elo [CI] | Pentanomial | W-D-L | Draft location | Status |
| --- | ---: | --- | --- | --- | --- | --- | --- |
| `terminal-result-vs-margin-gen20-n1000` | 7200 | nodes=1000, 16 | 0.0 [-14.2, +14.2] | [71,29,399,31,70] | 557-86-557 | §7.4 text, Table 3, H48 | checks |
| `suite2-fb38-new407-vs-fb38-control237-n1000` | 7201 | nodes=1000, 16, suite `-fb311c` | +175.0 [+154.3, +196.9] | [30,22,208,40,300] | 847-64-289 | §6, H2 | checks |
| `suite2-fb311c-gen20-vs-fb311c-gen10-n1000` | 7202 | nodes=1000, 16, suite `-fb311c` | +41.0 [+23.2, +59.0] | [80,40,289,41,150] | 627-87-486 | §6, H18 | checks |
| `opening65/76-gen20-selfplay-n8000` | 7203/7204 | nodes=8000 | 0 (Black won 400/400 each) | [0,0,200,0,0] | 200-0-200 | §7.7 | checks |
| `e12-gen20-vs-gen20-n1000` | 7210 | nodes=1000, 16 | 0.0 [-16.7, +16.7] | [101,29,338,33,99] | 567-66-567 | §7.1, H49 | checks |
| `seed1-fb38-new407-s1-vs-fb38-control237-n1000` | 7211 | nodes=1000 | +167.7 [+147.4, +189.0] | [33,11,230,37,289] | 845-48-307 | Table 2b, H3 | checks |
| `seed1-fb38-new407-s1-vs-fb38-new407-n1000` | 7211 | nodes=1000 | -7.5 [-26.4, +11.3] | [134,38,271,34,123] | 549-76-575 | Table 2b, H41 | checks (note: same seed K=7211 as the row above; Appendix A lists 7211 once as "second 407 seed", consistent) |
| `seed1-fb38-new407-vs-fb38-control237-s1-n1000` | 7230 | nodes=1000 | +153.1 [+133.3, +173.9] | [36,12,245,33,274] | 825-47-328 | Table 2b, H6 | checks |
| `seed1-fb38-new407-s1-vs-fb38-control237-s1-n1000` | 7231 | nodes=1000 | +164.8 [+144.1, +186.6] | [38,15,220,33,294] | 840-50-310 | Abstract, Table 2b, H4 | checks |
| `capacity-fb38-new407-vs-fb38-control237-w344-n1000` | 7232 | nodes=1000 | +138.0 [+117.7, +159.2] | [55,5,238,36,266] | 806-41-353 | Table 2b, H8 | checks |
| `capacity-fb38-control237-w344-vs-fb38-control237-n1000` | 7233 | nodes=1000 | +23.8 [+5.1, +42.6] | [108,29,285,29,149] | 610-62-528 | Abstract, Table 2b, H28 | checks |
| `seed-fb38-control237-s1-vs-fb38-control237-n1000` | 7234 | nodes=1000 | -0.6 [-19.1, +18.0] | [127,30,284,36,123] | 566-66-568 | Table 2b, H47 | checks |
| `suite2disjoint-fb38-new407-vs-fb38-control237-n1000` | 7240 | nodes=1000, 398 pairs | +176.6 [+150.7, +204.4] | [23,13,135,22,205] | 567-35-194 | §6, H7 | checks |
| `suite2disjoint-fb311c-gen20-vs-fb311c-gen10-n1000` | 7241 | nodes=1000, 398 pairs | +35.9 [+13.1, +59.1] | [65,20,186,22,105] | 416-46-334 | §6, H23 | checks |
| `threads8-vs-1-gen20-movetime100` | 7220 | movetime=100, arena threads 1 | +140.0 [+109.2, +173.0] | [9,7,81,28,75] | 259-35-106 | §7.4, Table 3, H13 | checks ("arena `--threads 1`" checks) |
| `tb-on-vs-off-gen20-movetime100` | 7221 | movetime=100, 8 | -7.8 [-32.9, +17.1] | [25,15,126,12,22] | 179-33-188 | §7.4, Table 3, H44 | checks; 3 timeouts by side a (tablebase side) checks |
| `book-diverse-gen20-movetime100` | 7222 | movetime=100, 8, 300 positions | +9.3 [-5.1, +23.6] | [15,6,248,10,21] | 299-18-283 | §7.7, H38 | checks |
| `book-diverse-gen20-movetime1000` | 7223 | movetime=1000, 8, 100 positions | +17.4 [+0.3, +34.5] | [1,1,89,5,4] | 102-6-92 | §7.7, H33 | checks; 1 timeout by side b (no book) checks |
| `firstmove65/76-book4-6-gen20-selfplay-n8000` | 7250 | nodes=8000, 202 / 232 pairs | | | | §7.7 | pair counts check (see §7.7 below) |
| `doubling-gen20-n1000-vs-n2000` | 7260 | A nodes=1000, B nodes=2000, 16 | A: -119.8 [-138.6, -101.6] | [224,44,273,24,35] | 363-76-761 | Table 5b, H9 | checks (sign flipped to 2N over N) |
| `doubling-gen20-n8000-vs-n16000` | 7261 | 8000 / 16000, 16 | A: -118.5 [-143.7, -94.3] | [101,34,140,11,14] | 177-49-374 | Table 5b, H12 | checks |
| `doubling-gen20-n64000-vs-n128000` | 7262 | 64000 / 128000, 16 | A: -110.1 [-143.2, -78.8] | [46,13,83,3,5] | 95-18-187 | Table 5b, H15 | checks |
| `time-fb36-res3-vs-fb311c-gen20-movetime300` | 7101 | movetime=300, 8, TB both | +19.1 [-28.8, +67.8] | [21,7,36,12,24] | 95-21-84 | Table 5, H40 | checks |
| `time-fb36-res3-vs-fb311c-gen20-movetime3000` | 7102 | movetime=3000, 8, TB both | +45.4 [+2.7, +89.5] | [10,12,46,6,26] | 103-20-77 | Table 5, H32 | checks |
| `panelcheck-1000-v35c-gen115-vs-fb311c-gen10-v1` | 6126 | nodes=1000, 8 | -188.2 [-210.5, -167.2] | [313,36,210,13,28] | 278-51-871 | §7.2 | checks |
| `2026-10-05-panel-1000-v35c-gen115-vs-fb311c-gen10` (older binary) | 6126 | nodes=1000, 8 | -184.3 [-206.5, -163.5] | [309,36,214,11,30] | | §7.2 | checks |

Seeds in Appendix A ("`7200` to `7204` … `7210` and `7211` … `7220` to `7223` … `7230` to `7234` … `7240`, `7241` … `7250` … `7260` to `7262` … `5007` to `5107` … `6126`"): every K above falls in the stated block. The champion's panel pairings carry K = 5007 (lowest) to 5107 (highest). **checks.**

## 2. Section 6: second suite and Holm paragraph

| Claim (draft §6) | Stated | Recomputed / source | Status |
| --- | --- | --- | --- |
| Second suite selected by the generation-10 net at 50,000 nodes from the same 30,000 candidates | 50,000; 30,000 | suite header: `--net fb311c-gen10 --nodes 50000 --candidates 30000 --seed 1048576` (original: `v34-gen60`, 20,000, same candidates and seed) | checks |
| Overlap with the original suite | 202 of 600 | 202 (move sequences compared, `kazakh-balanced-600.txt` vs `-fb311c.txt`) | checks |
| Disjoint subset | 398 | `kazakh-balanced-398-fb311c-disjoint.txt` has 398 lines, 0 in the original, all in the second suite | checks |
| Input ablation, second suite | +175.0 [+154.3, +196.9] | JSON K 7201 | checks |
| Same, original suite | +167.3 [+145.9, +190.0] | `2026-10-05-fb-3.8-new407-vs-control237-n1000.json` | checks |
| Difference and interval | +7.7 (-23.0 to +38.4) | +7.68 (-23.0 to +38.4) | checks |
| SNR second / original | 4.11 against 3.79 | 4.105 / 3.792 | checks |
| Disjoint 398 | +176.6 [+150.7, +204.4] | JSON K 7240 | checks |
| Disjoint difference | +9.3, -25.4 to +44.0 | +9.28, -25.5 to +44.1 from the unrounded JSON values; -25.4 to +44.0 from the printed (rounded) intervals | checks to rounding (the draft used printed values; either is defensible) |
| Disjoint SNR | 3.29 at 398 pairs, 4.04 scaled to 600 | 3.284; scaled by sqrt(600/398) = 1.2278: **4.03** (4.04 only from the rounded 3.29) | **minor discrepancy**: 4.04 → 4.03 |
| Generation-10 to 20, decision match (original suite, 100 ms, TB) | +52.8 [+35.9, +70.0] | `2026-10-09-champion-fb311c-gen20-vs-fb311c-gen10-movetime100.json`: +52.8 [+35.9, +70.0], pentanomial [65,28,312,51,144] | checks |
| Second suite, 1,000 nodes, 600 pairs | +41.0 [+23.2, +59.0] | JSON K 7202 | checks |
| Disjoint, 398 | +35.9 [+13.1, +59.1] | JSON K 7241 | checks |
| Differences from the decision match | -11.8 (-36.5 to +12.9); -16.9 (-45.5 to +11.7) | -11.79 (-36.5 to +12.9); -16.89 (-45.5 to +11.7) | checks |
| "+297 to +363 above A in Table 2" | | Table 2 generation-10 row: +296.8 … +363.1 (512k: +349.2) | checks |
| Holm paragraph: "49 comparisons", "Twenty-one survive", the named survivors, adjusted p for threads 1 s (0.052), disjoint step (0.055), terminals 100 ms (0.062), time-fit slope (0.090), capacity control (0.275) | | see Section 8 below (independent Holm over the 49 rows) | checks (0.090 vs 0.0904; see §8) |
| "Draws … up to 9.5 % in the matches reported here" | 9.5 % | The revision 2 cells include higher draw rates: 3 s residual cell 20/200 = **10.0 %**, 300 ms cell 21/200 = **10.5 %**, threads re-run 35/400 = 8.75 %, tablebase re-run 33/400 = 8.25 %; panel check is lower | **discrepancy**: "up to 9.5 %" was true for revision 1; with the 300 ms (10.5 %) and 3 s (10.0 %) cells of Table 5 it should read "up to about 10.5 %" |

## 3. Section 7.1: 12 epochs

| Claim | Stated | Source | Status |
| --- | --- | --- | --- |
| Best epoch 12 of 12; validation loss 1.2255 against 1.2260 | | part-2 log §3 (EMA val loss 1.2252 vs 1.2255 also recorded; draft quotes the non-EMA pair) | checks (note: §5.3 says the *exported* network is the EMA and selection is on the averaged network's loss; the EMA pair 1.2252 vs 1.2255 would be the consistent one to quote. Both show the same 0.0003-0.0005 gap.) |
| 600 pairs: 0.0 [-16.7, +16.7], pentanomial [101, 29, 338, 33, 99] | | JSON K 7210 | checks |
| First 300 openings: +6.4 [-16.9, +29.7] | | log §3, pentanomial [46,14,175,13,52]; recomputed from that pentanomial: +6.4 [-16.9, +29.7] | checks (the per-pair subset itself is from the git-ignored `.tkn`, not re-derived) |
| "An effect above about 17 Elo is excluded" | | upper end +16.7 | checks |
| Same window, warm start, validation split | | log §3: `--init fb311c-gen19`, gen17..20, 854,083 validation rows both | checks |

## 4. Section 7.2: joint panel, Table 2, panel check

| Claim | Stated | Source | Status |
| --- | --- | --- | --- |
| Table 2, columns 1,000 / 8,000 / 64,000 (all 27 cells) | | `2026-10-13-panel-with-gen20.md` | checks, every cell |
| Table 2, 512,000 column | | `2026-10-05-panel.md` (512,000 section): +349.2 [+285.7, +412.8], +111.7 [+58.7, +164.8], +72.3 [+19.6, +125.0] | checks |
| Pairs per pairing 600, 300, 150, 50 | | games per net 9,600 / 4,800 / 1,200 (8, 8, 4 opponents) and 300 at 512k (3 opponents) | checks |
| 28 earlier pairings at each of the first two budgets; champion's 20 pairings (8, 8, 4) | | C(8,2) = 28; result files `2026-10-05-panel-*-vs-fb311c-gen20.json`: 8 + 8 + 4 | checks |
| Binomial vs pentanomial: 0.358 against 0.489 per pair, about 17 % wider | | crowning pentanomial [65,28,312,51,144]: pair-score variance 0.3585, binomial 0.4886; sqrt ratio 1.167 | checks |
| Gen-10 lead over C: +189, +202, +232, +238 | | 189.2, 202.2, 232.1, 237.5 | checks (237.5 rounded up) |
| Champion lead over C: +221, +236, +268 | | 220.9, 236.2, 268.4 | checks |
| Direct pairings champion over gen-10: +29.6 [+11.3, +48.1] (600), +40.7 [+16.9, +64.9] (300), +51.3 [+16.9, +86.8] (150) | | `2026-10-05-panel-{1000,8000,64000}-fb311c-gen10-vs-fb311c-gen20.json`, negated | checks |
| Panel check new binary: -188.2 [-210.5, -167.2], [313, 36, 210, 13, 28] | | JSON K 6126 (`--threads 8`, 600 pairs) | checks |
| Older binary: -184.3 [-206.5, -163.5], [309, 36, 214, 11, 30] | | `2026-10-05-panel-1000-v35c-gen115-vs-fb311c-gen10.json` (same K 6126) | checks |
| Difference -3.9 (95 % interval -34.4 to +26.6) | | from rounded values -3.9, SE 15.57 → -34.4 to +26.6; from unrounded JSON: -3.81 (-34.3 to +26.7) | checks to rounding |
| Refit moves earlier rows by at most 2.3, 4.5 and 9.7 | | old vs new panel: max |Δ| 2.3 (C at 1,000), 4.5 (`v31-mix075` at 8,000), 9.7 (gen-10 at 64,000) | checks |
| §7.1: gen-10 over seed "+92.5 in an earlier joint-rating panel" | | old panel 297.3 − 204.8 = 92.5 (refit: 296.8 − 202.6 = 94.2) | checks (it says "earlier", so the pre-refit value is right; note that Table 2 as printed gives 94.2) |
| Seeds of the champion's pairings 5007 to 5107 | | K from the 20 JSONs: min 5007, max 5107 | checks |

## 5. Section 7.3: Table 2b and the text

| Claim | Stated | Source | Status |
| --- | --- | --- | --- |
| Table 2b, all eight rows (Elo, CI, pentanomial) | | Section 1 above; first row `2026-10-05-fb-3.8-new407-vs-control237-n1000.json` ([45,16,198,39,302]) | checks, every row |
| 0 forfeits in all matches | | JSONs | checks |
| Parameters 173,019 (344-wide) vs 173,067 (407) | | 237·344+344 + 344·256+256 + 256·11+11 = 173,019; 407·256+256+256·256+256+2,827 = 173,067 | checks |
| MACs 172,544 / 172,408 / 129,024 | | 104,192+65,536+2,816; 81,528+88,064+2,816; 60,672+65,536+2,816 | checks |
| Cross-arm range +153.1 to +167.7, 14.6 Elo; SE about 10 | | 14.6; SEs 10.3-11.1 from CI width/3.92 | checks |
| Seed spreads: 26 below / 11 above; 19 below / 18 above | | [-26.4, +11.3], [-19.1, +18.0] | checks |
| +23.8 is "about one seventh" of the input effect | | 23.8/165 = 0.144 | checks |
| Validation losses 1.2454, 1.2440, 1.3299, 1.3298, 1.3111; trainer commits `88c7412`/`5348cc0` | | part-2 log §2 (from `.train.json`) | checks |
| Abstract: "+164.8 [+144.1, +186.6]" second seed, "+23.8 [+5.1, +42.6]" control | | JSONs K 7231, 7233 | checks |
| §8 Discussion: "the 407 network's extra 33 % of parameters" | 33 % | 173,067 / 129,547 = 1.336 | **minor discrepancy** (outside the listed sections): 34 % |

## 6. Section 7.4: Table 3 re-runs (threads and tablebase clock cells, terminals)

| Claim | Stated | Source | Status |
| --- | --- | --- | --- |
| Terminal re-run 0.0 [-14.2, +14.2], [71, 29, 399, 31, 70], 557-86-557, 600 pairs, no TB, commit `bf1117f` | | JSON K 7200 (agents `terminal=result` / `terminal=margin`); part-1 log §3 (`target/oldterm` = `bf1117f`) | checks |
| Threads re-run +140.0 [+109.2, +173.0], [9, 7, 81, 28, 75], 259-35-106, 0 forfeits, arena `--threads 1`, 200 pairs, TB both | | JSON K 7220 (`config.threads` = 1; `threads=8` on agent A; `tb=` on both) | checks |
| Tablebase re-run -7.8 [-32.9, +17.1], [25, 15, 126, 12, 22], 179-33-188, 3 timeouts by the TB side, 200 pairs | | JSON K 7221 (`forfeits.a.timeout` = 3, A has `tb=`) | checks |
| "the only forfeits among the re-runs of this section" | | threads 0, terminals 0, TB 3 | checks |
| "machine alone" for the clock re-runs | | part-2 log §9 ("load below 15 % before each cell") | checks |
| Historical figures in Table 3 (+120.1, +65.0, +22.6, -1.7, +22.0, +13.9, …) | | unchanged from revision 1 (audited in `audit-rev2.md`) | not re-audited |
| "an effect of the tables above about +17 Elo … is excluded" | | upper end +17.1 | checks |
| Reading notes: "+140.0 on the champion" vs the doubling prediction of about +127 | | 3 × 42.5 = 127.5 | checks |

## 7. Section 7.5: Table 5, the weighted fit, Table 5b

### 7a. Table 5

| Row | Stated | Source | Status |
| --- | --- | --- | --- |
| 1,000 nodes | +98.4 [+79.7, +117.7], [58, 20, 265, 47, 210], 600, 0 | `2026-10-09-3.6-fb36-res3-vs-fb311c-gen20-n1000.json` | checks |
| 100 ms | -19.4 [-36.9, -2.0], [126, 39, 300, 46, 89], 600, 0 | `…-movetime100.json` | checks |
| 300 ms | +19.1 [-28.8, +67.8], [21, 7, 36, 12, 24], 100, 0 | `2026-10-10-paper-time-…-movetime300.json`, K 7101 | checks |
| 1 s | +8.7 [-14.6, +32.0], [43, 24, 158, 25, 50], 300, 0 | `…-movetime1000.json` | checks |
| 3 s | +45.4 [+2.7, +89.5], [10, 12, 46, 6, 26], 100, 0 | `…-movetime3000.json`, K 7102 | checks |
| "eight pairs in parallel", TB on both sides at the clock rows | | `config.threads` = 8 and `tb=` on both agents in all four clock JSONs | checks |
| 3 s cell: p = 0.037, Holm-adjusted 0.67; 100 ms cell adjusted about 0.55; two negative 100 ms cells p about 0.03 each | | 0.0371 / 0.667; 0.554; 0.0277 and 0.0289 | checks |

### 7b. Weighted Elo-vs-log10(time) fit (recomputed independently)

Weighted least squares of Elo on `x = log10(t / 1 s)` over the four clock cells, weights `1/SE^2`, `SE = (hi - lo)/3.92` from the unrounded JSON intervals.

| Quantity | Draft | Recomputed | Status |
| --- | --- | --- | --- |
| Cell SEs (100 ms, 300 ms, 1 s, 3 s) | 8.9, 24.7, 11.9, 22.1 | 8.90, 24.66, 11.90, 22.14 | checks |
| Slope | +35.2 [+11.5, +58.9] per decade | +35.22, SE 12.09, [+11.53, +58.92] | checks |
| z, p | 2.91, 0.004 | 2.914, 0.0036 | checks |
| Intercept (Elo at 1 s) | +16.3 (fitted value at 1 s) | +16.30, SE 9.20 | checks |
| Fitted values | -18.9, -2.1, +16.3, +33.1 | -18.92, -2.12, +16.30, +33.11 | checks |
| Residual chi-square | 1.46 on 2 df, p = 0.48 | 1.464, p = 0.481 | checks |
| Standardised residuals "all below 0.9" | | -0.06, +0.86, -0.64, +0.56 | checks |
| Zero crossing | 345 ms | x0 = -0.4628, 344.5 ms | checks (rounds to 344 or 345) |
| Delta-method 95 % interval | 148 to 802 ms | SE(x0) 0.1874 decades (covariance of a and b included): 147.9 to 802.5 ms | checks |
| Fieller interval | 125 ms to 1.25 s | scan of `|a + b x| <= 1.96 sqrt(Var a + x^2 Var b + 2x Cov)`: 125.1 to 1250.1 ms | checks |
| Abstract: "+35 per decade [+12, +59]", "near 0.35 s", "0.15 to 0.8 s", "0.125 to 1.25 s" | | as above | checks |
| Fig. 3 caption "+35.2 Elo per decade" | | | checks |
| Holm-adjusted p of the slope | 0.090 (text), 0.0904 (Table H1) | rank 25 of 49: 25 × p. From the printed interval (z = 2.911, p = 0.00360): **0.0901**; from the unrounded fit (z = 2.914, p = 0.00357): 0.0892 (the part-2 log, §8, says 0.089) | **minor discrepancy**: Table H1 0.0904 → 0.0901 (text "0.090" is fine) |

### 7c. Table 5b: the champion's node-doubling curve

| Claim | Stated | Source | Status |
| --- | --- | --- | --- |
| 1,000 vs 2,000: +119.8 [+101.6, +138.6], 600 pairs, A's pentanomial [224, 44, 273, 24, 35] | | JSON K 7260: A (nodes=1000) -119.8 [-138.6, -101.6] | checks |
| 8,000 vs 16,000: +118.5 [+94.3, +143.7], 300, [101, 34, 140, 11, 14] | | JSON K 7261 | checks |
| 64,000 vs 128,000: +110.1 [+78.8, +143.2], 150, [46, 13, 83, 3, 5] | | JSON K 7262 | checks |
| Champion with tablebases on both sides, balanced suite, fixed N, 0 forfeits | | agents `tb=data/tablebases/kazakh` on both; `sprt` null; forfeits 0 | checks |
| "16 arena threads" | | `config.threads` = 16 in all three | checks |
| "Side A capped at N, side B given the whole budget of 2N" | | A spec `nodes=N`, `--tc nodes=2N` | checks |
| "about +110 to +120 Elo"; intervals overlap | | 110.1-119.8; overlap holds | checks |
| All three survive Holm (ranks 9, 12, 15) | | recomputed ranks 9, 12, 15, adjusted p < 0.0001 | checks |

## 8. Appendix H: Holm over the 49-row family (recomputed independently)

Method as stated in the appendix: `s(e) = 1/(1 + 10^(-e/400))`, `SE = (s(hi) - s(lo))/3.92`, `z = (s(e) - 0.5)/SE` from the printed intervals; the slope row uses `z = slope / ((hi - lo)/3.92)` on the Elo scale; two-sided normal p; Holm step-down at 0.05, adjusted p the running maximum of `(m - k + 1) p`, capped at 1.

| Item | Draft | Recomputed | Status |
| --- | --- | --- | --- |
| m | 49 | 49 rows parsed from Table H1 | checks |
| Sort order (ranks 1-49 by \|z\|) | | identical order | checks |
| z, p, Holm threshold for all 49 rows | | every printed z within 0.01, every printed p within 0.0001, every threshold equal | checks |
| Holm-adjusted p, rows 1-24 and 26-49 | | equal to the printed value to 4 decimals | checks |
| Holm-adjusted p, rank 25 (time-fit slope) | 0.0904 | **0.0901** (25 × 0.003603) | **minor discrepancy** (text value "0.090" is right) |
| Survivors | 21 (ranks 1-21) | 21; rank 21 (tree reuse) p = 0.00153 < 0.05/29 = 0.00172; rank 22 p = 0.00187 > 0.00179 | checks |
| Just outside: threads 1 s 0.052, disjoint step 0.055, terminals 100 ms 0.062, slope 0.090 | | 0.0523, 0.0548, 0.0624, 0.0901 | checks |
| Count of revision 2 additions | 20, then 3 doubling cells (m = 46 → 49) | ranks 2, 3, 4, 6, 7, 8, 13, 18, 23, 25, 28, 32, 33, 38, 40, 41, 44, 47, 48, 49 = 20; doubling 9, 12, 15 | checks |
| "the 18 comparisons that survived at m = 46 still do" | | m = 46 (doubling rows removed): 18 survive, same adjusted p for the rows below (multiplier unchanged) | checks |
| "Before the revision 2 comparisons were added (m = 26) eight threads at 1 s (0.030) and the terminals at 100 ms (0.036) survived" | | m = 26: 12 survive; threads 1 s adjusted 0.0299, terminals 100 ms 0.0360 | checks |
| Doubling cells ranks 9, 12, 15, z = +13.74, +10.17, +7.19 | | 13.739, 10.171, 7.186 | checks |
| §6 Holm paragraph survivors list ("among them …") | | all named survivors are in ranks 1-21; the list omits (legitimately, "among them") ranks 10, 11, 16, 17 | checks |
| §6: capacity control +23.8 adjusted p 0.275 | | 0.2747 | checks |
| §7.4: mixed value target and the 30-generation comparison survive; margin loss, averaging, 128 vs 64, mask do not | | ranks 20 and 10 survive; ranks 35, 27, 29, 46 do not | checks |
| §8: "Twenty-one of the 49"; Limitation 3: "28 of the 49 … do not survive" | | 21 / 28 | checks |
| Part-2 log §8 says "family of 46 … Eighteen survive" and slope "0.089" | | superseded by m = 49 in the final-data log §4 | note only (log, not draft) |

## 9. Section 7.6: PlayStrategy and the casual win (R36), R31

| Claim | Stated | Source | Status |
| --- | --- | --- | --- |
| Two-hour window at 5+2 on 2026-10-13, 22 rated challenges, none accepted, no game | | part-2 log §6 (11:20-13:20 UTC; 21 to one account, 1 to another; 0 games) | checks |
| Earlier window of about 12 minutes on 2026-10-10, no games | | part-2 log §6 | checks |
| Casual game 2026-09-19, won as White at 300+2, opponent resigned at half-move 55 | | `experiments/playstrategy-games.md` game 1 (movetext ends at `28. 83` = ply 55; "resigned on ply 55"); record `playstrategy-gwb76iHJ.tkn` exists, tracked | checks |
| Opponent 18th on the togyzkumalak leaderboard, rating 1938 over 660 games, deviation 52 | | same | checks |
| Engine: early network 1 (237), trivial clock manager remaining/20 + increment/2 | | same: `az-p7-gen6` (Table A1: early network 1), `clock_budget_trivial` | checks |
| "with **its** older book" | | the book was `kazakh-az-gen7-book-fixed.tkb`, the book of `az-gen7`, not of early network 1 (Appendix A R36 says it correctly: "`az-p7-gen6` with the `az-gen7` book") | **minor wording discrepancy**: "with the older `az-gen7` book" |
| (not stated) inference path | | the game ran the ONNX export `az-p7-gen6.onnx` (Appendix F: native vs ONNX is +22 at 100 ms) | note only |
| R31: 2026-09-18, `az-gen7`, its book, 10 s per move, no tablebases, White, 91 to 71, 135 plies | | `experiments/results/manual/2026-09-18_victoria-vs-togyzqumalaq-pro.md` (Score 91:71, 135 half-moves, White, 10 s, no endgame tables) | checks |
| "eight crownings older than the champion" | | Appendix E: 8 crownings after `az-gen7` | checks |
| Wilson [0.911, 0.997] for 59-0-1 | | recomputed in `audit-rev2.md` | checks (the rev 2 audit's correction is applied) |

## 10. Section 7.7: book cells and first moves

| Claim | Stated | Source | Status |
| --- | --- | --- | --- |
| 100 ms: +9.3 [-5.1, +23.6], 300 pairs, [15, 6, 248, 10, 21], 299-18-283 | | JSON K 7222 | checks |
| 1 s: +17.4 [+0.3, +34.5], 100 pairs, [1, 1, 89, 5, 4], 102-6-92, one timeout by the side without the book | | JSON K 7223 (`forfeits.b.timeout` = 1; B has no `book=`) | checks |
| 1-1 pairs: 248 of 300, 89 of 100 | | pentanomial middle cells | checks |
| "the 1 s interval just excludes zero without surviving Holm" | | lower end +0.3; adjusted p 0.775 | checks |
| 300 positions at plies 4-8: 60, 77, 64, 52, 47 | | counted in `experiments/batch/runs/paper-todo/book-diverse-300.txt` | checks |
| 1 s cell: every third line, 20, 26, 21, 18, 15 | | `book-diverse-100-strat.txt` equals lines 1, 4, 7, … of the 300-position file; counts by ply as stated | checks |
| One-ply self-play: 200 pairs each, Black won all 400 games of each set | | JSONs K 7203/7204 (200-0-200) and the `.tkn` files in the main checkout: 400 × `0-1` in each | checks |
| First divergence ply 44 to 112, median 103 after `65`, 66 after `76` | | recomputed from the two `.tkn` files (move sequence against game 1): `65` 44-112, median 103; `76` 63-85, median 66 | checks |
| Book-position test: 202 below `65`, 232 below `76`, one pair each | | `book-under-65-plies4-6.txt` 202 (54/81/67 at plies 4/5/6), `book-under-76-…` 232 (63/96/73); JSON pairs 202 / 232, K 7250 | checks |
| White means 0.929 against 0.955; difference -0.025, bootstrap 95 % -0.068 to +0.016 | | recomputed from the `.tkn` files (main checkout, git-ignored): 0.9295, 0.9547, -0.0253; bootstrap (20,000 resamples, own seed) -0.068 to +0.016 | checks |
| "near-best subtree has only 3 to 6 positions" | | part-2 log §5 and §9 (not re-derived) | log-sourced |
| Root values +0.116 and -0.206 | | unchanged from revision 1 | not re-audited |

## 11. Appendices A, C, D, F

### 11a. Appendix A

| Item | Stated | Source | Status |
| --- | --- | --- | --- |
| R31-R37: every named file and script | | all 27 paths exist and are tracked in git (`2026-09-18_victoria-vs-togyzqumalaq-pro.md`/`.tkn`, `2026-09-24-mcts-solver-proven-wins`, `2026-09-27-roadmap-3.4-…`, part-1/part-2/final-data logs, `fixed.sh`, `chain.sh`, `train-par.sh`, `firstmove.sh`, `bot.sh`, `clock.sh`, `clock2.sh`, `panelcheck.sh`, `panel.log`, `clock.log`, `playstrategy-games.md`, `playstrategy-gwb76iHJ.tkn`, `doubling.sh/.log`, `tbgen-time.sh/.log`, `tuzdik-fb311c/selfplay-stats.{md,csv}`, `training-hours.txt`) | checks |
| R34 binary: terminals `bf1117f` | | part-1 log §3 | checks |
| R35 trainer commits `88c7412`, `5348cc0`, `a4530fc` | | part-2 log §2-3 | checks |
| R37: doubling on `target/v1`, `tk-tbgen` from main `d7d8fcc` | | final-data log §1-2 | checks |
| Table A1: second seeds, `w344` control, `-e12` | | files exist; parameter counts from the safetensors headers: 173,067 (407 `-s1`), 129,547 (237 `-s1`), 173,019 (`w344`), 173,067 (`-e12`) | checks |
| Models paragraph: second seeds, control and 12-epoch net "are in git with their `.train.json`" | | all eight files tracked | checks |
| Seeds paragraph | | Section 1 above | checks |
| "of 444 result files in `experiments/results/`, one contains a `commit` key" | 444 | at HEAD: **491** `.json` files (488 match results); one has a `commit` key. 444 was right when the sentence was written (commit `797bb60`) | **discrepancy (stale count)**: 444 → 491 |
| "a build commit will be written into every result file from now on" | | the 47 result files added since (every revision 2 cell, 2026-10-10/13) carry no `commit` key | **discrepancy (contradicted by the revision 2 files)**: reword, or implement before more data |
| Tablebases: 343.2 s from scratch | | `tbgen-time.log`: "layers 0..=7 in 343.20s total" | checks |

### 11b. Appendix C (tuzdik)

| Item | Stated | Source | Status |
| --- | --- | --- | --- |
| 11 archived datasets, generations 10-20, 407 wide | | `tuzdik-fb311c/selfplay-stats.md`: 11 files, 198,000 games, 23,267,038 positions | checks |
| Rows for generations 10, 15, 20 (all 24 numbers) | | same file | checks |
| Ranges: White 0.864-0.880, Black 0.817-0.828, both 0.701-0.720, neither 0.015-0.021 | | min/max over the 11 rows | checks |
| First recorded ply is 4 (four unrecorded random plies) | | file notes | checks |
| "The median **creation** ply is 11 for White and 16 to 18 for Black" | 11; 16-18 | the paragraph above the table defines the tabulated ply as "creation ply + 1"; 11 and 16-18 are first-visible plies, so the median creation plies are **10 and 15 to 17** (the final-data log §3 says so) | **discrepancy (internal)**: write "median first-visible ply 11 / 16-18" or "median creation ply 10 / 15-17" |
| "usually made in the first 30 plies" | | medians ≤ 18; Black's upper quartile 34-36 | checks (as "usually") |
| Generations 16-20 match 15 (White 67.2-68.2 %, draws 2.5-2.9 %, length 122.0-123.4) | | same file, lineage table | checks |

### 11c. Appendix D (tablebase timing, GPU hours)

| Item | Stated | Source | Status |
| --- | --- | --- | --- |
| 343.2 s by its own clock, 346 s wall, 2026-10-13, load 3-7 % | | `tbgen-time.log` (load 7, 3, 7; `elapsed_s 346`; 20:23:52Z-20:29:38Z) | checks |
| Per layer 5.9, 5.6, 6.1, 6.6, 8.2, 20.4, 60.2, 230.2 s | | 5.89, 5.61, 6.06, 6.58, 8.23, 20.41, 60.18, 230.23 | checks |
| Layer 7 is 67 % | | 230.23 / 343.20 = 0.671 | checks |
| 6,179,408,708 bytes (5.75 GiB) | 5.75 GiB | 6,179,408,708 / 2^30 = 5.7550 GiB, which rounds to **5.76** at two decimals (the log writes 5.755) | **minor**: 5.75 is a truncation; "5.76 GiB" or "5.755 GiB". The same 5.75 appears in §4 and Appendix A (from `docs/cli.md`) |
| `tk-tbgen` from main `d7d8fcc` | | final-data log §1 | checks |
| 49.1 GPU hours over 144 networks (2026-10-10) | | `experiments/batch/runs/paper-todo/training-hours.txt`: "TOTAL train h 49.14 nets 144" | checks |
| 52.9 hours over 148 networks (2026-10-13) | | part-2 log §10: 52.86 h, 148 (output not saved). The increment re-derived from the four new `.train.json` (sum of epoch `duration_seconds`): 1.301 + 0.661 + 0.661 + 1.092 = 3.715 h; 49.14 + 3.715 = 52.86 | checks (the 148-file total is log-sourced; only 42 `.train.json` are in this worktree) |
| Arena line: "428 result files, 104.6 h … regenerating … gives 441 files and 104.7 h" | | at HEAD: 488 match result files, about 115.3 h of summed `elapsed_s` (own sum, not `paper_stats.py`) | **discrepancy (stale)**: the revision 2 cells add 47 files and about 10.5 h; regenerate the arena line |
| Residual network 3.5 GPU hours (§7.5) | | `fb36-res3.train.json`: 12,663 s = 3.52 h | checks |

### 11d. Appendix F

Only the "Node doubling" bullet changed in the revision 2 data integration (`git diff 797bb60..HEAD`). Its new sentence (the champion's curve is in Table 5b, not chained, differs in network, search, openings and budgets) checks against the final-data log §2; "a smaller gain at 100 ms" in §7.5 checks (+42.5 against +119.8). The other bullets were audited in `audit-rev2.md`, and that audit's corrections to the gate sums and tree reuse are applied.


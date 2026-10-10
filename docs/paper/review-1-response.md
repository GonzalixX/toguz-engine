# Response to Review 1

Response of 2026-10-10 to `review-1.md`, covering revision 1 of `draft.md`. Section numbers refer to the revised draft. "Pending" means the text has a `TODO(data)` slot and the result is not yet in hand.

## 1. Summary of the response

We accept the recommendation (major revision) and the reviewer's diagnosis. The revision restructures the manuscript around the fixed-protocol training curve and the move-outcome input, removes all repository jargon from the main text, and withdraws every comparative claim that has no head-to-head behind it. Five items need new experiments and are written as slots: the core ablation re-run, the input ablation controls (second seed, capacity, Kozdatu), the 300 ms / 3 s strength-versus-time points (being measured), a second opening suite, and an external result. The revised main text is about 6,750 words of prose plus tables (7,830 words including tables), down from 11,370 for the whole draft.

## 2. Major issues

### 2.1 Novelty and positioning

| Point | Response | Where |
| --- | --- | --- |
| 1. What is new | Done. Gumbel root, the AlphaZero schedule, the solver, value mixing, EMA and margin head are presented as established design choices with citations; the `c_base` result is called a reproduction of a known technique. The abstract no longer lists `c_base` as a gain alongside the input. | Abstract; Sections 1, 3, 7.4 |
| 2. Input as the contribution | Done for framing: contribution 1, positioned against AlphaGo (capture size, liberties after move, ladder) and KataGo features (Section 3). **Pending**: second seed per arm, 237-wide 512x512 capacity control, Kozdatu repeat. | Sections 3, 7.3 |
| 3. PUCT below the root | Stated as a deviation from Gumbel MuZero; no ablation (declined for now, it would need a second tree policy; listed as a limitation of the argument). | Section 3 |
| 4. Zhussupova | The parameter-ratio comparison, the training-hours comparison and the abstract mention are removed. Related work states what the paper reports and that we have not played against it. Obtaining weights stays in Future work. | Sections 3, 8, 9 |
| 5. Balanced suite vs fishtest | Done: positioned against fishtest's unbalanced human books, SPRT (Wald) and the pentanomial. The reference to fishtest is `TODO(ref)` (no verified bibliographic form in the repository). | Sections 3, 6 |

### 2.2 Support for contributions

| Point | Response | Where |
| --- | --- | --- |
| 1. Input 407 vs 237 | Direction of the data confound stated (the control used data from later, presumably stronger, generations, so it works against the 407 arm; not measured per generation). Single-seed limitation stated in the abstract, contributions, 7.3 and limitations. **Pending**: second seed. | Sections 7.3, 8 |
| 2. 600-700 Elo against classical engines | Removed from the abstract; kept in 7.6 as a sanity check on our own lightly tuned engines, with scores and Wilson intervals instead of unestimable Elo. | Abstract; 7.6 |
| 3. Opening book +285.2 | Removed from the abstract. Kept in 7.7 as "a time-handicap check, not an independent strength measurement" with the three caveats (non-independent pairs from one position, time-odds, early stop). **Pending**: fixed-N measurement from diverse in-book positions. | 7.7 |
| 4. `65` vs `76` | Stated as a hypothesis with its uncertainty (one search value per move, net-dependent ranking, rank correlations not significant); removed from the abstract. **Pending**: two-ply opening matches from both first moves. | 7.7 |
| 5. Strength at every control | New subsection "Strength versus time" with a table and Fig. 3; the "small network is right for a CPU clock" conclusion is restricted to clocks up to about 1 s until the 3 s point arrives. **Pending**: 300 ms and 3 s. | 7.5, 8 |

### 2.3 Experimental design

| Point | Response | Where |
| --- | --- | --- |
| 1. Self-play only | Acknowledged as limitation 1; all comparative framing against third-party work removed. **Declined for this revision**: an external result cannot be produced from the repository (weights availability for the 41M network unverified; rated series needs platform time). Listed in Future work. | 8, 9 |
| 2. Mixed protocols | Ablations split into a core block (search-side, to be re-run on the champion under one protocol; historical figures kept; `TODO(data)` per row) and a historical block (training-side). Native-vs-ORT moved to Appendix F. **Pending**: the six re-runs. Proposed protocol is in Section 7.4. | 7.4 |
| 3. Underpowered cells | 24-pair row, SPRT-stopped figures, 5 s tablebase cell, the tree-reuse clock rows moved to Appendix F. Saturated matches now reported as score with Wilson 95 % interval (Table 6). | 6, 7.6, App. F |
| 4. Multiplicity | A sentence and an approximate Bonferroni check (about 25 comparisons, threshold 0.002) based on the reported intervals under a normal approximation: input, mixed value target, `c_base` at 180,000, eight threads at 100 ms, warm start and tree-reuse screen survive; terminals, margin loss, averaging and the 750,000-node cell do not and are called suggestive. This is our computation from published intervals, not a Holm correction on the raw tables. | 6, 7.4 |
| 5. Gate sums | The fixed-protocol curve replaces them as the training result; the gate comparison is a short methodological point. | 7.1 |
| 6. Suite circularity | The existing re-scoring check is kept. **Pending**: input ablation and generation 10-to-20 step on a second suite selected by the champion. | 6 |

### 2.4 Reproducibility

Partly addressed. Appendix A is now the single place for repository pointers, with a roles table, a records table, seeds, availability of nets, suite and book. **Pending**: tag the commit, binary hash per table, long-term archive with a DOI, one rebuild command, regenerating the stale compute table (the paper uses the regenerated figures, Appendix D). We did not touch `experiments/paper/` or code.

### 2.5 Overclaiming

All four items fixed: the abstract says each ablation has its own protocol and drops the 600-700 and +285.2 figures; the discussion and Section 5.3 now agree (79 of 80 generations accepted); the small-network conclusion is restricted to clocks of about 1 s or less.

## 3. Structure and clarity

| Point | Response |
| --- | --- |
| 1. Lab notebook | Networks renamed by role in the text (champion, generation-10 net, seed network, previous champions A/B/C, early networks, residual network); one mapping table (Table A1). Roadmap numbers, campaign codenames, CLI flags, internal notes and every file pointer moved to Appendix A; the main text cites records as "A:R*n*". No CLAUDE.md citations. The title page keeps one working-copy note that points at the two review files; it is removed at submission. |
| 2. Game figure and rule | Section 2 states the sowing rule (first stone back into the origin pit, one-stone exception, laps) and derives why eight first moves capture ten stones and `19` captures nothing. Fig. 1 is referenced at `figures/fig1-board.svg`; the worked example is in the text so the section reads without the image. |
| 3. Section order | The old Section 2 measurement motivation is merged into Section 6. Section 4 reduced to two paragraphs; perft table to Appendix B; self-play statistics to Appendix C; compute to Appendix D (one short sentence stays in the text); crowning history to Appendix E; Bestemshi and the cap to Appendix G. |
| 4. Table 7.1 | Replaced by the curve (Table 1) and the joint panel (Table 2); crowning history in Appendix E. |
| 5. Figures | Referenced: Fig. 1 (board), Fig. 2 (training curve, as plotted against generation; cumulative hours are in Table 1), Fig. 3 (strength vs budget), Fig. 4 (ablation forest), Fig. 5 (first moves). **Not made, declined for this revision**: the network diagram (the text description is short) and the MLP-vs-residual-vs-512 figure as a separate figure, folded into Table 5 and Fig. 3. Fig. 3 as specified covers the small vs residual network only; the panel at 1k to 512k nodes stays as Table 2 rather than a line plot. |
| 6. Table design | Multi-value cells split into columns or rows; Record column removed; protocol columns shortened; negative results moved to Appendix F with one sentence on what each shows; the `c_puct` grid kept only as a one-line tuning note. |
| 7. Terminology | "Elo (screen)" marked wherever a screening number is printed; "simulation" and "node" declared synonyms once (5.1); "kazan" throughout; "first player" and White used with the latter defined by the context; 2.7 microseconds everywhere. |

## 4. Results presentation

Strong items kept. Weak items (terminals, EMA, tree reuse, solver, native vs ORT, tablebases, book, 5 s cells, 24-pair row) either moved to Appendix F or flagged as screens or suggestive. Confusing items: Table 7.1 replaced; the compute table is in Appendix D without the numeric-cell comment moved into a sentence; the node-doubling table is in Appendix F with the caveat about the exploration schedule. Missing pentanomials for most rows are **not** added (they sit in the result files cited in Appendix A); the Elo model (logistic, scale 400) is stated in Section 6.

## 5. Minor issues

| Item | Response |
| --- | --- |
| Title | "single consumer laptop" adopted; subtitle now names the input. |
| Working-title header, conventions paragraph | Replaced by a short working-copy note; TODO markers kept in the working copy only. |
| Abstract: commercial champion, "once-per-game" | Commercial-champion sentence removed; "once-per-player" used. |
| 500-half-move cap, KataGo bracketed pointers, press dating, perft timing, parameter-count note, internal planning note | Removed or moved to Appendix G. KataGo cited at the point where each idea appears. |
| Masking at inference | Stated (Section 5.1): priors are a softmax over the legal pits. |
| `m = min(16, legal)` | Replaced by "all legal moves are candidates". |
| "falsified" | Replaced by "values above and below 1 were worse". |
| Memory layout, 16 vs 12 threads, CLI flags | Reduced to one sentence or removed. |
| "Best epoch is the last" | Moved to 7.1 as a finding (under-training lever, untested). |
| +194.3 SPRT figure, 24-pair row | Moved to Appendix F as sequential/low-power. |
| Two-decimal precision | Noise floor given as about +/-15 and +/-13. |
| "0.68 to 0.74" | Dropped (the middle cell is described in words). |
| "signal-to-noise" naming | Defined once as Elo / CI width and used identically in text and table. |
| Reconstructed threads cell | Marked in the table row (Table 3). |
| Saturated cells | Scores with Wilson intervals (Table 6). The +1039.5 figure is not printed (399 of 400 games). |
| Casual game rated 1938 | Cut. Likewise the one game against the mobile application. |
| Gate sums | The CSV gives +285.6 and +54.1; the printed one-decimal values sum to +285.8 and +54.2. The text uses the CSV values and Appendix F states the rounding difference. |
| "magnitude shrinking" | Replaced by the curve. |
| First-campaign colour asymmetry | Reduced to one sentence in Appendix C, unexplained. |
| Compute-cell comment | Moved to the table (Appendix D) as a parenthetical. |
| Expected score conversion | `(1 + Q)/2` stated once (7.7). |
| Tuzdik coaching-principle remark | Dropped from the main text. |
| 2.68 vs 2.5 microseconds | Both now "about 2.7". |
| "accepts every generation" vs 29 of 30 | Now 79 of 80 in both places. |
| Bestemshi layers | One sentence in Appendix G. |
| References | AlphaGo 2016, Silver 2018 (full), Wald 1945 and fishtest added. Fishtest, Neumann and Gros, Jones, Danihelka and Winands remain `TODO(ref)` for details. Lc0 removed. |

## 6. Revision plan, item by item

1. Curve: done (Section 7.1, Table 1, Fig. 2). The "gen20 not in the panel" TODO is replaced by a narrower one (add the champion to the panel).
2. Renaming and pointer stripping: done.
3. Figures: referenced by the agreed paths; two not made (see 3.5 above).
4. Core re-run: slots written (Table 3), **pending**.
5. Input strengthening: text written, **pending** second seed, capacity control, Kozdatu.
6. External result: **declined** here; framing removed.
7. Strength versus time: written (Section 7.5); 300 ms and 3 s **pending**.
8. Book: caveated; fixed-N from diverse positions and two-ply matches **pending**.
9. Statistics hygiene: done, apart from the Holm correction proper (approximate Bonferroni given).
10. Positioning: done; some references `TODO(ref)`.
11. Shortening: done (see Section 1).
12. Reproducibility: partly; tag, hashes, DOI archive, rebuild command pending.

## 7. Inconsistencies found in the draft while revising (for the authors)

- The missed-win count of the MCTS-Solver is given as 679 half-moves in 200 games in one place and as 648 in 113 games in another; the revision says "several hundred" with `TODO(verify)`.
- The curve cross-check differs by 5 Elo from the decision match (+47.8 against +52.8) and the older panel by 13 (+105.6 against +92.5), within the stated intervals; reported as such.

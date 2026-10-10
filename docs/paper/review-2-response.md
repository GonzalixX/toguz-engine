# Response to Review 2

Response of 2026-10-10 to `review-2.md` and to `audit-rev2.md`, covering revision 2 of `draft.md` (in progress). Section numbers refer to the revised draft. "Pending" means the text has a `TODO(data)` slot and the result is not yet in the repository. Every number changed here was checked against the record it cites (`experiments/log/`, `experiments/results/*.json`, `experiments/ELO.md`, `experiments/paper/`, the code); no measurement was run. Where the reviewer and the project's coordinator decisions differ, the decision is stated.

## 1. Summary of the response

We accept the recommendation (major revision) and the finding that several claims were stronger than their evidence. All TEXT items of the checklist and every audit finding are applied or answered below. What changed in substance:

- The indirect comparison with the 41-million-parameter AlphaZero is out of the abstract, conditional, called an anecdote, and discloses the contrary evidence in the other paper's repository (Section 7.6). It stays in the paper by decision of the authors.
- The "small network for clocks up to about 1 s" thesis is withdrawn from the abstract and Section 8. The crossover is to be estimated by a pre-specified weighted fit on the full time curve; the residual network's training and the concurrency of the clock rows are now stated (Section 7.5). The 300 ms and 3 s cells stay `TODO(data)` because their result files are not in git.
- Evidence labels are corrected: control (nodes or clock) and stopping (fixed N, sequential, extended) are separate labels; five rows are no longer called sequential; the warm-start row is a campaign comparison; Table 6 is the generation-10 net; the +197.9 step includes ten generations.
- Repetition and the 500-half-move cap are stated as project conventions, with the differences from the public platform.
- Appendix A gains a binary-commit column, reconciles tag `v1.0` with the measured build, and says which networks are not in git. Appendix H lists the 26 comparisons that support a claim and applies Holm's procedure.
- The generality claim for the input is gone; it is a hypothesis in Section 9.
- Caveat (b) of Section 7.1 was wrong (the arena keeps the first openings of the file); corrected, and its consequences checked.

Not done: the main text is not near 7,000 words (Section 5 below). The NEW-DATA items are not run (Section 8).

## 2. Major concerns

### M1. The indirect external comparison

| Point | Response | Where |
| --- | --- | --- |
| 1. Conclusion does not follow | "So our engine is the stronger of the two" and all ranking language deleted. The conclusion is conditional ("if their application is the one our engine beat, a network of ours eight crownings older than the champion beat the level their paper reports as unbeaten"), and the limits are listed: one game, one level, their side a sentence with no counts, application non-deterministic and uncontrolled, our 10 s per move. The section says it ranks neither system. | 7.6 |
| 2. Contrary evidence omitted | Disclosed: their README links `iggamecenter.com`, `playok.com` and the Android package `kz.enu` of the Eurasian National University; none is `com.togyzqumalaq.mobile`; `kz.enu` is itself a mobile application and so a candidate for their "mobile app". The basis for our assumption (the store survey, four levels) stays as written, flagged as our own observation. | 7.6 |
| 3. Caveats of the game | Stated: book from the family that later cost a stronger network -292.9, no tablebases, 135 plies transcribed by hand; the transcription went through the rules core, which rejects illegal moves (a separate replay is listed as pending). The "eight crownings" chain is said to cross two protocol changes and a lineage break, so its transitivity is assumed. | 7.6 |
| 4. "The first author surveyed" | "one of us". | 7.6 |
| Change: remove from abstract | Done; the last sentence is now "All strength figures are self-play figures against our own agents; one indirect, anecdotal comparison with a published system is discussed in Section 7.6." Limitation 1 and Section 3 adjusted. | Abstract, 3, 8 |
| Change: reduce to one paragraph | **Declined** (decision of the authors: the comparison stays in the paper). It is kept as a short, conditional anecdote under 7.6 instead of a stand-alone subsection of conclusions. | 7.6 |
| Change: write to the author, play 5-10 games, PlayStrategy window | NEW-DATA; not done. Listed in Section 9 (Future work) and in `docs/plans/paper.md`. The PlayStrategy reporting requirement is recorded there. | 9 |

### M2. Strength versus time

| Point | Response | Where |
| --- | --- | --- |
| 1. Residual net's training differs | Described and the confound stated: cold start on generations 15 to 20 of the champion campaign (12,787,758 rows), 24 epochs at 1e-3, 3.5 GPU hours, against generation 20 of a warm-started lineage at six epochs per generation; "in effect distilled from the champion's own late data"; read as a statement about these two networks. The 502,027-parameter count is added. | 7.5, 8 |
| 2. Thesis does not match the data | The thesis is not pre-committed. The provisional 300 ms and 3 s numbers are **not** inserted (result files are not in git); the cells stay `TODO(data)`. The text says the crossover is to be estimated from the full curve and fixes the analysis in advance (weighted least squares of Elo on log time over the four clock cells; slope per decade and zero crossing, each with a 95 % interval by the delta method; residual chi-square; every per-cell interval and pentanomial; no crossover reported if the slope's interval contains zero). Abstract and Section 8 rewritten: loses at 100 ms (not significant after correction), level at 1 s, crossover left to the fit. "Gap closes with time" removed. The 237-wide residual and 512x512 results are described as individually significant only at 100 ms (p about 0.03) and not surviving Holm. | Abstract, 7.5, 8, App. H |
| 3. Clock conditions | Eight concurrent pairs on eight cores for every clock row, stated in Section 6 and 7.5 and in Table 5's caption; the unequal contention caveat; the 5 s forfeits and their probable cause (memory) are cited; "machine alone" no longer stands for "no concurrency". | 6, 7.5 |
| DATA-RUNNING reporting | Recorded in `docs/plans/paper.md` §"Revision 2", "What each running result must show", item 1. | plan |
| NEW-DATA (256x256 MLP trained like the residual net) | Not run; see Section 8. Listed in Future work. | 9 |

### M3. Mislabelled ablation evidence

| Point | Response | Where |
| --- | --- | --- |
| 1. Fixed-N rows described as sequential | Verified: all five result files have `sprt: null` and the planned pairs (and so do every other row of Tables 3 to 5 except the margin-loss extension). Two orthogonal labels introduced (control; stopping: fixed N, sequential, extended after a look). "Upper-biased at stopping" is now reserved for the gate, the older sequential screens, the margin-loss extension and the book check. Tables 3 and 4 carry both labels; "(screen)" is gone from the tables and "(sequential)" or "(extended)" is printed where it applies. The multiplicity paragraph is redone (Appendix H). | 6, 7.4, 7.5, App. F, H |
| 2. Warm-start row is not an ablation | Relabelled "30 generations of the warm-start recipe over the plateaued cold-start champion", with the confound stated and the record cited (R33); counted among the survivors only as a campaign comparison, not as an ablation. | 7.4 |
| 3. Table 6 is not the champion | Relabelled the generation-10 net everywhere, with the binary (`952a23f`) and the note that the champion was not run. The Section 7.7 "champion's predecessor" wording is now "the generation-10 net". | 7.6, 7.7 |
| 4. +197.9 includes ten generations | Stated, with the +105.6 of Table 1 as the size of that part (a different control). | 7.3 |
| 5. Fig. 4 is not Tables 3 and 4 | Caption rewritten to say exactly what the committed figure shows (13 rows, grouped by control, what it omits and adds, mixed opening sets). The figure is **not regenerated** (instruction); `docs/paper/README.md` records that Fig. 3 and 4 are regenerated with the revision 2 data and the captions re-checked. | 7.4, README |

### M4. Training curve

| Point | Response | Where |
| --- | --- | --- |
| 1. "Flattens from generation 14" | Replaced by weighted slopes, recomputed from the 13 curve JSONs: +5.6 per generation [+3.0, +8.2] over generations 2 to 14, +0.5 [-6.2, +7.2] over 14 to 20 (+4.7 [+3.1, +6.2] over all ten points). Text: "consistent with a plateau; the data cannot tell a plateau from a continued gain of about 5 Elo per generation". The abstract says "consistent with a plateau". The fits treat the rows as independent; the shared openings make that conservative. | Abstract, 7.1 |
| 2. Mechanism of inflation asserted | Both mechanisms named (stopping bias, intransitivity). The campaign table's pattern is shown (earliest stops carry the largest estimates; the seven gates of 500 pairs or more lie between -10.1 and +5.0) together with the confound: later generations also gain less (rank correlation of stop size and estimate over the 20 gates is -0.98). The mechanism is declared not isolated. A simulation of the SPRT under the curve's increments was not done (analysis outside this revision's scope; it would need the generating increments, which the curve gives only noisily). | 7.1 |
| 3. Earlier campaigns cross protocols | Removed from the main text. Appendix F states the accepted-only sum (+204.3 over 29) and the all-30 sum (+183.1), the fourth campaign's +293.6, and that the controls differ (nodes against clock), so the comparison is indicative only. | 7.1, App. F |
| 4. Openings per point | See audit item (b) below: every row uses the same first 300 openings, so the points are already paired; the text says so and says to keep the same openings for the 12-epoch comparison. | 7.1 |

### M5. The input ablation

| Point | Response | Where |
| --- | --- | --- |
| 1. Unstated facts | Added: the 407 arm is the seed network of Table 1; both arms trained cold for 24 epochs at 1e-3, not with the recipe of Section 5.3; the 237 control is not versioned; the control's data were played by generations 91 to 94 (files numbered 92 to 95); one phrase ("windows of the same size") replaces "comparable"/"equal data". The existing record that generation 95 is +18.3 [-0.2, +36.8] over generation 75 replaces "we did not measure". | 7.3, A |
| 2. Generality claim | Removed from Section 3 ("proposal that any sowing-game engine should expose move outcomes"), Section 8 ("default for sowing-game engines", ruleset alternative as something the controls separate) and Section 7.3. It is a hypothesis in Section 9 only. | 3, 7.3, 8, 9 |
| 3. Controls answer narrower questions | Rephrased: the equal-parameter control (173,019 against 173,067 parameters, recomputed) tests whether the 407 network's 33 % extra parameters over the 237 network (129,547) explain the gain; it does not test whether a much larger 237-wide network would close the gap. The 237-family 512x512 result (+37.8, about three times the parameters, random openings, qualitative) is cited as the existing capacity evidence. | 7.3, 8 |
| What the running results must show | Recorded in the plan, items 2 and 3. | plan |

### M6. Reproducibility

| Point | Response | Where |
| --- | --- | --- |
| 1. "Every record names its commit" | Withdrawn. Table A2 has a binary-commit column and Table A3 covers the other records; "unrecorded" is used where a log names no commit (the input ablation, averaging, the suite, the curve, the diagnostic, and others). Taken from the logs only. The result files carry no build field (444 files, one with a `commit` key); noted, with the future code change. The 1.12 log does name `952a23f` (the review lists it among the unrecorded ones); the table follows the log. | A |
| 2. Tag and measured binary differ | Reconciled: `v1.0` is `9b0e98c`; the measured build is `f7f3205`, its ancestor. `git diff` shows no change in `tk-core`, `tk-search`, `tk-agents`, `tk-net`, `tk-tablebase`, `tk-clock`, `tk-nnue`, `tk-eval`, `tk-book`, `tk-formats`, `bins/tk-arena-cli`, `bins/tk-selfplay`, `Cargo.lock` or the toolchain file; differences are in the book builder, `tk-engine` defaults, arena option pinning for `tkp:` agents, the protocol client and `tk-play`. | A |
| 3. Availability of the networks | Appendix A states which are not in git (curve generations 2, 4, 6, 8, 12, 14, 16, 18; `fb38-control237`; the new networks of the queues) and that they will be deposited with the archive. The plan lists them for the training machine. | A, plan |
| 4. Uncommitted inputs | Listed in the plan (queue scripts, logs, `training-hours.txt`). Appendix D quotes the 49.1 GPU hours, with a `TODO(data)` that the record is not yet in git, and says that the figure overlaps the wall-clock hours. | D, plan |

### M7. First moves and the book

| Point | Response | Where |
| --- | --- | --- |
| 1. Low-visit root estimates | Table 7 gains the child-search value (negated best reply from each child's own 1,000,000-node search) with ranks, verified in `experiments/paper/book/fb311c-gen20-v1.1.jsonl`. The `65` against `76` gap is restated: 0.32 by root value, 0.15 by child search. The two estimates of `76` differ by 0.16. **Root visit counts cannot be reported**: the book stores completed Q only; the text says so. Move `19` has a child value only in the v1.1 book (v1 has no children for it); noted under Table 7. | 7.7 |
| 2. +285.2 in the main text | Moved to Appendix F as a time-handicap check; stopped with no stopping rule; the journal holds 39 pairs (+279.6 [+201.7, +391.9]), the log's figure is for the first 37 (both recomputed from the journal); two of the 78 games ended in a timeout loss by the book side; the measured book is v1 (SHA `fd48d81d...`, commit `597cfc1`), not the v1.1 file in the tag. | F, A |
| 3. What the running tests must show | In the plan (items 6 and 7); Section 7.7 states the estimand, the 8,000-node budget ("not a long control") and the pre-stated decision rule for the two-ply matches, and the framing of the diverse-position check. | 7.7, plan |
| 4. Spearman ties | Mid-ranks used for Shambayev's categories: root against older book +0.53, root against Shambayev +0.38, older against Shambayev **+0.40** (was +0.27), child against Shambayev +0.50; the no-ties critical value 0.68 is flagged; the dependence on `19` is shown (+0.09 and +0.27 without it). | 7.7 |

### M8. Rules section

| Point | Response | Where |
| --- | --- | --- |
| Repetition as a rule | Stated as an adopted convention (2026-09-27), with what the sources say (a draw on a player's claim). The ply-cap half of Q5 is stated as open. | 2 |
| Platform differences | Both listed: no cap, no repetition draw (the bot switches it off). Appendix G rewritten. | 2, G |
| 500-ply adjudication | Stated (stones of each pit to its row's owner, tuzdik pits to the tuzdik's owner, kazans compared); seven games reached it. | 2 |

## 3. Minor concerns

| Item | Response |
| --- | --- |
| 1. "revision 1" note | Now "revision 2 in progress", responding to `review-2.md`. |
| 2. Factor 1.59 | "In one pairing" in the abstract and Section 6; the pairing is named (previous champion A against early network 3, no tablebases). |
| 3. SNR comparisons | The standard error (about 0.26 per match) is stated; the moderate band is "not distinguishable"; the re-scoring is "no detectable change". Section 3's "a balanced book is better here" softened accordingly. |
| 4. "About 500 Elo stronger" | Replaced by the generation-10 net and Table 2's +297 to +373 over previous champion A. |
| 5. `var` | Defined as the variance over pairs of the pair's mean per-game score (pair score divided by 2). |
| 6. Table 2 intervals | Binomial likelihood, anchor-relative, shared seed K = 6106: all three stated. The binomial interval is about 17 % wider for the crowning match of the champion (per-pair variance 0.358 against 0.489, recomputed from the pentanomial; the review said "about 15 %"). |
| 7. "Does not shrink" | "Shows no sign of shrinking (about +/-63 at 512,000 nodes)". |
| 8. Gate acceptance | 149 of 150 over seven campaigns; the differences in the gate's configuration (opening sets; two campaigns with 200 pairs and wider bounds) are stated, which the review did not list. |
| 9. SPRT parameters | `alpha = beta = 0.05`, bounds about +/-2.94, first look at 100 pairs, truncation at 600 counts as acceptance (generations 14 and 18). |
| 10. Margin loss | Planned 600 pairs (+17.7 [-0.2, +35.6]) primary; the extension to 1,200 (+18.3) secondary and labelled "extended". |
| 11. Value-mix control | Cited: weight 0 on the same regenerated window, -7.05 [-28.2, +14.0], sequential. |
| 12. Wilson 59-0-1 | [0.911, 0.997]; the single loss was a timeout. |
| 13. 5 s forfeits | Attributed: six in the tablebase on/off row (four by the tablebase side, two by the other), one by the generation-10 net against `ab-classic`. |
| 14. Ranking of effects; threads | Reordered by magnitude; threads described as eight times the compute; the node-doubling curve gives +127 predicted against +120.1, as an illustration on an earlier network. |
| 15. Cost to produce the champion | Table 1 note and Appendix D: the 8.37 h exclude the seed network (about 1.3 GPU hours, four generations of data); total GPU training 49.1 hours (record pending in git). |
| 16. Appendix C source | Cites `selfplay-stats.md` (A:R30), which does contain generations 16 to 20 (the README's claim was stale). Totals corrected (audit item 1). |
| 17. References | Nasu cited in Section 5.4, Eraly-ml in Sections 3 and 7.6 (year, commit and URL added); added Lc0 (cited), Texel (Chess Programming Wiki), Wilson, Rosin (PUCT), Karnin et al. (sequential halving), Bradley and Terry; Shambayev's actual title; one author-year style, alphabetical. The five added from memory are marked `TODO(ref)` (not verified against the source). |
| 18. Lapping sentence | Replaced: each full lap gives one stone to every pit, the origin included; a stone into a tuzdik goes to its owner's kazan. |
| 19. Appendix E | First row named `az-gen7`; the second row's opponent is `az-gen7`. |
| 20 to 23. DATA-RUNNING | Reflected in the plan and in the `TODO(data)` text of Sections 6, 7.1, 7.2, 7.4: terminal re-run at the budget where the effect was smallest, old binary `bf1117f`, nulls as upper bounds; 12-epoch result as one generation with paired openings; second suite overlap and selector caveat; panel binary mix. |

## 4. Statistics

| Item | Response |
| --- | --- |
| 4.1.1 `var` | Defined (minor 5). |
| 4.1.2 Pentanomials for all rows | Declined for the tables; Table A2 maps each record to its file. Table 5 now prints pentanomials and forfeits for each cell; a one-page supplementary table is not made. |
| 4.1.3 Binomial likelihood of Table 2 | Stated (Section 7.2). |
| 4.2 Multiplicity | Done uniformly: Appendix H lists the 26 comparisons that support a claim (including the 237-wide size results and threads at 1 s), applies Holm at 0.05 to p-values derived from the printed intervals, and shows 12 survivors. Not surviving, and treated as suggestive: `c_base` at 750,000 nodes (p 0.0044 against a threshold of 0.0036), the margin loss (planned pairs), averaging, 128 against 64 simulations, terminals at 1,000 nodes, tablebases, and the residual network and 512x512 perceptron at 100 ms (adjusted p about 0.30). The new comparisons join the family when they land. The family had no list before ("about 25" was unsourced, audit); it now has 26 entries. |
| 4.3 Stopping rules | Three regimes separated in Section 6 (sequential; extended after a look; ad hoc stop), with the bias each implies. |
| 4.4 Saturated scores | Section 6 says the Wilson interval ignores the pair structure. A pair-level interval was not computed: only six cells are affected and the conclusion (no discriminating power) does not change; the pentanomials are in the result files. |
| 4.5 Inflation | See M4.2. |
| 4.6 Weight of the external comparison | See M1. |

## 5. Writing and structure

| Item | Response |
| --- | --- |
| Length | **Not met.** The main text (Sections 1 to 9, tables and the header note included) is about 11,400 words by the count used in the review (8,420 at revision 1 by the same count; the tables alone are about 2,000 of them), because the corrections added caveats (control and stopping labels, the residual net's confound, the rules conventions, the child-search column, the pre-specified fit). The gate-sum argument is now stated in Section 7.1 and Appendix F, with one clause each in Sections 5.3 and 8 (it was in Sections 6, 7.1 and 8 and Appendix F); the duplicate lists of limitations are shortened. A real cut to about 7,000 words needs a decision on what to move to appendices once the pending data land (Section 7.4's reading notes, Section 7.2, the seed-network parts of Section 7.1 are the candidates). We did not cut content that a correction depends on. |
| Abstract | One paragraph of about 270 words (two paragraphs of about 400 words at revision 1; the target of 200 to 250 is not quite met): the perft and tablebase detail, the 77.6 % figure and the external comparison were removed. |
| Contributions | Four, as suggested; the recipe is folded into contribution 2 as established components; the book moves into contribution 4's last sentence. "Score intervals for saturated matches" is dropped. |
| Figures | Fig. 1, 3, 4, 5 captions corrected to what the committed figures show (Fig. 1 has no worked example; Fig. 3 has three points, with the 300 ms and 3 s added when committed; Fig. 4 as in M3.5; Fig. 5 shows root values only). **Not regenerated**; the README says Fig. 3 and 4 get regenerated with revision 2 data. Slopes on Fig. 2 and the child-search values on Fig. 5 are optional improvements, not made. |
| Claims table | Every row of the review's table is addressed above. |

## 6. Prioritised checklist

| Item | Tag | Status |
| --- | --- | --- |
| 1 | TEXT | Done (M1), conditional version kept by decision. |
| 2 | TEXT/DATA | Text done (M2); the cells themselves are pending. |
| 3 | TEXT | Done (M3), figure not regenerated. |
| 4 | TEXT | Done (M6). |
| 5 | TEXT | Done (M5.2). |
| 6 | DATA-RUNNING | Specification recorded in the plan. |
| 7 | TEXT | Done (M4.1 to 4.3). |
| 8 | TEXT | Done (M8). |
| 9 | TEXT | Done (M7.1, 7.2, 7.4). |
| 10 | TEXT | Done (M6.3, 6.4), items for the training machine in the plan. |
| 11 | TEXT | Done (Appendix H), new comparisons to be added. |
| 12 to 18 | DATA-RUNNING | Specifications recorded in the plan. |
| 19 | TEXT | Done: tree reuse reported as "adopted; no clock effect detected", a compute effect by construction at fixed nodes; kept in the Holm family because it supports a claim, flagged as not a strength component. Fig. 4 still plots it until regenerated. |
| 20 | TEXT | Done (M5.1). |
| 21 | TEXT | Abstract and contributions done; length not met (Section 5). |
| 22 | TEXT | Done (minors 2 to 13). |
| 23 | TEXT | Done, five references marked `TODO(ref)`. |
| 24 | TEXT | Done (minors 1, 15, 16, 18, 19; the broken "(A:R, solver record)" is now A:R32). |
| 25, 26 | NEW-DATA | Not done (Section 8). |

## 7. Audit findings (`audit-rev2.md`)

| Finding | Response |
| --- | --- |
| MISMATCH 1, Appendix C totals | 50 files, 859,000 games, 93,000,467 positions (A:R30). |
| MISMATCH 2, Appendix D and "stale" | The committed tables are not stale; the text cites them. The arena line keeps the committed 428 files and 104.6 h and notes 441 and 104.7 h after the 13 curve files. Table A2 R29 and `docs/paper/README.md` corrected. |
| MISMATCH 3, Wilson | [0.911, 0.997]. |
| MISMATCH 4, tree reuse clock | +8.3 [-5.0, +21.6] (400 pairs) and +5.2 [-22.3, +32.7] (100 pairs), now in Table 3. |
| MISMATCH 5, v33 gate sum | +183.1 over 30; +204.3 over the 29 accepted (Appendix F). |
| MISMATCH 6, control data | Generations 91 to 94 (files 92 to 95). |
| MISMATCH 7, legacy margin share | "55 to 57 %", naming both sources. |
| MISMATCH 8, "about 500 Elo" | See minor 4. |
| MISMATCH 9, Spearman | See M7.4. |
| MISMATCH 10, draw rate | "3.5 % in the median match, up to 9.5 % in the matches reported here". |
| UNSOURCED 1, "about 25" | Replaced by the listed 26 (Appendix H). |
| UNSOURCED 2, rules questions force redoing | Removed (limitation 5); the text says we did not assess the cost of the alternative answers. |
| R-references | "A:R, solver record" is R32; R27, R29 and R30 are now cited; the records the audit found used but unlisted are in Table A3 and the documents paragraph; gaps in the numbering (R5 to R15 and others) are left, because the numbers are cited in earlier drafts and reviews. |
| Suite SHA | LF hash as stored in git (`b23a2dd8...`) and the CRLF hash recorded in the result files (`5b3866be...`) both given in full, with the explanation. `.gitattributes` was not touched. |
| Internal consistency table | "Champion" for the generation-10 net fixed in Table 6, Section 7.5 and Section 6; for previous champion B fixed in Section 4; "early" naming fixed in Appendix E and Section 7.6; gate protocol fixed; screen/decision pair rephrased as not like for like; later-generation strength cited; book measured against book shipped stated; unmarked sequential figures marked; version label fixed; panel regeneration note added to the README. |
| Caveat (b) of 7.1 | Corrected: the arena keeps the first `--pairs` openings (`openings.truncate(pairs)`, `bins/tk-arena-cli/src/main.rs`, unchanged between `952a23f`, `f7f3205` and `v1.0`), so every 300-pair row played the same first 300 openings. Consequences checked: (i) the `sqrt(2)` statement is now an upper bound, and the slope intervals are conservative; (ii) the same holds for every suite match below 600 pairs: the joint panel (300, 150, 50 pairs, nested openings), Table 5's 1 s and 3 s cells (first 300 and first 100), Table 6 (200, 100, 50), `c_base` (150, 100), threads and tablebases (200, 100); the text states it in Section 6; (iii) no statement of the paper depended on the rows having different openings, other than caveat (b). The 600-pair matches use the whole suite. |
| Figures 1, 3, 4 | Captions fixed. |
| Figure and stats regeneration | Not repeated; the audit found the shipped figures equal to their regeneration. |

## 8. NEW-DATA items

| Item | Our view |
| --- | --- |
| 25. A 256x256 MLP trained exactly as the residual net, played at 1,000 nodes against both | Not necessary for the next round: Section 7.5 now says the result concerns these two networks and lists the control as future work. Recommended if the architecture claim is to stay anywhere in the abstract or the conclusions. A fixed-node match shares the machine freely; the training is the cost (the residual net took 3.5 GPU hours; a 256x256 net on the same 12.8 million rows should not take longer, and the run could be disk-bound as the seed network's was). |
| 26a. Ask Zhussupova which application, level and number of games | Cheap and worth doing before submission: it is the only way to turn the identification from an assumption into a fact or to drop the comparison. Not necessary for the text as it stands, which is conditional. |
| 26b. 5 to 10 games against the application's top level | Necessary only for an external sentence stronger than an anecdote. With the conditional wording, optional. If played, record W-D-L by colour, time per move, version, device and the legality replay. |

## 9. Inconsistencies found in the draft while revising (for the authors)

- The gates of two campaigns (the one that produced previous champion C, and the preset campaign) use 200 pairs, a first look at 50 and wider bounds; the revision-1 text and the review both counted them with the others as one gate. Section 5.3 now says so.
- The early-campaign network that scored +190.8 in 32 pairs and +46.6 in 60 was not a sequential result (no SPRT in the JSON); the project's notes blame its selection, not stopping. The revision-1 text used it as an example of optional stopping; Section 6 no longer does.
- The `normalise_q` "sign reversal" compared a sequential test on one network at 1,000 nodes with a clock decision on another; it is not a like-for-like reversal.
- The review's "about four times the parameters" for the 512x512 perceptron is about three times by the tensor shapes (about 390,000 against 129,547).
- A stop-size against estimate correlation of -0.98 in the final campaign's gates is confounded with the decline of the per-generation gain; it supports the stopping-bias account only weakly.
- Numbers the plan quotes (provisional 300 ms and 3 s Elo) and its reading ("from about 3 s the large one is better") were corrected in `docs/plans/paper.md`; they are not in the draft.
- Not verified: the five references marked `TODO(ref)` (cited from memory); the 49.1 GPU hours (the record is not in git); how the 300 in-book positions of the running check are drawn; the pair counts and pentanomials of the running cells.

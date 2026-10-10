# Review 1 — "A Small-Network AlphaZero for Toguz Korgool: Engine, Training Process and Measurement on One Laptop"

*Reviewer report on `docs/paper/draft.md` (first full draft, 2026-10-10), written as for IEEE Transactions on Games / ICGA Journal. The draft was not edited. Claims were spot-checked against the cited records where noted; arithmetic checks are marked "checked".*

---

## 1. Summary and recommendation

The paper describes an open AlphaZero-style engine for Toguz Korgool built and trained on a single laptop. It claims five contributions: (i) a rules core verified against the only external perft table (depth 11) plus exact retrograde tablebases up to seven stones on the board; (ii) a small-network recipe (a 173k-parameter MLP, a hand-built 407-value input that encodes the consequences of each of the nine moves, Gumbel root search with PUCT inside the tree, an MCTS-Solver, a value target mixing result and root value, an auxiliary margin head, EMA weights, a gate used only to catch catastrophes); (iii) a set of ablations with confidence intervals, each with its protocol stated, including negative results; (iv) a measurement methodology for a game whose random openings are mostly already decided, built on a balanced opening suite that raises signal-to-noise by 1.59×; and (v) a self-built opening book compared with published human opening theory.

The engineering is careful and the authors are unusually honest about what their numbers mean: protocols are stated, sequential estimates are flagged as optimistic, and negative results are reported. That is a real strength. As a journal paper, though, the draft is not ready. **Recommendation: major revision.** The main problems are: (a) the external validity of every strength claim is close to zero (self-play Elo, our-own baselines, a saturated external anchor); (b) the paper's best candidate for a novel scientific result, the move-consequence input, rests on one training seed per arm and needs sharper positioning against existing feature-engineering practice; (c) the ablation table mixes protocols, binaries and networks so much that the reader cannot rank contributions, which the paper half-admits; (d) the manuscript reads like a lab notebook, with roadmap numbers, campaign codenames and file pointers throughout, and has no figures. Most of (c) and (d) can be fixed with the data already in hand, including the new fixed-protocol training curve. (a) needs at least one new external experiment before submission.

---

## 2. Major issues

### 2.1 Novelty and positioning

1. **What is new is underspecified.** Gumbel root selection with sequential halving (Danihelka et al.), the visit-dependent `c(N)` schedule (this is the AlphaZero pseudocode's own `c_init + log((1+N+c_base)/c_base)`), the MCTS-Solver, the mixed z/q value target, EMA/SWA of weights (KataGo), tree reuse and root parallelism are all known. The paper reports them as "contributions" in the ablation table without saying which are reproductions in a new domain and which are new. The +68.0 for `c_base` should be framed as "the AlphaZero schedule, which our earlier constant-coefficient search had dropped, recovers +68 at long budgets", not as a discovery. The abstract currently lists it alongside the input as one of four gains, which overclaims.
2. **The move-consequence input is the real contribution and is undersold and under-positioned.** Hand-built inputs that report what a move would do have a long history: AlphaGo's ladder-capture and liberties-after-move features, KataGo's ladder features and its "pass-alive area" inputs, and the general "AlphaZero with domain features" literature. The paper mentions ladder features only in passing (Section 5.1) without a citation. A reviewer will ask: is this a domain trick that any mancala engine should use (then show it on a second mancala game, or at least on Kozdatu/Bestemshi, where the encoder already works), or is it evidence that small MLPs cannot learn modular sowing arithmetic (then show the capacity curve: does a larger 237-wide net close the gap at fixed nodes?). Either framing would make a stronger paper than "+182.8 at 100 ms".
3. **Gumbel inside the tree.** Gumbel MuZero uses its own deterministic non-root selection (matching the improved policy), not PUCT. Using PUCT below the root is a deviation and should be stated as such, ideally with an ablation (or at least a sentence on why the policy-improvement guarantee does not depend on it).
4. **Positioning against the only comparable system** (Zhussupova 2026, 41M parameters, 172 GPU-hours) is limited to a parameter ratio. "240 times fewer parameters" means nothing without a result against it. If weights are not obtainable, the paper must say so plainly and not make the comparison in the abstract, Discussion or title framing.
5. **The balanced-suite methodology is presented as a contribution without the relevant background.** Chess engine testing went the other way (Stockfish's fishtest moved to *unbalanced* human openings, UHO, to cut draws); the pentanomial model and SPRT for engine testing come from that community (Van den Bergh and others). The finding that in a low-draw game balanced openings beat unbalanced ones is a nice, transferable observation, but it has to be put against that practice and cited.

### 2.2 Are the contributions supported?

1. **Input 407 vs 237.** One training run per arm (seed 0 in the record), one data set per arm, and the arms' data came from *different* self-play networks. The record (`L:2026-10-06-roadmap-3.8-move-features`) shows the 237 control was trained on data from `v35b` generations 92 to 95 and the 407 arm on data from `v35b-gen75`. If those later generations are stronger, the confound works *against* the 407 arm, which strengthens the claim, but the paper does not say which way the confound points. Say it. Also add at least a second seed per arm (two cold trainings are cheap at this size) so the +167/+183 includes training variance, not only match variance.
2. **"The champion beats classical alpha-beta engines by 600 to 700 Elo."** These are the authors' own engines, tuned "by a few rounds of Texel and a small NNUE" (limitation 7), and `ab-nnue` ran 15 to 25 times below reachable speed in an internal review. This is a sanity check, not a result. It must leave the abstract or be qualified there ("our own, lightly tuned alpha-beta baselines").
3. **Opening book, +285.2.** This is not a measurement of a book in any useful sense. (i) Every game starts from the initial position, so the 37 pairs are far from independent draws from a population of openings; the pentanomial interval assumes i.i.d. pairs, and its coverage is unknown. (ii) The book side replays 1,000,000-node searches against 100 ms searches by the *same* net, which is a time-odds handicap, not a book effect. (iii) It stopped early at 37 of 200 pairs. Either drop the number or replace it with a fixed-N measurement from a set of diverse starting positions inside book coverage, at two or more controls.
4. **"The engine disagrees with human theory on the best first move."** The evidence is a difference of completed Q (0.116 vs 0.021 for `65` vs `43`; 0.116 vs −0.206 for `65` vs `76`) from one network's single search per position, with no uncertainty attached. The Spearman analysis correctly finds nothing significant. To support any statement about `65` vs `76`, play matches *from* those positions: e.g. both first moves as two-ply openings, the champion against itself, a few hundred pairs at a longer control, and compare scores. Until then, the claim belongs in the discussion as a hypothesis, not in the abstract.
5. **Strength at every time control.** The project goal (strongest at every control) and the paper's Discussion ("small network is right for a CPU clock") rest on clock results at 100 ms and 1 s, a 237-wide node-doubling curve from an older net, and an unmeasured residual-vs-MLP crossover "between 1 s and 10 s". The pending 300 ms / 3 s measurement helps, but the Discussion's headline needs a strength-vs-time figure for the *current* net.

### 2.3 Experimental design

1. **Self-play-only Elo** is the dominant weakness, and the paper says so. The fix is not more prose: it is one external head-to-head (Zhussupova's weights if available; otherwise a rated series on the public platform with a game count) or, failing both, removing every comparative framing against third-party work.
2. **Mixed protocols across ablations.** Table 7.2 mixes rnd8/suite openings, nodes/clock controls, TB on/off, decision/screen kinds and different networks (`az-p7-gen6`, `v35b-gen65`, `v34-gen60`, `fb311c-gen10`) and binaries. The "Kind" column helps, but the reader cannot compare rows. Minimum fix: split the table into (A) a *core ablation* block re-run with the final network under one protocol (suite, `nodes=1000` and `movetime=100`, fixed N, TB off), and (B) a *historical* block for components that cannot be re-run cheaply (they need a retrained network). The components that are search-side (terminals, `c_base`, tree reuse, threads, solver) can all be toggled at play time on `fb311c-gen20` and re-measured in a few hours. Training-side components (EMA, value mix, margin loss) need retraining and can stay historical with a caveat.
3. **Underpowered and saturated cells.** `c_base` at 750,000 nodes uses 100 pairs; the 5 s classical cells 50 pairs with no finite estimate; the early value-target result 24 pairs (CI +124 to +364). The paper should drop the 24-pair row from the results (move to a footnote), and for saturated matches report a score with a Wilson or Clopper-Pearson interval instead of an Elo the estimator cannot produce.
4. **Multiple comparisons.** About twenty ablation cells at 95 % with no correction. At least add a sentence on which conclusions survive a Holm or Bonferroni correction; the large ones (input, `c_base`, threads) obviously do; terminals (+22.0, lower bound +7.8), EMA (+14.5, lower bound +3.6) and tree reuse may not.
5. **Training curve until now was gate sums, which the paper itself shows are inflated up to 3×.** The new data fixes this (Section 6 below).
6. **Opening-suite circularity.** The suite was selected by `v34-gen60`'s own values. The re-scoring check is good. Also report one key result (e.g. the input ablation or the gen10→gen20 step) on a *second*, independently selected suite (e.g. scored by `fb311c-gen20` or by deep alpha-beta) to show conclusions do not depend on the selector.

### 2.4 Reproducibility

Strong in spirit (all nets, all result JSONs, seeds, configs kept), weak in practice: datasets before 2026-10-09 are gone; the committed compute table is stale; the panel and portrait were run on an older binary; there is no tagged commit. Before submission: tag the commit, state which binary (hash) produced each table, deposit the final net, suite, book and the final training window in an archive with a DOI, and give one end-to-end command that rebuilds every number in the paper from result JSONs.

### 2.5 Overclaiming

- Abstract: "Each component is ablated with confidence intervals and an explicit protocol" — true but the protocols differ; say "each with its own protocol".
- Abstract: the 600-700 Elo against classical engines and the +285.2 book figure should both go.
- Discussion: "the cheap gate accepts every generation" vs Section 5.3 "accepted 29 of 30 generations of one campaign". Make them agree.
- Discussion: "A small network is the right size for a CPU clock" is stated as a conclusion; with the crossover unmeasured it is a conclusion for clocks ≤ 1 s only.

---

## 3. Structure and clarity

1. **The paper is written for the project, not for a reader.** At roughly 11,400 words with 15 tables and no figures, it is about twice the useful length for ICGA and much denser than ToG norms. An external reader meets `fb311c-gen20`, `v35b-gen75`, `fb38-new407`, "the 3.19 campaign", "the 1.11 panel", "the 1.12 portrait", "Block E", `fb311t`, roadmap item numbers in the Record column, and file pointers like `[L:2026-10-07-roadmap-1.12-book-and-portrait]` inline. All of these must go. Proposal: name networks by role and width (e.g. *M237-A..E* for the 237-wide lineage, *M407-0* for the seed net, *M407-g10*, *M407-g20*), name experiments by what they are ("joint rating panel", "classical-engine comparison"), and move the repository pointers to a single supplementary table ("Table S1: result file for every number").
2. **The game needs a figure and a precise rule statement.** The sowing rule (in Kazakh rules the first stone goes back into the origin pit) is never stated, yet it decides why eight first moves capture exactly ten stones and why `19` captures nothing. Add a board diagram with pit numbering, kazans, a tuzdik, and one worked move with the `76` notation.
3. **Section order.** Section 2 ("why it is hard to measure") and Section 6 overlap; merge the measurement motivation into Section 6 and keep Section 2 as the game and its notation. Section 4 (perft, tablebases) is solid but contributes no Elo; compress to about half a page and move the perft table and tablebase details to an appendix. Section 7.6 (self-play statistics) and 7.7 (compute) are mostly descriptive; keep one short compute paragraph and table, move the per-dataset statistics to an appendix.
4. **Lineage table 7.1 vs panel table.** Table 7.1 (crowning matches under four protocols) is of historical interest only; the reader needs the single-scale lineage. Replace 7.1 with the new single-anchor curve plus the 1.11 panel, and move the crowning history to an appendix.
5. **Figures a reviewer expects** (none exist now):
   - Fig. 1 board and notation;
   - Fig. 2 network diagram with the two input blocks (base 200, move 9×23);
   - Fig. 3 training curve: Elo vs `fb38-new407` against generation *and* against cumulative wall-clock hours, with CIs, earlier champions as horizontal reference lines (new data);
   - Fig. 4 strength vs search budget: the panel at 1k/8k/64k/512k nodes as lines per network (log x-axis), and the strength-vs-time points when they arrive;
   - Fig. 5 ablation forest plot (one row per component, CI bars, marker shape by protocol);
   - Fig. 6 MLP vs residual vs 512×512 at fixed nodes and at clock (the "small net" argument in one picture);
   - Fig. 7 first-move values with the human ranking alongside, or a small book tree for the top lines.
6. **Table design.** Table 7.2 has nine columns and three multi-value cells (the `c_base` sweep row, the tree-reuse second row, the native-vs-ORT row); break multi-value cells into rows, drop the Record column to the supplement, and sort by size of effect within the core/historical blocks. The negative-results table has a protocol column longer than the result; same fix.
7. **Terminology.** "Elo" is used both for screening and decision figures; use "Elo (screen)" consistently or never print screen figures in the main text. "White"/"first player"; "simulations"/"nodes" (they are used as synonyms; say so once); "completed Q"/"value" in the book section; "kazan"/"store". The 2.68 µs forward pass in 5.1 becomes "about 2.5 microseconds" in the Discussion.

---

## 4. Results presentation

**Strong.** The 407 vs 237 input result (large, at two controls, decision kind); `c_base` at long budgets (two confirmations); 8 threads at 100 ms; the residual/512-wide results showing the fixed-nodes vs clock reversal (a clean, convincing pattern across two widths); the balanced-suite SNR table; the gate-sum vs decision table (a genuinely useful methodological warning); and now the fixed-protocol training curve.

**Weak or noisy.** Terminals (+22.0, one decision), EMA (+14.5, screen, rnd8, older net), tree reuse (screen and two non-significant cells), the solver (+4.6, screen, nothing at clock), native vs ORT (an implementation detail, not a contribution — move to an appendix or drop), tablebases (null), the book figure, every 5 s cell, and the 24-pair value-target row.

**Confusing.** Table 7.2's mixed row structure; Table 7.1's non-cumulative Elo column (readers will add it up despite the warning); the compute table's `.tkds` and "(20 generations without recorded seconds)"; the 7.4 node-doubling table, which describes a net three champions old and is then reinterpreted ("part of that plateau may have been the exploration schedule").

**Negative results** are a credit to the paper, but they are presented as a list of things tried. Each needs one sentence of *why it is informative*: int8 not faster at batch 1–5 because the trunk is gather-bound; the preset loses per generation but ties per hour; `normalise_q` shows screen/decision sign reversal. Group them as "methodological" (screen vs decision, gate sums, suite re-scoring) and "design" (network size, int8, preset, late-keep), and drop the `c_puct` grid (it is a tuning sweep, not a result).

**CIs and protocols.** Given almost everywhere; good. Missing: the pentanomial for most rows (give it in the supplement), and the Elo model (logistic with 400 scale) when results are saturated.

---

## 5. Minor issues

- Title: "on One Laptop" is a selling point but the GPU is used; consider "on a single consumer laptop".
- Header, "Working title. First full draft" and the conventions paragraph must go in the submission; keep the TODO markers only in the working copy.
- Abstract: "Published engine work on it is thin" — fine, but "one commercial champion program with no public description" needs the year and venue in the text it points to.
- §1: "a once-per-game permanent capture pit" is ambiguous (once per player per game). Fix as in the body.
- §1: "eight of the nine first moves capture exactly ten stones" — correct under the first-stone-in-origin rule (checked), but the rule must be stated for this to make sense.
- §2: "7 of about 164,000 recorded arena games ended at the 500-half-move cap" — this belongs in a rules appendix.
- §3: "KataGo (Wu 2019, arXiv:1902.10565 [D:roadmap])" — bracketed internal pointers inside citations; also KataGo's SWA and ladder features should be cited where the corresponding ideas appear.
- §3: "the press dates it July 2015 and a Russian encyclopaedia 2014" — this detail of dating is not needed in the paper.
- §4.1: "Depth 11 takes 10.1 s on 16 threads" — irrelevant to the paper's claims; cut or appendix.
- §5.1: "*The planning note's figure of about 130k parameters...*" — an internal note to self; delete.
- §5.1: "masked to the legal pits in the loss" but the network itself outputs nine logits; state whether masking also happens at inference (it must, for the search prior).
- §5.2: "`m = min(16, legal moves)`... In the Kazakh game `m <= 9`, so `m` has no effect" — then simply say all legal moves are candidates.
- §5.2: "`c_scale` was falsified in both directions" — "falsified" is wrong; say "values above and below 1 were worse".
- §5.2 "Tree, memory and threads" — the memory layout (72-byte Node, 12-byte Edge, chunked storage) is implementation detail; one sentence suffices.
- §5.3: "16 threads in the 3.19 campaign (12 in earlier ones)" — roadmap jargon; also irrelevant to results at fixed simulations.
- §5.3: "In all 20 generations of the 3.19 campaign the best epoch was the last" — this is a significant finding (under-training) buried in the method section; move to Results/Discussion with the plateau observation.
- §5.3 loss: the value target `0.25 z + 0.75 q` is described as "`--value-mix 0.75`, `--w-result 1.0`" — CLI flags do not belong in a paper.
- §5.4: "+194.3 ... (200 pairs, SPRT at a decision boundary; optimistic by ADR 0019 D3)" — if optimistic, do not print it as a result.
- §6: "+/-15.45 Elo at 400 pairs and +/-12.61 at 600" — two decimals is false precision.
- §6: "0.68 to 0.74 for `az` against itself" — say "fraction of pairs".
- §6 suite table: the "Elo / width" column is called "signal-to-noise ratio" in the text; name it identically.
- §6: "[CLAUDE.md; ADR 0019 addenda]" — a repository agent-instruction file cannot be cited in a paper.
- §7.1 notes: "`v35c-gen115` is a 237-wide continuation ... and not an ancestor of `fb311c`" — a lineage diagram would make this obvious.
- §7.2 `c_base` row: "nodes=180,000 ... 150 pairs" — fine, but the abstract quotes this cell without its pair count.
- §7.2 reading notes, Threads: "81 pairs reconstructed from a run log after a power cut" — a reconstructed match is not a clean decision; mark the 1,000 ms cell as such in the table, not only in the note.
- §7.3: "+1039.5 at 100 ms (200 pairs, one loss in 400 games; estimator saturated)" — print the score, not the Elo.
- §7.3: "one casual game on a public platform was won against a player rated 1938" — cut; it invites ridicule.
- §7.5: gate sum "+285.6 (computed from the CSV)" — the table's own values sum to +285.8 (checked); gens 11–20 sum to +54.2 (checked; draft +54.1). Rounding in the table vs CSV; say so or recompute.
- §7.5: "eight of ten estimates in generations 11 to 20 are positive" (checked) — but "with magnitude shrinking" needs the new curve, not gate figures.
- §7.6: the colour asymmetry of the first campaign (Black winning 92 %) is unexplained and unrelated to the final system; move to an appendix or cut.
- §7.7: "(20 generations without recorded seconds)" inside a numeric cell.
- §7.8: "an expected score of about 0.56 for White" — (1 + 0.116)/2 = 0.558 (checked); state the conversion once.
- §7.8: "contains no tuzdik ... against a coaching principle" — interesting but anecdotal; one sentence.
- §8: "a forward pass of about 2.5 microseconds" vs 2.68 in §5.1.
- §8: "the cheap gate accepts every generation" vs "29 of 30" in §5.3.
- §9.5 and §4.2: Bestemshi "21 of its 51 layers" — irrelevant to a Kazakh-only paper; one sentence in an appendix.
- References: Silver et al. 2018 is cited in the text but marked "not cited in the repository documents"; AlphaGo (2016) is missing and is needed for the ladder-feature comparison; SPRT/pentanomial references (fishtest) are missing; Lc0 needs a proper citation or removal.

---

## 6. Concrete revision plan (ordered by value)

1. **Adopt the new fixed-protocol training curve as the main training result (closes the TODO in §7.5 and the "gen20 not in the panel" TODO in §7.1).** The thirteen runs are fixed-N, no SPRT, 300 pairs, suite, `nodes=1000`, no TB, current binary, all against `fb38-new407` (checked in the result JSONs). Plot Elo against generation (0 = the anchor at 0; gens 2..20 = +73.5 … +153.4) and against cumulative wall-clock hours from the campaign CSV, with the three earlier champions as horizontal lines (−215.7, −154.1, −113.3). Points to make in the text: (i) the curve rises about +80 from gen 2 to gen 20 and flattens from gen 14–16 (+142.4, +152.7, +132.3, +153.4; adjacent differences are within ±40, i.e. noise); (ii) it cross-checks the decision matches — gen10→gen20 on the curve is +47.8 vs the decision's +52.8, and gen10 over the anchor is +105.6 vs +92.5 in the older-binary panel; (iii) it gives the honest version of the "gate sums overstate" table: gens 1–10 gate sum +285.8 vs +105.6 measured; gens 11–20 +54.2 vs +47.8. Caveats to state: one anchor (ratings relative to a single opponent are not a full rating), each row used a different seed and therefore a different 300-pair subset of the 600-opening suite (adjacent-generation differences have about √2 the per-point CI), and the 237-wide earlier champions pay no per-node penalty at fixed nodes. Replace Table 7.5's gate column with the curve, and move the gate CSV to an appendix.
2. **Rename everything for an external reader and strip repository pointers** to a supplementary "result file for every number" table. Remove roadmap numbers, campaign codenames, CLI flags, CLAUDE.md citations and internal notes.
3. **Add the figures** listed in §3.5 (board, network, training curve, strength vs budget, ablation forest, size-vs-clock, first moves).
4. **Re-run the search-side ablations on the final network under one protocol** (terminals, `c_base`, tree reuse, threads, solver, tablebases: `fb311c-gen20` against itself with one toggle, suite, fixed N 600 pairs, `nodes=1000` and `movetime=100`, plus `nodes=180,000` for `c_base`). Split Table 7.2 into a "core, one protocol" block and a "historical, retrained" block.
5. **Strengthen the input ablation**: a second training seed per arm, a 237-wide 512×512 or deeper control at fixed nodes (capacity vs features), state the direction of the data confound, and if cheap, repeat on Kozdatu to show the idea is not Kazakh-specific.
6. **Obtain one external result** (Zhussupova's network, or a rated series of tens of games on the public platform) — or remove all comparative claims to third-party work from abstract, title framing and discussion.
7. **Strength vs time**: integrate the residual-vs-champion measurement at 300 ms and 3 s when it arrives (closes, at two more points, the "crossover between 1 s and 10 s not measured" TODO in §7.2/§8/§9.2). If the residual net is ahead at 3 s, the Discussion's "small network is right for a CPU clock" must be restated as "for clocks below X"; if not, the claim extends to 3 s. Combine with the panel into one strength-vs-budget figure; drop or relegate the old 237-wide node-doubling table.
8. **Fix or drop the book claims**: replace the +285.2 with a fixed-N measurement from diverse in-book positions; support "65 vs 76" with matches from those positions, or move it to the Discussion as a hypothesis. Remove both from the abstract.
9. **Statistics hygiene**: Wilson/Clopper-Pearson score intervals for saturated matches; a multiple-comparisons sentence (Holm); drop the 24-pair row and every SPRT-stopped figure from the main text; mark the reconstructed 1 s threads cell.
10. **Positioning and related work**: AlphaGo/KataGo input features; AlphaZero's `c(N)`; Gumbel MuZero's non-root rule; fishtest UHO books, pentanomial statistics and SPRT; complete all TODO(ref).
11. **Shorten** to about 7,000 words: compress §4, merge §2 into §6, move §7.6, the lineage crowning table, the compute detail, the perft table, Bestemshi and the rules-cap discussion to appendices.
12. **Reproducibility**: tag the commit, binary hash per table, archive with DOI (net, suite, book, final training window), one rebuild command; regenerate `experiments/paper/compute.md` so the paper does not cite a stale file.

# Review 3: "A Small-Network AlphaZero for Toguz Korgool: Move-Outcome Inputs, Training and Measurement on a Single Consumer Laptop"

*Third-round referee report on `docs/paper/draft.md` (revision 2, data integrated 2026-10-13), written as for the ICGA Journal. I read the draft as a fresh submission and looked at `review-2.md` only for context; my judgements are my own and sometimes differ from it. Line numbers refer to `draft.md` in the `toguz-rev3` worktree on 2026-10-14. "Checked" means I verified a statement against the repository or did the arithmetic myself. I ran no code and edited nothing except this file.*

---

## 1. Summary and recommendation

### 1.1 What the paper claims

The paper describes an open engine for the Kazakh ruleset of Toguz Korgool, built and measured on one laptop. It has three parts: a rules core checked against an external perft table, exact endgame tablebases for up to seven stones on the board, and an AlphaZero-style agent built on a 173k-parameter MLP. The claims, roughly in the order the paper ranks them:

1. **Move-outcome input.** A 407-value input that adds, for each of the nine moves, what the sowing would do. It beats a 237-value input by about +165 Elo at 1,000 nodes (two seeds per arm, plus an equal-parameter control) and by +183 at 100 ms (one seed).
2. **Training curve.** On one fixed protocol, a 20-generation campaign gains about +80 Elo from generation 2 to 20. The champion is +153 over the seed network, and the per-generation SPRT gates overstate the gain by 2.7 times.
3. **Measurement protocol.** A balanced 600-opening suite for a game with few draws. In one pairing it raises signal-to-noise by 1.59 times.
4. **Network size and time.** A residual network beats the perceptron at fixed nodes, loses at 100 ms, and a log-linear fit puts the crossover near 0.35 s. The paper labels this suggestive.
5. **Secondary material.** Component ablations, sanity baselines, a node-doubling curve, an opening book compared with human theory, and an anecdotal game against a mobile app. Matches against three third-party programs are promised before submission (§7.6.1).

### 1.2 Recommendation: major revision

**Strengths.** This is an unusually honest manuscript:

- Every figure is labelled with its control, stopping rule and opening set.
- Negative results are kept, and saturated matches are reported as scores.
- The authors corrected several over-claims flagged by earlier referees.

ICGA readers would value a carefully measured engine for an under-studied mancala, an endgame-database contribution, and the cautionary result on chained SPRT estimates.

**Why not minor.** I cannot recommend acceptance in the current form, for five reasons:

1. **No external evidence of strength.** No figure in the paper places the engine against anyone but itself and its own lightly tuned baselines. The external matches that would fix this are still promised work (§7.6.1). For an ICGA engine paper, the open AlphaZero+NNUE engine 9Qumalaqv2 is the decisive one. I treat it as a condition of acceptance, not an optional extra (M1).
2. **The central ablation is less clean than the abstract says.** The baseline is called an "otherwise equal 237-value input", but the paper never defines that input. It is a different base encoding (checked: the repository's 237-value encoder has 11 features per pit, a 36-value tuzdik mask, kazans and a turn plane; the 407 vector's base block has 200 values). So the experiment compares two encodings, not "board" against "board plus move outcomes". The two arms were also trained on data from different players, with a recipe that is not the paper's, and the clock figure rests on one seed (M2).
3. **The multiplicity framework is ad hoc.** It is one Holm family of 49 heterogeneous comparisons, grown over the revision. It includes null-supporting tests and trivial ones, and leaves out at least one headline claim. As a result, a claim's status (for example, the time-curve crossover) depends on which unrelated experiments happened to be added (M3). Separately, the time-curve fit is called "pre-specified", but the authors' own record shows it was fixed after the two cells it hinges on had been seen (M4).
4. **The paper is about 60 % too long for what it shows.** The main text reads like a laboratory notebook: caveats, binary provenance and failed side-tests sit inline with the results. The abstract is 322 words against a 250 limit (M7; §4 below gives cuts section by section).
5. **There is a factual error and reproducibility gaps.** §7.6.1 says the rules give 81 positions at perft depth 2 and a third-party engine's 73 is wrong. The paper's own Appendix B gives 73, and 73 is correct (M5). The code has no public URL or DOI in the paper. Most result files carry no build commit. The training data of the central ablation were deleted (M6).

None of this needs a new research programme. The external matches are the only substantial work. The rest is the ablation description, about two cheap control matches, a re-designed multiplicity statement and a hard edit. If those are done I expect the next round to be minor.

### 1.3 Novelty and significance for ICGA readers

- **Move-outcome input.** Modest novelty, honestly positioned. Feeding a network the result of a computation it would otherwise have to learn has precedents:
  - AlphaGo's liberty and ladder features, which the paper cites;
  - the hand-crafted features of TD-Gammon, and afterstate representations in reinforcement learning, which it does not cite.

  The contribution is the size of the effect (+150 to +180 Elo) in a game whose missing computation is modular sowing arithmetic. That is a useful datum for anyone writing a mancala engine. Its significance would rise sharply with (a) a clean ablation of the move block alone and (b) one second sowing game. The authors have scoped (b) out. I accept that, but (a) is needed.
- **Training curve and gate inflation.** It is known in the computer-chess testing community that Elo estimates after sequential stopping are biased. The paper's specific observation, that the summed gates overstate a training curve by 2.7 times, is a good cautionary example but not a new phenomenon. It belongs in the paper as a paragraph and a figure, not as a headline contribution.
- **Balanced suite.** For a game with few draws this is a sensible inversion of the fishtest "unbalanced openings" practice. But it is supported by one pairing. It also leaves out the closest prior art: balanced or ballot-style opening sets in checkers (the 3-move ballot) and Othello (XOT). And the Van den Bergh normalized Elo, which the paper cites, already answers "how informative is a match on this opening set" in a scale-free way. As it stands this contribution is thin.
- **Engine and exact knowledge.** The tablebases (s = 0..7, with tuzdik state) are a genuine, if small, first for this game. Agreement with an external perft table to depth 11 is valuable reference data for future implementers. This is a solid ICGA-style contribution, and it is under-sold relative to the ablation sections.
- **Network size and time.** As a single confounded pair of networks, it is suggestive at best. It should not appear in the abstract.

Overall, this is a competent engineering-and-measurement paper on a new game, of the kind the ICGA Journal publishes. Its value would rise much more from one external head-to-head than from any further internal ablation.

---

## 2. Major issues

### M1. No external measurement: the matches promised in §7.6.1 are a condition of acceptance, and their design needs fixing now

**Where:** abstract (last sentence), §7.6, §7.6.1, §8 limitations 1 and 8.

**What is wrong.** Every number in the paper is self-play or against the authors' own baselines. Those baselines are lightly tuned by the authors' own account: `ab-nnue` ran 15 to 25 times below reachable speed. The only third-party opponent (Eraly-ml) is beaten 59-0-1 and tells us nothing. The mobile-app game is one game, and the paper itself contests which app it was. The casual PlayStrategy win is also one game. A reader therefore cannot tell whether this engine is strong in absolute terms or only strong relative to its own ancestors. For an ICGA engine paper that is the most important missing fact. Two public systems appeared during the work, 9Qumalaqv2 and 9qum.com, and they make the gap more visible, not less.

**How much each pending match matters:**

- **9Qumalaqv2 (open, local, AlphaZero + NNUE + tablebase): essential.** It is the only strong third-party program that can be run under the authors' protocol without anyone's permission. A fixed-N match against it at two clocks (for example 100 ms with 200 or more pairs, and 1 s) is cheap at the paper's scale. It turns the paper from "an engine measured against itself" into "an engine placed in the field". I would not accept the paper without it, whatever the result. A loss is publishable and should be reported as plainly as a win.
- **9qum.com: valuable, contingent.** If the operators allow it, even 50 to 100 pairs at the service's strongest level (1,280 simulations) would be informative. Report the result with the simulations per move it corresponds to. If they refuse, one sentence saying so is enough. It is not a condition.
- **9Q (open, classical): low value.** The paper itself calls it a weak reference. Worse, the stated reason for distrusting its rules is wrong (M5): its depth-2 perft of 73 agrees with the paper's own Appendix B. Either run it as a second sanity baseline or drop it. It should not take space in the main text.

**Design points to fix before playing,** so that the result can be interpreted:

1. **Terminal rule.** 9Qumalaqv2 ends a game when any row is empty; `tk-core` ends it when the side to move has no move. "Games where the rules differ are counted separately" is not enough. Pre-specify:
   - (a) the referee's rule as primary;
   - (b) the score under the other rule as a sensitivity analysis;
   - (c) the number of games whose outcome differs between the two.

   A program playing under a terminal rule it was not designed for is handicapped, and the reader must see by how much.
2. **Symmetry of resources.** Pre-specify, for both sides:
   - opening books, both off or both on (the draft turns off 9Qumalaqv2's book; does the champion use its own?);
   - threads and tree or hash memory per side;
   - tablebases (9Qumalaqv2 has a small one);
   - what "fixed time per move" means for an alpha-beta engine with its own time manager.
3. **Concurrency.** Do not run eight concurrent clocked pairs with an external engine whose memory and thread use you do not control. The paper already reports timeout forfeits from memory pressure at 5 s.
4. **Fixed N and family.** Set N in advance. State whether these matches join the multiplicity family or, as I recommend under M3, form their own confirmatory question.
5. **Legality replay.** Replay every game through `tk-core` and report any rejected move. 9Qumalaqv2's move generator has not been cross-checked against the perft table. Running its perft against Appendix B takes five minutes and should be reported.

**What to change.**

- Play the 9Qumalaqv2 match before submission, under a protocol written into §7.6.1 now.
- Report it in the abstract, whatever its sign. It replaces the abstract's sentence on "one indirect, anecdotal comparison".
- Move the mobile-app anecdote and the PlayStrategy casual game to an appendix (M7).

### M2. The input ablation compares two encodings, not "board" against "board plus move outcomes"

**Where:** abstract ("an otherwise equal 237-value input"), §1 contribution 1, §5.1, §7.3, §8.

**What is wrong.**

1. **The baseline input is never defined in the paper.** §5.1 describes the 407 vector as a 200-value base block plus a 207-value move block. The 237-value baseline appears only as "the 237-value input of the earlier lineage" (line 192). In the repository (`crates/tk-nnue/src/encoding.rs`) it has:
   - 18 x 11 pit features (count/9, an 8-way one-hot, parity, an `in_row` flag);
   - a 36-value tuzdik mask;
   - two kazans and a turn plane.

   That is close to the 200-value base block but not the same: the base block has distance to victory instead of kazans, and no `in_row` or turn plane. The difference is probably immaterial. But "otherwise equal" is not accurate: what was measured is "the 407 encoding over the 237 encoding", not "the move block". A reader cannot judge this without the definition.
2. **The move block itself was never ablated.** The clean experiment is the 200-value base block alone against the full 407 vector, with the same data and the same recipe. It costs two cold trainings (about 1.3 GPU hours each, by the paper's own figure) and one 600-pair fixed-node match. Without it, the headline contribution rests on an indirect comparison.
3. **The data confound runs against the 407 arm, but it is still a confound.** The two arms trained on data from different players: generation 75 of B's campaign against generations 91 to 94 of the same campaign. The authors argue that this favours the control (generation 95 over 75: +18.3 [-0.2, +36.8]). That is reasonable for strength, but self-play from different networks can also differ in distribution in ways that interact with the input. Running the base-block-only arm of item 2 on **the same files** as the 407 arm removes this confound at no extra cost.
4. **The recipe is not the paper's recipe.** Both arms are cold 24-epoch runs at 1e-3, not the warm-started six-epoch recipe of §5.3 that produced the champion. So "the largest single effect among the components" holds in a cold-start, four-generation regime. Whether the gap survives a campaign is not shown: the Table 2 step from C to the generation-10 net is confounded, as §7.3 itself says. Scope the claim: "in networks trained cold on four generations of data".
5. **The clock figure is single-seed, and "exceeds" was not tested.** Line 199 says: "The gain at the clock exceeds the gain at fixed nodes, so the extra cost of building the move features is repaid." The two figures (+182.8 against +167.3) come from different matches at different controls, and the difference was not tested; its sampling error is about +/-30. What the data support is "the gain does not shrink detectably under a 100 ms clock". In addition, the cost per evaluation of the 407 network with its encoder was never benchmarked against the 237 network. Line 216 gives multiply-accumulate counts and itself says measured times need not follow them. A two-line criterion bench of encode + forward for both inputs, at batch 1 to 5, would settle "is the cost repaid" directly.
6. **The abstract leads with the single-seed clock figure.** It should lead with the two-seed fixed-node result and give the clock figure second, marked "first seed only".

**What to change.**

- Define the 237 input in §5.1 (one sentence and a table row) and replace "otherwise equal" with an accurate description.
- Add the base-block-only ablation on the 407 arm's data. If it is not run, say plainly that the move block's own contribution is inferred from a comparison of two encodings.
- Scope the claim to the training regime used.
- Benchmark encode + forward for both inputs.
- Replace "exceeds" with "does not shrink detectably".

### M3. One growing, heterogeneous Holm family makes each claim's status arbitrary

**Where:** §6 (iii), §7.4, §7.5, §8, Appendix H.

**What is wrong.**

1. **The family mixes unrelated questions.** The input effect, eight threads, node doubling, tablebases, the book and the seed spreads all share one Holm family of 49. Holm controls the family-wise error over whatever set is chosen. When the set is "every comparison that supports a claim anywhere in the paper", a claim's status depends on how many unrelated experiments the authors chose to report.

   The draft documents this itself. Eight threads at 1 s and the terminals at 100 ms "survived" at m = 26 and no longer do at m = 46. The time-fit slope's adjusted p rose from below 0.05 to 0.090 as cells were added. Nothing about those experiments changed in between. The caption's "the family is final for this revision; a later comparison would only raise the strictness" concedes the point: adding the external matches of §7.6.1 would demote further results.
2. **Null-supporting comparisons do not belong in a family-wise correction.** Rows 41 and 44 to 49 (seed spreads, 12 epochs, the terminal re-run, the mask, tablebases) support claims of **no** effect. Holm protects against false rejections. Adding tests whose claim is a non-rejection only raises everyone else's thresholds. For those rows the relevant quantity is the interval width, an equivalence-style statement, which the text already gives ("an effect above about 17 Elo is excluded").
3. **Trivial or expected comparisons inflate the family.** Eight threads over one (twice), 2N over N (three times), and the residual network at fixed nodes (nobody doubts that a larger net wins at equal simulations) survive with z between 7 and 14 and add nothing.
4. **Headline claims are missing from the family.** The champion over the seed network (+153.4, Table 1) and the curve slope are central claims (abstract, §1 contribution 2), but neither is a family member. Nor is the balanced-suite factor of 1.59. That factor is not a hypothesis test, and its sampling error (about 0.26 per ratio, as the paper notes) is large enough that the factor needs its own interval.
5. **The survivor list contradicts the text.** Tree reuse at fixed nodes is listed as a survivor, yet line 239 explains that it is a compute effect by construction and "not a strength component". A survivor that supports no claim should not be on the list.

**What to change.** Replace the single family with a short list of **confirmatory questions**, declared in §6, each with its own small family. For example:

- (Q1) the input effect, its seeds and its capacity control;
- (Q2) the training curve: champion over seed, and the generation 10 to 20 step;
- (Q3) the residual network against the perceptron under a clock: the four cells and the fit;
- (Q4) the external matches.

Treat everything else (component ablations, threads, doubling, book, tablebases) as descriptive, with intervals and without significance language. Report null results as the effect sizes they exclude. This is more honest than the current procedure, not less: the current procedure looks strict, but its outcome depends on what the authors choose to report.

### M4. The "pre-specified" time-curve fit was specified after the cells' values were known

**Where:** abstract ("a fit fixed in advance"), §7.5 line 280 ("The analysis was fixed before the 300 ms and 3 s cells were played"), §8, Fig. 3 caption.

**What is wrong (checked).**

- The text that fixes the fit was committed in `797bb60` (2026-10-10 18:02 UTC, `docs/plans/paper.md`). The same commit says the two cells already had **provisional values**, which were not to go into the draft yet.
- `review-2.md` (§M2, line 109) quotes those provisional values, +19.1 [-28.8, +67.8] at 300 ms and +45.4 [+2.7, +89.5] at 3 s, and fits exactly this weighted log-linear model to them.
- The final values in Table 5 are identical to the provisional ones.

So the analysis was chosen after the data it analyses had been seen; indeed it was suggested by a referee who was looking at those data. That is not pre-specification, and the sentence "fixed before the 300 ms and 3 s cells were played" is contradicted by the authors' own record.

This does not make the fit wrong. A log-linear trend is a natural model, and the result (slope +35 [+12, +59] per decade, crossover 0.15 to 1.25 s) is honestly reported with its Fieller interval. But "pre-specified" and "fixed in advance" must go, the fit must be called post hoc, and it should leave the abstract.

**Other design weaknesses of this experiment:**

- Two of the four clock cells have only 100 pairs. The fit is driven by the 100 ms cell (standard error 8.9, against 22 to 25 for the 100-pair cells).
- The residual network was distilled from the champion's own late data with a different recipe (acknowledged in the draft).
- Every clock cell ran eight concurrent pairs. The two networks differ 2.4-fold in cost per node, and presumably in cache footprint, so contention can affect them differently.

**Controls.**

- For contention, a cheap check: repeat the 100 ms cell with arena `--threads 1` (or 2) for 200 pairs, and check that the sign and size hold.
- The control that would turn this section into a result rather than an anecdote is a 256x256 perceptron trained exactly like the residual network (3.5 GPU hours, currently listed as future work). If it is not run, cut the section to one paragraph plus Table 5.

### M5. A factual error in §7.6.1 that contradicts Appendix B

**Where:** §7.6.1, line 321.

**What is wrong (checked).** The text says: "Its move generator gives 73 positions at perft depth 2 where the rules of Section 2 give 81." Appendix B, the paper's own perft table (which agrees with Shambayev's external table), gives **73** leaves at depth 2, and the arithmetic confirms it. Eight of White's nine first moves capture a ten-stone Black pit (§2, line 39), which leaves Black eight legal moves. Pit 1 captures nothing and leaves Black nine. That gives 8 x 8 + 9 = 73.

So the third-party engine agrees with the paper's rules. The sentence is wrong, and so is the repository note it comes from (`docs/external-contenders.md` §10.2). In a paper whose claim to correctness rests on perft, this error has to be fixed. Fixing it also removes the stated reason for not playing 9Q.

### M6. Reproducibility: no public location, missing build provenance, deleted data for the central experiment

**Where:** Appendix A.

**What is wrong.**

1. **No URL, DOI or archive for the authors' code appears anywhere in the paper.** "Data and code availability" names directories "on the author's machine" and a git tag, but no public repository. For an "open engine" (abstract; §1, contribution 4) that is the first thing a reader needs. The `TODO(data)` for a long-term DOI archive must be done before submission, not after. Deposit the code at tag `v1.0`, the nets, the suite, the book and the result files on Zenodo or Software Heritage.
2. **Most records name no binary.** Tables A2 and A3 say "unrecorded" for the input ablation (R4), the training curve (R26), the campaign gates (R27), averaging and others. Appendix A reconstructs `target/v1` = `f7f3205` by argument: the executable carries no commit, and one log misnames it. The authors are candid about this, but the two headline experiments (R4, R26) are among the unrecorded ones. Two cheap remedies:
   - (a) re-run one row of Table 1 and the first-seed 1,000-node input match on the tagged `v1.0` build, and show that they reproduce within noise (fixed nodes, so deterministic up to the agents' seeds);
   - (b) publish SHA-256 hashes of the executables that still exist.
3. **The training data of the input ablation were deleted.** Datasets from before 2026-10-09 were deleted. The arms of §7.3 trained on generations of the campaign that produced previous champion B, which predates that cut-off. The text says the data "could be regenerated with fixed seeds". If self-play is deterministic given seed and binary, show it once: regenerate one generation and compare its hash or row count. Otherwise the central experiment cannot be retrained from the artifact.
4. **The regeneration commands are not in the paper.** They live in `docs/paper/README.md`. A paragraph in Appendix A would suffice, stating that every table and figure is regenerated by two named scripts from the deposited result files.

### M7. Length and structure

Main text is about 11,400 words of prose (about 13,700 with tables), and the abstract is 322 words. The paper should be about 7,500 words of main text, with the abstract at or under 250. The bulk of what has to go is not results but provenance, caveats on side experiments and failed side-tests, all of which can move to the appendices without loss. §4 below gives concrete cuts, section by section.

---

## 3. Minor issues

**Claims and statistics**

1. **Normalized Elo.** §6 introduces "Elo / CI width" as a signal-to-noise ratio and notes that Elo on the suite and on random openings are on different scales. That is exactly what Van den Bergh's normalized Elo (cited) was designed for. Report nElo next to Elo for the suite comparison and the input ablation. It makes the suite claim scale-free and avoids inventing a statistic.
2. **Balanced suite.** At fixed nodes, three to five more pairings at different strength gaps (for example from Table 2) cost little machine time. They would turn "1.59 in one pairing" into a range. Contribution 3 currently rests on one match per opening set.
3. **Gate inflation.** The paper cannot separate stopping bias from intransitivity, because stop size and generation are confounded (rho = -0.98). A cheap test: fixed-N 300-pair matches of generation k against k-1, for k = 1, 2, 5, 7, on the curve protocol. If they reproduce the gate estimates, intransitivity is the cause; if they shrink towards the curve, stopping bias is. Cite the statistical literature on estimation after sequential stopping (for example Whitehead 1986, *Biometrika*) rather than only the project's notes.
4. **Wilson intervals on games** (Table 6, Appendix F) ignore the pairing. A pentanomial interval on the score comes from the same data at no cost. Use it, or show both.
5. **Table 2.** Its binomial likelihood gives intervals about 17 % too narrow in the one match checked, and differences between non-anchor networks need a covariance that was not computed. Either fit a pentanomial-aware model or bootstrap over pairs. Otherwise drop interval-based statements about differences between non-anchor rows (for example "the generation-10 net's lead over C shows no sign of shrinking").
6. **Tree reuse.** By the paper's own reasoning (a compute effect at fixed nodes, null under a clock), it should leave Table 3 and Fig. 4 as a strength row and become one sentence in §5.2.
7. **Tablebase forfeits.** The tablebase side lost three games on time at 100 ms, cause "not investigated". Either investigate (probe latency on a cold page cache is the obvious suspect) or drop the 100 ms champion re-run from the evidence: its interval mixes strength with a defect.
8. **Node doubling.** About +115 Elo per doubling is large by chess standards. It reflects the low draw rate and the balanced suite as much as search scaling. Say so, and give nElo.
9. **Spearman correlations** over nine moves with ties (§7.7) carry essentially no information, and the text already says none is significant. Cut the paragraph to one sentence.
10. **Gate rule wording.** Line 104, "accepted unless the null is rejected", is hard to parse when the null is `elo0 = -20`. Suggested wording: "discarded only if the SPRT accepts H0: Elo = -20; kept otherwise, including at truncation".
11. **"One of us surveyed"** (line 311): the paper has a single author.
12. **Abstract numbers.** Three decimal-precision intervals per sentence make the abstract hard to read. Round to integers and keep at most two intervals.

**Figures and tables**

13. **Fig. 2.** Overlay the cumulative sum of the gate estimates on the fixed-protocol curve. That one picture makes the paper's best methodological point (the 2.7-times overstatement) better than a paragraph does.
14. **Fig. 4** mixes opening sets and controls, includes rows that appear in no table (int8, campaign preset) and omits rows that do appear in the tables. Its caption spends about 120 words saying what it is not. Replace it with a forest plot of the confirmatory families of M3, or drop it.
15. **Fig. 5** duplicates Table 7. Keep the table, which also has the child-search values.
16. **Table numbering.** Renumber "2b" and "5b" consecutively. Tables 3 and 4 can merge into one table with a column "toggled at play time / needs retraining".
17. **Fig. 3.** Add the fitted line's confidence band, and mark the two 100-pair cells (open markers).
18. **Table 1.** Put the 300 shared openings and the correlation caveat in the caption, and note that odd generations were not measured.

**Related work**

19. **Missing prior art:**
    - balanced and ballot opening sets in checkers (the 3-move ballot) and Othello (XOT), the closest precedents for §6;
    - TD-Gammon's hand-crafted features and afterstate value functions (Sutton and Barto), as precedents for move-outcome inputs next to AlphaGo and KataGo;
    - machine-learning work on other mancalas (Awari/Oware, Kalah) beyond the solving papers;
    - KataGo's playout-cap randomisation, cited only under future work, although it bears directly on the 64-against-128 self-play simulations result.
20. **Prior Toguz Korgool programs.** Say how prior work was searched (databases; Kazakh- and Russian-language venues). Name the Pardubice computer-championship entrants if results are public, instead of citing an internal file (`docs/external-contenders.md` §9.1). Repository paths do not belong in a journal's related-work section.
21. **Search below the root.** The use of PUCT below the root, instead of Gumbel MuZero's deterministic non-root selection, is well flagged. Add one sentence on why (cost, simplicity).

**Presentation**

22. **Repetition.** Several statements recur three or four times: "fixed nodes are immune to load", "the suites are different scales", "not a measure of strength", "does not survive Holm". State each once in §6 and refer back to it.
23. **Provenance in the main text.** Binary commits, trainer commits, seeds and file names in the main text (§7.2 "binary `952a23f`", the §7.3 trainer paragraph, §7.4 "commit `bf1117f`") belong in Appendix A, as Appendix A's own first sentence promises.
24. **Before submission,** remove the header block (working copy, revision notes, the `TODO(data)` convention), every `TODO`, and the reference-list remark "Entries marked have not been verified" (no entry is marked).
25. **E-mail address.** Check that the corresponding-author address on the title block is the one the author wants the journal to use.

---

## 4. Length: what to cut or move, section by section

Word counts are prose per section, measured on the draft. The target is about 7,500 words of main text.

| Section | Now | Target | Cut or move |
| --- | ---: | ---: | --- |
| Abstract | 322 | <= 250 | Drop the time-fit sentence entirely (M4), or keep one clause: "a residual network wins at fixed nodes but not at short clocks". Drop the gate factor's detail, keeping "per-generation gates overstate the gain 2.7-fold". Give one interval per claim, rounded. Replace the anecdote sentence with the 9Qumalaqv2 result. A sketch follows the table. |
| 1 Introduction | 302 | 300 | Keep. Contribution 4 should lead with the tablebases and perft rather than the book. |
| 2 The game | 643 | 400 | Move the repetition and cap conventions, the PlayStrategy differences and the count of rules questions to Appendix G. Keep one sentence: "two terminations are project conventions (Appendix G)". |
| 3 Related work | 657 | 650 | Same length, different content: add the prior art of minor 19. Move the 9qum/9Qumalaqv2/Pardubice details to §7.6.1. |
| 4 Exact knowledge | 259 | 300 | Keep. Add the tablebase generation time (343 s) and the position counts per layer. It is the most reusable contribution and deserves the space. |
| 5.1-5.5 Method | 1,409 | 1,100 | Define the 237 input (adds about 40 words). Move the gate's history across seven campaigns (line 104, from "These gates differ in detail") to Appendix F. Move the loss-share history (line 102) to an appendix. |
| 6 Methodology | 1,547 | 650 | Move the whole second-suite paragraph (line 128 from "A second suite...", about 450 words) to a new appendix. Move the two "how such figures mislead" examples (line 130) to Appendix F. Replace the Holm summary in (iii) with the confirmatory-question list of M3 (about 80 words). Move the clock-concurrency description from §7.5 here, once. |
| 7.1 Training curve | 982 | 600 | Move the 12-epoch screen to an appendix (one sentence remains). Replace the gate-inflation paragraph with Fig. 2's overlay plus three sentences. |
| 7.2 Lineage | 702 | 300 | Move the binary-mixing check (from "**The binaries differ.**" to the end of the paragraph) to Appendix A. Keep the table and two sentences. |
| 7.3 Input | 1,118 | 900 | Move the "Trainers and recipe" paragraph to Appendix A. Add the base-block-only ablation (M2). |
| 7.4 Ablations | 1,475 | 600 | Merge Tables 3 and 4. Cut the opening paragraph and the "Reading notes" to one sentence per row. Remove tree reuse as a strength row. Drop Fig. 4 or rebuild it. |
| 7.5 Strength vs time | 1,320 | 700 | Move the 237-family replication and the clock-conditions paragraph out. Compress the fit paragraph to the estimate, the two intervals and the post hoc status. Keep Table 5b (doubling) with two sentences. |
| 7.6 Baselines and anchor | 929 | 250 | Keep Table 6 and one sentence on Eraly-ml. Move the mobile-app anecdote (four bullets plus a paragraph) and the PlayStrategy game to an appendix ("Informal games"). |
| 7.6.1 External | 270 | 400 or more | Becomes a real results section once played (M1). |
| 7.7 Book | 1,196 | 450 | Keep the in-book measurement and Table 7 with the `65`/`76` hypothesis. Move both failed empirical tests, the Spearman paragraph and the coverage notes to an appendix. Drop Fig. 5. |
| 8 Discussion | 803 | 500 | Stop restating figures. Keep "what the evidence supports" and the limitations list, the latter shortened to one line per item. |
| 9 Future work | 187 | 150 | Fine. |

Suggested abstract skeleton (about 220 words, numbers to be filled in): game and gap (1 sentence); what was built: rules core with perft, tablebases s = 0..7, 173k-parameter AlphaZero agent (1 sentence); move-outcome input, two-seed fixed-node effect with interval, equal-parameter control, regime scope (2 sentences); balanced-suite methodology (1 sentence); fixed-protocol training curve and gate overstatement (1 sentence); external result against 9Qumalaqv2 (1 sentence); open artifact with DOI (1 sentence).

---

## 5. What must change for acceptance

1. **External match (M1).** Play and report the 9Qumalaqv2 match before submission under a protocol fixed now: terminal-rule handling, symmetric resources, no concurrency, fixed N, legality replay. Put it in the abstract whatever the outcome. Report 9qum.com if permitted, and say so if refused.
2. **Input ablation (M2).** Define the 237 input. Drop "otherwise equal". Add the base-block-only ablation on the 407 arm's data, or explicitly downgrade the claim to "407 encoding over 237 encoding". Scope the effect to the cold-start regime. Replace "exceeds" with "does not shrink detectably". Benchmark encode + forward.
3. **Multiplicity (M3).** Replace the single Holm family of 49 with a few declared confirmatory questions, each with its own family. Report null results as excluded effect sizes and the rest as descriptive. Remove tree reuse from the survivors.
4. **Time fit (M4).** Remove "pre-specified" and "fixed in advance". Call the fit post hoc and take it out of the abstract. Either run the identically trained perceptron control and the low-concurrency 100 ms check, or cut §7.5's clock part to a paragraph.
5. **Perft error (M5).** Correct the §7.6.1 statement on 9Q's perft (73 is correct) and the repository note behind it.
6. **Reproducibility (M6).** Give a public URL and a DOI archive (code at `v1.0`, nets, suite, book, result files). Show one headline row reproduced on the tagged build. Demonstrate that the deleted datasets can be regenerated, or state plainly that they cannot.
7. **Length (M7).** Cut the main text to about 7,500 words and the abstract to 250 or fewer, per §4. Provenance, failed side-tests and anecdotes go to appendices.
8. **Related work.** Add the missing prior art (minor 19 and 20) and remove repository paths from the main text.

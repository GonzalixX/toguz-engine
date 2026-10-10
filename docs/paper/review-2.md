# Review 2: "A Small-Network AlphaZero for Toguz Korgool: Move-Outcome Inputs, Training and Measurement on a Single Consumer Laptop"

*Second-round referee report on `docs/paper/draft.md` at commit `2b92d15` (2026-10-10, revision 2 in progress), written as for the ICGA Journal with IEEE Transactions on Games as the secondary target. Read together with `review-1.md`, `review-1-response.md`, `docs/paper/README.md` and the "Revision 2" section of `docs/plans/paper.md`. Line numbers refer to `draft.md` at that commit. "Checked" means verified against the cited record. "Recomputed" means I redid the arithmetic from the numbers in the draft or the record. Nothing in the repository was edited apart from this file.*

---

## 1. Summary and recommendation

### 1.1 What the paper now claims

The revised manuscript presents an open AlphaZero-style engine for the Kazakh ruleset of Toguz Korgool, trained on one laptop, built around a 173,067-parameter MLP. It has four main claims:

- **The input.** A 407-value input that encodes, for each of the nine moves, what the sowing would do. Against a 237-value input it gains +167.3 at 1,000 nodes and +182.8 at 100 ms (one seed per arm).
- **The training curve.** A fixed-protocol curve of the final 20-generation campaign against its seed network: +153.4 for the champion. It is set against per-generation gate sums that overstate the gain.
- **The measurement protocol.** A balanced 600-opening suite that raises a match's signal-to-noise ratio by 1.59×.
- **Network size and time.** A residual network wins at fixed nodes, loses at 100 ms and ties at 1 s.

Secondary material: a set of component ablations, sanity baselines, an indirect comparison with a published 41M-parameter AlphaZero through a mobile application, and an exploratory opening book compared with human theory.

### 1.2 Recommendation: major revision

The revision is a substantial improvement, and the authors deserve credit for it:

- The repository jargon is gone from the main text.
- The fixed-protocol curve replaces gate sums as the training result.
- Comparative framing without a head-to-head was largely withdrawn.
- Saturated matches are reported as scores.
- Each negative result now says what it shows.
- The references were verified (commit `2b92d15` removed every `TODO(ref)`).

Most of what remains is fixable by editing. I still cannot recommend minor revision, because checking the claims against the records turned up a number of places where the text says something the evidence does not:

- A comparison row presented as an ablation is a 30-generation campaign comparison.
- Five rows are described as sequentially stopped when they were fixed-N matches.
- The classical-engine table is attributed to the champion but was played by the generation-10 network.
- The rules section states a project convention as a rule of the game.
- The reason given for declining the binary hash ("every record names its commit") is not true for the main input-ablation record or for the training curve.
- The indirect external comparison concludes "our engine is the stronger of the two" from one game and an assumption, and leaves out a piece of contrary evidence that is in the authors' own record.
- With the running time points (whose provisional values are in `docs/plans/paper.md`), the "small network is right for clocks up to about 1 s" thesis no longer matches the data.

None of these needs a large experiment. Together they mean the paper's claims and its evidence do not yet line up, and a journal reader with the artifact would find the same gaps. If the TEXT items of Section 6 are done and the running measurements are reported as specified in Section 2, I expect the next round to be minor.

### 1.3 The declined items

| Declined item | Verdict | Condition |
| --- | --- | --- |
| Kozdatu replication; generality claim removed instead | **Acceptable**, but the claim is not yet removed | Line 199 now says "we make no claim that the effect carries beyond the Kazakh rules". Line 48 still states "the proposal that any sowing-game engine should expose move outcomes (Section 8)". Line 306 still says "We propose the outcome input as a default for sowing-game engines, shown here on one ruleset" and lists "that the effect is specific to this ruleset" as an open alternative the controls would separate, which they will not. Delete both or recast them as an untested expectation. |
| Re-running `c_base` on the champion | **Acceptable** | The historical figure is already on the generation-10 network, on the suite, fixed N, with the same input, architecture and recipe lineage as the champion. The paper calls it a reproduction. Name its binary (`9072bd0` per `2026-10-07-roadmap-4.7-confirmation`, before result-valued terminals). Keep the 750,000-node cell marked suggestive (it fails the paper's own multiplicity rule, Section 4.2). |
| Re-running the solver on the champion | **Acceptable** | The decisive evidence is mechanistic: 679 missed immediate wins in 134 of 200 games before, none after; 648 in 113 games in a separate match (checked, `2026-09-24-mcts-solver-proven-wins`). Stop presenting the null Elo screen (+4.6 [-0.9, +10.2]) as the solver's "effect" and fix the broken pointer "(A:R, solver record)" (line 218). |
| Re-running tree reuse on the champion | **Acceptable only with re-framing** | The figure is on previous champion A (`v34-gen60`; the draft says "older net") with random 8-ply openings. The record states "`nodes=N` counts only the new simulations of each move" (`2026-09-27-roadmap-4.1-tree-reuse`). So at fixed nodes the carried visits are free search, and the +15.9 is by construction a compute effect. The paper's own rule (Section 6, line 131: "Search quality is measured at fixed nodes, speed with a benchmark, strength under a clock") then sends it to the clock rows, which are null (+8.3 ±25 at 100 ms, +5.2 ±50 at 1.6 s, Appendix F). Report tree reuse as "adopted; no clock effect detected". Remove it from the multiplicity survivors (line 133) and from Fig. 4 as a positive effect. |
| A binary hash per table | **Not acceptable as justified** | Line 397 says "Every record names the commit of the binary that produced it". That is false for several records, including the input ablation and the training curve (Major concern M6). The fix is cheap and is text only. |

### 1.4 Fit: ICGA Journal versus IEEE Transactions on Games

**ICGA Journal: good fit.** The journal has published exactly this kind of work:

- a full engine for one game with exact knowledge (Kalah, which the paper cites from the ICGA Journal);
- testing methodology;
- negative results from a careful engineering programme.

A self-play-only evaluation is acceptable there if every comparative claim is scoped to what was measured, which is the main thrust of this report. The length (Section 5) is within what the journal takes for a full article.

**IEEE Transactions on Games: weaker fit after this revision.** ToG reviewers value results that transfer beyond one game, and the authors have now, reasonably, withdrawn the generality claim (Kozdatu). What transfers is (a) the warning about chained sequential estimates and (b) the balanced-suite finding for low-draw games. Both are currently supported by a single pairing or a single campaign (Section 4). Without external validation or a second game, a ToG referee will likely see a careful engineering report on one game. I recommend submitting to the ICGA Journal.

---

## 2. Major concerns

### M1. The indirect external comparison is over-weighted and omits contrary evidence

**Location:** abstract (line 11, last two sentences); Section 7.6, lines 268-274; Section 8, limitation 1.

**What is wrong.**

1. **The conclusion does not follow, even under the assumption.** Line 274: "beat the level their network reports as unbeaten, so our engine is the stronger of the two."
   - Our side is one win in one game.
   - Their side is a sentence ("level 4 remains an open challenge") with no game count, colour or time control.
   - "A won 1 of 1 against X; B reports not having beaten X in an unknown number of games" ranks nothing.
   - The application may be non-deterministic, its version and device speed are uncontrolled, and our engine had 10 s per move.
2. **Contrary evidence is omitted.** The authors' own record (A:R31, `experiments/results/manual/2026-09-18_victoria-vs-togyzqumalaq-pro.md`, §2.3, caveat 1) notes that Zhussupova's repository README links three implementations: `iggamecenter.com`, `playok.com` and the Android package `kz.enu` of the Eurasian National University. None of them is `com.togyzqumalaq.mobile`, the application our engine played. The draft's only support for identifying the two is the authors' store survey and the "four levels" observation (line 272). The same record calls that observation something "no public source" confirms, with a screenshot of the level selector still pending (§2.2). A referee who opens A:R31 will see that the draft leaves out the one documented link between the other paper and a specific application, and that link points elsewhere.
3. **The game itself has caveats the paper doesn't state.**
   - It was played by `az-gen7` with the book `kazakh-az-gen7-book-fixed.tkb`, the same book family the paper reports cost a later network -292.9 (line 278).
   - It had no tablebases.
   - 135 plies were transcribed by hand.
   - The paper should say that the `.tkn` record was replayed through the rules core (legality of every move) if it was.
   - "Eight crownings older than the champion" (line 274) is correct by count. However, the chain crosses two protocol changes (random 8-ply to suite) and a lineage break (the 407-wide seed network was trained on previous champion B's data, not C's), so the transitivity is assumed, not measured.
4. **"The first author surveyed"** (line 272) reads naturally as Zhussupova, the first author of the paper discussed in the preceding bullet. Say "one of us".

**Why it matters.** It is the only third-party claim in the paper, it sits in the abstract, and it ranks a named author's system on a basis that does not support a ranking. This is the single change most likely to decide a referee's view of the paper's judgement.

**Change that resolves it.**

- Remove it from the abstract.
- Delete "so our engine is the stronger of the two" and any ranking language.
- Disclose the README links.
- Reduce Section 7.6's comparison to one paragraph in Discussion or a footnote, worded as "a single game against the application's top level; whether this is the application of Zhussupova (2026) is not established".
- Two cheap ways to turn the assumption into a fact:
  - Write to the author and ask which application, which level and how many games (NEW-DATA, one e-mail).
  - Play the 5 to 10 games against the top level that `docs/plans/paper.md` plans. Report W-D-L by colour, time per move, application version and device.
- Report the PlayStrategy bot window (`bot.sh` in the plan's queue) whatever its outcome, with game count, time control and opponents' ratings, and make no rating claim the count cannot carry.

### M2. Strength versus time: the small-network thesis does not match the data, and the comparison is confounded

**Location:** abstract ("Larger and residual networks win at fixed nodes and lose at short clocks; the gap closes with time"); Section 7.5, Table 5 and line 253; Fig. 3; Section 8, line 308.

**What is wrong.**

1. **The residual network's training is not described, and it differs from the champion's.** Per `2026-10-09-roadmap-3.6-res3`, `fb36-res3` was trained from scratch on the champion campaign's generations 15 to 20 (12.8 M records), for 24 epochs at learning rate 1e-3, in 3.5 GPU hours. The champion is generation 20 of a warm-started lineage at six epochs per generation. The comparison therefore confounds architecture with training data and recipe. In effect the residual net is distilled from the champion's own late data. Section 7.5 presents the result as a statement about network size.
2. **The thesis no longer matches the data.** The two running cells have provisional values recorded in `docs/plans/paper.md` ("Provisional figures"): +19.1 [-28.8, +67.8] at 300 ms and +45.4 [+2.7, +89.5] at 3 s. I fitted Elo against log10(time) by inverse-variance weighting over the four clock cells (100 ms, 300 ms, 1 s, 3 s), recomputed from the published intervals:
   - slope: +35 Elo per decade of time [+12, +59];
   - zero crossing: near 340 ms (delta-method 95 % range about 150 to 800 ms);
   - residual chi-square: 1.5 on 2 df.

   The small network is significantly better only at 100 ms. The data are consistent with parity from about a third of a second and favour the residual network at 3 s. Two readings in circulation do not match this:
   - The current text says "a conclusion for clocks up to about 1 s only" (line 253). That overstates the small network's range.
   - The plan says "from about 3 s per move the large one is better". That rests on one 100-pair cell at z ≈ 2.05, which would not survive the paper's own multiplicity rule.

   The abstract's "the gap closes with time" currently rests on -19.4 versus +8.7, a difference of 28 with z ≈ 1.89 (recomputed).
3. **Clock conditions are not reported.**
   - All clock rows run eight concurrent pairs on eight cores (`--threads 8` in `experiments/batch/runs/paper-curves/chain.sh` and in the 3.6 record). "Time per move" is therefore per-core time under shared cache and memory bandwidth, not time on an idle machine.
   - The two networks (2.4× different cost per node) may not suffer equally from contention.
   - The same setting at 5 s produced seven timeout forfeits. The 1.12 record's probable cause is "peak RAM 13.4 of 15.3 GB with eight concurrent clocked pairs", and it concludes "the 5 s rows are therefore not clean strength measurements".
   - The draft says "machine alone" without stating concurrency.

**Why it matters.** This is a headline of the abstract and the Discussion, and the project's stated goal is strength at every time control. A reader will take "small network for CPU clocks" as the paper's design lesson.

**Change that resolves it.**

- *DATA-RUNNING, reporting requirements.* Report the 300 ms and 3 s cells with pentanomials and forfeits. Replace "for clocks below X" with the pre-specified trend fit: slope and crossover, each with an interval, plus every per-cell interval.
- *TEXT.*
  - Describe the residual net's training and state the confound.
  - State the concurrency of every clock row.
  - Rewrite the abstract and Section 8 to what the fit supports: for example, "the small network is stronger at 100 ms per move; by roughly 1 s the residual network is at least as strong, and the trend favours it at longer controls".
  - Do the same for the 237-wide residual and 512×512 results (only the 100 ms cells are significant, at p ≈ 0.03 each; Section 4.2).
- *NEW-DATA, recommended; required only if the result is kept as an architecture claim.* Train a 256×256 MLP identically to the residual net (cold, generations 15 to 20, 24 epochs) and play it at 1,000 nodes against both. This separates architecture from training.

### M3. Several pieces of ablation evidence are mislabelled

**Location:** Tables 3 to 6, Fig. 4, Section 6(iii), line 201, line 233.

1. **Fixed-N rows are described as sequentially stopped.** Section 6 defines a screen as a sequential test (line 129). Line 233 says the screens' "estimate is upward-biased at stopping". But these result files all have `"sprt": null` and the planned pair count played (checked):
   - `2026-09-27-ema-vs-raw-n1000` (EMA, 600 of 600);
   - `2026-09-27-reuse-vs-fresh-n8600` (tree reuse, 600 of 600);
   - `2026-10-07-terminal-result-vs-margin-n1000` (terminals at 1,000 nodes);
   - `2026-10-05-fb-3.18-mask-vs-base-n1000` (policy mask);
   - `2026-10-09-3.6-fb36-res3-vs-fb311c-gen20-n1000` (residual at 1,000 nodes).

   They are fixed-N matches. The word "screen" in the records means "fixed-node protocol, not the clock decision", which is a property of the control, not of the stopping rule. Five rows are therefore described as having a bias they do not have, and the statement "ordered, not ranked" is wrong for them.

   **Change:** use two orthogonal labels, *control* (nodes or clock) and *stopping* (fixed N, sequential, or extended after a look). Reserve "upward-biased at stopping" for the gate, the book check and the margin-loss extension. Redo the multiplicity paragraph with the corrected labels.
2. **The "warm start" row is not an ablation.** "Warm start + window of 4 vs cold + window of 2, +76.5" (line 225) is, per `2026-09-27-roadmap-3.4-v34-warm-start-campaign`, `v34-gen60` against `v33-gen30`. That is 30 further generations under the new recipe, warm-started from the old champion, against the old champion. It confounds the recipe with 30 generations of extra self-play; the record's justification is that the cold recipe had plateaued. The same match is Appendix E's crowning of champion A and the "+76.5" of the gate-sum comparison.

   **Change:** relabel it "30 generations of the warm-start recipe over the plateaued cold-start champion". Remove it from the list of ablations that "survive" multiplicity.
3. **Table 6 is not the champion.** Line 257 says "The champion (tablebases, no book) against our own classical engines". The record (`2026-10-07-roadmap-1.12-book-and-portrait`, title "the clock portrait of `fb311c-gen10`"; line 37 "portrait's champion is `az:net=fb311c-gen10,tb`") shows the generation-10 network, on a binary that `experiments/ELO.md` marks "pre-#58". The text and Table A1 define "champion" as generation 20.

   **Change:** relabel (no re-run needed for sanity baselines). The third-party anchor sentence (line 266) already names "an early AlphaZero agent" correctly.
4. **The +197.9 step includes ten generations of training.** Line 201: "The step from the last 237-wide champion to the first 407-wide champion measured +197.9 ... which includes the margin loss and policy-mask changes made at the same time." The step is C to `fb311c-gen10`, which also includes ten generations of the final campaign (worth +105.6 over the seed on Table 1's protocol). State it.
5. **Fig. 4 does not show Tables 3 and 4** (checked against the SVG labels).
   - It plots the campaign preset, the int8 trunk and the residual network, which are not ablation rows.
   - It omits the mixed value target and the warm-start row (Table 4's only decisions), the solver, tablebases, the policy mask and 128 versus 64 simulations.
   - It groups by control (nodes or clock), not by opening set. Random-8-ply rows (EMA, tree reuse) therefore share an axis with suite rows, contradicting Section 6: "Elo on the suite and on random openings are different scales and are never compared or chained".

   **Change:** rebuild Fig. 4 from Tables 3 and 4, with the marker by opening set and the stopping label.

### M4. Training curve: "flattens" and the gate-sum inflation are asserted beyond the evidence

**Location:** abstract; Section 7.1, lines 163-167; Appendix F; Section 8 (i).

1. **"Flattens from generation 14" is not established.** I fitted inverse-variance weighted slopes to Table 1 (recomputed):
   - generations 14 to 20: +0.5 Elo per generation [-6.2, +7.2];
   - generations 2 to 14: +5.6 [+3.0, +8.2].

   The late interval contains the early rate, so the data cannot tell a plateau from continued gain at the earlier rate.

   **Change:** report the slopes with intervals and write "consistent with a plateau; the data do not exclude continued gain of about 5 Elo per generation".
2. **The cause of inflation is asserted.** Line 167: "Chained sequential estimates are therefore inflated, in the first segment by a factor of 2.7" (285.6 against 105.6, checked). Two mechanisms can produce this:
   - optional stopping;
   - intransitivity: a generation does best against its immediate predecessor, which is what every gate measures.

   Appendix F correctly says the cause "was not isolated"; the main text says otherwise. The campaign CSV holds direct evidence for stopping bias that costs nothing to show:
   - The gates that stopped earliest have the largest estimates: generation 1 (147 pairs, +40.4), 2 (100, +65.0), 5 (124, +55.1), 7 (148, +31.8).
   - Gates that ran to 500 to 600 pairs sit between -10.1 and +5.0.

   **Change:** plot stop size against estimate, or simulate the SPRT with true increments taken from the curve. Otherwise soften to "consistent with optional stopping, intransitivity, or both".
3. **The earlier-campaign comparison crosses protocols.** "Two earlier campaigns show the same pattern (sums of about +204 and +294 against fixed-N measurements of +24.4 and +76.5)" (line 167):
   - The sums are of 1,000-node gates.
   - The fixed-N figures are 100 ms decisions with tablebases (records 3.3 and 3.4). Under Section 6's own rule these may not be compared.
   - The "+204" sums only the 29 accepted v33 generations; all 30 rows of `experiments/v33-campaign-kazakh.csv` sum to +183.1 (recomputed).
   - The "+76.5" is the 30-generation comparison of M3.2.

   **Change:** state all of this, or drop the earlier campaigns from the main text.
4. **Openings per point.** Each point used a different 300-pair subset of the suite (seeds 7001 to 7013, line 165(b), checked). For the points still to come (the 12-epoch net), use the same openings as the point it is compared with, so the difference is paired.

### M5. The input ablation: unstated facts, a residual generality claim, and what the controls answer

**Location:** Section 7.3; Section 3, line 48; Section 8, line 306; abstract.

1. **Facts the reader needs and the paper omits** (all from `2026-10-06-roadmap-3.8-move-features`):
   - The 407 arm *is* the seed network `fb38-new407`, the anchor of Table 1.
   - Both arms were trained cold for 24 epochs at learning rate 1e-3, unlike the recipe of Section 5.3 (warm start, six epochs, 3e-4).
   - The control net `fb38-control237` is not versioned (record, "Files"; absent from `git ls-files data/nets/kazakh`).
   - The control's data files are generations 92 to 95 but were self-played by generations 91 to 94 (the draft says "92 to 95").
   - The abstract says "comparable data"; Section 7.3 says "equal data budgets". Use one phrase.
2. **The generality claim:** see Section 1.3.
3. **The running controls answer narrower questions than the text poses.**
   - The equal-parameter control has a 237-wide input and a 344-unit first layer. Its count is 237·344 + 344 + 344·256 + 256 + 2,827 = 173,019 parameters (recomputed), against 173,067 for the 407 net. It tests whether the 407 network's roughly 33 % more parameters explain the gain.
   - It does not test Section 8's "that a larger 237-wide network would close the gap". Either rephrase Section 8 to the question this control answers, or use the capacity data the paper already has. In the 237 family a 512×512 perceptron gained +37.8 [+25.1, +50.5] over 256×256 at 1,000 nodes (Section 7.5), about four times the parameters for a gain far below the input's. That was on random 8-ply openings: never chained, but legitimately discussed as qualitative evidence.

**What the running results must show.**

1. The training-seed spread of *each* arm as a head-to-head: `fb38-new407` against `fb38-new407-s1`, and `fb38-control237` against `fb38-control237-s1`, at fixed nodes, suite, fixed N. This is the training-variance term the interval lacks.
2. The cross-arm effect at the second seed, reported next to the first, not pooled as if it were one run.
3. 407 against the w344 control at 1,000 nodes, and at 100 ms if the authors want the clock claim. The w344 control's cost per evaluation differs; report it.
4. The trainer commit for each arm: the plan says the 237 arms use the trainer of `88c7412`, the 407 second seed the current one. A statement that loss and recipe are identical across the two is needed.

The claim stands as written if the second-seed effect falls inside the first seed's interval and the seed spread is small against +167.

### M6. Reproducibility, and the binary-hash decline

**Location:** Appendix A, lines 397-399; README.

1. **"Every record names the commit of the binary that produced it" (line 397) is not true** (checked).
   - Records that name no commit hash:
     - `2026-10-06-roadmap-3.8-move-features`, the paper's central result;
     - `2026-09-27-roadmap-3.7-ema`;
     - `2026-09-28-roadmap-1.10-opening-suite`;
     - `2026-09-27-roadmap-4.1-tree-reuse`, which names a branch only;
     - `2026-10-07-roadmap-1.12-book-and-portrait`, which `experiments/ELO.md` marks "pre-#58 binary".
   - The training curve (A:R26) has no log at all, only the driver `chain.sh`, which runs `target/v1` without naming a commit.
   - The result-file format carries no build field: of 447 files in `experiments/results/`, only `fase2-bestemshi-solve.json` contains a `"commit"` key.
   - Records that do name commits: the panel (`952a23f`), the residual net and the book (`f7f3205`), the solver (`a9e3d74`), threads (`f540b72`/`743c765`), `c_base` (`9072bd0`), value mix (`13c94c1`), margin loss (`952a23f`).
2. **The tag and the measured binary differ.** Tag `v1.0` resolves to `9b0e98c` (checked), but the clock rows, the residual comparison and the book ran on `target/v1` built from `f7f3205`. `git diff f7f3205 9b0e98c` touches 11 files under `crates/`, `bins/` and `apps/` (book building and the protocol client among them). State that search and evaluation code are identical between the two, or name the measured commit.
3. **Availability of the networks.** "All networks are in `data/nets/kazakh/`" (line 399) is true of the authors' disk, but the versioned set (`git ls-files`) excludes:
   - generations 2 to 18 of the curve;
   - the 237 control;
   - the coming `-s1`, `-w344` and `-e12` networks.

   At about 0.7 MB each they can be versioned, or they must go in the DOI deposit.
4. **Uncommitted inputs.** The plan says the queue scripts and `training-hours.txt` (49.1 GPU hours) are not in git, while Appendix D still says GPU hours are not separated (`TODO(data)`). Commit them and use the figure.

**Change (TEXT):**

- Add a commit column to Table A2, reconstructed from git history where possible and marked "unrecorded" where not.
- Correct line 397 and line 399.
- Version or deposit the networks listed above.

As a code change for the future, outside the paper: write the build commit into every result JSON.

### M7. First moves and the book: the ranking rests on low-visit estimates; the running tests need a stated estimand

**Location:** Section 7.7, Table 7, Fig. 5, lines 278-296.

1. **The ranking of moves 2 to 9 rests on low-visit estimates.** Under Gumbel sequential halving, root moves eliminated early receive few simulations, so their completed Q is a low-visit, partly completed estimate. The book's own data show how large the error is:
   - The root gives `76` a value of -0.206 for White (Table 7).
   - The 1,000,000-node search of the position after `1.76` gives Black's best reply `98` a value of +0.047 for Black, that is about -0.05 for White (`2026-10-10-book-fb311c-gen20`, "Disagreement").

   Two estimates of the same quantity differ by about 0.16, half of the "0.32" gap the draft states (line 296). **Change (TEXT, no new games):**
   - Rank the first moves also by the negated best child value from each child's own 1,000,000-node search; the book stores those positions.
   - Report the root visit count of each move.
   - Restate the `65` versus `76` gap with both estimates.
2. **The +285.2 is still in the main text.** It was stopped "once the interval was far from zero" (book record): no stopping rule at all, the weakest form of optional stopping. Section 6 says only fixed-N decisions are reported as results. Move it to Appendix F.
3. **What the running tests must show.**
   - *Book from 300 in-book positions (plies 4 to 8 of the uniform-prior book; 100 ms and 1 s).*
     - Report each control with its pentanomial.
     - State how the 300 positions were drawn (uniform over book positions at those plies, or reach-weighted); the population defines the estimand.
     - Describe the result as the practical value of precomputation at that control, not as book quality.
   - *Two-ply openings `65` and `76` (plan: champion self-play, tablebases, 8,000 nodes, 200 pairs each).*
     - In self-play both colours are the same engine, so the pair score is about 1 by construction.
     - The estimand is White's per-game score from each first move, compared between the two, with an interval from a bootstrap over pairs (games of a pair are not independent).
     - At 8,000 nodes (roughly 20 to 30 ms) this measures the champion's self-consistency at a short budget, not "a long control" as line 296 promises. Say so.
     - Pre-state the decision rule: for example, the hypothesis is supported if the White-score difference is positive with an interval excluding zero.
4. **Ties in the Spearman correlation.** Shambayev's ranking is categorical with ties ("less strong" covers four moves). State how ties were ranked (mid-ranks) and that the tabulated critical value of about 0.68 assumes no ties.

### M8. The rules section states a project convention as a rule of the game

**Location:** Section 2, line 36; Appendix G, line 489.

"A threefold repetition of the same position is also a draw" is presented as part of the rules. Per `docs/rules-open-questions.md` Q5 and ADR 0023, it is a convention the project adopted on 2026-09-27:

- The secondary sources found (Mind Sports Olympiad §1.5.5, toguzkumalak.com) describe a draw by threefold repetition *on a player's claim*.
- The ply-cap half of Q5 remains open.
- PlayStrategy does not apply the rule (ADR 0023, item 3; the bot sets `RepetitionDraw` to false).

So line 36 ("Appendix G notes the one rules difference with the public platform") and line 489 ("The 500-half-move cap is the only rules difference between the engine core and the public platform") are wrong: there are two differences. For a game journal, a misstated rule in the rules section undermines contribution 5 ("an open, verified engine").

**Change (TEXT):**

- State the repetition draw as an adopted convention, with what the sources say.
- List both platform differences.
- State the adjudication at the 500-ply cap (each player receives their row's stones), since seven arena games ended there.

---

## 3. Minor concerns

1. **Line 3.** The working-copy note still says "revision 1".
2. **Abstract, "a factor of 1.59".** That is one pairing (`v34-gen60` against `v33-gen30`). The suite re-scoring record gives SNR values of 2.73 and 2.85 for another pairing on the same kind of suite, so the factor varies with the pairing. Write "in one pairing".
3. **Line 127, "The moderately unbalanced band ... is worse here".** The SNR values are 3.70 and 3.43 from one match each. The SNR is a z-statistic divided by 3.92, so its sampling standard error is about 0.26 per match. A difference of 0.27 is not significant. Likewise "raised the ratio from 2.73 to 2.85 (+4.4 %)" is within noise; say "no detectable change".
4. **Line 127, "a champion about 500 Elo stronger".** The paper's own tables do not show this: generation 10 over A is +297.3 at 1,000 nodes (Table 2). Source it or use the panel figure.
5. **Section 6, interval formula.** Say that `var` is the per-pair variance of the per-game mean score (pair score divided by 2). As written the formula is ambiguous by a factor of 4.
6. **Table 2 intervals** come from a binomial-on-games likelihood (`python/plots/joint_rating.py`, docstring), not the pentanomial model Section 6 describes. They are relative to the pinned anchor, so a difference between two non-anchor networks needs their covariance. Two 1,000-node pairings share K = 6106 and therefore the same openings (panel record). State all three points; see Section 4.1 for the direction of the error.
7. **Line 186, "does not shrink with search".** At 512,000 nodes the interval is about ±63. Write "no evidence that it shrinks".
8. **Line 103, gate acceptance.** "79 of the 80 generations of three campaigns" picks three campaigns. Across every campaign with this gate (`v33`, `v34`, `v35a`, `v35b`, `v35c`, `fb311c`, `fb311t`), the CSVs show 149 accepted of 150 (recomputed). The full figure makes the point more strongly.
9. **Section 5.3 and the gate.** State the SPRT's α, β and bounds (the CSV's LLR stops at about ±2.95), the look schedule (generation 2 stopped at exactly 100 pairs), and that truncation at 600 counts as acceptance (generations 14 and 18 ended "continue" and were accepted).
10. **Table 4, margin loss.** Report the pre-planned first 600 pairs (+17.7) as the primary figure and the extension (+18.8; combined +18.3) as secondary.
11. **Table 4, value mix.** Cite the λ = 0 control trained on the same regenerated window (-7.05 [-28.2, +14.0], sequential screen, `2026-09-25-roadmap-3.1-value-mix`). It shows the gain is not just fresh data and strengthens the row.
12. **Line 266, Wilson interval for 59-0-1 in 60 games.** I obtain [0.911, 0.997], not [0.925, 0.999]. The single loss was a timeout (Phase 6 portrait record); say so.
13. **Line 264, forfeits.** "The 5 s runs had seven timeout forfeits in total." Attribute them, per the 1.12 record:
    - four by the tablebase side and two by the other in the tablebase-on/off row;
    - one by the AlphaZero side against `ab-classic`, which is one of its two losses there.
14. **Section 8, ranking of effects.** The ordering "followed by the exploration schedule ..., threads at short clocks" does not follow magnitude (threads +120 is above `c_base` +68). Threads are also not a component in the same sense: eight cores are eight times the compute. Express the threads result as parallel efficiency, for example against the node-doubling gain per doubling. Appendix F's +42.5 per doubling near 100 ms would predict about +127 for three ideal doublings, against +120 measured, but that curve is from an older network: state it as an illustration.
15. **Table 1's cumulative hours (8.37 h).** They exclude the seed network's training (4,791 s of GPU), its data and the lineage before it. Give the total cost to produce the champion in one sentence (Appendix D's 47.6 to 53.4 h of campaigns, plus GPU hours).
16. **Appendix C, line 436.** It cites `experiments/paper/selfplay-stats.md` for generations 16 to 20. The README says that file stops at generation 15. Regenerate it or cite the right source.
17. **References that are listed but never cited in the text:** Nasu (15) and Eraly-ml (16). Names used without a reference: Lc0 (line 205), Texel (line 107), the Wilson interval, PUCT (Rosin 2011), sequential halving (Karnin et al. 2013), and the joint-rating method (Bradley-Terry or Elo maximum likelihood). Entry 12 ("Opening article on togyzkumalak") needs the article's actual title. Entry 16 needs a year and URL. The text cites author-year; the list is numbered. Pick one style for the venue.
18. **Section 2, line 34.** "with `n >= 18` the ring is lapped and the remainder follows" is redundant with "`n - 1` pits after the origin (modulo 18)". Say instead whether the origin pit receives a stone on each lap.
19. **Appendix E.** Name the first row (`az-gen7`, crowned by an SPRT screen, per `experiments/ELO.md`) so Section 7.6's "eight crownings" can be checked.
20. **Core re-runs (DATA-RUNNING).**
    - The terminal re-run is at 1,000 nodes, where the historical effect was smallest (+13.9 [-0.1, +27.9]). The text should say so, so that a null is not read as "terminals do not matter".
    - The re-run uses the old binary `bf1117f` for the removed option (plan). Name it.
    - Report the 200-pair tablebase and threads re-runs as intervals. If null, give the upper bound ("no effect above about X Elo") rather than "no effect".
21. **12 epochs per generation (DATA-RUNNING).** The plan retrains generation 20 only (`fb311c-gen20-e12` against generation 20). Report it as a one-generation result: it shows whether the lever exists, not what a 12-epoch campaign would gain. Keep the opening subset paired with the comparison point (M4.4).
22. **Second suite (DATA-RUNNING).**
    - The suite is selected by generation 10, which plays in the generation 10 to 20 comparison run on it. Selection by a participant can bias that step: state it.
    - It is re-selected from the same 30,000 candidates as the original (same generation seed, suite record), so it is not independent. Report the number of openings the two suites share.
    - For both comparisons, report the difference between suites with its interval.
23. **Joint panel with the champion (DATA-RUNNING).** The panel's existing pairings ran on `952a23f`, before the repetition rule and result-valued terminals (worth +22.0 at 100 ms). If only the champion's pairings run on the current binary, one maximum-likelihood fit mixes binaries. Either re-run the panel on one binary at 1,000 and 8,000 nodes (cheap at fixed nodes), or state the mix and re-run one existing pairing on the new binary as a check.

---

## 4. Statistics

### 4.1 Pentanomial intervals

The model (logistic, scale 400, normal approximation on the per-pair score) is stated and appropriate, and the noise floor (about ±15 at 400 pairs) is a useful calibration. Three gaps remain:

1. **The variance term is undefined** (minor 5).
2. **The pentanomial is reported for only a few rows.** The response declined to add the rest because "they sit in the result files". That is acceptable only if Table A2 maps every printed number to its file. A one-page supplementary table of pentanomials would remove the question.
3. **The joint panel uses a different likelihood.** Table 2 uses a binomial-on-games likelihood, not the pentanomial. On this game the binomial is conservative: for the crowning match of the champion (pentanomial [65, 28, 312, 51, 144]) the per-pair variance is 0.358 against 0.489 under independent games, so binomial intervals are about 15 % too wide (recomputed). State this; it does not threaten any conclusion.

### 4.2 Multiplicity

The approximate Bonferroni check at 0.002 over "about 25" comparisons is a reasonable compromise, but it is applied selectively. Converting each published interval to a z on the score scale (recomputed):

| Group | Comparisons |
| --- | --- |
| Survive | the input (both controls); value mix (p ≈ 0.0003); the 30-generation warm-start comparison; `c_base` at 180,000 nodes (p ≈ 0.0001); threads at 100 ms; threads at 1 s (p ≈ 0.0019, not listed on line 133 though it passes, and partly reconstructed); tree reuse at fixed nodes (p ≈ 0.0015, but see Section 1.3: it is a compute effect) |
| Fail | terminals at 100 ms (p ≈ 0.0024); `c_base` at 750,000 nodes (p ≈ 0.0045); margin loss (p ≈ 0.0043); EMA (p ≈ 0.009); 128 versus 64 simulations (p ≈ 0.015, not mentioned) |
| Fail, but carry an abstract claim | the residual network at 100 ms (-19.4, p ≈ 0.029); the 512×512 perceptron at 100 ms (-26.7, p ≈ 0.028). These carry "lose at short clocks". |

Apply the rule to every comparison that supports a claim, not only to the ablation table:

- list the family in an appendix;
- use Holm, which needs nothing more than these z values;
- count the revision's new comparisons (time cells, seeds, second suite, re-runs) in the family.

### 4.3 Stopping rules

The paper's two-stage design (sequential screen, then fixed-N decision) is sound and well argued, but three different stopping regimes are blurred together:

- the gate SPRT, whose parameters are only partly stated (minor 9);
- an ad hoc stop with no rule (the book check, M7.2);
- an extension decided after a look (the margin loss, minor 10).

Five fixed-N rows are mislabelled as sequential (M3.1). The cure is the second label proposed in M3.1 and one sentence per regime on what bias it implies.

### 4.4 Saturated-score intervals

Reporting a score with a Wilson interval instead of an infinite Elo is the right move, and the six cells of Table 6 reproduce (recomputed). Two points:

1. **The unit.** A Wilson interval on games, with draws counted as half wins, ignores the pair structure. Correlation within pairs can go either way. Since the pair is the paper's unit, prefer an interval over pairs: a bootstrap over pair scores, or, for 0-loss matches, a one-sided lower bound on the per-pair score.
2. **The 59-0-1 cell** does not reproduce (minor 12).

### 4.5 Inflation of chained estimates

This is one of the paper's most useful observations, and the fixed-protocol curve is the right fix. The draft attributes the inflation to stopping without isolating it (M4.2), and supports it with cross-protocol comparisons from earlier campaigns (M4.3). The data already in the campaign CSV support the stopping explanation directly: early stops carry the large estimates. Show that relationship, or simulate the SPRT under the curve's increments. Then the claim can be stated with its mechanism rather than as an analogy.

### 4.6 The indirect external comparison: is it stated with the right weight?

**No.** It rests on three things:

- one game, by an early network with a book later shown to be harmful to other networks;
- an assumption about which application the other paper used, contradicted by the only documented link in the other paper's repository;
- a claim of "remains an open challenge" with no game count.

As evidence of relative strength between the two agents it is close to null. "Our engine won once" and "theirs did not win in an unknown number of games" are compatible with almost any ordering, and the link between the two may be false. The appropriate weight is a sentence in the Discussion or a footnote, worded as an anecdote. It does not belong in the abstract, and no ranking language should follow from it (M1). The limitation in Section 8 (limitation 1) is stated with roughly the right weight; Section 7.6 and the abstract are not.

---

## 5. Writing and structure

**Length.** At `2b92d15` the draft is 10,715 words (recounted):

| Part | Words |
| --- | ---: |
| Main text through Section 9, including tables and the working-copy note | 8,420 |
| References | 304 |
| Appendices | 1,991 |

The response to Review 1 gave about 6,750 words of prose; the main text has grown since. For the ICGA Journal this is acceptable. For ToG, or simply for readability, about 7,000 words of main text is a better target. Candidates to cut:

- Section 7.6's indirect comparison, to one paragraph (M1).
- The gate-sum argument, which appears four times (Section 6, Section 7.1, Section 8 (i), Appendix F). Keep it once in Section 7.1 with the appendix.
- Section 7.4's reading notes, which partly repeat Table 3's protocol column.
- Section 5.2's tree-memory details.
- The duplicated limitations: Section 7.3's "Limits of the evidence" and Section 8's list overlap.

**Abstract.** Two paragraphs, about 400 words. IEEE's author guidance asks for a single paragraph of roughly 150 to 250 words, and ICGA Journal abstracts are normally well under 400 words. Cut the perft and tablebase detail, the 77.6 % statistic and the external comparison. Keep: the input with its single-seed caveat, the fixed-protocol curve, the balanced suite ("in one pairing") and the corrected size/time statement (M2).

**Contribution list.** Six items is too many, and two are not contributions:

- the recipe (item 2) is, by the authors' own account, established components;
- "score intervals for saturated matches" (item 4) is standard practice.

Suggested four:

1. the move-outcome input and its controlled evaluation;
2. the fixed-protocol training curve with the warning about chained gate estimates;
3. the balanced-suite measurement protocol for a low-draw game;
4. an open engine with perft agreement and exact tablebases.

The book becomes a short exploratory section.

**Figures and tables.**

- **Fig. 1** is useful. The worked example in the text makes Section 2 self-contained.
- **Fig. 2** should carry the fitted slopes of M4.1, or at least the note that adjacent differences are within noise.
- **Fig. 3** needs per-cell pair counts in the caption and the fitted trend.
- **Fig. 4** must be rebuilt (M3.5).
- **Fig. 5** should show both value estimates of M7.1, or uncertainty bars, not single values that invite ranking.
- **Table 3:** once the re-runs land, put the champion figure in the first figure column and the historical one second.
- **Table 6:** relabel (M3.3).

**Claims against evidence.**

| Claim (location) | Status |
| --- | --- |
| Input +167 to +183, one seed (abstract, 7.3) | supported as stated; pending second seed and capacity control |
| Champion +153 over seed; curve flattens from generation 14 (abstract, 7.1) | first supported; second not established (M4.1) |
| Gate sums inflate by optional stopping (7.1, 8) | direction supported, mechanism asserted (M4.2) |
| SNR ×1.59 from the suite (abstract, 6) | supported for one pairing (minor 2) |
| Larger networks lose at short clocks; gap closes with time (abstract, 7.5, 8) | partly; confounded and not matching the trend fit (M2) |
| Warm start +76.5 (Table 4) | mislabelled: campaign comparison (M3.2) |
| Champion against classical engines (Table 6) | wrong network named (M3.3) |
| Our engine stronger than the 41M AlphaZero (7.6) | not supported (M1) |
| Engine prefers `65` over `76` by 0.32 (7.7) | the gap is overstated by the low-visit root value (M7.1) |
| Threefold repetition is a draw (2) | project convention, not a rule (M8) |
| Every record names its commit (App. A) | false for several records (M6) |

---

## 6. Prioritised checklist

Tags: **TEXT** = fixable by editing alone; **DATA-RUNNING** = covered by the measurements already running, with the reporting requirement stated; **NEW-DATA** = something new to run. NEW-DATA is kept to what is necessary or explicitly marked as recommended.

1. **TEXT.** Remove the external comparison from the abstract. Delete "so our engine is the stronger of the two" and any ranking language. Disclose that Zhussupova's repository README links `kz.enu`, `playok.com` and `iggamecenter.com`, not `com.togyzqumalaq.mobile`. Demote Section 7.6's comparison to an anecdote. Replace "the first author surveyed" (M1).
2. **TEXT, using DATA-RUNNING.** Report the 300 ms and 3 s cells with pentanomials and forfeits. Replace "for clocks below X" with a pre-specified trend fit (slope and crossover, each with an interval). Describe the residual net's training (cold, generations 15 to 20, 24 epochs) as a confound, and state that clock rows ran eight concurrent pairs. Rewrite the abstract and Section 8 to what the fit supports (M2).
3. **TEXT.** Correct the mislabelled evidence (M3):
   - fixed-N rows called screens (EMA, tree reuse, terminals at 1,000 nodes, mask, residual at 1,000 nodes);
   - the "warm start" row is a 30-generation campaign comparison;
   - Table 6 and the tablebase rows are the generation-10 network on a pre-#58 binary;
   - the +197.9 step includes ten generations of training;
   - rebuild Fig. 4 from Tables 3 and 4, with markers by opening set.
4. **TEXT.** Withdraw the reason given for the binary-hash decline. Add a commit column to Table A2 ("unrecorded" where unknown, including the input ablation and the curve). Reconcile tag `v1.0` (`9b0e98c`) with the measured binary (`f7f3205`) (M6.1-2).
5. **TEXT.** Finish the Kozdatu decline: remove "any sowing-game engine should expose move outcomes" (line 48) and "a default for sowing-game engines" plus the ruleset alternative (line 306) (Section 1.3, M5).
6. **DATA-RUNNING.** Input controls: report each arm's seed-to-seed head-to-head, the second-seed cross-arm effect alongside the first, 407 against the 344-unit control at 1,000 nodes (and 100 ms if a clock claim is made), and the trainer commit per arm. Rephrase Section 8's "a larger 237-wide network would close the gap" to the question the equal-parameter control answers, citing the existing 512×512 237 result with its scale caveat (M5.3).
7. **TEXT.** Training curve:
   - replace "flattens" with slope estimates and intervals;
   - support the stopping explanation with the stop-size-against-estimate evidence from the campaign CSV, or soften it;
   - state the protocol mismatch of the earlier-campaign comparisons and the accepted-only sum (M4.1-3).
8. **TEXT.** Rules: present threefold repetition as an adopted convention (sources describe a draw on claim), list both differences with the platform, and state the 500-ply adjudication (M8).
9. **TEXT.** First moves: add the child-search values (negated best reply from each child's own search) and root visit counts. Restate the `65`/`76` gap with both estimates. Move the +285.2 book check to Appendix F (M7.1-2).
10. **TEXT.** Reproducibility: version or deposit the curve networks (generations 2 to 18), the 237 control and the coming `-s1`, `-w344` and `-e12` networks. Correct line 399. Commit the queue scripts and `training-hours.txt` and use the GPU-hours figure in Appendix D (M6.3-4).
11. **TEXT.** Multiplicity: apply the rule uniformly, including the size results that carry abstract claims and threads at 1 s. List the family. Use Holm, and include the revision's new comparisons (Section 4.2).
12. **DATA-RUNNING.** Joint panel with the champion: either all pairings on one binary at 1,000 and 8,000 nodes, or the binary mix stated plus one existing pairing re-run on the new binary as a check (minor 23).
13. **DATA-RUNNING.** Second suite: report the overlap with the original suite (same 30,000 candidates), its SNR, the difference between suites with an interval for both comparisons, and the caveat that the selector (generation 10) plays in the generation 10 to 20 comparison (minor 22).
14. **DATA-RUNNING.** Two-ply `65`/`76` tests: report White's per-game score from each first move with a bootstrap-over-pairs interval and a pre-stated decision rule. Say the budget is 8,000 nodes, not "a long control" (M7.3).
15. **DATA-RUNNING.** Book from 300 in-book positions: both controls with pentanomials, the sampling of positions stated, and the result framed as the practical value of precomputation (M7.3).
16. **DATA-RUNNING.** Core re-runs: name the binary (`bf1117f` for terminals), say the terminal re-run is at the budget where the effect was smallest, and report nulls as upper bounds (minor 20).
17. **DATA-RUNNING.** 12 epochs: report it as a one-generation result with paired openings (minor 21).
18. **DATA-RUNNING.** PlayStrategy window (`bot.sh`): report game count, time control and opponents' ratings whatever the outcome, and make no rating claim beyond what the count supports (M1).
19. **TEXT.** Tree reuse: present it as "adopted; no clock effect detected", since the fixed-node gain is free search by construction, and remove it from the multiplicity survivors and Fig. 4's effects (Section 1.3).
20. **TEXT.** Input-ablation facts: the 407 arm is the seed network, the training was cold at 24 epochs, the data were played by generations 91 to 94, and one phrase replaces "comparable"/"equal" (M5.1).
21. **TEXT.** Abstract to one paragraph of about 200 to 250 words; contributions to four; main text toward about 7,000 words by removing the four-fold gate-sum repetition and the duplicated limitations (Section 5).
22. **TEXT.** Statistics details:
    - define `var`;
    - state the binomial likelihood, anchor-relative intervals and shared seed of Table 2;
    - give the SPRT parameters and look schedule;
    - make the margin loss's first 600 pairs primary;
    - recheck the 59-0-1 Wilson interval and note the timeout;
    - attribute the 5 s forfeits;
    - handle Spearman ties;
    - fix SNR wording ("in one pairing", no significant difference to the moderate band or after re-scoring);
    - source "about 500 Elo" (minors 2-13).
23. **TEXT.** References: cite or remove Nasu and Eraly-ml; add Lc0, Texel, Wilson, PUCT, sequential halving and the rating method; give Shambayev's real title; use one citation style (minor 17).
24. **TEXT.** Small fixes: the working-copy note says "revision 1"; the broken "(A:R, solver record)"; name `az-gen7` in Appendix E; the Appendix C source for generations 16 to 20; the redundant lapping sentence; total cost to produce the champion next to Table 1 (minors 1, 15, 16, 18, 19).
25. **NEW-DATA, recommended.** A 256×256 MLP trained identically to the residual net (cold, generations 15 to 20, 24 epochs) and played at 1,000 nodes. This is required only if the residual comparison is kept as a statement about architecture rather than about these two specific networks (M2).
26. **NEW-DATA, cheap.** Ask Zhussupova which application and level was used and how many games were played. If the planned 5 to 10 games against the application's top level are played, report W-D-L by colour, time per move, application version and the legality replay of each transcribed game (M1). Neither is required if item 1 is done; both are required for any external sentence stronger than an anecdote.

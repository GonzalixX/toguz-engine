# A Small-Network AlphaZero for Toguz Korgool: Move-Outcome Inputs, Training and Measurement on a Single Consumer Laptop

*Working copy, revision 2 in progress (2026-10-10), responding to `review-2.md` (see `review-2-response.md`; revision 1 answered `review-1.md`, see `review-1-response.md`). Target venues: IEEE Transactions on Games, ICGA Journal. `TODO(data)` marks a measurement that does not exist yet or a record not yet in the repository; it is removed before submission. Records are cited as "A:R*n*" and resolve in Appendix A (Data and code availability). Elo figures are those of the first-named side over the second, with a 95 % interval from the pentanomial normal approximation (Section 6); Table 2 uses a binomial likelihood on games instead (Section 7.2).*

---

## Abstract

Toguz Korgool (Togyzqumalaq) is a two-player mancala game with 162 stones and a permanent capture pit, the *tuzdik*; published engine work on it is thin. We present an open engine built and measured on one consumer laptop: a rules core checked against an external perft table, exact endgame tablebases, and an AlphaZero-style agent whose network is a perceptron of 173,067 parameters. Our central design contribution is the network input. Besides the board, the 407-value vector encodes each legal move's outcome (landing pit, capture, kazan gains, tuzdik creation, game end). Against an otherwise equal 237-value input it gains +182.8 Elo [+162.0, +205.0] at 100 ms per move (one training run per arm). Because most random openings are decided before the engines play, we measure on 600 balanced openings, which in one pairing raised a match's signal-to-noise ratio by a factor of 1.59. On one fixed protocol the training curve of a 20-generation campaign rises by about +80 Elo between generations 2 and 20 and is consistent with a plateau at the end; the champion stands +153 [+124, +185] above the campaign's seed network, while the per-generation acceptance tests overstate the gain of the first ten generations by a factor of 2.7. A residual network beats the small perceptron at fixed nodes, loses at 100 ms per move (not significant after multiplicity correction) and is level at 1 s; where it overtakes the small network, if anywhere, is left to a pre-specified fit on the full time curve. All strength figures are self-play figures against our own agents; one indirect, anecdotal comparison with a published system is discussed in Section 7.6.

---

## 1. Introduction

Toguz Korgool is played on two rows of nine pits ("otau") with a store ("kazan") per player and 162 stones, nine in each pit at the start. Section 2 gives the rules. Two properties make it a useful testbed. The branching factor is small (at most nine moves), but the consequences of a move are not local: a pit with 18 stones or more laps the whole ring, and a single capture can move ten stones or more. And random openings are strongly unbalanced, so a match methodology that ignores this wastes most of its games (Section 6).

**Contributions.**

1. **A move-outcome input for a small network** (Section 5.1, evaluated in Section 7.3). The input reports what each legal sowing would do. We show that it is the largest single effect among the components we measured, and position it against hand-crafted features in AlphaGo and KataGo (Section 3). The evidence is one training run per arm on one ruleset; a second seed and a capacity control are pending.
2. **A fixed-protocol training curve** of the final recipe against a single anchor, and the observation that the per-generation acceptance tests used during training badly overstate gains (Section 7.1). The recipe itself (Gumbel root search, AlphaZero's visit-dependent exploration coefficient, an MCTS-Solver, a mixed value target, weight averaging) is assembled from established components; Section 7.4 reports their effects in this domain, and we do not claim them as new.
3. **A measurement protocol for a low-draw game with unbalanced openings**: a balanced opening suite, the pair as the unit, and a rule for what may be reported (Section 6).
4. **An open, verified engine**: perft agreement with the only external table to depth 11, and exact tablebases for the real game (Section 4). An exploratory opening book compared with published human theory (Section 7.7) is reported with explicit caveats.

---

## 2. The game

![Fig. 1. The board at the initial position (nine stones in every pit) with the numbering used in the text: White's pits are numbered 1 to 9 from White's left, Black's from Black's own left (so right to left in the drawing). The arrows show the direction of sowing, counter-clockwise. No move is drawn; the move `76` is worked in the text.](figures/fig1-board.svg)

The board has two rows of nine pits and two kazans. Each player's pits are numbered 1 to 9 in the direction of sowing (counter-clockwise); the opponent's row continues the ring, so a ring position is one of 18. A move empties one of the mover's pits (never the opponent's tuzdik) and distributes its stones one per pit. **The first stone goes back into the origin pit**, the next into the following pit, and so on around the ring; the exception is a pit of exactly one stone, which moves to the next pit. A pit with `n >= 2` stones therefore ends its last stone `n - 1` pits after the origin (modulo 18). With `n >= 18` each full lap gives one stone to every pit of the ring, the origin pit included; a stone that falls into a tuzdik goes to its owner's kazan. A move is written as the origin pit and the pit where the last stone lands, in that pit's own numbering (`76`: pit 7, last stone in pit 6 of the opponent's row; a trailing `x` marks tuzdik creation).

The last stone decides the move. If it lands in an opponent pit that then holds an even number of stones, those stones are captured into the mover's kazan. If it lands in an opponent pit that then holds exactly three, that pit becomes the mover's tuzdik, with three limits: one per player per game, never the opponent's pit 9, never symmetric to the opponent's own tuzdik. Every stone later sown into a tuzdik goes to its owner's kazan. The first player to hold 82 stones wins; 81-81 is a draw.

Two further terminations are conventions that this project adopted, not rules we found in a federation text. (i) *Threefold repetition*: a game is drawn automatically when the same position occurs for the third time (it can only occur inside a capture-free stretch because kazans never decrease). The secondary sources we found, the Mind Sports Olympiad rules (§1.5.5) and toguzkumalak.com, describe a draw by threefold repetition *on a player's claim*, not an automatic one; we adopted the automatic form on 2026-09-27 (A:R1, question Q5). (ii) *A cap of 500 half-moves*: at the cap the stones left in each pit go to the owner of its row (a pit inside a tuzdik to the tuzdik's owner) and the kazans are compared; this half of Q5 is still open. Seven of about 164,000 recorded arena games ended at the cap, counted when the repetition rule was adopted. The public platform whose bot we ran (PlayStrategy) differs from the engine core in both respects: it has no cap and does not apply the repetition draw, so the bot switches the rule off (Appendix G).

The rules explain the opening. In the initial position pit `k` with nine stones ends `8` pits after the origin: the eight moves from pits 2 to 9 end in the opponent's row, making a pit of ten stones, which is even and captured. Pit 1 (`19`) ends on the mover's own side and captures nothing. Hence eight of the nine first moves capture exactly ten stones.

None of the nine recorded questions about the rules has a federation ruling. Eight remain open (one of them, Q5, only for the 500-half-move cap) and each is implemented with a documented default; one (Q3, the score when the threshold is reached) was closed by a project decision (A:R1). The paper concerns the Kazakh ruleset only.

---

## 3. Related work and positioning

**AlphaZero and learned evaluation.** AlphaGo Zero and AlphaZero replaced hand-written evaluation and rollouts with a policy/value network trained on self-play MCTS targets (Silver et al. 2017, 2018). We follow that scheme and note the established design choices we adopt rather than introduce: Gumbel root selection with sequential halving (Danihelka et al. 2022); the visit-dependent exploration coefficient `c_init + log((1 + N + c_base)/c_base)` from AlphaZero's published pseudocode; the MCTS-Solver of Winands et al. (2008); a value target mixing the game result and the search value; and exponential averaging of weights and an auxiliary margin head, in the manner of KataGo (Wu 2019). Our contribution on these is an account of their effect, in one small-network setting, under measured protocols. One deviation should be flagged: Gumbel MuZero uses its own deterministic selection below the root (matching the improved policy), whereas we use PUCT there. The root-level policy-improvement argument concerns the root choice given child values, but we did not ablate the non-root rule.

**Hand-crafted move-level inputs.** AlphaGo's inputs included features that report the result of acting on a point (capture size, liberties after the move, ladder capture and ladder escape), and KataGo added ladder features and pass-alive area (Silver et al. 2016; Wu 2019). The general lesson, that giving the network the outcome of a computation it would otherwise have to learn helps at small scale, predates our work. We apply it to a game where the missing computation is modular sowing arithmetic, and we do not claim it as a new principle; our claim is the measured size of the effect for this game, on one ruleset. Whether it carries to other sowing games is untested (Section 9).

**Mancala games.** Awari was solved by parallel retrograde analysis (Romein and Bal 2003) and Kalah by MTD(f) with endgame databases (Irving et al. 2000); our tablebases follow the Awari layering by stones in play. Neumann and Gros study how AlphaZero's strength scales with network size and compute in board games (Neumann and Gros 2022, 2024), and Jones (2021) shows that training and test-time compute trade at a stable rate, so the best network size depends on the search budget; Section 7.5 measures one instance.

**Toguz Korgool programs.** The strongest known program (Y. Shambayev's, a Pardubice world-championship winner) is not public. Zhussupova (2026) trains an AlphaZero with a 30-block residual network of 41 million parameters (172 GPU hours) and reports that it beats levels 1 to 3 of an unnamed "Togyz Qumalaq mobile app" while "level 4 remains an open challenge", without game counts. Its repository publishes code but no trained weights (checked 2026-10-10), so a direct match would require retraining it; Section 7.6 describes a single game against a mobile application, as an anecdote that cannot rank the two systems. A weaker open-source AlphaZero for the game (Eraly-ml) is our only third-party opponent (Section 7.6).

**Engine testing methodology.** Sequential probability ratio tests (Wald 1945) and the pentanomial pair model are standard in computer-chess testing (the Stockfish *fishtest* framework; Van den Bergh for the normalized-Elo and pentanomial statistics). Fishtest moved from balanced books to *unbalanced* human opening books to reduce draws between strong engines: its default book is now `UHO_Lichess_4852_v1.epd` (fishtest source, `server/fishtest/views.py`, checked 2026-10-10; Pohl's UHO collections). Toguz Korgool has the opposite problem, few draws and openings that hand the pair to one colour; random openings are clearly worse here, and a moderately unbalanced band is not better than a balanced one (Section 6).

---

## 4. Exact knowledge

**Rules engine.** A position is a 33-byte copy value; the rules are a separate value so the same code serves four variants. The only external correctness reference is Shambayev's perft table: with the default configuration all eleven depths match exactly (14,811,651,049 leaves at depth 11; table in Appendix B), as do the 1,391 games that end in exactly 11 half-moves and the four of them with final score 88:10. The match does not exercise the order of the win-threshold and no-legal-move checks, so that order has no external verification (A:R1).

**Tablebases.** Positions are grouped in layers by the number of stones left on the board `s` and solved from the smallest layer up by retrograde analysis, with strongly connected components solved first and a fixed point inside each. The real game has tables for `s = 0..7`, with tuzdik state in the key and colour symmetry exploited (5.75 GiB on disk, about 7.65 GiB of RAM at the peak of generation). We know of no other published endgame table for this game. In search they give a leaf value of +1, 0 or -1. They are reached rarely in self-play: in 300 self-play games of previous champion B (128 nodes per move, four random opening plies, argmax afterwards) 45 of 32,349 non-terminal positions (0.14 %) had seven stones or fewer, because with that few stones on the board the two kazans hold at least 155 and only a nearly level game gets there undecided (A:R2). Their effect on playing strength is not measurable in most settings (Section 7.4).

---

## 5. Method

### 5.1 The network and its input

The network reads a 407-value vector canonicalised to the side to move (a position and its colour-swapped twin give identical vectors) in two blocks:

- **Base block, 200 values.** For each of 18 canonical pits: the count divided by 9, a one-hot of the count (0 to 6 exact, 7 meaning "7 or more") and the parity; one-hots of each side's tuzdik pit; and each side's distance to victory.
- **Move-outcome block, 207 values (9 x 23).** For each of the mover's nine pits, if the move is legal: a one-hot of the landing pit over the 18 canonical pits, a capture flag, the mover's kazan gain, the rival's kazan gain, a tuzdik-creation flag and a game-ending flag. The block is zero for an illegal move.

The base block resolves counts exactly only up to six, but where a sowing lands, and so every capture and tuzdik, depends on the exact count, often far above seven. A diagnostic on the validation split of an earlier 237-wide network (187,584 records) found that the policy was predicted much worse when the played move's source pit held more than six stones: in the endgame, top-1 accuracy was 0.479 with such a pit against 0.777 without, and the loss rose from 1.008 to 1.441 (A:R3). The confound (a large pit also sows further) was not removed by the diagnostic; the ablation of Section 7.3 tests the remedy for play. The encoder is verified against a stone-by-stone oracle on random positions of all four variants.

The network is an MLP `407 -> 256 -> 256` with ReLU and three linear heads on the last hidden layer: nine policy logits (one per source pit), a `tanh` value head, and a margin head that predicts the final stone difference in units of 12 stones and is used only in training. It has 173,067 parameters (the 237-wide control network of Section 7.3 has 129,547). The policy is a softmax over the legal pits only, both in the loss and when the search forms its priors. Inference is plain `f32` Rust that gathers only the active inputs of each layer; a forward pass costs about 2.7 microseconds at batch 1. We keep the network small on purpose: at equal time every extra microsecond per evaluation is one simulation fewer (Section 7.5). We use "simulation" and "node" interchangeably for one network evaluation in the tree.

### 5.2 Search

**Root.** With a budget of `N` simulations the search samples the candidates by the Gumbel-top-k trick over `logit + g`; in Toguz Korgool all legal moves (at most nine) are candidates. It divides `N` among them by sequential halving (Karnin et al. 2013), keeping after each phase the better half by `gumbel + logit + sigma(completedQ)`, with `sigma(q) = (c_visit + max_n) c_scale q`, `c_visit = 50`, `c_scale = 1` (values of `c_scale` above and below 1 were worse). The improved policy used as a training target is `softmax(logit + sigma(completedQ))` over the legal moves. Under a clock, rounds double until the next would not fit, then the last round is sized to the remaining time.

**Inside the tree.** Non-root nodes use PUCT (Rosin 2011), `Q + c(N) P sqrt(N_parent)/(1 + n_child)` with `c(N) = c_puct + ln((1 + N + c_base)/c_base)`, `c_puct = 1.5`, `c_base = 2000` in play. Self-play keeps the constant coefficient: at 128 simulations the schedule adds at most about 0.06.

**Terminals and proofs.** A real terminal in the tree is valued by the game result for the mover (+1, 0, -1), on the same scale as the network and tablebase leaves. An earlier version valued it by the stone margin divided by 162, which made finishing a won game look worse than continuing it. An MCTS-Solver propagates exact win, draw and loss proofs with a distance; when a root move is a proven win, the shortest is played whatever the visit counts say.

**Tree.** The tree is lazily expanded and memory-capped (1 GiB by default). The Gumbel tree is a forest of one sub-arena per root candidate, so one game can run root-parallel on several threads, bit-identical to one thread at fixed nodes. The tree built for a move is reused for the next when the new position is a depth-1 or depth-2 descendant of the old root. A threefold repetition is a draw in the search.

### 5.3 Self-play and training

A generation produces 18,000 self-play games by the current champion at 128 simulations per move. The first four plies are uniformly random; moves up to ply 12 are sampled at temperature 1 from the improved policy, and the search's choice is played afterwards. A generation holds 2.04 to 2.15 million positions, each with the 407-value input, the improved policy, the game result `z`, the final margin `d` and the search's root value `q`.

Training is warm-started from the current champion on a window of the last four generations (about 8.2 to 8.5 million rows): six epochs, AdamW (weight decay 0.01), batch 1,024, learning rate 3e-4 with cosine decay, an exponential moving average of the weights (decay 0.9995) which is the exported network, and a 10 % validation split by game. The best epoch is chosen on the averaged network's validation policy plus value loss.

For improved policy `pi`, legal-pit mask, result `z`, root value `q`, margin `d`, value output `v` and margin output `m`:

```
L = CE(pi, softmax over legal pits)  +  (v - (0.25 z + 0.75 q))^2  +  0.2 * Huber_1(m, d / 12)
```

A proven win reports `q = 1`. The margin head is auxiliary and never read by the search. With an earlier squared-error margin loss in stones the margin was 55 to 57 % of the total validation loss (55 % in an internal network review, 57 % in the margin-loss comparison) and the value head 1.5 %; with the current loss the validation shares are 90.6 % policy, 3.2 % value and 6.2 % margin (generation 20). Model selection ignores the margin term.

**The gate.** After each generation the candidate plays the incumbent at 1,000 nodes (100 to 600 pairs) under a sequential probability ratio test with `elo0 = -20`, `elo1 = 0`, `alpha = beta = 0.05` (log-likelihood-ratio bounds about +/-2.94), first evaluated at 100 pairs and truncated at 600. The candidate is accepted unless the null is rejected, so a match that reaches the truncation without a verdict counts as an acceptance (generations 14 and 18 of the final campaign ended that way). A candidate is discarded only when clearly worse. The gate is a catastrophe detector, not a filter: across the seven campaigns that used a gate of this kind (150 generations) it accepted 149, the one rejection being a generation of the third campaign. These gates differ in detail: the first three of the seven used random 8-ply openings and the later four the balanced suite, and two of the seven (the campaign that produced previous champion C and the preset campaign of Appendix F) used 200 pairs, a first look at 50 and wider bounds (`elo0 = -50`, `elo1 = -10` and `0`). Self-play always uses the latest accepted network. The champion of record is chosen by a separate fixed-N match (Section 6).

### 5.4 Classical baselines

`ab-classic` is principal-variation search with a transposition table and a linear evaluation of eight feature families (kazan difference, stones in play, tuzdik pits, parity, mobility, and others) with weights tuned by Texel's method (Chess Programming Wiki). `ab-nnue` is the same search with a quantised network on a 237-value input, in the manner of Nasu (2018). Both are our own implementations, lightly tuned (`ab-nnue` ran 15 to 25 times below reachable speed in an internal review). They are sanity baselines, not the strongest alpha-beta programs possible.

### 5.5 The opening book

For each position the engine runs one fixed-node search (1,000,000 nodes, tablebases on) and stores every legal move with its completed Q (result scale, mover's view); the book plays the strict maximum. Positions are expanded by *reach probability*: the root has reach 1 and a child gets `reach x pi(move)`, with `pi` a softmax over completed Q at temperature 0.05 (the improved policy is nearly one-hot at this depth, which would give a one-line book); positions below reach `1e-4` are not expanded. Expansion is deterministic in waves of 64 positions, so the book does not depend on the number of workers. The first book took 4 hours and holds 12,073 positions; a second version adds two hours with a uniform prior over the first two plies, for 17,626 positions (A:R28).

---

## 6. Measurement methodology

**Hardware and units.** All results come from one machine: AMD Ryzen 7 8845HS (8 cores, 16 threads), 15.3 GB RAM, RTX 4060 Laptop GPU (8 GB). Self-play and matches run on the CPU with the in-process network; training runs on the GPU. The unit of a match is the *pair*: the same opening played twice with colours swapped, scoring 0, 0.5, 1, 1.5 or 2, which gives a pentanomial. With `N` pairs, `s` the mean per-game score and `var` the variance over pairs of the pair's mean per-game score (the pair score divided by 2), `elo(s) = -400 log10(1/s - 1)` (logistic model, scale 400) and the 95 % interval is `s +/- 1.96 sqrt(var/N)` mapped through `elo`. Draws are rare (3.5 % of games in the median match among the repository's result files, up to 9.5 % in the matches reported here), so the middle cell of the pentanomial (one win each) is what costs samples. The measured noise floor of the engine against itself at 100 ms per move is about +/-15 Elo at 400 pairs and +/-13 at 600. Match seeds are `1,048,576 x K` because two base seeds closer than the number of pairs traverse the same pairs. A match of `N < 600` pairs on the suite plays the first `N` openings of the suite file (the arena truncates the list; the seed changes only the agents' randomness), so matches of equal `N` share their openings.

**Why the openings matter.** In 30,000 random openings of 6 to 10 plies, scored by an engine at 20,000 nodes, 23,275 (77.6 %) had `|value| > 0.40` and only 1,488 had `|value| <= 0.10`. The suite is the first 600 of the latter, in candidate order. Measuring one pairing (previous champion A against early network 3, 1,000 nodes, 600 pairs, no tablebases) on three opening sets:

| Openings | Elo [95 % CI] | CI width | Middle cell | Elo / CI width |
| --- | --- | ---: | ---: | ---: |
| random, 8 plies | +62.6 [+49.3, +76.2] | 26.9 | 436 | 2.33 |
| balanced suite | +150.3 [+130.5, +171.1] | 40.6 | 245 | 3.70 |
| moderate, `0.15 <= \|v\| <= 0.40` | +128.6 [+110.2, +147.7] | 37.5 | 277 | 3.43 |

(A:R21.) The ratio Elo / CI width, which we call the signal-to-noise ratio, is 1.59 times higher on the balanced suite than on random openings in this pairing, worth about 2.5 times as many random-opening pairs. The ratio is a z-statistic divided by 3.92, so its sampling standard error is about 0.26 per match: the moderately unbalanced band (3.43) is not distinguishable from the suite (3.70) in this single pairing, and the factor 1.59 is itself one pairing's estimate. With few draws an unbalanced opening mostly hands the pair to its favoured colour. **Elo on the suite and on random openings are different scales and are never compared or chained** (the same pairing gave +62.6 and +150.3). The suite was selected by previous champion A, which is a circularity risk. Re-scoring the pool with the generation-10 net (+297 to +373 above A in Table 2, at 2.5 times the nodes) gave a signal-to-noise ratio of 2.85 against 2.73 for the original suite on another pairing (one measurement each, no detectable change) and found no suite opening above `|v| = 0.9`. A second suite is pending (`TODO(data)`: repeat the input ablation and the generation 10 to 20 step on a suite selected by the generation-10 net). It is re-selected from the same 30,000 candidate openings, so it is not independent of the first (the overlap will be reported), and the selector plays in the generation 10 to 20 comparison, which can bias that step.

**Control and stopping.** Every figure carries two labels. The *control* is fixed nodes (cheap, deterministic, immune to machine load; a test of search quality at equal simulations) or a clock (`movetime`; a test of strength with the cost per node charged). The *stopping* rule is fixed N (the pair count set before the match; the result files show no sequential test), sequential (a sequential probability ratio test stopped at a boundary) or extended after a look at the data. Only the last two bias the estimate: a sequential test that stops at a boundary gives an upward-biased estimate with an interval of unknown coverage, and so does an extension decided after a look. The labels are independent. Most of the cheap "screens" of this project are fixed-N matches at fixed nodes, which are unbiased but answer a different question from a clock match; the decision stage is a fixed-N clock match, and only fixed-N figures are reported as results. Where we print a sequential or extended figure we mark it "(sequential)" or "(extended)". Two examples show how such figures mislead. A change (`normalise_q`) whose sequential test stopped at +18.0 (one network, 1,000 nodes) measured -2.3 [-13.8, +9.1] in a fixed-N clock match on a later network; the two tests differ in network and control, so this is not a like-for-like reversal. An early campaign network scored +190.8 in a 32-pair match and +46.6 [-16.8, +113.3] in 60 new pairs (neither sequential: the project's notes attribute the swing most likely to how that network had been selected, ADR 0019 D7). The largest case, the per-generation gates of a training campaign, is in Section 7.1.

**Quality, speed and strength.** Search quality is measured at fixed nodes, speed with a benchmark, strength under a clock. A speedup is cashed as Elo under a clock or as wall-clock at fixed nodes, never both. Fixed-node results are immune to machine load; clock-based matches and benchmarks run only when CPU load reads below 15 %. Clock matches run eight pairs in parallel on the 8-core machine (arena `--threads 8`), each game with one single-threaded search per side: "time per move" is the time of one search under shared cache and memory bandwidth, not on an idle machine.

**Reporting conventions.** (i) Each figure carries opening set, control, stopping rule, pair count and tablebase use. (ii) When a match is saturated (almost no losses) the Elo estimator is not finite or is meaningless, so we report the game score with a Wilson (1927) 95 % interval on games. This ignores the pair structure (the two games of a pair are correlated, in either direction), so it is an approximation; a pair-level interval is not computed. (iii) The intervals in the tables are not corrected for multiplicity. Appendix H lists the 26 comparisons that support a claim in the paper (the input ablation, Tables 3 to 5 and the 237-wide size results), converts each interval to a two-sided p-value under a normal approximation on the score scale, and applies Holm's procedure at 0.05. Twelve survive, among them both input comparisons, the mixed value target, `c_base` at 180,000 nodes, eight threads at 100 ms and 1 s and the result-valued terminals at 100 ms. The others, including the margin loss, averaging, 128 against 64 simulations, `c_base` at 750,000 nodes, the terminals at 1,000 nodes, and the residual network and 512x512 perceptron at 100 ms, do not; we treat them as suggestive. The comparisons still to come join the family when they land and can only tighten the thresholds. (iv) The exceptions to fixed N are flagged where they occur: the training gate and a few older screens (sequential), the margin-loss extension (extended after seeing the first 600 pairs) and the book check (stopped at 37 of 200 pairs with no stopping rule, Appendix F).

---

## 7. Results

### 7.1 Training curve under one protocol

Table 1 and Fig. 2 give the main training result: every network of interest against the campaign's seed network, in a single protocol (1,000 nodes, the first 300 openings of the balanced suite, 300 pairs, no tablebases, fixed N, one current binary, 0 forfeits; A:R26). The seed network is a 407-wide network trained cold on four generations of data played by an earlier 237-wide champion; the final campaign warm-starts from it and runs 20 generations of the recipe of Section 5.3 (in two consecutive segments of ten generations). Previous champions A, B and C are the three 237-wide networks that held the title before the 407-wide input was adopted (A:R26, Appendix A Table A1).

| Network | Elo vs seed network [95 % CI] | Campaign hours (cumulative) |
| --- | --- | ---: |
| Generation 2 | +73.5 [+48.7, +99.0] | 0.28 |
| Generation 4 | +78.9 [+53.0, +105.8] | 1.00 |
| Generation 6 | +96.2 [+69.9, +123.7] | 1.95 |
| Generation 8 | +100.6 [+74.9, +127.3] | 2.87 |
| Generation 10 | +105.6 [+78.9, +133.6] | 3.84 |
| Generation 12 | +129.0 [+101.3, +158.3] | 4.82 |
| Generation 14 | +142.4 [+113.5, +173.3] | 5.71 |
| Generation 16 | +152.7 [+125.4, +181.9] | 6.67 |
| Generation 18 | +132.3 [+103.9, +162.4] | 7.54 |
| **Generation 20 (champion)** | **+153.4 [+124.3, +184.8]** | 8.37 |
| Previous champion C (237) | -113.3 [-141.5, -86.5] | |
| Previous champion B (237) | -154.1 [-185.3, -125.2] | |
| Previous champion A (237) | -215.7 [-249.3, -185.3] | |

*Table 1. Fixed-protocol training curve. Generation 0 is the seed network (0 by definition). The hours exclude the seed network's own training (about 1.3 GPU hours, A:R4) and the four generations of data it was trained on (about 4 minutes of self-play each).*

![Fig. 2. Fixed-protocol training curve: Elo of each even generation against the seed network at 1,000 nodes (balanced suite, 300 pairs each, 95 % intervals), with the three previous champions as horizontal reference lines (dashed, with their intervals shaded). The top axis counts cumulative self-play games.](figures/fig2-training-curve.svg)

The curve rises by about +80 Elo from generation 2 to generation 20. Inverse-variance weighted least-squares slopes, treating the rows as independent (their correlation through shared openings makes the slope intervals conservative), are +5.6 Elo per generation [+3.0, +8.2] over generations 2 to 14 and +0.5 [-6.2, +7.2] over generations 14 to 20 (+4.7 [+3.1, +6.2] over all ten points). The late slope is consistent with a plateau, but its interval contains the early rate, so the data cannot tell a plateau from a continued gain of about 5 Elo per generation. Adjacent differences (+142.4, +152.7, +132.3, +153.4 at generations 14 to 20) are within about +/-40 and are noise. The curve agrees loosely with the decision matches, which use another control (100 ms with tablebases): generation 10 to 20 is +47.8 on the curve against +52.8 [+35.9, +70.0] in the fixed-N match that crowned generation 20, and generation 10 over the seed network is +105.6 against +92.5 in an earlier joint-rating panel (Section 7.2).

**Caveats.** (a) There is one anchor; ratings relative to a single opponent are not a full rating and compress or stretch away from it. (b) Every row plays the same first 300 openings of the suite: the arena keeps the first `--pairs` openings of the file whatever the seed, and the seed changes only the agents' randomness. The rows are therefore positively correlated through the openings, and the difference of two rows has less than `sqrt(2)` times the per-point interval (`sqrt(2)` is the bound for independent rows). The level of the curve refers to those 300 openings. (c) The 237-wide previous champions are compared at fixed nodes, so differences in time per node are not charged. (d) The curve is one campaign, one seed.

**What it replaces.** During the campaign each generation was gated at 1,000 nodes. The sum of those gate estimates is +285.6 for generations 1 to 10 against +105.6 measured on the curve (a factor of 2.7), and +54.1 for generations 11 to 20 against +47.8 (A:R27). Chained sequential estimates should therefore not be used as a training curve. Two mechanisms can inflate the sum: stopping bias, and intransitivity (a generation does best against its immediate predecessor, which is all a gate measures). The campaign table shows the pattern stopping bias predicts: the gates that stopped earliest carry the largest estimates (generations 1, 2, 5 and 7, at 147, 100, 124 and 148 pairs: +40.4, +65.0, +55.1, +31.8), and the seven gates that ran to 500 pairs or more lie between -10.1 and +5.0. Later generations also gain less, however, so stop size and generation are confounded (rank correlation of stop size and estimate over the 20 gates: -0.98), and we did not isolate the mechanism. Earlier campaigns show a similar excess, but against measurements made under a different control (Appendix F); we do not rest the argument on them. Validation loss falls monotonically but on moving windows and is not a strength curve either. In all 20 generations of the final campaign the best epoch was the last of six, so more training per generation is an untested lever (`TODO(data)`: epochs per generation, one retrained generation, queued; its comparison point will use the same openings as the curve point it is compared with).

### 7.2 Single-scale lineage

A joint maximum-likelihood rating of eight networks on one protocol (balanced suite, fixed nodes, no tablebases, fixed N; previous champion A pinned at zero per budget) gives the lineage on one scale (Bradley and Terry 1952; A:R22). Pairs per pairing: 600, 300, 150 and 50 at the four budgets; the smaller matches play the first openings of the file. Three properties of the intervals: they come from a binomial likelihood on games (each pair counted as two independent games), which, in the one match we checked (the crowning match of the champion: variance per pair 0.358 against 0.489 in pair-score units), is about 17 % wider than the pentanomial interval; they are relative to the pinned anchor, so the difference of two non-anchor networks needs their covariance, which we did not compute; and two pairings at 1,000 nodes share a seed and therefore their openings.

| Network | 1,000 nodes | 8,000 nodes | 64,000 nodes | 512,000 nodes |
| --- | ---: | ---: | ---: | ---: |
| Generation-10 net (407) | +297.3 [+284.3, +310.3] | +328.4 [+309.6, +347.3] | +372.8 [+335.2, +410.4] | +349.2 [+285.7, +412.8] |
| Seed network (407) | +204.8 [+192.8, +216.8] | +210.7 [+193.8, +227.7] | - | - |
| Previous champion C (237) | +109.9 [+98.5, +121.2] | +126.2 [+110.1, +142.4] | +130.7 [+99.6, +161.9] | +111.7 [+58.7, +164.8] |
| Previous champion B (237) | +58.7 [+47.6, +69.9] | +71.5 [+55.6, +87.3] | +94.9 [+64.0, +125.8] | +72.3 [+19.6, +125.0] |
| Previous champion A (237) | 0 | 0 | 0 | 0 |
| Early network 3 (237) | -135.1 [-146.6, -123.5] | -123.4 [-139.7, -107.1] | - | - |
| Early network 2 (237) | -210.5 [-222.6, -198.3] | -191.6 [-208.6, -174.6] | - | - |
| Early network 1 (237) | -272.8 [-285.6, -260.0] | -252.5 [-270.4, -234.6] | - | - |

*Table 2. Joint rating by search budget.*

The order is the same at every budget, and the generation-10 net's lead over previous champion C (+187, +202, +242, +238) shows no sign of shrinking with search (the interval at 512,000 nodes is about +/-63). This panel used a binary built before the in-tree repetition rule and result-valued terminals, so it portrays that engine, not the final one (binary `952a23f`, A:R22); the champion is not in it (`TODO(data)`: add the champion, either re-running every pairing on one binary or stating the mix and re-running one existing pairing on the new binary as a check). The crowning history of the lineage under its changing protocols is in Appendix E; it is not a cumulative scale.

### 7.3 The move-outcome input

Two networks were trained cold on windows of the same size (four generations of 18,000 self-play games, about 1.9 million rows each), one with the 407-value input and one with the 237-value input of the earlier lineage, and played each other on the balanced suite, 600 pairs, no tablebases, fixed N (A:R4). Both were trained for 24 epochs at learning rate 1e-3, not with the recipe of Section 5.3 (warm start, six epochs, 3e-4). The 407 arm is the seed network of Table 1.

| Control | Elo of 407 over 237 [95 % CI] |
| --- | --- |
| 1,000 nodes | +167.3 [+145.9, +190.0] |
| 100 ms per move | +182.8 [+162.0, +205.0] |

The gain at the clock exceeds the gain at fixed nodes, so the extra cost of building the move features is repaid. Validation metrics on each arm's own held-out rows (not directly comparable): policy top-1 0.666 against 0.636, value MAE 0.103 against 0.112, margin MAE 8.33 against 8.73 stones.

**Limits of the evidence.** (i) One training run per arm, so the interval contains match variance but not training variance. (ii) The arms' data came from *different* self-play networks: the 407 arm trained on data played by previous champion B (generation 75 of its campaign), the 237 control on data played by generations 91 to 94 of the same campaign (the files are numbered 92 to 95). Later generations are somewhat stronger: generation 95 over generation 75 measured +18.3 [-0.2, +36.8] (1,000 nodes, suite, 600 pairs). So the control had the better data and the confound works *against* the 407 arm, by an amount small next to the effect; we cannot exclude that the different players also change the data's distribution in other ways. (iii) The 407-wide input also has more raw dimensions, so capacity and information are not separated. The control network is not versioned in git (Appendix A). `TODO(data)`, running: a second training seed per arm, reported as the seed-to-seed head-to-head of each arm and as the cross-arm effect at the second seed next to the first, not pooled; and a 237-wide control whose first hidden layer is widened to 344 units (173,019 parameters against 173,067, the 407 network's count), which tests whether the 407 network's 33 % extra parameters over the 237 network (129,547) explain the gain, at fixed nodes and with the cost per evaluation of the widened control reported. It does not test whether a much larger 237-wide network would close the gap. The only capacity evidence in the 237 family so far is a 512x512 perceptron, about three times the parameters of the 256x256 one, which gained +37.8 [+25.1, +50.5] at 1,000 nodes (random 8-ply openings, a different scale, so only qualitative; Section 7.5): well below the input's gain. Whether the effect carries beyond the Kazakh rules was not measured.

The step from the last 237-wide champion (previous champion C) to the generation-10 net measured +197.9 [+177.1, +220.0] (suite, 100 ms, tablebases). It includes ten generations of the final campaign (worth +105.6 over the seed network on the protocol of Table 1, a different control) as well as the margin loss and policy-mask changes made at the same time, and it is not a measure of the input alone.

### 7.4 Component ablations

We split the components by what can be toggled at play time. The **core block** is the search side, where a component can be toggled on the champion playing itself on the balanced suite. Three rows are to be re-run that way (`TODO(data)`, running): the terminal convention at 1,000 nodes (600 pairs, no tablebases; the old margin convention comes back through an old binary, commit `bf1117f`), and threads and tablebases at 100 ms (200 pairs, machine alone). The terminal re-run is at the budget where the historical effect was smallest (+13.9), so a null there will not be read as "terminals do not matter", and nulls of the other two will be reported as upper bounds, not as "no effect". The other three rows are not re-run. The exploration schedule, tree reuse and the solver are established techniques (AlphaZero's visit-dependent coefficient, tree reuse as in Lc0 and KataGo (Wu 2019), Winands et al.'s solver), already measured here with their intervals under the stated protocols, on the generation-10 net or on previous champion A. The `c_base` effect only appears above about 180,000 simulations, so re-running it would cost about a day of machine time for a figure that would not change the paper's argument.

| Component | Historical figure, Elo [95 % CI] | Historical protocol (all fixed N) | Re-run on champion |
| --- | --- | --- | --- |
| Result-valued terminals vs margin/162 | +22.0 [+7.8, +36.3]; +13.9 [-0.1, +27.9] | generation-10 net vs itself, suite; 100 ms, 600 pairs, TB; 1,000 nodes, 600 pairs, no TB | TODO(data) |
| `c_base = 2000` vs constant coefficient | +68.0 [+32.7, +104.8]; +59.6 [+18.4, +102.6] | generation-10 net vs itself, suite, no TB; 180,000 nodes (150 pairs); 750,000 nodes (100 pairs) | Not re-run (established; see text) |
| Tree reuse between moves | +15.9 [+6.1, +25.8] at fixed nodes; +8.3 [-5.0, +21.6] at 100 ms, +5.2 [-22.3, +32.7] at 1.6 s | previous champion A, random 8-ply, TB; 8,600 nodes, 600 pairs; 100 ms, 400 pairs; 1.6 s, 100 pairs | Not re-run (adopted; see text) |
| 8 threads vs 1, one game | +120.1 [+89.4, +152.6]; +65.0 [+23.8, +108.1] | generation-10 net, suite, TB; 100 ms (200 pairs); 1 s (100 pairs, 81 reconstructed from a run log after an interruption) | TODO(data) |
| MCTS-Solver on/off | +4.6 [-0.9, +10.2] (null; see text) | new vs old engine binary, 2,000 nodes, 150 pairs, random 4-ply, TB | Not re-run (established; see text) |
| Tablebases on/off | +22.6 [-1.3, +46.7]; -1.7 [-25.6, +22.1] | generation-10 net, suite; 100 ms (200 pairs); 1 s (100 pairs) | TODO(data) |

*Table 3. Core block: search-side components, historical figures and the re-run on the champion where it is made.*

Reading notes. The exploration schedule is AlphaZero's own: a constant coefficient had been used in the project's first search, and restoring the schedule recovers about +60 to +68 at long budgets and nothing measurable at 1,000 and 8,000 nodes (Appendix F); it reproduces a known technique. The arena's node budget counts only the new simulations of each move, so with tree reuse the carried visits are free search at fixed nodes: the +15.9 is a compute effect by construction, the clock rows that charge for it are null, and we report tree reuse as adopted with no clock effect detected, not as a strength component. Eight threads are eight times the compute rather than a component in the same sense; as an illustration only (an earlier network), the node-doubling curve of Appendix F gives +42.5 per doubling near 100 ms, which for three doublings predicts about +127 against the +120.1 measured. For the solver the independent evidence is the missed-win count, not the null Elo: before it, 679 half-moves in 134 of 200 self-play games at 1,000 nodes had an immediate win available and played something else, against none after; in a separate 150-pair match at 2,000 nodes the old engine missed 648 in 113 games and the new one none (A:R32). The tablebase intervals are wide, so they do not exclude a gain of a few tens of Elo; they are consistent with the tables' 0.14 % reach in self-play.

The **historical block** holds training-side components, which need a retrained network to toggle; they stay under their original protocols.

| Component | Elo [95 % CI] | Protocol (control; stopping) |
| --- | --- | --- |
| Mixed value target (`0.75` search value) | +26.1 [+12.1, +40.2] | early network 2 against the previous recipe's champion; 100 ms, 600 pairs, random 8-ply, TB; fixed N |
| 30 generations of the warm-start recipe over the plateaued cold-start champion | +76.5 [+63.4, +89.8] | previous champion A against early network 3 (warm start and a window of 4 against cold start and a window of 2, plus 30 further generations); 100 ms, 600 pairs, random 8-ply, TB; fixed N |
| Margin loss (scale 12, Huber, weight 0.2) | +17.7 [-0.2, +35.6] (planned 600 pairs); +18.3 [+5.7, +30.9] (1,200 pairs, extended) | one generation; 1,000 nodes, suite, no TB; fixed N, then extended after seeing the first 600 |
| Weight averaging (EMA) | +14.5 [+3.6, +25.4] | EMA vs raw weights of one run; 1,000 nodes, 600 pairs, random 8-ply, no TB; fixed N |
| 128 vs 64 self-play simulations | +14.8 [+2.8, +26.8] | 1,000 nodes, 600 pairs, random 8-ply, no TB; fixed N |
| Illegal-pit policy mask | -0.6 [-16.7, +15.5] | one generation; 1,000 nodes, 600 pairs, suite, no TB; fixed N |

*Table 4. Historical block: training-side components. Figures from different protocols are never added.*

Rows 1 and 2 are clock matches; the others are fixed-node matches, which say what the change is worth at equal simulations and not under a clock. All are fixed N except the extension of the margin-loss row, for which the planned 600 pairs are the primary figure. The warm-start row is not an ablation: it compares a network with 30 further generations of self-play against the plateaued network it was warm-started from, so it confounds the recipe with the extra data; the cold-start campaign had gained nothing measurable in its last 20 generations (A:R33). For the mixed value target, a control with weight 0 on the same regenerated window measured -7.05 [-28.2, +14.0] (sequential), so the gain is not only fresh data. Under Holm's procedure (Appendix H) the mixed value target and the 30-generation comparison survive; the margin loss, averaging, 128 against 64 simulations and the mask do not.

![Fig. 4. Selected effects with 95 % intervals, in two groups by control (fixed nodes, clock). It shows 13 rows: the 407-wide input (at 1,000 nodes and at 100 ms), the margin loss (the 1,200-pair combined figure), averaging, `c_base` at 180,000 and 750,000 nodes, tree reuse, the campaign preset of Appendix F, result-valued terminals, eight threads at 100 ms and 1 s, the int8 trunk and the residual network at 100 ms. It is not a plot of Tables 3 and 4: it omits the solver, tablebases, the terminals at 1,000 nodes, the mixed value target, the 30-generation comparison, 128 against 64 simulations and the mask, and it includes rows that are in neither table. Rows mix opening sets (averaging and tree reuse use random 8-ply openings, the others the suite) and are not on one scale; intervals are not corrected for multiplicity.](figures/fig4-ablations.svg)

### 7.5 Strength versus time

A larger network costs more per node, so whether it pays depends on the budget. We compare a residual network (a 256-wide stem with three residual blocks on the 407-wide input; 502,027 parameters, about 2.4 times the cost per node) with the champion's small perceptron, both with tablebases at the clock rows, on the balanced suite (A:R16). Positive values favour the residual network.

**The two networks differ in more than architecture.** The residual network was trained from scratch on the champion campaign's generations 15 to 20 (12,787,758 rows), for 24 epochs at learning rate 1e-3 (3.5 GPU hours); the champion is generation 20 of a lineage warm-started at six epochs per generation. The comparison therefore confounds architecture with training data and recipe, and the residual network is in effect distilled from the champion's own late data. We read the results as being about these two networks, not about network size in general. A 256x256 perceptron trained identically to the residual network would separate the two; it was not run (Section 9).

| Control | Pairs | Elo of residual over small network [95 % CI] | Pentanomial | Forfeits |
| --- | ---: | --- | --- | ---: |
| 1,000 nodes (no TB) | 600 | +98.4 [+79.7, +117.7] | [58, 20, 265, 47, 210] | 0 |
| 100 ms | 600 | -19.4 [-36.9, -2.0] | [126, 39, 300, 46, 89] | 0 |
| 300 ms | 100 | TODO(data) | TODO(data) | TODO(data) |
| 1 s | 300 | +8.7 [-14.6, +32.0] | [43, 24, 158, 25, 50] | 0 |
| 3 s | 100 | TODO(data) | TODO(data) | TODO(data) |

*Table 5. Residual network against the champion's perceptron at fixed nodes and under a clock. All cells are fixed N. The clock rows ran eight pairs in parallel on the 8-core machine, otherwise idle (Section 6).*

![Fig. 3. Elo of the residual network over the champion's perceptron, with 95 % intervals. Left: 1,000 nodes (no tablebases, 600 pairs). Right: time per move on a logarithmic axis, with tablebases: 100 ms (600 pairs) and 1 s (300 pairs). The 300 ms and 3 s points (100 pairs each) are added when their result files are committed.](figures/fig3-strength-vs-budget.svg)

At fixed nodes, where the higher cost per node is not charged, the residual network wins clearly. At 100 ms it loses, but that cell alone does not survive correction for multiplicity (Holm-adjusted p about 0.30, Appendix H). At 1 s the difference is within noise and the point estimate is positive. The same pattern appeared in the 237-wide family: a residual 237-wide network gave +43.7 [+31.4, +56.0] at 1,000 nodes (random 8-ply), -10.4 [-35.3, +14.4] at 100 ms and +8.7 [-16.5, +33.9] at 1.6 s; a 512x512 perceptron gave +37.8 [+25.1, +50.5] at 1,000 nodes and -26.7 [-50.7, -2.9] at 100 ms (A:R16). Only the two 100 ms cells that are negative are individually significant at 5 % (p about 0.03 each), and neither survives Holm.

**Clock conditions.** All clock rows ran eight concurrent pairs on the eight cores. "Time per move" is therefore per-core time under shared cache and memory bandwidth, and the two networks, whose cost per node differs by 2.4 times, need not suffer equally from the contention. The same setting at 5 s produced seven timeout forfeits in the classical-engine runs (Section 7.6), probably because of memory pressure; the residual-network rows at 100 ms and 1 s had none.

**What the time curve will show.** The 300 ms and 3 s cells have been played (100 pairs each, tablebases on both sides, eight pairs in parallel), but their result files are not in the repository yet, so they stay `TODO(data)` and we draw no conclusion about the crossover here. The thesis "a small network is right for a CPU clock" is not yet a conclusion for any clock: the crossover is to be estimated from the full curve. The analysis is fixed in advance. We fit the residual network's Elo against the logarithm of the time per move over the four clock cells by weighted least squares, with weights inverse to each cell's variance, and report the slope per decade of time and the time at which the fitted line crosses zero, each with a 95 % interval (delta method for the crossing), together with the residual chi-square and every per-cell interval and pentanomial. If the interval of the slope contains zero we report no crossover. The fixed-node point has no time coordinate and is not in the fit. Cells share their openings (the first 100, 300 or 600 of the suite), which the fit ignores. Within the perceptron, the one node-doubling curve we have is for an early 237-wide network and is relegated to Appendix F; a doubling curve for the champion is pending (`TODO(data)`). The generation-10 net's lead over earlier networks in Table 2 shows no sign of shrinking between 1,000 and 512,000 nodes.

### 7.6 Sanity baselines and the external anchor

The generation-10 net (tablebases, no book) against our own classical engines, balanced suite, fixed N, machine alone, eight pairs in parallel (A:R23). The binary was built before the in-tree repetition rule and result-valued terminals (`952a23f`), and the champion was not run. Scores are game scores for the generation-10 net with Wilson 95 % intervals on games:

| Rival | 100 ms (200 pairs) | 1 s (100 pairs) | 5 s (50 pairs) |
| --- | --- | --- | --- |
| `ab-nnue` | 0.983 [0.964, 0.991] (388-10-2) | 0.978 [0.946, 0.991] (192-7-1) | 0.995 [0.954, 0.999] (99-1-0) |
| `ab-classic` | 0.974 [0.953, 0.985] (386-7-7) | 0.975 [0.943, 0.989] (192-6-2) | 0.975 [0.923, 0.992] (97-1-2) |

*Table 6. Score of the generation-10 net against classical baselines (W-D-L in games).* Plain MCTS with random rollouts and three simple greedy or random agents were beaten in essentially every game (399-1-0 or 400-0-0). The classical engines are our own and lightly tuned; this table is a sanity check, not a measure of strength relative to competitive alpha-beta programs. The 5 s runs had seven timeout forfeits in total, so they are not clean strength measurements: six are in the tablebase on/off comparison of Appendix F (four by the tablebase side, two by the other) and one is the generation-10 net's, against `ab-classic` (one of its two losses there). The probable cause is memory pressure (peak 13.4 of 15.3 GB with eight concurrent clocked pairs).

The only third-party opponent is an open-source AlphaZero for the game (Eraly-ml; checkpoint at 4,800 training steps), reached over our protocol bridge. Our classical engine scored 399 of 400 against it, and an early AlphaZero agent (`az-gen7`, with tablebases and book) scored 59-0-1 in 30 pairs at 100 ms (Wilson 95 % on games [0.911, 0.997]; the single loss was a timeout). The anchor has no discriminating power left and says nothing about stronger systems.

**An anecdote: one game against a mobile application.** Zhussupova (2026) publishes no weights (Section 3), so no match against their agent is possible. Both systems have, however, been played against the built-in levels of a commercial mobile application, if it is the same one. This is an anecdote, not a measurement.

- *Their result.* Their final network beats levels 1 to 3 of "the Togyz Qumalaq mobile app", playing first, and does not beat level 4 ("remains an open challenge"); no game counts or time control are given, and nothing on colour for level 4.
- *Our result.* On 2026-09-18 an early network of ours (`az-gen7`, 237 wide, with its opening book, 10 s per move, no tablebases) won a complete game against the top level of TogyzQumalaq Pro (`com.togyzqumalaq.mobile`, publisher T. Dyussebayev), as White, 91 to 71 in 135 plies (A:R31). The engine chose every one of its moves; a person transcribed moves between the application and the engine, chose none, and entered them in a local interface that applies each move through the rules core and rejects an illegal one. The book belongs to the family that later cost a stronger network -292.9 (Section 7.7).
- *The assumption that links them.* Their paper does not name the application. We assume it is TogyzQumalaq Pro: one of us surveyed the Togyz Qumalaq applications in the Android and iOS stores and found it the only one whose built-in opponent has four difficulty levels, matching their "level 4". The number of levels is our own observation; we found no public documentation of it.
- *Evidence against the assumption.* The README of their repository links three implementations: iggamecenter.com, playok.com and the Android package `kz.enu` of the Eurasian National University. None is `com.togyzqumalaq.mobile`. `kz.enu` is itself a mobile application, so it is a candidate for their "mobile app", and we cannot exclude that their application is not the one our engine played (A:R31).

Conditionally on the assumption, a network of ours eight crownings older than the champion beat the level their paper reports as unbeaten. That is all it says: one game against one level, not a rate; their side is a sentence without counts, the application may be non-deterministic and neither side controlled its version or the device. The chain of eight crownings (Appendix E) crosses two changes of protocol and a break in the lineage (the 407-wide seed network was trained on data played by previous champion B, not C), so its transitivity is assumed, not measured. The comparison ranks neither system. `TODO(data)`: a series of games of the champion against the application's top level (game count, colour, time per move, version, device, legality replay of each transcribed game), and a rated series on the public platform with its game count.

### 7.7 The opening book and human theory

The book (Section 5.5) is exploratory. A check of the first version against the same agent without it, stopped after 37 pairs with no stopping rule, is a time-handicap check and not a strength measurement; it is reported in Appendix F with its caveats. `TODO(data)`, running: a fixed-N measurement from 300 in-book positions (plies 4 to 8 of the uniform-prior version; how the 300 positions are drawn will be stated, since the population defines the estimand) at 100 ms and 1 s, to be read as the practical value of precomputation at that control and not as book quality. An older book built by an early network, with moves drawn by temperature, cost the generation-10 net -292.9 [-339.3, -253.8] (200 pairs, 100 ms), and a book must be rebuilt for every champion (A:R23).

**First moves.** Table 7 gives two estimates of the value of each first move for White, in the result scale (completed Q, mover's view; an expected score is `(1 + Q)/2`, so +0.116 is about 0.56). The *root* value comes from the 1,000,000-node search of the initial position. The *child-search* value is the negated value of Black's best reply in the 1,000,000-node search of the position after the move. Under Gumbel sequential halving, root moves eliminated early receive few simulations, so the root value of the weaker moves is a low-visit, partly completed estimate; the child search spends its whole budget on one position. The book stores completed Q only, not visit counts, so we cannot report the root visits. The table also shows the older book (in stones) and the ranking by Shambayev (2024).

| Move | Root value (rank) | Child-search value (rank) | Older book, stones (rank) | Shambayev (2024) |
| --- | ---: | ---: | ---: | --- |
| `65` | +0.116 (1) | +0.102 (1) | -18.55 (5) | "less strong" |
| `43` | +0.021 (2) | +0.066 (2) | +20.82 (1) | "very unpleasant for Black" |
| `21` | -0.086 (3) | -0.095 (4) | +17.68 (2) | "deserves attention" |
| `87` | -0.179 (4) | -0.279 (8) | -25.24 (6) | "deserves attention" |
| `32` | -0.182 (5) | -0.156 (6) | -33.70 (8) | "less strong" |
| `54` | -0.202 (6) | -0.239 (7) | +11.13 (3) | "less strong" |
| `76` | -0.206 (7) | -0.047 (3) | -28.40 (7) | "the most common and probably the best" |
| `98` | -0.267 (8) | -0.139 (5) | -14.19 (4) | "less strong" |
| `19` | -0.807 (9) | -0.831 (9) | -47.21 (9) | "loses almost immediately" |

*Table 7. First-move values (v1.1 book; the root values are identical in the first version, which has no child search for `19`).* ![Fig. 5. Root value (completed Q, White's view) of the nine first moves in decreasing order, with each move's rank in Shambayev's listing (ties broken in the order of his listing) and in the older book beneath. Child-search values are in Table 7 only.](figures/fig5-first-moves.svg)

Spearman rank correlations over the nine moves, with mid-ranks for Shambayev's tied categories (his ranking has four moves in "less strong" and two in "deserves attention"): root value against older book +0.53, against Shambayev +0.38; older book against Shambayev +0.40; child-search value against Shambayev +0.50, against root value +0.63 and against older book +0.48. None exceeds the 5 % critical value of about 0.68 for `n = 9` (which assumes no ties), and the agreement with Shambayev rests on `19`: without it root value gives +0.09 and child-search value +0.27. Each value comes from a single search of one network, and the older book ranks the moves quite differently, so the ranking is net-dependent. We therefore state the finding as a hypothesis: the engine rates `65` above `76`, the move humans play most. The root values put the gap at 0.32 on the result scale; the child searches put it at 0.15 (+0.102 against -0.047), about half, and the two estimates of `76` differ by 0.16. `76` is rated sharp: after it Black has exactly one good reply, `98` (+0.047 for Black); all others lose 0.44 to 0.95. A test is running (`TODO(data)`): champion self-play with tablebases at 8,000 nodes (roughly 20 to 30 ms per move, so a test of the champion's self-consistency at that budget and not of play at a long control), 200 pairs from each of the two first moves. In self-play the pair score is about 1 by construction, so the estimand is White's per-game score after each first move, with a bootstrap over pairs for the interval; the hypothesis is supported if the White-score difference (`65` minus `76`) is positive with an interval excluding zero. Agreement is clear on one point only: `19`, the only first move that captures nothing, is the worst by a wide margin in both engine and literature.

**Coverage.** In the first book 9,858 of 12,073 positions lie under `1.65` and only 32 under `1.76`, because reach follows the engine's own values; the second version covers every first move and each of the 73 first-move/reply pairs with at least 33 positions.

---

## 8. Discussion

**What the evidence supports.** The largest effect we measured among the components is the move-outcome input (+167 to +183 against a 237-value input, one seed per arm). Eight threads (+120 at 100 ms) are eight times the compute, not a component in the same sense. Next come the exploration schedule at long budgets (about +60 to +68) and 30 generations of the warm-start recipe (+76.5, a campaign comparison); value and terminal conventions are of order 20 Elo. The ablations are not a decomposition of the champion's strength: protocols differ, effects are not additive across them, and several are fixed-node matches that say nothing about the clock. Twelve of the 26 comparisons that support a claim survive Holm's correction (Appendix H).

**Why the input helps, and what we do not know.** Where a sowing ends depends on the exact stone count modulo 18, which a small perceptron on one-hot counts learns poorly; the diagnostic of Section 5.1 is consistent with that account. Three alternatives remain open: training variance (one seed per arm); capacity (the running equal-parameter control tests whether the 407 network's extra 33 % of parameters explain the gain, not whether a much larger 237-wide network would close it); and the ruleset (not measured). Section 7.3 lists the controls.

**Small networks and the clock.** The network has 173,067 parameters and a forward pass of about 2.7 microseconds, and the search spends its time on simulations. The residual network wins at fixed nodes, loses at 100 ms (not significant after correction) and is level at 1 s (Table 5); where it overtakes the small network, if it does, is to be estimated from the full time curve (Section 7.5). The comparison confounds architecture with training data and recipe, and ran eight pairs in parallel. It is an instance of the trade of training against test-time compute: at short clocks, strength per microsecond matters more than strength per simulation. We recommend no network for any clock until the curve is in.

**Methodological points.** Sequential acceptance tests used as a training signal are inflated and the gate accepts almost everything, so fixed-N matches against one anchor are the training curve to trust (Sections 5.3 and 7.1). Negative results (an int8 network, a cheaper campaign preset, keeping only late positions) are in Appendix F with what each shows.

**Limitations.**

1. **Self-play Elo only.** Every number compares our agents with each other or with our own classical engines. There is no head-to-head with any strong third-party program and no rated human games. The comparison with the 41-million-parameter AlphaZero is one anecdotal game and depends on an assumption about which application it used, which evidence in their repository questions (Section 7.6).
2. **Single training seed.** The input ablation, the training curve and every training-side ablation come from one run (Section 7.3).
3. **Mixed protocols and multiplicity.** Three of the six core rows keep their historical protocols (Section 7.4), and 14 of the 26 comparisons that support a claim do not survive Holm's correction (Appendix H).
4. **Selector circularity.** One suite, selected by one network; the second suite will not be independent of it.
5. **Rules.** Eight of nine rules questions are open, and repetition and the 500-half-move cap are project conventions (Section 2). Perft agrees with the single external source, which supports the default of one question but does not exercise the order of the win-threshold and no-legal-move checks. We did not assess what each alternative answer would cost to redo.
6. **Data.** Datasets before 2026-10-09 were deleted; the networks that made them are kept, so they could be regenerated with fixed seeds. Not every network is versioned (Appendix A).
7. **One game, one ruleset measured.** Only the Kazakh ruleset was trained and measured.
8. **Baselines.** The classical engines are ours and lightly tuned, and Table 6 is of the generation-10 net.

---

## 9. Future work

1. **External validation:** a series of games of the champion against the commercial application's top level, to turn the single game of Section 7.6 into a rate, and a rated series on the public platform with a game count. A head-to-head with the 41-million-parameter AlphaZero only if its authors publish weights. Asking its author which application, level and number of games they used would settle the identification.
2. **The pending data of this revision:** three core rows on the champion (Table 3), the second seed and capacity control for the input, the 300 ms and 3 s points, the second suite, the champion in the joint panel, the book from diverse positions and the two-ply opening matches, and one retrained generation with more epochs.
3. **Network size:** a 256x256 perceptron trained exactly as the residual network, to separate architecture from training.
4. **Generality:** whether the move-outcome input helps small networks in other sowing games (Kozdatu, Kyrgyz and other mancalas) is a hypothesis we have not tested.
5. **Training:** randomised search budget per move in self-play (KataGo's playout cap randomisation), more epochs per generation, reanalysis.
6. **A book with a broader opponent prior**, so human openings such as `1.76` have replies.
7. **Exact knowledge:** tablebases beyond seven stones are RAM-bound and showed no measurable Elo.

---

## References

Author-year style, in alphabetical order. Entries marked have not been verified against the source.

- Bradley, R. A., Terry, M. E. Rank analysis of incomplete block designs: I. The method of paired comparisons. Biometrika 39(3-4), 324-345, 1952. doi:10.1093/biomet/39.3-4.324.
- Chess Programming Wiki. Texel's tuning method (after P. Osterlund). https://www.chessprogramming.org/Texel%27s_Tuning_Method.
- Danihelka, I., Guez, A., Schrittwieser, J., Silver, D. Policy improvement by planning with Gumbel. International Conference on Learning Representations (ICLR), 2022. OpenReview bERaNdoegnO.
- Eraly-ml. `alpha_zero_toguz_Qumalaq`, fork of M. Hu's AlphaZero code, MIT licence, commit `1c4faac` of 2026-02-18. https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq.
- Irving, G., Donkers, J., Uiterwijk, J. Solving Kalah. ICGA Journal 23(3), 139-147, 2000. doi:10.3233/ICG-2000-23303.
- Jones, A. L. Scaling scaling laws with board games. arXiv:2104.03113, 2021.
- Karnin, Z., Koren, T., Somekh, O. Almost optimal exploration in multi-armed bandits. Proceedings of the 30th International Conference on Machine Learning (ICML), PMLR 28(3), 1238-1246, 2013.
- Leela Chess Zero (Lc0). https://lczero.org/ and https://github.com/LeelaChessZero/lc0.
- Nasu, Y. Efficiently updatable neural-network-based evaluation functions for computer shogi. Ziosoft Computer Shogi Club, 2018. https://github.com/ynasu87/nnue/blob/master/docs/nnue.pdf.
- Neumann, O., Gros, C. Scaling laws for a multi-agent reinforcement learning model. arXiv:2210.00849, 2022 (ICLR 2023); AlphaZero neural scaling and Zipf's law: a tale of board games and power laws. arXiv:2412.11979, 2024.
- Pohl, S. UHO 2024 (Unbalanced Human Openings). https://www.sp-cc.de/uho_2024.htm.
- Romein, J. W., Bal, H. E. Solving awari with parallel retrograde analysis. Computer 36(10), 26-33, 2003. doi:10.1109/MC.2003.1236468.
- Rosin, C. D. Multi-armed bandits with episode context. Annals of Mathematics and Artificial Intelligence 61(3), 203-230, 2011. doi:10.1007/s10472-011-9258-6.
- Shambayev, Y. Togyzkumalak, a game you cannot help but love (Russian title: "Тогызкумалак - игра, которую невозможно не полюбить"), habr.com/ru/articles/800993, 2024.
- Silver, D. et al. Mastering the game of Go with deep neural networks and tree search. Nature 529(7587), 484-489, 2016. doi:10.1038/nature16961.
- Silver, D. et al. Mastering the game of Go without human knowledge. Nature 550(7676), 354-359, 2017. doi:10.1038/nature24270.
- Silver, D. et al. A general reinforcement learning algorithm that masters chess, shogi, and Go through self-play. Science 362(6419), 1140-1144, 2018. doi:10.1126/science.aar6404.
- Stockfish fishtest. https://github.com/official-stockfish/fishtest.
- Van den Bergh, M. Normalized Elo. http://hardy.uhasselt.be/Fishtest/normalized_elo.pdf.
- Wald, A. Sequential tests of statistical hypotheses. Annals of Mathematical Statistics 16(2), 117-186, 1945. doi:10.1214/aoms/1177731118.
- Wilson, E. B. Probable inference, the law of succession, and statistical inference. Journal of the American Statistical Association 22(158), 209-212, 1927. doi:10.1080/01621459.1927.10502953.
- Winands, M. H. M., Bjornsson, Y., Saito, J.-T. Monte-Carlo Tree Search Solver. Computers and Games (CG 2008), LNCS 5131, Springer, 2008, pp. 25-36. doi:10.1007/978-3-540-87608-3_3.
- Wu, D. J. Accelerating self-play learning in Go. arXiv:1902.10565, 2019.
- Zhussupova, D. Applying self-play reinforcement learning to Kazakh national board games: a case study on Togyzkumalak. Journal of Problems in Computer Science and Information Technologies 4(2), 3-13, 2026. doi:10.26577/jpcsit4220261.

---

## Appendix A. Data and code availability

This appendix is the only place where repository names, internal identifiers and file pointers appear. Records are experiment logs in `experiments/log/`, result files in `experiments/results/`, campaign tables in `experiments/`.

**Table A1. Roles and repository names.**

| Role in the text | Repository name | Width |
| --- | --- | ---: |
| Champion (generation 20) | `fb311c-gen20` | 407 |
| Generation-10 net | `fb311c-gen10` | 407 |
| Seed network | `fb38-new407` | 407 |
| 237-wide control of the input ablation | `fb38-control237` | 237 |
| Previous champion A | `v34-gen60` | 237 |
| Previous champion B | `v35b-gen75` | 237 |
| Previous champion C | `v35c-gen115` | 237 |
| Early networks 1, 2, 3 | `az-p7-gen6`, `v31-mix075`, `v33-gen30` | 237 |
| Residual network | `fb36-res3` | 407 |
| Classical baselines | `ab-classic`, `ab-nnue` | |
| Third-party anchor | `alpha_zero_toguz_Qumalaq` | |
| Early network that played the application (Section 7.6) | `az-gen7` | 237 |

**Table A2. Numbered records.** R*n* in the text resolves as follows (log files in `experiments/log/` unless stated). The last column gives the commit of the binary that produced the figures where the record names one, and "unrecorded" where it does not.

| Ref | Subject | Record | Binary commit |
| --- | --- | --- | --- |
| R1 | Perft and rules | ADR 0007 addendum 2026-09-13; `docs/rules-kazakh.md`; `docs/rules-open-questions.md` | unrecorded |
| R2 | Tablebase reach in self-play | `2026-10-05-roadmap-3.10-tablebase-reach` | unrecorded (throwaway program, not committed) |
| R3 | Encoding diagnostic | `2026-09-27-roadmap-3.8-step0-encoding-diagnostic` | unrecorded (offline analysis of a stored dataset) |
| R4 | Input ablation | `2026-10-06-roadmap-3.8-move-features` | unrecorded |
| R16 | Residual and size comparisons; time rows | `2026-09-28-roadmap-3.5-v35-and-size-screen`: unrecorded. `2026-10-07-roadmap-3.6-movetime1600`: `952a23f`. `2026-10-09-roadmap-3.6-res3`: `f7f3205` (`target/v1`). Pending rows: `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime{300,3000}.json` | as stated per record; the pending rows run `target/v1` (driver `chain.sh`), commit unrecorded there |
| R21 | Opening suite | `2026-09-28-roadmap-1.10-opening-suite`: unrecorded. `2026-10-08-roadmap-1.13-suite-rebalance`: `743c765` for the pool re-scoring (`target/post65`), the two matches unrecorded | as stated |
| R22 | Joint panel | `2026-10-08-roadmap-1.11-panel` | `952a23f` |
| R23 | Classical engines, tablebases, older book | `2026-10-07-roadmap-1.12-book-and-portrait` | `952a23f` (checkout `7da367c`) |
| R26 | Fixed-protocol curve | `experiments/results/2026-10-10-paper-curve-*-vs-fb38-new407-n1000.json` (13 files); driver `experiments/batch/runs/paper-curves/chain.sh` | unrecorded: no log, and the driver runs `target/v1` without naming a commit (the 3.6 and book logs give `target/v1` as `f7f3205`) |
| R27 | Campaign table, gate figures | `experiments/fb311c-campaign-kazakh.csv` and the other `experiments/*-campaign-kazakh.csv` | unrecorded |
| R28 | Opening book | `2026-10-10-book-fb311c-gen20`; `experiments/paper/book/` | `f7f3205` (`target/v1`); the check's journal also records the executable's SHA-256 (`330a4d31...`) |
| R29 | Compute | `experiments/paper/compute.md` (regenerated at `1b5791a` by `python/plots/paper_stats.py`) | not applicable (a table of records) |
| R30 | Self-play statistics | `experiments/paper/selfplay-stats.md` (same tool and commit; needs the archived datasets, which are not in git) | not applicable |
| R31 | Game against the mobile application | `experiments/results/manual/2026-09-18_victoria-vs-togyzqumalaq-pro.md` and its `.tkn`; `docs/external-contenders.md` §8.1-8.2 | unrecorded |
| R32 | MCTS-Solver | `2026-09-24-mcts-solver-proven-wins` | old `a9e3d74`, new `9f181b6` |
| R33 | Warm-start campaign and its decision | `2026-09-27-roadmap-3.4-v34-warm-start-campaign` | campaign built from `e11ff28`; the decision matches name a branch only |

**Table A3. Other records used.**

| Subject | Record | Binary commit |
| --- | --- | --- |
| Margin loss | `2026-10-06-roadmap-3.14-margin-loss` | `952a23f` |
| Policy mask and late-keep | `2026-10-06-roadmap-3.15-3.18-screens` | `952a23f` |
| Averaging | `2026-09-27-roadmap-3.7-ema` | unrecorded |
| Value mix | `2026-09-25-roadmap-3.1-value-mix` | trainer `d29f204`; arena `13c94c1` |
| Terminals | `2026-10-07-mcts-terminal-value-screen` | branch `fix-terminal-value-result` only (its temporary option `terminal=` was deleted afterwards); the re-run on the champion uses the old margin convention from commit `bf1117f` |
| `c_base` | `2026-09-28-roadmap-4.7-puct-growth`; `2026-10-07-roadmap-4.7-confirmation` | branch only; `9072bd0` |
| Tree reuse | `2026-09-27-roadmap-4.1-tree-reuse` | branch `roadmap-4.1-tree-reuse` only |
| Threads | `2026-10-08-roadmap-4.3-threads` | `f540b72`, `743c765` |
| Campaign preset | `2026-10-06-roadmap-3.11-campaign-preset` | `42474b5` |
| Third campaign (previous network of A) | `2026-09-27-roadmap-3.3-v33-campaign` | `e11ff28` |
| int8 trunk | roadmap item 3.21; `experiments/results/2026-10-09-3.21-int8-vs-f32-movetime100.json` | unrecorded (branch not merged) |
| `normalise_q` | `2026-09-18-phase7-blockE-three-publishable-measurements` | unrecorded |
| Node doubling | `2026-09-25-roadmap-1.1-az-node-scaling` | `f4967fe` |
| `c_puct` grid | `2026-09-20-roadmap-1.3-closing-gumbel-sweep` | unrecorded |
| Crowning decisions | `2026-10-06-champion-fb311c-gen10`, `2026-10-06-champion-v35c-gen115`: unrecorded; `2026-10-09-champion-fb311c-gen20`: main at #66 (`target/post66`), no hash | as stated |
| Noise floor | `2026-09-18-phase7-blockA-validating-instrument` | unrecorded |
| External anchor | `2026-09-14-criterion5-alphazero-external-anchor`; `2026-09-18-phase6-closing-final-strength-portrait` | `7af3ed4` (100 and 500 ms), `33a41d6` (1 s); `768100f` |

Other documents used: `docs/reviews/2026-10-05-network-and-training-review.md` (loss shares), `docs/reviews/2026-09-20-engine-review.md` (speed of `ab-nnue`), `experiments/az-training.md` (value-target result), `docs/roadmap.md` item 3.21 (forward-pass times), `docs/external-contenders.md` §8.1 (Zhussupova's figures), ADR 0020 and ADR 0023 (platform differences, repetition rule, 164,000 games), `docs/history/fase-3.md` (Bestemshi), `docs/cli.md` and `docs/history/fase-6.md` (tablebase size).

**Code and licence.** GPL-3.0-only; Rust 1.98.1 (pinned), Python 3 with `uv`, PyTorch with CUDA for training. The engine described here is the repository tag `v1.0` (commit `9b0e98c`). The clock rows, the residual comparison and the book ran on a build of its ancestor `f7f3205`. Between the two, `git diff` shows no change under `tk-core`, `tk-search`, `tk-agents`, `tk-net`, `tk-tablebase`, `tk-clock`, `tk-nnue`, `tk-eval`, `tk-book`, `tk-formats`, `bins/tk-arena-cli` or `bins/tk-selfplay`, nor in `Cargo.lock` or the toolchain file; the differences are in the book builder, the defaults of `tk-engine`, the option pinning for `tkp:` agents in the arena, the protocol client and `tk-play`. Search, evaluation and arena are therefore identical for the rows that ran on `f7f3205`. The joint panel, the classical-engine portrait and the older-book row ran on `952a23f`, before the in-tree repetition rule and result-valued terminals. The result files carry no build field (of 444 result files in `experiments/results/`, one contains a `commit` key), which is why Tables A2 and A3 reconstruct the commit from the logs; a build commit will be written into every result file from now on. The figures are rebuilt from the result files by `python/plots/paper_figures.py` and the statistics by `python/plots/paper_stats.py`; `docs/paper/README.md` lists the regeneration commands per table.

**Models, suite, book.** The networks of Table A1 are in `data/nets/kazakh/` (`.safetensors` and `.train.json`) on the authors' machine. In git: the champion, the generation-10 net, the seed network, the three previous champions, the early networks, the residual network and `az-gen7`. **Not in git:** the networks of generations 2, 4, 6, 8, 12, 14, 16 and 18 of the training curve, the 237-wide control `fb38-control237`, and the new networks of the running queues (second seeds, the equal-parameter control, the 12-epoch generation). They will be deposited with the archive (`TODO(data)`); until then the curve and the input ablation can be audited from their result files but not re-run from a clone. The balanced suite is `data/openings/kazakh-balanced-600.txt`. Its SHA-256 as stored in git (LF line endings) is `b23a2dd8a0881b1c4200ec7ed8c0192416c6dbb391ba403142256de00269706b`; a checkout with CRLF line endings, such as the Windows checkout on which the matches ran, hashes to `5b3866bee8dd369846b0f204d401fe7de4df8c02793bb6a83d46c4d5fbedb2bc`, the value recorded in each result file. The book that the +285.2 check measured is the first version (12,073 positions, SHA-256 `fd48d81d...`, commit `597cfc1`); the file `data/books/kazakh-fb311c-gen20.tkb` in the tag is the later version with uniform coverage of the first two plies (17,626 positions, SHA-256 `511c5469...`). `TODO(data)`: deposit the final training window and the net files in a long-term archive with a DOI.

**Seeds.** Self-play `20260918 + generation x 7919`; matches `1,048,576 x K`, with K recorded in each log and, for the curve, `7001..7013` (curve) and `7101, 7102` (time rows).

**Tablebases.** `tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7`; 5.75 GiB on disk, about 7.65 GiB RAM at peak, not resumable.

## Appendix B. Perft

| Half-moves | Leaves |
| ---: | ---: |
| 1 | 9 |
| 2 | 73 |
| 3 | 613 |
| 4 | 5,199 |
| 5 | 43,184 |
| 6 | 360,035 |
| 7 | 3,003,052 |
| 8 | 25,166,174 |
| 9 | 210,521,787 |
| 10 | 1,766,804,407 |
| 11 | 14,811,651,049 |

Kozdatu and Bestemshi figures are self-generated and serve only as regression tests.

## Appendix C. Self-play statistics

From the archived datasets (50 files, 859,000 games, 93,000,467 positions; A:R30). The final-recipe lineage, four random opening plies, temperature-1 sampling to ply 12:

| Generation | Games | Mean length | Median | p90 | White wins | Draws | Black wins | Mean abs. margin |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 | 18,000 | 118.5 | 120 | 176 | 0.685 | 0.023 | 0.292 | 25.3 |
| 11 | 18,000 | 119.9 | 121 | 178 | 0.672 | 0.029 | 0.299 | 24.8 |
| 12 | 18,000 | 120.5 | 122 | 179 | 0.677 | 0.028 | 0.296 | 24.9 |
| 13 | 18,000 | 121.5 | 123 | 180 | 0.672 | 0.028 | 0.300 | 24.5 |
| 14 | 18,000 | 121.8 | 123 | 180 | 0.674 | 0.027 | 0.300 | 24.6 |
| 15 | 18,000 | 121.9 | 123 | 181 | 0.673 | 0.027 | 0.300 | 24.9 |

The first-player share (0.67 to 0.69) belongs to games started from random plies played by a stochastic policy; it is not the first-player advantage under best play, for which the engine's estimate is +0.116 (an expected score of about 0.56). Earlier datasets differ: draws are 5.1 to 5.7 % in the first campaigns, and in one late generation of the first campaign Black won 0.920 of games. We do not explain this asymmetry. Generations 16 to 20 match generation 15 within a point (white 67.2-68.2 %, draws 2.5-2.9 %, mean length 122.0-123.4 plies; A:R30). `TODO(data)`: tuzdik frequency and time of creation.

## Appendix D. Compute

From the committed compute table (A:R29), regenerated on 2026-10-10 from the campaign tables.

| Campaign | Generations | Wall h | Games | Positions | Simulations |
| --- | --- | ---: | ---: | ---: | ---: |
| First campaign (237) | 12 | 7.98 | - | 26,104,764 | - |
| Second | 8 | 3.75 | 120,000 | 15,250,648 | 64 |
| Third | 30 | 6.71 | 540,000 | 55,180,124 | 64 |
| Fourth (to previous champion A) | 30 | 3.98 | 540,000 | 55,770,357 | 64 |
| Fifth (a) | 5 | 1.31 | 90,000 | 9,288,155 | 64 |
| Fifth (b, to previous champion B) | 35 | 4.36 (20 generations unrecorded) | 630,000 | 66,930,955 | 128 |
| Fifth (c, to previous champion C) | 20 | 9.20 | 360,000 | 38,300,114 | 128 |
| Preset campaign (negative) | 10 | 1.91 | 180,000 | 20,680,840 | 128 |
| Final campaign | 20 | 8.37 | 360,000 | 41,807,755 | 128 |
| **Total** | **170** | **47.6 recorded; 53.4 imputing missing generations** | **2,820,000** | **329,313,712** | |

Arena matches: 428 result files, 104.6 h summed (an over-estimate where fixed-node matches ran concurrently; it excludes perft, benchmarks, tablebase generation, NNUE training, tuning, failed runs and idle time; regenerating after the 13 curve files were added gives 441 files and 104.7 h). From generation 4 on, a generation of the final recipe costs 25 to 30 minutes and the 20-generation campaign is a single overnight job. Table 1's 8.37 h exclude the seed network (about 1.3 GPU hours of training and four generations of self-play data of about 4 minutes each). Training every network of every campaign took 49.1 GPU hours, summed from the `.train.json` files; this figure partly overlaps the wall-clock hours above, which include each generation's training, and its record (`training-hours.txt`) is on the training machine and not yet in git (`TODO(data)`). The tablebase generation is untimed (`TODO(data)`).

## Appendix E. Crowning history of the lineage

Each network after the first was crowned by a fixed-N decision against its predecessor; the first was crowned by a sequential test against `ab-nnue`. The protocol changed during the project, so the Elo column is not cumulative. Section 7.6 counts the eight crownings after `az-gen7`.

| Network | Against | Elo [95 % CI] | Protocol |
| --- | --- | --- | --- |
| `az-gen7` (237) | `ab-nnue` | +97.1 [+65.2, +130.8] | SPRT, 200 pairs, 100 ms, random 4-ply (sequential) |
| `az-p7-gen6` | `az-gen7` | +162.3 [+144.9, +180.5] | 600 pairs, 100 ms, random 8-ply |
| `v31-mix075` | `az-p7-gen6` | +26.1 [+12.1, +40.2] | same, TB |
| `v33-gen30` | `v31-mix075` | +24.4 [+11.5, +37.3] | same |
| `v34-gen60` (A) | `v33-gen30` | +76.5 [+63.4, +89.8] | same |
| `v35b-gen75` (B) | A | +104.4 [+85.4, +124.0] | 600 pairs, 100 ms, balanced suite, TB |
| `v35c-gen115` (C) | B | +62.3 [+44.0, +81.0] | same |
| `fb311c-gen10` | C | +197.9 [+177.1, +220.0] | same |
| `fb311c-gen20` | `fb311c-gen10` | +52.8 [+35.9, +70.0] | same, pentanomial [65, 28, 312, 51, 144] |

`v35c-gen115` is a 237-wide continuation of the `v35b` campaign and not an ancestor of the 407-wide line; the seed network was trained cold on data played by `v35b-gen75`, and `fb311c-gen10` is the tenth generation of the campaign warm-started from it.

## Appendix F. Additional and historical measurements

- **Gate sums.** Per-generation gate estimates of the final campaign (1,000 nodes, sequential, 100 to 600 pairs; generations 1 to 20): +40.4, +65.0, +22.4, +6.6, +55.1, +18.7, +31.8, +22.9, +20.1, +2.8, +13.7, +21.6, +10.5, -2.9, +5.0, +4.3, +1.2, -10.1, +8.5, +2.4. The campaign table sums to +285.6 (generations 1 to 10) and +54.1 (11 to 20); the one-decimal values printed here sum to +285.8 and +54.2, a rounding difference. Earlier campaigns: the third campaign's gates (1,000 nodes, random 8-ply openings) sum to +183.1 over its 30 generations (+204.3 over the 29 accepted) and the fourth campaign's to +293.6 over 30, against 100 ms, tablebase decisions of +24.4 [+11.5, +37.3] and +76.5 [+63.4, +89.8] for the same stretches. The controls differ (nodes against clock), so this is indicative only; the excess is consistent with stopping bias, but the mechanism was not isolated.
- **Book against no book (a time-handicap check).** The first book (12,073 positions) played against the same agent without it, both with tablebases, 100 ms, every game from the initial position, planned for 200 pairs and stopped after 37 with no stopping rule "once the interval was far from zero": +285.2 [+204.8, +403.8] (score 0.838). The journal holds 39 complete pairs (0.833, +279.6 [+201.7, +391.9]); the log's figure is for the first 37. Two of the 78 games ended in a timeout loss by the book side. We do not treat this as the value of a book: all pairs start from one position, so they are not independent draws from a population of openings; the book side effectively replays 1,000,000-node searches against a 100 ms search by the same network, a time-odds handicap; and the stop had no rule (A:R28).
- **`c_base` three-way sweep** on a previous champion: +41.9 [+7.0, +77.6] at 64,000 nodes; -2.6 [-18.2, +13.0] at 1,000; -9.8 [-33.5, +13.7] at 8,000 (fixed nodes, fixed N).
- **Native versus ONNX inference**, same network, equal time: +22.0 [+5.7, +38.4] at 100 ms (300 pairs), +52.5 [+27.4, +78.2] at 1 s (100 pairs); an implementation detail.
- **Early value-target result** (low power): training the value head on the game result instead of the normalised margin measured +221.1 [+124.6, +364.1] in 24 pairs; the engine's null control at that size was about +/-91.
- **Sequential figures:** `ab-nnue` over `ab-classic` +194.3 [+160.9, +231.4] at 5,000 nodes (200 pairs, sequential).
- **Tablebases, other cells:** -6.9 [-54.5, +40.4] at 5 s (50 pairs, six timeout forfeits); an earlier network +16.5 [-0.7, +33.9] at 1,000 nodes and +6.5 [-8.9, +22.0] at 100 ms (400 pairs), both sequential.
- **Node doubling** (early 237-wide network, tablebases on; 2N over N): +42.5 [+25.2, +60.0] at 8,600 nodes (about 100 ms); +53.7 [+36.3, +71.4] at 38,000; +28.7 [+10.8, +46.8] at 180,000; -13.9 [-53.8, +25.7] at 750,000 (50 pairs, 40 of 50 split). The curve predates the visit-dependent exploration coefficient, which gains about +60 at 750,000 nodes, so part of the plateau may have been the exploration schedule (an interpretation).
- **Negative and null results, with what each shows.** A residual 237-wide network and a 512x512 perceptron, see Section 7.5 (size does not pay at short clocks). An int8 trunk: -7.2 [-22.6, +8.1] at 100 ms, 600 pairs, and not faster (2.85 against 2.68 microseconds per evaluation), because the trunk is gather-bound at batch 1 to 5. A campaign preset (growing window, latest-net training, six samples per new row, catastrophe gate) after ten generations: -31.6 [-49.5, -14.0] at equal generations and -4.6 [-21.9, +12.6] at equal machine time (1,000 nodes, 600 pairs, suite). Keeping only late positions: +0.6 [-16.3, +17.4] at twice the training time. `normalise_q` in the Gumbel transform: -2.3 [-13.8, +9.1] in a fixed-N clock match on one network, where a sequential test at 1,000 nodes on another had stopped at +18.0 (not like for like, Section 6). Re-scoring the suite: signal-to-noise 2.85 against 2.73 (no detectable change). A `c_puct` tuning grid (0.75, 1.0, 2.5 against 1.5, all within noise; 4.0 lost -74.3 [-108.4, -41.5]; sequential).

## Appendix G. Rules notes and the Bestemshi variant

Seven of about 164,000 recorded arena games ended at the 500-half-move cap, the only termination a cycle produced before the repetition rule existed. The engine core and the public platform used for the bot (PlayStrategy) differ in two respects: the platform has no 500-half-move cap, and it does not apply the threefold-repetition draw, so the bot sets the engine's `RepetitionDraw` option to false (ADR 0020, ADR 0023). Both rules are conventions of this project (Section 2). The Bestemshi variant (5x5, no tuzdik) is solved up to `s = 20` (21 of its 51 layers) and plays no part in the results.

## Appendix H. The family of comparisons and Holm's procedure

The 26 comparisons that support a claim in the paper. Each interval is converted to a two-sided p-value under a normal approximation on the score scale; Holm's procedure at 0.05 is applied to the sorted p-values. Intervals are those printed in the text (the margin loss uses the planned 600 pairs). The pending comparisons of this revision (time cells, second seeds, equal-parameter control, second suite, re-runs, two-ply matches, book from diverse positions, one 12-epoch generation) join the family when they land; each added comparison can only raise the thresholds' strictness for the rows below it.

| Rank | Comparison | Section | Elo [95 % CI] | z | p (two-sided) | Holm threshold | Holm-adjusted p | Survives |
| ---: | --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| 1 | Input, 407 vs 237, 100 ms | 7.3 | +182.8 [+162.0, +205.0] | +19.96 | < 0.0001 | 0.0019 | < 0.0001 | yes |
| 2 | Input, 407 vs 237, 1,000 nodes | 7.3 | +167.3 [+145.9, +190.0] | +17.32 | < 0.0001 | 0.0020 | < 0.0001 | yes |
| 3 | 30 generations of warm start | 7.4 | +76.5 [+63.4, +89.8] | +11.74 | < 0.0001 | 0.0021 | < 0.0001 | yes |
| 4 | Residual (407), 1,000 nodes | 7.5 | +98.4 [+79.7, +117.7] | +10.72 | < 0.0001 | 0.0022 | < 0.0001 | yes |
| 5 | Threads 8 vs 1, 100 ms | 7.4 | +120.1 [+89.4, +152.6] | +8.09 | < 0.0001 | 0.0023 | < 0.0001 | yes |
| 6 | Residual (237), 1,000 nodes | 7.5 | +43.7 [+31.4, +56.0] | +7.04 | < 0.0001 | 0.0024 | < 0.0001 | yes |
| 7 | 512x512 perceptron, 1,000 nodes | 7.5 | +37.8 [+25.1, +50.5] | +5.88 | < 0.0001 | 0.0025 | < 0.0001 | yes |
| 8 | `c_base` 2000 vs constant, 180,000 nodes | 7.4 | +68.0 [+32.7, +104.8] | +3.81 | 0.0001 | 0.0026 | 0.0027 | yes |
| 9 | Mixed value target | 7.4 | +26.1 [+12.1, +40.2] | +3.66 | 0.0003 | 0.0028 | 0.0046 | yes |
| 10 | Tree reuse, 8,600 nodes | 7.4 | +15.9 [+6.1, +25.8] | +3.17 | 0.0015 | 0.0029 | 0.0260 | yes |
| 11 | Threads 8 vs 1, 1 s | 7.4 | +65.0 [+23.8, +108.1] | +3.11 | 0.0019 | 0.0031 | 0.0299 | yes |
| 12 | Terminals result vs margin, 100 ms | 7.4 | +22.0 [+7.8, +36.3] | +3.04 | 0.0024 | 0.0033 | 0.0360 | yes |
| 13 | `c_base` 2000 vs constant, 750,000 nodes | 7.4 | +59.6 [+18.4, +102.6] | +2.84 | 0.0044 | 0.0036 | 0.0623 | no |
| 14 | Averaging (EMA) | 7.4 | +14.5 [+3.6, +25.4] | +2.61 | 0.0090 | 0.0038 | 0.1173 | no |
| 15 | 128 vs 64 self-play simulations | 7.4 | +14.8 [+2.8, +26.8] | +2.42 | 0.0155 | 0.0042 | 0.1856 | no |
| 16 | 512x512 perceptron, 100 ms | 7.5 | -26.7 [-50.7, -2.9] | -2.20 | 0.0277 | 0.0045 | 0.3045 | no |
| 17 | Residual (407), 100 ms | 7.5 | -19.4 [-36.9, -2.0] | -2.19 | 0.0289 | 0.0050 | 0.3045 | no |
| 18 | Terminals result vs margin, 1,000 nodes | 7.4 | +13.9 [-0.1, +27.9] | +1.95 | 0.0513 | 0.0056 | 0.4615 | no |
| 19 | Margin loss, planned 600 pairs | 7.4 | +17.7 [-0.2, +35.6] | +1.94 | 0.0520 | 0.0063 | 0.4615 | no |
| 20 | Tablebases on/off, 100 ms | 7.4 | +22.6 [-1.3, +46.7] | +1.85 | 0.0638 | 0.0071 | 0.4615 | no |
| 21 | MCTS-Solver on/off, 2,000 nodes | 7.4 | +4.6 [-0.9, +10.2] | +1.62 | 0.1042 | 0.0083 | 0.6252 | no |
| 22 | Residual (237), 100 ms | 7.5 | -10.4 [-35.3, +14.4] | -0.82 | 0.4110 | 0.0100 | 1.0000 | no |
| 23 | Residual (407), 1 s | 7.5 | +8.7 [-14.6, +32.0] | +0.73 | 0.4634 | 0.0125 | 1.0000 | no |
| 24 | Residual (237), 1.6 s | 7.5 | +8.7 [-16.5, +33.9] | +0.68 | 0.4977 | 0.0167 | 1.0000 | no |
| 25 | Tablebases on/off, 1 s | 7.4 | -1.7 [-25.6, +22.1] | -0.14 | 0.8887 | 0.0250 | 1.0000 | no |
| 26 | Illegal-pit policy mask | 7.4 | -0.6 [-16.7, +15.5] | -0.07 | 0.9417 | 0.0500 | 1.0000 | no |

*Table H1. Holm's procedure over the current family (m = 26). Twelve comparisons survive.*

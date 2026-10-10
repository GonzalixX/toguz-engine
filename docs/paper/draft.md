# A Small-Network AlphaZero for Toguz Korgool: Move-Outcome Inputs, Training and Measurement on a Single Consumer Laptop

*Working copy, revision 1 (2026-10-10), responding to `review-1.md` (see `review-1-response.md`). Target venues: IEEE Transactions on Games, ICGA Journal. `TODO(data)` marks a measurement that does not exist yet and `TODO(ref)` a citation whose details are not verified; both are removed before submission. Records are cited as "A:R*n*" and resolve in Appendix A (Data and code availability). Elo figures are those of the first-named side over the second, with a 95 % interval from the pentanomial normal approximation (Section 6).*

---

## Abstract

Toguz Korgool (Kazakh: Togyzqumalaq) is a two-player mancala game with 162 stones, a capture-on-even rule and a once-per-player permanent capture pit (the *tuzdik*). Published engine work on it is thin. We present an open engine built and trained on one consumer laptop (8 cores, one 8 GB laptop GPU): a rules core checked against third-party perft counts to depth 11, exact retrograde tablebases for positions with at most seven stones on the board, and an AlphaZero-style agent whose network is a two-hidden-layer perceptron of 173,067 parameters.

Our central design contribution is the network input. Besides the board, the 407-value vector encodes for each of the nine legal moves its *outcome*: landing pit, capture, kazan gains, tuzdik creation and game end. This is the sowing game's counterpart of the hand-crafted ladder and liberty features of Go programs, and it spares a small network from learning a modular function of the stone count. Against an otherwise equal 237-value input, trained on comparable data, it gains +182.8 Elo [+162.0, +205.0] at 100 ms per move (one training run per arm). The search is a Gumbel root with PUCT inside the tree, an exact win/loss solver and tree reuse; these and the other training choices (a value target mixing result and search value, an auxiliary margin head, weight averaging) are established techniques whose effect in this domain we measure and report as ablations under stated protocols. Because most random openings are decided before the engines play (77.6 % of 30,000 sampled openings have an engine value above 0.4 in absolute terms), we measure on a suite of 600 balanced openings, which raises the signal-to-noise ratio of a match by a factor of 1.59. On a single fixed protocol (fixed nodes, that suite, 300 pairs per point) the training curve of the final 20-generation campaign rises by about +80 Elo between generations 2 and 20 and flattens from generation 14; the champion stands +153 [+124, +185] above the campaign's seed network. Larger and residual networks win at fixed nodes and lose at short clocks; the gap closes with time. All strength figures are self-play figures against our own agents. The one third-party comparison is indirect and rests on a stated assumption: an early network of ours won a game against the top level of a commercial mobile application that, we assume, is the one a 41-million-parameter AlphaZero for the game reports it could not beat (Section 7.6).

---

## 1. Introduction

Toguz Korgool is played on two rows of nine pits ("otau") with a store ("kazan") per player and 162 stones, nine in each pit at the start. Section 2 gives the rules. Two properties make it a useful testbed. The branching factor is small (at most nine moves), but the consequences of a move are not local: a pit with 18 stones or more laps the whole ring, and a single capture can move ten stones or more. And random openings are strongly unbalanced, so a match methodology that ignores this wastes most of its games (Section 6).

**Contributions.**

1. **A move-outcome input for a small network** (Section 5.1, evaluated in Section 7.3). The input reports what each legal sowing would do. We show that it is the largest single effect among the components we measured, and position it against hand-crafted features in AlphaGo and KataGo (Section 3). The evidence is one training run per arm; a second seed and a capacity control are pending.
2. **A reproducible small-network recipe** on one laptop, assembled from established components (Gumbel root search, AlphaZero's visit-dependent exploration coefficient, an MCTS-Solver, a mixed value target, weight averaging) with the effect of each measured in this domain (Section 7.4). We do not claim these components as new.
3. **A fixed-protocol training curve** of the final recipe against a single anchor, and the observation that the per-generation acceptance tests used during training badly overstate gains (Sections 7.1 and 6).
4. **A measurement protocol for a low-draw game with unbalanced openings**: a balanced opening suite, the pair as the unit, a rule for what may be reported, and score intervals for saturated matches (Section 6).
5. **An open, verified engine**: perft agreement with the only external table to depth 11, and exact tablebases for the real game (Section 4).
6. An exploratory **opening-book** construction compared with published human theory (Section 7.7), reported with explicit caveats.

---

## 2. The game

![Fig. 1. Board, numbering and sowing. Each side's pits are numbered 1 to 9 from its own left; a move is written origin pit then landing pit. The worked example is White's move `76` from the initial position.](figures/fig1-board.svg)

The board has two rows of nine pits and two kazans. Each player's pits are numbered 1 to 9 in the direction of sowing (counter-clockwise); the opponent's row continues the ring, so a ring position is one of 18. A move empties one of the mover's pits (never the opponent's tuzdik) and distributes its stones one per pit. **The first stone goes back into the origin pit**, the next into the following pit, and so on around the ring; the exception is a pit of exactly one stone, which moves to the next pit. A pit with `n >= 2` stones therefore ends its last stone `n - 1` pits after the origin (modulo 18); with `n >= 18` the ring is lapped and the remainder follows. A move is written as the origin pit and the pit where the last stone lands, in that pit's own numbering (`76`: pit 7, last stone in pit 6 of the opponent's row; a trailing `x` marks tuzdik creation).

The last stone decides the move. If it lands in an opponent pit that then holds an even number of stones, those stones are captured into the mover's kazan. If it lands in an opponent pit that then holds exactly three, that pit becomes the mover's tuzdik, with three limits: one per player per game, never the opponent's pit 9, never symmetric to the opponent's own tuzdik. Every stone later sown into a tuzdik goes to its owner's kazan. The first player to hold 82 stones wins; 81-81 is a draw. A threefold repetition of the same position is also a draw (it can only occur inside a capture-free stretch because kazans never decrease). Appendix G notes the one rules difference with the public platform.

The rules explain the opening. In the initial position pit `k` with nine stones ends `8` pits after the origin: the eight moves from pits 2 to 9 end in the opponent's row, making a pit of ten stones, which is even and captured. Pit 1 (`19`) ends on the mover's own side and captures nothing. Hence eight of the nine first moves capture exactly ten stones.

Eight of nine open questions about the rules have no federation ruling; each is implemented with a documented default (A:R1). The paper concerns the Kazakh ruleset only.

---

## 3. Related work and positioning

**AlphaZero and learned evaluation.** AlphaGo Zero and AlphaZero replaced hand-written evaluation and rollouts with a policy/value network trained on self-play MCTS targets (Silver et al. 2017, 2018). We follow that scheme and note the established design choices we adopt rather than introduce: Gumbel root selection with sequential halving (Danihelka et al. 2022); the visit-dependent exploration coefficient `c_init + log((1 + N + c_base)/c_base)` from AlphaZero's published pseudocode; the MCTS-Solver of Winands et al. (2008); a value target mixing the game result and the search value; and exponential averaging of weights and an auxiliary margin head, in the manner of KataGo (Wu 2019). Our contribution on these is an account of their effect, in one small-network setting, under measured protocols. One deviation should be flagged: Gumbel MuZero uses its own deterministic selection below the root (matching the improved policy), whereas we use PUCT there. The root-level policy-improvement argument concerns the root choice given child values, but we did not ablate the non-root rule.

**Hand-crafted move-level inputs.** AlphaGo's inputs included features that report the result of acting on a point (capture size, liberties after the move, ladder capture and ladder escape), and KataGo added ladder features and pass-alive area (Silver et al. 2016; Wu 2019). The general lesson, that giving the network the outcome of a computation it would otherwise have to learn helps at small scale, predates our work. We apply it to a game where the missing computation is modular sowing arithmetic, and we do not claim it as a new principle; our claim is the measured size of the effect for this game and the proposal that any sowing-game engine should expose move outcomes (Section 8).

**Mancala games.** Awari was solved by parallel retrograde analysis (Romein and Bal 2003) and Kalah by MTD(f) with endgame databases (Irving et al. 2000); our tablebases follow the Awari layering by stones in play. Neumann and Gros study how AlphaZero's strength scales with network size and compute in board games (Neumann and Gros 2022, 2024), and Jones (2021) shows that training and test-time compute trade at a stable rate, so the best network size depends on the search budget; Section 7.5 measures one instance.

**Toguz Korgool programs.** The strongest known program (Y. Shambayev's, a Pardubice world-championship winner) is not public. Zhussupova (2026) trains an AlphaZero with a 30-block residual network of 41 million parameters (172 GPU hours) and reports that it beats levels 1 to 3 of an unnamed "Togyz Qumalaq mobile app" while "level 4 remains an open challenge", without game counts. Its repository publishes code but no trained weights (checked 2026-10-10), so a direct match would require retraining it; Section 7.6 gives an indirect comparison through the application instead. A weaker open-source AlphaZero for the game is our only third-party opponent (Section 7.6).

**Engine testing methodology.** Sequential probability ratio tests (Wald 1945) and the pentanomial pair model are standard in computer-chess testing (the Stockfish *fishtest* framework; Van den Bergh for the normalized-Elo and pentanomial statistics). Fishtest moved from balanced books to *unbalanced* human opening books to reduce draws between strong engines: its default book is now `UHO_Lichess_4852_v1.epd` (fishtest source, `server/fishtest/views.py`, checked 2026-10-10; Pohl's UHO collections). Toguz Korgool has the opposite problem, few draws and openings that hand the pair to one colour, and we find that a *balanced* book is better here (Section 6).

---

## 4. Exact knowledge

**Rules engine.** A position is a 33-byte copy value; the rules are a separate value so the same code serves four variants. The only external correctness reference is Shambayev's perft table: with the default configuration all eleven depths match exactly (14,811,651,049 leaves at depth 11; table in Appendix B), as do the 1,391 games that end in exactly 11 half-moves and the four of them with final score 88:10. The match does not exercise the order of the win-threshold and no-legal-move checks, so that order has no external verification (A:R1).

**Tablebases.** Positions are grouped in layers by the number of stones left on the board `s` and solved from the smallest layer up by retrograde analysis, with strongly connected components solved first and a fixed point inside each. The real game has tables for `s = 0..7`, with tuzdik state in the key and colour symmetry exploited (5.75 GiB on disk, about 7.65 GiB of RAM at the peak of generation). We know of no other published endgame table for this game. In search they give a leaf value of +1, 0 or -1. They are reached rarely in self-play: in 300 champion games 45 of 32,349 non-terminal positions (0.14 %) had seven stones or fewer, because with that few stones on the board the two kazans hold at least 155 and only a nearly level game gets there undecided (A:R2). Their effect on playing strength is not measurable in most settings (Section 7.4).

---

## 5. Method

### 5.1 The network and its input

The network reads a 407-value vector canonicalised to the side to move (a position and its colour-swapped twin give identical vectors) in two blocks:

- **Base block, 200 values.** For each of 18 canonical pits: the count divided by 9, a one-hot of the count (0 to 6 exact, 7 meaning "7 or more") and the parity; one-hots of each side's tuzdik pit; and each side's distance to victory.
- **Move-outcome block, 207 values (9 x 23).** For each of the mover's nine pits, if the move is legal: a one-hot of the landing pit over the 18 canonical pits, a capture flag, the mover's kazan gain, the rival's kazan gain, a tuzdik-creation flag and a game-ending flag. The block is zero for an illegal move.

The base block resolves counts exactly only up to six, but where a sowing lands, and so every capture and tuzdik, depends on the exact count, often far above seven. A diagnostic on the validation split of an earlier 237-wide network (187,584 records) found that the policy was predicted much worse when the played move's source pit held more than six stones: in the endgame, top-1 accuracy was 0.479 with such a pit against 0.777 without, and the loss rose from 1.008 to 1.441 (A:R3). The confound (a large pit also sows further) was not removed by the diagnostic; the ablation of Section 7.3 tests the remedy for play. The encoder is verified against a stone-by-stone oracle on random positions of all four variants.

The network is an MLP `407 -> 256 -> 256` with ReLU and three linear heads on the last hidden layer: nine policy logits (one per source pit), a `tanh` value head, and a margin head that predicts the final stone difference in units of 12 stones and is used only in training. It has 173,067 parameters. The policy is a softmax over the legal pits only, both in the loss and when the search forms its priors. Inference is plain `f32` Rust that gathers only the active inputs of each layer; a forward pass costs about 2.7 microseconds at batch 1. We keep the network small on purpose: at equal time every extra microsecond per evaluation is one simulation fewer (Section 7.5). We use "simulation" and "node" interchangeably for one network evaluation in the tree.

### 5.2 Search

**Root.** With a budget of `N` simulations the search samples the candidates by the Gumbel-top-k trick over `logit + g`; in Toguz Korgool all legal moves (at most nine) are candidates. It divides `N` among them by sequential halving, keeping after each phase the better half by `gumbel + logit + sigma(completedQ)`, with `sigma(q) = (c_visit + max_n) c_scale q`, `c_visit = 50`, `c_scale = 1` (values of `c_scale` above and below 1 were worse). The improved policy used as a training target is `softmax(logit + sigma(completedQ))` over the legal moves. Under a clock, rounds double until the next would not fit, then the last round is sized to the remaining time.

**Inside the tree.** Non-root nodes use PUCT, `Q + c(N) P sqrt(N_parent)/(1 + n_child)` with `c(N) = c_puct + ln((1 + N + c_base)/c_base)`, `c_puct = 1.5`, `c_base = 2000` in play. Self-play keeps the constant coefficient: at 128 simulations the schedule adds at most about 0.06.

**Terminals and proofs.** A real terminal in the tree is valued by the game result for the mover (+1, 0, -1), on the same scale as the network and tablebase leaves. An earlier version valued it by the stone margin divided by 162, which made finishing a won game look worse than continuing it. An MCTS-Solver propagates exact win, draw and loss proofs with a distance; when a root move is a proven win, the shortest is played whatever the visit counts say.

**Tree.** The tree is lazily expanded and memory-capped (1 GiB by default); the Gumbel tree is a forest of one sub-arena per root candidate, so one game can run root-parallel on several threads, with results bit-identical to one thread at fixed nodes. The tree built for a move is reused for the next when the new position is a depth-1 or depth-2 descendant of the old root. A threefold repetition is a draw in the search.

### 5.3 Self-play and training

A generation produces 18,000 self-play games by the current champion at 128 simulations per move. The first four plies are uniformly random; moves up to ply 12 are sampled at temperature 1 from the improved policy, and the search's choice is played afterwards. A generation holds 2.04 to 2.15 million positions, each with the 407-value input, the improved policy, the game result `z`, the final margin `d` and the search's root value `q`.

Training is warm-started from the current champion on a window of the last four generations (about 8.2 to 8.5 million rows): six epochs, AdamW (weight decay 0.01), batch 1,024, learning rate 3e-4 with cosine decay, an exponential moving average of the weights (decay 0.9995) which is the exported network, and a 10 % validation split by game. The best epoch is chosen on the averaged network's validation policy plus value loss.

For improved policy `pi`, legal-pit mask, result `z`, root value `q`, margin `d`, value output `v` and margin output `m`:

```
L = CE(pi, softmax over legal pits)  +  (v - (0.25 z + 0.75 q))^2  +  0.2 * Huber_1(m, d / 12)
```

A proven win reports `q = 1`. The margin head is auxiliary and never read by the search. With an earlier squared-error margin loss in stones the margin was 55 % of the total validation loss and the value head 1.5 %; with the current loss the validation shares are 90.6 % policy, 3.2 % value and 6.2 % margin (generation 20). Model selection ignores the margin term.

**The gate.** After each generation the candidate plays the incumbent at 1,000 nodes on the balanced suite (100 to 600 pairs) under a sequential test with `elo0 = -20`, `elo1 = 0`, accepting unless the null is rejected: a candidate is discarded only when clearly worse. It is a catastrophe detector, not a filter, and it accepted 79 of the 80 generations of three campaigns (29 of 30, 30 of 30, 20 of 20). Self-play always uses the latest accepted network. The champion of record is chosen by a separate fixed-N match (Section 6).

### 5.4 Classical baselines

`ab-classic` is principal-variation search with a transposition table and a linear evaluation of eight feature families (kazan difference, stones in play, tuzdik pits, parity, mobility, and others) with weights tuned by Texel's method. `ab-nnue` is the same search with a quantised network on a 237-value input. Both are our own implementations, lightly tuned (`ab-nnue` ran 15 to 25 times below reachable speed in an internal review). They are sanity baselines, not the strongest alpha-beta programs possible.

### 5.5 The opening book

For each position the engine runs one fixed-node search (1,000,000 nodes, tablebases on) and stores every legal move with its completed Q (result scale, mover's view); the book plays the strict maximum. Positions are expanded by *reach probability*: the root has reach 1 and a child gets `reach x pi(move)`, with `pi` a softmax over completed Q at temperature 0.05 (the improved policy is nearly one-hot at this depth, which would give a one-line book); positions below reach `1e-4` are not expanded. Expansion is deterministic in waves of 64 positions, so the book does not depend on the number of workers. The first book took 4 hours and holds 12,073 positions; a second version adds two hours with a uniform prior over the first two plies, for 17,626 positions (A:R28).

---

## 6. Measurement methodology

**Hardware and units.** All results come from one machine: AMD Ryzen 7 8845HS (8 cores, 16 threads), 15.3 GB RAM, RTX 4060 Laptop GPU (8 GB). Self-play and matches run on the CPU with the in-process network; training runs on the GPU. The unit of a match is the *pair*: the same opening played twice with colours swapped, scoring 0, 0.5, 1, 1.5 or 2, which gives a pentanomial. With `N` pairs, `s` the mean per-game score and `var` the per-pair variance, `elo(s) = -400 log10(1/s - 1)` (logistic model, scale 400) and the 95 % interval is `s +/- 1.96 sqrt(var/N)` mapped through `elo`. Draws are only 2 to 6 % of games, so the middle cell of the pentanomial (one win each) is what costs samples. The measured noise floor of the engine against itself at 100 ms per move is about +/-15 Elo at 400 pairs and +/-13 at 600. Match seeds are `1,048,576 x K` because two base seeds closer than the number of pairs traverse the same pairs.

**Why the openings matter.** In 30,000 random openings of 6 to 10 plies, scored by an engine at 20,000 nodes, 23,275 (77.6 %) had `|value| > 0.40` and only 1,488 had `|value| <= 0.10`. The suite is the first 600 of the latter. Measuring one pairing (a 237-wide network against its predecessor, 1,000 nodes, 600 pairs) on three opening sets:

| Openings | Elo [95 % CI] | CI width | Middle cell | Elo / CI width |
| --- | --- | ---: | ---: | ---: |
| random, 8 plies | +62.6 [+49.3, +76.2] | 26.9 | 436 | 2.33 |
| balanced suite | +150.3 [+130.5, +171.1] | 40.6 | 245 | 3.70 |
| moderate, `0.15 <= \|v\| <= 0.40` | +128.6 [+110.2, +147.7] | 37.5 | 277 | 3.43 |

(A:R21.) The ratio Elo / CI width, which we call the signal-to-noise ratio, is 1.59 times higher on the balanced suite than on random openings, worth about 2.5 times as many random-opening pairs. The moderately unbalanced band, the practice of the fishtest community, is worse here: with few draws an unbalanced opening only hands the pair to its favoured colour. **Elo on the suite and on random openings are different scales and are never compared or chained** (the same pairing gave +62.6 and +150.3). The suite was selected by one network, which is a circularity risk: re-scoring it with a champion about 500 Elo stronger raised the ratio from 2.73 to 2.85 (+4.4 %, one measurement each) and found no suite opening above `|v| = 0.9`. A second, independently selected suite is a pending check (`TODO(data)`: repeat the input ablation and the generation 10 to 20 step on a suite selected by the champion).

**Screening versus decision.** Stage one is a cheap sequential test at 1,000 nodes; stage two is a fixed-N match without sequential stopping, the only stage whose number is reported as a result. A sequential test that stops at a boundary gives an upward-biased estimate with an interval of unknown coverage. Three examples show why. A change that passed screening at +18.0 measured -2.3 [-13.8, +9.1] at the decision stage; an early campaign network scored +190.8 in 32 pairs and +46.6 [-16.8, +113.3] when repeated in 60 new pairs; and in campaigns where the gate accepts almost everything, the sum of per-generation gate estimates overstates the gain several times (Section 7.1). Where we print a screening or sequential number we mark it "(screen)".

**Quality, speed and strength.** Search quality is measured at fixed nodes, speed with a benchmark, strength under a clock. A speedup is cashed as Elo under a clock or as wall-clock at fixed nodes, never both. Fixed-node results are immune to machine load; clock-based matches and benchmarks run only when CPU load reads below 15 %.

**Reporting conventions.** (i) Each figure carries opening set, control, pair count and tablebase use. (ii) When a match is saturated (almost no losses) the Elo estimator is not finite or is meaningless, so we report the game score with a Wilson 95 % interval on games (an approximation, since the two games of a pair are correlated). (iii) The ablation intervals are not corrected for multiplicity. We ran about 25 comparisons; using the reported intervals under a normal approximation, a Bonferroni threshold of 0.002 retains the input ablation, the mixed value target, the `c_base` result at 180,000 nodes, eight threads at 100 ms, the warm-start step and the tree-reuse screen, and loses result-valued terminals, the margin loss, averaging and the 750,000-node `c_base` cell, which we therefore treat as suggestive. (iv) Optional-stopping steps (an extension from 600 to 1,200 pairs decided after the first 600; a book check stopped at 37 of 200 pairs) are flagged where they occur.

---

## 7. Results

### 7.1 Training curve under one protocol

Table 1 and Fig. 2 give the main training result: every network of interest against the campaign's seed network, in a single protocol (1,000 nodes, balanced suite, 300 pairs, no tablebases, no sequential stopping, one current binary, 0 forfeits). The seed network is a 407-wide network trained cold on four generations of data played by an earlier 237-wide champion; the final campaign warm-starts from it and runs 20 generations of the recipe of Section 5.3 (in two consecutive segments of ten generations). Previous champions A, B and C are the three 237-wide networks that held the title before the 407-wide input was adopted (A:R26, Appendix A Table A1).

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

*Table 1. Fixed-protocol training curve. Generation 0 is the seed network (0 by definition).*

![Fig. 2. Fixed-protocol training curve: Elo of each generation against the seed network at 1,000 nodes (balanced suite, 300 pairs each), with the previous champions as reference.](figures/fig2-training-curve.svg)

The curve rises by about +80 Elo from generation 2 to generation 20 and flattens from generation 14 to 16 (+142.4, +152.7, +132.3, +153.4); adjacent differences are within about +/-40 and are noise. It cross-checks the decision matches: generation 10 to 20 is +47.8 on the curve against +52.8 [+35.9, +70.0] in the fixed-N match that crowned generation 20, and generation 10 over the seed network is +105.6 against +92.5 in an earlier joint-rating panel (Section 7.2).

**Caveats.** (a) There is one anchor; ratings relative to a single opponent are not a full rating and compress or stretch away from it. (b) Each row used a different seed and therefore a different 300-pair subset of the 600 suite openings, so the difference of two rows has about `sqrt(2)` times the per-point interval. (c) The 237-wide previous champions are compared at fixed nodes, so differences in time per node are not charged. (d) The curve is one campaign, one seed.

**What it replaces.** During the campaign each generation was gated at 1,000 nodes. The sum of those gate estimates is +285.6 for generations 1 to 10 against +105.6 measured on the curve, and +54.1 for generations 11 to 20 against +47.8 on the curve. Two earlier campaigns show the same pattern (sums of about +204 and +294 against fixed-N measurements of +24.4 and +76.5; Appendix F). Chained sequential estimates are therefore inflated, in the first segment by a factor of 2.7, and should not be used as a training curve. Validation loss falls monotonically but on moving windows and is not a strength curve either. In all 20 generations of the final campaign the best epoch was the last of six, so more training per generation is an untested lever (`TODO(data)`: epochs per generation; not run).

### 7.2 Single-scale lineage

A joint maximum-likelihood rating of eight networks on one protocol (balanced suite, fixed nodes, no tablebases, no sequential stopping; predecessor A pinned at zero per budget) gives the lineage on one scale. Pairs per pairing: 600, 300, 150 and 50 at the four budgets (A:R22).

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

The order is the same at every budget, and the generation-10 net's lead over previous champion C (+187, +202, +242, +238) does not shrink with search. This panel used a binary built before the in-tree repetition rule and result-valued terminals, so it portrays that engine, not the final one; the champion is not in it (`TODO(data)`: add the champion). The crowning history of the lineage under its changing protocols is in Appendix E; it is not a cumulative scale.

### 7.3 The move-outcome input

Two networks were trained cold on equal data budgets, one with the 407-value input and one with the 237-value input of the earlier lineage, and played each other on the balanced suite, 600 pairs, no tablebases, fixed N (A:R4):

| Control | Elo of 407 over 237 [95 % CI] |
| --- | --- |
| 1,000 nodes | +167.3 [+145.9, +190.0] |
| 100 ms per move | +182.8 [+162.0, +205.0] |

The gain at the clock exceeds the gain at fixed nodes, so the extra cost of building the move features is repaid. Validation metrics on each arm's own held-out rows: policy top-1 0.666 against 0.636, value MAE 0.103 against 0.112, margin MAE 8.33 against 8.73 stones.

**Limits of the evidence.** (i) One training run per arm, so the interval contains match variance but not training variance. (ii) The arms' data came from *different* self-play networks: the 407 arm trained on data played by previous champion B (generation 75), the 237 control on data played by later generations (92 to 95) of the same campaign. If later generations are stronger, as the lineage suggests but we did not measure for these generations, the control had the better data and the confound works *against* the 407 arm; we cannot exclude that it also changes the data's distribution in other ways. (iii) The 407-wide input also has more raw dimensions, so capacity and information are not separated. `TODO(data)`: a second training seed per arm, and a 237-wide control whose first hidden layer is widened to 344 units, about the 407-wide network's parameter count, which separates capacity from features (both at fixed nodes). We did not repeat the ablation on another ruleset, so we make no claim that the effect carries beyond the Kazakh rules.

The step from the last 237-wide champion to the first 407-wide champion measured +197.9 [+177.1, +220.0] (suite, 100 ms, tablebases), which includes the margin loss and policy-mask changes made at the same time.

### 7.4 Component ablations

We split the components by what can be toggled at play time. The **core block** is the search side, where a component can be toggled on the champion playing itself on the balanced suite. Three rows are re-run that way (`TODO(data)`): the terminal convention at 1,000 nodes (600 pairs, no tablebases), and threads and tablebases at 100 ms (200 pairs, machine alone). The other three are not. The exploration schedule, tree reuse and the solver are established techniques (AlphaZero's visit-dependent coefficient, tree reuse as in Lc0 and KataGo, Winands et al.'s solver), already measured here with their intervals under the stated protocols. The `c_base` effect only appears above about 180,000 simulations, so re-running it would cost about a day of machine time for a figure that would not change the paper's argument.

| Component | Historical figure, Elo [95 % CI] | Historical protocol | Re-run on champion |
| --- | --- | --- | --- |
| Result-valued terminals vs margin/162 | +22.0 [+7.8, +36.3]; +13.9 [-0.1, +27.9] (screen) | generation-10 net vs itself, suite; 100 ms, 600 pairs, TB; 1,000 nodes, no TB | TODO(data) |
| `c_base = 2000` vs constant coefficient | +68.0 [+32.7, +104.8]; +59.6 [+18.4, +102.6] | generation-10 net vs itself, suite, 180,000 nodes (150 pairs); 750,000 nodes (100 pairs) | Not re-run (established; see text) |
| Tree reuse between moves | +15.9 [+6.1, +25.8] (screen) | 8,600 nodes, 600 pairs, random 8-ply openings, TB, older net | Not re-run (established; see text) |
| 8 threads vs 1, one game | +120.1 [+89.4, +152.6]; +65.0 [+23.8, +108.1] | generation-10 net, suite, TB; 100 ms (200 pairs); 1 s (100 pairs, 81 reconstructed from a run log after an interruption) | TODO(data) |
| MCTS-Solver on/off | +4.6 [-0.9, +10.2] (screen) | 2,000 nodes, 150 pairs, random 4-ply, TB | Not re-run (established; see text) |
| Tablebases on/off | +22.6 [-1.3, +46.7]; -1.7 [-25.6, +22.1] | generation-10 net, suite; 100 ms (200 pairs); 1 s (100 pairs) | TODO(data) |

*Table 3. Core block: search-side components, historical figures and the re-run on the champion where it is made.*

Reading notes. The exploration schedule is AlphaZero's own: a constant coefficient had been used in the project's first search, and restoring the schedule recovers about +60 to +68 at long budgets and nothing measurable at 1,000 and 8,000 nodes (Appendix F); it is a reproduction of a known technique, not a discovery. At 1,000 nodes few searches reach a terminal, hence the smaller terminal screen. Eight threads are root-parallel over at most nine candidates; at fixed nodes they reproduce the one-thread game records exactly. For the solver the independent evidence is the missed-win count: before the solver, 679 half-moves in 134 of 200 self-play games at 1,000 nodes had an immediate win available and played something else, against none after; in a separate 150-pair match at 2,000 nodes the old engine missed 648 in 113 games and the new one none (A:R, solver record); a clock comparison failed as an instrument because external engine processes lost games on time. Tablebases give no measurable Elo, consistent with their 0.14 % reach in self-play.

The **historical block** holds training-side components, which need a retrained network to toggle; they stay under their original protocols.

| Component | Elo [95 % CI] | Protocol (Kind: D decision, S screen) |
| --- | --- | --- |
| Mixed value target (`0.75` search value) | +26.1 [+12.1, +40.2] | vs the previous recipe's champion; 100 ms, 600 pairs, random 8-ply, TB (D) |
| Warm start + window of 4 vs cold + window of 2 | +76.5 [+63.4, +89.8] | two changes at once; 100 ms, 600 pairs, random 8-ply, TB (D) |
| Margin loss (scale 12, Huber, weight 0.2) | +18.3 [+5.7, +30.9] | one generation; 1,000 nodes, 1,200 pairs (extended after seeing the first 600), suite (S) |
| Weight averaging (EMA) | +14.5 [+3.6, +25.4] | EMA vs raw weights of one run; 1,000 nodes, 600 pairs, random 8-ply (S) |
| 128 vs 64 self-play simulations | +14.8 [+2.8, +26.8] | 1,000 nodes, 600 pairs, random 8-ply (S) |
| Illegal-pit policy mask | -0.6 [-16.7, +15.5] | one generation; 1,000 nodes, 600 pairs, suite (S) |

*Table 4. Historical block: training-side components. Figures from different protocols are never added.*

Fig. 4 shows both blocks as a forest plot with the protocol group marked. Only the first two rows were decisions; the others are screens whose estimate is upward-biased at stopping and are therefore ordered, not ranked. Under the multiplicity rule of Section 6 the mixed value target and the warm start survive; the margin loss and averaging are suggestive.

![Fig. 4. Ablation effects with 95 % intervals, grouped by protocol. Intervals are not corrected for multiplicity.](figures/fig4-ablations.svg)

### 7.5 Strength versus time

A larger network costs more per node, so whether it pays depends on the budget. We compare a residual network (a 256-wide stem with three residual blocks on the 407-wide input; about 2.4 times the cost per node) with the champion's small perceptron, both with tablebases at the clock rows, on the balanced suite (A:R16). Positive values favour the residual network.

| Control | Pairs | Elo of residual over small network [95 % CI] |
| --- | ---: | --- |
| 1,000 nodes (screen, no TB) | 600 | +98.4 [+79.7, +117.7] |
| 100 ms | 600 | -19.4 [-36.9, -2.0] |
| 300 ms | 100 | TODO(data) |
| 1 s | 300 | +8.7 [-14.6, +32.0] |
| 3 s | 100 | TODO(data) |

*Table 5. Residual network against the champion's perceptron at fixed nodes and under a clock.*

![Fig. 3. Strength of the residual network relative to the small network at fixed nodes and at 100 ms, 300 ms, 1 s and 3 s per move.](figures/fig3-strength-vs-budget.svg)

At fixed nodes, where the higher cost per node is not charged, the residual network wins clearly. At 100 ms it loses; at 1 s the difference is within noise and the point estimate is positive. The same reversal appeared in the 237-wide family: a residual 237-wide network gave +43.7 [+31.4, +56.0] at 1,000 nodes (random 8-ply), -10.4 [-35.3, +14.4] at 100 ms and +8.7 [-16.5, +33.9] at 1.6 s; a 512x512 perceptron gave +37.8 [+25.1, +50.5] at 1,000 nodes and -26.7 [-50.7, -2.9] at 100 ms (A:R16). The 300 ms and 3 s cells are being measured (100 pairs each, tablebases on both sides, machine alone). **The statement "a small network is right for a CPU clock" is a conclusion for clocks up to about 1 s only**; if the residual network is ahead at 3 s it becomes "for clocks below X". Within the perceptron, the one node-doubling curve we have is for an early 237-wide network and is relegated to Appendix F; a doubling curve for the champion is pending (`TODO(data)`). The joint panel of Section 7.2 shows that the champion's lead over earlier networks does not shrink between 1,000 and 512,000 nodes.

### 7.6 Sanity baselines and the external anchor

The champion (tablebases, no book) against our own classical engines, balanced suite, fixed N, machine alone (A:R23). Scores are game scores for the champion with Wilson 95 % intervals on games:

| Rival | 100 ms (200 pairs) | 1 s (100 pairs) | 5 s (50 pairs) |
| --- | --- | --- | --- |
| `ab-nnue` | 0.983 [0.964, 0.991] (388-10-2) | 0.978 [0.946, 0.991] (192-7-1) | 0.995 [0.954, 0.999] (99-1-0) |
| `ab-classic` | 0.974 [0.953, 0.985] (386-7-7) | 0.975 [0.943, 0.989] (192-6-2) | 0.975 [0.923, 0.992] (97-1-2) |

*Table 6. Score of the champion against classical baselines (W-D-L in games).* Plain MCTS with random rollouts and three simple greedy or random agents were beaten in essentially every game (399-1-0 or 400-0-0). The classical engines are our own and lightly tuned; this table is a sanity check, not a measure of strength relative to competitive alpha-beta programs. The 5 s runs had seven timeout forfeits in total.

The only third-party opponent is an open-source AlphaZero for the game (checkpoint at 4,800 training steps), reached over our protocol bridge. Our classical engine scored 399 of 400 against it and an early AlphaZero agent scored 59-0-1 in 30 pairs (Wilson 95 % on games [0.925, 0.999]); the anchor has no discriminating power left and says nothing about stronger systems.

**An indirect comparison with the 41-million-parameter AlphaZero.** No direct match is possible: Zhussupova (2026) publishes no weights (Section 3). Both systems have, however, played the same kind of opponent, the built-in levels of a commercial mobile application, and the comparison runs through it.

- *Their result.* Their final network beats levels 1 to 3 of "the Togyz Qumalaq mobile app", playing first, and does not beat level 4 ("remains an open challenge"); no game counts or time control are given.
- *Our result.* On 2026-09-18 an early network of ours (the 237-wide network that opens Appendix E, with an opening book, 10 s per move, no tablebases) won a complete game against the top level of TogyzQumalaq Pro (`com.togyzqumalaq.mobile`, publisher T. Dyussebayev), as White, 91 to 71 in 135 plies (A:R31). The engine chose every one of its moves; a person transcribed moves between the application and the engine and chose none.
- *The assumption that links them.* Their paper does not name the application. We assume it is TogyzQumalaq Pro. The first author surveyed the Togyz Qumalaq applications in the Android and iOS stores, and this is the only one whose built-in opponent has four difficulty levels, which matches their "level 4". The number of levels is our own observation of the application; we found no public documentation of it.

Under that assumption, a network of ours that is eight crownings older than the champion, each crowning a fixed-N win over its predecessor (Appendix E), beat the level their network reports as unbeaten, so our engine is the stronger of the two. We state the limits plainly. It is one game against one level, not a rate. The link between the two results is an assumption, likely but not confirmed by their text. Neither side controlled the other's conditions (hardware, time per move, the application's version). It is not a head-to-head between the two agents. `TODO(data)`: a series of games of the champion against the application's top level, with a game count, and a rated series on the public platform.

### 7.7 The opening book and human theory

**A time-handicap check, not an independent strength measurement.** The first book (12,073 positions) played against the same agent without it, both with tablebases, 100 ms, every game from the initial position, scored +285.2 [+204.8, +403.8] (score 0.838) in 37 pairs, stopped early because the interval was far from zero. We do not treat this as the value of a book: the pairs all start from one position, so they are not independent draws from a population of openings and the pentanomial interval's coverage is unknown; the book side effectively replays 1,000,000-node searches against a 100 ms search by the same network, which is a time-odds handicap; and the run stopped early (A:R28). `TODO(data)`: a fixed-N measurement from diverse in-book positions at two or more controls. An older book built by an early network, with moves drawn by temperature, cost the champion's predecessor -292.9 [-339.3, -253.8] (200 pairs), and a book must be rebuilt for every champion (A:R23).

**First moves.** Table 7 gives the value of each first move for White (completed Q, result scale; an expected score is `(1 + Q)/2`, so +0.116 is about 0.56), against the older book (in stones) and the ranking by Shambayev (2024).

| Move | Book value (rank) | Older book, stones (rank) | Shambayev (2024) |
| --- | ---: | ---: | --- |
| `65` | +0.116 (1) | -18.55 (5) | "less strong" |
| `43` | +0.021 (2) | +20.82 (1) | "very unpleasant for Black" |
| `21` | -0.086 (3) | +17.68 (2) | "deserves attention" |
| `87` | -0.179 (4) | -25.24 (6) | "deserves attention" |
| `32` | -0.182 (5) | -33.70 (8) | "less strong" |
| `54` | -0.202 (6) | +11.13 (3) | "less strong" |
| `76` | -0.206 (7) | -28.40 (7) | "the most common and probably the best" |
| `98` | -0.267 (8) | -14.19 (4) | "less strong" |
| `19` | -0.807 (9) | -47.21 (9) | "loses almost immediately" |

*Table 7. First-move values.* ![Fig. 5. Book values of the nine first moves against the human ranking.](figures/fig5-first-moves.svg)

Spearman rank correlations over the nine moves are +0.53 (book against older book), +0.38 (book against Shambayev) and +0.27 (older book against Shambayev); none is distinguishable from zero (the two-sided 5 % critical value for `n = 9` is about 0.68). Each value comes from a single search of one network with no uncertainty attached, and the older book ranks the moves quite differently, so the ranking is net-dependent. We therefore state the finding as a hypothesis: the engine rates `65` above `76`, the move humans play most, by 0.32 on the result scale, and `76` is rated sharp (after it Black has exactly one good reply, `98`; all others lose 0.44 to 0.95). A test would play both first moves as two-ply openings, the champion against itself, a few hundred pairs at a long control (`TODO(data)`). Agreement is clear on one point only: `19`, the only first move that captures nothing, is the worst by a wide margin in both engine and literature.

**Coverage.** In the first book 9,858 of 12,073 positions lie under `1.65` and only 32 under `1.76`, because reach follows the engine's own values; the second version covers every first move and each of the 73 first-move/reply pairs with at least 33 positions.

---

## 8. Discussion

**What the evidence supports.** The largest effect we measured is the move-outcome input (+167 to +183 against a 237-value input, one seed per arm), followed by the exploration schedule at long budgets, threads at short clocks, and value and terminal conventions of order 20 Elo. The ablations are not a decomposition of the champion's strength: protocols differ, effects are not additive across them, and several are screens. The rows of Table 3 re-run on the champion are comparable with each other; the rest keep their historical protocols.

**Why the input helps, and what we do not know.** Where a sowing ends depends on the exact stone count modulo 18, which a small perceptron on one-hot counts learns poorly; the diagnostic of Section 5.1 is consistent with that account. Two alternatives remain open: that a larger 237-wide network would close the gap, and that the effect is specific to this ruleset. Section 7.3 lists the controls that would separate them. We propose the outcome input as a default for sowing-game engines, shown here on one ruleset.

**Small networks and the clock.** The network has 173,067 parameters and a forward pass of about 2.7 microseconds, and the search spends its time on simulations. Larger networks win at fixed nodes and lose or tie at short clocks; the gap closes with time (Table 5). This is an instance of the trade of training against test-time compute: at short clocks, strength per microsecond matters more than strength per simulation. The conclusion is for clocks of about 1 s or less until the 3 s point is in.

**Methodological points.** (i) Sequential acceptance tests used as a training signal are inflated; fixed-N matches against one anchor give a trustworthy curve. (ii) A screening result can be wrong in sign at the decision stage. (iii) The gate accepts almost every generation (79 of 80), so a gate figure says nothing about whether to keep a net. Negative results (an int8 network, a cheaper campaign preset, keeping only late positions) are in Appendix F with what each shows.

**Limitations.**

1. **Self-play Elo only.** Every number compares our agents with each other or with our own classical engines. There is no head-to-head with any strong third-party program and no rated human games. The comparison with the 41-million-parameter AlphaZero is indirect, rests on one game, and assumes that both papers' applications are the same (Section 7.6).
2. **Single training seed.** The input ablation, the training curve and every training-side ablation come from one run.
3. **Mixed protocols and multiplicity.** The ablation intervals do not correct for multiplicity, and three of the six core rows keep their historical protocols (Section 7.4).
4. **Selector circularity.** One suite, selected by one network.
5. **Rules.** Eight of nine rules questions are open; two of them would force redoing perft, tablebases, network and book if closed the other way. Perft agrees with the single external source, which does not exercise all of them.
6. **Data.** Datasets before 2026-10-09 were deleted; the networks that made them are kept, so they could be regenerated with fixed seeds.
7. **One game, one ruleset measured.** Only the Kazakh ruleset was trained and measured.
8. **Baselines.** The classical engines are ours and lightly tuned.

---

## 9. Future work

1. **External validation:** a series of games of the champion against the commercial application's top level, to turn the single game of Section 7.6 into a rate; a head-to-head with the 41-million-parameter AlphaZero only if its authors publish weights; a rated series on the public platform with a game count.
2. **The pending data of this revision:** three core rows on the champion (Table 3), the second seed and capacity control for the input, the 300 ms and 3 s points, the second suite, the book from diverse positions and the two-ply opening matches.
3. **Training:** randomised search budget per move in self-play (KataGo's playout cap randomisation), more epochs per generation, reanalysis.
4. **A book with a broader opponent prior**, so human openings such as `1.76` have replies.
5. **Exact knowledge:** tablebases beyond seven stones are RAM-bound and showed no measurable Elo.

---

## References

1. Danihelka, I., Guez, A., Schrittwieser, J., Silver, D. Policy improvement by planning with Gumbel. International Conference on Learning Representations (ICLR), 2022. OpenReview bERaNdoegnO.
2. Winands, M. H. M., Björnsson, Y., Saito, J.-T. Monte-Carlo Tree Search Solver. Computers and Games (CG 2008), LNCS 5131, Springer, 2008, pp. 25-36. doi:10.1007/978-3-540-87608-3_3.
3. Romein, J. W., Bal, H. E. Solving awari with parallel retrograde analysis. Computer 36(10), 26-33, 2003. doi:10.1109/MC.2003.1236468.
4. Irving, G., Donkers, J., Uiterwijk, J. Solving Kalah. ICGA Journal 23(3), 139-147, 2000. doi:10.3233/ICG-2000-23303.
5. Neumann, O., Gros, C. Scaling laws for a multi-agent reinforcement learning model. arXiv:2210.00849, 2022 (ICLR 2023); AlphaZero neural scaling and Zipf's law: a tale of board games and power laws. arXiv:2412.11979, 2024.
6. Wu, D. J. Accelerating self-play learning in Go. arXiv:1902.10565, 2019.
7. Jones, A. L. Scaling scaling laws with board games. arXiv:2104.03113, 2021.
8. Silver, D. et al. A general reinforcement learning algorithm that masters chess, shogi, and Go through self-play. Science 362(6419), 1140-1144, 2018. doi:10.1126/science.aar6404.
9. Silver, D. et al. Mastering the game of Go without human knowledge. Nature 550(7676), 354-359, 2017. doi:10.1038/nature24270.
10. Silver, D. et al. Mastering the game of Go with deep neural networks and tree search. Nature 529(7587), 484-489, 2016. doi:10.1038/nature16961.
11. Zhussupova, D. Applying self-play reinforcement learning to Kazakh national board games: a case study on Togyzkumalak. Journal of Problems in Computer Science and Information Technologies 4(2), 3-13, 2026. doi:10.26577/jpcsit4220261.
12. Shambayev, Y. Opening article on togyzkumalak, habr.com/ru/articles/800993, 2024.
13. Wald, A. Sequential tests of statistical hypotheses. Annals of Mathematical Statistics 16(2), 117-186, 1945. doi:10.1214/aoms/1177731118.
14. Stockfish fishtest, https://github.com/official-stockfish/fishtest; Van den Bergh, M. Normalized Elo, http://hardy.uhasselt.be/Fishtest/normalized_elo.pdf; Pohl, S. UHO (Unbalanced Human Openings), https://www.sp-cc.de/uho_2024.htm.
15. Nasu, Y. Efficiently updatable neural-network-based evaluation functions for computer shogi. Ziosoft Computer Shogi Club, 2018. https://github.com/ynasu87/nnue/blob/master/docs/nnue.pdf.
16. Eraly-ml, `alpha_zero_toguz_Qumalaq`, fork of M. Hu's AlphaZero code, MIT.

---

## Appendix A. Data and code availability

This appendix is the only place where repository names, internal identifiers and file pointers appear. Records are experiment logs in `experiments/log/`, result files in `experiments/results/`, campaign tables in `experiments/`.

**Table A1. Roles and repository names.**

| Role in the text | Repository name | Width |
| --- | --- | ---: |
| Champion (generation 20) | `fb311c-gen20` | 407 |
| Generation-10 net | `fb311c-gen10` | 407 |
| Seed network | `fb38-new407` | 407 |
| Previous champion A | `v34-gen60` | 237 |
| Previous champion B | `v35b-gen75` | 237 |
| Previous champion C | `v35c-gen115` | 237 |
| Early networks 1, 2, 3 | `az-p7-gen6`, `v31-mix075`, `v33-gen30` | 237 |
| Residual network | `fb36-res3` | 407 |
| Classical baselines | `ab-classic`, `ab-nnue` | |
| Third-party anchor | `alpha_zero_toguz_Qumalaq` | |
| Early network that played the application (Section 7.6) | `az-gen7` | 237 |

**Table A2. Records.** R*n* in the text resolves as follows (log files in `experiments/log/` unless stated).

| Ref | Subject | Record |
| --- | --- | --- |
| R1 | Perft and rules | ADR 0007 addendum 2026-09-13; `docs/rules-kazakh.md`; `docs/rules-open-questions.md` |
| R2 | Tablebase reach in self-play | `2026-10-05-roadmap-3.10-tablebase-reach` |
| R3 | Encoding diagnostic | `2026-09-27-roadmap-3.8-step0-encoding-diagnostic` |
| R4 | Input ablation | `2026-10-06-roadmap-3.8-move-features` |
| R16 | Residual and size comparisons; time rows | `2026-09-28-roadmap-3.5-v35-and-size-screen`, `2026-10-07-roadmap-3.6-movetime1600`, `2026-10-09-roadmap-3.6-res3`; pending rows: `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime{300,3000}.json` |
| R21 | Opening suite | `2026-09-28-roadmap-1.10-opening-suite`, `2026-10-08-roadmap-1.13-suite-rebalance` |
| R22 | Joint panel | `2026-10-08-roadmap-1.11-panel` |
| R23 | Classical engines, tablebases, older book | `2026-10-07-roadmap-1.12-book-and-portrait` |
| R26 | Fixed-protocol curve | `experiments/results/2026-10-10-paper-curve-*-vs-fb38-new407-n1000.json` (13 files); driver `experiments/batch/runs/paper-curves/chain.sh` |
| R27 | Campaign table, gate figures | `experiments/fb311c-campaign-kazakh.csv` |
| R28 | Opening book | `2026-10-10-book-fb311c-gen20`; `experiments/paper/book/` |
| R29 | Compute | `experiments/paper/compute.md` (stale; regenerate with `python/plots/paper_stats.py`) |
| R30 | Self-play statistics | `experiments/paper/selfplay-stats.md` |
| R31 | Game against the mobile application | `experiments/results/manual/2026-09-18_victoria-vs-togyzqumalaq-pro.md` and its `.tkn`; `docs/external-contenders.md` §8.1-8.2 |

Other records used: margin loss (`2026-10-06-roadmap-3.14-margin-loss`), policy mask and late-keep (`2026-10-06-roadmap-3.15-3.18-screens`), averaging (`2026-09-27-roadmap-3.7-ema`), value mix (`2026-09-25-roadmap-3.1-value-mix`), terminals (`2026-10-07-mcts-terminal-value-screen`), `c_base` (`2026-09-28-roadmap-4.7-puct-growth`, `2026-10-07-roadmap-4.7-confirmation`), tree reuse (`2026-09-27-roadmap-4.1-tree-reuse`), threads (`2026-10-08-roadmap-4.3-threads`), solver (`2026-09-24-mcts-solver-proven-wins`), warm start (`2026-09-27-roadmap-3.4-v34-warm-start-campaign`), preset (`2026-10-06-roadmap-3.11-campaign-preset`), int8 (roadmap item 3.21 and `experiments/results/2026-10-09-3.21-int8-vs-f32-movetime100.json`), `normalise_q` (`2026-09-18-phase7-blockE-three-publishable-measurements`), node doubling (`2026-09-25-roadmap-1.1-az-node-scaling`), `c_puct` grid (`2026-09-20-roadmap-1.3-closing-gumbel-sweep`), external anchor (`2026-09-14-criterion5-alphazero-external-anchor`, `2026-09-18-phase6-closing-final-strength-portrait`).

**Code and licence.** GPL-3.0-only; Rust 1.98.1 (pinned), Python 3 with `uv`, PyTorch with CUDA for training. The engine described here is the repository tag `v1.0` (commit `9b0e98c`); the figures are rebuilt from the result files by `python/plots/paper_figures.py` and the statistics by `python/plots/paper_stats.py`. Every record names the commit of the binary that produced it; we do not list binary hashes separately. `docs/paper/README.md` lists the regeneration commands per table.

**Models, suite, book.** All networks are in `data/nets/kazakh/` (`.safetensors` and `.train.json`); the champion is versioned in git. The balanced suite is `data/openings/kazakh-balanced-600.txt` (SHA-256 `5b3866be...`, recorded in each result file) and the book is `data/books/kazakh-fb311c-gen20.tkb`. `TODO(data)`: deposit the final training window and the net files in a long-term archive with a DOI.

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

From the archived datasets (45 files, 769,000 games, 82,334,375 positions). The final-recipe lineage, four random opening plies, temperature-1 sampling to ply 12:

| Generation | Games | Mean length | Median | p90 | White wins | Draws | Black wins | Mean abs. margin |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 | 18,000 | 118.5 | 120 | 176 | 0.685 | 0.023 | 0.292 | 25.3 |
| 11 | 18,000 | 119.9 | 121 | 178 | 0.672 | 0.029 | 0.299 | 24.8 |
| 12 | 18,000 | 120.5 | 122 | 179 | 0.677 | 0.028 | 0.296 | 24.9 |
| 13 | 18,000 | 121.5 | 123 | 180 | 0.672 | 0.028 | 0.300 | 24.5 |
| 14 | 18,000 | 121.8 | 123 | 180 | 0.674 | 0.027 | 0.300 | 24.6 |
| 15 | 18,000 | 121.9 | 123 | 181 | 0.673 | 0.027 | 0.300 | 24.9 |

The first-player share (0.67 to 0.69) belongs to games started from random plies played by a stochastic policy; it is not the first-player advantage under best play, for which the engine's estimate is +0.116 (an expected score of about 0.56). Earlier datasets differ: draws are 5.1 to 5.7 % in the first campaigns, and in one late generation of the first campaign Black won 0.920 of games. We do not explain this asymmetry. Generations 16 to 20 match generation 15 within a point (white 67.2-68.2 %, draws 2.5-2.9 %, mean length 122.0-123.4 plies; `experiments/paper/selfplay-stats.md`). `TODO(data)`: tuzdik frequency and time of creation.

## Appendix D. Compute

Regenerated on the repository state of 2026-10-10 (the committed compute table predates generations 15 to 20 and is stale).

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

Arena matches: 428 result files, 104.6 h summed (an over-estimate where fixed-node matches ran concurrently; it excludes perft, benchmarks, tablebase generation, NNUE training, tuning, failed runs and idle time). From generation 4 on, a generation of the final recipe costs 25 to 30 minutes and the 20-generation campaign is a single overnight job. GPU hours are not separated from the CPU phases (`TODO(data)`), and the tablebase generation is untimed (`TODO(data)`).

## Appendix E. Crowning history of the lineage

Each network was crowned by a fixed-N decision against its predecessor. The protocol changed during the project, so the Elo column is not cumulative.

| Network | Against | Elo [95 % CI] | Protocol |
| --- | --- | --- | --- |
| Early (237) | `ab-nnue` | +97.1 [+65.2, +130.8] | SPRT, 200 pairs, 100 ms, random 4-ply (screen) |
| `az-p7-gen6` | early | +162.3 [+144.9, +180.5] | 600 pairs, 100 ms, random 8-ply |
| `v31-mix075` | `az-p7-gen6` | +26.1 [+12.1, +40.2] | same, TB |
| `v33-gen30` | `v31-mix075` | +24.4 [+11.5, +37.3] | same |
| `v34-gen60` (A) | `v33-gen30` | +76.5 [+63.4, +89.8] | same |
| `v35b-gen75` (B) | A | +104.4 [+85.4, +124.0] | 600 pairs, 100 ms, balanced suite, TB |
| `v35c-gen115` (C) | B | +62.3 [+44.0, +81.0] | same |
| `fb311c-gen10` | C | +197.9 [+177.1, +220.0] | same |
| `fb311c-gen20` | `fb311c-gen10` | +52.8 [+35.9, +70.0] | same, pentanomial [65, 28, 312, 51, 144] |

`v35c-gen115` is a 237-wide continuation of the `v35b` campaign and not an ancestor of the 407-wide line; the seed network was trained cold on data played by `v35b-gen75`, and `fb311c-gen10` is the tenth generation of the campaign warm-started from it.

## Appendix F. Additional and historical measurements

- **Gate sums.** Per-generation gate estimates of the final campaign (1,000 nodes, sequential, 100 to 600 pairs; generations 1 to 20): +40.4, +65.0, +22.4, +6.6, +55.1, +18.7, +31.8, +22.9, +20.1, +2.8, +13.7, +21.6, +10.5, -2.9, +5.0, +4.3, +1.2, -10.1, +8.5, +2.4. The campaign table sums to +285.6 (generations 1 to 10) and +54.1 (11 to 20); the one-decimal values printed here sum to +285.8 and +54.2, a rounding difference. Earlier campaigns: gate sums of about +204 over 30 generations against +24.4 [+11.5, +37.3] at fixed N, and about +294 against +76.5 [+63.4, +89.8]. The overstatement is consistent with optional-stopping inflation, but this was not isolated.
- **Tree reuse at the clock.** +8.3 (about +/-25) at 100 ms (400 pairs) and +5.2 (about +/-50) at 1.6 s (100 pairs).
- **`c_base` three-way sweep** on a previous champion: +41.9 [+7.0, +77.6] at 64,000 nodes; -2.6 [-18.2, +13.0] at 1,000; -9.8 [-33.5, +13.7] at 8,000 (screens).
- **Native versus ONNX inference**, same network, equal time: +22.0 [+5.7, +38.4] at 100 ms (300 pairs), +52.5 [+27.4, +78.2] at 1 s (100 pairs); an implementation detail.
- **Early value-target result** (low power): training the value head on the game result instead of the normalised margin measured +221.1 [+124.6, +364.1] in 24 pairs; the engine's null control at that size was about +/-91.
- **Sequential figures:** `ab-nnue` over `ab-classic` +194.3 [+160.9, +231.4] at 5,000 nodes (200 pairs, SPRT).
- **Tablebases, other cells:** -6.9 [-54.5, +40.4] at 5 s (50 pairs, six timeout forfeits); an earlier network +16.5 [-0.7, +33.9] at 1,000 nodes and +6.5 [-8.9, +22.0] at 100 ms (400 pairs).
- **Node doubling** (early 237-wide network, tablebases on; 2N over N): +42.5 [+25.2, +60.0] at 8,600 nodes (about 100 ms); +53.7 [+36.3, +71.4] at 38,000; +28.7 [+10.8, +46.8] at 180,000; -13.9 [-53.8, +25.7] at 750,000 (50 pairs, 40 of 50 split). The curve predates the visit-dependent exploration coefficient, which gains about +60 at 750,000 nodes, so part of the plateau may have been the exploration schedule (an interpretation).
- **Negative and null results, with what each shows.** A residual 237-wide network and a 512x512 perceptron, see Section 7.5 (size does not pay at short clocks). An int8 trunk: -7.2 [-22.6, +8.1] at 100 ms, 600 pairs, and not faster (2.85 against 2.68 microseconds per evaluation), because the trunk is gather-bound at batch 1 to 5. A campaign preset (growing window, latest-net training, six samples per new row, catastrophe gate) after ten generations: -31.6 [-49.5, -14.0] at equal generations and -4.6 [-21.9, +12.6] at equal machine time (1,000 nodes, 600 pairs, suite). Keeping only late positions: +0.6 [-16.3, +17.4] at twice the training time. `normalise_q` in the Gumbel transform: -2.3 [-13.8, +9.1] at the decision stage where screening said +18.0 (a sign reversal). Re-scoring the suite: signal-to-noise 2.85 against 2.73 (+4.4 %). A `c_puct` tuning grid (0.75, 1.0, 2.5 against 1.5, all within noise; 4.0 lost -74.3 [-108.4, -41.5]).

## Appendix G. Rules notes and the Bestemshi variant

Seven of about 164,000 recorded arena games ended at the 500-half-move cap, the only termination a cycle produced before the repetition rule existed. The 500-half-move cap is the only rules difference between the engine core and the public platform used for the bot. The Bestemshi variant (5x5, no tuzdik) is solved up to `s = 20` (21 of its 51 layers) and plays no part in the results.

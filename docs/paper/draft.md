# A Small-Network AlphaZero for Toguz Korgool: Move-Outcome Inputs, Training and Measurement on a Single Consumer Laptop

**Gonzalo Bobillo Rincón**  
*Independent researcher, Spain · gonzalobobillo@gmail.com*

*Working copy, revision 3, condensed (main text cut and material moved to Appendices A, F, G, H, I, J, K, L and M; see `docs/paper/README.md`): responding to `review-3.md` (see `review-3-response.md`; revision 2 answered `review-2.md`, revision 1 `review-1.md`). Target venues: IEEE Transactions on Games, ICGA Journal. `TODO(data)` marks a measurement that does not exist yet or a record not yet in the repository (the matches of Section 7.6.1 against 9Q and 9qum.com, the series against the mobile application, the Table 1 re-run on the tagged build and the long-term archive); `TODO(ref)` marks a citation not yet verified. Both are removed before submission. Records are cited as "A:R*n*" and resolve in Appendix A (Data and code availability). Elo figures are those of the first-named side over the second, with a 95 % interval from the pentanomial normal approximation (Section 6); Table 2 uses a binomial likelihood on games instead (Section 7.2).*

---

## Abstract

Toguz Korgool (Togyzqumalaq) is a two-player mancala game with 162 stones and a permanent capture pit, the *tuzdik*. We present an open engine, built and measured on one laptop: a rules core matching an external perft table, exact endgame tablebases for up to seven stones, and an AlphaZero-style agent with a 173,067-parameter perceptron. Its distinctive input encodes each legal move's outcome (landing pit, captures, kazan gains, tuzdik, game end) next to the board. In networks trained cold on four generations of data, this 407-value encoding beats a 237-value encoding without move outcomes by about +165 Elo at 1,000 nodes (two seeds per arm, +153 to +168), and a 237-value control widened to the same parameter count recovers only +24 of the gap. The move block alone was not ablated. Most random openings are decided before the engines play, so we measure on 600 balanced openings (signal-to-noise 1.59-fold higher in one pairing). On one fixed protocol, a 20-generation campaign gains about +80 Elo from generation 2 to 20, and the champion stands +153 [+124, +185] above the campaign's seed network; per-generation acceptance tests overstate the first ten generations' gain 2.7-fold. A residual network beats the small perceptron at fixed nodes and loses at 100 ms per move. Against the alpha-beta/NNUE mode of the open-source 9Qumalaqv2 (book off, one core each, 1,000 ms, our rules; registered at 200 pairs, stopped at 25), the champion scored 49-0-1. Other strength figures are self-play. Code, networks, suite, book and results will be public.

---

## 1. Introduction

Toguz Korgool is played on two rows of nine pits ("otau") with a store ("kazan") per player and 162 stones, nine in each pit at the start (rules in Section 2). Two properties make it a useful testbed: the branching factor is small (at most nine moves) but the consequences of a move are not local (a pit with 18 stones or more laps the ring, a capture can move ten stones or more); and random openings are strongly unbalanced, so a methodology that ignores this wastes most of its games (Section 6).

**Contributions.**

1. **An open, verified engine** with exact knowledge: perft agreement with the only external table to depth 11, and exact tablebases for the real game up to seven stones (Section 4).
2. **A move-outcome input for a small network** (Sections 5.1 and 7.3). The input reports what each legal sowing would do. We compare the 407-value encoding with a 237-value encoding that has no move outcomes: the largest effect among the components we measured, in the cold-start regime of the ablation. The evidence is two training runs per arm and an equal-parameter control, on one ruleset; the move block alone was not ablated.
3. **A fixed-protocol training curve** of the final recipe against a single anchor, and the observation that the per-generation acceptance tests used during training badly overstate gains (Section 7.1). The recipe is assembled from established components (Section 3); Section 7.4 reports their effects in this domain, and we do not claim them as new.
4. **A measurement protocol for a low-draw game with unbalanced openings**: a balanced opening suite, the pair as the unit, and a rule for what may be reported (Section 6). An exploratory opening book (Section 7.7) is reported with explicit caveats.

---

## 2. The game

![Fig. 1. The board at the initial position (nine stones in every pit) with the numbering used in the text: White's pits are numbered 1 to 9 from White's left, Black's from Black's own left (so right to left in the drawing). The arrows show the direction of sowing, counter-clockwise. No move is drawn; the move `76` is worked in the text.](figures/fig1-board.svg)

The board has two rows of nine pits and two kazans. Each player's pits are numbered 1 to 9 in the direction of sowing (counter-clockwise); the opponent's row continues the ring, so a ring position is one of 18. A move empties one of the mover's pits (never the opponent's tuzdik) and distributes its stones one per pit. **The first stone goes back into the origin pit**, the next into the following pit, and so on around the ring; the exception is a pit of exactly one stone, which moves to the next pit. A pit with `n >= 2` stones therefore ends its last stone `n - 1` pits after the origin (modulo 18). With `n >= 18` each full lap gives one stone to every pit of the ring, the origin pit included; a stone that falls into a tuzdik goes to its owner's kazan. A move is written as the origin pit and the pit where the last stone lands, in that pit's own numbering (`76`: pit 7, last stone in pit 6 of the opponent's row; a trailing `x` marks tuzdik creation).

The last stone decides the move. If it lands in an opponent pit that then holds an even number of stones, those stones are captured into the mover's kazan. If it lands in an opponent pit that then holds exactly three, that pit becomes the mover's tuzdik, with three limits: one per player per game, never the opponent's pit 9, never symmetric to the opponent's own tuzdik. Every stone later sown into a tuzdik goes to its owner's kazan. The first player to hold 82 stones wins; 81-81 is a draw.

Two terminations are project conventions, not rules we found in a federation text: an automatic draw on threefold repetition (secondary sources describe it only on a player's claim) and a cap of 500 half-moves (Appendix G). None of the nine recorded questions about the rules has a federation ruling; eight remain open, each implemented with a documented default (A:R1). The paper concerns the Kazakh ruleset only.

The rules explain the opening. In the initial position pit `k` with nine stones ends `8` pits after the origin: the eight moves from pits 2 to 9 end in the opponent's row, making a pit of ten stones, which is even and captured. Pit 1 (`19`) ends on the mover's own side and captures nothing. Hence eight of the nine first moves capture exactly ten stones.

---

## 3. Related work and positioning

**AlphaZero and learned evaluation.** AlphaGo Zero and AlphaZero replaced hand-written evaluation and rollouts with a policy/value network trained on self-play MCTS targets (Silver et al. 2017, 2018). We follow that scheme and adopt, rather than introduce, Gumbel root selection with sequential halving (Danihelka et al. 2022), the visit-dependent exploration coefficient of AlphaZero's published pseudocode, the MCTS-Solver of Winands et al. (2008), a value target mixing the game result and the search value, and weight averaging and an auxiliary margin head in the manner of KataGo (Wu 2019). Our contribution on these is an account of their effect, in one small-network setting, under measured protocols. One deviation: Gumbel MuZero uses its own deterministic selection below the root, whereas we use PUCT there, for simplicity; we did not ablate the non-root rule.

**Hand-crafted move-level inputs.** AlphaGo's inputs included features that report the result of acting on a point (capture size, liberties after the move, ladder capture and escape), and KataGo added ladder features and pass-alive area (Silver et al. 2016; Wu 2019). TD-Gammon and the afterstate value functions of reinforcement learning are earlier precedents: Tesauro's network scored the position each legal move produces, and its strongest version added hand-crafted features (Tesauro 1995; Sutton and Barto 2018, §6.8). Our move block is akin to an afterstate input, an interpretation. That giving a network the outcome of a computation it would otherwise have to learn helps at small scale predates our work. We apply it to a game where the missing computation is modular sowing arithmetic; our claim is the measured size of the effect for this game, on one ruleset, and whether it carries to other sowing games is untested (Section 9).

**Mancala games.** Awari was solved by parallel retrograde analysis (Romein and Bal 2003) and Kalah by MTD(f) with endgame databases (Irving et al. 2000); our tablebases follow the Awari layering by stones in play. `TODO(ref)`: machine-learning work on Awari/Oware and Kalah beyond the solving papers. Neumann and Gros (2022, 2024) study how AlphaZero's strength scales with network size and compute in board games, and Jones (2021) shows that training and test-time compute trade at a stable rate, so the best network size depends on the search budget; Section 7.5 measures one instance.

**Toguz Korgool programs.** The strongest known program (Y. Shambayev's, a Pardubice world-championship winner) is not public. Zhussupova (2026) trains an AlphaZero with a 30-block residual network of 41 million parameters (172 GPU hours) and reports that it beats levels 1 to 3 of an unnamed mobile application while "level 4 remains an open challenge", without game counts; its repository publishes code but no trained weights (checked 2026-10-10), so no direct match is possible. Our third-party opponents are a weak open-source AlphaZero (Eraly-ml; Section 7.6) and the open alpha-beta engine 9Qumalaqv2 (Kalzhanov, 2026; Section 7.6.1). The AlphaZero behind the public platform 9qum.com appeared after the experiments were designed. `TODO(data)`: state how prior work was searched (databases, Kazakh- and Russian-language sources).

**Engine testing methodology.** Sequential probability ratio tests (Wald 1945) and the pentanomial pair model are standard in computer-chess testing (the Stockfish *fishtest* framework; Van den Bergh for the normalized-Elo and pentanomial statistics). Fishtest moved from balanced books to *unbalanced* human opening books to reduce draws between strong engines (Pohl's UHO collections); balanced sets have older precedents in the 3-move ballot of tournament checkers, each opening played from both sides (Schaeffer et al. 2007; Schaeffer 2009), and the near-even XOT lists of Othello (Berg 2010). Toguz Korgool has the opposite problem, few draws and openings that hand the pair to one colour (Section 6).

---

## 4. Exact knowledge

**Rules engine.** A position is a 33-byte copy value; the rules are a separate value so the same code serves four variants. The only external correctness reference is Shambayev's perft table: with the default configuration all eleven depths match exactly (14,811,651,049 leaves at depth 11; table in Appendix B), as do the 1,391 games that end in exactly 11 half-moves and the four of them with final score 88:10. The match does not exercise the order of the win-threshold and no-legal-move checks, so that order has no external verification (A:R1).

**Tablebases.** Positions are grouped in layers by the number of stones left on the board `s` and solved from the smallest layer up by retrograde analysis, with strongly connected components solved first and a fixed point inside each. The real game has tables for `s = 0..7`, with tuzdik state in the key and colour symmetry exploited (5.76 GiB on disk, about 7.65 GiB of RAM at the peak of generation, generated from scratch in 343 s; Appendix D). We know of no other published endgame table for this game. In search they give a leaf value of +1, 0 or -1. They are reached rarely in self-play: in 300 games of previous champion B (128 nodes per move) 45 of 32,349 non-terminal positions (0.14 %) had seven stones or fewer, because the two kazans then hold at least 155 and only a nearly level game gets there undecided (A:R2). Their effect on playing strength is not measurable in most settings (Section 7.4).

---

## 5. Method

### 5.1 The network and its input

The network reads a 407-value vector canonicalised to the side to move (a position and its colour-swapped twin give identical vectors) in two blocks:

- **Base block, 200 values.** For each of 18 canonical pits: the count divided by 9, a one-hot of the count (0 to 6 exact, 7 meaning "7 or more") and the parity; one-hots of each side's tuzdik pit; and each side's distance to victory.
- **Move-outcome block, 207 values (9 x 23).** For each of the mover's nine pits, if the move is legal: a one-hot of the landing pit over the 18 canonical pits, a capture flag, the mover's kazan gain, the rival's kazan gain, a tuzdik-creation flag and a game-ending flag. The block is zero for an illegal move.

The base block resolves counts exactly only up to six, but where a sowing lands, and so every capture and tuzdik, depends on the exact count, often far above seven. A diagnostic on an earlier 237-wide network found the policy predicted much worse when the played move's source pit held more than six stones (endgame top-1 accuracy 0.479 against 0.777; A:R3), a confound (a large pit also sows further) it did not remove; Section 7.3 tests the remedy for play. The encoder is verified against a stone-by-stone oracle on random positions.

The baseline of Section 7.3 is the 237-value input of the earlier lineage. It holds no move information: for each of the 18 canonical pits the count divided by 162, the eight-way one-hot of the count, the parity and an in-row flag (198 values); two 18-value tuzdik masks; the two kazans divided by 162; and a colour-to-move flag. It carries the board, tuzdik and kazan information of the base block on other scales (kazans raw, not as a distance to victory), plus the colour flag and an in-row flag that is constant in the Kazakh rules; it lacks the move block.

The network is an MLP `407 -> 256 -> 256` with ReLU and three linear heads on the last hidden layer: nine policy logits (one per source pit), a `tanh` value head, and a margin head that predicts the final stone difference in units of 12 stones and is used only in training. It has 173,067 parameters (the 237-wide control of Section 7.3 has 129,547). The policy is a softmax over the legal pits only, in the loss and in the search's priors. Inference is plain `f32` Rust that gathers only the active inputs of each layer; a forward pass costs about 2.7 microseconds at batch 1. The network is small on purpose: at equal time every extra microsecond per evaluation is one simulation fewer (Section 7.5). "Simulation" and "node" both mean one network evaluation.

### 5.2 Search

**Root.** With a budget of `N` simulations the search samples the candidates by the Gumbel-top-k trick over `logit + g` (all legal moves, at most nine) and divides `N` among them by sequential halving (Karnin et al. 2013), keeping after each phase the better half by `gumbel + logit + sigma(completedQ)`, with `sigma(q) = (c_visit + max_n) c_scale q`, `c_visit = 50`, `c_scale = 1`. The improved policy used as a training target is `softmax(logit + sigma(completedQ))` over the legal moves. Under a clock, rounds double until the next would not fit, then the last round is sized to the remaining time.

**Inside the tree.** Non-root nodes use PUCT (Rosin 2011), `Q + c(N) P sqrt(N_parent)/(1 + n_child)` with `c(N) = c_puct + ln((1 + N + c_base)/c_base)`, `c_puct = 1.5`, `c_base = 2000` in play (self-play keeps the constant coefficient: at 128 simulations the schedule adds at most about 0.06). A real terminal is valued by the game result for the mover (+1, 0, -1), on the same scale as the network and tablebase leaves (an earlier version used the stone margin divided by 162, which made finishing a won game look worse than continuing it). An MCTS-Solver propagates exact win, draw and loss proofs with a distance, and a proven root win is played, the shortest first, whatever the visit counts say. A threefold repetition is a draw in the search.

**Tree.** The tree is lazily expanded, memory-capped (1 GiB by default) and reused for the next move when the new position is a depth-1 or depth-2 descendant of the old root; one game can run root-parallel on several threads, bit-identical to one thread at fixed nodes.

### 5.3 Self-play and training

A generation produces 18,000 self-play games by the current champion at 128 simulations per move. The first four plies are uniformly random; moves up to ply 12 are sampled at temperature 1 from the improved policy, and the search's choice is played afterwards. A generation holds 2.04 to 2.15 million positions, each with the 407-value input, the improved policy, the game result `z`, the final margin `d` and the search's root value `q`.

Training is warm-started from the current champion on a window of the last four generations (about 8.2 to 8.5 million rows): six epochs, AdamW (weight decay 0.01), batch 1,024, learning rate 3e-4 with cosine decay, an exponential moving average of the weights (decay 0.9995) which is the exported network, and a 10 % validation split by game. The best epoch is chosen on the averaged network's validation policy plus value loss. For improved policy `pi`, legal-pit mask, result `z`, root value `q`, margin `d`, value output `v` and margin output `m`:

```
L = CE(pi, softmax over legal pits)  +  (v - (0.25 z + 0.75 q))^2  +  0.2 * Huber_1(m, d / 12)
```

A proven win reports `q = 1`. The margin head is never read by the search and model selection ignores its term; at generation 20 the validation shares are 90.6 % policy, 3.2 % value and 6.2 % margin (the earlier loss: Appendix L).

**The gate.** After each generation the candidate plays the incumbent at 1,000 nodes (100 to 600 pairs) under a sequential probability ratio test (`elo0 = -20`, `elo1 = 0`, `alpha = beta = 0.05`, truncated at 600 pairs) and is discarded only if the test accepts H0 (Elo = -20); a match that reaches the truncation without a verdict counts as an acceptance (generations 14 and 18 of the final campaign). It is a catastrophe detector, not a filter: across the seven campaigns that used such a gate (150 generations) it accepted 149 (Appendix L). Self-play always uses the latest accepted network; the champion of record is chosen by a separate fixed-N match (Section 6).

### 5.4 Classical baselines

`ab-classic` is principal-variation search with a transposition table and a linear evaluation of eight feature families (kazan difference, stones in play, tuzdik pits, parity, mobility, and others) tuned by Texel's method (Chess Programming Wiki). `ab-nnue` is the same search with a quantised network on a 237-value input, in the manner of Nasu (2018). Both are our own implementations, lightly tuned (`ab-nnue` ran 15 to 25 times below reachable speed in an internal review): sanity baselines, not the strongest alpha-beta programs possible.

### 5.5 The opening book

For each position the engine runs one fixed-node search (1,000,000 nodes, tablebases on) and stores every legal move with its completed Q (result scale, mover's view); the book plays the strict maximum. Positions are expanded by *reach probability*: the root has reach 1 and a child gets `reach x pi(move)`, with `pi` a softmax over completed Q at temperature 0.05 (the improved policy is nearly one-hot at this depth, which would give a one-line book); positions below reach `1e-4` are not expanded. Expansion is deterministic in waves of 64 positions, independent of the number of workers. The first book took 4 hours and holds 12,073 positions; a second version adds two hours with a uniform prior over the first two plies, for 17,626 positions (A:R28).

---

## 6. Measurement methodology

**Hardware and units.** All results come from one machine (AMD Ryzen 7 8845HS, 8 cores, 15.3 GB RAM, RTX 4060 Laptop GPU); matches and self-play run on the CPU, training on the GPU. The unit of a match is the *pair*: the same opening played twice with colours swapped, scoring 0 to 2 in half-points, which gives a pentanomial. With `N` pairs, `s` the mean per-game score and `var` the variance over pairs of the pair's mean per-game score, `elo(s) = -400 log10(1/s - 1)` and the 95 % interval is `s +/- 1.96 sqrt(var/N)` mapped through `elo`. Draws are rare (3.5 % of games in the median match, up to about 10.5 % in the matches reported here), so the middle cell of the pentanomial (one win each) is what costs samples. The noise floor of the engine against itself at 100 ms is about +/-15 Elo at 400 pairs and +/-13 at 600. A match of `N < 600` pairs on the suite plays the first `N` openings of the file, so matches of equal `N` share their openings.

**Why the openings matter.** Of 30,000 random openings of 6 to 10 plies, scored at 20,000 nodes, 77.6 % had `|value| > 0.40` and only 1,488 had `|value| <= 0.10`; the suite is the first 600 of the latter. One pairing (previous champion A against early network 3, 1,000 nodes, 600 pairs, no tablebases) on three opening sets:

| Openings | Elo [95 % CI] | CI width | Middle cell | Elo / CI width |
| --- | --- | ---: | ---: | ---: |
| random, 8 plies | +62.6 [+49.3, +76.2] | 26.9 | 436 | 2.33 |
| balanced suite | +150.3 [+130.5, +171.1] | 40.6 | 245 | 3.70 |
| moderate, `0.15 <= \|v\| <= 0.40` | +128.6 [+110.2, +147.7] | 37.5 | 277 | 3.43 |

(A:R21.) The ratio Elo / CI width, the signal-to-noise ratio (a z-statistic over 3.92), is related to Van den Bergh's normalised Elo, which divides out the draw rate (about the logistic Elo over sqrt(1 - draw ratio); Fishtest wiki, "Fishtest mathematics"), and is approximately the pentanomial normalised Elo times the square root of the number of pairs (`TODO(data)`: the normalised Elo of these rows from their pentanomials). It is 1.59 times higher on the balanced suite than on random openings in this pairing, worth about 2.5 times as many random-opening pairs. Its standard error is about 0.26 per match, so the moderate band (3.43) is not distinguishable from the suite (3.70), and 1.59 is one pairing's estimate. **Elo on the suite and on random openings are different scales and are never compared or chained** (the same pairing gave +62.6 and +150.3). The suite was selected by previous champion A, a circularity risk; a second suite, selected by the generation-10 net, shares 202 of its 600 openings with it, is not independent evidence, and agrees with it within its interval on two comparisons (Appendix I).

**Control and stopping.** Every figure carries two labels. The *control* is fixed nodes (cheap, deterministic, immune to machine load; a test of search quality at equal simulations) or a clock (`movetime`; a test of strength with the cost per node charged). The *stopping* rule is fixed N (pair count set before the match), sequential (a sequential probability ratio test stopped at a boundary) or extended after a look at the data; only the last two bias the estimate (upward, with an interval of unknown coverage). Only fixed-N figures are reported as results; sequential or extended figures are marked "(sequential)" or "(extended)". Two examples of how such figures mislead are in Appendix F, the largest (the training gates) in Section 7.1.

**Quality, speed and strength.** Search quality is measured at fixed nodes, speed with a benchmark, strength under a clock; a speedup is cashed as Elo under a clock or as wall-clock at fixed nodes, never both. Clock matches and benchmarks run only when CPU load reads below 15 %. Clock matches run eight pairs in parallel (arena `--threads 8`), one single-threaded search per side, so "time per move" is per-core time under shared cache and memory bandwidth, and two networks whose cost per node differs need not suffer equally.

**Reporting conventions.** (i) Each figure carries opening set, control, stopping rule, pair count and tablebase use. (ii) A saturated match (almost no losses) has no finite Elo estimate, so we report the game score with a Wilson (1927) 95 % interval on games, which ignores the pair structure and is an approximation. (iii) Intervals are not corrected for multiplicity, except within five confirmatory questions, each its own Holm family at 0.05 (Appendix H lists every comparison): Q1, the input encoding; Q2, the training curve; Q3, the search components on the champion; Q4, the second opening suite; Q5, the external match of Section 7.6.1. Q1 to Q4 were chosen in revision 3, after the data of earlier revisions were in; only Q5 precedes its data. Q1, Q2 and Q4 reject every comparison at the family level (the weakest, the widened control's own gain of +23.8, at adjusted p = 0.0125); in Q3 only the threads re-run does. Everything else is descriptive: intervals, no significance language and, for a null result, the effect it excludes. (iv) Exceptions to fixed N are flagged where they occur: the training gate and a few older screens (sequential), the margin-loss extension (extended after the first 600 pairs), the book check (stopped at 37 of 200 pairs with no stopping rule, Appendix F) and the 9Qumalaqv2 match (Q5; registered at 200 pairs, stopped at 25 after the champion had won every pair played; Section 7.6.1, labelled "stopped early").

---

## 7. Results

### 7.1 Training curve under one protocol

Table 1 and Fig. 2 give the main training result: every network of interest against the campaign's seed network, in a single protocol (1,000 nodes, the first 300 openings of the balanced suite, 300 pairs, no tablebases, fixed N, one current binary, 0 forfeits; A:R26). The seed network is a 407-wide network trained cold on four generations of data played by an earlier 237-wide champion; the final campaign warm-starts from it and runs 20 generations of the recipe of Section 5.3. Previous champions A, B and C are the three 237-wide networks that held the title before the 407-wide input was adopted (A:R26, Table A1).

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

*Table 1. Fixed-protocol training curve. Generation 0 is the seed network (0 by definition). The hours exclude the seed network's own training (about 1.3 GPU hours, A:R4) and the four generations of data it was trained on (about 4 minutes of self-play each). Every row plays the same first 300 openings of the suite, so the rows are correlated; odd generations were not measured.*

![Fig. 2. Fixed-protocol training curve: Elo of each even generation against the seed network at 1,000 nodes (balanced suite, 300 pairs each, 95 % intervals), with the three previous champions as horizontal reference lines (dashed, with their intervals shaded). The top axis counts cumulative self-play games.](figures/fig2-training-curve.svg)

The curve rises by about +80 Elo from generation 2 to generation 20. Inverse-variance weighted least-squares slopes (rows treated as independent; their correlation through shared openings makes the slope intervals conservative) are +5.6 Elo per generation [+3.0, +8.2] over generations 2 to 14 and +0.5 [-6.2, +7.2] over generations 14 to 20 (+4.7 [+3.1, +6.2] over all ten points). The late slope is consistent with a plateau, but its interval contains the early rate, so the data cannot tell a plateau from a continued gain of about 5 Elo per generation. Adjacent differences at generations 14 to 20 are within about +/-40 and are noise. The curve agrees loosely with the decision matches, which use another control (100 ms with tablebases): generation 10 to 20 is +47.8 on the curve against +52.8 [+35.9, +70.0] in the fixed-N match that crowned generation 20, and generation 10 over the seed network is +105.6 against +92.5 in an earlier joint-rating panel (Section 7.2).

**Caveats.** (a) One anchor: ratings relative to a single opponent compress or stretch away from it. (b) Every row plays the same first 300 openings, so the rows are positively correlated (the difference of two rows has less than `sqrt(2)` times the per-point interval) and the level of the curve refers to those openings. (c) The 237-wide previous champions are compared at fixed nodes, so differences in time per node are not charged. (d) One campaign, one seed.

**What it replaces.** During the campaign each generation was gated at 1,000 nodes. The sum of those gate estimates is +285.6 for generations 1 to 10 against +105.6 measured on the curve (a factor of 2.7), and +54.1 for generations 11 to 20 against +47.8 (A:R27): chained sequential estimates should not be used as a training curve. Two mechanisms can inflate the sum, stopping bias (Whitehead 1986, `TODO(ref)`) and intransitivity (a generation does best against its immediate predecessor, which is all a gate measures). The gates that stopped earliest carry the largest estimates, but later generations also gain less, so stop size and generation are confounded and we did not isolate the mechanism (Appendix L). Earlier campaigns show a similar excess against measurements under a different control (Appendix F); we do not rest the argument on them. Validation loss, on moving windows, is not a strength curve either. In all 20 generations the best epoch was the last of six; a screen with 12 epochs at generation 20 excludes a gain above about 17 Elo at that generation and says nothing about a 12-epoch campaign (Appendix L).

### 7.2 Single-scale lineage

A joint maximum-likelihood rating of nine networks on one protocol (balanced suite, fixed nodes, no tablebases, fixed N; previous champion A pinned at zero per budget) gives the lineage on one scale (Bradley and Terry 1952; A:R22, A:R35). Pairs per pairing: 600, 300 and 150 at the first three budgets and 50 at the fourth; the smaller matches play the first openings of the file. The intervals come from a binomial likelihood on games, about 17 % wider than the pentanomial interval in the one match we checked; they are relative to the pinned anchor, so the difference of two non-anchor networks needs their covariance, which we did not compute (Appendix F).

| Network | 1,000 nodes | 8,000 nodes | 64,000 nodes | 512,000 nodes |
| --- | ---: | ---: | ---: | ---: |
| **Champion, generation 20 (407)** | +328.5 [+316.2, +340.9] | +359.4 [+341.5, +377.3] | +399.4 [+365.5, +433.2] | - |
| Generation-10 net (407) | +296.8 [+284.8, +308.8] | +325.4 [+308.1, +342.7] | +363.1 [+330.2, +395.9] | +349.2 [+285.7, +412.8] |
| Seed network (407) | +202.6 [+191.3, +213.8] | +207.7 [+191.8, +223.7] | - | - |
| Previous champion C (237) | +107.6 [+96.8, +118.4] | +123.2 [+107.8, +138.6] | +131.0 [+101.9, +160.2] | +111.7 [+58.7, +164.8] |
| Previous champion B (237) | +58.4 [+47.6, +69.1] | +70.9 [+55.7, +86.2] | +93.3 [+64.2, +122.4] | +72.3 [+19.6, +125.0] |
| Previous champion A (237) | 0 | 0 | 0 | 0 |
| Early network 3 (237) | -134.8 [-146.0, -123.6] | -120.2 [-136.0, -104.4] | - | - |
| Early network 2 (237) | -210.8 [-222.7, -199.0] | -187.1 [-203.6, -170.6] | - | - |
| Early network 1 (237) | -272.5 [-285.0, -259.9] | -250.4 [-267.8, -232.9] | - | - |

*Table 2. Joint rating by search budget. The first three columns are the refit that includes the champion's pairings; the 512,000-node column is the earlier fit without the champion (not re-run at that budget).*

The order is the same at every budget, and the generation-10 net's lead over previous champion C (+189, +202, +232, +238) does not shrink as the budget grows (point estimates only). The champion's lead over C is +221, +236 and +268 at the first three budgets; its direct pairings against the generation-10 net give +29.6 [+11.3, +48.1] (1,000 nodes, 600 pairs), +40.7 [+16.9, +64.9] (8,000, 300 pairs) and +51.3 [+16.9, +86.8] (64,000, 150 pairs), against +52.8 [+35.9, +70.0] in the 100 ms decision match. **The fit mixes two builds**: the champion's pairings ran on a build with the in-tree repetition rule and result-valued terminals, the earlier panel's on one without. One earlier pairing re-run on the new build differed by -3.9 (95 % interval -34.4 to +26.6; Appendix A), but it is one pairing of 28 and not a test of the champion's offset, so the mix remains a limitation. The crowning history is in Appendix E; it is not a cumulative scale.

### 7.3 The move-outcome input

Two networks were trained cold on windows of the same size (four generations of 18,000 self-play games, about 1.9 million rows each), one with the 407-value input and one with the 237-value input of Section 5.1 (no move outcomes), and played each other on the balanced suite, 600 pairs, no tablebases, fixed N (A:R4). Both were trained for 24 epochs at learning rate 1e-3, not with the recipe of Section 5.3 (warm start, six epochs, 3e-4); trainer commits and arguments are in Appendix A. The 407 arm is the seed network of Table 1.

| Control | Elo of 407 over 237 [95 % CI] |
| --- | --- |
| 1,000 nodes | +167.3 [+145.9, +190.0] |
| 100 ms per move | +182.8 [+162.0, +205.0] |

The gain at 100 ms (first seed only) does not shrink detectably against the gain at fixed nodes (the difference of +15 has a 95 % interval of about +/-31 and was not tested), so the cost of building the move features is not visibly a handicap. Encode plus forward at batch 1 to 5 costs 2,489 to 2,639 ns for the 407 network against 2,433 to 2,566 ns for the 237 network, about 2 to 3 % more (criterion medians, one run; A:R39, Appendix F).

**Second seed and an equal-parameter control** (A:R35). For each arm a second network was trained on the same window with the same recipe and seed 1, and a 237-wide network with its first hidden layer widened to 344 units (173,019 parameters against the 407 network's 173,067) was trained with seed 0. All matches are at 1,000 nodes, 600 pairs, balanced suite, no tablebases, fixed N, with 0 forfeits.

| Pairing (first over second) | Elo [95 % CI] | Pentanomial |
| --- | --- | --- |
| 407 seed 0 over 237 seed 0 (the first seed, above) | +167.3 [+145.9, +190.0] | [45, 16, 198, 39, 302] |
| 407 seed 0 over 237 seed 1 | +153.1 [+133.3, +173.9] | [36, 12, 245, 33, 274] |
| 407 seed 1 over 237 seed 0 | +167.7 [+147.4, +189.0] | [33, 11, 230, 37, 289] |
| 407 seed 1 over 237 seed 1 | +164.8 [+144.1, +186.6] | [38, 15, 220, 33, 294] |
| 407 seed 1 over 407 seed 0 | -7.5 [-26.4, +11.3] | [134, 38, 271, 34, 123] |
| 237 seed 1 over 237 seed 0 | -0.6 [-19.1, +18.0] | [127, 30, 284, 36, 123] |
| 407 over the 344-wide 237 control | +138.0 [+117.7, +159.2] | [55, 5, 238, 36, 266] |
| 344-wide 237 control over 237 | +23.8 [+5.1, +42.6] | [108, 29, 285, 29, 149] |

*Table 2b. Second seeds and the equal-parameter control.*

The four cross-arm estimates, reported next to each other and not pooled, span +153.1 to +167.7 (14.6 Elo, against a standard error of about 10 per match and an effect of about +165), and the seed-to-seed head-to-heads contain zero for both arms, so training variance between seeds is small next to the effect. Widening the 237-wide network to the 407 network's parameter count gains +23.8 [+5.1, +42.6], about one seventh of the input effect, and the 407 network is +138.0 above that control: the extra parameters do not explain the gain. No clock match was made for either control, so the clock figure (+182.8 at 100 ms) rests on the first seed alone.

**Limits of the evidence.** (i) Two training runs per arm, the second only at 1,000 nodes; the seed spread bounds training variance only crudely, and the training curve and every training-side ablation are one run. (ii) The arms' data came from *different* self-play networks: the 407 arm trained on data played by previous champion B (generation 75 of its campaign), the 237 control on generations 91 to 94 of the same campaign. Later generations are somewhat stronger (generation 95 over 75: +18.3 [-0.2, +36.8], 1,000 nodes, suite, 600 pairs), so the control had the better data and the confound works *against* the 407 arm, by an amount small next to the effect; we cannot exclude other effects of the different players on the data's distribution. (iii) The equal-parameter control separates parameters from information at the 407 network's size but does not test whether a much larger 237-wide network would close the gap; the only other capacity evidence is a 512x512 perceptron (about three times the parameters), which gained +37.8 [+25.1, +50.5] at 1,000 nodes (random 8-ply openings, a different scale, so only qualitative; Section 7.5), well below the input's gain. Whether the effect carries beyond the Kazakh rules was not measured. (iv) What was compared is the 407 encoding against the 237 encoding, not the move block against its absence: the base block alone (200 values) was not run, so the move block's own share is inferred (Section 9). Both arms are cold 24-epoch runs, not the warm-started recipe of Section 5.3, so the effect is measured in a cold-start, four-generation regime; that it survives a campaign is not shown.

### 7.4 Component ablations

Components that can be toggled at play time (the **core block**) were re-run on the champion playing itself on the balanced suite: the terminal convention at 1,000 nodes (600 pairs, no tablebases; the old margin convention comes back through an old binary, Appendix A), and threads and tablebases at 100 ms (200 pairs each, machine alone, tablebases on both sides unless stated). These three re-runs are the confirmatory question Q3 (Section 6, Appendix H). Training-side components (the **historical block**) need a retrained network and keep their original protocols; they are descriptive, like the core rows that were not re-run.

| Component | Historical figure, Elo [95 % CI] | Historical protocol | Re-run on champion |
| --- | --- | --- | --- |
| **Core block: search side** | | | |
| Result-valued terminals vs margin/162 | +22.0 [+7.8, +36.3]; +13.9 [-0.1, +27.9] | generation-10 net vs itself, suite; 100 ms, 600 pairs, TB; 1,000 nodes, 600 pairs, no TB | 0.0 [-14.2, +14.2] at 1,000 nodes (600 pairs, no TB); 100 ms not re-run |
| `c_base = 2000` vs constant coefficient | +68.0 [+32.7, +104.8]; +59.6 [+18.4, +102.6] | generation-10 net vs itself, suite, no TB; 180,000 nodes (150 pairs); 750,000 nodes (100 pairs) | Not re-run (established; see text) |
| Tree reuse between moves (a compute effect at fixed nodes, not a strength component) | +15.9 [+6.1, +25.8] at fixed nodes; +8.3 [-5.0, +21.6] at 100 ms, +5.2 [-22.3, +32.7] at 1.6 s | previous champion A, random 8-ply, TB; 8,600 nodes, 600 pairs; 100 ms, 400 pairs; 1.6 s, 100 pairs | Not re-run (adopted; see text) |
| 8 threads vs 1, one game | +120.1 [+89.4, +152.6]; +65.0 [+23.8, +108.1] | generation-10 net, suite, TB; 100 ms (200 pairs); 1 s (100 pairs, 81 reconstructed from a run log after an interruption) | +140.0 [+109.2, +173.0] at 100 ms (200 pairs, TB) |
| MCTS-Solver on/off | +4.6 [-0.9, +10.2] (null; see text) | new vs old engine binary, 2,000 nodes, 150 pairs, random 4-ply, TB | Not re-run (established; see text) |
| Tablebases on/off | +22.6 [-1.3, +46.7]; -1.7 [-25.6, +22.1] | generation-10 net, suite; 100 ms (200 pairs); 1 s (100 pairs) | -7.8 [-32.9, +17.1] at 100 ms (200 pairs; 3 timeout forfeits by the tablebase side) |
| **Historical block: training side** | | | |
| Mixed value target (`0.75` search value) | +26.1 [+12.1, +40.2] | early network 2 against the previous recipe's champion; 100 ms, 600 pairs, random 8-ply, TB | needs a retrained network |
| 30 generations of the warm-start recipe over the plateaued cold-start champion | +76.5 [+63.4, +89.8] | previous champion A against early network 3 (warm start and a window of 4 against cold start and a window of 2, plus 30 further generations); 100 ms, 600 pairs, random 8-ply, TB | needs a retrained network |
| Margin loss (scale 12, Huber, weight 0.2) | +17.7 [-0.2, +35.6] (planned 600 pairs); +18.3 [+5.7, +30.9] (1,200 pairs, extended) | one generation; 1,000 nodes, suite, no TB; fixed N, then extended after seeing the first 600 | needs a retrained network |
| Weight averaging (EMA) | +14.5 [+3.6, +25.4] | EMA vs raw weights of one run; 1,000 nodes, 600 pairs, random 8-ply, no TB | needs a retrained network |
| 128 vs 64 self-play simulations | +14.8 [+2.8, +26.8] | 1,000 nodes, 600 pairs, random 8-ply, no TB | needs a retrained network |
| Illegal-pit policy mask | -0.6 [-16.7, +15.5] | one generation; 1,000 nodes, 600 pairs, suite, no TB | needs a retrained network |

*Table 3. Component ablations. All matches are fixed N except the extension of the margin-loss row (the planned 600 pairs are the primary figure). The value-target and warm-start rows are clock matches, the other historical rows fixed-node matches, which say what the change is worth at equal simulations and not under a clock. Figures from different protocols are never added.*

**Core rows re-run.** The terminal re-run (pentanomial [71, 29, 399, 31, 70], 557-86-557 in games; A:R34) excludes a gain of the result convention above about 14 Elo at 1,000 nodes, the budget where the historical effect was smallest (+13.9); it does not contradict the +22.0 at 100 ms, which was not re-run, and is not read as "terminals do not matter". The threads re-run (pentanomial [9, 7, 81, 28, 75], 259-35-106, 0 forfeits; arena `--threads 1`) overlaps the generation-10 net's interval; eight threads are eight times the compute rather than a component (as an illustration only, three doublings of the earlier network's curve, +42.5 each near 100 ms, predict about +127 against the +120.1 measured and +140.0 on the champion). The tablebase re-run (pentanomial [25, 15, 126, 12, 22], 179-33-188) excludes a gain of the tables above about +17 Elo at 100 ms; we do not read it as "no effect". **It includes three losses on time by the tablebase side** (the only forfeits among these re-runs), so the probe's latency under a 100 ms clock is part of what the interval measures; we did not investigate its cause (A:R35). It is consistent with the tables' 0.14 % reach in self-play.

**Core rows not re-run.** The exploration schedule, tree reuse and the solver are established techniques, measured here under the stated protocols on the generation-10 net or on previous champion A. The schedule recovers about +60 to +68 at long budgets and nothing measurable at 1,000 and 8,000 nodes (Appendix F); a re-run would cost about a day for a figure that would not change the argument. The arena's node budget counts only the new simulations of each move, so with tree reuse the carried visits are free search at fixed nodes: the +15.9 is a compute effect by construction, the clock rows that charge for it are null, and we report tree reuse as adopted with no clock effect detected, not as a strength component. For the solver the independent evidence is the missed-win count, not the null Elo (Appendix F).

**Historical block.** The warm-start row is not an ablation: it compares a network with 30 further generations of self-play against the plateaued network it was warm-started from, so it confounds the recipe with the extra data; the cold-start campaign had gained nothing measurable in its last 20 generations (A:R33). For the mixed value target, a control with weight 0 on the same regenerated window measured -7.05 [-28.2, +14.0] (sequential), so the gain is not only fresh data. None of these rows belongs to a confirmatory question, and the intervals are not corrected for multiplicity.

### 7.5 Strength versus time

A larger network costs more per node, so whether it pays depends on the budget. We compare a residual network (a 256-wide stem with three residual blocks on the 407-wide input; 502,027 parameters, about 2.4 times the cost per node) with the champion's small perceptron, both with tablebases at the clock rows, on the balanced suite (A:R16). Positive values favour the residual network.

**The two networks differ in more than architecture.** The residual network was trained from scratch on the champion campaign's generations 15 to 20 (12,787,758 rows) for 24 epochs at learning rate 1e-3 (3.5 GPU hours); the champion is generation 20 of a lineage warm-started at six epochs per generation. The comparison therefore confounds architecture with training data and recipe (the residual network is in effect distilled from the champion's own late data), and we read it as being about these two networks, not about network size in general. A 256x256 perceptron trained identically would separate the two; it was not run (Section 9).

| Control | Pairs | Elo of residual over small network [95 % CI] | Pentanomial | Forfeits |
| --- | ---: | --- | --- | ---: |
| 1,000 nodes (no TB) | 600 | +98.4 [+79.7, +117.7] | [58, 20, 265, 47, 210] | 0 |
| 100 ms | 600 | -19.4 [-36.9, -2.0] | [126, 39, 300, 46, 89] | 0 |
| 300 ms | 100 | +19.1 [-28.8, +67.8] | [21, 7, 36, 12, 24] | 0 |
| 1 s | 300 | +8.7 [-14.6, +32.0] | [43, 24, 158, 25, 50] | 0 |
| 3 s | 100 | +45.4 [+2.7, +89.5] | [10, 12, 46, 6, 26] | 0 |
| 10 s | 50 | +88.7 [+28.9, +154.2] | [3, 6, 19, 7, 15] | 0 |

*Table 4. Residual network against the champion's perceptron at fixed nodes and under a clock. All cells are fixed N. The clock rows ran eight pairs in parallel on the 8-core machine, otherwise idle (Section 6); the 300 ms and 3 s cells were played later than the others, on the same build, with their own seeds (A:R16, A:R34). The 10 s cell (50 pairs in two segments of 20 and 30, seeds 1048576 times 7400 and 7401) ran on a later build, `8bb829c`, whose time reserve is max(10 ms, 10 %) on both sides; the other clock cells ran `target/v1` without it. An earlier 10 s attempt on `target/v1` lost 34 of 40 games on time (heap-lock stalls, since fixed) and is discarded.*

![Fig. 3. Elo of the residual network over the champion's perceptron, with 95 % intervals. Left: 1,000 nodes (no tablebases, 600 pairs). Right: time per move on a logarithmic axis, with tablebases: 100 ms (600 pairs) and 1 s (300 pairs). The 300 ms and 3 s points have 100 pairs each. The open marker is the 10 s cell of Table 4 (50 pairs, a later cell on another build). The dashed line is the post hoc weighted fit of Section 7.5 over 100 ms to 3 s (+35.2 Elo per decade); the dotted line refits it with the 10 s cell (+41.1).](figures/fig3-strength-vs-budget.svg)

At fixed nodes, where the higher cost per node is not charged, the residual network wins clearly. At 100 ms it loses (-19.4; the interval just excludes zero, p about 0.03). At 300 ms and at 1 s the difference is within noise and the point estimates are positive; at 3 s it is +45.4 [+2.7, +89.5] on 100 pairs (p = 0.037) and at 10 s +88.7 [+28.9, +154.2] on 50 pairs, a later cell on another build (Table 4 note). The 237-wide family showed the same pattern (Appendix F). These cells are descriptive (Section 6); none is in a confirmatory family.

**A post hoc fit.** A weighted least-squares fit of the residual network's Elo on the base-10 logarithm of the time per move over the four clock cells of 100 ms to 3 s (weights inverse to each cell's variance) gives **+35.2 Elo per decade** (95 % interval +11.5 to +58.9; residual chi-square 1.46 on 2 degrees of freedom, p = 0.48) and a zero crossing at **345 ms** (delta-method interval 148 to 802 ms; Fieller 125 ms to 1.25 s). The fit is post hoc: the model was chosen after the 300 ms and 3 s values had been seen. The cells share their openings, which it ignores, and the 100 ms cell, with the smallest standard error, drives it. For these two networks the data are consistent with the small network being the better choice below a few hundred milliseconds and the residual one above about a second; they do not establish a crossover. Adding the 10 s cell (standard error 32.0 Elo, played after the fit above) and refitting the five cells the same way gives +41.1 Elo per decade (95 % interval +20.5 to +61.7; residual chi-square 2.44 on 3 degrees of freedom, p = 0.49) and a zero crossing at 316 ms (delta-method interval 156 to 638 ms; Fieller 137 to 697 ms). The 10 s cell is on another build (a time reserve, Table 4 note) and the refit is as post hoc as the first. The clock rows' concurrency (Section 6) and the cells' standard errors are discussed in Appendix F.

**Node doubling for the champion** (A:R37). Does more search keep paying? The champion with tablebases played itself with side A capped at N nodes and side B given the whole budget of 2N (balanced suite, fixed N, no sequential test, 0 forfeits in all three matches). Side B, with twice the nodes, wins:

| N (A) against 2N (B) | Pairs | Elo of 2N over N [95 % CI] | Pentanomial of A (capped) |
| --- | ---: | --- | --- |
| 1,000 against 2,000 | 600 | +119.8 [+101.6, +138.6] | [224, 44, 273, 24, 35] |
| 8,000 against 16,000 | 300 | +118.5 [+94.3, +143.7] | [101, 34, 140, 11, 14] |
| 64,000 against 128,000 | 150 | +110.1 [+78.8, +143.2] | [46, 13, 83, 3, 5] |

*Table 4b. The champion's node-doubling curve. Fixed N, 16 arena threads (fixed nodes: immune to load), run on 2026-10-13 while only the idle PlayStrategy bot shared the machine.*

A doubling of the search is worth about +110 to +120 Elo over this range, with overlapping intervals: no measurable decline from 1,000 to 128,000 nodes, and we claim no trend. The cells are descriptive (Section 6), each far from zero (z between 7 and 14). About +115 Elo per doubling is large by chess standards, reflecting the game's low draw rate and the balanced suite as much as search scaling; the earlier doubling curve of a 237-wide network used another protocol (Appendix F) and is not chained.

### 7.6 Sanity baselines and the external anchor

The generation-10 net (tablebases, no book) against our own classical engines, balanced suite, fixed N, machine alone, eight pairs in parallel (A:R23). The binary predates the in-tree repetition rule and result-valued terminals (Appendix A), and the champion was not run. Scores are game scores for the generation-10 net with Wilson 95 % intervals on games:

| Rival | 100 ms (200 pairs) | 1 s (100 pairs) | 5 s (50 pairs) |
| --- | --- | --- | --- |
| `ab-nnue` | 0.983 [0.964, 0.991] (388-10-2) | 0.978 [0.946, 0.991] (192-7-1) | 0.995 [0.954, 0.999] (99-1-0) |
| `ab-classic` | 0.974 [0.953, 0.985] (386-7-7) | 0.975 [0.943, 0.989] (192-6-2) | 0.975 [0.923, 0.992] (97-1-2) |

*Table 5. Score of the generation-10 net against classical baselines (W-D-L in games).* Plain MCTS with random rollouts and three simple greedy or random agents were beaten in essentially every game (399-1-0 or 400-0-0). The classical engines are our own and lightly tuned; this table is a sanity check, not a measure of strength relative to competitive alpha-beta programs. The 5 s runs had seven timeout forfeits in total, so they are not clean strength measurements (Appendix F).

A first, weak third-party opponent was an open-source AlphaZero for the game (Eraly-ml; checkpoint at 4,800 training steps), reached over our protocol bridge. Our classical engine scored 399 of 400 against it, and an early AlphaZero agent (`az-gen7`, with tablebases and book) scored 59-0-1 in 30 pairs at 100 ms (Wilson 95 % on games [0.911, 0.997]; the single loss was a timeout). The anchor has no discriminating power left and says nothing about stronger systems. Informal games against a mobile application and on a public platform are in Appendix J; they are anecdotes, not measurements.

#### 7.6.1 External opponents: protocol fixed before playing

Every measurement above compares our agents with each other or with our own classical engines. This subsection fixed, before any game was played, the protocol of the matches against third-party programs (registration commit `5f31706`, 2026-10-14; text in Appendix M). Status on 2026-10-14: the 9Qumalaqv2 match is played (result below); the permission of the operators of 9qum.com has not been obtained.

**Primary match: 9Qumalaqv2** (Kalzhanov, 2026; alpha-beta with NNUE, a small endgame tablebase and an AlphaZero engine) at commit `a5d3f35`, run locally in its `serve` mode: its alpha-beta and NNUE engine, not its AlphaZero code, with no book and its endgame table generated by its own documented command. Our side is the champion with tablebases and no book. Resources: one search thread and 1 GiB of hash or tree per side, one pair at a time (arena `--threads 1`), the machine otherwise idle. Time: arena `--tc movetime=1000`, with 50 ms of it reserved for our TKP adapter's overhead; a move over the limit plus the arena's 50 ms grace is a forfeit, for either side, and is reported. The registered match is 200 pairs on the first 200 openings of the balanced suite, colours swapped; it was stopped at 25 (Result). A 10-pair pilot at 1,000 ms (the last 10 openings of the suite, so it does not overlap the match) checks the adapter and is not reported as a decision. This match is the confirmatory question Q5 of Section 6, one comparison alone in its family.

**Resources.** Both engines had one core and never computed at the same time (40 one-second CPU samples: the arena process and the 9Qumalaqv2 process alternate by turn and sum to about one core; neither ponders). 9Qumalaqv2 stops before its budget by its own time manager (three standalone `go time 950` searches used 451, 497 and 781 ms), while ours fills the second; both get the same wall-clock allowance (A:R41). Over the 40 samples our side used about 60 % of the CPU time and 9Qumalaqv2 about 40 %.

**Result (A:R41, A:R42; stopped early).** The champion won 49 games and lost 1 over 25 pairs (no draws; pentanomial [0, 0, 1, 0, 24]): 24 pairs 2-0, one pair 1-1, none lost, 0 forfeits and 0 external-terminal or external-fallback markers, and all 50 games ended at the 82-stone threshold. The figures in this sentence are nominal, because the stop depended on the data (**N**, next). Against H0: Elo = 0 the game-level binomial p is 9.1e-14 two-sided and the pair sign test, 24-0, gives p = 1.2e-7. The pentanomial Elo is not finite (saturated match); by convention (ii) the game score is 0.98, Wilson 95 % lower bound 0.895, that is Elo above +372. **N (stopped early).** 200 pairs were registered and 25 were played. The champion had won every pair played, which is sufficient evidence for Q5, and the cut saves compute (about 13 hours of the machine alone); it reduces only the precision of the magnitude. The cut was decided after 9 complete pairs (18-0) and applied from pair 11, the run having reached 10 pairs before it resumed (Appendix M, `AMENDMENT.md`). The 15 pairs played after the cut (pairs 11 to 25) are 14 pairs 2-0 and one 1-1, 29-0-1 in games, and the stopping decision did not see them. They give the conservative figure: pair sign test 14-0, p = 1.2e-4 two-sided, and a Wilson 95 % lower bound for 29 of 30 games of 0.833, that is Elo above +280. Q5 rejects H0 on these data alone. **Deviation (load).** The registration says "machine otherwise idle", and Section 6 requires CPU load below 15 %. Pairs 20 to 25 (1-based), which contain the only loss, ran while background builds used 6 of 16 hardware threads. A re-run of those six openings on an idle machine (same agents, build and clock; a check, not a replacement) gave 12-0-0, 6 pairs 2-0, 0 forfeits; in it the champion won the opening of the loss as White, 88-74. **Row-empty positions.** The adapter markers say only that 9Qumalaqv2 was never asked to move in a position it deems terminal. A replay of the games shows that 48 of 50 reach a row-empty position (47 of them one ply before the end; none in games 16 and 19). Sensitivity 1 (each such game stopped there and scored by their rule) is 50-0-0, but it cannot measure the handicap of 9Qumalaqv2's terminal model: in 48 of 50 games it searched, and built its tablebase, under a terminal rule the referee does not use, and that handicap cannot be quantified from these games. Sensitivity 2 (pairs with such a game dropped) is empty by construction, every pair containing one, and is uninformative. No game needed an adapter fallback. **The loss.** Game 45 of 50 (pair 23, arena index 22; champion White; final 57-82 after 188 plies; opening `43 98 78 34 67 56 78`) is the only one. Under our rules the champion lost. At ply 180 Black's row is empty with the champion to move (kazans 55-77, rows 30 and 0); under 9Qumalaqv2's rule the game would end there, 85-77 for the champion. The champion's book values the opening (seven plies, the last one White's `78`) at -0.46 for White, which is in tension with the suite's selection of openings by an older network at |v| <= 0.10. Black won both games of that pair. The pilot (10 pairs on the last 10 openings, 20-0) is not a result. The result is against 9Qumalaqv2's alpha-beta and NNUE engine with its book off, at one clock and one core; it says nothing of its AlphaZero code or of 9qum.com. **Placing the result.** By its author's design note (Appendix M), 9Qumalaqv2 lost 14-2-32 (wins-draws-losses for 9Qumalaqv2) to 9qum.com's weakest level (90 simulations). The 49-0-1 therefore places the champion above an opponent that is not near the top of the field; it does not place it near the top.

**Rules and analysis** (full text in Appendix M). Our referee's rules decide every game. 9Qumalaqv2 has no repetition draw and no cap and ends a game as soon as any row is empty, so games that end by repetition, by the cap or after a row-empty position are counted and reported separately, and the score is re-adjudicated by its rule as a sensitivity analysis. The primary analysis is the score under our rules, as Elo with the pentanomial 95 % interval, H0: Elo = 0 two-sided at 0.05 (Q5, m = 1). Every game is replayed through `tk-core` (`tk-tools tkn check`, which also checks each written result against the replayed outcome): all 50 games are accepted, with no rejected move and no result mismatch. 9Qumalaqv2's own `perft` command (its default, depths 1 to 8) gives the leaf counts of Appendix B at every depth.

**Other opponents.** Against 9qum.com's strongest free AI level (90 simulations) the champion won 40 of 40 games (Wilson 95 % lower bound 0.912; Appendix M). The classical open engine 9Q is optional; its notes, the Pardubice programs' championship and the pending results are in Appendix M.

### 7.7 The opening book and human theory

The book (Section 5.5) is exploratory. A fixed-N measurement from in-book positions, the champion with its book against the same champion without it, both with tablebases, machine alone (A:R35), is the practical value of precomputation at that control and not book quality: +9.3 [-5.1, +23.6] at 100 ms (300 pairs) and +17.4 [+0.3, +34.5] at 1 s (100 pairs, one timeout forfeit by the side without the book). Most pairs are 1-1 (248 of 300 and 89 of 100), since once out of the book the same deterministic network plays both sides, so only the pairs in which the book changes the game carry information; the 1 s interval just excludes zero, a descriptive result. The positions are uniform over the v1.1 book's positions at plies 4 to 8, not weighted by reach, so the population defines the estimand (Appendix K). An older book cost the generation-10 net -292.9 [-339.3, -253.8] (200 pairs, 100 ms; A:R23), so a book must be rebuilt for every champion; the early check of the first book is a time-handicap check and not a strength measurement (Appendix F).

**First moves.** Table 6 gives two estimates of the value of each first move for White, in the result scale (completed Q, mover's view; an expected score is `(1 + Q)/2`, so +0.116 is about 0.56). The *root* value comes from the 1,000,000-node search of the initial position; the *child-search* value is the negated value of Black's best reply in the 1,000,000-node search of the position after the move. Root moves eliminated early by sequential halving receive few simulations, so the root value of the weaker moves is a low-visit, partly completed estimate (root visits are not stored); the child search spends its whole budget on one position. The table also shows the older book (in stones) and Shambayev's (2024) ranking.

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

*Table 6. First-move values (v1.1 book; the root values are identical in the first version, which has no child search for `19`).*

Each value comes from a single search of one network, and the older book ranks the moves quite differently, so the ranking is net-dependent (rank correlations in Appendix K). We therefore state the finding as a hypothesis: the engine rates `65` above `76`, the move humans play most. The root values put the gap at 0.32 on the result scale; the child searches put it at 0.15 (+0.102 against -0.047), about half. `76` is rated sharp: after it Black has exactly one good reply, `98` (+0.047 for Black); all others lose 0.44 to 0.95. Two attempts at an empirical test were invalid (Appendix K): one was uninformative, and the one with a rule fixed beforehand did not support the hypothesis (`65` minus `76`: -0.025, 95 % bootstrap interval -0.068 to +0.016) but is not a test of the first move's value either. We know of no cheap valid empirical test, and the finding stays a hypothesis resting on the book values (root values +0.116 and -0.206 at 1,000,000 nodes per position). Agreement is clear on one point only: `19`, the only first move that captures nothing, is the worst by a wide margin in both engine and literature.

---

## 8. Discussion

**What the evidence supports.** The largest effect among the components is the 407-value input over the 237-value input (+153 to +183, two seeds per arm, the second only at fixed nodes), in the cold-start regime of the ablation and with the move block not ablated on its own. Next come the exploration schedule at long budgets (about +60 to +68) and 30 generations of the warm-start recipe (+76.5, a campaign comparison); value and terminal conventions are of order 20 Elo, and eight threads are eight times the compute, not a component. The ablations are not a decomposition of the champion's strength: protocols differ, effects are not additive across them, and several are fixed-node matches that say nothing about the clock. Sequential acceptance tests used as a training signal are inflated, so fixed-N matches against one anchor are the training curve to trust (Section 7.1); negative results are in Appendix F.

**Why the input helps.** Where a sowing ends depends on the exact stone count modulo 18, which a small perceptron on one-hot counts learns poorly; the diagnostic of Section 5.1 is consistent with that account. Alternatives that remain: training variance (cross-arm estimates span 14.6 Elo); capacity (the equal-parameter control gained +23.8 against about +165, but a much larger 237-wide network was not tested); the ruleset (not measured).

**Small networks and the clock.** The residual network wins at fixed nodes and loses at 100 ms (nominally, p about 0.03); it is level within noise at 300 ms and 1 s and ahead at 3 s on 100 pairs and at 10 s on 50 pairs (Table 4). The post hoc fit (zero crossing at 345 ms) was chosen after the data were seen, the comparison confounds architecture with training data and recipe, and it ran eight pairs in parallel (Section 7.5). It is an instance of the trade of training against test-time compute: at short clocks, strength per microsecond matters more than strength per simulation. The evidence is consistent with a small network for clocks of a few hundred milliseconds and a larger one above roughly a second, for these two networks; it is not enough to recommend either as a rule.

**Limitations.**

1. **One external opponent, mostly self-play Elo.** One third-party engine, 9Qumalaqv2, has played the champion (25 pairs, stopped early from 200 registered, 49-0-1, one clock, one core, its book off; Section 7.6.1); the match is saturated, so it bounds the gap from below only, and the opponent is not near the top of the field (by its author's note it lost 14-2-32 to the weakest level of 9qum.com). 9qum.com and Shambayev's program have not been played, and there is no rating claim from human games; the informal games (Appendix J) are anecdotes.
2. **Few training seeds.** Two per arm in the input ablation (the second only at 1,000 nodes); everything else training-side is one run; the move block alone was not ablated.
3. **Mixed protocols and post hoc questions.** Three of the six core rows keep historical protocols; Q1 to Q4 were declared after most data were in; the rest is descriptive.
4. **Selector circularity.** One suite, selected by one network; the second suite shares 202 openings with it and was selected by one of the two nets of the generation step (Appendix I).
5. **Rules.** Eight of nine rules questions are open; repetition and the 500-half-move cap are project conventions (Section 2); perft does not exercise the order of the win-threshold and no-legal-move checks. We did not assess what each alternative answer would cost to redo.
6. **Data.** Datasets before 2026-10-09 were deleted; regeneration with fixed seeds is possible in principle, not demonstrated; not every network is versioned (Appendix A).
7. **One ruleset.** Only the Kazakh ruleset was trained and measured.
8. **Baselines.** The classical engines are ours and lightly tuned, and Table 5 is of the generation-10 net.

---

## 9. Future work

1. **External validation:** the match against 9qum.com (Section 7.6.1, before submission, if its operators agree) and 9Qumalaqv2 at longer clocks and with its book; a series against the commercial application's top level and a longer rated series on the public platform (Appendix J); a match against the 41-million-parameter AlphaZero only if its authors publish weights.
2. **Tablebase probe:** its latency under a short clock (Section 7.4).
3. **The input:** the base block (200 values) alone against the full 407 vector, same files and recipe, in a campaign and not a cold start.
4. **Network size:** a 256x256 perceptron trained as the residual network, and the 100 ms cell repeated with the arena at `--threads 1` or 2.
5. **Generality:** whether the move-outcome input helps small networks in other sowing games (Kozdatu, Kyrgyz and other mancalas) is untested.
6. **Training and book:** randomised search budget per move in self-play (Wu 2019, §3.1), more epochs per generation, reanalysis; a book with a broader opponent prior, so human openings such as `1.76` have replies.
7. **Exact knowledge:** tablebases beyond seven stones are RAM-bound and showed no measurable Elo.

---

## References

Author-year style, in alphabetical order. Remaining `TODO(ref)` placeholders, not yet verified: Whitehead 1986 (estimation after sequential stopping), machine-learning work on Awari/Oware and Kalah, and the Pardubice results.

- 9qum.com. Online AlphaZero service for Togyzqumalaq, World Togyzqumalaq Association. https://9qum.com (accessed 2026-10-13; version and terms of use not checked).
- ansarzeinulla. 9Q. Software (C++), MIT licence, commit `304de78` (HEAD on 2026-10-14). https://github.com/ansarzeinulla/9Q.
- Berg, M. XOT: random opening positions for Othello (8-move opening lists by M. Berg and B. Moreno, evaluated with Edax and Ntest), 2010. https://berg.earthlingz.de/xot/aboutxot.php?lang=en (accessed 2026-10-14).
- Bradley, R. A., Terry, M. E. Rank analysis of incomplete block designs: I. The method of paired comparisons. Biometrika 39(3-4), 324-345, 1952. doi:10.1093/biomet/39.3-4.324.
- Chess Programming Wiki. Texel's tuning method (after P. Osterlund). https://www.chessprogramming.org/Texel%27s_Tuning_Method.
- Danihelka, I., Guez, A., Schrittwieser, J., Silver, D. Policy improvement by planning with Gumbel. International Conference on Learning Representations (ICLR), 2022. OpenReview bERaNdoegnO.
- Eraly-ml. `alpha_zero_toguz_Qumalaq`, fork of M. Hu's AlphaZero code, MIT licence, commit `1c4faac` of 2026-02-18. https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq.
- Fishtest wiki. Fishtest mathematics. https://github.com/official-stockfish/fishtest/wiki/Fishtest-mathematics (accessed 2026-10-14).
- Irving, G., Donkers, J., Uiterwijk, J. Solving Kalah. ICGA Journal 23(3), 139-147, 2000. doi:10.3233/ICG-2000-23303.
- Jones, A. L. Scaling scaling laws with board games. arXiv:2104.03113, 2021.
- Kalzhanov, N. (nurkal022). 9Qumalaqv2. Software, no licence stated, no paper, commit `a5d3f35` (HEAD on 2026-10-14). https://github.com/nurkal022/9Qumalaqv2 (author name inferred from the repository).
- Karnin, Z., Koren, T., Somekh, O. Almost optimal exploration in multi-armed bandits. Proceedings of the 30th International Conference on Machine Learning (ICML), PMLR 28(3), 1238-1246, 2013.
- Leela Chess Zero (Lc0). https://lczero.org/ and https://github.com/LeelaChessZero/lc0.
- Nasu, Y. Efficiently updatable neural-network-based evaluation functions for computer shogi. Ziosoft Computer Shogi Club, 2018. https://github.com/ynasu87/nnue/blob/master/docs/nnue.pdf.
- Neumann, O., Gros, C. Scaling laws for a multi-agent reinforcement learning model. arXiv:2210.00849, 2022 (ICLR 2023); AlphaZero neural scaling and Zipf's law: a tale of board games and power laws. arXiv:2412.11979, 2024.
- Pohl, S. UHO 2024 (Unbalanced Human Openings). https://www.sp-cc.de/uho_2024.htm.
- Romein, J. W., Bal, H. E. Solving awari with parallel retrograde analysis. Computer 36(10), 26-33, 2003. doi:10.1109/MC.2003.1236468.
- Rosin, C. D. Multi-armed bandits with episode context. Annals of Mathematics and Artificial Intelligence 61(3), 203-230, 2011. doi:10.1007/s10472-011-9258-6.
- Schaeffer, J. One jump ahead: Computer perfection at checkers, 2nd ed. Springer, 2009. doi:10.1007/978-0-387-76576-1.
- Schaeffer, J., Burch, N., Björnsson, Y., Kishimoto, A., Müller, M., Lake, R., Lu, P., Sutphen, S. Checkers is solved. Science 317(5844), 1518-1522, 2007. doi:10.1126/science.1144079.
- Shambayev, Y. Togyzkumalak, a game you cannot help but love (Russian title: "Тогызкумалак - игра, которую невозможно не полюбить"), habr.com/ru/articles/800993, 2024.
- Silver, D. et al. Mastering the game of Go with deep neural networks and tree search. Nature 529(7587), 484-489, 2016. doi:10.1038/nature16961.
- Silver, D. et al. Mastering the game of Go without human knowledge. Nature 550(7676), 354-359, 2017. doi:10.1038/nature24270.
- Silver, D. et al. A general reinforcement learning algorithm that masters chess, shogi, and Go through self-play. Science 362(6419), 1140-1144, 2018. doi:10.1126/science.aar6404.
- Stockfish fishtest. https://github.com/official-stockfish/fishtest.
- Sutton, R. S., Barto, A. G. Reinforcement learning: An introduction, 2nd ed. MIT Press, 2018, §6.8.
- Tesauro, G. Temporal difference learning and TD-Gammon. Communications of the ACM 38(3), 58-68, 1995. doi:10.1145/203330.203343.
- Van den Bergh, M. Normalized Elo. http://hardy.uhasselt.be/Fishtest/normalized_elo.pdf (unreachable on 2026-10-14; accessed via the Fishtest documentation). See also vdbergh, simul, https://github.com/vdbergh/simul.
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
| Second seeds of the input ablation (407, 237) | `fb38-new407-s1`, `fb38-control237-s1` | 407, 237 |
| Equal-parameter control (first layer 344) | `fb38-control237-w344` | 237 |
| Generation 20 retrained with 12 epochs | `fb311c-gen20-e12` | 407 |
| Previous champion A | `v34-gen60` | 237 |
| Previous champion B | `v35b-gen75` | 237 |
| Previous champion C | `v35c-gen115` | 237 |
| Early networks 1, 2, 3 | `az-p7-gen6`, `v31-mix075`, `v33-gen30` | 237 |
| Residual network | `fb36-res3` | 407 |
| Classical baselines | `ab-classic`, `ab-nnue` | |
| Third-party anchor | `alpha_zero_toguz_Qumalaq` | |
| Early network that played the application (Appendix J) | `az-gen7` | 237 |

**Table A2. Numbered records.** R*n* in the text resolves as follows (log files in `experiments/log/` unless stated). The last column gives the commit of the binary that produced the figures where the record names one, and "unrecorded" where it does not.

| Ref | Subject | Record | Binary commit |
| --- | --- | --- | --- |
| R1 | Perft and rules | ADR 0007 addendum 2026-09-13; `docs/rules-kazakh.md`; `docs/rules-open-questions.md` | unrecorded |
| R2 | Tablebase reach in self-play | `2026-10-05-roadmap-3.10-tablebase-reach` | unrecorded (throwaway program, not committed) |
| R3 | Encoding diagnostic | `2026-09-27-roadmap-3.8-step0-encoding-diagnostic` | unrecorded (offline analysis of a stored dataset) |
| R4 | Input ablation (first seed) | `2026-10-06-roadmap-3.8-move-features`; `experiments/results/2026-10-05-fb-3.8-new407-vs-control237-{n1000,movetime100}.json` | unrecorded |
| R16 | Residual and size comparisons; time rows | `2026-09-28-roadmap-3.5-v35-and-size-screen`: unrecorded. `2026-10-07-roadmap-3.6-movetime1600`: `952a23f`. `2026-10-09-roadmap-3.6-res3`: `f7f3205` (`target/v1`). 300 ms and 3 s rows: `2026-10-10-paper-todo-measurements` (R34), `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime{300,3000}.json` | as stated per record; the 300 ms and 3 s rows ran `target/v1` (driver `chain.sh`), commit unrecorded there (see R34) |
| R21 | Opening suite | `2026-09-28-roadmap-1.10-opening-suite`: unrecorded. `2026-10-08-roadmap-1.13-suite-rebalance`: `743c765` for the pool re-scoring (`target/post65`), the two matches unrecorded | as stated |
| R22 | Joint panel | `2026-10-08-roadmap-1.11-panel`; the champion's pairings and the refit: `2026-10-13-panel-with-gen20` (R35) | `952a23f`; the champion's pairings `target/v1` |
| R23 | Classical engines, tablebases, older book | `2026-10-07-roadmap-1.12-book-and-portrait` | `952a23f` (checkout `7da367c`) |
| R26 | Fixed-protocol curve | `experiments/results/2026-10-10-paper-curve-*-vs-fb38-new407-n1000.json` (13 files); driver `experiments/batch/runs/paper-curves/chain.sh` | unrecorded: no log, and the driver runs `target/v1` without naming a commit (the 3.6 and book logs give `target/v1` as `f7f3205`) |
| R27 | Campaign table, gate figures | `experiments/fb311c-campaign-kazakh.csv` and the other `experiments/*-campaign-kazakh.csv` | unrecorded |
| R28 | Opening book | `2026-10-10-book-fb311c-gen20`; `experiments/paper/book/` | `f7f3205` (`target/v1`); the check's journal also records the executable's SHA-256 (`330a4d31...`) |
| R29 | Compute | `experiments/paper/compute.md` (regenerated at `1b5791a` by `python/plots/paper_stats.py`) | not applicable (a table of records) |
| R30 | Self-play statistics | `experiments/paper/selfplay-stats.md` (same tool and commit; needs the archived datasets, which are not in git) | not applicable |
| R31 | Game against the mobile application | `experiments/results/manual/2026-09-18_win-vs-togyzqumalaq-pro.md` and its `.tkn`; `docs/external-contenders.md` §8.1-8.2 | unrecorded |
| R32 | MCTS-Solver | `2026-09-24-mcts-solver-proven-wins` | old `a9e3d74`, new `9f181b6` |
| R33 | Warm-start campaign and its decision | `2026-09-27-roadmap-3.4-v34-warm-start-campaign` | campaign built from `e11ff28`; the decision matches name a branch only |
| R34 | Paper data cells, part 1: 300 ms and 3 s clock rows, terminals on the champion, second suite and its disjoint subset, one-ply `65`/`76` | `2026-10-10-paper-todo-measurements` (drivers `fixed.sh`, `chain.sh`) | `target/v1` (modification time 2026-10-09 16:04; the log calls it the build of tag `v1.0`, which is dated later; Appendix A text below); terminals `bf1117f` |
| R35 | Paper data cells, part 2: second seeds, equal-parameter control, 12 epochs, joint panel with the champion, first moves from book positions, PlayStrategy window, time fit, threads and tablebase re-runs on the champion, book from in-book positions, panel binary check | `2026-10-13-paper-queues-part2`; scripts and logs in `experiments/batch/runs/paper-todo/` (`train-par.sh`, `firstmove.sh`, `bot.sh`, `clock.sh`/`clock2.sh`, `panelcheck.sh`, `panel.log`, `clock.log`) | `target/v1`; trainer commits per net in the log (`88c7412`, `5348cc0`, `a4530fc`) |
| R36 | First live game on the public platform (2026-09-19, casual, won) | `experiments/playstrategy-games.md` (game 1); record `experiments/results/manual/playstrategy-gwb76iHJ.tkn`; ADR 0020 addendum 2026-09-19 | unrecorded (engine of 2026-09-19: `az-p7-gen6` with the `az-gen7` book) |
| R37 | Paper final data: the champion's node-doubling curve, tuzdik frequency, tablebase generation time | `2026-10-13-paper-final-data`; scripts and logs in `experiments/batch/runs/paper-final/` (`doubling.sh`, `doubling.log`, `tbgen-time.sh`, `tbgen-time.log`); results `experiments/results/2026-10-13-paper-doubling-gen20-n*-vs-n*.json`; `experiments/paper/tuzdik-fb311c/selfplay-stats.{md,csv}` | doubling: `target/v1`; `tk-tbgen` from main `d7d8fcc` |
| R38 | Rated games on the public platform (multi-day window from 2026-10-13 21:29): three blitz games at 5+2, three wins (CarlosH26 as Black and as White, mbappe29 as Black) | public game exports `playstrategy.org/game/export/<id>` (ids `I1DQcqLP`, `vt079AFX`, `AtgdEdi7`, fetched 2026-10-14); records in `data/games/playstrategy/` (outside git) and `experiments/batch/runs/bot-long/bot.log` | unrecorded (champion, book and tablebases: the bot's defaults) |
| R39 | Encoder and forward-pass benchmark of the 237 and 407 inputs | `benches/RESULTS.md`, section 2026-10-14 (merged 2026-10-14, PR #99) | criterion medians, one run, machine alone except for the idle PlayStrategy bot |
| R40 | Re-run of the first-seed 1,000-node input-ablation match on the tagged build (2026-10-14) | `experiments/results/2026-10-14-paper-tagv1-rerun-fb-3.8-new407-vs-control237-n1000.json`; driver and log `experiments/batch/runs/paper-final/tagv1-rerun.sh`, `.log` | tag `v1.0` (`9b0e98c`, `target/tag-v1`); `tk-arena-cli.exe` SHA-256 `f04cc194157...` |
| R41 | Match: champion `fb311c-gen20` against 9Qumalaqv2 (`a5d3f35`), `movetime=1000`, 25 pairs, seed `1048576*7300` (2026-10-14) | `experiments/results/2026-10-14-ext-9q-champion-vs-9qumalaqv2-movetime1000.json` (`.tkn` gitignored); drivers `experiments/batch/runs/ext-9q/match.sh`, `match25.sh`; amendment `experiments/batch/runs/ext-9q/AMENDMENT.md`; log `experiments/log/2026-10-14-ext-9qumalaqv2-match.md` | `target/v1` (`tk-arena-cli.exe` SHA-256 begins `330a4d31b5d`); adapter `python/tkp-9qumalaqv2` (PR #101) |
| R42 | Pilot, 10 pairs on the last 10 openings, 1,000 ms, seed `1048576*7299` (not a result; 20-0) | `experiments/results/2026-10-14-ext-9q-pilot-n10-movetime1000.json`; `experiments/batch/runs/ext-9q/pilot-openings.txt`, `pilot.stderr` | as R41 |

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

**Code and licence.** The code will be public at submission, with a DOI archive (a Zenodo deposit by the author; `TODO(data)`: URL and DOI). GPL-3.0-only; Rust 1.98.1 (pinned), Python 3 with `uv`, PyTorch with CUDA for training. The engine described here is the repository tag `v1.0` (commit `9b0e98c`). The external match against 9Qumalaqv2 ran on the `target/v1` build (its `tk-arena-cli` SHA-256 begins `330a4d31b5d`), not on a build of tag `v1.0`. The clock rows, the residual comparison and the book ran on a build of its ancestor `f7f3205` (`target/v1`, built 2026-10-09 16:04; the later log of the 300 ms and 3 s rows calls the same executable "the build of tag `v1.0`", which is dated 2026-10-10 and so cannot be the build; the executable carries no commit). Between the two, `git diff` shows no change under `tk-core`, `tk-search`, `tk-agents`, `tk-net`, `tk-tablebase`, `tk-clock`, `tk-nnue`, `tk-eval`, `tk-book`, `tk-formats`, `bins/tk-arena-cli` or `bins/tk-selfplay`, nor in `Cargo.lock` or the toolchain file; the differences are in the book builder, the defaults of `tk-engine`, the option pinning for `tkp:` agents in the arena, the protocol client and `tk-play`. Search, evaluation and arena are therefore identical for the rows that ran on `f7f3205`. The joint panel (except the champion's pairings, which ran on `target/v1`), the classical-engine portrait and the older-book row ran on `952a23f`, before the in-tree repetition rule and result-valued terminals; the terminal re-run on the champion ran on the old binary of `bf1117f`. The result files carry no build field (of the 492 JSON files in `experiments/results/`, 489 are match results and one contains a `commit` key; none of the 47 files added in revision 2, nor the tagged-build re-run below, has one), which is why Tables A2 and A3 reconstruct the commit from the logs. Recording the build in every result file is not yet implemented. **Re-run on the tagged build (A:R40).** On 2026-10-14 a build of tag `v1.0` (commit `9b0e98c`, `target/tag-v1`; its `tk-arena-cli.exe` SHA-256 begins `f04cc194157`) re-ran the input-ablation row of 2026-10-05 (`fb38-new407` against `fb38-control237`, 1,000 nodes, 600 pairs, original seed 6301941760, 12 arena threads, same suite): +159.4 [+138.6, +181.4], pentanomial [44, 18, 203, 49, 286], against the original +167.3 [+145.9, +190.0] ([45, 16, 198, 39, 302]) on the 2026-10-05 binary. The difference (-7.9) is within the intervals. The tagged build differs from the measured `target/v1` build (its `tk-arena-cli` SHA-256 begins `330a4d31b5d`) and from the 2026-10-05 binary (which predates the later repetition rule and result-valued terminals), so this shows that the result reproduces on the tag, not byte-identity. `TODO(data)`: the same re-run for one row of Table 1, and the full SHA-256 hashes of the executables that still exist. The figures are rebuilt from the result files by `python/plots/paper_figures.py` and the statistics by `python/plots/paper_stats.py`; `docs/paper/README.md` lists the regeneration commands per table.

**Binaries and trainers behind the main-text figures.** *Joint panel (Section 7.2).* The earlier panel's pairings (28 at each of the first two budgets) used a build made before the in-tree repetition rule and result-valued terminals (binary `952a23f`); the champion's 20 pairings (8, 8 and 4 at the three budgets) used the build of the clock rows (`target/v1`, above), which has both. The fit therefore mixes two engines, and the champion's offset rests on the newer one. As a check, one earlier pairing (previous champion C against the generation-10 net, 1,000 nodes, 600 pairs, original command and seed) was re-run on the new binary: -188.2 [-210.5, -167.2] (pentanomial [313, 36, 210, 13, 28]) against -184.3 [-206.5, -163.5] (pentanomial [309, 36, 214, 11, 30]) on the older one. The difference is -3.9 (95 % interval -34.4 to +26.6), treating the two runs as independent; the binaries do not differ detectably on this pairing (A:R35). It is one pairing of 28 and not a test of the champion's offset, so the mix remains a limitation: an effect of the binary common to the champion's pairings only would sit in its rating, and one check at 1,000 nodes cannot exclude it. *Terminals (Section 7.4).* The old margin convention comes back through an old binary, commit `bf1117f`, not the build of the other rows. *Trainers and recipe of the input ablation (Section 7.3).* Every arm's recorded arguments are identical: 24 epochs, learning rate 1e-3 with cosine decay, batch 1,024, AdamW with weight decay 0.01, weight averaging 0.9995, value mix 0.75, margin weight 0.2, patience 5, 10 % validation split. The data of each arm are the same files (the 407 arms the four generations played by previous champion B, the 237 arms generations 92 to 95 of that campaign). The trainer commit is `88c7412` for both first-seed arms and for the second 237-wide seed and the widened control, and `5348cc0` for the second 407 seed, because 237-wide training was removed from the trainer after `88c7412`; the difference between the two commits removes the replay-budget option and the 237-wide input support and leaves the loss, the optimiser and the schedule unchanged. The two 237-wide runs were trained in parallel on one machine, which changes their durations and not their results. Validation losses on each run's own held-out rows (not comparable across arms): 1.2454 and 1.2440 for the 407 seeds, 1.3299 and 1.3298 for the 237 seeds, 1.3111 for the widened control. *Fishtest's default book (Section 3).* Fishtest's default book is `UHO_Lichess_4852_v1.epd`, read from the fishtest source (`server/fishtest/views.py`), checked 2026-10-10.

**Models, suite, book.** The networks of Table A1 are in `data/nets/kazakh/` (`.safetensors` and `.train.json`) on the author's machine. All networks of Table A1 and of the training curve (generations 2 to 20), the 237-wide control, the second seeds, the equal-parameter control and the 12-epoch generation are in git with their `.train.json` (about 0.7 MB each). The self-play datasets are not in git (hard links in `data/archive/datasets/`, from 2026-10-09), so a match can be re-run from a clone but a training cannot. The deleted datasets have not been regenerated: regeneration with fixed seeds (listed under Seeds) is possible in principle but not demonstrated, so the input ablation cannot be retrained from the artifact as it stands. The balanced suite is `data/openings/kazakh-balanced-600.txt`. Its SHA-256 as stored in git (LF line endings) is `b23a2dd8a0881b1c4200ec7ed8c0192416c6dbb391ba403142256de00269706b`; a checkout with CRLF line endings, such as the Windows checkout on which the matches ran, hashes to `5b3866bee8dd369846b0f204d401fe7de4df8c02793bb6a83d46c4d5fbedb2bc`, the value recorded in each result file. The book that the +285.2 check measured is the first version (12,073 positions, SHA-256 `fd48d81d...`, commit `597cfc1`); the file `data/books/kazakh-fb311c-gen20.tkb` in the tag is the later version with uniform coverage of the first two plies (17,626 positions, SHA-256 `511c5469...`). `TODO(data)`: deposit the final training window and the net files in a long-term archive with a DOI.

**External opponents.** Section 7.6.1: 9Qumalaqv2 and 9Q are cited in the references; the public service is https://9qum.com. Option names of the 9Qumalaqv2 protocol (Section 7.6.1): `ENGINE_THREADS=1` and `TT_SIZE_MB=1024` for it, `Threads 1` and `tree_mb 1024` for us, its endgame table from `egtb-gen 4 egtb.bin`, run with `nobook`; our TKP adapter passes `go time 950` for the 1,000 ms clock. Two smoke tests checked the chain before the pilot and are not results: at 100 ms without the 50 ms reserve, 3 of 4 games were lost on time by the external side (the adapter's overhead), which fixed the reserve; at 1,000 ms with it, 4 games ended normally with no forfeit. The evidence about all three, and the integration plan, is in `docs/external-contenders.md` (sections 9.2, 9.3, 9.4 and the integration notes of 2026-10-13).

**Seeds.** Self-play `20260918 + generation x 7919`; matches `1,048,576 x K` (two base seeds closer than the number of pairs traverse the same pairs), with K recorded in each log and, for the curve, `7001..7013` (curve) and `7101, 7102` (time rows); the revision 2 cells use `7200` to `7204` (terminals, second suite, one-ply first moves), `7210` and `7211` (12 epochs, second 407 seed), `7220` to `7223` (clock re-runs), `7230` to `7234` (second-seed and capacity cross-matches), `7240`, `7241` (disjoint subset), `7250` (first moves from book positions), `7260` to `7262` (the champion's doubling curve) and `5007` to `5107` (the champion's panel pairings) and `6126` (the panel check, the original seed).

**Tablebases.** `tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7`; 5.76 GiB on disk, about 7.65 GiB RAM at peak, not resumable; 343.2 s from scratch (Appendix D).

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

The first-player share (0.67 to 0.69) belongs to games started from random plies played by a stochastic policy; it is not the first-player advantage under best play, for which the engine's estimate is +0.116 (an expected score of about 0.56). Earlier datasets differ: draws are 5.1 to 5.7 % in the first campaigns, and in one late generation of the first campaign Black won 0.920 of games. We do not explain this asymmetry. Generations 16 to 20 match generation 15 within a point (white 67.2-68.2 %, draws 2.5-2.9 %, mean length 122.0-123.4 plies; A:R30). **Tuzdik frequency and time of creation** (A:R37). Only the 11 archived datasets of the final campaign (generations 10 to 20) are 407 wide and read by the tool; earlier datasets are 237 wide and skipped. A game counts for a colour if that side owns a tuzdik at some recorded position. The time of creation is the first recorded position where it exists (creation ply + 1); a tuzdik made during the four unrecorded random opening plies shows at the first recorded ply, which is ply 4 in this campaign.

| Generation | White tuzdik | Black tuzdik | Both | Neither | White ply q1/median/q3 | Black ply q1/median/q3 |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| 10 | 0.864 | 0.817 | 0.701 | 0.021 | 5/11/25 | 8/16/34 |
| 15 | 0.874 | 0.824 | 0.714 | 0.016 | 5/11/25 | 8/16/34 |
| 20 | 0.880 | 0.826 | 0.720 | 0.015 | 5/11/27 | 8/18/36 |

Over generations 10 to 20 White owns a tuzdik in 0.864 to 0.880 of games, Black in 0.817 to 0.828, both in 0.701 to 0.720 and neither in 0.015 to 0.021. The median first-visible ply is 11 for White and 16 to 18 for Black (creation at ply 10 and 15 to 17). Nearly every self-play game therefore contains at least one tuzdik, usually made in the first 30 plies. These are self-play games from random openings (above), not human games or best play.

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

Arena matches: 488 result files (before the 2026-10-14 tagged re-run and the external-match pilot), about 115 h summed (a plain sum of `elapsed_s` over the result files on 2026-10-14, not the committed compute table, which lists 428 files and 104.6 h; an over-estimate where fixed-node matches ran concurrently; it excludes perft, benchmarks, tablebase generation, NNUE training, tuning, failed runs and idle time). From generation 4 on, a generation of the final recipe costs 25 to 30 minutes and the 20-generation campaign is a single overnight job. Table 1's 8.37 h exclude the seed network (about 1.3 GPU hours of training and four generations of self-play data of about 4 minutes each). Training every network of every campaign took 49.1 GPU hours over 144 networks (record `experiments/batch/runs/paper-todo/training-hours.txt`, computed on 2026-10-10), summed from the `.train.json` files, and 52.9 hours over 148 networks with the four trained for revision 2 (the same script on 2026-10-13, durations measured while other jobs shared the machine); this figure partly overlaps the wall-clock hours above, which include each generation's training. Tablebase generation (A:R37): `tk-tbgen` built from main at `d7d8fcc` generated the kazakh tables `s = 0..7` from scratch in 343.2 s by its own clock (346 s wall) on the machine of Section 6, on 2026-10-13, with the machine at 3 to 7 % load before the start (only the idle PlayStrategy bot connected). Per layer `s = 0` to `7`: 5.9, 5.6, 6.1, 6.6, 8.2, 20.4, 60.2 and 230.2 s, so layer 7 is 67 % of the time; the output is 6,179,408,708 bytes (5.76 GiB). One run, not repeated.

## Appendix E. Crowning history of the lineage

Each network after the first was crowned by a fixed-N decision against its predecessor; the first was crowned by a sequential test against `ab-nnue`. The protocol changed during the project, so the Elo column is not cumulative. Appendix J counts the eight crownings after `az-gen7`.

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

- **How sequential figures mislead (two examples).** A change (`normalise_q`) whose sequential test stopped at +18.0 (one network, 1,000 nodes) measured -2.3 [-13.8, +9.1] in a fixed-N clock match on a later network; the two tests differ in network and control, so this is not a like-for-like reversal. An early campaign network scored +190.8 in a 32-pair match and +46.6 [-16.8, +113.3] in 60 new pairs (neither sequential: the project's notes attribute the swing most likely to how that network had been selected, ADR 0019 D7).
- **Encoder and forward-pass benchmark (Section 7.3; A:R39).** Encode plus forward at batch 1 to 5, criterion medians, one run, machine alone except for the idle PlayStrategy bot: 2,489 to 2,639 ns for the 407 network, 2,433 to 2,566 ns for the 237 network (ratio 1.018 to 1.028), 2,854 to 2,992 ns for the equal-parameter control (the 407 network is 12 to 13 % cheaper than it) and 2,574 to 2,784 ns for the champion. The encoder alone takes 290 to 306 ns for the 407 input against 86 to 99 ns for the 237 input (3.1 to 3.4 times), and the 407 network's forward pass is 5 to 7 % faster than the 237 network's (the kernel skips zero inputs; not measured as the cause). A dense evaluation takes 172,544 multiply-accumulates for the 407 network, 172,408 for the widened control and 129,024 for the 237 network; the engine gathers only the active inputs of the first layer, so the measured times, not these counts, are the cost. Validation metrics on each arm's own held-out rows (not directly comparable): policy top-1 0.666 against 0.636, value MAE 0.103 against 0.112, margin MAE 8.33 against 8.73 stones.
- **From the last 237-wide champion to the generation-10 net (Section 7.3).** The step from previous champion C to the generation-10 net measured +197.9 [+177.1, +220.0] (suite, 100 ms, tablebases). It includes ten generations of the final campaign (worth +105.6 over the seed network on the protocol of Table 1, a different control) as well as the margin loss and policy-mask changes made at the same time, and it is not a measure of the input alone.
- **The 237-wide family, strength versus time (Section 7.5; A:R16).** A residual 237-wide network gave +43.7 [+31.4, +56.0] at 1,000 nodes (random 8-ply), -10.4 [-35.3, +14.4] at 100 ms and +8.7 [-16.5, +33.9] at 1.6 s; a 512x512 perceptron gave +37.8 [+25.1, +50.5] at 1,000 nodes and -26.7 [-50.7, -2.9] at 100 ms. These cells are descriptive (Section 6).
- **Clock conditions of the strength-versus-time cells (Section 7.5).** All clock rows ran eight concurrent pairs on the eight cores, so "time per move" is per-core time under shared cache and memory bandwidth, and two networks whose cost per node differs 2.4-fold need not suffer equally; the same setting at 5 s produced seven timeout forfeits in the classical-engine runs (Section 7.6), the residual-network rows none. The standard errors of the four cells entering the fit are 8.9, 24.7, 11.9 and 22.1 Elo at 100 ms, 300 ms, 1 s and 3 s (32.0 at 10 s, in the five-cell refit).
- **Intervals of the joint rating (Section 7.2).** The binomial likelihood counts each pair as two independent games; in the one match checked (the crowning match of the champion) the variance per pair is 0.358 against 0.489 in pair-score units, which makes the binomial interval about 17 % wider. Two pairings at 1,000 nodes share a seed and therefore their openings.
- **MCTS-Solver, missed wins (Section 7.4; A:R32).** Before the solver, 679 half-moves in 134 of 200 self-play games at 1,000 nodes had an immediate win available and played something else, against none after; in a separate 150-pair match at 2,000 nodes the old engine missed 648 in 113 games and the new one none.
- **Timeout forfeits of the 5 s runs (Section 7.6).** Seven in total: six are in the tablebase on/off comparison below (four by the tablebase side, two by the other) and one is the generation-10 net's, against `ab-classic` (one of its two losses there). The probable cause is memory pressure (peak 13.4 of 15.3 GB with eight concurrent clocked pairs).
- **Gate sums.** Per-generation gate estimates of the final campaign (1,000 nodes, sequential, 100 to 600 pairs; generations 1 to 20): +40.4, +65.0, +22.4, +6.6, +55.1, +18.7, +31.8, +22.9, +20.1, +2.8, +13.7, +21.6, +10.5, -2.9, +5.0, +4.3, +1.2, -10.1, +8.5, +2.4. The campaign table sums to +285.6 (generations 1 to 10) and +54.1 (11 to 20); the one-decimal values printed here sum to +285.8 and +54.2, a rounding difference. Earlier campaigns: the third campaign's gates (1,000 nodes, random 8-ply openings) sum to +183.1 over its 30 generations (+204.3 over the 29 accepted) and the fourth campaign's to +293.6 over 30, against 100 ms, tablebase decisions of +24.4 [+11.5, +37.3] and +76.5 [+63.4, +89.8] for the same stretches. The controls differ (nodes against clock), so this is indicative only; the excess is consistent with stopping bias, but the mechanism was not isolated.
- **Book against no book (a time-handicap check).** The first book (12,073 positions) played against the same agent without it, both with tablebases, 100 ms, every game from the initial position, planned for 200 pairs and stopped after 37 with no stopping rule "once the interval was far from zero": +285.2 [+204.8, +403.8] (score 0.838). The journal holds 39 complete pairs (0.833, +279.6 [+201.7, +391.9]); the log's figure is for the first 37. Two of the 78 games ended in a timeout loss by the book side. We do not treat this as the value of a book: all pairs start from one position, so they are not independent draws from a population of openings; the book side effectively replays 1,000,000-node searches against a 100 ms search by the same network, a time-odds handicap; and the stop had no rule (A:R28).
- **`c_base` three-way sweep** on a previous champion: +41.9 [+7.0, +77.6] at 64,000 nodes; -2.6 [-18.2, +13.0] at 1,000; -9.8 [-33.5, +13.7] at 8,000 (fixed nodes, fixed N).
- **Native versus ONNX inference**, same network, equal time: +22.0 [+5.7, +38.4] at 100 ms (300 pairs), +52.5 [+27.4, +78.2] at 1 s (100 pairs); an implementation detail.
- **Early value-target result** (low power): training the value head on the game result instead of the normalised margin measured +221.1 [+124.6, +364.1] in 24 pairs; the engine's null control at that size was about +/-91.
- **Sequential figures:** `ab-nnue` over `ab-classic` +194.3 [+160.9, +231.4] at 5,000 nodes (200 pairs, sequential).
- **Tablebases, other cells:** -6.9 [-54.5, +40.4] at 5 s (50 pairs, six timeout forfeits); an earlier network +16.5 [-0.7, +33.9] at 1,000 nodes and +6.5 [-8.9, +22.0] at 100 ms (400 pairs), both sequential.
- **Node doubling** (early 237-wide network, tablebases on; 2N over N): +42.5 [+25.2, +60.0] at 8,600 nodes (about 100 ms); +53.7 [+36.3, +71.4] at 38,000; +28.7 [+10.8, +46.8] at 180,000; -13.9 [-53.8, +25.7] at 750,000 (50 pairs, 40 of 50 split). The curve predates the visit-dependent exploration coefficient, which gains about +60 at 750,000 nodes, so part of the plateau may have been the exploration schedule (an interpretation). The champion's own curve is in Section 7.5 (Table 4b); it differs in network, search, openings (the balanced suite, not random 8-ply) and budgets, so the two are not chained.
- **Negative and null results, with what each shows.** A residual 237-wide network and a 512x512 perceptron, see the 237-wide family above (size does not pay at short clocks). An int8 trunk: -7.2 [-22.6, +8.1] at 100 ms, 600 pairs, and not faster (2.85 against 2.68 microseconds per evaluation), because the trunk is gather-bound at batch 1 to 5. A campaign preset (growing window, latest-net training, six samples per new row, catastrophe gate) after ten generations: -31.6 [-49.5, -14.0] at equal generations and -4.6 [-21.9, +12.6] at equal machine time (1,000 nodes, 600 pairs, suite). Keeping only late positions: +0.6 [-16.3, +17.4] at twice the training time. `normalise_q` in the Gumbel transform: -2.3 [-13.8, +9.1] in a fixed-N clock match on one network, where a sequential test at 1,000 nodes on another had stopped at +18.0 (not like for like; first item of this appendix). Re-scoring the suite: signal-to-noise 2.85 against 2.73 (no detectable change). A `c_puct` tuning grid (0.75, 1.0, 2.5 against 1.5, all within noise; 4.0 lost -74.3 [-108.4, -41.5]; sequential).

## Appendix G. Rules notes and the Bestemshi variant

Two terminations are conventions that this project adopted, not rules we found in a federation text. (i) *Threefold repetition*: a game is drawn automatically when the same position occurs for the third time (it can only occur inside a capture-free stretch because kazans never decrease). The secondary sources we found, the Mind Sports Olympiad rules (§1.5.5) and toguzkumalak.com, describe a draw by threefold repetition *on a player's claim*, not an automatic one; we adopted the automatic form on 2026-09-27 (A:R1, question Q5). (ii) *A cap of 500 half-moves*: at the cap the stones left in each pit go to the owner of its row (a pit inside a tuzdik to the tuzdik's owner) and the kazans are compared; this half of Q5 is still open. Seven of about 164,000 recorded arena games ended at the cap, counted when the repetition rule was adopted; it is the only termination a cycle produced before the repetition rule existed.

Of the nine recorded questions about the rules, none has a federation ruling. Eight remain open (one of them, Q5, only for the 500-half-move cap) and each is implemented with a documented default; one (Q3, the score when the threshold is reached) was closed by a project decision (A:R1).

The engine core and the public platform used for the bot (PlayStrategy) differ in both respects: the platform has no 500-half-move cap and does not apply the repetition draw, so the bot sets the engine's `RepetitionDraw` option to false (ADR 0020, ADR 0023).

The Bestemshi variant (5x5, no tuzdik) is solved up to `s = 20` (21 of its 51 layers) and plays no part in the results.

## Appendix H. Confirmatory questions and Holm's procedure

Section 6 names five confirmatory questions, each with its own family: Q1, the input encoding (the 100 ms match, the four 1,000-node matches of the two seeds per arm, and the equal-parameter control against the 407 network and against the 237 network; m = 7); Q2, the training curve (generation 20 and generation 10 over the seed network, and generation 20 over generation 10 in the decision match; m = 3); Q3, the search components on the champion (the three re-runs of Table 3: terminal convention, threads, tablebases; m = 3); Q4, the second opening suite (the input effect and the generation 10 to 20 step on it and on its disjoint subset; m = 4); Q5, the external match of Section 7.6.1 (one comparison, registered before it is played). Each interval is converted to a two-sided p-value under a normal approximation on the score scale: with `s(e)` the expected score of an Elo `e`, the standard error is `(s(hi) - s(lo)) / (2 x 1.96)` and `z = (s(e) - 0.5) / SE`, computed from the intervals printed in the text. Within a family Holm's procedure at 0.05 is applied to the sorted p-values (threshold `0.05 / (m - k + 1)` for rank `k`, adjusted p the running maximum of `(m - k + 1) p`, capped at 1). The families were chosen in revision 3 after most of the data were in, except Q5. A family does not grow when a descriptive result is added elsewhere in the paper. Everything not listed here is descriptive. Two results are upgraded by the split into families, neither changing a claim: the widened control's own gain of +23.8 (adjusted p 0.275 in the single family of the earlier revision, 0.0125 here) and the generation step on the disjoint 398 openings (0.055 before, 0.0020 here).

**Q1. Input encoding (m = 7; Section 7.3).**

| Rank | Comparison | Elo [95 % CI] | z | p | Holm threshold | Adjusted p | Rejected |
| ---: | --- | --- | ---: | ---: | ---: | ---: | --- |
| 1 | 407 over 237, first seeds, 100 ms | +182.8 [+162.0, +205.0] | +19.96 | < 0.0001 | 0.0071 | < 0.0001 | yes |
| 2 | 407 seed 1 over 237 seed 0 | +167.7 [+147.4, +189.0] | +18.41 | < 0.0001 | 0.0083 | < 0.0001 | yes |
| 3 | 407 seed 1 over 237 seed 1 | +164.8 [+144.1, +186.6] | +17.62 | < 0.0001 | 0.0100 | < 0.0001 | yes |
| 4 | 407 over 237, first seeds, 1,000 nodes | +167.3 [+145.9, +190.0] | +17.32 | < 0.0001 | 0.0125 | < 0.0001 | yes |
| 5 | 407 seed 0 over 237 seed 1 | +153.1 [+133.3, +173.9] | +16.80 | < 0.0001 | 0.0167 | < 0.0001 | yes |
| 6 | 407 over the 344-wide 237 control | +138.0 [+117.7, +159.2] | +14.47 | < 0.0001 | 0.0250 | < 0.0001 | yes |
| 7 | 344-wide 237 control over 237 | +23.8 [+5.1, +42.6] | +2.50 | 0.0125 | 0.0500 | 0.0125 | yes |

**Q2. Training curve (m = 3; Sections 7.1 and 7.2).**

| Rank | Comparison | Elo [95 % CI] | z | p | Holm threshold | Adjusted p | Rejected |
| ---: | --- | --- | ---: | ---: | ---: | ---: | --- |
| 1 | Generation 20 over the seed network (Table 1) | +153.4 [+124.3, +184.8] | +11.33 | < 0.0001 | 0.0167 | < 0.0001 | yes |
| 2 | Generation 10 over the seed network (Table 1) | +105.6 [+78.9, +133.6] | +8.06 | < 0.0001 | 0.0250 | < 0.0001 | yes |
| 3 | Generation 20 over generation 10, decision match (100 ms, tablebases) | +52.8 [+35.9, +70.0] | +6.17 | < 0.0001 | 0.0500 | < 0.0001 | yes |

**Q3. Search components on the champion (m = 3; Section 7.4).**

| Rank | Comparison | Elo [95 % CI] | z | p | Holm threshold | Adjusted p | Rejected |
| ---: | --- | --- | ---: | ---: | ---: | ---: | --- |
| 1 | Threads 8 over 1, 100 ms | +140.0 [+109.2, +173.0] | +9.60 | < 0.0001 | 0.0167 | < 0.0001 | yes |
| 2 | Tablebases on over off, 100 ms | -7.8 [-32.9, +17.1] | -0.61 | 0.5400 | 0.0250 | 1.0000 | no |
| 3 | Result over margin terminals, 1,000 nodes | 0.0 [-14.2, +14.2] | +0.00 | 1.0000 | 0.0500 | 1.0000 | no |

The two comparisons that are not rejected are reported as the effects they exclude: a gain of the tablebases above about +17 Elo at 100 ms (with three time forfeits on the tablebase side) and a gain of the result convention above about +14 Elo at 1,000 nodes.

**Q4. Second opening suite (m = 4; Section 6).**

| Rank | Comparison | Elo [95 % CI] | z | p | Holm threshold | Adjusted p | Rejected |
| ---: | --- | --- | ---: | ---: | ---: | ---: | --- |
| 1 | Input, 407 over 237, second suite, 1,000 nodes | +175.0 [+154.3, +196.9] | +19.01 | < 0.0001 | 0.0125 | < 0.0001 | yes |
| 2 | Input, 398 openings of the second suite only | +176.6 [+150.7, +204.4] | +15.28 | < 0.0001 | 0.0167 | < 0.0001 | yes |
| 3 | Generation 20 over 10, second suite, 1,000 nodes | +41.0 [+23.2, +59.0] | +4.54 | < 0.0001 | 0.0250 | < 0.0001 | yes |
| 4 | Generation 20 over 10, 398 openings of the second suite only | +35.9 [+13.1, +59.1] | +3.09 | 0.0020 | 0.0500 | 0.0020 | yes |

**Q5. External match (m = 1; Section 7.6.1).** The 9Qumalaqv2 match at 1,000 ms, 200 pairs, was registered before it was played (stopped early at 25 pairs, Section 7.6.1); result: rejected (25 pairs, 49-0-1, two-sided p = 9.1e-14 on games; 24-0 pairs, p = 1.2e-7; both nominal under this data-dependent stop; the 15 pairs played after the cut alone, 14-0 pairs, p = 1.2e-4, are the figure the stop could not bias). The 1,000 ms pilot, the match against 9Q and any match against 9qum.com are descriptive.

**Descriptive results that exclude an effect.** Intervals that contain zero are stated by the effect they exclude, not as "no effect".

| Comparison | Elo [95 % CI] | Excludes (at 95 %) |
| --- | --- | --- |
| Seed spread, 407 seed 1 vs seed 0, 1,000 nodes | -7.5 [-26.4, +11.3] | a difference above about 26 either way |
| Seed spread, 237 seed 1 vs seed 0, 1,000 nodes | -0.6 [-19.1, +18.0] | a difference above about 19 either way |
| 12 epochs against 6, generation 20, 1,000 nodes | 0.0 [-16.7, +16.7] | a gain above about 17 |
| Illegal-pit policy mask | -0.6 [-16.7, +15.5] | a gain above about 16 |
| Tablebases, generation-10 net, 1 s | -1.7 [-25.6, +22.1] | a gain above about 22 |
| Book from 300 in-book positions, 100 ms | +9.3 [-5.1, +23.6] | a gain above about 24 |
| Residual network over the perceptron, 300 ms and 1 s | +19.1 [-28.8, +67.8]; +8.7 [-14.6, +32.0] | a deficit above about 29 and 15 |

## Appendix I. The opening suite's selector and a second suite

The suite was selected by previous champion A, which is a circularity risk. Re-scoring the pool with the generation-10 net (+297 to +363 above A in Table 2, at 2.5 times the nodes) gave a signal-to-noise ratio of 2.85 against 2.73 for the original suite on another pairing (one measurement each, no detectable change) and found no suite opening above `|v| = 0.9`.

A second suite (`data/openings/kazakh-balanced-600-fb311c.txt`) was selected the same way by the generation-10 net at 50,000 nodes from the same 30,000 candidate openings, so it is not independent of the first: 202 of its 600 openings are also in the original suite (A:R34). On the input ablation (1,000 nodes, 600 pairs, no tablebases) it measured +175.0 [+154.3, +196.9] against +167.3 [+145.9, +190.0] on the original suite, a difference of +7.7 (95 % interval -23.0 to +38.4, treating the two matches as independent, which the shared openings make conservative), with a signal-to-noise ratio of 4.11 against 3.79. On the 398 openings that are in the second suite only, the same pairing gave +176.6 [+150.7, +204.4] (difference +9.3, -25.4 to +44.0; ratio 3.29 at 398 pairs, 4.03 scaled to 600 pairs by the square root of the pair count). For the generation 10 to 20 step the original suite has no match at the same control (its decision match is at 100 ms with tablebases, +52.8 [+35.9, +70.0]); the second suite gave +41.0 [+23.2, +59.0] at 1,000 nodes without tablebases (600 pairs) and +35.9 [+13.1, +59.1] on the 398 disjoint openings. The differences from the decision match, -11.8 (-36.5 to +12.9) and -16.9 (-45.5 to +11.7), mix the suite with the control. The selector (generation 10) is one of the two nets of that step, which can bias the step in either direction; the second suite therefore does not provide independent evidence about it. In both comparisons the second suite agrees with the first within its interval. These four comparisons are the confirmatory question Q4 (Appendix H).

## Appendix J. Informal games

None of the games below is a measurement (Section 7.6).

**One game against a mobile application.** Zhussupova (2026) publishes no weights (Section 3), so no match against their agent is possible. Both systems have, however, been played against the built-in levels of a commercial mobile application, if it is the same one. This is an anecdote, not a measurement.

- *Their result.* Their final network beats levels 1 to 3 of "the Togyz Qumalaq mobile app", playing first, and does not beat level 4 ("remains an open challenge"); no game counts or time control are given, and nothing on colour for level 4.
- *Our result.* On 2026-09-18 an early network of ours (`az-gen7`, 237 wide, with its opening book, 10 s per move, no tablebases) won a complete game against the top level of TogyzQumalaq Pro (`com.togyzqumalaq.mobile`, publisher T. Dyussebayev), as White, 91 to 71 in 135 plies (A:R31). The engine chose every one of its moves; a person transcribed moves between the application and the engine, chose none, and entered them in a local interface that applies each move through the rules core and rejects an illegal one. The book belongs to the family that later cost a stronger network -292.9 (Section 7.7).
- *The assumption that links them.* Their paper does not name the application. We assume it is TogyzQumalaq Pro: the author surveyed the Togyz Qumalaq applications in the Android and iOS stores and found it the only one whose built-in opponent has four difficulty levels, matching their "level 4". The number of levels is our own observation; we found no public documentation of it.
- *Evidence against the assumption.* The README of their repository links three implementations: iggamecenter.com, playok.com and the Android package `kz.enu` of the Eurasian National University. None is `com.togyzqumalaq.mobile`. `kz.enu` is itself a mobile application, so it is a candidate for their "mobile app", and we cannot exclude that their application is not the one our engine played (A:R31).

Conditionally on the assumption, a network of ours eight crownings older than the champion beat the level their paper reports as unbeaten. That is all it says: one game against one level, not a rate; their side is a sentence without counts, the application may be non-deterministic and neither side controlled its version or the device. The chain of eight crownings (Appendix E) crosses two changes of protocol and a break in the lineage (the 407-wide seed network was trained on data played by previous champion B, not C), so its transitivity is assumed, not measured. The comparison ranks neither system. `TODO(data)`: a series of games of the champion against the application's top level (game count, colour, time per move, version, device, legality replay of each transcribed game).

**The public platform.** A two-hour matchmaking window of the champion's bot at 5+2 on the afternoon of 2026-10-13 sent 22 rated challenges, none was accepted and no game was played (an earlier window of about 12 minutes on 2026-10-10 also had none; A:R35). A multi-day window that began on 2026-10-13 at 21:29 then produced three rated blitz games at 5+2, all won by the bot (champion with its book and tablebases, the bot's defaults): against CarlosH26 (rating 1321) as Black, by reaching the win threshold, 84 to 35; against CarlosH26 (1319) as White, 82 to 26; and against mbappe29 (1897) as Black, by resignation. The bot's provisional rating went from 1500 to 1646, 1701 and 1914 (public game exports fetched 2026-10-14; A:R38). We make no rating claim: three games, a provisional rating, two of them against one weak opponent; the window continues, so these counts will change. An earlier game was casual: on 2026-09-19 the engine of that day (early network 1 through its ONNX export, 237-wide, with the older `az-gen7` book and a trivial clock manager of remaining/20 + increment/2) won as White at 300+2 when its opponent resigned at half-move 55. The opponent was then 18th on the platform's togyzkumalak leaderboard, with an established rating of 1938 over 660 games (deviation 52). It shows that the engine and bridge work against a strong human under a real clock; as a single unrated game against one opponent it is not a strength measurement (A:R36).

## Appendix K. The opening book: first moves and sampling

**Sampling and counts of the in-book positions (Section 7.7).** The pentanomials are [15, 6, 248, 10, 21] (299-18-283 in games) at 100 ms and [1, 1, 89, 5, 4] (102-6-92) at 1 s. The 300 positions are evenly spaced over the sorted list of the v1.1 book's positions at plies 4 to 8 (60, 77, 64, 52 and 47 positions at plies 4 to 8). The 1 s cell plays 100 of them, every third line of the file (20, 26, 21, 18 and 15 positions at plies 4 to 8), so that it covers all plies.

**Rank agreement.** Spearman rank correlations between the four columns of Table 6 over the nine moves (mid-ranks for Shambayev's ties) lie between +0.38 and +0.63; none exceeds the 5 % critical value of about 0.68, and the agreement with Shambayev rests on `19` (without it +0.09 for root value and +0.27 for child-search value). The two estimates of `76` differ by 0.16.

**Two empirical tests of the `65`/`76` hypothesis, neither valid.** Champion self-play with tablebases at 8,000 nodes per move (roughly 20 to 30 ms, so a test of the champion's self-consistency at that budget and not of play at a long control) from each first move, 200 pairs each, was uninformative: the games are nearly deterministic (the first divergence between games falls at ply 44 to 112, with median 103 after `65` and 66 after `76`) and Black won all 400 games of each set, so each set is effectively one game. A second attempt started from every position of the v1.1 book at plies 4 to 6 below each first move (202 below `65`, 232 below `76`, one pair each, same budget) and compared White's mean per-position score, with a bootstrap over positions and a rule fixed beforehand (`65` is better only if the interval of the difference excludes zero). It gave 0.929 against 0.955, a difference (`65` minus `76`) of -0.025 with a 95 % bootstrap interval of -0.068 to +0.016, so the hypothesis is not supported by it. That comparison is also not a test of the value of the first move: the book covers every Black reply by design, so uniform positions below each move are dominated by Black errors (after `76` the only reply the book rates as good is `98`), and the near-best subtree has only 3 to 6 positions at plies 4 to 6 (A:R35).

**Coverage.** In the first book 9,858 of 12,073 positions lie under `1.65` and only 32 under `1.76`, because reach follows the engine's own values; the second version covers every first move and each of the 73 first-move/reply pairs with at least 33 positions.

## Appendix L. Training notes

**Loss shares.** With an earlier squared-error margin loss in stones the margin was 55 to 57 % of the total validation loss (55 % in an internal network review, 57 % in the margin-loss comparison) and the value head 1.5 %; with the current loss the validation shares are 90.6 % policy, 3.2 % value and 6.2 % margin (generation 20).

**The gates across campaigns.** The test is first evaluated at 100 pairs, with log-likelihood-ratio bounds of about +/-2.94. Of the seven campaigns that used a gate of the kind described in Section 5.3 (150 generations), the one rejection was a generation of the third campaign. The gates differ in detail: the first three of the seven used random 8-ply openings and the later four the balanced suite, and two of the seven (the campaign that produced previous champion C and the preset campaign of Appendix F) used 200 pairs, a first look at 50 and wider bounds (`elo0 = -50`, `elo1 = -10` and `0`).

**Gate estimates and stop size (Section 7.1).** The campaign table shows the pattern stopping bias predicts: the gates that stopped earliest carry the largest estimates (generations 1, 2, 5 and 7, at 147, 100, 124 and 148 pairs: +40.4, +65.0, +55.1, +31.8), and the seven gates that ran to 500 pairs or more lie between -10.1 and +5.0. Later generations also gain less, however, so stop size and generation are confounded (rank correlation of stop size and estimate over the 20 gates: -0.98), and we did not isolate the mechanism.

**The 12-epoch screen (Section 7.1).** Generation 20 was retrained on the same window, warm start and validation split with 12 epochs instead of 6. The best epoch was again the last (12 of 12); the validation loss of the averaged network, which is exported and selected on, was 1.2252 against 1.2255, and of the raw weights 1.2255 against 1.2260. It played the generation-20 network at 1,000 nodes (suite, 600 pairs, no tablebases, fixed N) and measured 0.0 [-16.7, +16.7] (pentanomial [101, 29, 338, 33, 99]; A:R35). On the first 300 openings, those of the curve points, it measured +6.4 [-16.9, +29.7]. An effect above about 17 Elo is excluded at this generation. It is one generation: it shows that the lever is not large here, not what a 12-epoch campaign would gain.

## Appendix M. External-match protocol: rules and analysis, and related notes

Text of Section 7.6.1 as registered in commit `5f31706`, before any game was played (the match was later stopped at 25 of 200 pairs; Section 7.6.1). The last paragraph, "Cross-version context", is not part of the registration: it was added with the result (commit `a16ec44`).

**Rules.** Our referee's rules decide every game: the threefold-repetition draw and the 500-half-move cap apply to both sides. 9Qumalaqv2 has neither, and it ends a game as soon as any row is empty (each side keeps the stones it holds), while our core ends it when the side to move has no move. Games ended by repetition, by the cap, or after a row-empty position are counted and reported separately. When its engine answers `terminal` in a position where our rules continue, the adapter plays the lowest-numbered legal pit, logs `info string external-terminal` and flags the game. In a blocked-pit (atsyrau) position, where our rule ends the game, the adapter answers `bestmove none`, the game being already over for our referee.

**Analysis.** Primary: the score under our rules, as Elo with the pentanomial 95 % interval, testing H0: Elo = 0 two-sided at 0.05 (family Q5, m = 1). Sensitivity 1: the score re-adjudicated so that every game that reached a row-empty position is stopped there and scored by their rule (each side keeps its own stones), computed from the legality replay. Sensitivity 2: the result excluding the pairs that contain such a game (those pairs need not be a random subset, a selection caveat). Every game is replayed through our rules core and rejected moves are reported; its move generator is compared with Appendix B by perft where it exposes one. The report gives pair counts, forfeits and the number of games in each separately reported category.

**Cross-version context (added with the result, not registered; transitive, not measured by us).** 9Qumalaqv2's own design note (`docs/superpowers/specs/2026-07-31-beat-9qum-design.md` in its repository, commit `a5d3f35`) reports that 9Qumalaqv2 scored 14-2-32 (wins-draws-losses for 9Qumalaqv2, that is, it lost) against 9qum.com's level I (90 simulations, the weakest level) at 1,000 ms. The note is dated 2026-07-31 and predates commit `a5d3f35` (HEAD of 2026-10-14). We did not play that level, the versions differ and the figure is theirs; 9qum's strong levels are not measured (contact pending, `docs/reviews/2026-10-14-9qum-access.md`). The 49-0-1 therefore places the champion above an opponent that is not near the top of the field.

**Other opponents.** The classical open engine 9Q (ansarzeinulla, 2026; C++, MIT) is a weak reference and optional: its move generator gives 73 positions at perft depth 2, which agrees with Appendix B (deeper depths unchecked). The public AlphaZero service 9qum.com (July 2026) is the strongest rival with external evidence; its rating ladder is a claimed mapping from simulation counts, not a measured Elo, and its strong levels are 320, 640 and 1,280 simulations per move. Its operators allowed automated play. Against its strongest free level (I, 90 simulations, played as served: its own move choice with the level's randomisation, network version 409), 20 colour-swapped pairs from the initial position at 1 s per move for our engine gave 40-0-0 (game score 1.000, Wilson 95 % lower bound 0.912, Elo above +407; 0 void games, our referee and 9qum's server agreed on every result, 40 distinct games; `experiments/log/2026-10-16-ext-9qum-level-i.md`). 9Qumalaqv2 reports 14-2-32 against the same level. `TODO(data)`: the paid levels (320 to 1,280 simulations), if accessible. The Czech federation also runs a world championship of programs at the Czech Open in Pardubice, with results published for 2015-2019 and 2023 (`TODO(ref)`: the organisers' pages); we did not enter it. `TODO(data)`: the results (game count, time per move, version of each program, colour balance, forfeits, games under the differing terminal rule). Pointers are in Appendix A.

# A Small-Network AlphaZero for Toguz Korgool: Engine, Training Process and Measurement on One Laptop

*Working title. First full draft, 2026-10-10. Target venues: IEEE Transactions on Games, ICGA Journal (`docs/plans/paper.md`).*

**Conventions of this draft.** Every number comes from a file in the repository and is followed by a pointer in square brackets. `[L:x]` is `experiments/log/x.md`; `[E:x]` is `experiments/x`; `[R:x]` is `experiments/results/x`; `[ADR n]` is `docs/adr/`; `[D:x]` is `docs/x`. `TODO(data)` marks a measurement or figure that does not exist yet; `TODO(ref)` marks a citation whose bibliographic details are not verified from the repository. Elo figures are always the Elo of the first-named side over the second, with a 95 % interval from the pentanomial normal approximation (Section 6). Protocols differ between rows and are stated in each row; figures from different protocols are never added or chained.

---

## Abstract

Toguz Korgool (Kazakh: Togyzqumalaq) is a two-player mancala game with 162 stones, a capture-on-even rule and a once-per-game permanent capture pit (the *tuzdik*). Published engine work on it is thin: one commercial champion program with no public description, and one academic AlphaZero reproduction with a 41-million-parameter network. We present an open engine built on a single laptop (8 cores, one 8 GB laptop GPU). It has a rules core verified against third-party perft counts to depth 11 (14.8 billion leaves), exact retrograde tablebases for positions with at most seven stones on the board, and an AlphaZero-style agent whose network is a two-hidden-layer perceptron of 173,067 parameters. The network reads a 407-value input that includes, for each of the nine legal moves, the consequences of the move (landing pit, capture, kazan deltas, tuzdik, game end). Search is Gumbel root selection with sequential halving, PUCT inside the tree, an exact win/loss solver and tree reuse. The recipe was run for 20 generations of 18,000 self-play games at 128 simulations each (about 8.4 h recorded wall-clock for that campaign, 47.6 h for all campaigns).

Because random openings are mostly decided before the engines play (77.6 % of 30,000 sampled openings have an engine value above 0.4 in absolute terms), we measure on a suite of 600 balanced openings, which raises the signal-to-noise ratio of a match by a factor of 1.59. Each component is ablated with confidence intervals and an explicit protocol. The 407-wide input beats a 237-wide input by +182.8 Elo [+162.0, +205.0] at 100 ms per move; result-valued terminals, an exponential moving average of the weights and a visit-dependent exploration coefficient gain +22.0, +14.5 and +68.0 respectively (the last at 180,000 nodes per move); eight search threads gain +120.1 at 100 ms. The champion beats classical alpha-beta engines by roughly 600 to 700 Elo at 100 ms and at 1 s. An opening book built by the champion's own deep searches gains +285.2 Elo from the initial position and disagrees with published human theory on the best first move. Several plausible changes fail (an int8 network, a larger or residual network at short clocks, a training preset, a re-balanced suite), and we report them. All strength figures are internal: the claim of strength against third-party programs rests on one weak external anchor and is the main open item.

---

## 1. Introduction

Toguz Korgool is played on two rows of nine pits ("otau") with a store ("kazan") per player and 162 stones, nine in each pit at the start. A move empties one of the mover's pits and sows its stones counter-clockwise. The last stone decides the move: if it lands in an opponent pit that then holds an even number, that pit is captured; if it lands in an opponent pit that then holds exactly three, the pit becomes the mover's tuzdik (one per player per game, never the opponent's last pit, never symmetric to the opponent's tuzdik), and every stone later sown into it goes to its owner's kazan. The first player to hold 82 stones wins, 81-81 is a draw [D:rules-kazakh].

Two properties make the game a useful testbed. First, the branching factor is small (at most nine legal moves) but the consequences of a move are not local: a pit with 18 or more stones laps the whole ring, a single capture moves ten stones or more, and the opening already shows it (eight of the nine first moves capture exactly ten stones; the ninth captures nothing) [D:rules-kazakh]. Second, the openings are strongly unbalanced: in a sample of 30,000 random openings of six to ten plies, 23,275 (77.6 %) have a search value above 0.4 in absolute terms for the engine that scored them [ADR 0019, addendum 2026-09-28]. Match methodology that ignores this wastes most of its games.

**Contributions.**

1. A rules core verified against the only external reference available (third-party perft counts to depth 11, 1,391 eleven-ply games and their score histogram), with exact endgame tablebases for the real game up to seven stones on the board (Section 4).
2. A small-network AlphaZero recipe that runs on one laptop: 173,067 parameters, a hand-built input that exposes move consequences, Gumbel search at 128 simulations, a loss with an auxiliary margin head that does not dominate, weight averaging, and a gate used only as a catastrophe detector (Section 5).
3. A set of ablations with confidence intervals, each with its own protocol (Section 7.2), including negative results.
4. A measurement methodology for a game with unbalanced openings, with a stated rule for what may be published as an Elo figure (Section 6).
5. An opening book built by the engine's own deep searches, analysed against published human opening theory (Sections 5.6 and 7.8).

We make no claim of superiority over third-party programs: the only external head-to-head is against a weak open-source AlphaZero checkpoint (Section 7.3), and a comparison with the published 41-million-parameter AlphaZero is future work (Section 9).

---

## 2. The game and why it is hard to measure

Positions are described in `tk-core` with two rows, two kazans, tuzdik ownership and a ply counter; a full game record is a list of moves written as origin pit and landing pit (`76` is a move from the mover's pit 7 whose last stone lands in pit 6; a trailing `x` marks tuzdik creation). The rules as implemented, including every knob and the open questions about the rules, are in [D:rules-kazakh] and [D:rules-open-questions]; eight of nine open questions are still without a federation ruling and each is implemented with a documented default. A threefold repetition of the same position is a draw (ADR 0023); because kazans never decrease, repetition can only occur inside a capture-free stretch, and 7 of about 164,000 recorded arena games ended at the 500-half-move cap, the only termination a cycle produced before the rule existed [ADR 0023].

Self-play statistics show how the game is played by the engine (Section 7.6). Games last about 118 to 122 half-moves, a decisive result is the norm (draws are 2.3 to 2.9 % of champion-lineage self-play games), and the first player wins about two thirds of games that start from four uniformly random plies [E:paper/selfplay-stats.md]. That share belongs to the random openings, not to the game under best play (Section 7.8).

---

## 3. Related work

**AlphaZero and search with learned evaluation.** AlphaZero replaced hand-written evaluation and rollouts with a policy/value network trained from self-play MCTS targets (Silver et al., Science 2018; TODO(ref): full citation). Gumbel MuZero and Gumbel AlphaZero (Danihelka et al., ICLR 2022, "Policy improvement by planning with Gumbel" [ADR 0016]) sample root actions with the Gumbel-top-k trick and allocate simulations by sequential halving; they keep a policy improvement guarantee at small simulation budgets, which is the regime of a game with at most nine moves. We use it at the root, with deterministic PUCT elsewhere. KataGo (Wu 2019, arXiv:1902.10565 [D:roadmap]) contributes ideas we adopt (a gate used only against catastrophe, auxiliary heads) and ideas we have not yet tried (playout cap randomisation, Section 9). Leela Chess Zero and Stockfish with NNUE (TODO(ref): Nasu 2018 and the Stockfish NNUE documentation) frame our comparison with classical alpha-beta engines: on a CPU budget alpha-beta with a cheap evaluation is a serious competitor [D:reviews/2026-09-20-engine-review].

**Exact search and solved mancala games.** Awari was solved by parallel retrograde analysis (Romein and Bal, IEEE Computer 36(10), 2003) and Kalah by MTD(f) with endgame databases (Irving, Donkers and Uiterwijk, ICGA Journal 23(3), 2000) [README]. Our tablebases follow the layer-by-stones-in-play pattern of Awari. The MCTS-Solver of Winands, Björnsson and Saito (2008; TODO(ref): proceedings details) propagates proven wins and losses through the tree [ADR 0016].

**Neural networks in mancala games.** Neumann and Gros study AlphaZero scaling in mancala games (arXiv:2210.00849 and arXiv:2412.11979; TODO(ref): titles and venues). The project brief records their warning that larger networks can overfit to endgames in Oware [D:history/project-brief]; we did not test that claim, but our diagnostic of validation loss by game phase (Section 5.5) is a response to it. Jones (2021), *Scaling Scaling Laws with Board Games* (TODO(ref): arXiv identifier), shows that training and test-time compute trade at a stable rate, so the best network size depends on the search budget [D:reviews/2026-09-27-model-review]; Section 7.2 measures one instance of that trade.

**Toguz Korgool programs.** The only documented tournament of programs is the Pardubice world championship, won by the Kazakh program of Yernar Shambayev and colleagues (the press dates it July 2015 and a Russian encyclopaedia 2014; his own article says 2015 and 2019 [D:opening-sources]); the algorithm is not public [D:external-contenders]. A 2026 paper (Zhussupova, *Journal of Problems in Computer Science and Information Technologies* 4(2), 3-13, doi:10.26577/jpcsit4220261) trains an AlphaZero with a convolutional network of 30 residual blocks and 256 channels, 41,100,362 trainable parameters, 300 simulations and 172 hours on an RTX 4060 laptop GPU; its repository is `zhus-dika/togyz-qumalaq-agent`. It reports wins against levels 1 to 3 of an unnamed mobile application and no game counts [D:external-contenders]. Our network has about 240 times fewer parameters (41,100,362 / 173,067 = 237.5, computed). Whether the repository publishes usable weights is unverified. A separate open-source AlphaZero (`alpha_zero_toguz_Qumalaq`, a fork of Eraly-ml, itself derived from M. Hu's AlphaZero code) is our existing external anchor and is much weaker (Section 7.3). Opening theory in the human literature is thin and traces largely to one author [D:opening-sources].

---

## 4. Game representation and exact knowledge

### 4.1 Rules engine and perft verification

`Position` is a 33-byte `Copy` value; an undo is a full snapshot; the rules are a separate `Ruleset` value so the same code serves the four variants (full Kazakh and Kyrgyz 9x9, Kozdatu 7x7, Bestemshi 5x5 without tuzdik) [ADR 0002, ADR 0003]. The only external correctness reference is Shambayev's perft table. With the default configuration, all eleven depths match exactly, and so do the 1,391 games that end in exactly 11 half-moves (all by threshold) and the 4 of them with a final score of 88:10 [ADR 0007, addendum 2026-09-13]:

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

The match also confirmed empirically the reading in which the three stones that create a tuzdik pass at once to its owner (open question Q2). It does not exercise the order in which the win threshold and the "no legal move" sweep (atsyrau) are checked, so that order has no external verification [ADR 0007]. Depth 11 takes 10.1 s on 16 threads. Kozdatu and Bestemshi figures are self-generated and serve only as regression tests.

### 4.2 Tablebases by retrograde analysis

Positions are grouped in layers by the number of stones left on the board, `s`, and solved from the smallest layer up; within a layer, strongly connected components are solved first and a fixed point is iterated inside each (the algorithm needed five rounds of correction before an independent verification accepted it [ADR 0014]). The real game has tablebases for `s = 0..7`, with tuzdik state in the key and turn symmetry exploited; they occupy 5.75 GiB on disk and need about 7.65 GiB of RAM at the peak of generation [README; D:history/fase-6]. Bestemshi is solved up to `s = 20` (21 of its 51 layers) [README]. We know of no other published endgame tablebase for this game family [D:external-contenders].

The tablebases give a leaf value of +1, 0 or -1 in the search (the stone margin stored in the layers is reduced to its sign). Their effect on playing strength is small and not measurable in most settings (Section 7.2). They are reached rarely in self-play: in 300 champion self-play games, 45 of 32,349 non-terminal positions (0.14 %) had at most seven stones on the board, although 148 of the 300 games end with at most seven [L:2026-10-05-roadmap-3.10-tablebase-reach]. The reason is rules-based: with at most seven stones on the board the two kazans hold at least 155 stones, so only a nearly level game gets there before it is decided.

---

## 5. Method

### 5.1 The network and its input

The `az` network reads a 407-value vector canonicalised to the side to move; there is no colour input, and a position and its colour-swapped twin give the identical vector [D:az-encoding]. The vector has two blocks:

- **Base block, 200 values.** For each of 18 canonical pits: the count divided by 9, a one-hot of the count with counts 0 to 6 exact and 7 meaning "7 or more", and the parity; one-hots of each side's tuzdik position (9 values each); and each side's distance to victory.
- **Move block, 207 values (9 moves x 23).** For each of the mover's nine pits, if the move is legal: a one-hot of the landing pit over the 18 canonical pits, a capture flag, the mover's kazan gain, the rival's kazan gain, a tuzdik-creation flag and a game-ending flag. The block is zero for an illegal move, so legality is implicit.

The reasoning for the move block is in the 2026-09-27 and 2026-10-05 reviews [D:reviews]. Where a sowing lands (`source + count - 1` modulo 18), and so every capture and tuzdik, depends on the exact count, often well above seven, while the base block resolves counts exactly only up to six. A diagnostic on the validation split of an earlier network (`v34-gen60`, 187,584 records) found that the policy was predicted much worse when the played move's source pit held more than six stones: in the endgame, top-1 accuracy was 0.479 with such a pit against 0.777 without, and the loss rose from 1.008 to 1.441 [L:2026-09-27-roadmap-3.8-step0-encoding-diagnostic]. The confound (a large pit also sows further) was stated and not removed by that diagnostic; the ablation of Section 7.2 settles the question for play. The move block is this game's counterpart of the ladder features of Go programs: it gives the network the result of each sowing instead of making it learn a modular function of the count. The encoder is verified against a stone-by-stone oracle on random positions of all four variants [D:az-encoding].

The network is an MLP `407 -> 256 -> 256` with ReLU and three linear heads on the last hidden layer: a policy head of nine logits (one per source pit, masked to the legal pits in the loss), a value head with `tanh`, and a margin head that predicts the final stone difference in units of 12 stones and is used only in training. The file `data/nets/kazakh/fb311c-gen20.safetensors` has 173,067 parameters (tensor shapes: `trunk.0.weight` 256x407, `trunk.2.weight` 256x256, heads 9x256, 1x256, 1x256, with biases). *The planning note's figure of about 130k parameters is the 237-wide predecessor (129,547 parameters [D:reviews/2026-10-05-network-and-training-review]); the 407-wide champion has 173,067.* Inference is plain `f32` Rust that gathers only the active inputs of each layer; a forward pass costs about 2.68 microseconds (2.85 for the int8 variant) at batch 1 [D:roadmap, item 3.21]. We keep the network deliberately small. The comparison that matters is at equal time: every extra microsecond in the forward pass is one simulation less on the same clock (Section 7.2).

### 5.2 Search

**Root.** At the root, with a simulation budget `N`, the search samples `m = min(16, legal moves)` candidates by the Gumbel-top-k trick over `logit + g` and divides `N` among them by sequential halving, keeping after each phase the better half by `gumbel + logit + sigma(completedQ)`. A move never visited takes the value of the root evaluation. The score transform is `sigma(q) = (c_visit + max_n) * c_scale * q` with `c_visit = 50`, `c_scale = 1`; the improved policy used as a training target is `softmax(logit + sigma(completedQ))` over all legal moves [ADR 0016]. In the Kazakh game `m <= 9`, so `m` has no effect; `c_scale` was falsified in both directions and `c_visit` is nearly redundant with it [ADR 0016, current status; L:2026-09-20-roadmap-1.3-closing-gumbel-sweep]. Under a clock, rounds double until the next would not fit and the last round is sized to the remaining time.

**Inside the tree.** Non-root nodes select with PUCT, `Q + c(N) P sqrt(N_parent) / (1 + n_child)` with `c(N) = c_puct + ln((1 + N + c_base) / c_base)`, `c_puct = 1.5`, `c_base = 2000` in play (self-play keeps the constant coefficient, since at 128 simulations the schedule adds at most about 0.06) [L:2026-09-28-roadmap-4.7-puct-growth].

**Terminals and proofs.** A real terminal inside the tree is valued by the game result for the mover (+1, 0, -1), the same scale as the network and tablebase leaves. Before 2026-10-07 it was valued by the stone margin divided by 162, which made finishing a won game look worse than continuing it (Section 7.2) [L:2026-10-07-mcts-terminal-value-screen]. A MCTS-Solver propagates exact win, draw and loss proofs with a distance; when a root move is a proven win the shortest one is played whatever the visits say, and the stone margin never ranks wins [ADR 0016, addendum 2026-09-24]. Before the solver, 679 half-moves in 200 self-play games at 1,000 nodes had an immediate win available and played something else; after it, none [ADR 0016, addendum 2026-09-24].

**Tree, memory and threads.** The tree keeps one `Node` (72 bytes, with its own `Position`) per visited position and, lazily, one 12-byte `Edge` per legal move, so a visited node costs 84 bytes per child once all children are visited and about 180 bytes per simulation instead of 650. The memory cap is a hard byte limit (1 GiB by default, configurable); past it a newly reached leaf is evaluated and backed up but not expanded. Storage is chunked so growth never copies a block inside a batch that the clock cannot interrupt [D:architecture; benches/RESULTS.md, roadmap 4.8]. The lazy tree is 2 to 5 % slower per simulation and holds about 3.5 times as many simulations in the same memory; no Elo measurement was made [benches/RESULTS.md]. The Gumbel tree is a forest of one sub-arena per root candidate, so one game can run on several threads, root-parallel over at most nine candidates; at fixed nodes the result is bit-identical to one thread [ADR 0016, addendum 2026-10-06]. The tree built for a move is reused for the next one when the new position is a depth-1 or depth-2 descendant of the old root. The search treats a threefold repetition as a draw [ADR 0023].

### 5.3 Self-play and the training loop

One generation produces 18,000 self-play games with the current champion at 128 simulations per move (64 in the early campaigns), 16 threads in the 3.19 campaign (12 in earlier ones). The first four plies are uniformly random; moves up to ply 12 are sampled at temperature 1 from the improved policy, and the search's choice is played afterwards. Seeds follow `20260918 + generation x 7919` [E:fb311c-campaign-config.json]. A generation of the final campaign holds 2.04 to 2.15 million positions (1.8 to 1.9 million for the `v33` to `v35` generations whose files survive) [E:fb311c-campaign-kazakh.csv; E:paper/selfplay-stats.md]. Self-play records the 407-wide input, the improved policy, the game result `z`, the final margin, and the search's root value `q`; the self-play datasets are not versioned (1.6 to 2.5 GB per generation for the 237-wide records, about 3.5 GB for the 407-wide ones [README; D:plans/paper]).

Training is warm-started from the current champion on a window of the last four generations (about 8.2 to 8.5 million rows, backed by a disk memory map): six epochs, AdamW (weight decay 0.01), batch 1,024, learning rate 3e-4 with cosine decay to the final epoch, an exponential moving average of the weights (decay 0.9995), and a 10 % validation split by game [E:fb311c-campaign-config.json; python/az/train_az.py]. The exported network is the average, and the best epoch is chosen on the average's validation policy plus value loss. In all 20 generations of the 3.19 campaign the best epoch was the last [E:fb311c-campaign-kazakh.csv].

**Loss.** For a position with improved policy `pi`, legal-pit mask `L`, result `z` in {-1, 0, 1} from the mover's view, root value `q` and final margin `d` in stones:

```
L = CE(pi, softmax over legal pits of the logits)
  + (v - (0.25 z + 0.75 q))^2
  + 0.2 * Huber_{delta=1}(m_hat, d / 12)
```

The policy term is a cross-entropy over the legal pits only (illegal logits are set to minus infinity before the normalisation, and a target mass on an illegal pit contributes zero). The value target mixes the game result with the search's root value, 25 % to 75 % (`--value-mix 0.75`, `--w-result 1.0`); a proven win reports `q = 1`. The margin head is auxiliary and the search never reads it. Its loss is a Huber loss on the margin divided by 12 with weight 0.2; with the earlier mean-squared error in stones and weight 0.01 it was 55 % of the total validation loss and the value head 1.5 % [D:reviews/2026-10-05-network-and-training-review]; with the current loss the shares of the validation loss are 90.6 % policy, 3.2 % value, 6.2 % margin (generation 20) [data/nets/kazakh/fb311c-gen20.train.json]. Model selection ignores the margin term.

**The gate.** After each generation the candidate plays the incumbent at `nodes=1000` on the balanced suite, 100 to 600 pairs, under a sequential test with `elo0 = -20`, `elo1 = 0` and `accept unless H0`: a candidate is rejected only when clearly worse. The gate is therefore a catastrophe detector, not a filter; it accepted 29 of 30 generations of one campaign, all 30 of the next, and all 20 of the 3.19 campaign [L:2026-09-27-roadmap-3.3-v33-campaign; L:2026-09-27-roadmap-3.4-v34-warm-start-campaign; E:fb311c-campaign-kazakh.csv]. Self-play always uses the latest accepted network, never the best of N trained [ADR 0019 D7]. The champion of record is chosen by a separate fixed-N decision match (Section 6).

### 5.4 Classical engines for comparison

`ab-classic` is principal-variation search with a transposition table, history ordering and a linear evaluation of eight feature families (kazan difference, stones in play, a weight per tuzdik pit, parity, mobility, proximity of the rival's atsyrau, stones in transit, large pits), weights tuned by Texel's method [D:evaluation-features; L:2026-09-13-phase2-ab-classical-search]. `ab-nnue` is the same search with a quantised (16-bit integer) network on the 237-wide NNUE-style input [D:nnue-encoding; ADR 0015]; it beats `ab-classic` by +194.3 [+160.9, +231.4] at 5,000 nodes (200 pairs, SPRT at a decision boundary; optimistic by ADR 0019 D3) [L:2026-09-16-phase4-step7-ab-nnue-vs-ab-classic]. Its per-node cost is 145 times that of the classical evaluation, so it is compared at equal clock, not equal nodes [ADR 0015]. An internal review found it ran 15 to 25 times below reachable speed in the first comparison [D:reviews/2026-09-20-engine-review]; the trigger for reviving that line (an `az` margin within about 30 Elo) was checked again on 2026-10-07 and did not fire (Section 7.3).

### 5.5 Diagnostics used during training

Validation loss and policy top-1 accuracy are split by game phase (ply below 10, 10 to 29, 30 and above) because the endgame is easier to predict than the opening and an aggregate hides regressions. The champion `fb311c-gen20` has a validation policy top-1 of 0.721, value mean absolute error 0.102 and margin mean absolute error 8.33 stones; its predecessor `fb311c-gen10` has 0.695, 0.106 and 8.60 (EMA weights, last epoch, [data/nets/kazakh/*.train.json]). Validation losses of different generations are on different windows and are not comparable across generations or campaigns.

### 5.6 The opening book

The book is built, not mined. For each position the engine runs one fixed-node search (1,000,000 nodes, tablebases on) and stores every legal move with its completed Q (result scale, mover's view); the move played from the book is the strict maximum. Positions are expanded in order of *reach probability*: the root has reach 1; a child gets `reach x pi(move)`, where `pi` is a softmax over the completed Q of the position's moves at temperature 0.05 (the search's improved policy is nearly one-hot at this depth, which would give a one-line book); positions below reach 1e-4 are not expanded. Expansion proceeds in deterministic waves of 64 positions on 16 worker threads, merged in key order, so the book does not depend on the number of workers; a fsync'd journal makes the build resumable [ADR 0018, addenda 2026-10-09 and 2026-10-10]. The v1 book took 4 hours (2026-10-09 19:55 to 23:54) and holds 12,073 positions and 90,480 entries, the deepest at ply 59 [L:2026-10-10-book-fb311c-gen20]. The shipped v1.1 book extends it additively: two more hours with a uniform prior over the first two plies (`--uniform-plies 2`) and the v1 journal reused (`--reuse`, every v1 position kept, none searched twice), for 17,626 positions and 135,152 entries [L:2026-10-10-book-fb311c-gen20, section v1.1].

---

## 6. Measurement methodology

**Unit and statistics.** The unit of a match is the *pair*: the same opening played twice with colours swapped. A pair scores 0, 0.5, 1, 1.5 or 2 for A, giving a pentanomial. With `N` pairs, `s` the mean per-game score and `var` the per-pair variance, `elo(s) = -400 log10(1/s - 1)` and the 95 % interval is `s +/- 1.96 sqrt(var/N)` mapped through `elo`; with `s` equal to 0 or 1 the Elo is infinite and is reported so [ADR 0010]. Pair seeds are `1,048,576 x K` because two base seeds closer than the run's number of pairs traverse the same set of pairs [ADR 0019 D4]. The measured noise floor of `az` against itself at `movetime=100` is +/-15.45 Elo at 400 pairs and +/-12.61 at 600 [ADR 0019]. Draws are only 2 to 6 % of games, so the middle cell of the pentanomial (one win each) is what costs samples: 0.68 to 0.74 for `az` against itself [ADR 0019 D5].

**Screening versus decision.** Stage one is a cheap sequential test at `nodes=1000`; stage two is a fixed-N match without sequential stopping, 600 pairs at `movetime=100`, the only stage whose number is published. A sequential test that stops at a boundary gives an upward-biased estimate and an interval without nominal coverage; the stage-one figure is bookkeeping [ADR 0019 D3]. Three examples show why. `normalise_q` passed screening (+18.0, accepted by the test at 464 pairs) and measured -2.32 [-13.76, +9.12] at the decision stage [L:2026-09-18-phase7-blockE-three-publishable-measurements]. An early campaign network scored +190.8 Elo against its anchor in 32 pairs and +46.6 [-16.8, +113.3] when repeated in 60 new pairs; the campaign's champion went from +124.5 to +164.8 [E:az-training.md round 14]. In campaigns where the gate accepts almost everything, the chained sum of per-generation gate estimates overstates the gain several times over (Table 7.5).

**Search quality, speed and strength are three quantities.** Search quality is measured at fixed nodes, speed with a benchmark, strength under a clock. A speedup is cashed either as Elo (under `movetime=` or `clock=`) or as wall-clock (at `nodes=`), never both. Fixed-node results are immune to machine load and a long match at fixed nodes may share the machine; any clock-based match, and any benchmark, runs on a machine whose load was read as below 15 % [CLAUDE.md; ADR 0019 addenda 2026-09-20].

**Balanced openings.** Random openings of 6 to 10 plies were scored by `v34-gen60` at 20,000 nodes: 23,275 of 30,000 had `|value| > 0.40`, 1,488 had `|value| <= 0.10`. The suite is the first 600 of the latter (`data/openings/kazakh-balanced-600.txt`). Measuring the same pairing (`v34-gen60` against `v33-gen30`, `nodes=1000`, 600 pairs):

| Openings | Elo [95 % CI] | CI width | Middle cell | Elo / width |
| --- | --- | ---: | ---: | ---: |
| random, 8 plies | +62.6 [+49.3, +76.2] | 26.9 | 436 | 2.33 |
| balanced suite | +150.3 [+130.5, +171.1] | 40.6 | 245 | 3.70 |
| moderate, `0.15 <= \|v\| <= 0.40` | +128.6 [+110.2, +147.7] | 37.5 | 277 | 3.43 |

[L:2026-09-28-roadmap-1.10-opening-suite; ADR 0019 addendum 2026-09-28]. The signal-to-noise ratio (Elo divided by interval width) is 1.59 times higher on the suite, worth about 2.5 times as many random-opening pairs. The moderately unbalanced band, borrowed from chess practice, is worse than the balanced one here because the game has few draws: an unbalanced opening only hands the pair to its favoured colour. **Elo on the suite and Elo on random openings are different scales and are never compared or chained** (the same pairing gave +62.6 and +150.3). A re-scoring of the suite by a champion about 500 Elo stronger (`fb311c-gen10`) raised the ratio from 2.73 to 2.85 (+4.4 %, one measurement each), found no suite opening above `|v| = 0.9` for it, and was not adopted [L:2026-10-08-roadmap-1.13-suite-rebalance].

**What is published.** A figure enters the Elo ladder only if it comes from a fixed-N match without sequential stopping; the opening set, the control, the pair count and the use of tablebases accompany it [ADR 0019 D3]. The interval does not account for multiple comparisons across the ablations of Section 7.2, nor for the optional-stopping steps flagged in the text (a 600-pair extension decided after seeing the first 600 [L:2026-10-06-roadmap-3.14-margin-loss] and a book check stopped at 37 of 200 planned pairs [L:2026-10-10-book-fb311c-gen20]).

---

## 7. Results

Hardware for all results: AMD Ryzen 7 8845HS (8 cores, 16 threads), 15.3 GB RAM, RTX 4060 Laptop GPU (8 GB), Windows 11, Rust 1.98.1; self-play and the arena run on the CPU with the in-process Rust network, training on the GPU [E:ELO.md Reference machine; E:paper/compute.md].

### 7.1 The champion lineage

The networks that held the title, each crowned by a fixed-N decision against its predecessor. **The protocol changed during the project** (rightmost column), so the Elo column is not a cumulative scale.

| Network (width) | Crowned | Against | Elo [95 % CI] | Protocol |
| --- | --- | --- | --- | --- |
| `az-gen7` (237) | 2026-09-17 | `ab-nnue` | +97.1 [+65.2, +130.8] | SPRT, 200 pairs, `movetime=100`, random 4 plies [L:2026-09-17-phase5-step7-az-gen7-vs-ab-nnue] (optimistic, ADR 0019 D3) |
| `az-p7-gen6` (237) | 2026-09-18 | `az-gen7` | +162.3 [+144.9, +180.5] | fixed N, 600 pairs, `movetime=100`, random 8 plies [L:2026-09-18-phase7-blockE-three-publishable-measurements] |
| `v31-mix075` (237) | 2026-09-26 | `az-p7-gen6` | +26.1 [+12.1, +40.2] | fixed N, 600 pairs, `movetime=100`, random 8 plies, tablebases [L:2026-09-25-roadmap-3.1-value-mix] |
| `v33-gen30` (237) | 2026-09-27 | `v31-mix075` | +24.4 [+11.5, +37.3] | same [L:2026-09-27-roadmap-3.3-v33-campaign] |
| `v34-gen60` (237) | 2026-09-27 | `v33-gen30` | +76.5 [+63.4, +89.8] | same [L:2026-09-27-roadmap-3.4-v34-warm-start-campaign] |
| `v35b-gen75` (237) | 2026-09-28 | `v34-gen60` | +104.4 [+85.4, +124.0] | fixed N, 600 pairs, `movetime=100`, **balanced suite**, tablebases [L:2026-09-28-roadmap-3.5-v35-and-size-screen] |
| `v35c-gen115` (237) | 2026-10-06 | `v35b-gen75` | +62.3 [+44.0, +81.0] | same suite protocol [L:2026-10-06-champion-v35c-gen115] |
| `fb311c-gen10` (407) | 2026-10-06 | `v35c-gen115` | +197.9 [+177.1, +220.0] | same suite protocol [L:2026-10-06-champion-fb311c-gen10] |
| `fb311c-gen20` (407) | 2026-10-09 | `fb311c-gen10` | +52.8 [+35.9, +70.0] | same suite protocol, pentanomial [65, 28, 312, 51, 144] [L:2026-10-09-champion-fb311c-gen20] |

Notes. `fb311c-gen10` is the 10th generation of a campaign warm-started from `fb38-new407`, a 407-wide network trained cold on four generations of data played by `v35b-gen75`; `v35c-gen115` is a 237-wide continuation of the `v35b` campaign and not an ancestor of `fb311c` [L:2026-10-06-roadmap-3.8-move-features; L:2026-10-06-v35b-v35c-campaign-segments]. The elapsed times of these campaigns are in Section 7.7.

**A single-protocol view of the lineage.** The 1.11 panel rates eight networks jointly by maximum likelihood on one protocol (balanced suite, fixed nodes, no tablebases, no sequential stopping), with `v34-gen60` pinned at zero per budget. The result is a lineage on one scale (rating, 95 % interval from the fit):

| Network | 1,000 nodes | 8,000 nodes | 64,000 nodes | 512,000 nodes |
| --- | ---: | ---: | ---: | ---: |
| `fb311c-gen10` | +297.3 [+284.3, +310.3] | +328.4 [+309.6, +347.3] | +372.8 [+335.2, +410.4] | +349.2 [+285.7, +412.8] |
| `fb38-new407` | +204.8 [+192.8, +216.8] | +210.7 [+193.8, +227.7] | - | - |
| `v35c-gen115` | +109.9 [+98.5, +121.2] | +126.2 [+110.1, +142.4] | +130.7 [+99.6, +161.9] | +111.7 [+58.7, +164.8] |
| `v35b-gen75` | +58.7 [+47.6, +69.9] | +71.5 [+55.6, +87.3] | +94.9 [+64.0, +125.8] | +72.3 [+19.6, +125.0] |
| `v34-gen60` | 0 | 0 | 0 | 0 |
| `v33-gen30` | -135.1 [-146.6, -123.5] | -123.4 [-139.7, -107.1] | - | - |
| `v31-mix075` | -210.5 [-222.6, -198.3] | -191.6 [-208.6, -174.6] | - | - |
| `az-p7-gen6` | -272.8 [-285.6, -260.0] | -252.5 [-270.4, -234.6] | - | - |

Pairs per pairing: 600, 300, 150 and 50 at the four budgets [L:2026-10-08-roadmap-1.11-panel]. The order is the same at every budget; the champion's lead over `v35c-gen115` is +187, +202, +242 and +238 and does not shrink with search. The binary was built before the in-tree repetition fix and the result-valued terminals, so the panel portrays that engine, not current `main`. `fb311c-gen20` is not in the panel (TODO(data): add it and a fixed-N gauntlet of intermediate generations, Section 7.5).

### 7.2 Ablations

Each row compares the design with the choice above it against the alternative. Rows come from different protocols because the instrument evolved; `Kind` is *decision* (fixed N, no sequential stopping) or *screen* (cheaper, possibly sequential). `Open.` is the opening set: *rnd8* random 8 plies, *suite* the balanced suite. `TB` says whether both sides used tablebases.

| Component | Comparison | Elo [95 % CI] | Control | Pairs | Open. | TB | Kind | Record |
| --- | --- | --- | --- | ---: | --- | --- | --- | --- |
| Input 407 vs 237 | two nets cold-trained on equal data budgets | +167.3 [+145.9, +190.0] | nodes=1000 | 600 | suite | no | decision | 3.8 |
| | | +182.8 [+162.0, +205.0] | movetime=100 | 600 | suite | no | decision | 3.8 |
| Margin loss (scale 12, Huber, w 0.2, select on policy+value) | one warm-started generation, preset vs legacy loss | +18.3 [+5.7, +30.9] | nodes=1000 | 1,200 | suite | no | screen | 3.14 |
| Illegal-pit policy mask | one generation, with vs without | -0.6 [-16.7, +15.5] | nodes=1000 | 600 | suite | no | screen | 3.18 |
| EMA of weights (decay 0.9995) | EMA vs raw weights of the same run | +14.5 [+3.6, +25.4] | nodes=1000 | 600 | rnd8 | no | screen | 3.7 |
| Value target mixed with root value (lambda 0.75) | net vs the champion `az-p7-gen6` (lambda 0 control screened -7.05) | +26.1 [+12.1, +40.2] | movetime=100 | 600 | rnd8 | yes | decision | 3.1 |
| Result-valued MCTS terminals | result vs margin/162, `fb311c-gen10` against itself | +22.0 [+7.8, +36.3] | movetime=100 | 600 | suite | yes | decision | 1.14 |
| | | +13.9 [-0.1, +27.9] | nodes=1000 | 600 | suite | no | screen | 1.14 |
| PUCT `c_base = 2000` vs constant | `fb311c-gen10` against itself | +68.0 [+32.7, +104.8] | nodes=180,000 | 150 | suite | no | decision | 4.7 |
| | | +59.6 [+18.4, +102.6] | nodes=750,000 | 100 | suite | no | decision | 4.7 |
| | `v35b-gen75`, three-way sweep | +41.9 [+7.0, +77.6] (64k); -2.6 [-18.2, +13.0] (1k); -9.8 [-33.5, +13.7] (8k) | nodes | 150/600/300 | suite | no | screen | 4.7 |
| Tree reuse between moves | reuse vs fresh search each move | +15.9 [+6.1, +25.8] | nodes=8,600 | 600 | rnd8 | yes | screen | 4.1 |
| | | +8.3 (about +/-25); +5.2 (about +/-50) | movetime=100; 1600 | 400; 100 | rnd8 | yes | - | 4.1 |
| 8 search threads vs 1 | `fb311c-gen10`, one game at a time | +120.1 [+89.4, +152.6] | movetime=100 | 200 | suite | yes | decision | 4.3 |
| | | +65.0 [+23.8, +108.1] | movetime=1000 | 100 | suite | yes | decision | 4.3 |
| 128 vs 64 self-play simulations | `v35b-gen65` vs `v35a-gen65` | +14.8 [+2.8, +26.8] | nodes=1000 | 600 | rnd8 | no | screen | 3.5 |
| Warm start + window of 4 (6 epochs) vs cold + window of 2 (48 epochs) | `v34-gen60` vs `v33-gen30` (two changes at once) | +76.5 [+63.4, +89.8] | movetime=100 | 600 | rnd8 | yes | decision | 3.4 |
| MCTS-Solver | new vs old binary (both with tablebases), TKP engines | +4.6 [-0.9, +10.2] | nodes=2000 | 150 | rnd4 (default) | yes | screen | MCTS-Solver |
| Native Rust vs ONNX Runtime inference | same net, equal time | +22.0 [+5.7, +38.4]; +52.5 [+27.4, +78.2] | movetime=100; 1000 | 300; 100 | rnd8 | yes | decision | 2.1 |

[Records: `L:2026-10-06-roadmap-3.8-move-features`, `3.14-margin-loss`, `3.15-3.18-screens`, `2026-09-27-roadmap-3.7-ema`, `2026-09-25-roadmap-3.1-value-mix`, `2026-10-07-mcts-terminal-value-screen`, `2026-10-07-roadmap-4.7-confirmation`, `2026-09-28-roadmap-4.7-puct-growth`, `2026-09-27-roadmap-4.1-tree-reuse`, `2026-10-08-roadmap-4.3-threads`, `2026-09-28-roadmap-3.5-v35-and-size-screen`, `2026-09-27-roadmap-3.4-v34-warm-start-campaign`, `2026-09-24-mcts-solver-proven-wins`, `2026-09-26-roadmap-2.1-native-vs-ort-equal-time`.]

Reading notes, one per row where the number alone misleads:

- **Input.** The two arms differ in who played their training data (the 407 arm used data self-played by `v35b-gen75`; the 237 control used self-play of later `v35b` generations) as well as in encoding; the log states this confound and judges an effect of this size an unlikely artefact [L:2026-10-06-roadmap-3.8-move-features]. The gain at the clock is larger than at fixed nodes, so the extra cost of building the move features is repaid. Validation metrics of the two arms (own held-out rows): policy top-1 0.666 against 0.636, value MAE 0.103 against 0.112, margin MAE 8.33 against 8.73 stones.
- **Margin loss.** The extension from 600 to 1,200 pairs was decided after the first 600 gave +17.7 [-0.2, +35.6] (optional stopping, said in the record).
- **Terminals.** At 1,000 nodes few searches reach a terminal, so the screen is expected to be small; the clock reaches more.
- **`c_base`.** The three-way sweep carries a multiple-comparison caveat; the confirmations are at long budgets, where the tree is deep. At 1,000 and 8,000 nodes the schedule costs nothing measurable.
- **Tree reuse.** The two clock rows are not significant alone.
- **Threads.** The 1,000 ms row has 81 pairs reconstructed from a run log after a power cut and 19 played afterwards; `threads=8` lost 2 games on time in those 19 pairs, and the deadline overshoot was fixed afterwards (roadmap 4.8). The fixed-node sanity check (`nodes=8600`, 20 pairs) is exact: identical game records for 8 and 1 threads.
- **Warm start.** Two changes at once; v33 gained nothing measurable in its last 20 generations, v34 gained about +77 in 30.
- **MCTS-Solver.** The clock comparison failed as an instrument: two external engine processes at 100 ms with six parallel games lost 46 of 200 games on time (-31.4 [-72.7, +9.1], not a strength figure). The solver's evidence is the missed-win count (648 in 113 games against 0) and equal time per half-move.
- **Early result, low power.** Training the value head on the game result instead of the normalised stone margin (with a small margin loss) measured +221.1 [+124.6, +364.1] in 24 pairs at `movetime=100` against a control, no sequential test; the project's own null control (two identical networks) measured +/-91 Elo at that sample size [E:az-training.md round 3; ADR 0019]. It is kept because the margin-to-result switch is part of the recipe, not as a precise estimate.

**Tablebases.** `fb311c-gen10` with the tablebases against the same net without them, balanced suite: +22.6 [-1.3, +46.7] at 100 ms (200 pairs), -1.7 [-25.6, +22.1] at 1 s (100 pairs), -6.9 [-54.5, +40.4] at 5 s (50 pairs; the 5 s run had 6 timeout forfeits, so it is not a clean strength figure) [L:2026-10-07-roadmap-1.12-book-and-portrait]. An earlier test with `az-gen7` gave +16.5 [-0.7, +33.9] at 1,000 nodes and +6.5 [-8.9, +22.0] at 100 ms (400 pairs each, no sequential decision) [L:2026-09-17-phase6-step3e-tablebase-probe-az]. The tables are exact knowledge, not a source of measurable Elo, consistent with the 0.14 % reach in self-play.

**Negative and null results** (each tried because it was cheap or promising):

| Idea | Elo [95 % CI] | Protocol | Record |
| --- | --- | --- | --- |
| Residual network (256 + 3 blocks), 237 wide | +43.7 [+31.4, +56.0]; -10.4 [-35.3, +14.4]; +8.7 [-16.5, +33.9] | nodes=1000 (600, rnd8); movetime=100 (300, suite); movetime=1600 (300, suite, no TB); tablebases not stated for the first two | 3.5, 3.6 |
| Residual network, 407 wide, vs `fb311c-gen20` | +98.4 [+79.7, +117.7]; -19.4 [-36.9, -2.0]; +8.7 [-14.6, +32.0] | nodes=1000 (600, screen, no TB); movetime=100 (600, TB); movetime=1000 (300, TB); suite | 3.6 (reduced) |
| MLP 512x512 vs 256x256, 237 wide | +37.8 [+25.1, +50.5]; -26.7 [-50.7, -2.9] | nodes=1000 (600, rnd8); movetime=100 (300, suite) | 3.5 |
| int8 trunk (16-bit activations) vs `f32`, `fb311c-gen10` | -7.2 [-22.6, +8.1] | movetime=100, 600 pairs, suite, TB; also not faster (2.85 vs 2.68 microseconds per evaluation) | 3.21 |
| Campaign preset (growing window, latest-net training, 6 samples per new row, catastrophe gate) after 10 generations | -31.6 [-49.5, -14.0] (equal generations); -4.6 [-21.9, +12.6] (equal machine time) | nodes=1000, 600 pairs, suite | 3.11 |
| Keep only late positions (`--late-keep 0.5`) | +0.6 [-16.3, +17.4], twice the training time | nodes=1000, 600 pairs, suite | 3.15 |
| `normalise_q` in the Gumbel transform | -2.32 [-13.76, +9.12] (screen said +18.0) | movetime=100, 600 pairs, rnd8 | Block E |
| `c_puct` in {0.75, 1.0, 2.5} vs 1.5 | -6.1, -5.2, -5.2 (CI cover 0); 4.0: -74.3 [-108.4, -41.5] | nodes=8000, 200 pairs, rnd8, SPRT | 1.3 |
| Re-scored balanced suite | S/N 2.85 vs 2.73 (+4.4 %) | nodes=1000, 600 pairs per suite | 1.13 |

[Records: `L:2026-09-28-roadmap-3.5-v35-and-size-screen`, `2026-10-07-roadmap-3.6-movetime1600`, `2026-10-09-roadmap-3.6-res3`, roadmap 3.21 in `D:roadmap` with `R:2026-10-09-3.21-int8-vs-f32-movetime100.json`, `2026-10-06-roadmap-3.11-campaign-preset`, `2026-10-06-roadmap-3.15-3.18-screens`, `2026-09-18-phase7-blockE-three-publishable-measurements`, `2026-09-20-roadmap-1.3-closing-gumbel-sweep`, `2026-10-08-roadmap-1.13-suite-rebalance`.] The residual network wins at fixed nodes, where the 2.4-fold higher cost per node is not charged, and loses at 100 ms; the gap shrinks with time (-19.4, +8.7) in both widths, which suggests a crossover between 1 s and 10 s that is **not measured** (Section 9). The 237-wide `movetime=1600` cell and the 407-wide `movetime=1000` cell are two different measurements that both happen to give +8.7.

### 7.3 Against other programs

**Classical engines.** `fb311c-gen10` with tablebases (no book), balanced suite, fixed N, machine alone [L:2026-10-07-roadmap-1.12-book-and-portrait]:

| Rival | 100 ms (200 pairs) | 1 s (100 pairs) | 5 s (50 pairs) |
| --- | --- | --- | --- |
| `ab-nnue` | +699.6 [+618.6, +851.1] (388-10-2) | +655.0 [+560.5, +864.3] (192-7-1) | no finite estimate (99-1-0) |
| `ab-classic` | +627.6 [+550.7, +763.0] (386-7-7) | +636.3 [+540.2, +852.5] (192-6-2) | no finite estimate (97-1-2; one loss a timeout) |
| `uct` (plain MCTS, random rollouts) | 400-0-0 | not run | not run |
| `greedy-eval`, `greedy-capture`, `random` | 399-1-0; 400-0-0; 400-0-0 | not run | not run |

Win-draw-loss are games for the champion. The intervals are wide because there are almost no losses, so only the order of magnitude carries; the 5 s run had 7 timeout forfeits in total (one by the champion against `ab-classic`, six in the champion-versus-bare-champion row) with peak RAM 13.4 of 15.3 GB. A separate 300-pair check of the bare champion (no tablebases) against `ab-nnue` gave +636.4 [+575.1, +729.3] at 100 ms and +683.5 [+616.1, +792.4] at 20 ms: the gap does not narrow at the shortest clock [L:2026-10-07-roadmap-1.12-book-and-portrait]. For scale, the champion of 2026-09-18 against `ab-nnue` under a cheaper protocol was +131.6 [+112.4, +151.6] (`az-p7-gen6`, 600 pairs, rnd8, `movetime=100`) [L:2026-09-18-phase7-blockE-three-publishable-measurements]; the protocols differ and the two figures are not chained. The classical engines are our own implementations; they are not tuned to the extent of a competitive alpha-beta program (Section 8).

**External anchor.** The only automated third-party opponent so far is the open-source AlphaZero `alpha_zero_toguz_Qumalaq` (checkpoint `training_steps_4800.ckpt`), reached over the project's own protocol bridge. In the first comparison `ab:hash=16` (the classical engine) beat it by +1039.5 at 100 ms (200 pairs, one loss in 400 games; estimator saturated) [L:2026-09-14-criterion5-alphazero-external-anchor]. Later `az-gen7` with tablebases and the old book won 59-0-1 in 30 pairs at `movetime=100`, +707.5 [+515.3, +infinity) (SPRT, optimistic; saturated) [L:2026-09-18-phase6-closing-final-strength-portrait]. This anchor has run out of discriminating power; it says nothing about the strength of the published 41-million-parameter AlphaZero (Section 3). One complete game was won against the top level of a commercial mobile application (manual transcription, one game, no Elo) [D:external-contenders]; one casual game on a public platform was won against a player rated 1938 over 660 games, not a measurement of strength [E:playstrategy-games.md]. **TODO(data): head-to-head against `zhus-dika/togyz-qumalaq-agent` (weights availability to verify) and rated games on the public platform.**

### 7.4 Strength against search effort and time

Search effort. The node-doubling curve (2N nodes against N, same net, tablebases on, 300/300/200/50 pairs) was measured with the 237-wide `az-p7-gen6`:

| N (about ms at the time) | Elo of 2N over N [95 % CI] |
| --- | --- |
| 8,600 (100 ms) | +42.5 [+25.2, +60.0] |
| 38,000 (400 ms) | +53.7 [+36.3, +71.4] |
| 180,000 (1,600 ms) | +28.7 [+10.8, +46.8] |
| 750,000 (6,400 ms) | -13.9 [-53.8, +25.7] |

[E:ELO.md, roadmap 1.1; L:2026-09-25-roadmap-1.1-az-node-scaling]. At 750,000 nodes the doubling gives no gain (40 of 50 pairs split 1-1). The curve is of the older network, with a constant PUCT coefficient, and predates the later finding that the visit-dependent coefficient gains +59.6 at 750,000 nodes; part of that plateau may therefore have been the exploration schedule rather than the network's knowledge (an interpretation, not a measurement). The 750,000-node cell was re-run after a memory fix because the first two attempts died on RAM. For the champion, the 1.11 panel shows that its lead over earlier networks does not shrink from 1,000 to 512,000 nodes (Section 7.1). Increasing the PUCT coefficient with visits matters more as the tree grows (+68.0 at 180,000 and +59.6 at 750,000 nodes), and eight threads give +120.1 at 100 ms and +65.0 at 1 s. **TODO(data): strength versus time for `fb311c-gen20` against a fixed anchor at 100 ms, 1 s, 5 s and 10 s per move, and the node-doubling curve for the 407-wide champion (roadmap 1.1, parked for v1).**

### 7.5 Training curve

The `fb311c` campaign is the cleanest record of the final recipe: 20 generations from `fb38-new407` (generations 1 to 10 were the control campaign of roadmap 3.11, generations 11 to 20 continue it as roadmap 3.19), per-generation bookkeeping below. *The gate estimate is a screening figure at 1,000 nodes (sequential, 100 to 600 pairs) and is not publishable.*

| Gen | Pairs | Gate Elo | Val. loss | Seconds |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 147 | +40.4 | 1.3076 | 427 |
| 2 | 100 | +65.0 | 1.2973 | 595 |
| 3 | 241 | +22.4 | 1.2886 | 789 |
| 4 | 424 | +6.6 | 1.2833 | 1,776 |
| 5 | 124 | +55.1 | 1.2753 | 1,657 |
| 6 | 261 | +18.7 | 1.2732 | 1,764 |
| 7 | 148 | +31.8 | 1.2710 | 1,689 |
| 8 | 243 | +22.9 | 1.2683 | 1,631 |
| 9 | 234 | +20.1 | 1.2667 | 1,739 |
| 10 | 563 | +2.8 | 1.2626 | 1,769 |
| 11 | 305 | +13.7 | 1.2604 | 1,820 |
| 12 | 242 | +21.6 | 1.2563 | 1,708 |
| 13 | 381 | +10.5 | 1.2493 | 1,583 |
| 14 | 600 | -2.9 | 1.2419 | 1,626 |
| 15 | 517 | +5.0 | 1.2386 | 1,833 |
| 16 | 525 | +4.3 | 1.2380 | 1,613 |
| 17 | 580 | +1.2 | 1.2337 | 1,600 |
| 18 | 600 | -10.1 | 1.2328 | 1,522 |
| 19 | 348 | +8.5 | 1.2284 | 1,502 |
| 20 | 591 | +2.4 | 1.2260 | 1,478 |

[E:fb311c-campaign-kazakh.csv]. `Seconds` is the wall-clock of the generation (self-play, training and gate) recorded by the campaign script; the first three generations are shorter because the window is still filling. Every generation warm-starts from the previous accepted one (the config file records only the last launch, generations 12 to 20 from `fb311c-gen11` [E:fb311c-campaign-config.json]). Validation loss falls monotonically but on moving windows; it is not a strength curve.

**Gate sums against decision matches.** The sum of the gate estimates greatly overstates the gain in three segments and matches it in one:

| Segment | Sum of gate Elo | Fixed-N measurement of the same step |
| --- | ---: | --- |
| v33, 30 generations | about +204 | +24.4 [+11.5, +37.3] (`v33-gen30` over its seed, 600 pairs, movetime=100) |
| v34, 30 generations | about +294 | +76.5 [+63.4, +89.8] (600 pairs, movetime=100) |
| `fb311c` gens 1-10 | +285.6 (computed from the CSV) | +92.5 (`fb311c-gen10` over `fb38-new407`, 1.11 panel at 1,000 nodes, 600 pairs, suite) |
| `fb311c` gens 11-20 | +54.1 (computed) | +52.8 [+35.9, +70.0] (movetime=100, 600 pairs, suite, TB) |

[L:2026-09-27-roadmap-3.3-v33-campaign; L:2026-09-27-roadmap-3.4-v34-warm-start-campaign; L:2026-10-08-roadmap-1.11-panel; L:2026-10-09-champion-fb311c-gen20]. The large overstatement in the first segment is consistent with optional-stopping inflation (ADR 0019 D3; those gates stopped at 100 to 563 pairs) but this was not isolated; the last segment's gates ran at 242 to 600 pairs and their sum is consistent with the decision, though the controls and tablebase use differ. We do not generalise from four rows.

**Gate Elo plateau.** From generation 14 the gate Elo sits near zero (eight of ten estimates in generations 11 to 20 are positive, with magnitude shrinking), while the champion decision still measured +52.8 over ten generations. This pairs with the observation that the best epoch of every generation is the last of six: more training per generation is an untested lever (roadmap 3.22).

**TODO(data): fixed-N gauntlet of selected generations (for example 0, 5, 10, 15, 20, and the lineage nets) against one anchor at fixed nodes on the suite, giving a publishable curve of Elo against generation and against cumulative compute (`docs/plans/paper.md`, item 3).**

### 7.6 Self-play statistics

From the archived datasets (45 files, 769,000 games, 82,334,375 positions) [E:paper/selfplay-stats.md]. The champion lineage with four uniformly random opening plies and temperature-1 sampling to ply 12:

| Dataset | Games | Mean length (half-moves) | Median | p90 | White wins | Draws | Black wins | Mean abs. margin (stones) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fb311c-gen10` | 18,000 | 118.5 | 120 | 176 | 0.685 | 0.023 | 0.292 | 25.3 |
| `fb311c-gen11` | 18,000 | 119.9 | 121 | 178 | 0.672 | 0.029 | 0.299 | 24.8 |
| `fb311c-gen12` | 18,000 | 120.5 | 122 | 179 | 0.677 | 0.028 | 0.296 | 24.9 |
| `fb311c-gen13` | 18,000 | 121.5 | 123 | 180 | 0.672 | 0.028 | 0.300 | 24.5 |
| `fb311c-gen14` | 18,000 | 121.8 | 123 | 180 | 0.674 | 0.027 | 0.300 | 24.6 |
| `fb311c-gen15` | 18,000 | 121.9 | 123 | 181 | 0.673 | 0.027 | 0.300 | 24.9 |

The first-player share (0.67 to 0.69) belongs to games started from random plies played by a stochastic policy; it is not the first-player advantage under best play. The engine's own estimate of the initial position is +0.116 on the result scale (an expected score of about 0.56 for White, Section 7.8). The earliest datasets differ visibly: draws are 5.1 to 5.7 % in `selfplay-az-v2` and `selfplay-az-v3-*` (against 2.3 to 2.9 % in the lineage above), White wins 0.55 to 0.57 in the earliest sets, and in the first campaign's late generations the share of Black wins reached 0.920 (`selfplay-az-gen14`) and 0.769 (`selfplay-az-gen15`). We do not explain this asymmetry; the 237-wide encoding carries an explicit side-to-move input that the 407-wide encoding removed, and a review judged it capable of fitting only spurious colour correlations [D:reviews/2026-10-05-network-and-training-review], which is a hypothesis and not a finding. **TODO(data): statistics for generations 16 to 20 (the committed file stops at generation 15), tuzdik frequency and time of creation per game, and a diagnosis of the colour asymmetry of the first campaign.**

### 7.7 Compute

One laptop (above) produced everything. The table is regenerated by `python/plots/paper_stats.py` on the repository state of 2026-10-10 [E:experiments/*-campaign-kazakh.csv]. *The committed `experiments/paper/compute.md` predates generations 15 to 20 of the `fb311c` campaign and later matches (it reports 44.9 h and 99.44 h); the figures below are the regenerated ones.*

| Campaign | Generations | Wall h | Games | Positions | Simulations |
| --- | --- | ---: | ---: | ---: | ---: |
| `az` (first, 237-wide, `.tkds`) | 4-15 (12) | 7.98 | - | 26,104,764 | - |
| `az-p7` | 1-8 (8) | 3.75 | 120,000 | 15,250,648 | 64 |
| `v33` | 1-30 (30) | 6.71 | 540,000 | 55,180,124 | 64 |
| `v34` | 31-60 (30) | 3.98 | 540,000 | 55,770,357 | 64 |
| `v35a` | 61-65 (5) | 1.31 | 90,000 | 9,288,155 | 64 |
| `v35b` | 61-95 (35) | 4.36 (20 generations without recorded seconds) | 630,000 | 66,930,955 | 128 |
| `v35c` | 96-115 (20) | 9.20 | 360,000 | 38,300,114 | 128 |
| `fb311t` (negative: preset) | 1-10 (10) | 1.91 | 180,000 | 20,680,840 | 128 |
| `fb311c` (final recipe) | 1-20 (20) | 8.37 | 360,000 | 41,807,755 | 128 |
| **Total** | **170** | **47.6 recorded; 53.4 imputing missing generations at their campaign's mean** | **2,820,000** | **329,313,712** | |

Arena matches: 428 result files, 104.6 h summed (`2026-09` 43.7 h, `2026-10` 59.4 h, undated 1.5 h). The sum over-states elapsed time where fixed-node matches ran concurrently; it does not include perft, benchmarks, tablebase generation, NNUE training, tuning, failed runs or idle time [E:paper/compute.md, regenerated]. GPU hours are not separated from the CPU phases (TODO(data): separate GPU hours from the batch `monitor.csv` files). From generation 4 on, a generation of the final recipe costs 25 to 30 minutes (1,478 to 1,833 s), and the full 20-generation campaign, 8.4 h, is a single overnight job. The tablebases for `s = 0..7` are a one-off cost (7.65 GiB peak RAM) that we have not timed in this record (TODO(data)).

### 7.8 The opening book and human opening theory

**Strength.** The v1 book (`fb311c-gen20`, 12,073 positions) against the same agent without it, both with tablebases, `movetime=100`, every game from the initial position, 8 threads: **+285.2 [+204.8, +403.8]** (score 0.838), stopped at 37 of 200 planned pairs once the interval was far from zero, so it is not a fixed-N decision. It measures the value of the book at a short control from the start position, where the book side plays 1,000,000-simulation moves for dozens of plies against 100 ms moves [L:2026-10-10-book-fb311c-gen20]. The old book built by `az-gen7`, with moves drawn at random by temperature, cost `fb311c-gen10` **-292.9 [-339.3, -253.8]** (200 pairs, same setting); the same book with its own net gave +157.6 [+111.8, +209.3] and the champion with it -407.2 [-509.3, -338.9] (100 pairs each, `nodes=1000`) [L:2026-10-07-roadmap-1.12-book-and-portrait]. A book imports the choices of the net that built it and must be rebuilt with every champion.

**First moves.** Value of each first move for White (completed Q, result scale), against the old book (stones) and Shambayev's published judgement:

| Move | v1 book (rank) | Old `az-gen7` book, stones (rank) | Shambayev (2024) |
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

[L:2026-10-10-book-fb311c-gen20; E:paper/book/analysis.txt; D:opening-sources]. Spearman rank correlation of the nine first moves: v1 book against the old book +0.53; v1 book against Shambayev's listing +0.38; old book against Shambayev +0.27. With nine items none of these is distinguishable from zero (the two-sided 5 % critical value for n = 9 is about 0.68; ties within Shambayev's groups are broken by his listing order [E:paper/book/analyze.py]).

**Agreement and disagreement.** `19`, the only first move that captures nothing, is the worst by a wide margin in both the engine and the literature [D:opening-sources]. The engine disagrees on the two moves the literature singles out: its best first move is `65`, which Shambayev lists among the weaker ones, and his best, `76`, the move humans play most, is only seventh. After `1.76` Black has exactly one good reply (`98`, +0.047 for Black); every other reply is -0.44 to -0.95 for Black, so `76` is a sharp move that punishes a wrong reply, which may be why it does well in human play. The root value of +0.116 is an expected White score of about 0.56, consistent with the literature's small advantage for the first player. The principal variation of 42 plies stays at +0.10 to +0.14 for White and contains no tuzdik; the engine's best reply to almost every first move is `98`, a move from pit 9, against a coaching principle (avoid early moves from pit 9). Where the best book move creates a tuzdik it is most often on the opponent's pit 1 (81 positions), then pits 8 and 2, whereas Shambayev ranks central tuzdiks strongest and pit 1 weakest; this count is over book positions, weighted by the lines the book explored, and is an observation, not a claim about tuzdik value.

**Coverage is skewed to the engine's own choices.** Of 12,073 positions, 9,858 are under `1.65`, 1,736 under `1.43` and 32 under `1.76`, because a move's reach is a softmax of the engine's own values and a first move it rates poorly gets little coverage even though an opponent may play it. 781 positions (6.5 %) have a best value above 0.5 in absolute terms, 12 above 0.9, none is proven. The old and v1 books share 33 positions and agree on the best move in 11 (33 %). The v1.1 build corrects this: with a uniform prior over the first two plies every first move and each of the 73 first-move/reply pairs has at least 33 positions under it (`1.76`: 32 → 679; `1.19`: 0 → 876), and all 12,073 v1 positions are kept [L:2026-10-10-book-fb311c-gen20, section v1.1]. No published first-move frequencies, win rates or engine opening analysis were found: the human literature is thin and rests on one author for the key claim.

---

## 8. Discussion

**A small network is the right size for a CPU clock.** The network has 173,067 parameters, a forward pass of about 2.5 microseconds, and the search spends its time budget on simulations, not on inference. Larger networks win at fixed nodes (+37.8 for 512x512, +43.7 and +98.4 for the residual one) and lose or tie at the clock (-26.7, -10.4/-19.4, +8.7); more compute per node is repaid only at longer controls, where the tree is saturated. Node doubling gains +42.5 to +53.7 Elo at the shortest budgets with a 237-wide net and tapers beyond. This is Jones's trade of training against test-time compute in one instance: on a CPU budget, strength per microsecond matters more than strength per simulation. The crossover for the residual network, the natural candidate for long controls, is not measured. The competitor of 41 million parameters needs 172 hours of GPU training; ours trained for 8.4 h in its final campaign (47.6 h in all campaigns), but these are not comparable systems until they play each other.

**Where the strength came from.** The ablations rank the contributions by size, with the caveat of mixed protocols: the move-consequence input (+183 at the clock; the 407-wide input together with the margin-loss and policy-mask changes gave +197.9 over the last 237-wide champion), the visit-dependent exploration (+60 to +68 at long budgets), threads (+65 to +120), value and terminal conventions (+22 to +26), averaging and tree reuse (about +15). The gains are not additive across protocols and the table is not a decomposition of the champion's strength.

**Negative results and gate noise.** The preset that halves the cost per generation does not recover it in strength per hour; the cheap gate accepts every generation, so a gate figure carries no information about whether to keep a net; and a screening result can be wrong in sign at the decision stage (`normalise_q`). Several design choices that are standard in the literature (an arena gate against the incumbent, an int8 network) did not pay for themselves in this setting.

**Unbalanced openings shape the instrument.** A match from random openings spends most pairs on openings decided before the engines play. A suite filtered by the engine's own value has an obvious risk: it is chosen by one net and could bias against others. The suite was chosen by `v34-gen60` and re-scored by a champion 500 Elo stronger without a measurable change in the signal-to-noise ratio, which is evidence of robustness but not a proof.

**Limitations.**

1. **Self-play Elo only.** Every number compares our own agents with each other or with our own classical engines. The only third-party opponent is weak and saturated. There is no head-to-head with the published AlphaZero and no rated human games beyond one casual game.
2. **Mixed protocols.** The ablation table mixes openings (random or balanced), controls (nodes or clock), tablebase use and binaries (the 1.11 panel and the 1.12 portrait were run with a binary built before the in-tree repetition fix and the result-valued terminals). We state each protocol and never chain, but the ablations are not a single factorial design. The plan to re-run the key ones with the final net under one protocol is not done (TODO(data)).
3. **Sequential and extended steps.** Two figures (the margin loss and the book check) involve stopping or extension decisions taken after seeing data. The intervals do not correct for multiple comparisons.
4. **Rules.** Eight of nine rules questions are open and each is implemented with a default; two of them would force redoing perft, tablebases, network and book if closed the other way [README]. Our perft agrees with the single external source, which does not exercise all of them.
5. **Data loss.** Datasets deleted before 2026-10-09 (most of `v33` to `v35` and `fb311c` generations 1 to 9) are gone; the nets that made them are kept, so they could be regenerated with fixed seeds. Self-play statistics are partial before then [E:paper/selfplay-stats.md]. The committed compute table is stale (Section 7.7).
6. **One machine, one game, one ruleset measured.** Only the Kazakh ruleset was trained and measured; Kyrgyz differs by no field today and was not measured separately.
7. **The classical comparison.** The engines are ours and were tuned by a few rounds of Texel and a small NNUE; they are baselines, not the strongest alpha-beta engines one could build for this game. No program of the champion's class (Shambayev's) is available to measure.

---

## 9. Future work

1. **External validation.** A head-to-head with the published AlphaZero (`zhus-dika/togyz-qumalaq-agent`) wrapped as a protocol engine, a few hundred pairs at equal time; rated games on the public platform with a game count (bot account `Priapo`, [ADR 0020]). These are the first results to add.
2. **Strength against time and the residual-network crossover.** The champion and `fb36-res3` at 100 ms to 10 s per move against a fixed anchor, to locate where the larger network starts to pay; the node-doubling curve for the 407-wide champion; a rating of `fb311c-gen20` on the panel scale.
3. **Training.** Randomised search budget per move in self-play (KataGo's playout cap randomisation; roadmap 3.20), more epochs per generation (3.22), reanalysis and auxiliary heads (parked, roadmap section 9).
4. **A book with a broader opponent prior**, so that human openings such as `1.76` have book replies; a measurement of the book from a balanced suite, not only from the initial position.
5. **Exact knowledge.** Tablebases beyond seven stones are RAM-bound and showed no measurable Elo in play; completing Bestemshi (21 of 51 layers solved) is the only route to a fully solved variant in the project.

---

## 10. Reproducibility

- **Code and license.** The repository is GPL-3.0-only; Rust 1.98.1 (pinned), Python 3 with `uv`, PyTorch with CUDA for training. **TODO(data): tag the commit that reproduces this paper and quote its hash.**
- **Nets.** Every network of every campaign is kept (`data/nets/kazakh/`, `.safetensors` and `.train.json` with per-epoch series), the champion `fb311c-gen20.safetensors` is versioned in git, and the balanced suite `data/openings/kazakh-balanced-600.txt` (SHA-256 `5b3866be...` in the result JSONs) and the book `data/books/kazakh-fb311c-gen20.tkb` (about 1 MB) too.
- **Results.** Every match's result JSON, with seed, commands and pentanomial, is in `experiments/results/` (more than 400 files at this writing); each campaign's per-generation CSV and config are in `experiments/`.
- **Seeds.** Self-play: `20260918 + generation x 7919`; gate: `1,048,576 x (100 + generation)`; matches: `1,048,576 x K` with K recorded in each log.
- **Data.** Self-play datasets are not versioned (1.6 to 2.5 GB per generation for 237-wide records, about 3.5 GB for 407-wide ones); from 2026-10-09 every dataset is kept by hard link in `data/archive/datasets/` (`experiments/archive-datasets.sh`). **TODO(data): deposit the final training window (about 4 generations) and the net files in a long-term archive (Zenodo-sized).**
- **Tablebases.** Regenerate with `tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7` (5.75 GiB on disk, about 7.65 GiB RAM at peak, cannot be resumed) [README].
- **Rebuilding the paper's tables.** `docs/paper/README.md`.

---

## References

Verified from the repository documents (the source file is in brackets). Entries marked `TODO(ref)` need their bibliographic details completed before submission.

1. Danihelka, I., Guez, A., Schrittwieser, J., Silver, D. Policy improvement by planning with Gumbel. ICLR 2022. [ADR 0016; TODO(ref): author list and DOI]
2. Winands, M. H. M., Björnsson, Y., Saito, J.-T. Monte-Carlo Tree Search Solver. 2008. [ADR 0016; TODO(ref): proceedings, pages]
3. Romein, J. W., Bal, H. E. Solving the game of Awari using parallel retrograde analysis. IEEE Computer 36(10), 2003. [README]
4. Irving, G., Donkers, J., Uiterwijk, J. Solving Kalah. ICGA Journal 23(3), 2000. [README]
5. Neumann, N. & Gros, C. arXiv:2210.00849 and arXiv:2412.11979. [README; TODO(ref): titles, authors' full names, venues]
6. Wu, D. J. Accelerating self-play learning in Go (KataGo). arXiv:1902.10565, 2019. [D:roadmap; TODO(ref): confirm title]
7. Jones, A. L. Scaling scaling laws with board games. 2021. [D:reviews/2026-09-27-model-review; TODO(ref): arXiv identifier]
8. Silver, D. et al. A general reinforcement learning algorithm that masters chess, shogi and Go through self-play. Science, 2018. [TODO(ref): not cited in the repository documents beyond AlphaGo Zero's 2017 paper]
9. Silver, D. et al. Mastering the game of Go without human knowledge. Nature 550, 2017. [D:external-engine-practice; TODO(ref): confirm]
10. Zhussupova, D. Applying self-play reinforcement learning to Kazakh national board games: a case study on Togyzkumalak. Journal of Problems in Computer Science and Information Technologies 4(2), 3-13, 2026. doi:10.26577/jpcsit4220261. [D:external-contenders]
11. Shambayev, Y. Opening article on togyzkumalak, habr.com/ru/articles/800993 (2024); author of the Pardubice-winning program. [D:opening-sources]
12. Tulupova, T. V. Trainer's notes on openings (kopilkaurokov.ru), 2017, citing T. Sultanbekov. [L:2026-10-10-book-fb311c-gen20]
13. Eraly-ml, `alpha_zero_toguz_Qumalaq`, fork of M. Hu's AlphaZero code, commit 1c4faac94d4d936dfb9b728d9c5021b50753825c, MIT. [README; THIRD_PARTY_NOTICES.md]
14. Nasu, Y. Efficiently updatable neural-network-based evaluation function for computer shogi (NNUE), 2018, and the Stockfish NNUE documentation. [TODO(ref): not in the repository documents]
15. Lc0 / Leela Chess Zero project documentation. [D:external-engine-practice; TODO(ref): citation form]

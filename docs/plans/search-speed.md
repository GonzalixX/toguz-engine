# Plan: search speed for `az` (roadmap items 1.1 and 1.2)

Closing criteria for the two roadmap items that make every `az` simulation
cheaper: **1.2 batched inference** and **1.1 threads for `search_gumbel`**.
They are planned together because, as §2 shows, they turn out to be the
same restructuring of the same loop — which is exactly what the roadmap
suspected when it asked for 1.1 first so leaf collection would not be
designed twice.

The plan reverses that order, and §3 is the argument for why.

Written 2026-09-19. Status: design accepted, not yet implemented.

---

## 1. Where the time goes today

`MctsSearcher::simulate_with` (`crates/tk-search/src/mcts.rs`) descends from
the root to an unexpanded or terminal node, calls
`LeafEvaluator::evaluate` on it through `expand`, and backpropagates. One
network call per simulation, always with a batch of exactly one position.

`tk_net::PolicyValueNet` holds `session: Mutex<Session>` because `ort`
2.0.0-rc.13's `Session::run` needs `&mut Session`. Every evaluation in the
process therefore takes that mutex, and ADR 0016 measured 94-98 % of
selfplay wall-clock inside the network. `PolicyValueNet::evaluate_batch`
exists, is tested, and nothing calls it: `evaluate` is implemented *as* a
batch of one.

## 2. The batch axis is the candidate axis

`run_gumbel_round` runs sequential halving. Within one halving step it
holds a live candidate set and does:

```
for &cand in &candidates {
    for _ in 0..sims_per_candidate {
        simulate_with(..., forced_root_child = Some(root_children[cand].1))
    }
}
```

with `sims_per_candidate = max(1, round_n / (num_fases * current_m))`.

Put the shipped numbers in. `kazakh` has 9 pits per side, so `num_legal` is
at most 9 and `m_initial = min(opts.m = 16, num_legal) = 9` — the `m = 16`
default never binds in this game. `num_fases = ceil(log2 9) = 4`, and a
first round has `round_n = 32` (`root_simulations`). The four halving steps
then run:

| Step | `current_m` | `sims_per_candidate` | simulations | batches |
| --- | --- | --- | --- | --- |
| 1 | 9 | 1 | 9 | 1 of 9 |
| 2 | 5 | 1 | 5 | 1 of 5 |
| 3 | 3 | 2 | 6 | 2 of 3 |
| 4 | 2 | 4 | 8 | 4 of 2 |

**28 network calls today, 8 batched calls instead** — a 3.5× reduction, and
the same ratio holds as `run_anytime_rounds` doubles `round_n` under a time
budget (`round_n = 64` gives 55 simulations in 17 batches).

A batch is therefore *one entry per live candidate*, repeated
`sims_per_candidate` times per step, not one batch per step. That
restriction is what makes the next paragraph true.

The search therefore does not change. Only the number of `Session::run`
calls does, by the 3.5× of the table above.

## 3. Why 1.2 goes first, against the roadmap's stated order

The roadmap puts 1.1 first so that the thread design can condition how
leaves get collected. §2 shows that both designs want the same collection:
one descent per live candidate, gathered before any of them is resolved.
Doing 1.2 first therefore does **not** cost a second redesign — it builds
the exact structure 1.1 needs.

Against that, one fact decides the payoff ordering. Threads added on top of
today's code would serialise on `PolicyValueNet`'s single `Mutex<Session>`,
and 94-98 % of the time is inside that mutex. Thread scaling would be close
to flat until each thread owns its own `Session` — which is a second, larger
change (memory per session, `intra_op_num_threads` tuning to avoid
oversubscription) that 1.1's roadmap entry does not mention and has not
been costed.

Batching needs none of that. It removes most of the mutex acquisitions
rather than contending on them harder, it is a single-threaded change, and
it cannot break the arena's identical-games invariant (ADR 0010) because it
does not change what the search does.

So: **1.2 first, measured; then 1.1 re-costed against what is left.** This
follows `CLAUDE.md`'s "measure with `criterion` before optimising" rather
than spending an L-sized item on a speedup the mutex caps.

## 4. Step 1 — batched inference (roadmap 1.2)

### 4.1 `LeafEvaluator` gains a batch method

```rust
pub trait LeafEvaluator {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval;

    /// Evaluates several leaves at once. The default implementation calls
    /// `evaluate` per item, so existing evaluators keep working unchanged.
    fn evaluate_batch(
        &mut self,
        rs: &Ruleset,
        items: &[(Position, MoveList)],
    ) -> Vec<LeafEval> {
        items.iter().map(|(p, l)| self.evaluate(rs, p, l)).collect()
    }
}
```

`UniformRollout` does not override it and is unaffected.
`tk_agents::net_eval::NetworkEvaluator` overrides it with a single
`PolicyValueNet::evaluate_batch` call, keeping the existing per-leaf
masking, renormalisation and tablebase substitution, applied per row of the
batch.

### 4.2 `simulate_with` splits in two

- `descend_with(nodes, rs, selection, forced_root_child) -> Descent`, where
  `Descent` carries the path, the leaf index, and whether the leaf is
  terminal (with its value) or needs evaluation (with its `Position` and
  `MoveList`). It performs no evaluation and no backpropagation.
- `finish_simulation(nodes, rs, descent, leaf_eval)` does what the second
  half of `simulate_with` and `expand` do today: create the children with
  normalised priors, then backpropagate.

`simulate_with` stays, as `descend_with` + `evaluate` + `finish_simulation`,
so `MctsSearcher::search` (plain UCT/PUCT, not Gumbel) is untouched.

### 4.3 `run_gumbel_round` collects, evaluates, resolves

Per halving step, repeat `sims_per_candidate` times: descend once per live
candidate into a `Vec<Descent>`, partition off the terminal ones (no
network call), evaluate the rest in one `evaluate_batch`, then resolve every
descent in candidate order. Terminal leaves resolve in their original
position in that order, so the sequence of tree mutations is unchanged.

The wall-clock and `cancel` check currently runs every `CHECK_EVERY`
simulations; it moves to batch granularity. With a batch of at most `m`,
the worst-case overshoot grows by at most `current_m` simulations' work,
which in `kazakh` is at most 9. Document it at the check site.

### 4.4 Done when

- `benches/mcts.rs` gains a Gumbel simulations/s benchmark (it has none
  today — noted as a gap in the roadmap §5) and reports before/after.
- A test asserts that a fixed-seed `search_gumbel` picks the same move and
  produces the same visit distribution with and without batching, within
  the float tolerance a batch-N vs batch-1 GEMM can introduce. Exact
  equality is not assumed: ONNX Runtime may pick a different kernel per
  batch size. The tolerance and the reason go in the test's own comment.
- SPRT at equal time, batched vs not, under ADR 0019's screening stage. The
  expectation is *more simulations in the same time*, so the SPRT is a
  strength check on the speedup, not on a search change.
- `tk-selfplay --stats` reports the simulation/inference time split.

## 5. Step 2 — threads (roadmap 1.1), re-costed after step 1

Not specified in detail here on purpose: what is left to gain is exactly
what step 1's benchmark will show. Two things are already known and should
go into that decision rather than be rediscovered:

- Per-thread `Session` instances are a precondition, not an optional
  refinement. One `Mutex<Session>` caps every design that shares it.
- The candidate axis of §2 is the parallel axis as well, and after step 1
  the descents are already collected as a batch before any of them is
  resolved. What threading adds on top is parallel *descent* and parallel
  *expansion*, which is the 2-6 % of the time that is not inside the
  network — unless per-thread sessions also let several batches run at
  once.

If step 1's measurement leaves the network below ~50 % of search time, 1.1
is worth its L cost. If the network still dominates, the next lever is a
bigger batch (roadmap 1.3's `m` and `simulations` sweep changes the batch
size directly) or a faster network, not more threads.

## 6. What this plan does not touch

- `MctsSearcher::search` (plain UCT/PUCT) keeps its one-leaf-at-a-time path.
- No Gumbel hyperparameter changes: that is roadmap 1.3, and it must be
  measured against a batched baseline, not before one exists.
- No change to `AzAgent::score`, the arena, or TKP. `Threads=N` through TKP
  is part of step 2, not step 1.
- ADR 0016's decisions stand; step 1 is an implementation change with no
  behavioural decision to record beyond an addendum noting the batch axis
  and the float-tolerance caveat of §4.4.

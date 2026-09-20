# Plan: search speed for `az` (roadmap items 1.1 and 1.2)

Step 1, batched inference (roadmap 1.2), is **done**: implemented,
reviewed, measured (+59.6 Elo [+39.1, +80.6] at `movetime=100`) and
merged. Record: ADR 0016 addendum 2026-09-20 ("batched inference in
`search_gumbel`"), `experiments/log/2026-09-20-roadmap-1.2-closing-batched-inference.md`,
`benches/RESULTS.md`. §2 and §4 below are that step's design and closing
criteria, unchanged since code across `tk-search`, `tk-agents` and
`bins/tk-selfplay` cites them by section number.

Step 2, threads (roadmap 1.1), is demoted then re-costed as **roadmap
4.3**, after in-process inference (2.1) removes the shared
`Mutex<Session>`. §5 below is that item's design and is the only
still-live part of this plan.

---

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

## 3. Why 1.2 went first

Decided and executed: both designs need the same leaf collection (§2), so
1.2 cost no second redesign, and threads on top of the old code would have
serialised on `PolicyValueNet`'s single `Mutex<Session>` anyway. Order
does not need to be reargued; §5 picks up where 1.2 left off.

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

# Time management: what the engine does today, and what to try next

Written 2026-09-19 after `Priapo`'s first live game on PlayStrategy
(`gwb76iHJ`, 300+2, won by resignation), where a single move cost 16 s.
This is a **plan, not a change**: nothing in the engine has been touched.

**Current status (2026-09-19, later the same day).** Only step 0 of §4 is
being carried out, and the rest is parked by Gonza's decision. Step 0 runs
at `clock=60000+600` alone; the `clock=300000+2000` control is deliberately
left unmeasured, because it costs ~5 h of machine time to refine the same
one-line decision (which manager is the default). Steps 1-3 sit below the
batched-inference work in `docs/roadmap.md` §6, for three reasons recorded
there: the engine wins its current matches by +350 to +707 Elo, where clock
policy cannot change a result; the safety case is closed with zero time
forfeits in 2200 games; and the "stop early when decided" idea of step 2 —
which is where Leela and KataGo get their extra Elo — was already measured
here and failed (`early_stop_rounds=3`, H0, −11.4 Elo [−34.4, +11.5]),
plausibly because `search_gumbel` is sequential halving and a cut round is
exactly the one that could still flip the winner. §4 below is left as
written; it is the analysis that led here, not a to-do list.

## 1. Why 16 seconds — the policy, confirmed from the live log

The engine is not misbehaving. It is doing exactly what it is told.

`bins/tk-engine` serves TKP through `tk_protocol::server`, whose default
time manager is **`clock_budget_trivial`**:

```
budget = remaining / 20 + increment / 2      (floor 1 ms, 30 ms safety margin)
```

The bot subtracts its own latency margin first (`--latency-ms`, 500 ms by
default) before handing `wtime`/`btime` to the engine
(`Game._bestmove`, `python/playstrategy-bot/bot.py`).

This predicts the live game to the millisecond:

| Ply | Clock left (implied) | Predicted | Observed |
| --- | --- | --- | --- |
| 5 | ~303.5 s | 16 175 ms | 16 140 ms |
| 27 | ~181.0 s | 10 052 ms | 10 049 ms |

So: **16 s is 1/20 of a 304 s clock, plus half the increment.** Nothing to
fix at that level.

## 2. The shape this produces, and why it is already safe

Each move leaves `r_next = 0.95·r + inc/2`, so the clock converges to a
fixed point at `r* = 10·inc` — 20 s with a 2 s increment — where the budget
settles at exactly `inc`. The observed per-move decay in the live game was a
near-constant ×0.96, all the way from 16.1 s down to 6.4 s by ply 51.

**This matters for the idea in the request.** The proposal — think more
early, then think less as the clock runs down — is *already what happens*.
The curve is monotonically decreasing and self-stabilising: it can never
flag, because it converges to spending the increment with 20 s still in
hand. There is no "under a minute" cliff to add, and adding one would
introduce a discontinuity and a new failure mode in exchange for behaviour
the policy already has.

So the interesting question is not *decay or no decay*. It is **whether the
front-loading is the right size, and whether time should respond to the
position at all** — today it responds only to the clock.

## 3. The three real problems

### 3.1 The constant 20 is mis-calibrated for this game

`remaining / 20` asserts "20 moves left for me" at every point of every
game. This project's own calibration says otherwise: fit on ~600
`greedy-eval` self-play games per rule set (`MOVES_LEFT_*` in
`crates/tk-protocol/src/message.rs`), a nearly full board has **~40** moves
left for the side to move, and the curve plateaus there.

At ply 5 the engine therefore spends roughly **twice** what a moves-left
estimate would allow. It is not dangerous — the policy is proportional, so
over-spending early just shifts the curve down — but it is misallocation.

### 3.2 The policy is blind to the position — the biggest observed waste

From ply 25 to ply 51 of the live game the root score sat at ~16 160 and
did not move: 14 consecutive moves in a position that was already decided,
each costing between 6 and 10 s. That is on the order of **110 s of a 300 s
clock spent on a game that was already won.**

Nothing in `clock_budget_trivial` can see this. It is the cheapest real win
available, and it is a *position* signal, not a clock signal.

### 3.3 The one measurement we have does not cover the case we care about

There is already an adaptive manager (`clock_budget`, ADR 0017 D5) that
estimates moves left from stones on board. It was measured head-to-head
against the trivial one, same agent both sides, and **did not
distinguish itself**: −2,2 Elo [−23,0, +18,6], 400 pairs, no SPRT decision.
That is why the trivial one is the default again.

**But that SPRT ran at `clock=8000+80`.** Priapo plays `300000+2000` — a
base 37× longer and an increment 25× longer. At 8 s total the budget is
~440 ms per move and the entire question of curve shape barely exists:
there is no room for front-loading to help or hurt. The null result is
real, and it is also **measured where the effect cannot show**. It does not
tell us the adaptive manager is no better at 300+2; it tells us we do not
know.

This is the single most important thing to fix before writing any new
policy.

## 4. Plan, cheapest first

### Step 0 — Re-measure what already exists, at a realistic control (blocking)

Before writing a line of new policy: re-run Adaptive vs Trivial by SPRT at
the controls we actually play — `clock=300000+2000`, plus a mid-point such
as `clock=60000+600` to see whether any effect is monotonic in the control.
Same agent on both sides, per ADR 0019 (cheap screening by SPRT, decision
at fixed N).

Cost: machine time only, **zero code**. If Adaptive wins at long controls,
the question is already answered by code that is written, calibrated and
reachable by name (`ClockManager::Adaptive`).

Depends on the per-colour time/node instrumentation currently in flight, so
the result is attributable per side rather than per match.

### Step 1 — Stop thinking in decided positions

Cut the budget hard (towards `inc`) when the root value has been saturated
for K consecutive moves *and* the best move is stable.

Two cautions that have to be respected, not waved through:

- `AzAgent::score` reflects the **game result**, not a stone margin
  (`CLAUDE.md` gotcha). "Saturated" has to be defined in that score's own
  units; treating it as centipawns would be wrong.
- Cutting thinking in "won" positions is a classic way to throw won games
  away. The trigger must require both a wide margin and move stability, and
  it must be measured by SPRT, never assumed.

### Step 2 — Early exit on root dominance in `search_gumbel`

`search_gumbel` runs sequential halving with a fixed `m`. When one root
action already dominates after the first halving round, the rest of the
budget buys nothing. Returning that time to the clock is free strength at
**every** time control.

This is a search change rather than a clock change, which is why it is
listed here: it attacks the same waste from the other side, and it does not
depend on Step 0's outcome.

### Step 3 — Only then, reshape the curve

If Steps 0–2 do not close it: replace the constant 20 with the moves-left
estimator, capped and blended, and **re-fit its calibration on `az`
self-play** rather than `greedy-eval` self-play. The existing fit comes from
a much weaker agent, whose game lengths need not match the champion's.

## 5. What not to do

- **Do not add an "under a minute" threshold.** The policy already converges
  to the increment; a cliff would add a discontinuity without evidence.
- **Do not increase the front-loading.** Ply 5 already spends ~2× what the
  project's own moves-left fit would justify.
- **Do not change the default without an SPRT at the control it targets.**
  That is precisely the mistake §3.3 is about, and it has already cost one
  inconclusive measurement.

## 6. Side observation worth keeping

Node throughput in the live game swung between 13 101 and 32 503 nps for
comparable budgets. Wall-clock budgets therefore buy very different amounts
of search depending on what else the machine is doing — which is the same
asymmetry the +62 Elo anomaly investigation is chasing
(`experiments/log/2026-09-17-phase6-step1-tkp-engine-vs-inprocess.md`
§"The sign anomaly"). Any time-management SPRT
must run on a machine verified idle, or it will measure contention instead
of policy.

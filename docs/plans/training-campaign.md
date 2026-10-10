# Plan: the next training campaign (roadmap §3, formerly item 1.4)

**Status 2026-10-10: history.** Every sub-item here is closed or parked, and the champion is `fb311c-gen20` (roadmap §3, `experiments/log/2026-10-09-champion-fb311c-gen20.md`). The text below describes the 2026-09-20 situation (237-wide input, `ort`) and is not current.

Written 2026-09-20. Status and current item numbers: `docs/roadmap.md` §3
(3.1 value target, 3.2 record the opening, 3.3 long unattended campaign,
3.4 replay window, 3.5 self-play simulations, 3.6 bigger network); the
order between them is roadmap §10. Item numbers cited in the body below
are the old ones this plan was written under. Items 3.7-3.13 (weight
averaging, move-consequence input features, lockstep GPU self-play,
tablebases in self-play, continuous training, reanalyse, auxiliary
heads), added by the 2026-09-27 model review, live in the roadmap only;
this plan was not extended to cover them.

The then champion `v34-gen60` (same 237→256→256 architecture as `az-p7-gen6`,
129,547 parameters) is a perceptron with three heads.

---

## 2. Technical detail behind the sub-items

**(a) PyTorch↔`ort` numerical equivalence test.** Precondition shared with
roadmap 2.1; not done. Phase 4 has the analogous fixture for NNUE
(`crates/tk-nnue/tests/correspondence.rs`, 300 real cases from PyTorch);
Phase 5 never built the equivalent for this network (ADR 0016's
2026-09-18 addendum §2).

**(d) Mixing search value into the value target.** `train_az.py`'s value
target is `(1 - w_result)·margin_normalized + w_result·target_result`
with `w_result = 1.0` adopted, i.e. pure game outcome; the `.tksp` v2
`root_value` field is written by self-play and no line of `train_az.py`
reads it. Phase 4 learned this lesson once already in the opposite
direction — ADR 0015's `w_result` history is the record of it.

## 5. What this plan does not decide

- The self-play visit count per move, which trades label quality against
  games per hour (roadmap 3.5). KataGo uses 600 visits with playout-cap
  randomization; this project uses 32 simulations with the anytime
  schedule. Those are not comparable numbers, and the gap is large enough
  that it deserves its own measurement rather than a guess.
- Whether to adopt KataGo's approach to decided positions in self-play —
  keep playing with reduced visits and a 0.1 training weight, rather than
  resigning, because cutting biases the data (the network never sees won
  endgames). That is roadmap §9's territory (former item 1.9) and needs
  the per-move evaluations that are not recorded yet.

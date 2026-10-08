---
name: close-roadmap-item
description: Checklist to close an item of docs/roadmap.md once its work is built, verified and measured - update the roadmap, ADR addendum, docs/architecture.md, CLAUDE.md gotchas and experiments/ELO.md, delete what the change superseded, review, commit, open the PR and merge it once CI is green. Use when an item's evidence exists and the closing has to be documented before picking the next one.
---

Closing an item touches several files at once and it is easy to leave one half done. Before writing anything, confirm the evidence exists as a number, verdict or green run, not as "it should work":

- A claim about **search quality**: ADR 0019 stage 2 at fixed nodes, without `--sprt`, in a dated `experiments/log/` file, indexed from `experiments/ELO.md`.
- A claim about **speed**: before/after in `benches/RESULTS.md`, and the equal-time SPRT only if the item promised Elo.
- A claim about **strength under a clock**: fixed-N run at that control in a dated `experiments/log/` file, indexed from `experiments/ELO.md`.
- Anything else: `verifier` reports fmt, clippy, tests, `cargo doc` and pytest green.

If the evidence is missing, the item does not close: either the gap is written into the roadmap entry as explicit remaining work, or the work continues.

With the evidence in hand, delegate the writing to `docs-writer` with a closed spec covering these points (the coordinator writes them itself only when the change is a trivial one-liner):

1. **`docs/roadmap.md`**: the roadmap lists pending work only. Remove the entry, or mark it `— **done** (date)` with two to five lines saying what was decided and where the record lives, as the other done items there do. Update §10 (order) if the closing changes what comes next, and §7 if something is now waiting on Gonza.
2. **ADR**: if the item taught something that contradicts or qualifies an existing decision, a dated addendum on that ADR, never a rewrite. If the item took a design decision no ADR covers, that is a new ADR plus a line in `docs/adr/index.md`.
3. **`docs/architecture.md`**: if a crate's responsibility, contract or flags changed.
4. **`CLAUDE.md`**: only if the next session would get something wrong without a line in "Gotchas"; keep it a map, not a log.
5. **`experiments/log/` and `experiments/ELO.md`**: the dated log with the full figures and the index line in `ELO.md`, written by `experiment-runner`, not by `docs-writer`. Check the index mark (`[current]` / `[superseded by …]`) and that the one-screen ladder changed only if a stage-2 decision changed it.
6. **Deletion** (ADR 0021 D7): whatever the change superseded — old variant, flag, second implementation, the option that was measured and lost — is gone from the tree in this same commit. `rg` for the old name to confirm.

Then `reviewer` over the whole diff, code and docs. On "ready to commit": one commit in Spanish conventional style (`docs:` if only documentation moved, otherwise the type of the main change), push the branch and open a PR (not a draft). **Merge it yourself, without asking Gonza**, with `gh pr merge <N> --auto --merge`, which lands it once the required checks pass: bring `main` into the branch first and re-run the tests if anything conflicted, merge through the PR (never push to `main`), then remove the worktree and the branch.

Do not touch the item's code during this process: if the review of the closing turns up an unmet criterion or a real gap, that sends the work back to implementation, not to softer documentation.

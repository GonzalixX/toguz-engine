# ADR 0021 — Documentation and repository conventions

- **Status:** Accepted
- **Date:** 2026-09-19
- **Phase:** post-7 / repository health

## Current status (2026-09-20)

D1-D6 stand. The 2026-09-20 addendum adds D7: no backward compatibility
in the code — a superseding change deletes the old path in the same
commit, with two exceptions only, on-disk formats
(`.tkb`/`.tkds`/`.tbz`) and TKP. D7 names two pre-existing exceptions
still pending a decision, not yet deleted: `ClockManager::Adaptive`
(now implemented in `crates/tk-clock`, re-exported by `crates/tk-arena`,
ADR 0017's 2026-09-20 addendum) and `EarlyStopHeuristic` (now in
`crates/tk-search/src/mcts/`, not the `mcts.rs` file the addendum
names — ADR 0016's 2026-09-20 addendum split it into a module
directory). Both are tracked in `docs/roadmap.md` §8.2; the "roadmap
item 1.6" D7's own text cites for the `Adaptive`/time-manager
entanglement is now 4.5, per the roadmap's own renumbering map (§10).

## Context

Eight phases (0-7) are closed. `docs/roadmap.md` (the roadmap for
strengthening `az`) had accumulated six repository-convention decisions that
were made in passing while writing that file, never in an ADR: they only
existed in its git history, one commit apiece, with no permanent home. None
of them touches game rules, the engine's public contracts, or anything the
brief §1 reserves for discussion with Gonza first — they are conventions
about how the repository and its documentation are organized,
which is exactly the kind of decision an ADR is for, and no existing ADR
covers this ground. This ADR gives all six a permanent home in one place
instead of leaving them scattered across roadmap commits.

## Options considered

- **Addendum to an existing ADR.** Rejected: none of ADR 0001-0020 is about
  documentation or repository conventions; forcing these six decisions into
  one of them (e.g. ADR 0013, which happens to touch `docs/cli.md`) would
  misattribute the decision to a phase it has nothing to do with.
- **A new ADR.** Chosen, for the reason above: this is its own class of
  decision, with its own rationale, independent of any single phase's
  technical work.

## Decision

- **D1 — Documentation moves to English from now on; a document is never
  split across two languages.** Every new document is written in English.
  Existing Spanish-language documents migrate one at a time (tracked as the
  roadmap's documentation-migration item, `docs/roadmap.md` §4.1), each
  migration a single commit that does `git mv` and translates in the same
  step, so history stays attached to content. At no point do two copies of
  the same document coexist in different languages, even mid-migration:
  either the old Spanish file is the source of truth, or the new English
  file is, never both at once. Code and doc comments across the whole
  workspace were already in English before this ADR and are unaffected.
- **D2 — File names move to English going forward.** New files get English
  names from the start. The concrete list of pending renames for existing
  files lives in the roadmap, not here (`docs/roadmap.md` §4.1), so it
  can be checked off incrementally without reopening this ADR.
- **D3 — `.claude/` stays published as-is, including the commit-author
  hook.** The agent-configuration directory is version-controlled and
  published in full; nothing in it is trimmed, redacted, or treated as
  repository-internal-only before publishing.
- **D4 — `.onnx`/`.safetensors` model weights stay committed to git.**
  Revisiting GitHub Releases or Git LFS for them is deferred until a
  training campaign is about to add meaningfully more permanent weight than
  today's. As of this ADR, `experiments/nets/kazakh/` — the only directory
  that carries versioned weights, `datasets` and tablebases stay out of git
  entirely — is on the order of 30 MB total, with individual `.onnx` files
  around 500 KB each; git as a distribution mechanism is not yet a
  practical burden at this scale. This is the concrete threshold against
  which "meaningfully more" should be judged the next time this decision is
  revisited.
- **D5 — ADRs may carry a concise "Current status" section near the top.**
  ADR 0014 set the precedent: a short, dated summary of where a long-lived,
  multi-addendum decision currently stands, placed right under the header so
  a reader does not have to walk the whole addendum history to find out.
  This does not change how addenda work: they are still dated, still
  appended at the end, and an ADR's body is still never rewritten to reflect
  new information — "Current status" is an optional convenience section, not
  a replacement for that discipline.
- **D6 — No outreach to sports federations for rules clarification; public
  regulations are looked up online instead.** Training and measurement
  target the `kazakh` ruleset only, matching `experiments/nets/kazakh/` and
  the champion agent's tablebases and opening book. `Ruleset::kyrgyz()`
  remains available in `tk-core` for perft and tests — it is a real,
  already-implemented ruleset — but is not a target for selfplay, training,
  or measurement campaigns.

## Consequences

- `docs/roadmap.md` no longer needs to carry these six decisions as a
  pending item; the item that listed them is removed now that this ADR
  exists, since the roadmap only lists what remains to be done, not what has
  already been decided.
- ADR 0002 gets a dated addendum pointing here for D6: the ruleset stays a
  runtime parameter (ADR 0002's own decision is untouched), but the single
  training and measurement target is `kazakh`.
- `CLAUDE.md`'s work-rules section is updated to state the language rule
  from D1 instead of the "documentación en español" rule it superseded, and
  to note that the migration of pre-existing documents is in progress, not
  finished.
- Any future decision to move `.onnx`/`.safetensors` off git (D4) or to
  reach out to a federation (D6) is a new decision, not a silent reversal of
  this one — it gets its own addendum here or, if it is substantial enough,
  its own ADR.

## Addendum (2026-09-20) — D7: no backward compatibility in the code

Gonza's decision, 2026-09-20. **When a change supersedes something, the old
thing is deleted in the same commit.** No deprecated variants, no
compatibility flags, no two implementations of the same idea living side by
side, no dead code kept "just in case". Only the best version stays.

This extends to measured failures. An option that was implemented,
measured, and did not win is not kept as a selectable alternative: it is
deleted. Its record survives where records belong — the ADR that decided
it and the row in `experiments/ELO.md` that measured it — not as a branch
in the tree that every future reader has to evaluate and every future
refactor has to carry.

**Rationale.** This is a single-author research engine with no downstream
consumers of its Rust API. Every compatibility shim costs reading time
forever and buys nothing, and a second path that nobody exercises is a
second path that silently rots — the roadmap's own 2.1 anomaly cost days of
measurement partly because two construction paths existed where one would
have done, and `crates/tk-agents/src/spec.rs` carries a comment warning
against exactly that.

**The two exceptions, and they are the only ones.**

- **On-disk formats** (`.tkb`, `.tkds`, `.tbz`). Data already generated is
  expensive to recreate: `kazakh` `s = 0..7` is 5.75 GiB of retrograde
  analysis, gitignored, machine-days to regenerate. Breaking one of these
  formats is a decision to take deliberately, not a consequence of a
  refactor.
- **TKP.** It talks to programs this project does not control.

Everywhere else, deleting is the default and keeping needs the argument.

**What this makes due now.** Two things in the tree are exactly what D7
describes — implemented, measured, not adopted, kept as selectable:

- `ClockManager::Adaptive` (`crates/tk-arena/src/referee.rs`), measured
  twice against the trivial manager and never distinguishing itself
  (−2.2 Elo at `clock=8000+80`, +8.7 at `clock=60000+600`, neither
  decided).
- `EarlyStopHeuristic` (`crates/tk-search/src/mcts.rs`), off by default
  since it measured H0 (−11.4 Elo).

Neither is deleted by this addendum. Both are named here so the decision is
taken explicitly rather than by neglect, and it is filed in
`docs/roadmap.md` — the `Adaptive` case in particular is entangled with
roadmap item 1.6, which is parked rather than closed.

## Addendum (2026-09-20, second) — the agent configuration is a document too, and it had drifted

Audit of `CLAUDE.md`, `.claude/agents/`, `.claude/skills/` and
`.claude/settings.json` against what the ADRs of 2026-09-19/20 decided.
Four kinds of drift, all fixed in one commit; none of them changes a
decision, they bring the instructions in line with decisions already taken.

- **Stale invariants.** `reviewer`, `test-writer` and `bug-hunter` still
  described the identical-games invariant at 1 and `T` arena threads
  without saying that it still holds today: ADR 0010's 2026-09-20 addendum
  gives it up *for* the shared evaluation queue, which is roadmap 1.8 and
  not built yet. The instructions now say both halves: exact reproduction
  is required until the queue lands, statistical after. `experiment-runner` did not know
  ADR 0019's protocol (screening at fixed nodes, decision at fixed N, seeds
  `2^20·K`, idle machine checked by load); `perf-optimizer` measured "games
  per second", which the same ADR's addenda declare invalid. Every agent
  cited "the current phase plan" when no phase is open.
- **Language.** `CLAUDE.md` and every agent were in Spanish, against D1.
  Migrated in this commit; commit messages stay in Spanish, as D1 says.
- **Dead workflow.** The `cerrar-fase` skill closed phases; there are none.
  Replaced (D7: deleted, not kept beside) by `close-roadmap-item`, whose
  checklist is the one the roadmap actually needs.
- **Autonomy.** `CLAUDE.md` gained a "How work flows" section — the unit of
  work from picking a roadmap item to pushing a branch — so a session can run
  the loop without being told each step. A `training-runner` agent covers the
  self-play → train → gate round of roadmap item 1.4, the one long-running
  workflow that had no executor. `settings.json` gained an allowlist for the
  verification commands (`cargo`, `uv run`, `rg`, read-only `git`), a deny
  list for the irreversible ones (`git push origin main`, force pushes,
  `reset --hard`, `clean`). A `PostToolUse` hook running `cargo fmt` after
  every `.rs` edit was tried and dropped in review: it rewrites the file the
  agent just edited, so the next edit fails on a stale read. `implementer`
  and `test-writer` run `cargo fmt` before finishing and CI checks it. D3 is
  unchanged: all of it stays published.

The branch rule this codifies — work happens on a worktree branch, pushed
with a draft PR, and `main` is Gonza's to merge — was already how the
background jobs of 2026-09-19/20 operated; it is written down now so it is
a rule and not a habit.

## Addendum (2026-10-14) — D7 exception: `ClockManager::Adaptive` is kept

Gonza, 2026-10-14: `ClockManager::Adaptive` stays in the code on purpose, because it may be useful to return to. It is
an explicit exception to D7 (no variant that was measured and not adopted). It is not on the deletion list of
`docs/roadmap.md` §8.2. `EarlyStopHeuristic` is not covered by this exception.

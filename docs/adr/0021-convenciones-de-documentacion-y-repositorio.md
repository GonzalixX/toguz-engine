# ADR 0021 — Documentation and repository conventions

- **Status:** Accepted
- **Date:** 2026-09-19
- **Phase:** post-7 / repository health

## Context

Eight phases (0-7) are closed. `docs/hoja-de-ruta.md` (the roadmap for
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
  roadmap's documentation-migration item, `docs/hoja-de-ruta.md` §4.1), each
  migration a single commit that does `git mv` and translates in the same
  step, so history stays attached to content. At no point do two copies of
  the same document coexist in different languages, even mid-migration:
  either the old Spanish file is the source of truth, or the new English
  file is, never both at once. Code and doc comments across the whole
  workspace were already in English before this ADR and are unaffected.
- **D2 — File names move to English going forward.** New files get English
  names from the start. The concrete list of pending renames for existing
  files lives in the roadmap, not here (`docs/hoja-de-ruta.md` §4.1), so it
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

- `docs/hoja-de-ruta.md` no longer needs to carry these six decisions as a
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

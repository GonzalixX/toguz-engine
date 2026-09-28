# Open questions about the rules

Each entry: what is unclear, what source motivates it, how it is
implemented now (configuration option and default value), and what is
needed to close it. When it is closed, the entry is left with status
**Closed** and the resolution; it is not deleted.

| Id | Status | Topic | Configuration option | Default value |
| --- | --- | --- | --- | --- |
| Q1 | Open, external evidence in favor of the default value (2026-09-19) | Is the conversion into a tuzdik mandatory or optional? | `Ruleset::tuzdik_mandatory` | `true` |
| Q2 | Open, empirically supported by perft 1–11 and by external evidence (2026-09-19) | Do the 3 stones that trigger the tuzdik pass to the kazan at that moment? | `Ruleset::tuzdik_captures_on_creation` | `true` |
| Q3 | Closed for Phase 2 (ADR 0012) | Score when the threshold is reached: are the stones on the board distributed? | (none in the core; it affects evaluation) | kazans as they stand |
| Q4 | Open, weak structural evidence in favor of the current order (2026-09-19) | Order between the win threshold and atsyrau in the same move | (none) | threshold first |
| Q5 | Closed for the repetition half by ADR 0023 (2026-09-27); the ply-limit backstop stays open | Repetitions and cycles: is there a draw rule? Is there a ply limit? | `Ruleset::max_plies`, `Ruleset::repetition_draw` | `500`, `true` |
| Q6 | Open, counter-evidence to Wikipedia's premise reinforces the default value (2026-09-19); of minor interest, the project trains only on `kazakh` | Kyrgyz difference "when capturing, one stone remains" | `Ruleset::capture_leaves_one` | `false` |
| Q7 | Open | Can a tuzdik be created if the pit had 2 and the last stone leaves it at 3 after a full lap (≥ 18 stones)? | (none; treated the same) | yes, the final state counts |
| Q8 | Open | Restriction "ninth pit" in reduced variants: is it the "last pit" (7 in kozdatu)? | `Ruleset::forbid_last_pit_tuzdik` | `true`, applied to the last pit of the row |
| Q9 | Open | Loss on time: "the stones not yet captured are awarded to the opponent" — all the ones on the board or only the player's own? | (arena, Phase 1) | all the ones on the board to the opponent |

## Q1 — Mandatory or optional tuzdik conversion

- **Source:** brief §2.1 (`[VERIFICAR]`). Secondary sources do not
  clarify it.
- **Implementation:** `tuzdik_mandatory = true`. With `false`,
  `legal_moves` generates two moves (with and without tuzdik) when the
  condition is met (ADR 0006).
- **To close it:** official rulebook from the Kazakh or Kyrgyz
  federation.
- **Addendum (2026-09-19, web research, no contact with federations —
  `rules-researcher`):** the English rulebook published by Mind Sports
  Olympiad (`Rules-toguz-en-official.pdf`, §1.4.1) says "a player making
  a move must declare (take) his 'tuzdyk' on this 'otau'", i.e.
  mandatory; the Kyrgyz diaspora club toguzkorgool.com agrees for the
  Kyrgyz tradition ("del «tuz» no se puede rechazar"). Weak
  counter-evidence at toguzkumalak.com, which self-declares no official
  affiliation with any federation. No source is the primary text of the
  WTF or of the Kyrgyz federation, so the question **remains Open**, but
  the evidence now more strongly supports `tuzdik_mandatory = true` as
  the correct default value.

## Q2 — Capture of the 3 stones when creating the tuzdik

- **Source:** the brief says "all the stones that land in a tuzdik pass
  to its owner's kazan" but does not say what happens to the 3 already
  in the pit at the moment of conversion. The usual description of the
  game (English Wikipedia, mancala.fandom) indicates that those 3 stones
  go to the new owner's kazan immediately.
- **Implementation:** `tuzdik_captures_on_creation = true` (the 3 stones
  are captured on creation). This is an extra field beyond the brief's
  contract; added because it affects stone accounting and, therefore,
  deep perft.
- **To close it:** Shambayev's perft counts 5–11 are sensitive to this
  and will give the empirical answer; afterwards confirm with the
  official rulebook.
- **Addendum (2026-09-13):** with `tuzdik_captures_on_creation = false`
  the 3 stones (or however many, with a different
  `tuzdik_target_count`) stay in the pit forever, because no one can sow
  from another player's tuzdik and a tuzdik never empties by itself.
  Convention adopted for when that pit must be distributed in a later
  sweep (atsyrau, inside or outside `make_move`, and `max_plies`
  adjudication): those stones always go to **their owner** (whoever
  created the tuzdik), never to whoever sweeps or to the owner of the
  row where they physically sit. Test case:
  `tuzdik_captures_on_creation = false`, `pits[0] = 1`, `pits[2] = 3`
  with Black's tuzdik in that pit (`tuzdik = [0, 3]`), Black's row
  empty, kazans `[79, 79]`; White plays pit 1 → White 80, Black 82 (the
  3 stones of the tuzdik, which belongs to Black, go to Black even
  though White is the one sweeping). See
  `rules.rs::atsyrau_credits_stuck_tuzdik_stones_to_their_owner` and the
  addendum to ADR 0005.
- **Addendum (2026-09-19, web research, no contact — `rules-researcher`):**
  two tertiary sources agree with the current default value:
  toguzkorgool.com describes the 3 stones being taken at the moment of
  conversion, and toguzkumalak.com explicitly says "las 3 piedras
  resultantes son capturadas y reemplazadas en el kazan del jugador"
  immediately. This reinforces `tuzdik_captures_on_creation = true`
  without formally closing it (they are still not primary federation
  text).

## Q3 — Score when the threshold is reached

- **Source:** the test "4 games end 88:10" (88 + 10 = 98 ≠ 162) implies
  that the recorded score is the kazans at the moment 82 is reached,
  without adjudicating the remaining stones.
- **Implementation:** the core records kazans as they stand (ADR 0005).
  No option.
- **Resolution (2026-09-13, ADR 0012):** the search evaluates a terminal
  position reached by threshold with the core's `Outcome::margin`, i.e.
  kazans as they stand, **without** distributing the stones left on the
  board. This is the score the arena records and over which Elo is
  measured. Phase 3 may reopen it if the endgame tablebases need to
  separate score and position.
- **Closed for endgame tablebases (2026-09-14, ADR 0014 D2):** the key
  for a position within a layer separates score (kazans) from position
  (pits + side to move), as in Awari; the stored value is a relative
  margin, not the absolute score. This does not reopen or contradict the
  resolution from 2026-09-13 (which still governs evaluation in Phase
  2's classical search), it only adds a convention of its own for
  retrograde analysis.

## Q4 — Threshold / atsyrau order

- **Source:** not described. It only matters if a move reaches the
  threshold and at the same time leaves the opponent without stones.
- **Implementation:** the threshold is checked first; if the game has
  ended, the remaining stones are not collected (ADR 0005).
- **To close it:** Shambayev's perft/statistics (the scores of the
  1,391 short games) and official rulebook.
- **Addendum (2026-09-13):** none of the 1,391 short games (perft with
  histograms up to ply 11, ADR 0007) end by atsyrau; all 1,391 end by
  threshold. The question remains open and untested: there is, so far,
  no real case where threshold and atsyrau compete in the same move.
- **Addendum (2026-09-19, web research, no contact — `rules-researcher`):**
  the Mind Sports Olympiad rulebook structures the threshold (§1.5.1,
  "more than 81 kumalaks") before atsyrau (§1.5.3, "in other cases the
  game continues until..."), which suggests, from the very structure of
  the text, that the threshold governs first, matching the
  implementation. This is an inference from structure, not an explicit
  rule for the case of a simultaneous tie: **there is still no
  conclusive evidence** for that exact case.

## Q5 — Repetitions, cycles and ply limit

- **Source:** brief §2.1 (`[VERIFICAR]`). Theoretical cycles are known
  to exist; in Awari they had to be handled explicitly in retrograde
  analysis.
- **Implementation:** `max_plies = 500`; when it is reached, each player
  receives the stones of their row and they are compared.
  `Game::repetition_count()` exists for diagnostics, with no effect on
  the result.
- **To close it:** official rulebook. Candidates: draw by threefold
  repetition (as in chess) or adjudication by the arbiter.
- **Note (2026-09-14, ADR 0014 D4):** Phase 3 adopted, de facto and
  only for retrograde analysis (endgame tablebases), the convention "a
  cycle with no forced escape for either side is worth `0` (a draw)".
  This **does not** close the question for the rules of the actual game
  (there is no repetition draw rule in the played game), it only
  resolves it within the retrograde analysis algorithm itself, where a
  convention is needed for the fixed point to converge.
- **Addendum (2026-09-19, web research, no contact — `rules-researcher`),
  finding for Gonza to decide:** two independent sources describe a
  draw rule by **threefold repetition on a player's claim** (not
  automatic, as in chess): Mind Sports Olympiad §1.5.5 ("the game may be
  drawn if any identical position has appeared on the board at least
  three times and one of the players declares that the game must be
  drawn") and toguzkumalak.com, which mentions the same condition among
  its causes for a draw. This contradicts the premise under which this
  question was opened ("there is no repetition draw rule in the played
  game") with secondary/tertiary evidence, not primary evidence from the
  WTF or the Kyrgyz federation. **No change has been implemented:**
  `max_plies = 500` still has no repetition rule, and this question
  remains open by design (CLAUDE.md: "a genuine rules question goes to
  `docs/rules-open-questions.md`, it is never resolved unilaterally").
  It remains for Gonza to decide whether it is worth implementing (it
  would affect the search, the arena, and potentially the endgame
  tablebases) or whether to wait for a primary source before touching
  code.
- **Addendum (2026-09-27, closed by ADR 0023):** Gonza decided the
  repetition half of this question ("use the rules of the game; if they
  are not clear, the most universal or widespread form, or one that
  allows playing both ways without harming training or the final
  model"). A game is now drawn automatically on the third occurrence of
  the same Zobrist key (`Ruleset::repetition_draw`, `true` by default;
  `false` reproduces the pre-ADR-0023 behaviour exactly, for opponents
  or servers that do not apply the rule, e.g. PlayStrategy). See ADR
  0023 for the full decision, including the search-side heuristic
  (`tk_search::repetition::KeyStack`) and the MCTS-Solver interaction.
  The ply-limit backstop (`max_plies = 500`) stays as-is and this
  question stays open for it.

## Q6 — Kyrgyz rule "one stone remains"

- **Source:** English Wikipedia, article *Toguz korgool*. The brief
  suspects a mistranslation of the sowing rule.
- **Implementation:** `Ruleset::kyrgyz()` is identical to `kazakh()`
  with `capture_leaves_one = false`. If set to `true`, a capture leaves
  one stone in the pit and takes the rest.
- **To close it:** official rulebook of the Kyrgyzstan Toguz Korgool
  Federation (worldnomadgames.org, toguzkorgool.com).
- **Addendum (2026-09-19, web research, no contact — `rules-researcher`):**
  reasonable counter-evidence to Wikipedia's premise. The English
  Wikipedia article contradicts itself (the summary says "one stone
  remains" but the rules detail in the same article describes the
  capture as taking all the stones, same as in Kazakh); and
  toguzkorgool.com, specifically focused on the Kyrgyz tradition,
  describes the ordinary capture as identical to the Kazakh one, with no
  stone remaining. This reinforces the suspicion already recorded in the
  brief §2.2 (mistranslation/confusion with the sowing rule) and
  supports `capture_leaves_one = false` as correct. **Of minor interest
  from now on:** the project trains and measures only on `kazakh`
  (`docs/roadmap.md` §0), so this question does not block anything as
  long as `Ruleset::kyrgyz()` remains identical to `kazakh()`.

## Q7 — Tuzdik with a full lap

- **Source:** not described. With ≥ 18 stones the sowing passes over the
  same opponent's pit again.
- **Implementation:** only the number of stones in the pit where the
  last stone lands is checked, after the sowing finishes. If it is
  exactly 3 and the pit is eligible, there is a tuzdik.
- **To close it:** official rulebook. Probably irrelevant in practice
  (rarely are there 18+ stones in a pit with the opponent's pits that
  empty).

## Q8 — "Ninth pit" in reduced variants

- **Source:** the rule speaks of the ninth pit because the board has
  nine. For kozdatu (7) and bestemshi (5, no tuzdik) there is no source.
- **Implementation:** `forbid_last_pit_tuzdik` is applied to the last
  pit of the row (`P`), whatever `P` is.
- **To close it:** rulebook for the variants, if one exists. Kozdatu is
  used as an internal test bench, so the convention is enough as long as
  it is consistent.

## Q9 — Adjudication on time

- **Source:** brief §2.1: "the stones not yet captured are awarded to
  the opponent".
- **Implementation:** the arena does **not** distribute the stones on
  the board when time runs out. `crates/tk-arena/src/referee.rs`
  adjudicates the **whole game** to the offending player's opponent
  (`Forfeit::Timeout`, `Game::set_adjudication(winner, ...)`) without
  touching the stone score — it is an adjudication of the result (who
  wins the game), not a distribution of stones as the literal reading of
  the brief suggests.
- **To close it:** official competition rulebook.
- **Addendum (2026-09-19, web research, no contact — `rules-researcher`):**
  no new evidence. No source found (Mind Sports Olympiad §1.5.7 only
  covers tournament points, not stones on the board) specifies what
  happens to the uncaptured stones on losing by time. The current
  implementation (adjudicating the whole game, without distributing
  stones) remains neither confirmed nor contradicted.

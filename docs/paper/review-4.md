# Review 4 (second round, quick check)

Checked against `review-3.md`, `review-3-response.md`, the match log, `AMENDMENT.md` and the registration commit `5f31706`. Line numbers: `draft.md` of 2026-10-15.

## 1. Recommendation: minor revision

The condition of acceptance is met: a registered protocol, the external match played, the result reported with its loss, rule sensitivity and N cut. The input claim, multiplicity, post hoc fit and perft error are fixed. What remains is reporting: the abstract overstates the external result, the early stop is not labelled by §6's own rules, a load deviation is undeclared, the one loss gets an untested causal story, and two reproducibility `TODO`s are open. No new experiment is needed; one cheap re-run would remove a doubt (§4, item 3).

## 2. Review-3 major issues

- **M1 (external match): partly, nearly resolved.** Played under a protocol committed before the games (`5f31706`, 09:54 on 2026-10-14), one pair at a time, no books, legality replay, reported in the abstract (line 12). Four gaps remain. (a) The stop at 25 of 200 pairs is not labelled under §6. (b) Pairs 20 to 25 ran under background load. (c) The replay was done with the Python rules (`python/alphazero-bridge/kazakh_rules.py`, per the log), not with the registered "rules core". (d) Neither the count of rejected moves nor 9Qumalaqv2's perft against Appendix B (M1.5) is stated. See §3.
- **M2 (input ablation): resolved.** The 237 input is defined (line 76), "otherwise equal" and "exceeds" are gone, the claim is scoped to the cold-start regime (lines 12, 20, 332), and the encode + forward benchmark is done (line 574). The move block alone was not ablated. That is now an honest, stated limitation.
- **M3 (multiplicity): resolved.** There are five declared families, null results are given as the effects they exclude (Appendix H), and tree reuse is no longer a survivor. One new wrinkle: Q5 is no longer a fixed-N test (§3, N2).
- **M4 (post hoc fit): resolved.** The fit is called post hoc (line 265, §8), it is out of the abstract, and the clock part is cut to one paragraph. The controls were not run and are listed in §9. That is acceptable.
- **M5 (perft error): resolved.** Line 709 says 9Q's 73 agrees with Appendix B.
- **M6 (reproducibility): partly.** The tagged-build re-run of the input row is done (A:R40: +159.4 against +167.3, within noise), executable hashes are given for some records, and the deleted datasets are stated plainly (line 345). Still open: the public URL and DOI (line 481, `TODO(data)`) and the Table 1 re-run. A:R41 also shows that the external match ran on `target/v1` (`f7f3205`), not on tag `v1.0` (`9b0e98c`), which line 481 names as "the engine described here". Say so in one clause.
- **M7 (length): partly.** Abstract 246 words; main text about 8,200 words of prose against about 7,500. Not blocking; §7.6.1's protocol prose duplicates Appendix M and can go.

## 3. New issues

**N1. Claim strength in the abstract (line 12).** "Against the open-source engine 9Qumalaqv2 at 1,000 ms, the champion scored 49-0-1 in 25 pairs" omits qualifiers the body (lines 296, 300, 340) states: its alpha-beta/NNUE mode with book off, one core each, our terminal rule, stopped at 25 of 200 registered pairs. Suggested: "Against the alpha-beta/NNUE engine of the open-source 9Qumalaqv2 (one core each, no books, 1,000 ms, our rules), the champion scored 49-0-1 in 25 pairs, a match registered at 200 pairs and stopped early."

**N2. The N cut (lines 300, 644; `AMENDMENT.md`).** §6 says "Only fixed-N figures are reported as results" (line 128), and convention (iv) (line 132) lists every exception except this one. Add Q5 to (iv) and label the figure "(stopped early)".

Three further points:
- The text says the cut was decided at "18-0 after 9 pairs" and that the 15 pairs after the cut went 29-0-1. That adds up to 24 pairs, not 25. The amendment explains it: 10 pairs had been played before the resume. Say "decided after 9 pairs, cut applied after 10".
- Give the amendment's own reason (cost, about 13 hours).
- The inference survives the stop. Report the stop-free check explicitly: the 15 post-cut pairs alone are 14 pairs 2-0 and one 1-1, so the sign test 14-0 gives p ≈ 1.2e-4 two-sided, and the Wilson lower bound on those 30 games is about 0.833, that is Elo ≥ about +280. Replace "Elo above +372" (from all 50 games, selected stop, game-level interval that ignores pairing) with this conservative figure, or give both. Then Q5 rests on data the stopping decision did not see.

**N3. Undeclared load deviation (line 300).** The registration says "machine otherwise idle" and §6 requires load below 15 %, yet pairs 20 to 25, including the only loss, ran beside cargo builds (6 of 16 threads). Declare it a deviation next to the N cut; re-running those six openings idle costs about 20 minutes, reported as a check, not a replacement.

**N4. The row-empty sensitivity and the loss (line 300).**
- Sensitivity 1 = 50-0 shows the outcome is rule-insensitive, not the handicap M1.1 asked about: 48 of 50 games reach a row-empty position, so 9Qumalaqv2 searched (and built its tablebase) under a terminal model the referee does not use in nearly every endgame. Say this handicap cannot be quantified from these games.
- Sensitivity 2 is empty by construction. Say "uninformative", not a result.
- The loss gets two untested causal accounts ("the decisive difference is the rule"; the opening "is not balanced for the champion"). The champion lost under its own rules, which its search knows; the −0.46 book value contradicts the suite's |v| ≤ 0.10 selection (cutting against the suite, not explaining the loss) and is invoked for the loss only. Keep the facts (ply 180, 85-77 under their rule, final 57-82); drop "decisive" and the opening argument, or move both to Appendix M with the tension stated.
- "White's third move `78`" is ambiguous: in `43 98 78 34 67 56 78`, White's moves are `43`, `78`, `67`, `78`. Name the ply.

**N5. Legality replay and perft (lines 302, 703 to 705).** The registration says every game is replayed "through our rules core", but the log used the Python rules module. Either replay through `tk-core`, which is trivial, or name the replayer and say it is cross-checked against `tk-core`. State the number of rejected moves; I assume it was zero. M1.5 asked for 9Qumalaqv2's perft against Appendix B. Report it, or say that its engine exposes no perft.

**N6. Time use (line 298).** 9Qumalaqv2 used 451 to 781 ms of 950; the log gives a 60/40 CPU split in our favour. Defensible under `movetime`, but state the split and whether 9Qumalaqv2 has a hard fixed-time command.

**N7. The transitive 9qum comparison (line 707).** The text correctly avoids chaining. But the figure carries information the paper does not draw out: by its own author's note, 9Qumalaqv2 lost 14-2-32 to 9qum.com's weakest level (90 simulations). Two things should be said:
- The W-D-L orientation, and that the note predates commit `a5d3f35` (the note is dated 2026-07-31, the commit is the HEAD of 2026-10-14).
- That the 49-0-1 therefore places the champion above an opponent that is not near the top of the field.

Put this sentence in §7.6.1 or limitation 1. Without it, the abstract's sentence reads as placing the champion in the field more than it does.

**N8. What was registered and what was added later (Appendix M, line 701; §7.6.1, line 294).** Appendix M is introduced as the "Text of Section 7.6.1, fixed before any game was played". The "Cross-version context" paragraph (line 707) is not in the registration commit `5f31706`; it arrived with the result in `a16ec44`. Cite `5f31706` as the registered text and mark later additions. Line 294 still says "This subsection fixes, before any game is played". Change it to the past tense ("fixed before any game was played; registration commit `5f31706`").

**N9. Response document.** `review-3-response.md` §2, M1, row "Fixed N", says "a pilot of 20 pairs at 100 ms", but the registered text and the draft say 10 pairs at 1,000 ms. Correct the response.

**Cross-references.** None broken (Tables 1 to 6, 2b, 4b, Figs. 1 to 3; dropped Figs. 4 and 5 uncited). The other abstract figures match the body.

## 4. Shortest list of changes for acceptance

1. Qualify the abstract's external-match sentence (N1).
2. Label Q5 as stopped early under §6 (iv), reconcile 9, 10, 15 and 25 pairs, give the cost reason, and report the post-cut-only test (14-0 pairs, p ≈ 1.2e-4; Elo ≥ about +280) as the stop-free figure (N2).
3. Declare the load deviation for pairs 20 to 25. Optionally re-run those six openings on an idle machine (N3).
4. Reduce the loss paragraph to facts, and state what sensitivities 1 and 2 cannot show (N4).
5. Replay through `tk-core` (or name the replayer), state the number of rejected moves, and report 9Qumalaqv2's perft or its absence (N5).
6. Add the context sentence from the 9qum note to §7.6.1 or limitation 1 (N7). Separate the registered text from later notes in Appendix M (N8).
7. Close M6: public URL and DOI, the Table 1 re-run on tag `v1.0`, and one clause on the external match running on `target/v1`.

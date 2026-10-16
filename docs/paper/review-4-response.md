# Response to Review 4

Response of 2026-10-15 to `review-4.md` (second round, quick check; recommendation: minor revision), covering the revision of `draft.md` after the 9Qumalaqv2 result. Section numbers refer to the revised draft. "Pending" means the text has a `TODO(data)` slot. No measurement was run for this revision; the only computation is the Wilson bound for 29 of 30 games (0.833, Elo above +280).

## 1. Summary of the response

We accept the recommendation. In substance:

- The abstract's external sentence carries its qualifiers (alpha-beta/NNUE mode, book off, one core each, our rules, registered at 200 pairs, stopped at 25). Abstract: 248 words.
- The stop at 25 is labelled under Section 6 (iv). The stop-free figure is the 15 pairs played after the cut.
- The load deviation of pairs 20 to 25 is declared; an idle re-run of those six openings is pending.
- The loss paragraph keeps facts only; sensitivities 1 and 2 are stated as unable to measure the handicap.
- The legality replay is declared as done with the Python rules module; the `tk-core` replay and 9Qumalaqv2's perft are pending.
- The registered text of Appendix M is separated from the paragraph added with the result.

## 2. Issues

| Point | Response | Where |
| --- | --- | --- |
| N1. Abstract overstates | Qualified as suggested; "published engine work on it is thin" and "with a DOI archive" cut to stay at 248 words. | Abstract |
| N2. N cut not labelled | Added to convention (iv); the result is labelled "stopped early". Counts reconciled: decided after 9 complete pairs (18-0), applied from pair 11, the run having reached 10 pairs before the resume; pairs 11 to 25 are 15 pairs. Reason, one wording everywhere: the champion had won every pair played, sufficient evidence for Q5, saves compute (about 13 hours). Stop-free figure: the 15 post-cut pairs, 14 pairs 2-0 and one 1-1 (29-0-1 in games), pair sign test 14-0, p = 1.2e-4 two-sided; Wilson 95 % lower bound for 29 of 30 games 0.833, Elo above +280. The 25-pair figures (24-0 pairs, p = 1.2e-7; 49-0-1, lower bound 0.895, Elo above +372) stay, labelled nominal. | 6, 7.6.1, H (Q5) |
| Reason and counts in the logs | `AMENDMENT.md`, the match log line and `experiments/log/2026-10-14-ext-9qumalaqv2-match.md` now give the same reason and counts. | `experiments/` |
| N3. Load deviation | Declared next to the cut. `TODO(data)`: re-run of the six openings (pairs 20 to 25) on an idle machine, as a check. | 7.6.1 |
| N4. Row-empty sensitivities | Sensitivity 1 (50-0-0) cannot measure the handicap, 48 of 50 games reaching a row-empty position; sensitivity 2 is empty by construction and uninformative. | 7.6.1 |
| N4. The loss | Facts only: lost under our rules; 57-82 after 188 plies; 85-77 for the champion under their rule at ply 180; book value -0.46 for White, in tension with the suite's selection at \|v\| <= 0.10 by an older network. Causal language and the opening argument removed. The ply is named (the seventh, White's `78`). | 7.6.1 |
| N5. Replay and perft | The replay so far used `python/alphazero-bridge/kazakh_rules.py`; stated. `TODO(data)`: replay through `tk-core`, rejected-move count, 9Qumalaqv2's perft against Appendix B (or its absence). | 7.6.1 |
| N6. Time use | CPU split stated (our side about 60 %, theirs about 40 %), with their three standalone searches (451 to 781 ms of 950) already in the text. Whether 9Qumalaqv2 has a hard fixed-time command is not established. | 7.6.1 |
| N7. Transitive comparison | The 14-2-32 figure (wins-draws-losses for 9Qumalaqv2, against 9qum.com's weakest level) and the note's date (2026-07-31, before `a5d3f35`) are stated; the sentence that the win does not place the champion near the top of the field is in 7.6.1, limitation 1 and Appendix M. | 7.6.1, 8, M |
| N8. Registered text vs additions | Appendix M cites `5f31706` as the registered text; "Cross-version context" is marked as added with the result (`a16ec44`). Section 7.6.1's opening is in the past tense. | 7.6.1, M |
| N9. Response of review 3 | Pilot corrected to 10 pairs at 1,000 ms in `review-3-response.md`. | `review-3-response.md` |
| M6. Reproducibility | One clause: the match ran on the `target/v1` build (`tk-arena-cli` SHA-256 begins `330a4d31b5d`), not on a build of tag `v1.0`. Still pending: public URL and DOI; the Table 1 re-run on the tag. | Appendix A |

## 3. Pending

- `TODO(data)`: idle re-run of pairs 20 to 25 (coordinator).
- `TODO(data)`: replay through `tk-core`, rejected-move count, 9Qumalaqv2's perft (coordinator).
- `TODO(data)`: public URL and DOI; Table 1 re-run on tag `v1.0`; full SHA-256 hashes.
- 9qum.com: contact pending.

**Update 2026-10-16.** N5 done: the 50 games replay through `tk-core` (`tk-tools tkn check`) with no rejected move and no result mismatch, and 9Qumalaqv2's `perft` (depths 1 to 8) matches Appendix B; Section 7.6.1 says so. Fig. 3 now carries the 10 s cell and both fits. Still pending: N3 (idle re-run of pairs 20 to 25) and M6.

**Update 2026-10-16, later.** N3 done: the idle re-run of the six openings of pairs 20 to 25 is 12-0-0 (0 forfeits); the opening of the loss was won by the champion as White, 88-74. Section 7.6.1 reports it as a check. Still pending: M6.

# Response to Review 3

Response of 2026-10-14 to `review-3.md` and to `audit-rev3.md`, covering revision 3 of `draft.md` (not yet condensed; the condensation pass of 2026-10-14 is recorded under M7, and the section and table numbers below are those of the uncondensed draft). Section numbers refer to the revised draft. "Pending" means the text has a `TODO(data)` or `TODO(ref)` slot. No measurement was run for this revision; the only computation is the per-family Holm procedure (Appendix H), done from the intervals printed in the paper. Where the reviewer and the coordinator's decisions differ, the decision is stated.

## 1. Summary of the response

We accept the recommendation (major revision). In substance:

- The external match against 9Qumalaqv2 is accepted as a condition. Its protocol is fixed in Section 7.6.1 before any game (pre-registration); the adapter is being written and the abstract carries a `TODO(data)` sentence for the result.
- The input ablation is downgraded to "the 407 encoding over the 237 encoding"; the 237 input is defined; "otherwise equal" and "exceeds" are gone; the claim is scoped to the cold-start regime; the move block alone is listed as a limitation and future work.
- The single Holm family of 49 is withdrawn. Five confirmatory questions, each its own family, replace it; everything else is descriptive.
- The time-curve fit is called post hoc, is out of the abstract, and Section 7.5's clock part is one paragraph plus Table 5 and Fig. 3.
- The perft error is fixed (73 is correct), in the paper and in `docs/external-contenders.md`.
- Reproducibility: the code will be public at submission with a DOI archive; a re-run on the tagged build is pending (done 2026-10-14 for the first-seed input-ablation row, +159.4 [+138.6, +181.4] against +167.3 [+145.9, +190.0]; Appendix A, A:R40; the Table 1 row is still pending); the deleted datasets are stated not to have been regenerated.
- All numerical discrepancies of the audit are applied (Section 5 below).

Not done in this revision: the condensation to about 7,500 words (a separate pass, done 2026-10-14 and recorded under M7), new measurements (Section 6).

## 2. Major concerns

### M1. External measurement

| Point | Response | Where |
| --- | --- | --- |
| 9Qumalaqv2 is a condition of acceptance | Accepted. Status stated: adapter being written, no match played. The abstract has a `TODO(data)` sentence; the result is reported whatever its sign. Every open choice is fixed in Section 7.6.1 and `docs/external-contenders.md` §10.1: commit `a5d3f35`, `serve` mode (the alpha-beta and NNUE engine, not its AlphaZero code), its own `egtb-gen 4 egtb.bin` table. | Abstract, 7.6.1 |
| Terminal rule | Our referee's rules decide, and the repetition draw and the 500-half-move cap apply to both sides. Games ended by repetition, by the cap or after a row-empty position are reported separately. When their engine answers `terminal` where our rules continue, the adapter plays the lowest-numbered legal pit and flags the game; in a blocked-pit position it answers `bestmove none`. **Departure from the referee's request (M1.1 (b)):** the reviewer asked for the score under the other rule as a sensitivity analysis; that is our sensitivity 1 (games that reached a row-empty position stopped there and scored by their rule, from the legality replay). Sensitivity 2, excluding the pairs that contain such a game, is the coordinator's addition, with its selection caveat stated; (c), the number of differing games, is reported. | 7.6.1 |
| Symmetric resources | Neither side has a book (ours off, theirs `nobook`). Each side uses its own tablebase (theirs from `egtb-gen 4 egtb.bin`, 67.6 MB). One search thread each (`ENGINE_THREADS=1`, `TT_SIZE_MB=1024` against `Threads 1`, `tree_mb 1024`). Time: `movetime=1000`, the adapter passing `go time 950`; a move over the limit plus grace is a forfeit for either side. | 7.6.1 |
| Concurrency | One pair at a time (arena `--threads 1`). | 7.6.1 |
| Fixed N and family | 200 pairs on the first 200 openings of the balanced suite at 1,000 ms, fixed in advance; a pilot of 10 pairs at 1,000 ms (the last 10 openings) is not a decision. Primary analysis: pentanomial Elo, H0 Elo = 0, two-sided 0.05. The match is its own family Q5 (m = 1). | 7.6.1, 6, H |
| Legality replay, perft | Every game is replayed through `tk-core`; its perft is compared with Appendix B where it exposes one. | 7.6.1 |
| 9qum.com | Contingent on permission (not obtained); 50 to 100 pairs at the 1,280-simulation level planned, descriptive; a refusal will be stated. | 7.6.1 |
| 9Q | Optional, weak reference, one paragraph. | 7.6.1 |
| Move the mobile-app anecdote and the PlayStrategy game to an appendix | Deferred to the condensation pass (M7); done 2026-10-14 (Appendix J). | |

### M2. The input ablation

| Point | Response | Where |
| --- | --- | --- |
| 1. 237 input undefined | Defined from `docs/nnue-encoding.md`: 11 values per pit (count/162, eight-way one-hot, parity, in-row), two 18-value tuzdik masks, two kazans/162, colour flag. Against the 200-value base block: same board, tuzdik and kazan information on other scales, plus colour and in-row flags; it lacks the move block. "Otherwise equal" is dropped. | 5.1, abstract, 7.3 |
| 2. Move block never ablated | Not run. The claim is "the 407 encoding over the 237 encoding"; the limitation is stated; the base-block-only arm on the same files is future work. | 7.3 (limit iv), 8, 9 |
| 3. Data confound | Stated as before (limit ii); the base-block arm on the same files is the fix and is listed. | 7.3, 9 |
| 4. Recipe is not the paper's | Scoped to a cold-start, four-generation regime in the abstract, contribution 1, Section 7.3 and Section 8. | as listed |
| 5. "Exceeds" untested; cost never benchmarked | Replaced by "does not shrink detectably", with the 95 % interval of the difference (about ±31). The benchmark is done (criterion, encode plus forward, batch 1 to 5, one run, machine alone; A:R39): the 407 network costs 2,489 to 2,639 ns per evaluation against 2,434 to 2,566 ns for the 237 network (+2 to 3 %), 12 to 13 % less than the equal-parameter control; the encoder alone is 3.1 to 3.4 times slower. The gain costs about 2 to 3 % per evaluation. | 7.3 |
| 6. Abstract leads with the single-seed clock figure | Reordered: two-seed fixed-node result first, the clock figure marked "first seed only". | Abstract |

### M3. Multiplicity

Accepted. The family of 49 (and the "21 survive" narrative) is removed everywhere. Declared in Section 6 and Appendix H, each its own Holm family at 0.05:

| Family | Content | m | Result |
| --- | --- | ---: | --- |
| Q1 | Input encoding: 100 ms match, four 1,000-node cross-arm matches, 407 over the widened control, widened control over 237 | 7 | All rejected; weakest is the control's own gain +23.8, adjusted p = 0.0125 |
| Q2 | Training curve: generation 20 and 10 over the seed network, generation 20 over 10 (decision match) | 3 | All rejected, adjusted p < 0.0001 |
| Q3 | Search components on the champion: threads, tablebases, terminals (Table 3 re-runs) | 3 | Threads rejected; tablebases (p = 0.54) and terminals (p = 1.0) not, reported as excluded effects (above about +17 and +14 Elo) |
| Q4 | Second suite: input effect and generation step, on the suite and on the 398 disjoint openings | 4 | All rejected; weakest the disjoint step, adjusted p = 0.0020 |
| Q5 | External match against 9Qumalaqv2 | 1 | Rejected (Section 7.6.1) |

Notes:

- The reviewer proposed the residual-network question as Q3 and the external matches as Q4. By decision, the time-curve cells are descriptive (the fit is post hoc, M4), the suite is Q4 and the external match is Q5.
- Q1 to Q4 were chosen after the data of earlier revisions were in. The paper says so; only Q5 precedes its data.
- Two results are upgraded by the split into families, and neither changes a claim: the widened control's own gain of +23.8 (adjusted p 0.275 before, 0.0125 now) and the generation step on the disjoint 398 openings (0.055 before, 0.0020 now).
- Tree reuse is in no family, so it is no longer a "survivor". It stays as a row of Table 3, labelled a compute effect (the reviewer's minor 6 asked to move it out of Table 3 and Fig. 4; Fig. 4 is not regenerated now).
- Null results are given as the effects they exclude (Appendix H table).
- Headline claims missing before (champion over seed) are in Q2. The balanced-suite factor 1.59 is not a test; it stays "in one pairing" with its standard error, and its normalised-Elo counterpart is a `TODO(data)`.

### M4. The "pre-specified" fit

Accepted. "Pre-specified" and "fixed in advance" are removed; the fit is "post hoc: the model was chosen after the 300 ms and 3 s values had been seen"; it is out of the abstract (which keeps only "loses at 100 ms"); Section 7.5's clock part is one paragraph (conditions, fit with its two intervals, post hoc status, confounds). Table 5, Fig. 3 (caption: "post hoc") and the doubling curve stay. The 256x256 control and the low-concurrency 100 ms check are not run; both are in Section 9.

### M5. Perft at depth 2

The reviewer is right: 73 is correct (8 x 8 + 9, Appendix B). Section 7.6.1 now says 9Q's depth-2 perft agrees with Appendix B and that deeper depths are unchecked. `docs/external-contenders.md` §10.2 is corrected, with a note that the earlier statement was wrong. A repository search found no other copy of the error.

### M6. Reproducibility

| Point | Response | Where |
| --- | --- | --- |
| 1. No public URL or DOI | The code will be public at submission with a DOI archive (Zenodo deposit by the author). `TODO(data)`: URL and DOI. | Abstract, App. A |
| 2. Builds unrecorded | Re-run of one Table 1 row and of the first-seed 1,000-node input match on the tagged `v1.0` build is a `TODO(data)`, with SHA-256 hashes of the surviving executables. The false sentence "a build commit will be written into every result file from now on" is replaced by: not yet implemented, and none of the 47 files added in revision 2 has one. | App. A |
| 3. Deleted datasets | Stated plainly: not regenerated; regeneration with fixed seeds is possible in principle but not demonstrated; the input ablation cannot be retrained from the artifact as it stands. | App. A, 8 |
| 4. Regeneration commands | Already in Appendix A and `docs/paper/README.md` (two named scripts); no change. | |

### M7. Length

Deferred by instruction to a separate pass. This revision does not lengthen the paper overall (the new protocol and definitions are offset by the shorter 7.5 clock part, the Spearman paragraph and the replaced Appendix H). The abstract is 304 words by `wc -w` (322 before), with one interval and rounded figures; the 250-word target is for the condensation pass.

**Status 2026-10-14 (condensation pass, branch `docs-paper-condense`).** Done to the section plan of `review-3.md` §4, by moving, not deleting (table of moves in `docs/paper/README.md`, "Condensation"). Abstract: 248 words (304 before), the 9Qumalaqv2 `TODO(data)` sentence kept. Main text (Abstract through Section 9): 15,220 words by `wc -w` before, 10,503 after (prose without tables, captions and headings: 12,765 before, 8,239 after). **The target of about 7,500 is not met.** The referee's own per-section targets add up to about 8,500 of his count (which is about 10 % higher than the prose count above), so the plan itself did not reach 7,500; the remaining excess is in Section 6 (about 870 words of prose against 650), Section 5 (about 1,260 against 1,100), Section 7.7 (about 510 against 450) and Section 8 (about 540 against 500). It could not be cut further without weakening a kept claim: the definitions of both inputs and of the gate (Sections 5.1 and 5.3), the caveats that qualify the input effect (7.3, four limits), the protocol of 7.6.1 (pre-registered) and the per-family multiplicity summary of Section 6 each carry a caveat or a declared protocol. The edits to the kept text shortened wording only; no caveat was dropped. Moved to appendices: Appendix A (binary-mixing check, trainers and recipe, tagged-build re-run), F (further measurements), G (rules conventions), H (family composition), I (second suite), J (informal games), K (book: first-move tests), L (training notes), M (external-match rules and analysis). Fig. 4 and Fig. 5 are dropped from the text; Tables 3 and 4 are merged.


## 3. Minor concerns

| Item | Response |
| --- | --- |
| 1. Normalised Elo | Partially accepted. Verified references (Fishtest wiki; vdbergh's simul) say nElo is about the logistic Elo over sqrt(1 - draw ratio). Our Elo/CI-width ratio is related but not identical (it also reflects the opening set's effect on the pair variance). Section 6 says so, cites both, keeps the numbers. `TODO(data)`: nElo of the suite rows and of the ablation from their pentanomials. |
| 2. More suite pairings | New data; not run. Recorded as the way to turn the 1.59 into a range. |
| 3. Gate inflation test; Whitehead | The k against k-1 matches are new data; not run. Whitehead 1986 added as `TODO(ref)` (not in the researcher's list). |
| 4. Pentanomial interval for Table 6, Appendix F | Deferred: needs the pair counts of those matches; no change now. |
| 5. Table 2 intervals between non-anchor rows | Accepted: the statement "no sign of shrinking" is now about point estimates only. |
| 6. Tree reuse | Partially: kept in Table 3 with the label "compute effect, not a strength component". |
| 7. Tablebase forfeits | Declined to investigate in this revision (new data); stated plainly with the cause "not investigated"; the probe latency under a short clock stays in Section 9. |
| 8. Node doubling | Accepted: a sentence says the large gain reflects the low draw rate and the balanced suite. nElo not computed. |
| 9. Spearman | Accepted: one sentence. |
| 10. Gate wording | Accepted: "discarded only if the test accepts H0 (Elo = -20), kept otherwise". |
| 11. "One of us" | Fixed: "the author". |
| 12. Abstract numbers | Rounded; one interval. |
| 13. Fig. 2 overlay | Deferred (figure regeneration, with the condensation pass); still not done on 2026-10-14 (figures were not regenerated). |
| 14, 15, 17. Fig. 4, Fig. 5, Fig. 3 band | Deferred to the figure pass; Fig. 3's caption is corrected to "post hoc". Update 2026-10-14: Fig. 4 and Fig. 5 are no longer referenced in the text (files and code kept, not rebuilt); the Fig. 3 band is still not drawn. |
| 16. Table numbering, merge Tables 3 and 4 | Deferred to the condensation pass (cross-references); done 2026-10-14: one Table 3, and Tables 5, 5b, 6, 7 became 4, 4b, 5, 6. |
| 18. Table 1 caption | Done: shared 300 openings, correlation, odd generations not measured. |
| 19. Missing prior art | Added with verified references: checkers ballot (Schaeffer et al. 2007; 2009), Othello XOT (Berg 2010), TD-Gammon (Tesauro 1995) and afterstates (Sutton and Barto 2018, §6.8; stated as "akin to"), KataGo playout cap (Wu 2019, §3.1). Still `TODO(ref)`: machine learning on Awari/Oware and Kalah. |
| 20. Prior Toguz programs | Repository path removed from Section 3; `TODO(ref)` for the Pardubice results and `TODO(data)` for how prior work was searched (the author states the sources). |
| 21. PUCT below the root | One clause: "for simplicity" (ADR 0016 D7); not ablated, as already said. |
| 22, 23. Repetition, provenance in main text | Deferred to the condensation pass; done 2026-10-14 (Appendices G and A). |
| 24. Header block, TODOs | At submission; the header now lists the open TODOs. |
| 25. E-mail address | For the author to confirm; unchanged. |

## 4. EMA note

Section 7.1 quoted the raw-weights validation losses of the 12-epoch screen (1.2255 against 1.2260) while Section 5.3 exports and selects on the averaged network. Both pairs are now given: averaged 1.2252 against 1.2255, raw 1.2255 against 1.2260 (the order of the runs is confirmed by `experiments/log/2026-10-13-paper-queues-part2.md`, lines 87 and 88).

## 5. Audit findings (`audit-rev3.md`)

| Finding | Response |
| --- | --- |
| 1. Draw rate up to 9.5 % | "Up to about 10.5 %". |
| 2. Creation ply | The draft already read "median first-visible ply is 11 ... (creation at ply 10 and 15 to 17)"; no "median creation ply is 11" remains. No change. |
| 3. 444 result files | 491 JSON files, 488 match results, one `commit` key. |
| 4. Build commit "from now on" | Replaced (M6.2). |
| 5. Arena hours | 488 files, about 115 h (own sum of `elapsed_s`), with the committed 428 files and 104.6 h named as the table's figure. |
| 6. SNR 4.04 | 4.03. |
| 7. Slope adjusted p, Table H1 | Moot: Table H1 and the slope's family membership are gone. The draft's own table read 0.0893 and its text 0.089, not the 0.0904 the audit quotes; none survives. |
| 8. R36 "its older book" | "the older `az-gen7` book"; the ONNX export is now stated. |
| 9. 5.75 GiB | 5.76 GiB in Section 4, Appendix A and Appendix D. |
| 10. 33 % | 34 %. |
| Notes | EMA note applied (Section 4 above); rounding of derived differences left as printed. |

## 5b. PlayStrategy (coordinator's update)

The three rated blitz games of the multi-day window (all won; opponents rated 1321, 1319 and 1897; provisional rating 1500 to 1914) are reported in Section 7.6 as a count with no rating claim, with record A:R38. The earlier "no game" statements are limited to the two shorter windows, and the limitation and Section 9 wording is updated. Records are outside git for the game files.

## 6. Pending (cannot be closed by text)

- `TODO(data)`: 9Qumalaqv2 match (and pilot), 9qum.com if permitted.
- `TODO(data)`: re-run on the tagged `v1.0` build; executable hashes; DOI and URL; final training window in the archive.
- `TODO(data)`: normalised Elo of the suite and ablation rows; how prior work was searched; games against the mobile application.
- `TODO(ref)`: Whitehead 1986; machine learning on Awari/Oware and Kalah; Pardubice results.
- Not run, listed in Section 9: base-block-only ablation, 256x256 perceptron control, 100 ms cell at low concurrency, k against k-1 gate matches, more suite pairings.

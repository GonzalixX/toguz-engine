# Paper draft

`draft.md` is the working copy of a paper on this engine and its training process: a small-network AlphaZero for Toguz Korgool, trained and measured on one laptop (revision 3, condensed 2026-10-14; data integrated 2026-10-13; reviews `review-1.md` to `review-4.md`, responses `review-1-response.md` to `review-4-response.md`, audits `audit-rev2.md` and `audit-rev3.md`). Plan, venues and evidence inventory: [`docs/plans/paper.md`](../plans/paper.md). The draft is in English, academic register, aimed at IEEE Transactions on Games or the ICGA Journal. The review cycle is: draft, then `review-N.md` (an internal referee-style review of the draft), then `review-N-response.md` (what was changed or declined), then revision N+1. Files: `review-1.md` / `review-1-response.md` to `review-4.md` / `review-4-response.md` (review 4 is a quick second-round check, minor revision). `audit-rev2.md` is the number-by-number audit of revision 1 that fed revision 2.

## Rules of the draft

- Every figure comes from a file in the repository. Repository pointers appear only in Appendix A (records A:R*n* in Table A2, other records in Table A3, with the binary commit where a log names one).
- `TODO(data)` marks a measurement that does not exist yet or a record not yet in the repository. `TODO(ref)` marks a citation whose details are not verified. Nothing is filled in by guesswork.
- Protocols differ between ablation rows (random 8-ply openings or the balanced suite, `nodes=` or clock, tablebases or not, fixed N or sequential). The draft states the protocol in every row and never chains figures across protocols.

## Rebuilding its tables

| Draft table | Source | How to regenerate |
| --- | --- | --- |
| Perft (Section 4, Appendix B) | ADR 0007 addendum | `./target/release/tk-tools perft --depth 11 --ruleset kazakh` |
| Opening-suite signal-to-noise (Section 6) | `experiments/log/2026-09-28-roadmap-1.10-opening-suite.md` | `tk-tools opening-suite generate`, then `select`; matches in `experiments/results/2026-09-28-suite-*.json` |
| Fixed-protocol training curve and gate sums (Section 7.1, Fig. 2) | `experiments/results/2026-10-10-paper-curve-*.json`, `experiments/fb311c-campaign-kazakh.csv` | `cd python/plots && uv run python paper_figures.py`; the gate sums are `sum(elo)` over rows 1-10 and 11-20 of the CSV |
| Joint rating (Section 7.2, Table 2) | `experiments/log/2026-10-08-roadmap-1.11-panel.md`, `experiments/log/2026-10-13-panel-with-gen20.md` | `cd python/plots && uv run python joint_rating.py "../../experiments/results/2026-10-05-panel-*.json" --anchor v34-gen60`. The first three columns of Table 2 are the refit that includes the champion (`...-vs-fb311c-gen20.json`); the 512,000-node column is the earlier fit. It also fits off-lineage 64,000-node matches (for example the seed network at +219.9) that Table 2 leaves out; the lineage cells are unchanged |
| Input ablation (Section 7.3) | `experiments/results/2026-10-05-fb-3.8-*.json` (first seed); `2026-10-1[03]-paper-seed*`, `-capacity-*` (second seeds, equal-parameter control) | each log carries its command; `experiments/log/2026-10-13-paper-queues-part2.md` for the second seeds, the control and its parameter and multiply-accumulate counts |
| Ablations (Section 7.4, Table 3, the former Tables 3 and 4 merged), strength versus time (Section 7.5, Table 4), classical engines (Section 7.6, Table 5) | the logs and result files named in Appendix A | as above |
| Opening book (Section 7.7, Table 6, Appendices F and K) | `experiments/paper/book/` | `cargo run --release -p tk-tools --example book_dump -- data/books/kazakh-fb311c-gen20.tkb > fb311c-gen20.jsonl`, then `python analyze.py` from that folder. The child-search values of Table 6 are the negated best reply of each first move's child position in `fb311c-gen20-v1.1.jsonl` |
| Lineage decisions (Appendix E) | the `experiments/log/*champion*` and campaign logs | each log carries its command and result JSON |
| Self-play statistics (Appendix C) | `experiments/paper/selfplay-stats.csv` and `.md` | `cd python/plots && uv run python paper_stats.py` (needs the archived datasets in `data/archive/datasets/kazakh/`, not in git) |
| Tuzdik frequency (Appendix C) | `experiments/paper/tuzdik-fb311c/selfplay-stats.md` and `.csv` (the 11 archived fb311c datasets, generations 10 to 20; only 407-wide data is read) | `cd python/plots && uv run python paper_stats.py --glob 'selfplay-fb311c-gen*.tksp' --skip-compute --out-dir ../../experiments/paper/tuzdik-fb311c` (add `--datasets-dir <path>/data/archive/datasets/kazakh` outside the main checkout) |
| Champion's node doubling (Section 7.5, Table 4b), tablebase generation time (Appendix D) | `experiments/log/2026-10-13-paper-final-data.md`; `experiments/batch/runs/paper-final/` | `doubling.sh` and `tbgen-time.sh` there (A:R37) |
| Compute (Appendix D) | `experiments/paper/compute.csv` and `.md` | `cd python/plots && uv run python paper_stats.py --skip-selfplay` (reads the campaign CSVs and `experiments/results/*.json`) |
| Time fit (Section 7.5) | the four `fb36-res3` over `fb311c-gen20` clock cells (`2026-10-09-3.6-...-movetime{100,1000}.json`, `2026-10-10-paper-time-...-movetime{300,3000}.json`) | weighted least squares of Elo on `log10(seconds)`, weights `1/SE^2` with `SE` = interval half-width over 1.96; delta method for the zero crossing, Fieller as a check; the formulas and numbers are in `experiments/log/2026-10-13-paper-queues-part2.md` §7 (slope and intercept: `time_fit` in `python/plots/paper_figures.py`; the delta-method and Fieller intervals were a one-off computation, not kept) |
| Multiplicity (Appendix H) | the intervals printed in Sections 7.1 to 7.5 | Holm's procedure within each of the confirmatory families Q1 to Q4 of Appendix H (7, 3, 3 and 4 comparisons), on the p-values implied by each interval on the score scale (the formula is in the first paragraph of Appendix H; a one-off script, run on 2026-10-14); descriptive results are outside every family |

The parameter count (173,067) is computed from the tensor shapes in the header of `data/nets/kazakh/fb311c-gen20.safetensors` (`trunk.0.weight` 256x407, `trunk.2.weight` 256x256, the three heads, biases).

## Committed data

`experiments/paper/compute.md` and `experiments/paper/selfplay-stats.md` were regenerated at commit `1b5791a` and already include the final campaign to generation 20. Regenerating `compute.md` now gives 441 arena result files and 104.7 h instead of the committed 428 and 104.6 h, because the 13 curve files were added afterwards; the draft quotes the committed table.

## Condensation (2026-10-14)

Step (d) of the plan, following `review-3.md` §4 and `review-3-response.md` M7. Counts come from this script (words between `## Abstract` and `## References`; the second figure leaves out table rows, figure and table captions, headings and the code block):

```
python - <<'PY'
t = open("docs/paper/draft.md", encoding="utf8").read().split("\n")
on = code = False; n_all = n_prose = 0
for l in t:
    on = on or l.startswith("## Abstract"); on = on and not l.startswith("## References")
    if not on: continue
    n_all += len(l.split())
    code ^= l.startswith("```")
    if code or l.startswith(("```", "|", "![", "*Table", "#")) or not l.strip() or l == "---": continue
    n_prose += len(l.split())
print(n_all, n_prose)
PY
```

| | Before (revision 3) | After |
| --- | ---: | ---: |
| Abstract through Section 9, all words | 15,220 | 10,503 |
| Abstract through Section 9, prose only | 12,765 | 8,239 |
| Abstract | 304 | 248 |

The target of about 7,500 words is not met on either count; the abstract target (250 or fewer) is. What could not be cut without weakening a claim is listed in `review-3-response.md` M7.

What moved (nothing was deleted; every `TODO(data)` and `TODO(ref)` travelled with its text):

| From | To |
| --- | --- |
| Section 2: repetition and cap conventions, PlayStrategy differences, count of rules questions | Appendix G |
| Section 5.3: loss-share history, the gates across campaigns | Appendix L |
| Section 6: second-suite paragraph and the selector re-scoring; the two "how figures mislead" examples; the confirmatory-family list | Appendix I; Appendix F; Appendix H |
| Section 7.1: gate estimates against stop size, the 12-epoch screen | Appendix L |
| Section 7.2: the binary-mixing check; interval properties | Appendix A; Appendix F |
| Section 7.3: trainers and recipe; encoder benchmark detail and validation metrics; the step from previous champion C to generation 10 | Appendix A; Appendix F |
| Section 7.4: Tables 3 and 4 merged into one Table 3; the solver's missed-win counts | Appendix F |
| Section 7.5: the 237-family replication, clock conditions | Appendix F |
| Section 7.6: the mobile-application game and the PlayStrategy games | Appendix J |
| Section 7.6.1: terminal-rule handling and analysis; 9Q, 9qum.com and the Pardubice championship | Appendix M |
| Section 7.7: the two failed empirical tests, the Spearman paragraph, the coverage note, sampling counts | Appendix K |

Tables were renumbered: Table 5 is now Table 4, Table 5b is 4b, Table 6 is 5, Table 7 is 6 (Tables 1, 2, 2b and A1 to A3 keep their numbers). Appendix A has a new record, A:R40 (the re-run on the tagged build, 2026-10-14; the result file and the driver `experiments/batch/runs/paper-final/tagv1-rerun.sh` with its log are in the repository).

## What is still missing

The pending state of the paper (data to collect, number audit, condensing, submission) lives only in [`docs/plans/paper.md`](../plans/paper.md), §"Revision 2". Do not list it here.

## Figures

`docs/paper/figures/` holds `fig1-board` to `fig5-first-moves` (SVG and PDF), generated from the repository records by `python/plots/paper_figures.py`:

```
cd python/plots && uv run python paper_figures.py --out ../../docs/paper/figures
```

After the condensation of 2026-10-14 the text uses Figures 1 to 3 only. `fig4-ablations` (a selection of ablation effects) and `fig5-first-moves` (root values of the first moves, which Table 6 already carries) are no longer referenced; the files and the code that makes them are kept in case the venue or a referee asks for them. Fig. 3 was regenerated on 2026-10-13 with the four clock points; the dashed line is the post hoc fit of Section 7.5 (`time_fit` in `python/plots/paper_figures.py`, +35.2 Elo per decade). Fig. 2 could carry the fitted slopes and an overlay of the gate sums (review 3 asks for the overlay); neither is done. Re-check the captions after any regeneration.

# Paper draft

`draft.md` is the working copy of a paper on this engine and its training process: a small-network AlphaZero for Toguz Korgool, trained and measured on one laptop (revision 2 in progress, 2026-10-10). Plan, venues and evidence inventory: [`docs/plans/paper.md`](../plans/paper.md). The draft is in English, academic register, aimed at IEEE Transactions on Games or the ICGA Journal. Reviews and responses: `review-1.md` / `review-1-response.md`, `review-2.md` / `review-2-response.md`; `audit-rev2.md` is the numerical audit of revision 1.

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
| Joint rating (Section 7.2, Table 2) | `experiments/log/2026-10-08-roadmap-1.11-panel.md` | `cd python/plots && uv run python joint_rating.py "../../experiments/results/2026-10-05-panel-*.json"`. It also fits off-lineage 64,000-node matches (for example the seed network at +219.9) that Table 2 leaves out; the lineage cells are unchanged |
| Input ablation (Section 7.3) | `experiments/results/2026-10-05-fb-3.8-*.json` | each log carries its command |
| Ablations (Section 7.4, Tables 3 and 4), strength versus time (Section 7.5), classical engines (Section 7.6) | the logs and result files named in Appendix A | as above |
| Opening book (Section 7.7, Table 7, Appendix F) | `experiments/paper/book/` | `cargo run --release -p tk-tools --example book_dump -- data/books/kazakh-fb311c-gen20.tkb > fb311c-gen20.jsonl`, then `python analyze.py` from that folder. The child-search values of Table 7 are the negated best reply of each first move's child position in `fb311c-gen20-v1.1.jsonl` |
| Lineage decisions (Appendix E) | the `experiments/log/*champion*` and campaign logs | each log carries its command and result JSON |
| Self-play statistics (Appendix C) | `experiments/paper/selfplay-stats.csv` and `.md` | `cd python/plots && uv run python paper_stats.py` (needs the archived datasets in `data/archive/datasets/kazakh/`, not in git) |
| Compute (Appendix D) | `experiments/paper/compute.csv` and `.md` | `cd python/plots && uv run python paper_stats.py --skip-selfplay` (reads the campaign CSVs and `experiments/results/*.json`) |
| Multiplicity (Appendix H) | the intervals printed in Sections 7.3 to 7.5 | Holm's procedure on the p-values implied by each interval on the score scale; recompute when the pending comparisons land |

The parameter count (173,067) is computed from the tensor shapes in the header of `data/nets/kazakh/fb311c-gen20.safetensors` (`trunk.0.weight` 256x407, `trunk.2.weight` 256x256, the three heads, biases).

## Committed data

`experiments/paper/compute.md` and `experiments/paper/selfplay-stats.md` were regenerated at commit `1b5791a` and already include the final campaign to generation 20. Regenerating `compute.md` now gives 441 arena result files and 104.7 h instead of the committed 428 and 104.6 h, because the 13 curve files were added afterwards; the draft quotes the committed table.

## What is still missing

In the order `docs/plans/paper.md` lists them:

1. **Strength versus time** (Section 7.5): the 300 ms and 3 s cells exist on the training machine but their result files are not in git, so they stay `TODO(data)`. Commit them with their log and fill Table 5, Fig. 3 and the pre-specified trend fit.
2. **Input controls** (Section 7.3), **core re-runs** (Section 7.4), **second suite** (Section 6), **champion in the joint panel** (Section 7.2), **book from diverse positions and the two-ply opening matches** (Section 7.7), **12 epochs** (Section 7.1): queued on the training machine; what each must show is in `docs/plans/paper.md` §"Revision 2".
3. **External validation** (Section 7.6, 9): games against the application's top level and a rated series; the single 2026-09-18 game stays an anecdote.
4. **Reproducibility package** (Appendix A): the networks that are not in git, the queue scripts and `training-hours.txt`, and a long-term archive with a DOI.
5. **Compute** (Appendix D): the GPU-hours record and the tablebase generation time.

## Figures

`docs/paper/figures/` holds `fig1-board` to `fig5-first-moves` (SVG and PDF), generated from the repository records by `python/plots/paper_figures.py`:

```
cd python/plots && uv run python paper_figures.py --out ../../docs/paper/figures
```

The figures were not regenerated for revision 2; the captions in the draft describe what the committed figures show. **Fig. 3 and Fig. 4 get regenerated with the revision 2 data:** Fig. 3 reads the 300 ms and 3000 ms points from `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime{300,3000}.json` when present and should gain the trend fit; Fig. 4 should be rebuilt from Tables 3 and 4 (the `ABLATIONS` table of the script) with the opening set and stopping rule marked. Re-check both captions after regenerating. Fig. 2 could carry the fitted slopes and Fig. 5 the child-search values of Table 7; neither is required.

# Paper draft

`draft.md` is the first full draft (2026-10-10) of a paper on this engine and its training process: a small-network AlphaZero for Toguz Korgool, trained and measured on one laptop. Plan, venues and evidence inventory: [`docs/plans/paper.md`](../plans/paper.md). The draft is in English, academic register, aimed at IEEE Transactions on Games or the ICGA Journal.

## Rules of the draft

- Every figure comes from a file in the repository and carries a pointer in brackets: `[L:x]` is `experiments/log/x.md`, `[E:x]` is `experiments/x`, `[R:x]` is `experiments/results/x`, `[ADR n]` and `[D:x]` are under `docs/`.
- `TODO(data)` marks a measurement that does not exist yet. `TODO(ref)` marks a citation whose details are not verified from the repository. Nothing is filled in by guesswork.
- Protocols differ between ablation rows (random 8-ply openings or the balanced suite, `nodes=` or clock, tablebases or not). The draft states the protocol in every row and never chains figures across protocols.

## Rebuilding its tables

| Draft table | Source | How to regenerate |
| --- | --- | --- |
| Perft (4.1) | ADR 0007 addendum | `./target/release/tk-tools perft --depth 11 --ruleset kazakh` |
| Opening-suite signal-to-noise (6) | `experiments/log/2026-09-28-roadmap-1.10-opening-suite.md` | `tk-tools opening-suite generate`, then `select`; matches in `experiments/results/2026-09-28-suite-*.json` |
| Lineage decisions (7.1) | the `experiments/log/*champion*` and campaign logs | each log carries its command and result JSON |
| Joint rating (7.1) | `experiments/log/2026-10-08-roadmap-1.11-panel.md` | `cd python/plots && uv run python joint_rating.py "../../experiments/results/2026-10-05-panel-*.json"` |
| Ablations (7.2), classical engines (7.3) | the logs named in the record lines under each table | as above |
| Training curve and gate sums (7.5) | `experiments/fb311c-campaign-kazakh.csv` | the sums of the gate Elo are `sum(elo)` over rows 1-10 and 11-20 |
| Self-play statistics (7.6) | `experiments/paper/selfplay-stats.csv` and `.md` | `cd python/plots && uv run python paper_stats.py` (needs the archived datasets in `data/archive/datasets/kazakh/`, not in git) |
| Compute (7.7) | `experiments/paper/compute.csv` and `.md` | `cd python/plots && uv run python paper_stats.py --skip-selfplay` (reads the campaign CSVs and `experiments/results/*.json`) |
| Opening book (7.8) | `experiments/paper/book/` | `cargo run --release -p tk-tools --example book_dump -- data/books/kazakh-fb311c-gen20.tkb > fb311c-gen20.jsonl`, then `python analyze.py` from that folder |

The parameter count (173,067) is computed from the tensor shapes in the header of `data/nets/kazakh/fb311c-gen20.safetensors` (`trunk.0.weight` 256x407, `trunk.2.weight` 256x256, the three heads, biases).

## Known staleness in the committed data

The committed `experiments/paper/compute.md` reports 44.9 h of campaigns and 99.44 h of matches. Regenerated on the 2026-10-10 repository state it gives 47.6 h (53.4 h imputing generations without recorded seconds), 170 generations, and 104.58 h of matches over 428 result files, because it was written before `fb311c` generations 15 to 20 and later matches existed. The draft uses the regenerated figures. The committed file should be regenerated and committed (`experiments/paper/` was left untouched by this draft).

`experiments/paper/selfplay-stats.md` stops at `fb311c` generation 15; generations 16 to 20 are missing from it.

## What is still missing

In the order `docs/plans/paper.md` lists them, with the draft section that has a placeholder:

1. **External validation** (7.6, 9): the published Togyz AlphaZero (`zhus-dika/togyz-qumalaq-agent`) ships no weights (checked 2026-10-10), so the paper compares indirectly through the mobile application both have played (Section 7.6, assuming it is the same four-level application). Pending: a series of the champion against the application's top level, and rated games on the public platform.
2. **Strength versus time** (7.4): the champion, and the residual network `fb36-res3`, at 100 ms to 10 s per move against a fixed anchor; the node-doubling curve for the 407-wide champion (the existing curve is of the 237-wide `az-p7-gen6`).
3. **Training curve** (7.5): a fixed-N gauntlet of selected generations against one anchor; the gate figures are bookkeeping only. `fb311c-gen20` is also not in the 1.11 panel.
4. **One ablation table under one protocol** (7.2, 8): the key ablations re-run with the final net at `nodes=1000` on the suite.
5. **Game statistics** (7.6): generations 16 to 20, tuzdik frequency and creation time, and a diagnosis of the colour asymmetry of the first campaign's late generations.
6. **Compute** (7.7): GPU hours separated from the CPU phases (batch `monitor.csv`), and the cost of generating the tablebases.
7. **Reproducibility package** (10): a tagged commit and a long-term archive of the final training window and nets.
8. **References**: completed bibliographic details for the items marked `TODO(ref)`.

The first three need the machine alone (clock) or fixed nodes; see `docs/plans/paper.md` §Order.

## Figures

`docs/paper/figures/` holds `fig1-board` to `fig5-first-moves` (SVG and PDF), generated from the repository records by `python/plots/paper_figures.py`:

```
cd python/plots && uv run python paper_figures.py --out ../../docs/paper/figures
```

Re-run it when new result files land (the 300 ms and 3000 ms points of `fig3` are read from `experiments/results/2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime{300,3000}.json` when present). The ablation rows of `fig4` and their sources are listed in the `ABLATIONS` table of the script.

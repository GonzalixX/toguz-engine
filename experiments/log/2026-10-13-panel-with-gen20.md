# 2026-10-13: joint panel with the champion (`fb311c-gen20`)

Joint rating of the nine nets of the panel with the champion's pairings added. Command: `cd python/plots && uv run python
joint_rating.py "../../experiments/results/2026-10-05-panel-*.json" --anchor v34-gen60`. Anchor: `v34-gen60` (previous
champion A) at 0 per budget. Binary: the new `fb311c-gen20` pairings were played by `target/v1`; every other pairing by
the 2026-10-05 binary (`952a23f`). Pairings, binaries and the check that is queued: `2026-10-13-paper-queues-part2.md` §4
and §9b. The 512,000-node section is in `2026-10-05-panel.md` (not re-run with the champion).

### opening set `kazakh-balanced-600.txt`, time control `nodes=1000`

| agent | rating | 95% interval | games |
| --- | ---: | ---: | ---: |
| fb311c-gen20 | +328.5 | [+316.2, +340.9] | 9600 |
| fb311c-gen10 | +296.8 | [+284.8, +308.8] | 9600 |
| fb38-new407 | +202.6 | [+191.3, +213.8] | 9600 |
| v35c-gen115 | +107.6 | [+96.8, +118.4] | 9600 |
| v35b-gen75 | +58.4 | [+47.6, +69.1] | 9600 |
| v34-gen60 | +0.0 | [+0.0, +0.0] | 9600 |
| v33-gen30 | -134.8 | [-146.0, -123.6] | 9600 |
| v31-mix075 | -210.8 | [-222.7, -199.0] | 9600 |
| az-p7-gen6 | -272.5 | [-285.0, -259.9] | 9600 |

### opening set `kazakh-balanced-600.txt`, time control `nodes=64000`

| agent | rating | 95% interval | games |
| --- | ---: | ---: | ---: |
| fb311c-gen20 | +399.4 | [+365.5, +433.2] | 1200 |
| fb311c-gen10 | +363.1 | [+330.2, +395.9] | 1200 |
| v35c-gen115 | +131.0 | [+101.9, +160.2] | 1200 |
| v35b-gen75 | +93.3 | [+64.2, +122.4] | 1200 |
| v34-gen60 | +0.0 | [+0.0, +0.0] | 1200 |

### opening set `kazakh-balanced-600.txt`, time control `nodes=8000`

| agent | rating | 95% interval | games |
| --- | ---: | ---: | ---: |
| fb311c-gen20 | +359.4 | [+341.5, +377.3] | 4800 |
| fb311c-gen10 | +325.4 | [+308.1, +342.7] | 4800 |
| fb38-new407 | +207.7 | [+191.8, +223.7] | 4800 |
| v35c-gen115 | +123.2 | [+107.8, +138.6] | 4800 |
| v35b-gen75 | +70.9 | [+55.7, +86.2] | 4800 |
| v34-gen60 | +0.0 | [+0.0, +0.0] | 4800 |
| v33-gen30 | -120.2 | [-136.0, -104.4] | 4800 |
| v31-mix075 | -187.1 | [-203.6, -170.6] | 4800 |
| az-p7-gen6 | -250.4 | [-267.8, -232.9] | 4800 |


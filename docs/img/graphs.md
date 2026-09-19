# Documentation charts

All of them are generated with code from the data in `experiments/`; none is
drawn by hand or touched up afterward. The generator lives in `python/plots/`
(its own `uv` project, matplotlib) and is re-run like this:

```sh
cd python/plots && uv run python az_campaign.py
```

Each chart is emitted in two variants, `-light` and `-dark`, meant to be
embedded with `<picture>` and `prefers-color-scheme` so they stay legible
under GitHub's light and dark themes. The dark variant is not an automatic
inversion of the light one: they are two color sets chosen and
validated separately against their own surface.

| File | What it shows | Data |
| --- | --- | --- |
| `az-campana-elo-{light,dark}.svg` | Elo of each generation of the AlphaZero self-play campaign (Phase 5) against the fixed anchor `ab-nnue`, with 95% confidence interval, plus the two reruns with new data that decided the champion | `experiments/az-campaign-kazakh.csv` and rounds 9, 12, and 14 of `experiments/az-training.md` |

The break in the line between generations 11 and 12 is not a data gap:
it marks that generations 12-15 do not continue the 4-11 loop, but are a
second batch started fresh from `az-gen7`, with a two-generation replay
window (round 13 of `experiments/az-training.md`).

## Colors

The categorical palette is blue `#2a78d6` / orange `#eb6834` in light mode and
blue `#3987e5` / orange `#d95926` in dark mode. The pair passes the six checks
in the visualization guide in both modes and across all pairings in play:
luminosity band, chroma floor, color-blindness separation (ΔE 24.7
protan in light mode, 26.8 in dark; the target is ≥ 8), normal-vision floor
(ΔE 33.6 and 31.8; the floor is 15), and contrast ≥ 3:1 against the surface.

Series identity never depends on color alone: the legend is
always present, and the champion also carries a ring around its point,
which is secondary encoding, not just a different hue.

# 2026-10-06 — Champion decision: `fb311c-gen10` vs `v35c-gen115`

**Verdict: `fb311c-gen10` is the new champion**, the same day `v35c-gen115` was
crowned (`experiments/log/2026-10-06-champion-v35c-gen115.md`), which it
supersedes. It beat `v35c-gen115` by **+197.9 [+177.1, +220.0]** at
`movetime=100`, both with tablebases, on the balanced suite (600 pairs, fixed N,
no `--sprt`; decision). Suite scale: not chained with random-opening figures
(ADR 0019 addendum 2026-09-28). It is the first 407-wide champion.

## Method

- Agents: `az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh`
  against `az:net=data/nets/kazakh/v35c-gen115.safetensors,tb=data/tablebases/kazakh`.
  `fb311c-gen10` is 407 wide (`tk-net` picks the encoder by the first layer's
  width); `v35c-gen115` is 237 wide.
- `fb311c-gen10` is the 10th generation of the 3.11 control campaign from
  `fb38-new407` (`experiments/log/2026-10-06-roadmap-3.11-campaign-preset.md`):
  warm start, window 4, `--value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule
  cosine`, the 3.14 margin loss and the 3.18 illegal-pit mask, the v34/v35b
  asymmetric gate.
- Suite `data/openings/kazakh-balanced-600.txt`, 600 pairs, seed
  `1048576*6091` (6386876416), `--threads 8`, `--tc movetime=100`.
- Machine alone (idle check 4 / 0 / 8 %), 2026-10-06 09:31-10:05 UTC.

```
./target/release/tk-arena-cli match --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh --agent az:net=data/nets/kazakh/v35c-gen115.safetensors,tb=data/tablebases/kazakh --ruleset kazakh --pairs 600 --seed 6386876416 --openings data/openings/kazakh-balanced-600.txt --tc movetime=100 --threads 8 --event champion-fb311c-vs-v35c --out 2026-10-06-champion-fb311c-gen10-vs-v35c-gen115-movetime100
```

## Result

| Control | Pairs | Pentanomial | W-D-L (games) | Elo |
| --- | ---: | --- | --- | --- |
| `movetime=100`, both with tablebases (clock, machine alone, decision) | 600 | [24, 7, 209, 47, 313] | +880 =58 −262 | **+197.9 [+177.1, +220.0]** |

The screening before it, at `nodes=1000` (no tablebases, 600 pairs, seed
`1048576*6022`), was +204.2 (3.11 log above). The clock figure confirms it.

## Consequences

- `NET_CHAMPION` in `experiments/batch/config.sh` is `fb311c-gen10`; steps
  `confirm-4.7` and `portrait-1.12` use it.
- `tk-play`'s default net is `fb311c-gen10`.
- `data/nets/kazakh/fb311c-gen10.safetensors` is versioned in git.
- First 407-wide champion: it can warm-start a campaign and self-play records
  match its input.
- The PlayStrategy bot's default net is **untouched** until roadmap 1.12
  decides (`docs/cli.md`, `python/playstrategy-bot/USAGE.md`).
- `tk-net`'s 237 inference deferred deletion now depends only on the panel nets
  and the bot net (`v35c-gen115`, `v35b-gen75`, `az-p7-gen6`, the `v36-*` nets).
- The opening book is still unmeasured for this champion.

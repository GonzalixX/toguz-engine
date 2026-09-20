# Third-party anchor: `alpha_zero_toguz_Qumalaq`

`third_party/` is fully gitignored (ADR 0013): this repository does not
redistribute third-party code, only the bridge that invokes it. This file
records, in version control, which external commit and checkpoint were
actually used to produce the measurements in `experiments/ELO.md`, since
`third_party/` itself carries no such record on disk.

- **Repository**: [`Eraly-ml/alpha_zero_toguz_Qumalaq`](https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq)
  (per `THIRD_PARTY_NOTICES.md` and ADR 0013).
- **Pinned commit**: `1c4faac94d4d936dfb9b728d9c5021b50753825c` (2026-02-18),
  read from `third_party/alpha_zero_toguz_Qumalaq/.git/refs/heads/main` in
  the main checkout on 2026-09-20. Matches the commit already recorded in
  `THIRD_PARTY_NOTICES.md`.
- **License**: MIT, copyright (c) 2023 Michael Hu (full text in
  `THIRD_PARTY_NOTICES.md`).
- **Checkpoint used**: `checkpoints/training_steps_4800.ckpt`, per
  `experiments/ELO.md` (every external-anchor measurement pins this exact
  checkpoint through the TKP bridge).

## Clone command at this commit

```
git clone https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq third_party/alpha_zero_toguz_Qumalaq
cd third_party/alpha_zero_toguz_Qumalaq
git checkout 1c4faac94d4d936dfb9b728d9c5021b50753825c
```

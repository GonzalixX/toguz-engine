#!/usr/bin/env bash
# Review 3 M6: one headline row (input ablation, 2026-10-05 fb-3.8 n1000) re-run on a build of tag v1.0
# (commit 9b0e98c, target/tag-v1) with the original command and seed. Fixed nodes.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
target/tag-v1/release/tk-arena-cli.exe match --agent az:net=data/nets/kazakh/fb38-new407.safetensors --agent az:net=data/nets/kazakh/fb38-control237.safetensors --ruleset kazakh --tc nodes=1000 --pairs 600 --seed 6301941760 --threads 12 --openings data/openings/kazakh-balanced-600.txt --quiet --out 2026-10-14-paper-tagv1-rerun-fb-3.8-new407-vs-control237-n1000 | tail -1
date -u +"all done %FT%TZ"

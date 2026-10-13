#!/usr/bin/env bash
# 65 vs 76 with diverse continuations (replaces the near-deterministic one-ply self-play of fixed.sh):
# champion against itself, tablebases, no book, 8,000 nodes, from every v1.1 book position at plies 4-6
# below each first move. Pre-stated rule: White's mean score after 65 minus after 76, bootstrap over
# positions, 95 %; 65 is called better only if the interval excludes 0.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/paper-todo; A=target/v1/release/tk-arena-cli; G=az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh
for f in 65 76; do
  n=$(grep -vc '^#' $D/book-under-$f-plies4-6.txt); out=2026-10-13-paper-firstmove$f-book4-6-gen20-selfplay-n8000
  [ -f experiments/results/$out.json ] || $A match --agent $G --agent $G --ruleset kazakh --pairs $n --seed $((1048576*7250)) --openings $D/book-under-$f-plies4-6.txt --tc nodes=8000 --threads 16 --quiet --out $out | tail -1
done
date -u +"all done %FT%TZ"

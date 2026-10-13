#!/usr/bin/env bash
# The champion's node-doubling curve (paper §7.5, roadmap 1.1 protocol on the final engine): fb311c-gen20 with
# tablebases, side A capped at N nodes, side B spends the whole --tc nodes=2N; balanced suite, fixed N, no SPRT.
# Fixed nodes: load-immune; waits for the tablebase timing only so as not to inflate it.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/paper-final; A=target/v1/release/tk-arena-cli
G=az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh
until grep -q "all done" $D/tbgen-time.log 2>/dev/null; do sleep 60; done
k=7260
for spec in "1000 600" "8000 300" "64000 150"; do
  set -- $spec; n=$1; p=$2; out=2026-10-13-paper-doubling-gen20-n$n-vs-n$((2*n))
  [ -f experiments/results/$out.json ] || { date -u +"$out start %FT%TZ"; $A match --agent $G,nodes=$n --agent $G --ruleset kazakh --tc nodes=$((2*n)) --pairs $p --seed $((1048576*k)) --openings data/openings/kazakh-balanced-600.txt --threads 16 --quiet --out $out | tail -1; }
  k=$((k+1))
done
date -u +"all done %FT%TZ"

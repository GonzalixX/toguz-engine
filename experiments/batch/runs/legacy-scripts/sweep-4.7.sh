#!/bin/bash
# roadmap 4.7: c_base sweep at nodes=64000, balanced suite, champion both sides, fixed N (shares machine: fixed nodes)
cd C:/Users/gonza/Documents/Proyectos/toguz
A=experiments/bin47/tk-arena-cli.exe; N=data/nets/kazakh/v35b-gen75.safetensors
k=4400
for cb in 500 2000 19652; do
  k=$((k+1))
  $A match --agent "az:net=$N,c_base=$cb" --agent "az:net=$N" --ruleset kazakh --openings data/openings/kazakh-balanced-600.txt --pairs 150 --seed $((1048576*k)) --tc nodes=64000 --threads 8 --event puct-sweep --out 2026-09-28-puct-cbase$cb-n64000 > experiments/log/puct-cbase$cb.log 2>&1
  echo "cbase $cb $(tail -1 experiments/log/puct-cbase$cb.log | grep -o 'score.*')"
done
echo "SWEEP DONE $(date +%T)"

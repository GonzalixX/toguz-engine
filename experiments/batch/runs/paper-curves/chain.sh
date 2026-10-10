#!/usr/bin/env bash
# Paper data (docs/plans/paper.md): (1) training curve at fixed nodes, every net vs the
# campaign's seed net fb38-new407, nodes=1000, balanced suite, 300 pairs, no tablebases;
# (2) strength vs time: fb36-res3 vs fb311c-gen20 at movetime 300 and 3000, 100 pairs,
# both with tablebases, machine alone. Arena journals each pair (resumable).
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
A=target/v1/release/tk-arena-cli
N=data/nets/kazakh
S=data/openings/kazakh-balanced-600.txt
i=0
for net in fb311c-gen2 fb311c-gen4 fb311c-gen6 fb311c-gen8 fb311c-gen10 fb311c-gen12 fb311c-gen14 fb311c-gen16 fb311c-gen18 fb311c-gen20 v34-gen60 v35b-gen75 v35c-gen115; do
  i=$((i+1))
  out=2026-10-10-paper-curve-$net-vs-fb38-new407-n1000
  [ -f experiments/results/$out.json ] && continue
  date -u +"curve $net start %FT%TZ"
  $A match --agent az:net=$N/$net.safetensors --agent az:net=$N/fb38-new407.safetensors --ruleset kazakh \
    --pairs 300 --seed $((1048576*(7000+i))) --openings $S --tc nodes=1000 --threads 16 --quiet --out $out | tail -1
done
idle() { for k in 1 2 3; do r=$(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' | tr -d '\r'); [ "${r:-100}" -lt 15 ] || return 1; sleep 5; done; }
j=0
for ms in 300 3000; do
  j=$((j+1))
  out=2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime$ms
  [ -f experiments/results/$out.json ] && continue
  until idle; do sleep 60; done
  date -u +"time $ms start %FT%TZ"
  $A match --agent az:net=$N/fb36-res3.safetensors,tb=data/tablebases/kazakh --agent az:net=$N/fb311c-gen20.safetensors,tb=data/tablebases/kazakh \
    --ruleset kazakh --pairs 100 --seed $((1048576*(7100+j))) --openings $S --tc movetime=$ms --threads 8 --quiet --out $out | tail -1
done
date -u +"all done %FT%TZ"

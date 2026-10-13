#!/usr/bin/env bash
# Spec item 5 (joint panel binary mix): re-run one 2026-10-05 pairing on target/v1 (tag v1.0 build) with its
# original command and seed, after the clock queue (fixed nodes; it only waits so as not to load the machine).
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/paper-todo
until grep -q "all done" $D/clock.log; do sleep 120; done
out=2026-10-13-paper-panelcheck-1000-v35c-gen115-vs-fb311c-gen10-v1
[ -f experiments/results/$out.json ] || target/v1/release/tk-arena-cli match --agent az:net=data/nets/kazakh/v35c-gen115.safetensors --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors --ruleset kazakh --tc nodes=1000 --pairs 600 --openings data/openings/kazakh-balanced-600.txt --seed 6423576576 --threads 8 --event panel-1000 --quiet --out $out | tail -1
date -u +"all done %FT%TZ"

#!/usr/bin/env bash
# Paper TODOs, fixed nodes (load-immune; can share the machine with GPU training).
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/paper-todo
until grep -q "all done" experiments/batch/runs/paper-curves/chain.log; do sleep 120; done
A=target/v1/release/tk-arena-cli; T=target/v1/release/tk-tools; N=data/nets/kazakh; S=data/openings/kazakh-balanced-600.txt
run() { out=$1; shift; [ -f experiments/results/$out.json ] && return; date -u +"$out start %FT%TZ"; $A match "$@" --ruleset kazakh --quiet --out $out | tail -1; }
# old binary with the terminal=margin|result option (commit bf1117f, 2026-10-07)
if [ ! -x target/oldterm/release/tk-arena-cli.exe ]; then
  git worktree add -f ../toguz-oldterm bf1117f >/dev/null 2>&1
  (cd ../toguz-oldterm && CARGO_TARGET_DIR=/c/Users/gonza/Documents/Proyectos/toguz/target/oldterm cargo build --release --quiet -p tk-arena-cli) || exit 1
fi
# 1. result-valued terminals vs margin, champion, old binary
OLD=target/oldterm/release/tk-arena-cli
out=2026-10-10-paper-terminal-result-vs-margin-gen20-n1000
[ -f experiments/results/$out.json ] || $OLD match --agent az:net=$N/fb311c-gen20.safetensors,terminal=result --agent az:net=$N/fb311c-gen20.safetensors,terminal=margin --ruleset kazakh --pairs 600 --seed $((1048576*7200)) --openings $S --tc nodes=1000 --threads 16 --quiet --out $out | tail -1
# 2. second suite (selected by fb311c-gen10 from the same 30,000-candidate pool as the first), input ablation and generation step on it
S2=data/openings/kazakh-balanced-600-fb311c.txt
[ -f $S2 ] || $T opening-suite select --in data/openings/kazakh-candidates-fb311c-gen10.txt --out $S2 --max-abs 0.10 --count 600
run 2026-10-10-paper-suite2-fb38-new407-vs-fb38-control237-n1000 --agent az:net=$N/fb38-new407.safetensors --agent az:net=$N/fb38-control237.safetensors --pairs 600 --seed $((1048576*7201)) --openings $S2 --tc nodes=1000 --threads 16
run 2026-10-10-paper-suite2-fb311c-gen20-vs-fb311c-gen10-n1000 --agent az:net=$N/fb311c-gen20.safetensors --agent az:net=$N/fb311c-gen10.safetensors --pairs 600 --seed $((1048576*7202)) --openings $S2 --tc nodes=1000 --threads 16
# 3. value of 1.65 vs 1.76: champion self-play from each first move (white score from the TKN)
run 2026-10-10-paper-opening65-gen20-selfplay-n8000 --agent az:net=$N/fb311c-gen20.safetensors,tb=data/tablebases/kazakh --agent az:net=$N/fb311c-gen20.safetensors,tb=data/tablebases/kazakh --pairs 200 --seed $((1048576*7203)) --openings $D/opening-65.txt --tc nodes=8000 --threads 16
run 2026-10-10-paper-opening76-gen20-selfplay-n8000 --agent az:net=$N/fb311c-gen20.safetensors,tb=data/tablebases/kazakh --agent az:net=$N/fb311c-gen20.safetensors,tb=data/tablebases/kazakh --pairs 200 --seed $((1048576*7204)) --openings $D/opening-76.txt --tc nodes=8000 --threads 16
# 4. champion joins the joint panel (1k, 8k, 64k; 64k lineage only), same DATE as the panel
date -u +"panel start %FT%TZ"
BIN=$A DATE=2026-10-05 BUDGETS="1000 8000 64000" PAIRS="600 300 150" LONG_FROM=64000 \
  NETS_LONG="$N/v34-gen60.safetensors $N/v35b-gen75.safetensors $N/v35c-gen115.safetensors $N/fb311c-gen10.safetensors $N/fb311c-gen20.safetensors" \
  bash experiments/panel.sh $N/v34-gen60.safetensors $N/v33-gen30.safetensors $N/v31-mix075.safetensors $N/az-p7-gen6.safetensors $N/v35b-gen75.safetensors $N/v35c-gen115.safetensors $N/fb38-new407.safetensors $N/fb311c-gen10.safetensors $N/fb311c-gen20.safetensors > $D/panel.log 2>&1
date -u +"all done %FT%TZ"

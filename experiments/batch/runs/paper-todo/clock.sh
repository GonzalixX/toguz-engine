#!/usr/bin/env bash
# Paper TODOs under a clock (machine alone): threads and tablebases on the champion, the book from diverse in-book positions.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/paper-todo
until grep -q "all done" $D/fixed.log && grep -q "all done" $D/train.log && grep -q "all done" $D/train237.log && [ -f $D/bot.done ]; do sleep 120; done
A=target/v1/release/tk-arena-cli; N=data/nets/kazakh; S=data/openings/kazakh-balanced-600.txt; TB=data/tablebases/kazakh; B=data/books/kazakh-fb311c-gen20.tkb
idle() { for k in 1 2 3; do r=$(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' | tr -d '\r'); [ "${r:-100}" -lt 15 ] || return 1; sleep 5; done; }
run() { out=$1; shift; [ -f experiments/results/$out.json ] && return; until idle; do sleep 60; done; date -u +"$out start %FT%TZ"; $A match "$@" --ruleset kazakh --quiet --out $out | tail -1; }
G=az:net=$N/fb311c-gen20.safetensors
run 2026-10-10-paper-threads8-vs-1-gen20-movetime100 --agent $G,tb=$TB,threads=8 --agent $G,tb=$TB --pairs 200 --seed $((1048576*7220)) --openings $S --tc movetime=100 --threads 1
run 2026-10-10-paper-tb-on-vs-off-gen20-movetime100 --agent $G,tb=$TB --agent $G --pairs 200 --seed $((1048576*7221)) --openings $S --tc movetime=100 --threads 8
run 2026-10-10-paper-book-diverse-gen20-movetime100 --agent $G,tb=$TB,book=$B --agent $G,tb=$TB --pairs 300 --seed $((1048576*7222)) --openings $D/book-diverse-300.txt --tc movetime=100 --threads 8
run 2026-10-10-paper-book-diverse-gen20-movetime1000 --agent $G,tb=$TB,book=$B --agent $G,tb=$TB --pairs 100 --seed $((1048576*7223)) --openings $D/book-diverse-300.txt --tc movetime=1000 --threads 8
date -u +"all done %FT%TZ"

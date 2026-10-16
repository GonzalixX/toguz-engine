#!/usr/bin/env bash
# Network by time budget (roadmap §10 item 5, ADR 0016 addendum 2026-10-16): the adaptive agent
# (fb311c-gen20, fb36-res3 at >= 1 s per move) against the champion under a Fischer clock whose
# per-move budgets straddle the threshold (trivial manager: ~6.5 s on move 1, ~1 s at equilibrium).
# Clock match: waits for the 20-25 re-run to finish, stops the PlayStrategy bot, waits for an idle
# machine, restarts the bot at the end.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/netbudget; A=target/release/tk-arena-cli.exe
until grep -q "all done" experiments/batch/runs/ext-9q/rerun.log 2>/dev/null; do sleep 30; done
cp $A $D/tk-arena-cli.exe; A=$D/tk-arena-cli.exe
TB=tb=data/tablebases/kazakh,threads=1,tree_mb=1024
ADAPT="az:net=data/nets/kazakh/fb311c-gen20.safetensors,long_net=data/nets/kazakh/fb36-res3.safetensors,long_ms=1000,$TB"
CHAMP="az:net=data/nets/kazakh/fb311c-gen20.safetensors,$TB"
touch experiments/batch/runs/bot-long/stop
powershell -NoProfile -Command "Get-CimInstance Win32_Process | ? { (\$_.CommandLine -like '*bot.py play*' -or \$_.Name -eq 'tk-engine.exe') } | % { Stop-Process -Id \$_.ProcessId -Force -ea 0 }"
sleep 70
idle() { for k in 1 2 3; do r=$(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' | tr -d '\r'); echo "load $r"; [ "${r:-100}" -lt 15 ] || return 1; sleep 5; done; }
until idle; do sleep 60; done
date -u +"match start %FT%TZ"
$A match --agent "$ADAPT" --agent "$CHAMP" --ruleset kazakh --tc clock=120000+1000 --pairs 100 --seed $((1048576*7400)) --openings data/openings/kazakh-balanced-600.txt --threads 8 --out 2026-10-16-netbudget-adaptive-vs-gen20-clock120+1 2>> $D/match.stderr | tail -2
date -u +"all done %FT%TZ"
rm -f experiments/batch/runs/bot-long/stop
bash experiments/batch/runs/bot-long/bot-long.sh >> experiments/batch/runs/bot-long/runner.log 2>&1

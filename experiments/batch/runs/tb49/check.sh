#!/usr/bin/env bash
# Roadmap 4.9 check: the paper cell (tablebases on vs off, champion, movetime=100, 200 pairs, K 7221) re-run with the
# non-blocking tablebase loads (target/tb49). Clock match: the PlayStrategy bot is stopped for it, restarted after.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/tb49
touch experiments/batch/runs/bot-long/stop
powershell -NoProfile -Command "Get-CimInstance Win32_Process | ? { (\$_.CommandLine -like '*bot.py play*' -or \$_.Name -eq 'tk-engine.exe') } | % { Stop-Process -Id \$_.ProcessId -Force -ea 0 }"
sleep 70
idle() { for k in 1 2 3; do r=$(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' | tr -d '\r'); echo "load $r"; [ "${r:-100}" -lt 15 ] || return 1; sleep 5; done; }
until idle; do sleep 60; done
date -u +"start %FT%TZ"
G=az:net=data/nets/kazakh/fb311c-gen20.safetensors
target/tb49/release/tk-arena-cli.exe match --agent $G,tb=data/tablebases/kazakh --agent $G --ruleset kazakh --tc movetime=100 --pairs 200 --seed $((1048576*7221)) --openings data/openings/kazakh-balanced-600.txt --threads 8 --quiet --out 2026-10-15-roadmap-4.9-tb-on-vs-off-gen20-movetime100-nonblocking | tail -1
date -u +"all done %FT%TZ"
rm -f experiments/batch/runs/bot-long/stop
bash experiments/batch/runs/bot-long/bot-long.sh >> experiments/batch/runs/bot-long/runner.log 2>&1

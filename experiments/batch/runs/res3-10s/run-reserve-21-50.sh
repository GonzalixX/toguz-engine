#!/usr/bin/env bash
# Residual net fb36-res3 vs champion fb311c-gen20 at movetime=10000 (same protocol as the paper's time cells: both
# with tablebases, balanced suite, 8 pairs in parallel). First batch: openings 1-20; an extension plays 21+ separately.
# Clock match: the PlayStrategy bot is stopped for it and restarted after.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
touch experiments/batch/runs/bot-long/stop
powershell -NoProfile -Command "Get-CimInstance Win32_Process | ? { (\$_.CommandLine -like '*bot.py play*' -or \$_.Name -eq 'tk-engine.exe') } | % { Stop-Process -Id \$_.ProcessId -Force -ea 0 }"
sleep 70
idle() { for k in 1 2 3; do r=$(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' | tr -d '\r'); echo "load $r"; [ "${r:-100}" -lt 15 ] || return 1; sleep 5; done; }
until idle; do sleep 60; done
date -u +"start %FT%TZ"
N=data/nets/kazakh; TB=data/tablebases/kazakh
target/reserve/release/tk-arena-cli.exe match --agent az:net=$N/fb36-res3.safetensors,tb=$TB --agent az:net=$N/fb311c-gen20.safetensors,tb=$TB --ruleset kazakh --tc movetime=10000 --pairs 30 --seed $((1048576*7401)) --openings experiments/batch/runs/res3-10s/openings-21-50.txt --threads 8 --quiet --out 2026-10-15-res3-vs-gen20-movetime10000-reserve-p21-50 | tail -1
date -u +"all done %FT%TZ"
rm -f experiments/batch/runs/bot-long/stop
bash experiments/batch/runs/bot-long/bot-long.sh >> experiments/batch/runs/bot-long/runner.log 2>&1

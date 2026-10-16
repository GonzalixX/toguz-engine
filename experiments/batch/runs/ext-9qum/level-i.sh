#!/usr/bin/env bash
# 9qum.com AI level I, 20 pairs (REGISTRATION.md). Stops the PlayStrategy bot, restarts it at the end.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/ext-9qum
touch experiments/batch/runs/bot-long/stop
powershell -NoProfile -Command "Get-CimInstance Win32_Process | ? { (\$_.CommandLine -like '*bot.py play*' -or \$_.Name -eq 'tk-engine.exe') } | % { Stop-Process -Id \$_.ProcessId -Force -ea 0 }"
sleep 70
idle() { for k in 1 2 3; do r=$(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' | tr -d '\r'); echo "load $r"; [ "${r:-100}" -lt 15 ] || return 1; sleep 5; done; }
until idle; do sleep 60; done
date -u +"match start %FT%TZ"
cd python/qum-match
uv run python qum_match.py --name 2026-10-16-level-i-20p --level i --movetime 1000 --pairs 20
echo "exit $?"
cd ../..
date -u +"all done %FT%TZ"
rm -f experiments/batch/runs/bot-long/stop
bash experiments/batch/runs/bot-long/bot-long.sh >> experiments/batch/runs/bot-long/runner.log 2>&1

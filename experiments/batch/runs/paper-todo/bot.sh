#!/usr/bin/env bash
# PlayStrategy: 2 hours of rated matchmaking with the v1 engine (Gonza, 2026-10-10: try it, don't spend resources).
# Starts after the 3 s clock match (so it does not contaminate it); the clock queue waits for bot.done.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/paper-todo
until grep -q "all done" experiments/batch/runs/paper-curves/chain.log; do sleep 60; done
date -u +"bot start %FT%TZ"
(cd python/playstrategy-bot && uv run python bot.py play --engine ../../target/v1/release/tk-engine.exe --matchmaking --mm-rated --mm-clock 5+2) > $D/bot.log 2>&1 &
sleep 7200
powershell -NoProfile -Command "Get-CimInstance Win32_Process | ? { \$_.CommandLine -like '*bot.py play*' -and \$_.Name -ne 'bash.exe' } | % { Stop-Process -Id \$_.ProcessId -Force }"
sleep 5
date -u +"bot stop %FT%TZ"
touch $D/bot.done

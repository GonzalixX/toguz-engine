#!/usr/bin/env bash
# PlayStrategy: several days connected (Gonza, 2026-10-13), rated 5+2, at most one outgoing challenge per hour,
# incoming challenges accepted as usual. Waits for the paper's clock queue (and its panel check) so it cannot
# contaminate them. Stop it before any movetime=/clock= measurement or bench:
#   powershell -NoProfile -Command "Get-CimInstance Win32_Process | ? { $_.CommandLine -like '*bot.py play*' } | % { Stop-Process -Id $_.ProcessId -Force }"
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/bot-long
until grep -q "all done" experiments/batch/runs/paper-todo/panelcheck.log 2>/dev/null; do sleep 120; done
grep -q "unanswered: cancelling, cooling down" python/playstrategy-bot/matchmaking.py || { echo "matchmaking.py lacks the unanswered cooldown: pull main first"; exit 1; }
date -u +"bot-long start %FT%TZ"
cd python/playstrategy-bot && uv run python bot.py play --engine ../../target/v1/release/tk-engine.exe --matchmaking --mm-rated --mm-clock 5+2 --mm-interval 3600 >> ../../$D/bot.log 2>&1

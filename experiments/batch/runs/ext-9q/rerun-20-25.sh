#!/usr/bin/env bash
# Review 4, N3: the six openings of pairs 20-25 re-played on an idle machine, as a check (not a
# replacement). Same agents, build and clock as match25.sh. The PlayStrategy bot is stopped first and
# restarted at the end.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/ext-9q; A=target/v1/release/tk-arena-cli.exe
E=C:/Users/gonza/Documents/Proyectos/ext/9Qumalaqv2; X=C:/Users/gonza/Documents/Proyectos/toguz/python/tkp-9qumalaqv2
Q="tkp:cmd=uv,args=run;--project;$X;python;$X/tkp_9qumalaqv2.py;--engine;$E/target/release/togyzkumalaq-engine.exe;--cwd;$E/engine;--margin-ms;50,Threads=1,Hash=1024,timeout=15000"
O="az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh,threads=1,tree_mb=1024"
touch experiments/batch/runs/bot-long/stop
powershell -NoProfile -Command "Get-CimInstance Win32_Process | ? { (\$_.CommandLine -like '*bot.py play*' -or \$_.Name -eq 'tk-engine.exe') } | % { Stop-Process -Id \$_.ProcessId -Force -ea 0 }"
sleep 70
idle() { for k in 1 2 3; do r=$(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' | tr -d '\r'); echo "load $r"; [ "${r:-100}" -lt 15 ] || return 1; sleep 5; done; }
until idle; do sleep 60; done
date -u +"rerun start %FT%TZ"
$A match --agent "$O" --agent "$Q" --ruleset kazakh --tc movetime=1000 --pairs 6 --seed $((1048576*7301)) --openings $D/rerun-20-25-openings.txt --threads 1 --out 2026-10-16-ext-9q-rerun-pairs20-25-movetime1000 2>> $D/rerun.stderr | tail -2
date -u +"all done %FT%TZ"
rm -f experiments/batch/runs/bot-long/stop
bash experiments/batch/runs/bot-long/bot-long.sh >> experiments/batch/runs/bot-long/runner.log 2>&1

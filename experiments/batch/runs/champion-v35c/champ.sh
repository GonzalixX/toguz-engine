#!/bin/bash
cd /c/Users/gonza/Documents/Proyectos/toguz
until ls experiments/batch/runs/3.8-match/full-*/exit_code >/dev/null 2>&1; do sleep 30; done
D=experiments/batch/runs/champion-v35c
for t in $(seq 1 60); do
  ok=1; r=""
  for i in 1 2 3; do l=$(powershell -NoProfile -Command "(Get-CimInstance Win32_Processor).LoadPercentage" | tr -d '\r'); r="$r $l"; [ "$l" -ge 15 ] && ok=0; done
  echo "$(date -u +%T) load:$r" >> $D/idle.txt
  [ $ok = 1 ] && break; sleep 30
done
CMD="./target/release/tk-arena-cli match --agent az:net=data/nets/kazakh/v35c-gen115.safetensors,tb=data/tablebases/kazakh --agent az:net=data/nets/kazakh/v35b-gen75.safetensors,tb=data/tablebases/kazakh --ruleset kazakh --pairs 600 --seed $((1048576*6090)) --openings data/openings/kazakh-balanced-600.txt --tc movetime=100 --threads 8 --event champion-v35c-vs-v35b --out 2026-10-06-champion-v35c-gen115-vs-v35b-gen75-movetime100"
echo "$CMD" > $D/command.txt
date -u +%FT%TZ > $D/start_utc
$CMD > $D/run.log 2>&1
echo $? > $D/exit_code

#!/bin/bash
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/terminal-value-decision
for t in $(seq 1 60); do
  ok=1; r=""
  for i in 1 2 3; do l=$(powershell -NoProfile -Command "(Get-CimInstance Win32_Processor).LoadPercentage" | tr -d '\r'); r="$r $l"; [ "$l" -ge 15 ] && ok=0; done
  echo "$(date -u +%T) load:$r" >> $D/idle.txt
  [ $ok = 1 ] && break; sleep 30
done
CMD="./target/tv/release/tk-arena-cli match --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh,terminal=result --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh,terminal=margin --ruleset kazakh --pairs 600 --seed $((1048576*6501)) --openings data/openings/kazakh-balanced-600.txt --tc movetime=100 --threads 8 --event terminal-value-decision --out 2026-10-07-terminal-result-vs-margin-movetime100"
echo "$CMD" > $D/command.txt
date -u +%FT%TZ > $D/start_utc
$CMD > $D/run.log 2>&1
echo $? > $D/exit_code

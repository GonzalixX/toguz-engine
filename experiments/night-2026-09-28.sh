#!/bin/bash
# Overnight queue 2026-09-28: clock measurements alone, then campaign v35b.
R=C:/Users/gonza/Documents/Proyectos/toguz; cd $R
A=$R/experiments/nightbin/tk-arena-cli.exe; N=$R/data/nets/kazakh; TB=$R/data/tablebases/kazakh
S=$R/data/openings/kazakh-balanced-600.txt
idle() { # 3 consecutive load readings < 15 %, no cargo/rustc
  local ok=0
  while [ $ok -lt 3 ]; do
    l=$(powershell -NoProfile -c "(Get-CimInstance Win32_Processor).LoadPercentage" | tr -d '\r ')
    if [ "${l:-100}" -lt 15 ] && ! tasklist | grep -qiE "cargo|rustc|python|tk-selfplay"; then ok=$((ok+1)); else ok=0; fi
    sleep 20
  done; echo "idle ok $(date +%T) load=$l"; }
run() { idle; echo "START $1 $(date +%T)"; $A match "${@:2}" --ruleset kazakh --openings $S --threads 8 --out 2026-09-28-$1 > experiments/log/night-$1.log 2>&1; echo "END $1 $(date +%T) rc=$?"; tail -1 experiments/log/night-$1.log | grep -o "score.*"; }
run v35b-gen75-vs-v34-gen60-mt100-tb --agent "az:net=$N/v35b-gen75.safetensors,tb=$TB" --agent "az:net=$N/v34-gen60.safetensors,tb=$TB" --pairs 600 --seed $((1048576*4201)) --tc movetime=100
run res3-vs-mlp256-mt100 --agent "az:net=$N/v36-res3-w10.safetensors" --agent "az:net=$N/v36-mlp256x2-w10.safetensors" --pairs 300 --seed $((1048576*4202)) --tc movetime=100
run mlp512-vs-mlp256-mt100 --agent "az:net=$N/v36-mlp512x2-w10.safetensors" --agent "az:net=$N/v36-mlp256x2-w10.safetensors" --pairs 300 --seed $((1048576*4203)) --tc movetime=100
run res3-vs-mlp256-mt1600 --agent "az:net=$N/v36-res3-w10.safetensors" --agent "az:net=$N/v36-mlp256x2-w10.safetensors" --pairs 150 --seed $((1048576*4204)) --tc movetime=1600
echo "CLOCK DONE $(date +%T)"
# campaign v35b continues with main's latest code (EMA, suite gate) if its PRs merged
git pull -q && cargo build --release --quiet -p tk-selfplay -p tk-arena-cli && echo "built $(git log --oneline -1)"
if ./target/release/tk-arena-cli match --help | grep -q -- "--openings" && grep -q "ema_decay" python/az/train_az.py; then
  env WARM_START=1 WINDOW=4 GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0 GAMES=18000 PREFIX=v35b SIMS=128 \
    experiments/az-campaign.sh 76 95 data/nets/kazakh/v35b-gen75.safetensors --value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine
else echo "main lacks suite/EMA; campaign not started"; fi
echo "NIGHT DONE $(date +%T)"

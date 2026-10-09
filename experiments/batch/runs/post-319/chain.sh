#!/usr/bin/env bash
# 2026-10-09: 4.8 speed bench (main vs branch, separate target dirs), 3.19 decision,
# 3.21 int8 bench + decision. Every step with the machine alone.
set -u
ROOT=/c/Users/gonza/Documents/Proyectos
D=$ROOT/toguz/experiments/batch/runs/post-319
idle() { for i in 1 2 3; do r=$(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' | tr -d '\r'); [ "${r:-100}" -lt 15 ] || return 1; sleep 5; done; }
export TK_BENCH_NET=$ROOT/toguz/data/nets/kazakh/fb311c-gen10.safetensors
F='mcts_gumbel_threads(_200k)?/(startpos|ply040|ply090)/(1|8)$'
(cd $ROOT/toguz-benchbase && CARGO_TARGET_DIR=$ROOT/toguz/target/bench-base cargo bench -p tk-benches --bench mcts --no-run --quiet) || exit 1
(cd $ROOT/toguz-48 && CARGO_TARGET_DIR=$ROOT/toguz/target/bench48-new cargo bench -p tk-benches --bench mcts --no-run --quiet) || exit 1
(cd $ROOT/toguz-int8 && CARGO_TARGET_DIR=$ROOT/toguz/target/int8 cargo build --release --quiet -p tk-arena-cli && CARGO_TARGET_DIR=$ROOT/toguz/target/int8 cargo bench -p tk-benches --bench mcts --no-run --quiet) || exit 1
until idle; do sleep 60; done
date -u +"bench48 start %FT%TZ"
(cd $ROOT/toguz-benchbase && CARGO_TARGET_DIR=$ROOT/toguz/target/bench-base cargo bench -p tk-benches --bench mcts -- "$F") > $D/bench-main.txt 2>&1
(cd $ROOT/toguz-48 && CARGO_TARGET_DIR=$ROOT/toguz/target/bench48-new cargo bench -p tk-benches --bench mcts -- "$F") > $D/bench-4.8.txt 2>&1
date -u +"bench48 done %FT%TZ"
cd $ROOT/toguz
until idle; do sleep 60; done
date -u +"decision 3.19 start %FT%TZ"
target/post66/release/tk-arena-cli match \
  --agent az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh \
  --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh \
  --ruleset kazakh --pairs 600 --seed $((1048576*6200)) --openings data/openings/kazakh-balanced-600.txt \
  --tc movetime=100 --threads 8 --event champion-fb311c-gen20-vs-fb311c-gen10 \
  --out 2026-10-09-champion-fb311c-gen20-vs-fb311c-gen10-movetime100 > $D/decision-3.19.txt 2>&1
date -u +"decision 3.19 done %FT%TZ"
until idle; do sleep 60; done
date -u +"int8 bench start %FT%TZ"
(cd $ROOT/toguz-int8 && CARGO_TARGET_DIR=$ROOT/toguz/target/int8 cargo bench -p tk-benches --bench mcts -- 'net_evaluate/') > $D/bench-int8.txt 2>&1
date -u +"int8 bench done %FT%TZ"
until idle; do sleep 60; done
date -u +"int8 decision start %FT%TZ"
target/int8/release/tk-arena-cli match \
  --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh,quant=int8 \
  --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh \
  --ruleset kazakh --pairs 600 --seed $((1048576*6210)) --openings data/openings/kazakh-balanced-600.txt \
  --tc movetime=100 --threads 8 --event 3.21-int8-vs-f32 --out 2026-10-09-3.21-int8-vs-f32-movetime100 > $D/decision-int8.txt 2>&1
date -u +"all done %FT%TZ"

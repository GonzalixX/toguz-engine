#!/usr/bin/env bash
# 2026-10-13: replaces train.sh + train237.sh (same cells, same commands) with a memory-aware order.
# T1 alone thrashed: its 4 windows are 14.3 GB memory-mapped on a 15.3 GB machine. The two 237-wide
# trainings share one 7.6 GB window set, so they run together first (shared page cache); then T1 and
# T2 one at a time. Each match starts as soon as its nets exist (fixed nodes, below-normal priority).
# Python runs unbuffered (-u) so the logs show progress. Writes "all done" to train.log and train237.log.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/paper-todo; R=/c/Users/gonza/Documents/Proyectos/toguz
N=$R/data/nets/kazakh; A=target/v1/release/tk-arena-cli; S=data/openings/kazakh-balanced-600.txt; AR=$R/data/archive/datasets/kazakh
m() { out=$1; shift; [ -f experiments/results/$out.json ] || $A match "$@" --ruleset kazakh --pairs 600 --openings $S --tc nodes=1000 --threads 16 --quiet --out $out | tail -1; }
W237="$AR/selfplay-v35b-gen92.tksp $AR/selfplay-v35b-gen93.tksp $AR/selfplay-v35b-gen94.tksp $AR/selfplay-v35b-gen95.tksp"
C237="--epochs 24 --patience 5 --lr 1e-3 --lr-schedule cosine --value-mix 0.75"
date -u +"A (237 s1 + w344 in parallel) start %FT%TZ"
[ -f $N/fb38-control237-s1.safetensors ] || (cd ../toguz-old237/python/az && uv run python -u train_az.py --dataset $W237 --out $N/fb38-control237-s1 $C237 --seed 1) > $D/train-237-s1.log 2>&1 &
[ -f $N/fb38-control237-w344.safetensors ] || (cd ../toguz-old237/python/az && uv run python -u train_az.py --dataset $W237 --out $N/fb38-control237-w344 $C237 --hidden 344 256 --seed 0) > $D/train-237-w344.log 2>&1 &
wait
[ -f $N/fb38-control237-s1.safetensors ] && [ -f $N/fb38-control237-w344.safetensors ] || { echo "237 training failed"; exit 1; }
date -u +"A done %FT%TZ"
( m 2026-10-10-paper-seed1-fb38-new407-vs-fb38-control237-s1-n1000 --agent az:net=$N/fb38-new407.safetensors --agent az:net=$N/fb38-control237-s1.safetensors --seed $((1048576*7230))
  m 2026-10-10-paper-capacity-fb38-new407-vs-fb38-control237-w344-n1000 --agent az:net=$N/fb38-new407.safetensors --agent az:net=$N/fb38-control237-w344.safetensors --seed $((1048576*7232))
  m 2026-10-10-paper-capacity-fb38-control237-w344-vs-fb38-control237-n1000 --agent az:net=$N/fb38-control237-w344.safetensors --agent az:net=$N/fb38-control237.safetensors --seed $((1048576*7233))
  m 2026-10-13-paper-seed-fb38-control237-s1-vs-fb38-control237-n1000 --agent az:net=$N/fb38-control237-s1.safetensors --agent az:net=$N/fb38-control237.safetensors --seed $((1048576*7234)) ) > $D/matches-237.log 2>&1 &
M1=$!
date -u +"T1 train start %FT%TZ"
[ -f $N/fb311c-gen20-e12.safetensors ] || (cd python/az && uv run python -u train_az.py --dataset $AR/selfplay-fb311c-gen17.tksp $AR/selfplay-fb311c-gen18.tksp $AR/selfplay-fb311c-gen19.tksp $AR/selfplay-fb311c-gen20.tksp --out ../../data/nets/kazakh/fb311c-gen20-e12 --init ../../data/nets/kazakh/fb311c-gen19.safetensors --epochs 12 --patience 12 --lr 3e-4 --lr-schedule cosine --value-mix 0.75 --seed 0) > $D/train-e12.log 2>&1 || { echo "T1 failed"; exit 1; }
( m 2026-10-10-paper-e12-gen20-vs-gen20-n1000 --agent az:net=$N/fb311c-gen20-e12.safetensors --agent az:net=$N/fb311c-gen20.safetensors --seed $((1048576*7210)) ) > $D/matches-e12.log 2>&1 &
M2=$!
date -u +"T2 train start %FT%TZ"
[ -f $N/fb38-new407-s1.safetensors ] || (cd python/az && uv run python -u train_az.py --dataset $AR/selfplay-v38-gen1.tksp $AR/selfplay-v38-gen2.tksp $AR/selfplay-v38-gen3.tksp $AR/selfplay-v38-gen4.tksp --out ../../data/nets/kazakh/fb38-new407-s1 --epochs 24 --patience 5 --lr 1e-3 --lr-schedule cosine --value-mix 0.75 --seed 1) > $D/train-s1.log 2>&1 || { echo "T2 failed"; exit 1; }
wait $M1 $M2
for b in fb38-control237 fb38-new407; do
  out=2026-10-10-paper-seed1-fb38-new407-s1-vs-$b-n1000
  [ -f experiments/results/$out.json ] || $A match --agent az:net=$N/fb38-new407-s1.safetensors --agent az:net=$N/$b.safetensors --ruleset kazakh --pairs 600 --seed $((1048576*7211)) --openings $S --tc nodes=1000 --threads 16 --quiet --out $out | tail -1
done
m 2026-10-10-paper-seed1-fb38-new407-s1-vs-fb38-control237-s1-n1000 --agent az:net=$N/fb38-new407-s1.safetensors --agent az:net=$N/fb38-control237-s1.safetensors --seed $((1048576*7231))
date -u +"all done %FT%TZ" | tee -a $D/train.log >> $D/train237.log
date -u +"all done %FT%TZ"

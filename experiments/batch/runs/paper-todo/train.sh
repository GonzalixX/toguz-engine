#!/usr/bin/env bash
# Paper TODOs needing GPU training (can share the machine with fixed-node matches).
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
until grep -q "all done" experiments/batch/runs/paper-curves/chain.log; do sleep 120; done
N=data/nets/kazakh; A=target/v1/release/tk-arena-cli; S=data/openings/kazakh-balanced-600.txt
# T1. More epochs per generation (roadmap 3.22): generation 20 retrained with 12 epochs instead of 6.
if [ ! -f $N/fb311c-gen20-e12.safetensors ]; then
  date -u +"T1 train start %FT%TZ"
  (cd python/az && uv run python train_az.py --dataset /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen17.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen18.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen19.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen20.tksp     --out ../../$N/fb311c-gen20-e12 --init ../../$N/fb311c-gen19.safetensors --epochs 12 --patience 12 --lr 3e-4 --lr-schedule cosine --value-mix 0.75 --seed 0) > experiments/batch/runs/paper-todo/train-e12.log 2>&1 || exit 1
fi
out=2026-10-10-paper-e12-gen20-vs-gen20-n1000
[ -f experiments/results/$out.json ] || $A match --agent az:net=$N/fb311c-gen20-e12.safetensors --agent az:net=$N/fb311c-gen20.safetensors --ruleset kazakh --pairs 600 --seed $((1048576*7210)) --openings $S --tc nodes=1000 --threads 16 --quiet --out $out | tail -1
# T2. Second training seed for the 407-wide arm of the input ablation (same data and recipe as fb38-new407, seed 1).
if [ ! -f $N/fb38-new407-s1.safetensors ]; then
  date -u +"T2 train start %FT%TZ"
  (cd python/az && uv run python train_az.py --dataset /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-v38-gen1.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-v38-gen2.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-v38-gen3.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-v38-gen4.tksp     --out ../../$N/fb38-new407-s1 --epochs 24 --patience 5 --lr 1e-3 --lr-schedule cosine --value-mix 0.75 --seed 1) > experiments/batch/runs/paper-todo/train-s1.log 2>&1 || exit 1
fi
for b in fb38-control237 fb38-new407; do
  out=2026-10-10-paper-seed1-fb38-new407-s1-vs-$b-n1000
  [ -f experiments/results/$out.json ] || $A match --agent az:net=$N/fb38-new407-s1.safetensors --agent az:net=$N/$b.safetensors --ruleset kazakh --pairs 600 --seed $((1048576*7211)) --openings $S --tc nodes=1000 --threads 16 --quiet --out $out | tail -1
done
date -u +"all done %FT%TZ"

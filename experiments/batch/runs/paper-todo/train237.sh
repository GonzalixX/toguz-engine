#!/usr/bin/env bash
# Paper TODOs: the 237-wide arm of the input ablation, retrained with the trainer of commit 88c7412
# (the one that trained fb38-control237; 237-wide training was removed afterwards) on the same data
# (v35b gens 92-95): (a) seed 1, (b) equal-parameter control: first hidden layer 344 instead of 256
# (trunk ~170k weights, like the 407-wide net), seed 0.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
until grep -q "all done" experiments/batch/runs/paper-todo/train.log; do sleep 120; done
N=/c/Users/gonza/Documents/Proyectos/toguz/data/nets/kazakh; A=target/v1/release/tk-arena-cli; S=data/openings/kazakh-balanced-600.txt
[ -d ../toguz-old237 ] || git worktree add -f ../toguz-old237 88c7412 > /dev/null 2>&1
W="/c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-v35b-gen92.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-v35b-gen93.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-v35b-gen94.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-v35b-gen95.tksp"
COMMON="--epochs 24 --patience 5 --lr 1e-3 --lr-schedule cosine --value-mix 0.75"
[ -f $N/fb38-control237-s1.safetensors ] || (cd ../toguz-old237/python/az && uv run python train_az.py --dataset $W --out $N/fb38-control237-s1 $COMMON --seed 1) > experiments/batch/runs/paper-todo/train-237-s1.log 2>&1 || exit 1
[ -f $N/fb38-control237-w344.safetensors ] || (cd ../toguz-old237/python/az && uv run python train_az.py --dataset $W --out $N/fb38-control237-w344 $COMMON --hidden 344 256 --seed 0) > experiments/batch/runs/paper-todo/train-237-w344.log 2>&1 || exit 1
m() { out=$1; shift; [ -f experiments/results/$out.json ] || $A match "$@" --ruleset kazakh --pairs 600 --openings $S --tc nodes=1000 --threads 16 --quiet --out $out | tail -1; }
m 2026-10-10-paper-seed1-fb38-new407-vs-fb38-control237-s1-n1000 --agent az:net=$N/fb38-new407.safetensors --agent az:net=$N/fb38-control237-s1.safetensors --seed $((1048576*7230))
m 2026-10-10-paper-seed1-fb38-new407-s1-vs-fb38-control237-s1-n1000 --agent az:net=$N/fb38-new407-s1.safetensors --agent az:net=$N/fb38-control237-s1.safetensors --seed $((1048576*7231))
m 2026-10-10-paper-capacity-fb38-new407-vs-fb38-control237-w344-n1000 --agent az:net=$N/fb38-new407.safetensors --agent az:net=$N/fb38-control237-w344.safetensors --seed $((1048576*7232))
m 2026-10-10-paper-capacity-fb38-control237-w344-vs-fb38-control237-n1000 --agent az:net=$N/fb38-control237-w344.safetensors --agent az:net=$N/fb38-control237.safetensors --seed $((1048576*7233))
date -u +"all done %FT%TZ"

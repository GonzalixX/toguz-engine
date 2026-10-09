#!/usr/bin/env bash
# Roadmap 3.6 (reduced): residual net (256 + 3 blocks) from scratch on fb311c gens 15-20 (407 wide),
# same recipe as the 2026-09-28 size screen (24 epochs, cosine, lr 1e-3, value-mix 0.75), current loss.
cd /c/Users/gonza/Documents/Proyectos/toguz/python/az
date -u +"start %FT%TZ"
uv run python train_az.py --dataset /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen15.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen16.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen17.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen18.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen19.tksp /c/Users/gonza/Documents/Proyectos/toguz/data/archive/datasets/kazakh/selfplay-fb311c-gen20.tksp    --out ../../data/nets/kazakh/fb36-res3 --hidden 256 --res-blocks 3 --epochs 24 --patience 24   --lr 1e-3 --lr-schedule cosine --value-mix 0.75 --seed 0
date -u +"done %FT%TZ"

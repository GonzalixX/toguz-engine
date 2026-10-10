#!/bin/bash
# roadmap 3.5 + v35: two 5-generation branches from v34-gen60, 64 vs 128 self-play simulations
cd C:/Users/gonza/Documents/Proyectos/toguz
common="WARM_START=1 WINDOW=4 GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0 GAMES=18000"
env $common PREFIX=v35a SIMS=64 experiments/az-campaign.sh 61 65 data/nets/kazakh/v34-gen60.safetensors --value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine
echo "A DONE $(date +%T)"
env $common PREFIX=v35b SIMS=128 experiments/az-campaign.sh 61 65 data/nets/kazakh/v34-gen60.safetensors --value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine
echo "B DONE $(date +%T)"

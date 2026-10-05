#!/bin/bash
# roadmap 3.11: continuous training with a catastrophe-only gate and a growing window (8)
cd C:/Users/gonza/Documents/Proyectos/toguz
env WARM_START=1 WINDOW=8 GATE_PAIRS=200 GATE_MIN_PAIRS=50 GATE_ELO0=-50 GATE_ELO1=-10 GATE_ACCEPT=not-h0 GAMES=18000 PREFIX=v35c SIMS=128 \
  experiments/az-campaign.sh 96 115 data/nets/kazakh/v35b-gen95.safetensors --value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine
echo "V35C DONE $(date +%T)"

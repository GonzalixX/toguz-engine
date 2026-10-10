#!/bin/bash
cd C:/Users/gonza/Documents/Proyectos/toguz
env WARM_START=1 WINDOW=4 GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0 GAMES=18000 PREFIX=v35b SIMS=128 \
  experiments/az-campaign.sh 76 95 data/nets/kazakh/v35b-gen75.safetensors --value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine
echo "V35B2 DONE $(date +%T)"

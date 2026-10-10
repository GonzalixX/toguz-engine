#!/bin/bash
# roadmap 3.5: 128 simulations won the 5-generation A/B; v35 keeps running with it
cd C:/Users/gonza/Documents/Proyectos/toguz
env WARM_START=1 WINDOW=4 GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0 GAMES=18000 PREFIX=v35b SIMS=128 \
  experiments/az-campaign.sh 66 75 data/nets/kazakh/v35b-gen65.safetensors --value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine
echo "V35B DONE $(date +%T)"

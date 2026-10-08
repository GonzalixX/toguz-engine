#!/bin/bash
# Stops confirm-4.7 once the c750k result exists (cell11 dropped 2026-10-07, Gonza: cut the batch).
cd /c/Users/gonza/Documents/Proyectos/toguz
R=experiments/results/2026-10-05-fb-4.7-cbase2000-vs-const-n750k.json
until [ -f "$R" ]; do sleep 30; done
sleep 20
experiments/batch/batch.sh confirm-4.7 stop >> experiments/batch/runs/confirm-4.7/stop-after-c750k.log 2>&1
date -u >> experiments/batch/runs/confirm-4.7/stop-after-c750k.log

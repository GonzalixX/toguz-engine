#!/usr/bin/env bash
# Keeps every self-play dataset for the paper (Gonza 2026-10-09): az-campaign.sh
# deletes datasets that leave its training window; a hard link in
# data/archive/datasets/ keeps the data alive (no extra space while both exist).
cd /c/Users/gonza/Documents/Proyectos/toguz
A=data/archive/datasets/kazakh
mkdir -p $A
while true; do
  for f in data/datasets/kazakh/*.tksp; do
    [ -f "$f" ] || continue
    b=$(basename "$f")
    [ -e "$A/$b" ] && continue
    w=$(cygpath -w "$PWD/$A/$b"); t=$(cygpath -w "$PWD/$f")
    powershell -NoProfile -Command "New-Item -ItemType HardLink -Path '$w' -Target '$t' | Out-Null" && echo "$(date -u +%FT%TZ) linked $b"
  done
  grep -q "all done" experiments/batch/runs/fb311c-continue.log 2>/dev/null && [ "${1:-}" != loop ] && break
  sleep 60
done

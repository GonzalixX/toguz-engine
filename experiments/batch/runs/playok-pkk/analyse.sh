#!/usr/bin/env bash
# 2026-10-18: fixed-node review of the three games lost to pkk1316g on PlayOK (5m+2s).
# Book off (BookFile empty), tablebases on (repo data/ found), Threads=8 (reproduces 1 thread at
# fixed nodes), TreeMB=1024 (fits 4M simulations). Both networks the engine plays: fb311c-gen20
# (NetFile, moves < 1 s) and fb36-res3 (LongNetFile, moves >= 1 s). Load-immune (fixed nodes).
# Usage: bash analyse.sh <dir holding copies of tk-play.exe and tk-engine.exe> (copied from
# target/release on 2026-10-18 so a rebuild cannot change them mid-run).
# The 2026-10-18 run read the byte-identical originals in data/games/playok/ (gitignored).
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/playok-pkk; B="$1"
for net in fb311c-gen20 fb36-res3; do
  for g in playok-101-20261018-131126-g1-110 playok-101-20261018-132147-g1-62 playok-101-20261018-132700-g2-123; do
    [ -s $D/$g.$net.txt ] && continue
    date -u +"start $g $net %FT%TZ"
    "$B/tk-play.exe" analyse --tkn experiments/results/manual/2026-10-18_$g.tkn --engine "$B/tk-engine.exe" \
      --opt BookFile= --opt Threads=8 --opt TreeMB=1024 --opt NetFile=data/nets/kazakh/$net.safetensors \
      --tc nodes=4000000 --threshold 1.0 > $D/$g.$net.tmp 2>> $D/analyse.stderr && mv $D/$g.$net.tmp $D/$g.$net.txt
  done
done
date -u +"all done %FT%TZ"

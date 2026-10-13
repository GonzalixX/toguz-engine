#!/usr/bin/env bash
# Appendix D: wall-clock time to generate the kazakh tablebases s = 0..7 from scratch (binary of main d7d8fcc,
# into a scratch dir that is deleted afterwards). Shares the machine only with the idle PlayStrategy bot.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
D=experiments/batch/runs/paper-final; OUT=/c/Users/gonza/tbgen-scratch
rm -rf $OUT; mkdir -p $OUT
for k in 1 2 3; do echo "load $(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' | tr -d '\r')"; done
t0=$(date +%s); date -u +"start %FT%TZ"
target/release/tk-tbgen.exe --ruleset kazakh --from-layer 0 --to-layer 7 --out-dir $OUT 2>&1 | tail -n 20
t1=$(date +%s); date -u +"end %FT%TZ"; echo "elapsed_s $((t1-t0))"
du -sb $OUT/kazakh | cut -f1 | sed 's/^/bytes /'
rm -rf $OUT
date -u +"all done %FT%TZ"

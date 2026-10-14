#!/usr/bin/env bash
# Live score of the 9Qumalaqv2 pilot / match from the arena journal (champion's point of view).
cd /c/Users/gonza/Documents/Proyectos/toguz
for J in experiments/results/2026-10-14-ext-9q-pilot-n10-movetime1000.journal.0 \
         experiments/results/2026-10-14-ext-9q-champion-vs-9qumalaqv2-movetime1000.journal.0; do
  [ -f "$J" ] || continue
  awk -v name="$J" '
    /^\[White "/ { w = ($0 ~ /az:net/) ? "C" : "Q" }
    /^\[Result "/ { r = $0; gsub(/.*Result "|".*/, "", r)
      if (r == "1/2-1/2") d++; else if ((r == "1-0") == (w == "C")) win++; else loss++ }
    /^\[Termination "/ { t = $0; gsub(/.*Termination "|".*/, "", t); term[t]++ }
    /^pair / { p++ }
    END { n = win + d + loss
      printf "%s\n  games %d (pairs started %d)  champion W-D-L %d-%d-%d  score %.3f\n", name, n, p, win, d, loss, n ? (win + d/2)/n : 0
      for (k in term) printf "  %s: %d\n", k, term[k] }' "$J"
done

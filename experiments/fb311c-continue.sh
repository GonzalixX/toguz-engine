#!/usr/bin/env bash
# Continue the champion's campaign (fb311c, roadmap 3.19) from gen 11 with the
# current recipe and search (1.14 result-valued terminals, 4.7 c_base=2000),
# same settings as gens 1-10 (experiments/fb311c-campaign-config.json) except
# 16 threads (machine alone). Waits for the threads-4.3 clock chain first.
# Gen 11 runs alone as the pilot; 12-20 follow only if it finished cleanly in
# under an hour.
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz
CHAIN_LOG=${CHAIN_LOG:?path of the 4.3 chain log}
until grep -q "all done" "$CHAIN_LOG"; do sleep 120; done
date -u +"chain done %FT%TZ, building"
export CARGO_TARGET_DIR=target/post66
cargo build --release --quiet -p tk-selfplay -p tk-arena-cli || exit 1
B=$CARGO_TARGET_DIR/release
run() {
  env SELFPLAY_BIN=$B/tk-selfplay ARENA_BIN=$B/tk-arena-cli WARM_START=1 WINDOW=4 \
    GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0 GAMES=18000 SIMS=128 THREADS=16 GATE_THREADS=16 \
    PREFIX=fb311c experiments/az-campaign.sh "$1" "$2" "$3" \
    --value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine
}
champ() { tail -1 experiments/fb311c-campaign-kazakh.csv | awk -F, '{print $(NF-1)}'; }
date -u +"gen 11 (pilot) start %FT%TZ"
run 11 11 data/nets/kazakh/fb311c-gen10.safetensors || exit 1
last=$(tail -1 experiments/fb311c-campaign-kazakh.csv)
echo "pilot row: $last"
case "$last" in 11,*) ;; *) echo "pilot did not write gen 11"; exit 1 ;; esac
secs=$(echo "$last" | awk -F, '{print $NF}')
[ "$secs" -lt 3600 ] || { echo "pilot too slow: ${secs}s"; exit 1; }
date -u +"gens 12-20 start %FT%TZ, champion $(champ)"
run 12 20 "data/nets/kazakh/$(champ)" || exit 1
date -u +"all done %FT%TZ, champion $(champ)"

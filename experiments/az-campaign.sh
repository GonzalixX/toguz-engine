#!/usr/bin/env bash
# Campana generacional de AlphaZero para el agente `az` (Fase 5, Paso 6).
#
# Cada generacion: autojuego guiado por la mejor red actual -> entrenamiento ->
# partido contra la generacion anterior -> una linea en el registro. Pensado
# para dejarlo corriendo sin supervision; el analisis se hace despues sobre
# `<red>.train.json` y sobre el CSV que escribe aqui.
#
# Uso:
#   experiments/az-campaign.sh <primera_gen> <ultima_gen> <red_inicial.onnx> [args de train_az.py...]
#
# Ejemplo:
#   experiments/az-campaign.sh 3 12 experiments/nets/kazakh/az-v2.onnx \
#       --w-result 1.0 --w-margin 0.01
#
# Los datasets pesan ~1,6 GB cada uno; solo se conservan los dos ultimos.
set -u

FIRST_GEN="$1"; LAST_GEN="$2"; SEED_NET="$3"; shift 3
TRAIN_ARGS=("$@")

RULESET=kazakh
GAMES=18000
SIMS=64
THREADS=12
EPOCHS=16
PAIRS=24
MOVETIME=100
SEED_BASE=20260920

NETS="experiments/nets/$RULESET"
DATA="experiments/datasets/$RULESET"
LOG="experiments/az-campaign-$RULESET.csv"

if [ ! -f "$LOG" ]; then
    echo "gen,dataset,posiciones,red,val_loss,elo_vs_anterior,elo_lo,elo_hi,marcador,segundos" > "$LOG"
fi

prev_net="$SEED_NET"

for gen in $(seq "$FIRST_GEN" "$LAST_GEN"); do
    started=$(date +%s)
    dataset="$DATA/selfplay-az-gen$gen.tkds"
    net="$NETS/az-gen$gen"

    echo "=== generacion $gen: autojuego con $(basename "$prev_net") ==="
    ./target/release/tk-selfplay --net "$prev_net" --ruleset "$RULESET" \
        --games "$GAMES" --threads "$THREADS" --seed $((SEED_BASE + gen)) \
        --simulations "$SIMS" --stats --out "$dataset" || exit 1
    positions=$(stat -c %s "$dataset")
    positions=$(( (positions - 29) / 990 ))

    echo "=== generacion $gen: entrenamiento ==="
    ( cd python/az && uv run python train_az.py \
        --dataset "../../$dataset" --out "../../$net" \
        --epochs "$EPOCHS" "${TRAIN_ARGS[@]}" ) || exit 1

    val_loss=$(python -c "import json,sys; print(json.load(open(sys.argv[1],encoding='utf-8'))['best_epoch']['val_loss'])" "$net.train.json")

    echo "=== generacion $gen: arena contra la generacion anterior ==="
    result=$(./target/release/tk-arena-cli match \
        --agent "az:net=$net.onnx" --agent "az:net=$prev_net" \
        --pairs "$PAIRS" --seed $((7 + gen)) --tc "movetime=$MOVETIME" \
        --threads 10 --out "experiments/results/az-gen$gen-vs-anterior" 2>&1 \
        | grep -E "^az.*score" | tail -1)

    elo=$(echo "$result"  | sed -n 's/.*elo \([-+0-9.]*\) .*/\1/p')
    lo=$(echo "$result"   | sed -n 's/.*\[\([-+0-9.inf]*\), .*/\1/p')
    hi=$(echo "$result"   | sed -n 's/.*, \([-+0-9.inf]*\)\].*/\1/p')
    score=$(echo "$result"| sed -n 's/.*\(+[0-9]* =[0-9]* -[0-9]*\).*/\1/p')

    echo "$gen,$(basename "$dataset"),$positions,$(basename "$net"),$val_loss,$elo,$lo,$hi,$score,$(( $(date +%s) - started ))" >> "$LOG"
    echo "=== generacion $gen: $elo Elo [$lo, $hi] ($score) ==="

    # Solo se conservan los dos ultimos datasets: 1,6 GB cada uno.
    old=$((gen - 2))
    [ -f "$DATA/selfplay-az-gen$old.tkds" ] && rm -f "$DATA/selfplay-az-gen$old.tkds"

    prev_net="$net.onnx"
done

echo "campana terminada; registro en $LOG"

#!/usr/bin/env bash
# Campana generacional de AlphaZero para el agente `az` (Fase 5, Paso 6).
#
# Cada generacion: autojuego guiado por la mejor red actual -> entrenamiento ->
# partido contra un ANCLA FIJA (`ab-nnue`, el campeon clasico de la Fase 4) ->
# una linea en el registro. Pensado para dejarlo corriendo sin supervision; el
# analisis se hace despues sobre `<red>.train.json` y sobre el CSV que escribe
# aqui.
#
# Por que contra un ancla fija y no contra la generacion anterior (cambiado el
# 2026-09-17, ver `experiments/az-training.md` ronda 9): el criterio de la fase
# se mide contra `ab-nnue`, y una cadena de comparaciones relativas acumula el
# error de cada eslabon, asi que un +X Elo por vuelta no se puede sumar para
# saber donde esta la campana. Contra un ancla fija la columna del CSV se lee
# directamente: cuando cruza el cero, la fase esta ganada. Cuesta lo mismo.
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
# Ventana de repeticion: con cuantos datasets consecutivos se entrena cada
# generacion (1 = solo el suyo, como hasta la generacion 11). Medido el
# 2026-09-17: la ventana de 2 gana +55,5 Elo [+7,9, +105,2] a su control en
# comparacion directa -- ver `experiments/az-training.md` ronda 11.
WINDOW=2
PAIRS=32
MOVETIME=100
SEED_BASE=20260920
ANCLA="ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors"

NETS="experiments/nets/$RULESET"
DATA="experiments/datasets/$RULESET"
LOG="experiments/az-campaign-$RULESET.csv"

if [ ! -f "$LOG" ]; then
    echo "gen,dataset,posiciones,red,val_loss,elo_vs_ancla,elo_lo,elo_hi,marcador,segundos" > "$LOG"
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
    # La ventana son los ultimos WINDOW datasets que sigan en disco. La
    # retencion de mas abajo conserva justo esos, asi que en marcha normal
    # la lista sale completa y solo se queda corta en la primera vuelta.
    window_args=()
    for w in $(seq $((gen - WINDOW + 1)) "$gen"); do
        [ -f "$DATA/selfplay-az-gen$w.tkds" ] && window_args+=("../../$DATA/selfplay-az-gen$w.tkds")
    done
    echo "    ventana de repeticion: ${#window_args[@]} dataset(s)"
    ( cd python/az && uv run python train_az.py \
        --dataset "${window_args[@]}" --out "../../$net" \
        --epochs "$EPOCHS" "${TRAIN_ARGS[@]}" ) || exit 1

    val_loss=$(python -c "import json,sys; print(json.load(open(sys.argv[1],encoding='utf-8'))['best_epoch']['val_loss'])" "$net.train.json")

    echo "=== generacion $gen: arena contra el ancla fija ==="
    result=$(./target/release/tk-arena-cli match \
        --agent "az:net=$net.onnx" --agent "$ANCLA" \
        --pairs "$PAIRS" --seed $((7 + gen)) --tc "movetime=$MOVETIME" \
        --threads 10 --out "az-gen$gen-vs-abnnue" 2>&1 \
        | grep -E "^az.*score" | tail -1)

    elo=$(echo "$result"  | sed -n 's/.*elo \([-+0-9.]*\) .*/\1/p')
    # El corchete del intervalo va anclado a "elo <n> [": la linea trae
    # despues un "pentanomial [a, b, c, d, e]" y un `.*[` gloton se quedaba
    # con ese, asi que el CSV guardaba el pentanomico como intervalo.
    lo=$(echo "$result"   | sed -n 's/.*elo [-+0-9.]* \[\([-+0-9.inf]*\), .*/\1/p')
    hi=$(echo "$result"   | sed -n 's/.*elo [-+0-9.]* \[[-+0-9.inf]*, \([-+0-9.inf]*\)\].*/\1/p')
    score=$(echo "$result"| sed -n 's/.*\(+[0-9]* =[0-9]* -[0-9]*\).*/\1/p')

    echo "$gen,$(basename "$dataset"),$positions,$(basename "$net"),$val_loss,$elo,$lo,$hi,$score,$(( $(date +%s) - started ))" >> "$LOG"
    echo "=== generacion $gen: $elo Elo [$lo, $hi] ($score) contra ab-nnue ==="

    # Solo se conservan los dos ultimos datasets: 1,6 GB cada uno.
    old=$((gen - WINDOW))
    [ -f "$DATA/selfplay-az-gen$old.tkds" ] && rm -f "$DATA/selfplay-az-gen$old.tkds"

    prev_net="$net.onnx"
done

echo "campana terminada; registro en $LOG"

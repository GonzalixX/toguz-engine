#!/usr/bin/env bash
# Campana generacional con PUERTA para el agente `az` (Fase 7, Bloque D).
#
# Reescrito el 2026-09-18. La version anterior (Fase 5, Paso 6) hacia una
# vuelta por generacion contra un ANCLA FIJA (`ab-nnue`) y dejaba que la
# campeona fuera "la mejor fila del CSV". ADR 0019 D7 explica por que eso es
# un sesgo de seleccion estructural: `az-gen13` marco +190,8 Elo con 32 pares
# y cayo a +46,6 al repetir con 60 pares nuevos, y la campeona real de la
# campana, `az-gen7`, no era la cifra mas alta de la columna, era la que se
# sostuvo al repetir.
#
# Lo que hace esta version, y por que:
#
#   1. El autojuego de cada vuelta corre siempre con la **mejor red ya
#      aceptada**, no con la ultima entrenada (ADR 0019 D7, punto 2). La
#      explicacion mas simple de la oscilacion +190,8 -> +38,2 -> +83,0 de la
#      campana anterior es que entrenaba la generacion g con datos generados
#      por una red g-1 que en algun caso ya era peor que la campeona vigente.
#   2. Cada candidata pasa una **puerta**: la etapa 1 del protocolo P7-SPRT
#      (`--tc nodes=1000`, SPRT `[0, 20]`), contra la campeona vigente. Solo
#      si el veredicto es `H1` la candidata se convierte en campeona (ADR
#      0019 D7, punto 3). Un `H0` o un indeciso dejan la campeona como esta y
#      la vuelta siguiente vuelve a intentarlo con datos nuevos.
#   3. No hay un maximo de generaciones prefijado en el protocolo (ADR 0019
#      D7, punto 1): el rango se pasa por linea de ordenes y se puede alargar
#      sin que eso cambie el criterio de seleccion, porque la campeona no
#      sale de un maximo sino de una cadena de puertas.
#   4. Cada celda del CSV sale del **JSON** de la corrida
#      (`experiments/results/<nombre>.json`), no de una traza de texto
#      parseada con `sed` (criterio C7 de `docs/history/fase-7.md`). La version
#      anterior ya se habia dejado el intervalo de confianza a medias una vez
#      por un `.*[` gloton que se comia el pentanomial.
#
# La cifra del CSV es de una corrida con `--sprt` activo y por tanto **no
# puede publicarse** como Elo en `experiments/ELO.md` (criterio C8, ADR 0019
# D3): es bookkeeping interno de la puerta. Las cifras publicables salen del
# Bloque E, con N fijo y sin `--sprt`.
#
# Uso:
#   experiments/az-campaign.sh <primera_gen> <ultima_gen> <campeona_inicial.safetensors> [args de train_az.py...]
#
# Ejemplo:
#   experiments/az-campaign.sh 1 8 data/nets/kazakh/az-gen7.safetensors \
#       --epochs 48 --lr-schedule cosine
#
# Los datasets pesan ~1,6 GB cada uno; solo se conservan los de la ventana.
#
# WARM_START=1 arranca cada generacion desde la campeona vigente en vez de
# inicializacion aleatoria (roadmap 3.4, python/az/train_az.py --init).
# WINDOW ya no esta limitado a 2 por RAM (python/az/dataset.py entrena sobre
# la ventana respaldada en disco vía numpy.memmap); por defecto (WARM_START=0)
# el comportamiento es identico al de antes de que esta variable existiera.
set -u

FIRST_GEN="$1"; LAST_GEN="$2"; SEED_NET="$3"; shift 3
TRAIN_ARGS=("$@")

# Resuelto a ruta absoluta desde el arranque: `champion` (mas abajo) hereda
# de aqui y se re-resuelve igual cada vez que cambia, para que `--init
# "$champion"` funcione dentro del `cd python/az` de la ronda de
# entrenamiento sin tener que adivinar cuantos "../" hacen falta -- antes de
# este cambio, un SEED_NET ya absoluto rompia ese prefijo relativo
# ("../../" + ruta absoluta no es la misma ruta).
_seed_net_input="$SEED_NET"
SEED_NET="$(realpath -e "$SEED_NET")" || { echo "SEED_NET no existe: $_seed_net_input" >&2; exit 2; }

RULESET=kazakh
GAMES=${GAMES:-18000}
SIMS=${SIMS:-64}
THREADS=${THREADS:-12}
WINDOW=${WINDOW:-2}
# Diversidad del autojuego (Fase 7, Bloque C2). El diagnostico que abre la
# fase encontro que las 18.000 partidas de una corrida empezaban todas en la
# misma posicion y se jugaban siempre con argmax.
#
# El 4 de aqui abajo no contradice el GATE_PLIES=8 de mas abajo: son dos
# mandos distintos sobre dos procesos distintos. El Bloque A midio
# `--opening-plies` de la ARENA (GATE_PLIES) y encontro que 4 era la peor de
# tres candidatas, fijando 8 como politica de la fase para ese mando
# concreto. OPENING_PLIES de aqui es la apertura aleatoria del AUTOJUEGO, un
# mando distinto que el Bloque A nunca midio; su valor por defecto no sale de
# esa medicion y no deberia leerse como si la contradijera.
OPENING_PLIES=${OPENING_PLIES:-4}
TEMPERATURE=${TEMPERATURE:-1.0}
TEMPERATURE_PLIES=${TEMPERATURE_PLIES:-12}
# Puerta: etapa 1 del protocolo P7-SPRT (`docs/history/fase-7.md`).
GATE_PAIRS=${GATE_PAIRS:-600}
GATE_TC=${GATE_TC:-nodes=1000}
GATE_PLIES=${GATE_PLIES:-8}
GATE_MIN_PAIRS=${GATE_MIN_PAIRS:-100}
GATE_THREADS=${GATE_THREADS:-12}
# Umbral SPRT de la puerta (`--elo0`/`--elo1`/`--alpha`/`--beta` de
# `tk-arena-cli match`). Por defecto la puerta de la Fase 7: exige +20
# probado. Roadmap 3.3 (ADR 0019, addendum 2026-09-20) usa la puerta
# asimetrica GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0: solo rechaza una
# candidata claramente peor.
GATE_ELO0=${GATE_ELO0:-0}
GATE_ELO1=${GATE_ELO1:-20}
GATE_ALPHA=${GATE_ALPHA:-0.05}
GATE_BETA=${GATE_BETA:-0.05}
# `h1`: acepta solo con H1 (Fase 7). `not-h0`: acepta salvo H0, tambien si
# el SPRT llega a GATE_PAIRS sin decidir.
GATE_ACCEPT=${GATE_ACCEPT:-h1}
case "$GATE_ACCEPT" in h1|not-h0) ;; *) echo "GATE_ACCEPT debe ser h1 o not-h0" >&2; exit 2;; esac
PREFIX=${PREFIX:-az-p7}
# Roadmap 3.4: si esta a 1, cada generacion pasa --init <campeona vigente>
# a train_az.py (arranque en caliente) en vez de inicializacion aleatoria.
# Por defecto 0: comportamiento identico al de antes de que esta variable
# existiera. Con WARM_START=1, WINDOW puede superar el 2 de siempre (el
# entrenamiento ya no decodifica la ventana entera en RAM, ver
# python/az/dataset.py).
WARM_START=${WARM_START:-0}
case "$WARM_START" in 0|1) ;; *) echo "WARM_START debe ser 0 o 1" >&2; exit 2;; esac

NETS="data/nets/$RULESET"
DATA="data/datasets/$RULESET"
RESULTS=experiments/results
LOG="experiments/${PREFIX}-campaign-$RULESET.csv"
CONFIG="experiments/${PREFIX}-campaign-config.json"

if [ ! -f "$LOG" ]; then
    echo "gen,dataset,red,posiciones_gen,posiciones_ventana,val_loss,best_epoch,pares,veredicto,llr,elo,elo_lo,elo_hi,pentanomial,puerta,campeona,segundos" > "$LOG"
fi

# Deja constancia de los parametros con los que arranca esta corrida: dos
# campanas con, por ejemplo, TEMPERATURE distinta producian hasta ahora un
# CSV indistinguible la una de la otra.
python - "$CONFIG" "$FIRST_GEN" "$LAST_GEN" "$SEED_NET" "$RULESET" \
    "$GAMES" "$SIMS" "$THREADS" "$WINDOW" "$OPENING_PLIES" "$TEMPERATURE" "$TEMPERATURE_PLIES" \
    "$GATE_PAIRS" "$GATE_TC" "$GATE_PLIES" "$GATE_MIN_PAIRS" "$GATE_THREADS" \
    "$GATE_ELO0" "$GATE_ELO1" "$GATE_ALPHA" "$GATE_BETA" "$GATE_ACCEPT" "$WARM_START" \
    "${TRAIN_ARGS[@]}" <<'PY'
import json, sys
from datetime import datetime, timezone

(
    path, first_gen, last_gen, seed_net, ruleset,
    games, sims, threads, window, opening_plies, temperature, temperature_plies,
    gate_pairs, gate_tc, gate_plies, gate_min_pairs, gate_threads,
    gate_elo0, gate_elo1, gate_alpha, gate_beta, gate_accept, warm_start,
    *train_args
) = sys.argv[1:]

config = {
    "date": datetime.now(timezone.utc).isoformat(),
    "generations": {"first": int(first_gen), "last": int(last_gen)},
    "seed_net": seed_net,
    "ruleset": ruleset,
    "selfplay": {
        "games": int(games),
        "simulations": int(sims),
        "threads": int(threads),
        "window": int(window),
        "opening_plies": int(opening_plies),
        "temperature": float(temperature),
        "temperature_plies": int(temperature_plies),
        "seed_formula": "20260918 + gen * 7919",
    },
    "gate": {
        "pairs": int(gate_pairs),
        "tc": gate_tc,
        "opening_plies": int(gate_plies),
        "min_pairs": int(gate_min_pairs),
        "threads": int(gate_threads),
        "elo0": float(gate_elo0),
        "elo1": float(gate_elo1),
        "alpha": float(gate_alpha),
        "beta": float(gate_beta),
        "accept": gate_accept,
        "seed_formula": "1048576 * (100 + gen)",
    },
    "warm_start": bool(int(warm_start)),
    "train_args": train_args,
}

with open(path, "w", encoding="utf-8") as fh:
    json.dump(config, fh, indent=2, ensure_ascii=False)
    fh.write("\n")
PY
echo "parametros de la campana en $CONFIG"

champion="$SEED_NET"

for gen in $(seq "$FIRST_GEN" "$LAST_GEN"); do
    started=$(date +%s)
    dataset="$DATA/selfplay-$PREFIX-gen$gen.tksp"
    net="$NETS/$PREFIX-gen$gen"
    run="$(date +%Y-%m-%d)_fase7-D-gen$gen-vs-campeona"

    echo "=== generacion $gen: autojuego con la campeona $(basename "$champion") ==="
    ./target/release/tk-selfplay --net "$champion" --ruleset "$RULESET" \
        --games "$GAMES" --threads "$THREADS" --seed $((20260918 + gen * 7919)) \
        --simulations "$SIMS" --opening-plies "$OPENING_PLIES" \
        --temperature "$TEMPERATURE" --temperature-plies "$TEMPERATURE_PLIES" \
        --stats --out "$dataset" || exit 1

    echo "=== generacion $gen: entrenamiento ==="
    window_args=()
    for w in $(seq $((gen - WINDOW + 1)) "$gen"); do
        [ -f "$DATA/selfplay-$PREFIX-gen$w.tksp" ] && window_args+=("../../$DATA/selfplay-$PREFIX-gen$w.tksp")
    done
    echo "    ventana de repeticion: ${#window_args[@]} dataset(s)"
    init_args=()
    if [ "$WARM_START" = "1" ]; then
        # $champion es siempre una ruta absoluta (ver su resolucion con
        # realpath, tanto la inicial como la de cada generacion aceptada
        # mas abajo), asi que no necesita ningun prefijo relativo para
        # funcionar dentro del `cd python/az` de abajo.
        init_args=(--init "$champion")
        echo "    arranque en caliente: --init $champion"
    fi
    ( cd python/az && uv run python train_az.py \
        --dataset "${window_args[@]}" --out "../../$net" \
        "${init_args[@]}" \
        "${TRAIN_ARGS[@]}" ) || exit 1

    echo "=== generacion $gen: puerta contra la campeona vigente ==="
    ./target/release/tk-arena-cli match \
        --agent "az:net=$net.safetensors" --agent "az:net=$champion" \
        --ruleset "$RULESET" --pairs "$GATE_PAIRS" \
        --seed $((1048576 * (100 + gen))) --opening-plies "$GATE_PLIES" \
        --tc "$GATE_TC" --threads "$GATE_THREADS" \
        --sprt --elo0="$GATE_ELO0" --elo1="$GATE_ELO1" --alpha="$GATE_ALPHA" --beta="$GATE_BETA" \
        --sprt-min-pairs "$GATE_MIN_PAIRS" \
        --event "fase7-puerta-gen$gen" --out "$run" || exit 1

    # Toda la fila sale del JSON de la corrida y del JSON de entrenamiento:
    # ninguna celda se reconstruye parseando la traza de texto (criterio C7).
    row=$(python - "$RESULTS/$run.json" "$net.train.json" <<'PY'
import json, sys

with open(sys.argv[1], encoding="utf-8") as fh:
    run = json.load(fh)
with open(sys.argv[2], encoding="utf-8") as fh:
    train = json.load(fh)

m = run["matches"][0]
sprt = m.get("sprt") or {}
decision = sprt.get("decision") or "indeciso"
# `elo_ci95` llega a `null` cuando el marcador es tan extremo que el Elo se
# va a infinito (una candidata rota contra la campeona lo produce sin
# esfuerzo). No es un caso de laboratorio: lo destapo la pasada de humo de
# este mismo script. La fila del CSV tiene que salir igual, con la celda
# marcada, en vez de tumbar la campana entera a mitad de una vuelta.
ci = m.get("elo_ci95") or [None, None]
lo, hi = ci[0], ci[1]


def num(x, digits=2):
    """Redondea si es un numero de verdad; si no, deja constancia."""
    if x is None:
        return "n/d"
    try:
        return round(x, digits)
    except TypeError:
        return "n/d"
# Dos cifras, no una: cuantas posiciones aporto esta generacion sola
# (el ultimo fichero de la ventana) y cuantas vio el entrenamiento en total
# (la ventana entera, hoy WINDOW ficheros). Antes solo se guardaba la
# primera disfrazada de suma, lo que hacia parecer que se entreno con la
# mitad de los datos reales.
positions_gen = train["metadata"]["dataset"]["files"][-1]["record_count"]
positions_window = train["metadata"]["dataset"]["record_count"]

print(",".join(str(x) for x in [
    positions_gen,
    positions_window,
    num(train["best_epoch"]["val_loss"], 6),
    train["best_epoch"]["epoch"],
    m["pairs"],
    decision,
    num(sprt.get("llr"), 4),
    num(m["elo"]),
    num(lo),
    num(hi),
    "\"" + " ".join(str(x) for x in m["pentanomial"]) + "\"",
]))
PY
) || exit 1

    verdict=$(echo "$row" | cut -d, -f6)

    if [ "$verdict" = "H1" ] || { [ "$GATE_ACCEPT" = "not-h0" ] && [ "$verdict" != "H0" ]; }; then
        gate=aceptada
        # realpath, no solo "$net.safetensors": mantiene $champion absoluto
        # de generacion en generacion, igual que SEED_NET al arrancar.
        champion="$(realpath -e "$net.safetensors")"
    else
        gate=rechazada
    fi

    echo "$gen,$(basename "$dataset"),$(basename "$net"),$row,$gate,$(basename "$champion"),$(( $(date +%s) - started ))" >> "$LOG"
    echo "=== generacion $gen: puerta $gate; campeona = $(basename "$champion") ==="

    old=$((gen - WINDOW))
    [ -f "$DATA/selfplay-$PREFIX-gen$old.tksp" ] && rm -f "$DATA/selfplay-$PREFIX-gen$old.tksp"
done

echo "campana terminada; campeona final $(basename "$champion"); registro en $LOG"

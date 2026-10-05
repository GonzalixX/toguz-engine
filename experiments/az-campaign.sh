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
#
# Ancho de entrada (roadmap 3.8). `tk-selfplay` graba SIEMPRE registros de 407
# valores (`tk_nnue::az_encoding::encode_az`, docs/az-encoding.md), juegue la
# red que juegue, y `train_az.py` entrena un modelo del ancho de sus datos sin
# recortar ni rellenar entre codificaciones: lo que sale de esta campana es
# una red de 407. Por eso, antes del bucle, el script comprueba (y sale con
# codigo 2 si no se cumple):
#   - con WARM_START=1, que la red del primer --init (SEED_NET, o con
#     TRAIN_FROM=latest la red de la generacion FIRST_GEN-1 si existe) tenga
#     407 entradas en su primera capa
#     (`trunk.0.weight`, leido de la cabecera del safetensors); un --init de
#     237 contra datos de 407 fallaria dentro de train_az.py, a mitad de
#     generacion, despues de gastar horas de autojuego;
#   - que ningun dataset previo de la ventana de la primera generacion (gens
#     FIRST_GEN-WINDOW+1 .. FIRST_GEN-1 de este PREFIX; con WINDOW=auto,
#     cualquier dataset anterior del PREFIX en disco) sea de 237 valores:
#     una ventana con anchos mezclados es un error en train_az.py.
#
# Como arrancar la primera red de 407 (una vez, a mano): con la campeona de
# 237 actual, genera con `tk-selfplay --net <campeona-237>` los datasets de las
# generaciones de la ventana (el autojuego graba 407 aunque juegue una red de
# 237); entrena la primera red de 407 EN FRIO (sin --init) con
# `python/az/train_az.py --dataset <esos ficheros> --out <red-407>`; y lanza
# esta campana con SEED_NET=<red-407>.safetensors (con WARM_START=1 si toca):
# a partir de ahi todo sigue como siempre. Ver python/az/USAGE.md, "Input
# width".
#
# Roadmap 3.11, entrenamiento continuo sin puerta que filtre. Tres opciones,
# todas apagadas por defecto (sin ellas la corrida es la de siempre):
#
#   WINDOW=auto        la ventana de repeticion crece con los datos (estilo
#                      KataGo, python/az/window.py): objetivo de filas
#                      c * (1 + beta * ((N / c) ** alpha - 1) / alpha) para
#                      N > c, y N si N <= c, con N = filas de autojuego
#                      generadas en el linaje (WINDOW_PRIOR_ROWS + la columna
#                      posiciones_gen del CSV, solo generaciones anteriores a
#                      la actual y una fila por generacion + el dataset
#                      recien generado).
#                      Se eligen los ficheros mas nuevos hasta alcanzar el
#                      objetivo (siempre al menos el ultimo) y solo se borran
#                      los mas antiguos que el mas antiguo elegido. Parametros:
#                      WINDOW_C (8000000, ~ la ventana fija de 4 ficheros de
#                      la v34: hasta ahi se usa todo), WINDOW_ALPHA (0.75, en
#                      (0, 1]), WINDOW_BETA (0.4, en [0, 1]); alpha <= 1 y
#                      beta <= 1 garantizan que el objetivo no crece mas
#                      deprisa que los datos, y con eso que borrar lo mas
#                      antiguo que la ventana nunca quita un fichero que una
#                      vuelta posterior querria. Un WINDOW numerico es la
#                      ventana fija de siempre.
#                      WINDOW_PRIOR_ROWS (0) solo SUBE el objetivo: no
#                      devuelve datasets; los candidatos son unicamente los
#                      selfplay-$PREFIX-gen*.tksp que hay en disco. Debe
#                      contar solo filas que NO esten ya en el CSV de este
#                      PREFIX (si no, se cuentan dos veces). Para continuar
#                      un linaje CON sus datos: copiar/renombrar los ultimos
#                      datasets de la campana anterior a
#                      selfplay-$PREFIX-gen<k>.tksp con k menor que
#                      FIRST_GEN, y poner WINDOW_PRIOR_ROWS al total de filas
#                      del linaje anterior.
#   TRAIN_FROM=latest  cada generacion arranca (--init) de la ultima red
#                      ENTRENADA, aceptada o no, y no de la campeona: el
#                      entrenamiento continua pase lo que pase en la puerta.
#                      El autojuego sigue usando la campeona. Exige
#                      WARM_START=1. Por defecto `champion` (como siempre).
#                      Al reanudar una campana se pasa como SEED_NET la
#                      campeona vigente, como siempre; con `latest`, la ultima
#                      red entrenada (la de la generacion FIRST_GEN-1 de este
#                      PREFIX) se recoge sola si existe en $NETS.
#   Puerta de catastrofe: sin mecanismo nuevo; las variables GATE_* ya lo
#                      expresan.
#
# Preset del roadmap 3.11:
#   WINDOW=auto WARM_START=1 TRAIN_FROM=latest \
#   GATE_ELO0=-50 GATE_ELO1=0 GATE_ACCEPT=not-h0 GATE_PAIRS=200 GATE_MIN_PAIRS=50 \
#       experiments/az-campaign.sh <primera> <ultima> <campeona.safetensors> ...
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
# Binaries (relative to the repository root); a build elsewhere (CARGO_TARGET_DIR)
# is pointed at with these.
SELFPLAY_BIN=${SELFPLAY_BIN:-./target/release/tk-selfplay}
ARENA_BIN=${ARENA_BIN:-./target/release/tk-arena-cli}
GAMES=${GAMES:-18000}
SIMS=${SIMS:-64}
THREADS=${THREADS:-12}
WINDOW=${WINDOW:-2}
# Roadmap 3.11: con WINDOW=auto la ventana crece con los datos (python/az/window.py).
case "$WINDOW" in
    auto) ;;
    [1-9]*) case "$WINDOW" in *[!0-9]*) echo "WINDOW debe ser un entero positivo o auto" >&2; exit 2;; esac ;;
    *) echo "WINDOW debe ser un entero positivo o auto" >&2; exit 2;;
esac
WINDOW_C=${WINDOW_C:-8000000}
WINDOW_ALPHA=${WINDOW_ALPHA:-0.75}
WINDOW_BETA=${WINDOW_BETA:-0.4}
WINDOW_PRIOR_ROWS=${WINDOW_PRIOR_ROWS:-0}
case "$WINDOW_C" in ''|*[!0-9]*|0) echo "WINDOW_C debe ser un entero positivo" >&2; exit 2;; esac
case "$WINDOW_PRIOR_ROWS" in ''|*[!0-9]*) echo "WINDOW_PRIOR_ROWS debe ser un entero no negativo" >&2; exit 2;; esac
_decimal='^[0-9]+([.][0-9]+)?$'
[[ "$WINDOW_ALPHA" =~ $_decimal ]] && awk -v x="$WINDOW_ALPHA" 'BEGIN { exit !(x > 0 && x <= 1) }' \
    || { echo "WINDOW_ALPHA debe estar en (0, 1]" >&2; exit 2; }
[[ "$WINDOW_BETA" =~ $_decimal ]] && awk -v x="$WINDOW_BETA" 'BEGIN { exit !(x >= 0 && x <= 1) }' \
    || { echo "WINDOW_BETA debe estar en [0, 1]" >&2; exit 2; }
# Diversidad del autojuego (Fase 7, Bloque C2). El diagnostico que abre la
# fase encontro que las 18.000 partidas de una corrida empezaban todas en la
# misma posicion y se jugaban siempre con argmax.
#
# OPENING_PLIES es la apertura aleatoria del AUTOJUEGO (diversidad de los
# datos). La puerta ya no usa aperturas aleatorias: juega la suite
# equilibrada GATE_OPENINGS (roadmap 1.10, ADR 0019 addendum 2026-09-28).
OPENING_PLIES=${OPENING_PLIES:-4}
TEMPERATURE=${TEMPERATURE:-1.0}
TEMPERATURE_PLIES=${TEMPERATURE_PLIES:-12}
# Puerta: etapa 1 del protocolo P7-SPRT (`docs/history/fase-7.md`).
GATE_PAIRS=${GATE_PAIRS:-600}
GATE_TC=${GATE_TC:-nodes=1000}
GATE_OPENINGS=${GATE_OPENINGS:-data/openings/kazakh-balanced-600.txt}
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
# Roadmap 3.11: `champion` (por defecto) arranca cada generacion de la campeona
# vigente; `latest`, de la ultima red entrenada (aceptada o no).
TRAIN_FROM=${TRAIN_FROM:-champion}
case "$TRAIN_FROM" in champion|latest) ;; *) echo "TRAIN_FROM debe ser champion o latest" >&2; exit 2;; esac
if [ "$TRAIN_FROM" = "latest" ] && [ "$WARM_START" != "1" ]; then
    echo "TRAIN_FROM=latest exige WARM_START=1" >&2; exit 2
fi

NETS="data/nets/$RULESET"
DATA="data/datasets/$RULESET"
RESULTS=experiments/results
LOG="experiments/${PREFIX}-campaign-$RULESET.csv"
CONFIG="experiments/${PREFIX}-campaign-config.json"

# --- Comprobacion del ancho de entrada (roadmap 3.8), antes de tocar nada ---
AZ_INPUT_LEN=407

# La red del primer --init: SEED_NET, salvo con TRAIN_FROM=latest si existe la
# red entrenada de la generacion FIRST_GEN-1 (misma regla que latest_net mas
# abajo).
first_init_net="$SEED_NET"
if [ "$TRAIN_FROM" = "latest" ] && [ -f "$NETS/$PREFIX-gen$((FIRST_GEN - 1)).safetensors" ]; then
    first_init_net="$NETS/$PREFIX-gen$((FIRST_GEN - 1)).safetensors"
fi

if [ "$WARM_START" = "1" ]; then
    seed_width=$(python - "$first_init_net" <<'PY'
import json, struct, sys

# Cabecera de safetensors: u64 little-endian con la longitud del JSON y luego
# el JSON con forma y dtype de cada tensor (no hace falta torch).
with open(sys.argv[1], "rb") as fh:
    (n,) = struct.unpack("<Q", fh.read(8))
    header = json.loads(fh.read(n))
print(header["trunk.0.weight"]["shape"][1])
PY
    ) || { echo "No se pudo leer trunk.0.weight de la cabecera de $first_init_net" >&2; exit 2; }
    if [ "$seed_width" != "$AZ_INPUT_LEN" ]; then
        echo "WARM_START=1 exige que la red del primer --init tenga $AZ_INPUT_LEN entradas (la primera capa de $first_init_net tiene $seed_width)." >&2
        echo "El autojuego graba registros de $AZ_INPUT_LEN valores y train_az.py no mezcla anchos; arranca antes la primera red de $AZ_INPUT_LEN (ver la cabecera de este script)." >&2
        exit 2
    fi
fi

# Candidatos de la ventana de la primera generacion: con WINDOW numerico, las
# generaciones FIRST_GEN-WINDOW+1 .. FIRST_GEN-1; con WINDOW=auto, cualquier
# dataset anterior de este PREFIX que haya en disco (window.py puede elegir
# cualquiera de ellos).
if [ "$WINDOW" = "auto" ]; then
    first_window_gens=$(for f in "$DATA"/selfplay-"$PREFIX"-gen*.tksp; do
        [ -f "$f" ] || continue
        g="${f##*-gen}"; g="${g%.tksp}"
        case "$g" in ''|*[!0-9]*) continue;; esac
        [ "$g" -lt "$FIRST_GEN" ] && echo "$g"
    done)
else
    first_window_gens=$(seq $((FIRST_GEN - WINDOW + 1)) $((FIRST_GEN - 1)))
fi
for w in $first_window_gens; do
    old_dataset="$DATA/selfplay-$PREFIX-gen$w.tksp"
    [ -f "$old_dataset" ] || continue
    old_width=$(python - "$old_dataset" <<'PY'
import struct, sys

# Cabecera .tksp: magic (4) + version (4) + etiqueta de reglas (1) y luego
# input_len como u32 little-endian en los bytes 9..13.
with open(sys.argv[1], "rb") as fh:
    head = fh.read(13)
print(struct.unpack("<I", head[9:13])[0])
PY
    ) || { echo "No se pudo leer la cabecera de $old_dataset" >&2; exit 2; }
    if [ "$old_width" != "$AZ_INPUT_LEN" ]; then
        echo "$old_dataset tiene registros de $old_width valores y la ventana de la generacion $FIRST_GEN lo incluiria: train_az.py no mezcla anchos (se esperan $AZ_INPUT_LEN)." >&2
        echo "Borra o aparta ese dataset, o sube FIRST_GEN / baja WINDOW; ver la cabecera de este script para arrancar la primera red de $AZ_INPUT_LEN." >&2
        exit 2
    fi
done

if [ ! -f "$LOG" ]; then
    echo "gen,dataset,red,posiciones_gen,posiciones_ventana,val_loss,best_epoch,pares,veredicto,llr,elo,elo_lo,elo_hi,pentanomial,puerta,campeona,segundos" > "$LOG"
fi

# Deja constancia de los parametros con los que arranca esta corrida: dos
# campanas con, por ejemplo, TEMPERATURE distinta producian hasta ahora un
# CSV indistinguible la una de la otra.
python - "$CONFIG" "$FIRST_GEN" "$LAST_GEN" "$SEED_NET" "$RULESET" \
    "$GAMES" "$SIMS" "$THREADS" "$WINDOW" "$OPENING_PLIES" "$TEMPERATURE" "$TEMPERATURE_PLIES" \
    "$GATE_PAIRS" "$GATE_TC" "$GATE_OPENINGS" "$GATE_MIN_PAIRS" "$GATE_THREADS" \
    "$GATE_ELO0" "$GATE_ELO1" "$GATE_ALPHA" "$GATE_BETA" "$GATE_ACCEPT" "$WARM_START" \
    "$WINDOW_C" "$WINDOW_ALPHA" "$WINDOW_BETA" "$WINDOW_PRIOR_ROWS" "$TRAIN_FROM" \
    "${TRAIN_ARGS[@]}" <<'PY'
import json, sys
from datetime import datetime, timezone

(
    path, first_gen, last_gen, seed_net, ruleset,
    games, sims, threads, window, opening_plies, temperature, temperature_plies,
    gate_pairs, gate_tc, gate_openings, gate_min_pairs, gate_threads,
    gate_elo0, gate_elo1, gate_alpha, gate_beta, gate_accept, warm_start,
    window_c, window_alpha, window_beta, window_prior_rows, train_from,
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
        "window": window if window == "auto" else int(window),
        "opening_plies": int(opening_plies),
        "temperature": float(temperature),
        "temperature_plies": int(temperature_plies),
        "seed_formula": "20260918 + gen * 7919",
    },
    "gate": {
        "pairs": int(gate_pairs),
        "tc": gate_tc,
        "openings": gate_openings,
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
    "train_from": train_from,
    "train_args": train_args,
}
if window == "auto":
    config["window_params"] = {
        "c": int(window_c),
        "alpha": float(window_alpha),
        "beta": float(window_beta),
        "prior_rows": int(window_prior_rows),
    }

with open(path, "w", encoding="utf-8") as fh:
    json.dump(config, fh, indent=2, ensure_ascii=False)
    fh.write("\n")
PY
echo "parametros de la campana en $CONFIG"

champion="$SEED_NET"
# Ultima red entrenada (aceptada o no); solo la usa TRAIN_FROM=latest.
latest_net="$SEED_NET"
if [ "$TRAIN_FROM" = "latest" ]; then
    if _prev_net="$(realpath -e "$NETS/$PREFIX-gen$((FIRST_GEN - 1)).safetensors" 2>/dev/null)"; then
        latest_net="$_prev_net"
        echo "TRAIN_FROM=latest: la primera generacion arranca de la ultima red entrenada $(basename "$latest_net")"
    else
        echo "TRAIN_FROM=latest: no hay red de la generacion $((FIRST_GEN - 1)); la primera generacion arranca de SEED_NET $(basename "$SEED_NET")"
    fi
fi

for gen in $(seq "$FIRST_GEN" "$LAST_GEN"); do
    started=$(date +%s)
    dataset="$DATA/selfplay-$PREFIX-gen$gen.tksp"
    net="$NETS/$PREFIX-gen$gen"
    # PREFIX in the name: two campaigns the same day (3.11's control and
    # treatment) must not overwrite each other's gate records.
    run="$(date +%Y-%m-%d)_${PREFIX}-gen$gen-vs-campeona"

    echo "=== generacion $gen: autojuego con la campeona $(basename "$champion") ==="
    "$SELFPLAY_BIN" --net "$champion" --ruleset "$RULESET" \
        --games "$GAMES" --threads "$THREADS" --seed $((20260918 + gen * 7919)) \
        --simulations "$SIMS" --opening-plies "$OPENING_PLIES" \
        --temperature "$TEMPERATURE" --temperature-plies "$TEMPERATURE_PLIES" \
        --stats --out "$dataset" || exit 1

    echo "=== generacion $gen: entrenamiento ==="
    window_args=()
    if [ "$WINDOW" = "auto" ]; then
        # Candidatos: los datasets del linaje hasta esta generacion, por
        # numero de generacion (no por orden alfabetico), del mas antiguo al
        # mas nuevo. Rutas con el prefijo "../../" del `cd python/az` de abajo.
        avail=()
        while IFS= read -r f; do avail+=("$f"); done < <(
            for f in "$DATA/selfplay-$PREFIX-gen"*.tksp; do
                [ -f "$f" ] || continue
                n="${f##*-gen}"; n="${n%.tksp}"
                case "$n" in ''|*[!0-9]*) continue;; esac
                [ "$n" -le "$gen" ] && echo "$n $f"
            done | sort -n | cut -d' ' -f2-)
        window_csv=()
        [ -f "$LOG" ] && window_csv=(--csv "../../$LOG" --current-gen "$gen")
        window_out=$( cd python/az && uv run python window.py \
            --prior-rows "$WINDOW_PRIOR_ROWS" --c "$WINDOW_C" \
            --alpha "$WINDOW_ALPHA" --beta "$WINDOW_BETA" \
            "${window_csv[@]}" "${avail[@]/#/../../}" ) || exit 1
        while IFS= read -r f; do
            [ -n "$f" ] && window_args+=("$f")
        done < <(printf '%s\n' "$window_out" | tr -d '\r')
        # Primer fichero elegido, sin el prefijo "../../": el borrado de abajo
        # solo toca los mas antiguos que este.
        window_oldest="${window_args[0]#../../}"
    else
        for w in $(seq $((gen - WINDOW + 1)) "$gen"); do
            [ -f "$DATA/selfplay-$PREFIX-gen$w.tksp" ] && window_args+=("../../$DATA/selfplay-$PREFIX-gen$w.tksp")
        done
    fi
    echo "    ventana de repeticion: ${#window_args[@]} dataset(s)"
    init_args=()
    # TRAIN_FROM=latest: arranca de la ultima red entrenada; `champion`: de la vigente.
    init_net="$champion"
    [ "$TRAIN_FROM" = "latest" ] && init_net="$latest_net"
    if [ "$WARM_START" = "1" ]; then
        # $init_net ($champion o $latest_net) es siempre una ruta absoluta
        # (ver su resolucion con realpath, tanto la inicial como la de cada
        # generacion aceptada o entrenada mas abajo), asi que no necesita
        # ningun prefijo relativo para funcionar dentro del `cd python/az`
        # de abajo.
        init_args=(--init "$init_net")
        echo "    arranque en caliente: --init $init_net"
    fi
    ( cd python/az && uv run python train_az.py \
        --dataset "${window_args[@]}" --out "../../$net" \
        "${init_args[@]}" \
        "${TRAIN_ARGS[@]}" ) || exit 1
    [ "$TRAIN_FROM" = "latest" ] && latest_net="$(realpath -e "$net.safetensors")"

    echo "=== generacion $gen: puerta contra la campeona vigente ==="
    "$ARENA_BIN" match \
        --agent "az:net=$net.safetensors" --agent "az:net=$champion" \
        --ruleset "$RULESET" --pairs "$GATE_PAIRS" \
        --seed $((1048576 * (100 + gen))) --openings "$GATE_OPENINGS" \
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

    if [ "$WINDOW" = "auto" ]; then
        # Solo los mas antiguos que el mas antiguo de la ventana de esta vuelta.
        # Solo si el mas antiguo elegido esta de verdad en la lista: si no,
        # no se borra nada (un desajuste de rutas borraria todo el linaje).
        oldest_found=0
        for f in "${avail[@]}"; do
            [ "$f" = "$window_oldest" ] && oldest_found=1
        done
        if [ "$oldest_found" = "1" ]; then
            for f in "${avail[@]}"; do
                [ "$f" = "$window_oldest" ] && break
                rm -f "$f"
            done
        else
            echo "aviso: $window_oldest no esta entre los candidatos; no se borra ningun dataset" >&2
        fi
    else
        old=$((gen - WINDOW))
        [ -f "$DATA/selfplay-$PREFIX-gen$old.tksp" ] && rm -f "$DATA/selfplay-$PREFIX-gen$old.tksp"
    fi
done

echo "campana terminada; campeona final $(basename "$champion"); registro en $LOG"

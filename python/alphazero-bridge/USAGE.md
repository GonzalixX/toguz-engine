# Puente TKP para alpha_zero_toguz_Qumalaq

Servidor TKP (`docs/tkp-protocol.md`) que envuelve el motor AlphaZero de terceros clonado en
`third_party/alpha_zero_toguz_Qumalaq`, un fork de Eraly-ml
(`https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq`, commit
`1c4faac94d4d936dfb9b728d9c5021b50753825c`, 2026-02-18) cuyo `LICENSE` es MIT con copyright
"(c) 2023 Michael Hu" (atribución completa en `THIRD_PARTY_NOTICES.md`), para enfrentarlo a
nuestros agentes en `tk-arena-cli`. No se modifica ningún fichero del autor: el puente importa sus módulos desde el
clon, reconstruye el estado de su entorno a partir de la posición TKP en cada `go` y usa
`kazakh_rules.py` como fuente de verdad para legalidad, notación y posición tras su jugada.

Requisitos: el clon en `third_party/alpha_zero_toguz_Qumalaq` (con
`checkpoints/training_steps_4800.ckpt`) y [uv](https://docs.astral.sh/uv/).

## Ficheros

| Fichero | Qué es |
| ------- | ------ |
| `kazakh_rules.py` | Traducción literal de `tk-core` para `Ruleset::kazakh()` sin dependencias: `Position` (`board`, `kazan`, `tuzdik`, `side`, `ply`), `from_tkfen`/`to_tkfen`, `legal_moves`, `apply`, `is_terminal` (orden de ADR 0005), `move_to_notation`, `parse_move`. |
| `tkp_bridge.py` | El servidor TKP y la subclase `KazakhToguzEnv` (dinámica de `kazakh_rules` dentro del MCTS del autor). |
| `tests/test_rules.py` | Valida `kazakh_rules` reproduciendo partidas TKN de nuestro núcleo (fixture versionado y todos los `experiments/results/*.tkn` locales si existen) y posiciones de pizarra. |
| `tests/test_bridge.py` | Mapeo de estado, `KazakhToguzEnv` ≡ `kazakh_rules` tras jugadas aleatorias, historial y una sesión TKP real por subproceso. |
| `tests/data/fixture-games.tkn.gz` | 588 partidas (226 `board-empty` y 200 por umbral de `fase1-10k-random`, 159 de `fase2-ab-d4-vs-greedy-eval` con tuzdiks, 3 adjudicadas por tiempo). Se regenera con `uv run python tests/make_fixture.py`. |

## Entorno

```bash
cd python/alphazero-bridge
uv sync                     # torch/torchvision CPU desde el índice de PyTorch, gym 0.25.2, numpy...
uv run pytest -q            # incluye la reproducción de todos los .tkn locales (~30 s con 8 procesos)
uv run pytest -q -m "not local_tkn"   # sin los .tkn locales
```

Desde la raíz del repo hay que pasar la ruta (o usar `--directory`): sin argumentos, pytest toma la
raíz como `rootdir`, no encuentra la configuración de este `pyproject.toml` y se pone a recolectar
los tests del clon de terceros.

```bash
uv run --project python/alphazero-bridge pytest -q python/alphazero-bridge
uv run --directory python/alphazero-bridge pytest -q
```

`TK_TEST_WORKERS=N` limita los procesos del test de `.tkn` locales (por defecto `min(8, núcleos)`).

## Lanzarlo a mano

Desde la raíz del repo (las rutas por defecto se resuelven respecto a la ubicación del script, no
del directorio de trabajo):

```bash
printf 'tkp\nnewgame\nisready\nposition startpos\ngo movetime 200\nquit\n' \
  | uv run --project python/alphazero-bridge python python/alphazero-bridge/tkp_bridge.py
```

`--log` escribe diagnósticos en stderr (tiempo de arranque, simulaciones, ms por simulación, rootQ
por jugada); sin él, stdout solo lleva líneas del protocolo y stderr queda en silencio salvo errores.

### Opciones (`setoption name <N> value <V>`)

| Opción | Tipo | Defecto | Efecto |
| ------ | ---- | ------- | ------ |
| `Ruleset` | combo | `kazakh` | Solo acepta `kazakh`; cualquier otro valor responde `info string error: ...`. |
| `Checkpoint` | string | ruta absoluta de `third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt` | Carga otro checkpoint (red fija 6 bloques / 128 filtros / FC 256, sin SE). |
| `Simulations` | spin 1..100000 | 200 | Simulaciones con `go depth`, `go infinite` o `go` sin límites. |
| `ParallelLeaves` | spin 1..256 | 4 | Hojas por lote de red (`--num_parallel` del script del autor); 1 usa `uct_search`. |
| `Threads` | spin 1..64 | 1 | `torch.set_num_threads`. |
| `Rules` | combo `native`/`kazakh` | `native` | `native`: su entorno tal cual en las simulaciones. `kazakh`: `KazakhToguzEnv`, con nuestras reglas. |
| `Seed` | spin | 1 | `set_seed` del autor (al fijarla y en cada `newgame`); la elección es voraz y sin ruido, así que apenas influye. |

### `go`

- `nodes n` → gasta `n` (o `n + ParallelLeaves` con `ParallelLeaves > 1`, por cómo itera
  `parallel_uct_search`) visitas de la raíz; `depth d`, `infinite` o nada → `Simulations`. Con
  `ParallelLeaves = 1` se exige un mínimo de 2 simulaciones reales (ver «Desviaciones»).
- `movetime T` → `clamp(floor((0,85·T − overhead) / ms_por_sim), 1, Simulations·50)` simulaciones,
  con `ms_por_sim` como EMA de la sesión (sembrada con una calibración de 32/192 simulaciones al
  arrancar). Además, la búsqueda se ejecuta en tramos de 16 simulaciones y se corta si el siguiente
  tramo no cabe en 0,85·T (ver «Desviaciones»).
- `wtime/btime [winc/binc]` sin `movetime` → presupuesto `min(restante/20 + inc/2, restante − 30)`
  como `movetime`.
- Salida: `info depth 1 nodes <visitas de la raíz> time <ms> nps <n> score <rootQ·1000> pv <jugada>`
  y `bestmove <jugada>`; `bestmove none` si la posición es terminal o no hay jugadas. El `score` es
  el valor de la red/MCTS en [-1000, 1000] desde el lado que mueve, **no** centésimas de piedra.

## Uso en la arena

Cada partida arranca un proceso nuevo (`tk-arena` construye los agentes por partida), así que
conviene `timeout=30000` para el saludo (el arranque en caliente son ~3–4 s; el primero en frío tras
`uv sync` llegó a ~10,6 s, por encima de los 10 s por defecto del cliente).

Línea probada (desde la raíz del repo), invocando directamente el Python del entorno:

```bash
./target/release/tk-arena-cli match \
  --agent "tkp:cmd=python/alphazero-bridge/.venv/Scripts/python.exe,args=python/alphazero-bridge/tkp_bridge.py,timeout=30000" \
  --agent ab:hash=16 --tc movetime=200 --pairs 2 --seed 1 --threads 2
```

Alternativa con uv (también probada; añade ~0,1 s de arranque):

```bash
--agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,timeout=30000,Rules=kazakh"
```

Notas del spec `tkp:`: los parámetros se separan por `,`; `args` separa argumentos por `;`; cualquier
clave distinta de `cmd`/`args`/`timeout` se envía como `setoption` (p. ej. `Simulations=400`,
`Rules=kazakh`). Ningún valor puede contener `,`; las rutas relativas con `/` funcionan en Windows.
En Linux/macOS el Python del entorno está en `.venv/bin/python`.

## Correspondencia de estado con su entorno

- Nuestro blanco (mueve primero) = su P1/"black" (fila 0, `black_player`); nuestro negro = su P2.
- `board[0]` = hoyos del blanco en orden de siembra, `board[1]` = hoyos del negro.
- `tuzduks[c]` = índice 0-based del tuzdik de `c` en la fila rival (`-1` si no tiene) = nuestro
  `tuzdik[c] − 1`. `kazans` igual; `steps = ply`; `winner = None`; `legal_actions` recalculadas.
- `board_history` (4 fotogramas, el más reciente en el índice 0): el puente guarda las posiciones
  recibidas y la resultante de cada `bestmove`; los fotogramas de semijugada ≤ 0 van a cero (como su
  `reset`), los desconocidos repiten el conocido más antiguo, y si la posición recibida no se sigue
  del historial (ply no creciente o hueco de más de dos semijugadas) se reinicia.

Diferencias de reglas del entorno del autor frente a las nuestras (relevantes con `Rules=native`):
las piedras sembradas en un tuzdik se quedan en el hoyo en vez de ir al kazan del dueño, y si el
siguiente jugador no tiene jugadas cada uno se lleva su fila (en vez de nuestro atsyrau). Con
`Rules=kazakh` las simulaciones siguen `kazakh_rules`; la red se entrenó con su dinámica.

## Desviaciones y detalles de implementación

- **Corte por tiempo en `movetime`.** El árbitro declara `timeout` si una jugada supera
  `movetime + 50 ms` (gracia por defecto de `--tc movetime`, medida alrededor de todo el intercambio).
  En la primera prueba, solo con la fórmula de la EMA, una jugada de final de partida tardó 252 ms con
  `movetime=200` (el coste por simulación cambia mucho entre posiciones). Por eso la búsqueda con
  `movetime` se ejecuta en tramos sobre una raíz que conservamos (`parallel_uct_search` del autor con
  `root_node`; su bucle solo depende del árbol, así que el árbol es el mismo que en una llamada única)
  y se corta si el siguiente tramo no cabe. Con `nodes`/`depth` es una única llamada.
- **Mínimo de simulaciones con `ParallelLeaves = 1`.** `_search` hace un `expand`+`backup` inicial en
  la raíz antes de llamar a la búsqueda del autor, así que `root.N == 1` ya al entrar. Con
  `ParallelLeaves = 1` se usa `mcts.uct_search`, cuyo bucle es `while root.N < sims`: con `sims == 1`
  eso es `1 < 1` (falso), no corre ninguna simulación real y `np.argmax(root.child_N)` elige la
  acción 0 sobre un vector de ceros, sin mirar legalidad (con `ParallelLeaves > 1`,
  `mcts.parallel_uct_search` compara contra `sims + ParallelLeaves`, que con `ParallelLeaves >= 2`
  siempre supera 1, así que no hace falta el mínimo ahí). Por eso, con `ParallelLeaves = 1`, `_search`
  eleva `sims` a un mínimo de 2 antes de buscar.
- La función de evaluación es exactamente el `eval_position` de `create_mcts_player` del autor
  (se extrae de su closure); el `device` se pasa como `torch.device('cpu')`.
- La búsqueda es síncrona: `stop` se ignora e `isready` durante un `go` se responde al terminar.

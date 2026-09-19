# Bot de PlayStrategy para Togyzqumalaq

Puente entre la Bot API de [playstrategy.org](https://playstrategy.org) y
`tk-engine` (protocolo TKP, ADR 0013): acepta retos, juega la partida
completa con el reloj real, y opcionalmente reta a humanos conectados
cuando está libre. No hay lógica de juego propia: las reglas viven en
`tkrules.py` (reexporta `python/alphazero-bridge/kazakh_rules.py`, la
traducción validada de `tk-core` para `Ruleset::kazakh()`) y la traducción
de jugadas en `ps_moves.py`. Contexto y decisiones en
`docs/adr/0020-bot-de-playstrategy.md`.

## Requisitos

- [uv](https://docs.astral.sh/uv/).
- El motor compilado: `cargo build --release -p tk-engine` desde la raíz
  del repo.
- Una cuenta BOT de PlayStrategy y su token OAuth (ver abajo).

## Cuenta BOT y token

El paso a cuenta BOT es **irreversible** y exige que la cuenta no haya
jugado ninguna partida todavía, así que conviene crear una cuenta nueva
solo para esto.

1. Crea la cuenta en playstrategy.org (sin jugar ninguna partida con ella).
2. Genera un token con el scope `bot:play`:
   `https://playstrategy.org/account/oauth/token/create?scopes[]=bot:play`
3. Guarda el token en la variable de entorno `PLAYSTRATEGY_TOKEN` (nunca en
   el repositorio; `.gitignore` cubre `.env`). En Windows:

   ```
   setx PLAYSTRATEGY_TOKEN "el-token-generado"
   ```

   Abre una terminal nueva para que `setx` surta efecto.

4. Comprueba la identidad y sube la cuenta a BOT:

   ```
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py whoami
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py upgrade
   ```

## Comandos

Todos los ejemplos se lanzan desde la raíz del repo.

- **`whoami`**: muestra la cuenta detrás del token y si ya es BOT.
- **`upgrade`**: sube la cuenta a BOT (irreversible, cero partidas jugadas).
- **`play`**: acepta retos y juega. Opciones principales (todas en
  `bot.py play --help`):
  - `--engine`: ruta al binario de `tk-engine` (por defecto
    `target/release/tk-engine[.exe]`).
  - `--net` / `--book`: `NetFile`/`BookFile` del motor; por defecto la
    campeona versionada `experiments/nets/kazakh/az-p7-gen6.onnx` y el libro
    `data/books/kazakh-az-gen7-book-fixed.tkb`. `--net ''` usa el buscador
    clásico sin red; `--book ''` juega sin libro.
  - `--hash`: opción `Hash` del motor en MiB (`0` = por defecto del motor).
  - `--opt Name=Value`: cualquier otra opción TKP (repetible).
  - `--min-initial` / `--min-increment`: reloj mínimo que se acepta en un
    reto entrante (por defecto 180 s / 0 s, ADR 0020 D3).
  - `--max-games`: partidas simultáneas (por defecto 1: un motor, toda la
    CPU).
  - `--no-bots` / `--casual-only` / `--rated-only`: filtros extra sobre
    retos entrantes.
  - `--latency-ms`: margen de red restado al propio reloj antes de
    pasárselo al motor (por defecto 500 ms).
  - `--games-dir`: dónde se guardan las partidas terminadas (por defecto
    `games/`).
  - `--no-greeting`: no manda el saludo de chat al empezar la partida.
  - Retos salientes (opt-in, ADR 0020 D4): `--matchmaking` (retar a humanos
    conectados mientras está libre), `--challenge USER` (repetible, implica
    `--matchmaking`), `--mm-clock` (reloj de los retos salientes, por
    defecto `5+2`), `--mm-rated` (por defecto son casuales), `--mm-interval`
    (segundos entre retos, por defecto 300), `--mm-no-leaderboard` (no leer
    el top 200 de Togyzqumalaq), `--mm-bots` (también retar a otros bots),
    `--state` (fichero con quién ha rechazado, por defecto `state.json`),
    `--dry-run` (solo registra a quién retaría, no envía nada).

## Primer arranque recomendado

1. Solo recepción de retos, para probar que el motor responde bien:

   ```
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play
   ```

2. Con retos salientes en seco (no envía nada, solo registra candidatos):

   ```
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking --dry-run
   ```

3. Con retos salientes reales:

   ```
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking
   ```

## Dónde quedan las partidas

Cada partida terminada se guarda como TKN en `games/` (gitignored, con
`state.json`: son datos de ejecución, no del repositorio). Son revisables
igual que cualquier otra partida del proyecto:

```
./target/release/tk-play analyse --tkn python/playstrategy-bot/games/<fichero>.tkn --engine ./target/release/tk-engine
```

## Mapa de casillas y jugadores

| PlayStrategy | tk-core |
| --- | --- |
| `p1` | Blanco (mueve primero) |
| `p2` | Negro |
| `a1`..`i1` | hoyos 1..9 de P1 (fila 1, en orden) |
| `i2`..`a2` | hoyos 1..9 de P2 (fila 2, al revés) |
| jugada `orig+dest` | `dest` es el hoyo donde cae la última piedra, misma aritmética que `rules.rs::sow_preview` |

## Cómo probar

```
uv run --project python/playstrategy-bot pytest -q python/playstrategy-bot
```

Los tests de `tests/test_tkp.py` están marcados `engine` y necesitan
`target/release/tk-engine[.exe]` construido; se saltan solos si no está.

## Lo que no hace

- No usa lobby, seeks, pools ni torneos: la Bot API de PlayStrategy no se
  los permite a una cuenta BOT, solo retos directos.
- No ofrece ni acepta tablas.
- No juega más de una partida a la vez por defecto (`--max-games 1`).
- No reta a nadie salvo que se pida explícitamente (`--matchmaking` /
  `--challenge`); por defecto solo responde a retos entrantes.

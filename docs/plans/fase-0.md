# Plan de la Fase 0 — Andamiaje y reglas

Referencia: `PROJECT_BRIEF.md` §5 Fase 0. ADR que la justifican: 0001–0008. Dudas de reglas: `docs/rules-open-questions.md`.

## Objetivo

Un `tk-core` completo y verificado: reglamentos, posición, generación de movimientos, siembra, captura, tuzdik, atsyrau, fin de partida, Zobrist, TK-FEN y TKN; con los siete criterios de aceptación del brief cumplidos y medidos.

## Alcance

**Entra:** `crates/tk-core`, `bins/tk-tools` (perft, conversión de notación), `tests/` (integración), `benches/` (criterion), CI, `docs/rules-kazakh.md`, `docs/rules-kyrgyz.md`, `docs/notation.md`, `README.md`, `CLAUDE.md`.

**No entra:** búsqueda, evaluación, agentes, arena, protocolo TKP, PyO3/Python, tablas de finales. Ningún crate vacío "para después".

## Prerrequisitos

1. Instalar Rust (`rustup`, canal `stable`) en la máquina. No está instalado.
2. `git init` y primer commit con el brief, el plan y los ADR.

## Pasos

Cada paso termina con tests verdes y un commit convencional.

### Paso 1 — Andamiaje (`chore:`)

- `Cargo.toml` del workspace, `rust-toolchain.toml`, `.gitignore` (`target/`, `data/**` salvo ficheros pequeños), `.github/workflows/ci.yml`.
- Paquetes `tk-core`, `tk-tools`, `tk-tests`, `tk-benches` con un `lib.rs`/`main.rs` mínimo que compile con clippy `-D warnings`.

### Paso 2 — Tipos base (`feat(core):`)

- `Color`, `Ruleset` (campos del brief + `tuzdik_captures_on_creation`, ver Q2), constructores `kazakh/kyrgyz/kozdatu/bestemshi/by_name`, `total_stones()`, `win_threshold()`.
- `Position` (ADR 0003), `Position::initial(&Ruleset)`, accesores, `Display` en forma de tablero legible.
- `Move`, `MoveList` (ADR 0006).
- `Outcome`, `Undo`.
- Test: tamaño de `Position` ≤ 48 bytes (`size_of`), posición inicial suma 162/98/50.

### Paso 3 — Zobrist (`feat(core):`)

- Tablas `const` con SplitMix64 (ADR 0004); `compute_key()`, `board_key()`.
- Test: dos posiciones distintas en un solo hoyo tienen claves distintas; claves estables (valor concreto de la posición inicial congelado en un test para detectar cambios de semilla).

### Paso 4 — Siembra, captura, tuzdik, atsyrau (`feat(core):`)

- `legal_moves`, `make_move` (con actualización incremental de la clave y atsyrau interno), `unmake_move`, `is_terminal` (ADR 0005).
- Invariante de conservación en `debug_assert!` tras cada jugada.
- Tests unitarios "de pizarra":
  - Apertura: 9 jugadas; `19` no captura; las otras ocho capturan 10 (criterio 3).
  - Siembra de un hoyo con 1 piedra (va al siguiente, origen vacío).
  - Siembra con vuelta completa (≥ 18 piedras) pasando por el origen y por un tuzdik.
  - Creación de tuzdik y sus tres prohibiciones; solo uno por jugador.
  - Piedras que caen en un tuzdik van al kazan del propietario (incluido el del rival durante mi jugada).
  - Atsyrau: el que mueve recoge el resto; tablero vacío; 81–81 tablas.
  - Umbral alcanzado por el rival durante mi jugada.
  - `max_plies`.
  - Los mismos tests parametrizados para kozdatu y bestemshi donde aplique.

### Paso 5 — Perft y partidas cortas (`test:`)

- `perft` con histogramas (ADR 0007) en `tk-core::perft` (sin paralelismo) y comando `tk-tools perft` paralelo con `rayon`.
- Tests: perft 1–8 exactos (CI); perft 9–11 `#[ignore]`; 1.391 partidas terminadas en la semijugada 11 y 4 con 88:10.
- Si algo no cuadra: protocolo del ADR 0007. **No se pasa al paso 6 con un perft rojo.**

### Paso 6 — Fuzzing e invariantes (`test:`)

- 10.000 partidas aleatorias por reglamento (semilla fija): conservación de piedras en cada jugada, terminación antes de `max_plies` o adjudicación correcta (criterio 4).
- 10⁶ posiciones aleatorias (muestreadas de partidas aleatorias): `make` + `unmake` restaura bit a bit y `key == compute_key()` (criterio 5).

### Paso 7 — Notación (`feat(core):`)

- `docs/notation.md` completo (ADR 0008).
- TK-FEN: `to_tkfen`, `from_tkfen`, con validación.
- Notación de jugada: `move_to_notation`, `parse_move`.
- TKN: `Game` (posición + reglamento + historial de jugadas y claves), `to_tkn`, `from_tkn`, `TknWriteOptions`.
- Tests: ida y vuelta escribir → leer → escribir idéntico sobre partidas aleatorias y sobre ejemplos escritos a mano; errores claros ante entradas inválidas (criterio 6).
- `tk-tools`: `tkfen` (imprimir tablero desde TK-FEN), `tkn check` (validar fichero).

### Paso 8 — Rendimiento (`perf:`)

- `benches/movegen.rs` con criterion: `legal_moves`, `make_move`+`unmake_move` sobre un conjunto fijo de posiciones (apertura, medio juego, final), y perft(6) como macro-benchmark.
- Objetivo: > 20 M make/unmake por segundo por núcleo (criterio 7). Resultado registrado en `benches/RESULTS.md` con CPU, versión de Rust y fecha.
- Si no se alcanza: primero medir dónde va el tiempo; candidatos en orden: siembra por vueltas completas con aritmética en lugar de bucle piedra a piedra, monomorfización interna por `P`, reducción de la tabla Zobrist. Cada cambio con antes/después.

### Paso 9 — Documentación y cierre (`docs:`)

- `docs/rules-kazakh.md` y `docs/rules-kyrgyz.md`: reglas tal como están implementadas, con referencias a las dudas abiertas.
- `README.md` actualizado (qué es, cómo compilar, cómo testear, cómo correr perft).
- `CLAUDE.md` actualizado con comandos y arquitectura de `tk-core`.
- Addendum en ADR 0007 con la tabla de perft obtenida y, si hubo discrepancias, su explicación.

## Criterios de aceptación (mapa)

| # | Criterio del brief | Dónde se comprueba |
| --- | --- | --- |
| 1 | Perft 1–11 exacto | `tests/perft.rs` (1–8 en CI, 9–11 `#[ignore]`) |
| 2 | 1.391 partidas en 11 semijugadas, 4 con 88:10 | `tests/perft.rs` (histogramas) |
| 3 | 9 jugadas iniciales, ocho capturan 10, `19` no | `tk-core` unit test + `tests/opening.rs` |
| 4 | Conservación en 10.000 partidas aleatorias | `tests/invariants.rs` |
| 5 | make/unmake bit a bit en 10⁶ posiciones | `tests/invariants.rs` |
| 6 | TK-FEN y TKN ida y vuelta | `tests/notation.rs` |
| 7 | > 20 M make/unmake por segundo por núcleo | `benches/movegen.rs`, `benches/RESULTS.md` |

## Riesgos

- **Los perft no cuadran** por un matiz de reglas (Q2, Q4 son los candidatos más probables). Mitigación: opciones de configuración desde el principio y protocolo del ADR 0007.
- **Rendimiento** por debajo del objetivo en Windows/MSVC. Mitigación: benchmark antes de optimizar; las tres optimizaciones candidatas están identificadas.
- **Ambigüedad en la notación** de las fuentes kazajas (anotaciones de kazan, símbolos). Mitigación: el parser es tolerante, el escritor es determinista, y la especificación está en `docs/notation.md`.

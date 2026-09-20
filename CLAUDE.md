Actualiza este archivo y la documentación del repositorio según avance el proyecto. Este fichero es solo el mapa rápido: el detalle vive en los documentos que enlaza, no aquí.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión y estado: `README.md`; brief fundacional (histórico, superado pieza a pieza): `docs/history/project-brief.md`. Decisiones de diseño: `docs/adr/`. Arquitectura por crate, al día: `docs/architecture.md`. Dudas de reglas: `docs/rules-open-questions.md`. Fases cerradas: `docs/history/fase-N.md`. Planes vivos (los que quedan tras cerrar una fase): `docs/plans/`. Estado del arte externo: `docs/external-contenders.md`. Revisiones de estado del motor y del rumbo: `docs/reviews/` (la del 2026-09-20 dio origen al roadmap actual y a ADR 0022).

Ocho fases (0-7) cerradas, ninguna abierta. El trabajo vivo está en `docs/roadmap.md`, que lista **solo lo que falta**, en orden. Cada medición concreta vive fechada en `experiments/log/AAAA-MM-DD-*.md`; `experiments/ELO.md` es solo la escalera de una pantalla y el índice hacia esos ficheros. Agente campeón: `az` con `data/nets/kazakh/az-p7-gen6.onnx`, tablas de finales del juego real (`kazakh`, `s = 0..7`) y libro de aperturas (`data/books/kazakh-az-gen7-book-fixed.tkb`).

**Objetivo (Gonza, 2026-09-20): el motor más fuerte de este juego a *todos* los controles** — cortos, medios, largos y sin límite. No solo a `movetime=100`, que es donde está medida casi toda la escalera. El motor y el gestor de reloj son cosas separadas, y el motor tiene que poder medirse sin que la gestión del tiempo forme parte de la respuesta.

Protocolo de medición (ADR 0019 y sus addenda del 2026-09-20, **léelos antes de medir nada**): cribado barato con SPRT, decisión a N fijo sin `--sprt`, y solo la decisión entra en `experiments/ELO.md`. Encima de eso, cuatro reglas que costaron un día entero de aprender:

- **Calidad de búsqueda se mide a nodos fijos**, velocidad con el bench, y fuerza de juego bajo reloj. La escalera histórica a `movetime=100` mezcla las tres.
- **Una aceleración se cobra en Elo o en tiempo, nunca en las dos.** Bajo `movetime=`/`clock=` da fuerza y no devuelve reloj; bajo `nodes=` o en autojuego devuelve reloj y no da fuerza. «Pares por minuto» no mide velocidad de motor bajo `movetime=`.
- **Nodos/s agregado sobre partidas no mide nada aquí**: lo domina un ~1,2 % de semijugadas en régimen terminal, donde una simulación no llama a la red y cuesta ~65 ns frente a ~12 µs.
- **«Máquina libre» se comprueba por carga**, no por lista de nombres de proceso. Ocho `yes.exe` huérfanos contaminaron 18 horas de medición sin que ninguna comprobación los viera.

Antes de tocar código: lee `docs/adr/index.md`, `docs/architecture.md` y `docs/roadmap.md`.

**Gotchas que no son obvias por el código:**

- `az`, `ab-nnue`, `uct` y la sonda de tablas de finales **no son el agente por defecto** de ningún binario: siempre opt-in explícito por `net=`/`nnue=`/`tb=`.
- `AzAgent::score` refleja el **resultado** de la partida, no el margen en piedras: no lo trates como centipeones.
- Kozdatu y kyrgyz no tienen tablas de finales generadas.
- La sesión de ONNX Runtime se carga con **un solo hilo intra-op** (`SessionThreads::SINGLE_THREADED`), no con los defectos de ORT: hay una sesión por partida concurrente y los defectos crean un pool por core y por sesión. Vale 2,1×. Si cambia el tamaño de la red, hay que rehacer la rejilla con `crates/tk-arena/examples/ort_thread_scaling.rs`.
- Las rondas de `search_gumbel` **doblan hasta que una no cabría en el reloj, y entonces se dimensionan** a lo que quepa (ADR 0016, addendum 2026-09-20). Antes doblaban a ciegas y la ronda cortada se tiraba: eso se comía el 28,2 % de cada jugada. Consecuencia: a igual reloj la jugada puede diferir de la de cualquier medición anterior al 2026-09-20.
- `Budget` sin tiempo y sin nodos no es «ilimitado»: son **32 simulaciones** en una sola ronda, o sea el modo más débil que hay. Decidido por Gonza que pase a ser un error (`docs/roadmap.md` §5), pendiente de implementar.
- `experiments/` son registros (mediciones, campañas, revisiones); lo que un binario lee o escribe (redes, datasets, tablas de finales, libros, partidas) vive bajo `data/`.
- La única diferencia de reglas entre `tk-core` y la variante `togyzkumalak` de PlayStrategy es el tope de 500 medias jugadas (`max_plies`), que PlayStrategy no tiene; su Bot API manda los jugadores como `p1`/`p2` aunque el ejemplo de su propia especificación diga `white`/`black` (ADR 0020).

# Crates

Detalle completo y al día de cada uno: `docs/architecture.md`.

- `tk-core`: reglas, posición, movimientos, Zobrist, perft, notación. `#![forbid(unsafe_code)]`, cero IA.
- `tk-eval`: evaluación clásica por rasgos lineales (pesos desde YAML).
- `tk-search`: alfa-beta (PVS/MTD(f)) y MCTS/PUCT/Gumbel (`mcts`), con sonda de tabla de finales opcional.
- `tk-agents`: fábrica de agentes por nombre (`random`, `greedy-*`, `ab`/`ab-classic`/`ab-nnue`, `uct`, `az`).
- `tk-arena`: árbitro, torneos, estadística. `tk-protocol`: protocolo TKP.
- `tk-tablebase`: tablas de finales por análisis retrógrado, con tuzdik.
- `tk-nnue`: codificación de entrada y cuantización NNUE.
- `tk-net`: inferencia ONNX de la red de política/valor/margen.
- `tk-book`: libro de aperturas, formato binario indexado por Zobrist.
- `tk-clock`: control de tiempo (`TimeControl`, `ClockManager`, `clock_budget*`), depende solo de `tk-core`; `tk-arena`/`tk-protocol`/`tk-play` lo usan.
- `tk-formats`: formatos de dataset en disco que Rust escribe (NNUE y autojuego), leídos en Python vía `python/tkformats`.
- `bins/tk-tools`, `tk-arena-cli`, `tk-engine`, `tk-tbgen`, `tk-selfplay`: ver `docs/cli.md` para su uso.
- `apps/tk-play`: no un binario fino, una aplicación (juego, análisis, tablero servido en el navegador).
- `python/alphazero-bridge`, `nnue`, `az`, `tkformats`, `tuning`, `plots`, `playstrategy-bot`: entrenamiento, puente externo, lectores de dataset compartidos (`tkformats`) y el bot de PlayStrategy (ADR 0020; cuenta BOT `Priapo`, juega con `tk-engine` por TKP, retos salientes opt-in y casuales por defecto), todos con `uv`. Uso de cada uno en su propio `USAGE.md`.
- Modelos entrenados versionados en `data/nets/kazakh/`; la campeona es `az-p7-gen6.onnx`. Datasets y tablas de finales quedan fuera de git.

# Comandos

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --message-format=short -- -D warnings
cargo test --workspace --quiet
cargo test --workspace -- --ignored                        # lentos: perft 9-11, fuzzing completo
cargo test -p tk-core nombre_del_test                      # un test unitario
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
./target/release/tk-tools perft --depth 11 --stats --ruleset kazakh
./target/release/tk-arena-cli match --agent A --agent B --pairs 2000 --seed 1 --out nombre [--sprt] [--tc movetime=…|nodes=…|depth=…] [--threads N]
printf 'tkp\nnewgame\nposition startpos\ngo depth 6\nquit\n' | ./target/release/tk-engine
./target/release/tk-play serve --engine ./target/release/tk-engine   # tablero jugable en el navegador, 127.0.0.1 solamente
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking --dry-run   # bot de PlayStrategy (ADR 0020); token en PLAYSTRATEGY_TOKEN
```

Manual completo de subcomandos y opciones de cada binario: `docs/cli.md`. CI ejecuta fmt, clippy `-D warnings`, test, bench `--no-run` y `pytest` en los proyectos de `python/`; todo commit debe pasarlos.

# Invariantes que no se negocian

- Verdad de corrección del núcleo: perft e histogramas exactos del brief §5 (ADR 0007). Un perft rojo bloquea todo.
- `Position` no conoce su `Ruleset`: pasar siempre el mismo. `Undo` es instantánea completa.
- En la arena la unidad es el **par** (misma apertura, colores intercambiados). `--threads 1` reproduce exactamente; **por encima de un hilo, las partidas solo son reproducibles estadísticamente** desde que existe la cola de evaluación compartida (ADR 0010, addendum 2026-09-20). La invariante vieja —`T` hilos y 1 hilo dan las mismas partidas— se cambió a propósito por el acelerador, no se rompió por accidente: el Elo sigue siendo válido, lo que se pierde es repetir un experimento jugada a jugada.

# Reglas de trabajo (brief §8)

- Un ADR por decisión relevante; los existentes no se reescriben, se añaden addenda fechados.
- Medir con `criterion` antes de optimizar. Nada de `unsafe` salvo un punto caliente medido y justificado.
- **Nada de retrocompatibilidad en el código** (ADR 0021 D7). Cuando un cambio sustituye a algo, lo viejo se borra en el mismo commit: sin variantes en desuso, sin banderas de compatibilidad, sin dos implementaciones de la misma cosa conviviendo, sin código muerto «por si acaso». Solo se queda lo mejor hecho. Si algo se midió y no ganó, se borra; su registro vive en el ADR y en `experiments/ELO.md`, no en el árbol. Las dos excepciones, y son las únicas: los **formatos en disco** (`.tkb`/`.tkds`/`.tbz`), porque hay datos ya generados que costarían días de máquina regenerar, y **TKP**, que habla con programas de terceros — en esos dos, romper es una decisión que se consulta.
- Preguntar antes de cambiar un contrato público de `tk-core`, añadir una dependencia pesada, o tocar algo de terceros.
- Una duda de reglas genuina va a `docs/rules-open-questions.md`, nunca se resuelve por cuenta propia.
- Commits convencionales en español (`feat(core):`, `fix:`, `perf:`, `test:`, `docs:`, `chore:`). Nunca poner a Claude como autor ni coautor.
- Documentación de proyecto en inglés desde ADR 0021: código y doc comments ya estaban en inglés y no cambian. Los documentos nuevos nacen en inglés; los existentes migran de uno en uno (`docs/roadmap.md` §8.1), nunca dos copias del mismo documento en idiomas distintos — migración en curso, no terminada. No reabrir decisiones del brief §1 ni de los ADR sin discutirlo con Gonza.

# Subagentes

Están en `.claude/agents/`; el modelo de sesión es el **coordinador**: diseña, decide, escribe las especificaciones, revisa y hace los commits. Los subagentes ejecutan.

- Invoca por `subagent_type` con el nombre del agente. El prompt lleva solo la tarea (objetivo, ficheros, ADR, criterio de éxito, qué no tocar); nunca el rol ni la ruta a su `.md`.
- Ediciones pequeñas (un fichero, pocas líneas): hazlas tú. Tareas de varios ficheros con especificación cerrada: `implementer` / `test-writer`, en paralelo si no comparten ficheros, y `reviewer` después.
- Toda salida larga de `cargo` va por `verifier`. Torneos, SPRT y registro en `experiments/ELO.md` van por `experiment-runner`.
- Fallo sin causa clara (perft, invariante, búsqueda que diverge del minimax de referencia): `bug-hunter`. Cierre de paso: `docs-writer`.
- Nada de sonnet/haiku llega a commit sin pasar por el coordinador o `reviewer`.

# Ahorro de tokens

- `cargo` siempre con `--quiet` / `--message-format=short` y filtrado con `grep`; nunca leer un log entero para sacar una línea.
- Buscar antes de leer (`rg -l` o `| head` si es por Bash); leer rangos, no ficheros enteros. No releer lo que ya está en contexto.
- El directorio de trabajo ya es la raíz del repo y persiste entre comandos: no antepongas `cd "C:/..." &&`; usa rutas relativas.
- Nunca parafrasear un error de compilador o de test: el texto literal es el dato de trabajo. Comprimir el comando es seguro; comprimir el error, no.

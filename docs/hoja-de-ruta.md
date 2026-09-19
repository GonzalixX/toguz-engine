# Hoja de ruta: lo que queda después de la ronda de publicación

Este documento lista mejoras, ordenado por lo
que más acerca al objetivo del brief (el motor más fuerte posible).

Convención de esfuerzo: **S** = una sesión, **M** = varias sesiones,
**L** = una fase con plan propio

---

## 1. Fuerza: las palancas grandes sin tocar

### 1.1 Búsqueda en varios hilos (L)

- **Qué.** `tk-search` es estrictamente monohilo: alfa-beta sin Lazy SMP
  (`Options` no tiene `threads`, la TT no es concurrente) y `search_gumbel`
  es un bucle secuencial. En la máquina de referencia (16 hilos) se usa 1.
- **Por qué.** Es el mayor multiplicador de cómputo por jugada disponible y
  no requiere entrenar nada. Un motor que aspira a competir con reloj de
  horas no puede regalar 8-16× de nodos.
- **Diseño mínimo.** Lazy SMP para alfa-beta: TT compartida con entradas
  atómicas (`AtomicU64` empaquetado, sin `unsafe`), `N` hilos con la misma
  raíz y profundidades desfasadas, parada por `AtomicBool` (ya existe). Para
  Gumbel: paralelismo por candidata en la raíz (cada hilo una candidata del
  _sequential halving_) o _virtual loss_ sobre el árbol en arena con
  `Mutex` por nodo; medir cuál sale mejor a igualdad de tiempo.
- **Hecho cuando.** `Threads=N` en TKP (la opción se retiró en la ronda de
  publicación precisamente para no anunciarla vacía); escalado de nodos/s
  medido con `criterion` para 1, 2, 4, 8, 16; SPRT a igualdad de tiempo real
  de `Threads=8` contra `Threads=1` con `elo1 = 20`; y la arena sigue dando
  partidas idénticas con `T` hilos si cada agente usa 1 hilo (invariante de
  `CLAUDE.md`; con agentes multihilo la reproducibilidad exacta se pierde y
  hay que documentarlo en ADR 0010).
- **Depende de.** Nada. Es lo primero que haría.

### 1.2 Inferencia por lotes en `search_gumbel` (M)

- **Qué.** `tk_net::PolicyValueNet::evaluate_batch` existe y está testeada;
  nadie la llama. Cada simulación paga un `Session::run` con lote 1 detrás
  de un `Mutex<Session>` (`crates/tk-net/src/lib.rs`,
  `crates/tk-agents/src/net_eval.rs`).
- **Por qué.** ADR 0016 midió que el 94-98 % del tiempo de autojuego está
  dentro de la red. Agrupar 8-32 hojas por llamada multiplica las
  simulaciones por segundo, en CPU y más aún si algún día se despacha a GPU.
- **Diseño mínimo.** Recoger hojas pendientes con _virtual loss_, evaluar en
  lote, retropropagar. Cambia `LeafEvaluator` (añadir `evaluate_batch` con
  implementación por defecto que itera) sin romper `UniformRollout`.
- **Hecho cuando.** Simulaciones/s medidas antes y después en
  `benches/mcts.rs`; SPRT a igualdad de tiempo de `az` con lotes contra sin
  lotes; `tk-selfplay --stats` muestra el reparto simulación/inferencia.
- **Depende de.** Mejor después de 1.1, porque el diseño de hilos condiciona
  cómo se recogen las hojas.

### 1.3 Pondering (S-M)

- **Qué.** Ni `tk-engine` ni el protocolo TKP (`crates/tk-protocol/src/message.rs`)
  tienen `ponder`/`ponderhit`.
- **Por qué.** Contra un rival con reloj es hasta la mitad del tiempo de
  cálculo disponible.
- **Hecho cuando.** ADR 0013 con addendum del comando; `tk-play` y
  `tk-arena` lo usan bajo `clock=`; partido con reloj de partida (no
  `movetime`) que mida la ganancia.
- **Depende de.** 1.1 (pensar en el turno del rival solo sirve si hay hilos
  libres o se acepta perder la respuesta inmediata).

### 1.4 Red mayor y entrenamiento a escala (L)

- **Qué.** La campeona `az-p7-gen6` es un perceptrón 237 → 256 → 256 con
  tres cabezas (~130.000 parámetros), entrenado con unas horas de cómputo.
  La Fase 7 cerró diciendo que "las palancas de datos se están agotando" y
  que lo siguiente es "una red mayor", descartada por presupuesto y por falta
  de red de seguridad numérica PyTorch↔Rust (ADR 0016, addendum "Bloque A").
- **Por qué.** El estado del arte que el brief critica se entrenó con el
  mismo orden de magnitud de datos que nosotros (216.000 partidas, 26 M de
  posiciones en la primera campaña). No hay motivo para esperar ser "el más
  fuerte" con ese presupuesto.
- **Diseño mínimo.** (a) Test de equivalencia numérica PyTorch↔`ort` sobre
  un fixture (mismo `input`, tolerancia `1e-5`) para poder cambiar la
  arquitectura sin miedo. (b) Barrido de anchura/profundidad (512×512,
  4 capas, bloques residuales) con el protocolo de dos etapas de ADR 0019.
  (c) Ventana de repetición de 4-8 generaciones cargada desde disco en
  lotes (`python/az/dataset.py`), que hoy está limitada a 2 por los 15,3 GB
  de RAM. (d) Mezcla resultado/búsqueda en el objetivo de valor: el campo
  `root_value` del `.tkds` v2 ya se escribe y nada lo lee (ADR 0016,
  addendum "Bloque C"); es "la palanca más prometedora sin tocar" según el
  cierre de la Fase 7.
- **Hecho cuando.** Nueva campeona por el criterio de ADR 0019 (etapa 2,
  N fijo, `elo_ci95[0] > 0` contra `az-p7-gen6`), y la curva de Elo por
  generación regenerada con `python/plots`.
- **Depende de.** 1.2 abarata cada generación; sin ella también se puede
  hacer, más lento.

### 1.5 Gumbel: `c_visit`, `c_puct`, `m` y simulaciones en juego (M)

- **Qué.** La Fase 7 barrió `c_scale` (H0 en 0,5 y 2,0) y `normalise_q`
  (H1 en cribado, H0 en etapa 2, queda apagada). `c_visit = 50`,
  `c_puct = 1,5`, `m = 16` y `simulations = 32` siguen en los valores del
  artículo, sin barrer (ADR 0016 D7).
- **Hecho cuando.** Cada parámetro con su cribado de etapa 1 y, si pasa,
  etapa 2, registrado en `ELO.md` según ADR 0019.
- **Depende de.** Nada.

### 1.6 Tablas de finales: decidir su destino (S para decidir, L para ampliar)

- **Qué.** `kazakh` `s = 0..7` (7 o menos piedras en el tablero, de 162),
  5,75 GiB. La sonda en `az` dio +6,5 y +16,5 Elo sin significación. No
  existe ninguna estadística de cuántas veces la sonda acierta en partidas
  reales.
- **Por qué.** Sin tasa de acierto no se puede saber si ampliar a `s = 8..9`
  (que exige la lectura desde disco decidida y no implementada, ADR 0014
  addendum de cierre de la Fase 6) vale su coste, o si las tablas son un
  resultado matemático que no toca al juego competitivo.
- **Hecho cuando.** Contador de sondas/aciertos por partida en
  `AgentReport` y en el informe de la arena; con ese dato, decisión escrita
  como addendum de ADR 0014: ampliar, publicar como artefacto aparte
  (GitHub Release, brief §10.2 las llamaba "aportación publicable"), o
  congelar.
- **Depende de.** Nada.

---

## 2. Medición: lo que haría creíble "el más fuerte"

### 2.1 Controles de reloj largos (M)

- **Qué.** Toda la escalera de `ELO.md` está a `movetime=100` salvo la
  curva de la Fase 5 (hasta 2000 ms) y el gestor de tiempo (3 y 8 s de
  base). Los controles oficiales son horas por jugador o 7 min en blitz.
- **Por qué.** Un motor de búsqueda profunda y otro de 32 simulaciones
  cambian de orden con el tiempo; el ranking actual no se puede extrapolar.
- **Hecho cuando.** Al menos `movetime=5000` y `clock=420000+0` (blitz de
  7 min) para `az` completo contra `ab-nnue` y `ab-classic`, con el protocolo
  de ADR 0019, aunque sean 100 pares con `--threads` alto. Después, una
  serie a `clock=3600000` con pocos pares solo para comprobar que no hay
  faltas ni degradación.
- **Depende de.** 1.1 y 1.3 cambian el resultado; medir antes y después.

### 2.2 La anomalía del +62 Elo (S-M)

- **Qué.** El motor por TKP gana al mismo agente en proceso con la misma
  red y el mismo control (`docs/plans/fase-6.md` §Cierre). El protocolo
  solo puede costar tiempo. Sigue abierta tras la Fase 7.
- **Por qué.** Afecta a la confianza en todas las mediciones: o hay un bug
  en el agente en proceso, o la arena no reparte el tiempo como cree.
- **Hecho cuando.** La arena registra tiempo y nodos **por color** en cada
  partida; se repite el experimento; se encuentra la causa y se cierra con
  addendum en ADR 0017. La Fase 7 unificó `tk_agents::build_az` para que
  no haya dos rutas de construcción divergentes; ese es el punto de partida.
- **Depende de.** Nada. Debería ir antes de cualquier medición nueva.

### 2.3 Anclas externas que anclen (M, en parte manual)

- **Qué.** Inventario en `docs/contendientes-externos.md`. Hecho: motor
  AlphaZero aficionado (automatizado) y una partida ganada a TogyzQumalaq
  Pro (manual). No hecho: programa de Shambayev (Android), Toguz Arena con
  cuenta, Master Pro (protocolo escrito en
  `experiments/results/manual/master-pro-protocolo.md`, sin ejecutar).
- **Hecho cuando.** Al menos 10 partidas registradas en `.tkn` contra cada
  rival externo fuerte, con reloj declarado, en
  `experiments/results/manual/`, y una fila en `ELO.md` §"Anclas externas"
  con marcador e intervalo aunque sea ancho.
- **Depende de.** Tiempo de Gonza; el motor ya juega sin estado por TKP y
  `tk-play serve` tiene modo `external`.

### 2.4 Puente a una escala humana (M, manual)

- **Qué.** La escalera está anclada en `random = 0`. No hay ninguna cifra que
  diga si el motor juega como principiante o como maestro.
- **Hecho cuando.** Partidas contra jugadores con clasificación conocida
  (federación kazaja o kirguisa, o plataformas con Elo) y una estimación,
  aunque sea de ±200 Elo, escrita en `ELO.md`.
- **Depende de.** 2.3 y de contactos externos.

### 2.5 Reproducibilidad por YAML (M)

- **Qué.** Brief §7.6: "cada experimento es un fichero YAML versionado".
  Solo hay 10 YAML de la Fase 2 en `experiments/configs/`; el resto vive en
  comandos dentro de `ELO.md` y en `experiments/az-campaign.sh`.
- **Hecho cuando.** `tk-arena-cli run --config experiments/configs/<x>.yaml`
  reproduce cualquier fila de `ELO.md` desde la Fase 3 en adelante, y el
  índice de `experiments/results/README.md` enlaza el YAML de cada JSON.
- **Depende de.** Nada; es trabajo mecánico.

---

## 3. Código: lo medio-difícil que la ronda de publicación dejó fuera

| Qué                                                                                                                                                                                                | Por qué se dejó                                                                                                              | Hecho cuando                                                                                            | Esfuerzo           |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- | ------------------ |
| `ort`/`tk-net` opcional detrás de una _feature_ en `tk-agents` (y `tk-net` con `default-features = false`)                                                                                         | Toca la fábrica `spec.rs` (600 líneas cambiadas en la Fase 7) y a cinco binarios; riesgo alto para un agente sin supervisión | `cargo build -p tk-arena-cli --no-default-features` compila sin descargar ONNX Runtime; CI lo comprueba | M                  |
| Un solo `TimeControl` (hoy dos: `tk_arena::referee` y `bins/tk-play/src/tc.rs`) en un crate `tk-timecontrol` sin dependencias                                                                      | Depende del punto anterior: `tk-play` duplicó el parser precisamente para no arrastrar `ort`                                 | `DEFAULT_GRACE` declarado una vez; los tests de `tc.rs` pasan contra el tipo común                      | S tras el anterior |
| Número mágico en los tres formatos que no lo tienen (`.tkb`, `.tkds` NNUE, `.tbz`) y un `tk-format` común con `{magic, version, len, crc32}`                                                       | Cambia el formato en disco: invalida 5,75 GiB de tablas y los datasets; exige versión 2 con lectura de la 1                  | Cada formato rechaza un fichero de otro tipo con error claro; test cruzado                              | M                  |
| Extensión distinta para los dos formatos que comparten `.tkds` (NNUE y autojuego, este ya con magia `TKSP` y v2)                                                                                   | Toca scripts, docs, fixtures y `az-campaign.sh`                                                                              | `*.tksp` para autojuego; `python/az` rechaza `.tkds` por extensión antes de abrir                       | S                  |
| `missing_docs = "warn"` a nivel de workspace para que los `bins/` queden cubiertos                                                                                                                 | Los binarios tienen ítems sin documentar; con `-D warnings` en CI rompe hasta documentarlos                                  | `cargo clippy --workspace -- -D warnings` en verde con la lint activa                                   | S-M                |
| `Game::clear_adjudication` (sin llamadas) y `Game::repetition_count` (solo diagnóstico) en la API pública de `tk-core`                                                                             | Contrato público de `tk-core`: se pregunta antes de tocarlo (CLAUDE.md)                                                      | Decisión de Gonza: quitar, o marcar `#[doc(hidden)]`, o darle uso a `repetition_count` en Q5            | S                  |
| Dividir `bins/tk-tools/src/main.rs` (~1.900 líneas, 9 subcomandos) en un módulo por subcomando, y `crates/tk-search/src/mcts.rs` (~3.800 tras la Fase 7) en `tree` / `gumbel` / `uct`              | Mecánico pero grande; sin valor funcional                                                                                    | Ningún fichero `.rs` por encima de ~1.200 líneas                                                        | M                  |
| `tk-play` como crate/repositorio aparte, o dejar de llamarlo "interfaz mínima" (6.100 líneas Rust + 2.850 de frontend); servidor HTTP con un hilo por conexión (hoy una `Session` global en serie) | Decisión de producto de Gonza                                                                                                | Decisión escrita en ADR; si se queda, `serve` atiende el CSS mientras el motor piensa                   | S para decidir     |
| Paquete común `python/common` para lo duplicado entre `python/az` y `python/nnue` (`train_val_split`, `export.py`, `iter_batches`, lectura de cabecera + CRC)                                      | Exige convertir los cinco proyectos `uv` en un workspace                                                                     | Cero funciones idénticas entre los dos; un solo `uv.lock` o workspace declarado                         | M                  |
| `python/plots` sin tests ni CI, y con los puntos de repetición de gen7/gen13 escritos a mano en `az_campaign.py` (contradice `docs/img/README.md`)                                                 | Menor                                                                                                                        | Los dos puntos salen de un CSV; `pytest` en CI para `python/plots`                                      | S                  |
| Torch CPU para la CI (hoy instala la build CUDA de 2,5 GiB para correr en CPU)                                                                                                                     | El comentario del `ci.yml` explica la decisión; cambiarla es una prueba en Windows                                           | Extra `[cpu]` en `pyproject.toml` con índice `pytorch-cpu`; CI en menos de la mitad de tiempo           | S                  |
| `uct` a `movetime=1000`: mejorado en la Fase 6, no re-verificado en el control original                                                                                                            | Solo medición                                                                                                                | 24 pares a `movetime=1000` con cero `timeout` registrados en `ELO.md`                                   | S                  |
| `tk-tools tablebase-stats` subestima el pico de RAM en formatos con simetría (5,8 predicho, 7,65 GiB real)                                                                                         | Modelo de coste                                                                                                              | Predicción dentro del 10 % en `kazakh` `s = 7`                                                          | S                  |
| Benchmarks que faltan: `tk_tablebase::Probe`, inferencia `tk-net`, `tk-book`; y `benches/RESULTS.md` sin una sola cifra de MCTS/Gumbel aunque `benches/mcts.rs` existe                             | Medición                                                                                                                     | Sección MCTS en `RESULTS.md` con la máquina de referencia                                               | S                  |

---

## 4. Decisiones de repositorio que solo puede tomar Gonza

- **Binarios en git.** Hay ~13 MiB de `.onnx`/`.safetensors` versionados (dos
  campañas) y cada red nueva añade ~510 KiB permanentes. Como ya están en
  el historial y publicados, quitarlos del árbol no reduce el clon; la
  alternativa real es GitHub Releases o LFS **a partir de ahora**, dejando
  en git solo la campeona vigente y la NNUE. Decidir antes de la siguiente
  campaña.
- **`.claude/` publicado.** Los nueve subagentes, la skill `cerrar-fase` y
  `settings.json` (con el hook que bloquea la coautoría) están versionados.
  Publicarlo cuenta cómo se construyó el proyecto; es legítimo, pero debe
  ser una decisión, no inercia. Mínimo: el hook a `settings.local.json`.
- **Idioma de la interfaz de `tk-play`.** Toda en español y sin i18n,
  incluido el backend (`session.rs` genera etiquetas y un informe Markdown
  en español). Si `tk-play` se publica como herramienta para otros, hace
  falta inglés; si es la herramienta personal de Gonza, no.
- **Nombres de fichero en dos idiomas.** `docs/aperturas-fuentes.md`,
  `docs/contendientes-externos.md`, `docs/hoja-de-ruta.md`, `docs/plans/fase-N.md`
  junto a `architecture.md`, `cli.md`, `notation.md`. Fijar un criterio en
  `CLAUDE.md` §Reglas de trabajo (sugerido: nombres en inglés, contenido en
  español) y renombrar una vez, o declarar lo contrario.
- **ADR 0014 (585 líneas, ocho addenda, tres valores de `MAX_K` en el texto).**
  La norma "no reescribir, solo addenda" está llevada al límite. Opción:
  una sección "Estado vigente" al principio de cada ADR largo que se
  reescriba en cada addendum (ya se hizo así en la ronda de publicación
  para el 0014); o permitir una reescritura consolidada con el historial
  intacto en git.

---

## 5. Reglas: qué hacer mientras las federaciones no contestan

Ocho de nueve dudas de `docs/rules-open-questions.md` siguen abiertas. Dos
(Q1, tuzdik obligatorio u opcional; Q6, regla kirguisa de captura) obligarían
a rehacer perft, tablas, libro y red. Sin respuesta oficial se puede hacer
esto:

1. **Contacto documentado (S, manual).** Un correo a la Federación de
   Togyzkumalak de Kazajistán y a la de Toguz Korgool de Kirguistán con las
   nueve preguntas tal como están redactadas, y la fecha de envío anotada en
   `rules-open-questions.md`. Hoy no hay constancia de ningún contacto en
   siete fases.
2. **Reglamentos escritos (S, `rules-researcher`).** Buscar el reglamento
   oficial publicado de cada federación y de los Juegos Mundiales Nómadas
   (edición 2024 y 2026) y contrastar Q1, Q2, Q4, Q5, Q6 y Q9 contra el
   texto, antes de preguntar. Puede cerrar varias sin correo.
3. **Análisis de sensibilidad (M, automatizable).** Para Q1 y Q6, generar
   las variantes (`tuzdik_mandatory = false`, `capture_leaves_one = true`),
   pasar perft 1-8 en cada una y anotar cuánto cambian los recuentos y los
   histogramas del brief; jugar 200 pares de `az` (entrenada en `kazakh`)
   contra sí misma bajo cada variante para medir cuánto pierde una red
   entrenada con las reglas equivocadas. Con eso se sabe el coste real de
   equivocarse antes de que llegue la respuesta.
4. **Q5 en la sonda de tablas (S).** Documentar en `docs/tablebase-format.md`
   y en la salida de `tk-tools tablebase-stats` qué fracción de los valores
   de cada capa proviene de la convención "ciclo = 0", para saber cuánto
   de la tabla depende de una regla que el juego jugado no tiene.
5. **`Ruleset::kyrgyz()` de verdad (S tras la respuesta).** Hoy es idéntico
   a `kazakh()`. Cuando Q6 se cierre, si difiere, la campaña de autojuego
   se repite con `--ruleset kyrgyz` con el mismo `az-campaign.sh`; si no
   difiere, se documenta en `docs/rules-kyrgyz.md` que son el mismo juego y
   se cierra la duda.

---

## 6. Orden sugerido

1. 2.2 (anomalía del +62) y 5.2 (reglamentos escritos): baratos y condicionan
   todo lo demás.
2. 1.1 (hilos) → 1.3 (pondering) → 2.1 (controles largos): la fuerza real
   bajo reloj de competición.
3. 1.2 (lotes) → 1.4 (red mayor, `root_value`, ventana desde disco): la
   siguiente campaña.
4. 1.5, 1.6, 2.5 y la tabla de §3 según presupuesto.
5. 2.3 y 2.4 en paralelo, manuales, cuando haya rival y tiempo.

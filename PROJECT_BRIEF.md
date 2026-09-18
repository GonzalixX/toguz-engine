# PROJECT BRIEF — Motor y laboratorio de IA para Toguz Korgool / Togyzkumalak

> Después, en cada sesión nueva basta con: _"Continúa con la Fase N de `PROJECT_BRIEF.md`. Revisa primero `docs/adr/` y `experiments/ELO.md` para saber dónde estamos."_

---

## 0. Contexto y objetivo

Estamos construyendo **el motor de juego más fuerte del mundo para Toguz Korgool** (kirguís) / **Togyzkumalak** (kazajo), un juego de la familia mancala. No es un juguete: es un proyecto de investigación aplicada con un objetivo deportivo concreto (los Juegos Mundiales Nómadas de Kazán, 2028) y potencial de publicación académica.

**El hueco que estamos atacando.** El estado del arte público es sorprendentemente flojo:

- El motor de referencia de facto es el programa privativo de **Yernar Shambayev** (Pavlodar, Kazajistán), campeón del Campeonato Mundial de Programas Informáticos de togyzkumalak (Pardubice, 2015 y 2019). Es un minimax clásico con poda alfa-beta, libro de aperturas y base de partidas de maestros. No hay código, ni artículo, ni evaluación de fuerza reproducible. Solo un binario de Android.
- Las novedades de 2026 (una app de Almaty con red neuronal y la plataforma _Toguz Arena_) son redes estilo AlphaZero entrenadas con pocos datos (de ~10.000 partidas a 18,4 millones de posiciones), sin código abierto ni medición de fuerza independiente.
- **Nadie ha publicado tablas de finales (endgame tablebases) para este juego.** Es el hueco técnico más explotable: los mancala emparentados sí se han resuelto así (Awari/Oware, resuelto por Romein y Bal en 2003 mediante análisis retrógrado sobre 889.063.398.406 posiciones; Kalah, resuelto por Irving, Donkers y Uiterwijk con MTD(f) más bases de finales).
- El juego completo **no** es resoluble: se estiman ~10³⁷ posiciones y ~10⁸³ partidas. Pero el factor de ramificación es ≤9, lo que hace la búsqueda profunda muy barata y las tablas de finales muy atractivas.

**Qué construimos, en una frase:** un núcleo de reglas rápido y verificado, un motor de búsqueda clásico fuerte, tablas de finales por análisis retrógrado, agentes neuronales entrenados por autojuego, y un **laboratorio experimental (arena)** que permita enfrentar cualquier agente contra cualquier otro y decidir con rigor estadístico cuál es más fuerte.

---

## 1. Decisiones técnicas ya tomadas (no las reabras sin discutirlo)

### 1.1 Lenguajes

- **Núcleo, búsqueda, tablas de finales, autojuego y arena: Rust (edición 2021, workspace de Cargo).**
  Razones: rendimiento equivalente a C/C++ (crítico: la generación de autojuego y el análisis retrógrado son problemas de miles de millones de operaciones), seguridad de memoria sin recolector de basura, paralelismo cómodo y seguro (`rayon`), gestión de dependencias sana (`cargo`), y enlace directo con Python vía `PyO3`. Frente a C++, el compilador nos hace de red de seguridad y el proyecto se mantiene mejor a largo plazo.
- **Entrenamiento de redes neuronales: Python 3.11+ con PyTorch** (es donde está el ecosistema de GPU y donde el autor del proyecto es más productivo).
- **Frontera entre ambos:** el núcleo Rust se expone a Python mediante `PyO3` + `maturin` como paquete `toguz`. Las redes se entrenan en PyTorch, se exportan a **`safetensors`** (para la red NNUE, cuya inferencia implementamos a mano en Rust) y a **ONNX** (para las redes de política/valor, inferidas en Rust con `ort`, las ligaduras de ONNX Runtime).

> **Nota:** no es necesario que el núcleo y el entrenamiento compartan lenguaje con los motores rivales: un motor externo puede usarse como sparring lanzándolo como proceso que habla un protocolo de texto, sin acoplamiento. (Fairy-Stockfish, el candidato original, se descartó tras investigarlo a fondo: no implementa `togyzkumalak` — ADR 0013 y su addendum. El ancla externa real es el motor AlphaZero de terceros, vía el puente TKP `python/alphazero-bridge/`.)

### 1.2 Principios de arquitectura

1. **El núcleo de reglas no sabe nada de inteligencia artificial.** `tk-core` solo conoce tablero, movimientos, reglas y notación. Cero dependencias pesadas.
2. **Las reglas son un parámetro, no una constante.** Existen al menos dos reglamentos oficiales distintos (kazajo y kirguís) y varias variantes reducidas. Todo el código trabaja contra una abstracción de reglamento.
3. **Todo agente es intercambiable.** Un agente es cualquier cosa que, dada una posición y un presupuesto (tiempo o nodos), devuelve una jugada. Búsqueda clásica, red neuronal, jugador aleatorio o proceso externo: la arena no distingue.
4. **Nada se da por bueno sin medirlo.** Ninguna mejora entra en la rama principal sin pasar un test estadístico contra la versión anterior (ver §7).
5. **Reproducibilidad.** Semillas fijas, configuraciones versionadas en `experiments/`, y cada partida de la arena guardada con su metadato completo.

---

## 2. El juego: especificación de reglas

⚠️ **Aviso importante para Claude Code:** lo que sigue es mi mejor reconstrucción a partir de fuentes secundarias. **Hay puntos genuinamente ambiguos, marcados con `[VERIFICAR]`.** No inventes una resolución: implementa lo que esté claro, deja los puntos ambiguos detrás de una opción de configuración con un valor por defecto documentado, y **anótalos todos en `docs/rules-open-questions.md`** para que yo los resuelva con las federaciones.

### 2.1 Reglas comunes (base kazaja, _togyzqumalaq_)

- Tablero: **dos filas de 9 hoyos** (kaz. _otau_, "yurta"). Cada jugador posee su fila.
- Dos depósitos centrales (**kazan**, "caldera"), uno por jugador. El kazan de un jugador está físicamente junto a la fila del rival.
- Inicio: **9 piedras (_kumalak_) en cada hoyo**, 162 en total. Los kazanes vacíos.
- Movimiento: el jugador vacía uno de sus hoyos (que no sea un _tuzdik_) y **siembra las piedras una a una en sentido antihorario**, dejando **la primera piedra en el hoyo que acaba de vaciar**. Excepción: si el hoyo contenía **una sola** piedra, esa piedra va al **hoyo siguiente** (el hoyo de origen queda vacío).
- **Captura:** si la última piedra sembrada cae en un hoyo **del rival** y ese hoyo queda con un **número par** de piedras, esas piedras pasan al kazan del jugador.
- **Creación de tuzdik:** si la última piedra cae en un hoyo del rival que queda con **exactamente 3** piedras, ese hoyo puede convertirse en _tuzdik_ (kaz. "lugar sagrado"; kirg. _tuz_, "sal") del jugador que sembró. Restricciones:
  - cada jugador puede crear **como máximo un tuzdik en toda la partida**;
  - **el noveno hoyo del rival nunca** puede ser tuzdik;
  - **no puede ser simétrico** al tuzdik del rival (si el rival tiene tuzdik en su hoyo _k_, tú no puedes crear el tuyo en el hoyo _k_).
  - `[VERIFICAR]` ¿La conversión es **obligatoria** o **opcional** cuando se cumplen las condiciones? Las fuentes no lo dicen con claridad. Implementar como opción `tuzdik_mandatory: bool`, por defecto `true`, y generar ambas jugadas si se pone en `false` (esto duplicaría el factor de ramificación en esas posiciones).
- **Efecto del tuzdik:** todas las piedras que caigan en un tuzdik pasan al kazan de su propietario. **Un tuzdik nunca se salta** durante la siembra. Un tuzdik no puede usarse como hoyo de origen.
- **Fin por atsyrau:** si un jugador no tiene piedras en ninguno de sus hoyos y por tanto no puede mover, el rival se lleva a su kazan todas las piedras que queden en el tablero y la partida acaba.
- **Resultado:** gana quien acumule **≥82 de las 162** piedras. **81–81 es tablas.**
- **Tiempo:** en campeonatos, hasta 3 horas por jugador; en blitz, tan poco como 7 minutos. Si a un jugador se le agota el tiempo, **las piedras aún no capturadas se adjudican al rival**.
- `[VERIFICAR]` Repeticiones y ciclos: ¿existe regla de tablas por repetición o límite de jugadas? El juego admite bucles teóricos. Implementar detección de repetición por clave Zobrist y una regla configurable `max_plies` (por defecto 500) que fuerce el final adjudicando las piedras del tablero a su dueño.

### 2.2 Reglas kirguisas (_toguz korgool_) — las de los Juegos Mundiales Nómadas

La Wikipedia inglesa afirma que la diferencia principal es: _"al capturar piedras de un hoyo, una piedra permanece"_.

`[VERIFICAR]` **Sospecho que esta frase está mal traducida o mal interpretada**, y que en realidad describe la regla de siembra (la primera piedra vuelve al hoyo vaciado), que es común a ambos reglamentos. **No implementes esto como regla de captura sin confirmación documental.**

Acción concreta: crea `Ruleset::Kyrgyz` como una copia de `Ruleset::Kazakh` con un campo `capture_leaves_one: bool` (por defecto `false`, es decir, idéntico al kazajo) y documenta la duda. Cuando yo consiga el reglamento oficial de la Federación de Toguz Korgool de Kirguistán, cambiaremos la configuración, no el código.

Los Juegos Mundiales Nómadas usan el reglamento kirguís y la competición se disputa por sistema suizo, con equipos de 5 personas (2 hombres, 2 mujeres, 1 entrenador) y 7 rondas.

### 2.3 Variantes reducidas (imprescindibles, no opcionales)

Implementa desde el principio, con el mismo código parametrizado:

| Variante          | Hoyos por fila | Piedras por hoyo | Tuzdik | Para qué la queremos                                                                                     |
| ----------------- | -------------- | ---------------- | ------ | -------------------------------------------------------------------------------------------------------- |
| **Togyzqumalaq**  | 9              | 9                | sí     | el juego real                                                                                            |
| **Toguz korgool** | 9              | 9                | sí     | el juego real (Kazán 2028)                                                                               |
| **Kozdatu**       | 7              | 7                | sí     | pruebas rápidas, tablas de finales grandes                                                               |
| **Bestemshi**     | 5              | 5                | **no** | _resoluble por completo_: sirve de verdad fundamental para validar búsqueda, tablas y agentes neuronales |

**Bestemshi es nuestro banco de pruebas de oro.** Con 5 hoyos y 5 piedras debería ser resoluble por análisis retrógrado completo. Cualquier agente que juegue mal ahí, donde conocemos la verdad absoluta, tiene un fallo. Úsalo para depurar antes de gastar GPU en el juego completo.

### 2.4 Notación

Notación estándar del juego, tipo ajedrez: **un par de dígitos = hoyo de origen + hoyo donde cae la última piedra**, cada uno numerado 1–9 **dentro de su propia fila**.

- `1. 76` = jugada 1, se vacía el hoyo 7 propio y la última piedra cae en el hoyo 6 del rival.
- Sufijo `x` = se creó tuzdik. Ej.: `36x`.
- Cifras entre paréntesis = piedras acumuladas en el kazan tras la jugada. Ej.: `65 (10)`.

**Verificación aritmética que confirma esta interpretación** (úsala como test): desde la posición inicial, mover el hoyo _i_ con 9 piedras deja la primera en _i_ y las 8 restantes en _i+1 … i+8_, de modo que la última cae en _i+8_. Para _i = 2…9_ eso es un hoyo del rival que pasa de 9 a 10 piedras (par) → **captura de 10**. Para _i = 1_ la última cae en el propio hoyo 9 → **no captura**. Por eso la jugada `19` es mala y las otras ocho capturan exactamente 10.

Define además:

- **TKN (Toguz Kumalak Notation):** formato tipo PGN para partidas completas, con cabeceras (`[Event]`, `[White]`, `[Black]`, `[Ruleset]`, `[TimeControl]`, `[Result]`) y el movimiento en la notación anterior. Necesitamos importar y exportar.
- **TK-FEN:** cadena compacta de posición, por ejemplo
  `9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1`
  = hoyos del blanco / hoyos del negro, kazan del blanco, kazan del negro, índice del tuzdik del blanco (o `-`), índice del tuzdik del negro, turno, número de jugada. Documenta el formato en `docs/notation.md`.

---

## 3. Estructura del repositorio

> **Nota de desviación (2026-09-18):** el árbol de abajo es el documento de
> visión original y no se reescribe como si siempre hubiera dicho otra cosa,
> pero ya no describe el repositorio construido. La estructura viva está en
> `docs/architecture.md`. Lo que cambió: `tk-tb/` se llamó finalmente
> `tk-tablebase`; `tk-py` (ligaduras PyO3) **nunca se creó** — no hay
> dependencia PyO3 en el workspace; `python/toguz_train/` se convirtió en
> cuatro proyectos `uv` independientes sin paquete común
> (`python/az`, `python/nnue`, `python/tuning`, `python/alphazero-bridge`);
> la NNUE no vive dentro de `tk-eval` sino en el crate aparte `tk-nnue`
> (Fase 4, ADR 0015), que este árbol no menciona; y `tk-net` no carga
> `safetensors` — es inferencia ONNX únicamente (Fase 5, ADR 0016), los
> pesos `safetensors` de NNUE los carga `tk_nnue::quant`.

```
toguz/
├── Cargo.toml                    # workspace de Cargo
├── PROJECT_BRIEF.md              # este documento
├── README.md
├── rust-toolchain.toml
├── .github/workflows/ci.yml
│
├── crates/
│   ├── tk-core/                  # reglas, tablero, generación de movimientos,
│   │                             # Zobrist, notación TKN/TK-FEN, perft
│   ├── tk-eval/                  # evaluación estática: rasgos manuales + inferencia NNUE
│   ├── tk-search/               # alfa-beta (PVS), tabla de transposición, MCTS/PUCT
│   ├── tk-tb/                    # tablas de finales: generador y sonda
│   ├── tk-book/                  # libro de aperturas
│   ├── tk-net/                   # inferencia de redes (safetensors para NNUE, ONNX para política/valor)
│   ├── tk-protocol/              # protocolo TKP: servidor (motor) y cliente (arena)
│   ├── tk-agents/                # registro de agentes y fábrica por nombre
│   ├── tk-arena/                 # árbitro, torneos, SPRT, Elo, estadística pentanomial
│   └── tk-py/                    # ligaduras PyO3 → paquete Python `toguz`
│
├── bins/
│   ├── tk-engine/                # binario del motor (habla TKP por entrada/salida estándar)
│   ├── tk-arena-cli/             # lanzador de torneos
│   ├── tk-selfplay/              # generación masiva de partidas de autojuego
│   ├── tk-tbgen/                 # construcción de tablas de finales
│   └── tk-tools/                 # utilidades: perft, conversión de formatos, análisis
│
├── python/
│   ├── pyproject.toml            # maturin
│   └── toguz_train/
│       ├── data.py               # carga de partidas de autojuego / supervisadas
│       ├── models/
│       │   ├── nnue.py
│       │   └── policy_value.py
│       ├── train_nnue.py
│       ├── train_az.py
│       ├── export.py             # → safetensors / ONNX
│       └── analysis/             # notebooks y gráficas de curvas de aprendizaje
│
├── data/                         # (en .gitignore, salvo los ficheros pequeños)
│   ├── books/ nets/ tablebases/ selfplay/ games/
│
├── experiments/
│   ├── ELO.md                    # escalera de fuerza, actualizada a mano tras cada test
│   ├── configs/*.yaml            # una configuración por experimento, versionada
│   └── results/                  # salidas de la arena, en JSON
│
├── tests/                        # tests de integración (perft, invariantes, partidas completas)
├── benches/                      # criterion: nodos por segundo, velocidad de movegen
└── docs/
    ├── rules-kazakh.md
    ├── rules-kyrgyz.md
    ├── rules-open-questions.md   # los [VERIFICAR] pendientes
    ├── notation.md
    ├── tkp-protocol.md
    ├── evaluation-features.md
    └── adr/                      # Architecture Decision Records (una decisión por fichero)
```

---

## 4. Contratos clave (defínelos pronto, cámbialos poco)

### 4.1 Núcleo (`tk-core`)

```rust
/// Configuración de reglamento. Todo el motor es genérico sobre esto.
pub struct Ruleset {
    pub pits_per_side: u8,          // 9, 7, 5
    pub initial_stones: u8,         // 9, 7, 5
    pub tuzdik_enabled: bool,
    pub tuzdik_mandatory: bool,     // [VERIFICAR]
    pub tuzdik_target_count: u8,    // 3
    pub forbid_last_pit_tuzdik: bool,
    pub forbid_symmetric_tuzdik: bool,
    pub capture_leaves_one: bool,   // [VERIFICAR] diferencia kirguisa
    pub max_plies: u16,
}

pub struct Position { /* hoyos, kazanes, tuzdiks, turno, clave Zobrist, contador de jugadas */ }

pub struct Move(u8);   // índice del hoyo de origen, compacto

pub trait PositionOps {
    fn legal_moves(&self, rs: &Ruleset, out: &mut MoveList);
    fn make_move(&mut self, rs: &Ruleset, m: Move) -> Undo;
    fn unmake_move(&mut self, u: Undo);
    fn is_terminal(&self, rs: &Ruleset) -> Option<Outcome>;
    fn zobrist(&self) -> u64;
}
```

Requisitos no negociables del núcleo:

- **`make_move` / `unmake_move` sin asignación de memoria** en el camino caliente. La búsqueda hará cientos de millones de llamadas.
- **Invariante comprobado en modo depuración tras cada jugada:** la suma de piedras en hoyos + kazanes = `initial_stones * 2 * pits_per_side` (162 en el juego completo). Cualquier violación es un error fatal.
- Representación compacta (idealmente `Position` ≤ 48 bytes) para que quepa bien en caché.
- Hash de Zobrist correctamente actualizado de forma incremental, con test que compare contra el recálculo completo.

### 4.2 Agente

```rust
pub struct Budget { pub time: Option<Duration>, pub nodes: Option<u64>, pub depth: Option<u8> }

pub struct AgentReport {
    pub best_move: Move,
    pub score: Score,          // margen esperado de piedras, no "centipeones"
    pub pv: Vec<Move>,
    pub nodes: u64,
    pub depth: u8,
}

pub trait Agent: Send {
    fn name(&self) -> &str;
    fn new_game(&mut self, rs: &Ruleset);
    fn choose(&mut self, pos: &Position, budget: Budget) -> AgentReport;
}
```

**Sobre la puntuación:** en este juego el objetivo es un **margen de piedras**, no una ventaja abstracta. Usa como unidad natural el **margen esperado de piedras al final** (rango útil: −162 a +162). Es interpretable, se conecta directamente con las tablas de finales y da un objetivo de regresión limpio a las redes neuronales.

### 4.3 Protocolo TKP (Toguz Korgool Protocol)

Inspirado en UCI (_Universal Chess Interface_, el protocolo de texto estándar de los motores de ajedrez), pero adaptado. Documéntalo en `docs/tkp-protocol.md`.

```
→ tkp
← id name tk-engine 0.3.0-abnnue
← id author <...>
← option name Ruleset type combo default kazakh var kazakh var kyrgyz var kozdatu var bestemshi
← option name Hash type spin default 256 min 1 max 65536
← option name TablebasePath type string default
← tkpok
→ newgame
→ position startpos moves 76 43 ...
→ position tkfen <TK-FEN> moves ...
→ go movetime 1000            (o: go nodes 100000 / go depth 20 / go wtime .. btime ..)
← info depth 18 nodes 4210332 score 14 pv 76 43 21
← bestmove 76
→ quit
```

Ventaja de tener protocolo: la arena puede enfrentar **cualquier binario**, incluidos motores externos. Se investigó un adaptador para **Fairy-Stockfish** como primer rival externo, pero no implementa `togyzkumalak` (investigado a fondo, ADR 0013 y su addendum); el rival externo real es el motor AlphaZero de terceros, vía el puente TKP `python/alphazero-bridge/`.

---

## 5. Plan por fases con criterios de aceptación

> Regla de oro: **no avances de fase hasta cumplir sus criterios**. Cada fase acaba con tests verdes, un _benchmark_ registrado y una entrada en `docs/adr/`.

### Fase 0 — Andamiaje y reglas (la fase más importante)

Implementa `tk-core` completo: posición, generación de movimientos, siembra, capturas, tuzdik, atsyrau, final de partida, Zobrist, TKN y TK-FEN, y los cuatro reglamentos.

**Criterios de aceptación (todos obligatorios):**

1. **Recuento tipo _perft_** (enumeración exhaustiva del árbol de juego hasta profundidad _n_, medida estándar de corrección de un generador de movimientos). Desde la posición inicial del **togyzqumalaq**, el número de hojas debe ser **exactamente**:

   | Semijugadas |          Hojas |
   | ----------: | -------------: |
   |           1 |              9 |
   |           2 |             73 |
   |           3 |            613 |
   |           4 |          5.199 |
   |           5 |         43.184 |
   |           6 |        360.035 |
   |           7 |      3.003.052 |
   |           8 |     25.166.174 |
   |           9 |    210.521.787 |
   |          10 |  1.766.804.407 |
   |          11 | 14.811.651.049 |

   _(Fuente: Yernar Shambayev. Son cifras de terceros; si no cuadran, el fallo puede estar en nuestro generador **o** en un matiz de reglas distinto al suyo. Investiga antes de "ajustar" el código para que cuadre, y documenta la conclusión.)_
   Los niveles 1–8 deben correr en los tests de la CI; 9–11 en un test marcado `#[ignore]` para ejecución manual.

2. **Partidas cortas:** exactamente **1.391 partidas terminan en 11 semijugadas**, y exactamente **4** de ellas acaban con marcador **88:10**.

3. **Apertura:** desde la posición inicial hay 9 jugadas legales; **ocho capturan exactamente 10 piedras** y la jugada `19` **no captura ninguna**.

4. **Invariante de conservación:** ninguna secuencia aleatoria de 10.000 partidas puede violar la suma total de piedras.

5. **Ida y vuelta:** `make_move` seguido de `unmake_move` restaura la posición bit a bit (incluida la clave Zobrist), comprobado con _fuzzing_ sobre 10⁶ posiciones aleatorias.

6. **Serialización:** TK-FEN y TKN sobreviven a un ciclo escribir→leer→escribir idéntico.

7. **Rendimiento:** `benches/` registra los movimientos por segundo. Objetivo orientativo: **> 20 millones de `make/unmake` por segundo por núcleo**. Si no llegamos, optimiza antes de seguir.

### Fase 1 — Arena y agentes de base

Sin arena no hay experimento. Implementa antes que ningún agente listo.

- Agentes triviales: `random` (con semilla), `greedy-capture` (maximiza captura inmediata), `greedy-eval` (evaluación estática a profundidad 1).
- Árbitro: gestiona reloj, detecta jugadas ilegales y caídas del motor, aplica la regla de pérdida por tiempo, guarda cada partida en TKN.
- Torneos: **round-robin** (todos contra todos) y **gauntlet** (uno contra un panel).
- **Emparejamiento justo:** cada apertura se juega **dos veces, con los colores intercambiados**. El blanco tiene ventaja evidente en este juego (captura 10 en la primera jugada), así que sin esto las mediciones no valen nada.
- **Estadística:** Elo con intervalo de confianza, estadística **pentanomial** (se puntúan los pares de partidas, no las partidas sueltas: reduce mucho la varianza) y **SPRT** (_Sequential Probability Ratio Test_, test secuencial de razón de probabilidad: permite parar un emparejamiento en cuanto hay evidencia suficiente de mejora o de no mejora, en lugar de fijar de antemano un número de partidas). Parámetros por defecto: `elo0 = 0`, `elo1 = 5`, `alpha = beta = 0.05`.
- Concurrencia configurable, semillas deterministas, resultados a `experiments/results/*.json`.

**Criterio de aceptación:** `greedy-capture` gana a `random` con un margen de Elo estadísticamente significativo y el informe lo demuestra con su intervalo de confianza. La arena corre 10.000 partidas rápidas sin fugas de memoria ni bloqueos.

### Fase 2 — Motor clásico de búsqueda

`tk-search` + `tk-eval`. Este es el suelo de fuerza sobre el que construiremos todo.

Componentes:

- Profundización iterativa (_iterative deepening_) con ventanas de aspiración.
- **PVS** (_Principal Variation Search_, variante de alfa-beta que asume que la primera jugada ordenada es la mejor y verifica el resto con ventana nula) y, como alternativa a medir, **MTD(f)** (algoritmo que aplica búsquedas repetidas con ventana cero convergiendo al valor real; fue el usado para resolver Kalah).
- **Tabla de transposición** (caché indexada por clave Zobrist que guarda posiciones ya evaluadas), con reemplazo por profundidad y edad.
- Ordenación de jugadas: jugada de la tabla de transposición, capturas grandes, creación de tuzdik, heurísticas _killer_ e historial.
- Búsqueda de estabilización propia del dominio: no hay "capturas colgantes" como en ajedrez, pero sí **cadenas de capturas y amenazas de tuzdik**. Diseña una extensión específica y mídela.

🔴 **Conocimiento de dominio crítico, viene del autor del motor campeón del mundo:**

- **La heurística de jugada nula (_null move_) NO funciona en este juego.** Consiste en dejar pasar el turno para detectar posiciones ganadas de sobra; aquí **ceder el turno puede ser ventajoso**, sobre todo en el final, así que la poda es incorrecta. No la implementes "porque en ajedrez va bien".
- **El valor del tuzdik es el problema difícil de la evaluación.** No tiene equivalente numérico fijo: su valor "flota" según el hoyo y la fase de la partida. Jerarquía observada por los maestros: **hoyos 5, 6 y 7 son los tuzdik más fuertes; luego 3 y 4; luego 2 y 8; el hoyo 1 es el más débil.** (Ojo: la plataforma Toguz Arena sostiene que el hoyo 3 es el óptimo por "tráfico". Discrepancia real → la resolveremos midiendo, no opinando.)
- **El final es decisivo** y tiene naturaleza de _zugzwang_: quien se queda sin jugadas útiles pierde piedras. El número de jugadas disponibles (tempo) es un rasgo de evaluación de primer orden.
- **Aperturas:** la mejor primera jugada es **`1.76`**; también fuertes `1.43`, `1.87`, `1.21`. **`1.19` pierde casi de inmediato.**

Rasgos iniciales de evaluación (documéntalos en `docs/evaluation-features.md`, con pesos ajustables desde fichero):

diferencia de kazanes; piedras propias en juego; existencia y posición de cada tuzdik; **paridad de cada hoyo rival** (un hoyo rival impar es un objetivo de captura); número de jugadas legales (movilidad/tempo); proximidad al atsyrau del rival; piedras "en tránsito" cerca del final de la fila; hoyos rivales grandes (amenaza de ser vaciados sobre nuestro campo).

**Criterios de aceptación:**

- El motor **resuelve Bestemshi** (variante 5×5) y coincide con el resultado del análisis retrógrado de la Fase 3 cuando esté disponible.
- Supera a `greedy-eval` por > 400 Elo.
- **Escalabilidad de profundidad:** cada profundidad adicional aporta Elo medible (test de profundidad _n_ contra profundidad _n−1_), señal clásica de que la búsqueda es sana.
- > 2 millones de nodos por segundo por núcleo en el juego completo.
- Gana a un ancla externa a igualdad de tiempo (Fairy-Stockfish, el candidato original, no implementa `togyzkumalak` — ADR 0013; el ancla real es el motor AlphaZero de terceros, vía `python/alphazero-bridge/`). _(Si no lo consigue, ese es el trabajo pendiente antes de tocar redes neuronales.)_

### Fase 3 — Tablas de finales por análisis retrógrado

**Nuestra ventaja competitiva. Nadie lo ha hecho públicamente.**

El _análisis retrógrado_ consiste en enumerar todas las posiciones de un final, asignar el resultado a las terminales y propagarlo hacia atrás hasta conocer el valor exacto de cada posición con juego perfecto.

Diseño, siguiendo el patrón de Awari:

- **Indexa las bases por número de piedras en juego.** En este juego las piedras solo salen del tablero (a los kazanes y tuzdiks), nunca vuelven: el número de piedras en juego es **monótonamente decreciente**, lo que descompone el problema en capas independientes que se resuelven de menos a más piedras.
- **Separa marcador de posición.** Lección de Awari: el valor posicional depende de las piedras **restantes**, no de las ya capturadas. El resultado final = piedras capturadas + valor de la posición. Esto reduce muchísimo el espacio.
- Complicaciones propias: el estado del **tuzdik** forma parte del índice (cuáles existen y dónde), y hay que detectar **ciclos** (en Awari fue necesario tratar bucles de 11 y 13 piedras).
- Guarda **valor exacto del margen**, no solo victoria/derrota/tablas: es más útil para guiar la búsqueda y para etiquetar datos de entrenamiento.

Orden de trabajo:

1. **Resuelve Bestemshi entero.** Verdad absoluta, y validación del canal completo.
2. **Kozdatu** con límite de piedras.
3. Juego completo, capa a capa, con el mayor número de piedras que permita el hardware. Antes de programar, **calcula y documenta la estimación de memoria y disco por capa**; si una capa no cabe, párate y repórtalo.

**Criterios de aceptación:** Bestemshi resuelto y contrastado con búsqueda exhaustiva independiente; sonda integrada en la búsqueda con ganancia de Elo demostrada por SPRT; formato de fichero documentado y con suma de verificación.

### Fase 4 — NNUE

_NNUE_ (_Efficiently Updatable Neural Network_, red neuronal eficientemente actualizable) sustituye la evaluación manual por una red pequeña evaluada en CPU dentro de la búsqueda alfa-beta. Es la vía con mejor relación esfuerzo/ganancia.

- **Datos:** posiciones etiquetadas con la evaluación del motor de la Fase 2 a profundidad fija, más el resultado real de la partida, más los valores exactos de las tablas de finales donde existan. Mezcla de los tres objetivos.
- **Entrada:** conteo de piedras por hoyo (codificación mixta: valor normalizado + _one-hot_ por tramos, porque la paridad importa y una red no la aprende bien desde un escalar), máscara de tuzdiks, kazanes, turno y un plano explícito de **paridad** de cada hoyo. La paridad es la esencia del juego: dásela masticada.
- **Arquitectura:** perceptrón multicapa pequeño (orden de 512→32→32→1). El tablero es diminuto comparado con el ajedrez; no hace falta nada grande.
- **Actualización incremental:** en ajedrez NNUE se apoya en que una jugada cambia pocas entradas. Aquí **una siembra modifica hasta 18 hoyos**, así que la actualización incremental aporta poco. `[DECISIÓN A MEDIR]`: compara recálculo completo con SIMD frente a actualización incremental parcial, y quédate con lo que dé más nodos por segundo.
- Entrenamiento en PyTorch con GPU, exportación a `safetensors`, inferencia implementada a mano en Rust con cuantización a enteros.

**Criterio:** `ab-nnue` gana a `ab-classic` por SPRT con `elo1 = 20`.

### Fase 5 — Agentes neuronales por autojuego

- Línea base: **MCTS/UCT puro** (_Monte Carlo Tree Search_ con la fórmula UCT, sin red) para tener referencia.
- Principal: **Gumbel AlphaZero**. AlphaZero combina una red de política y valor con búsqueda en árbol guiada por PUCT; la variante Gumbel está diseñada para funcionar bien con **pocas simulaciones por jugada**, que es exactamente nuestro caso porque el factor de ramificación es ≤9. Con 16–32 simulaciones debería bastar, lo que multiplica el rendimiento del autojuego en un portátil.
- **Red:** entradas como en NNUE (más planos de historia si se mide que ayudan); tres cabezas: **política** (≤9 logits), **valor** (resultado) y **margen** (auxiliar: predice el marcador final; es una señal densa y mucho más informativa que el simple resultado, aprovéchala).
- **Autojuego en Rust** (`tk-selfplay`), paralelo, con inferencia por lotes contra la GPU; los datos salen en un formato columnar compacto que Python consume.

🔴 **Aviso documentado en la literatura:** en Oware, otro mancala, los trabajos de escalado de AlphaZero (Neumann y Gros) encontraron **escalado inverso**: las redes más grandes se **sobreajustan a las posiciones de final**. Mitigaciones: usar los valores exactos de las tablas de finales como etiqueta en el final en lugar del resultado de la partida; vigilar la pérdida separada por fase de partida; no agrandar la red sin comprobar la curva.

**Criterio:** el agente neuronal gana al mejor agente clásico a igualdad de tiempo real (incluido el coste de inferencia), no a igualdad de nodos.

### Fase 6 — Consolidación competitiva

- **Libro de aperturas** construido con el motor más fuerte y contrastado con partidas de maestros.
- Ajuste bajo los controles de tiempo oficiales.
- **Adquisición de datos humanos:** analiza qué permiten los términos de uso de PlayOK, igGameCenter y playstrategy.org. `[PREGÚNTAME antes de escribir ningún scraper.]` Si hay API o exportación legítima, úsala; si no, no lo hacemos.
- Interfaz mínima de usuario para que yo pueda entrenar contra el motor y analizar mis propias partidas.

---

## 6. Entorno de máquina (portátil con GPU)

- El entrenamiento va en GPU (PyTorch, precisión mixta). Las redes son pequeñas; el cuello de botella será **generar autojuego**, no entrenar.
- Por eso el autojuego se hace en Rust con muchos hilos e inferencia por lotes. **Mide el reparto de tiempo entre simulación y inferencia antes de optimizar nada.**
- El análisis retrógrado (Fase 3) es intensivo en memoria y disco, no en GPU. Diseña para salir a disco por capas y documenta los requisitos antes de lanzarlo.
- Toda configuración pesada (tamaño de lote, hilos, memoria de la tabla de transposición) va en ficheros de `experiments/configs/`, nunca cableada en el código.

---

## 7. Metodología experimental (esto es lo que hace que sea un experimento serio)

1. **Ninguna mejora entra sin SPRT** contra la versión actual de referencia. Si no pasa, se revierte, y el resultado negativo se anota igualmente en `experiments/ELO.md`. Los negativos también son información.
2. **Emparejamientos por nodos fijos** para reproducibilidad, **y** por tiempo fijo para comprobar que la mejora sobrevive al coste real.
3. **Aperturas balanceadas y colores intercambiados**, siempre.
4. **Escalera de Elo viva** en `experiments/ELO.md`: cada agente con su etiqueta de versión, su configuración y su Elo relativo con intervalo de confianza.
5. **Anclajes externos de fuerza**, para no medirnos solo contra nosotros mismos:
   - El motor AlphaZero de terceros, vía el puente TKP `python/alphazero-bridge/` (automatizable vía protocolo, es el ancla principal; Fairy-Stockfish, el candidato original, no implementa `togyzkumalak` — ADR 0013).
   - El motor de Shambayev en Android y el de Toguz Arena en web: **solo prueba manual**, no automatizable. Documenta cada sesión en `experiments/results/manual/`.
   - Jugadores humanos en línea, a medio plazo.
6. **Cada experimento es un fichero YAML versionado.** Debe ser posible reproducir cualquier resultado del historial con un solo comando.

---

## 8. Reglas de trabajo para Claude Code

- **Fase por fase.** No empieces la búsqueda antes de que el núcleo pase todos los _perft_. La tentación de saltar a la parte divertida es el modo de fallo número uno de este tipo de proyectos.
- **Tests primero en el núcleo.** Los números de verificación del §5 Fase 0 son la especificación ejecutable.
- **Un ADR por decisión relevante** en `docs/adr/NNNN-titulo.md`: contexto, opciones, decisión, consecuencias. Corto, media página.
- **Benchmarks con `criterion`** en todo camino caliente, y comparación antes/después en cada optimización. **Prohibido optimizar sin medir.**
- **Nada de `unsafe`** salvo en un punto caliente concreto, justificado con un _benchmark_ que demuestre la ganancia y con un comentario explicando la invariante que garantiza su corrección.
- **Integración continua:** `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `pytest`. Los _perft_ hasta profundidad 8 entran en la CI; los profundos van marcados como ignorados.
- **Commits convencionales** (`feat:`, `fix:`, `perf:`, `test:`, `docs:`), uno por unidad lógica de trabajo.
- **Pregunta antes de:** cambiar un contrato público de `tk-core`, añadir una dependencia pesada, escribir cualquier cosa que acceda a servicios de terceros, o "arreglar" un test de reglas que no cuadra.
- **Si una fuente de reglas te parece contradictoria, no la resuelvas tú.** Anótala en `docs/rules-open-questions.md` y sigue con lo que sí está claro.

---

## 9. Referencias que conviene tener a mano

| Tema                                       | Fuente                                                                                                                 |
| ------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------- |
| Reglas y variantes                         | `mancala.fandom.com/wiki/Toguz_Kumalak` · `en.wikipedia.org/wiki/Togyzkumalak` · `en.wikipedia.org/wiki/Toguz_korgool` |
| Reglamento kirguís / Juegos Nómadas        | `worldnomadgames.org` · `toguzkorgool.com`                                                                             |
| Arquitectura del motor campeón             | Artículo de Shambayev en `sports.ru/health/blogs/3229359.html` · `yernarsha.github.io` · `steveking.ru`                |
| Awari resuelto (análisis retrógrado)       | Romein & Bal, _Solving the Game of Awari using Parallel Retrograde Analysis_, IEEE Computer 36(10), 2003               |
| Kalah resuelto (MTD(f) + bases de finales) | Irving, Donkers & Uiterwijk, _Solving Kalah_, ICGA Journal 23(3), 2000                                                 |
| Escalado de AlphaZero en mancala           | Neumann & Gros, arXiv:2210.00849 y arXiv:2412.11979                                                                    |
| Motor de código abierto investigado como referencia (descartado) | `github.com/fairy-stockfish/Fairy-Stockfish` — no implementa `togyzkumalak`, investigado a fondo (ADR 0013 y su addendum) |
| Ancla externa de fuerza (real)             | `third_party/alpha_zero_toguz_Qumalaq` (Eraly-ml, MIT), vía el puente TKP `python/alphazero-bridge/`                   |
| Entorno de aprendizaje por refuerzo previo | `github.com/zhasulan/gym-togyzkumalak`                                                                                 |

---

## 10. Qué es "éxito"

1. **Corto plazo (fases 0–2):** un motor de código abierto que gana a un ancla externa a igualdad de tiempo (el motor AlphaZero de terceros, vía `python/alphazero-bridge/`; Fairy-Stockfish, el candidato original, no implementa `togyzkumalak` — ADR 0013). Con eso ya somos el motor abierto más fuerte que existe para este juego.
2. **Medio plazo (fases 3–5):** tablas de finales publicadas (aportación original, publicable) y un agente neuronal que gana claramente al motor clásico.
3. **Largo plazo (fase 6, hacia 2028):** una herramienta de entrenamiento que me haga a mí un jugador fuerte, y un motor que aguante la comparación con los mejores programas kazajos.

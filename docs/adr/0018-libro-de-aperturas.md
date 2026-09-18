# ADR 0018 — Libro de aperturas

- **Estado:** Aceptado
- **Fecha:** 2026-09-17
- **Fase:** 6

## Contexto

El brief §5 Fase 6 pide un libro de aperturas construido con el motor más
fuerte del proyecto y contrastado con partidas de maestros. No hay ninguna
partida de maestros disponible: `data/games/` está vacío, y
`experiments/corpus/` es corpus autogenerado para el ajuste Texel de
`tk-eval`, no partidas humanas. La adquisición de datos humanos (PlayOK,
igGameCenter, playstrategy.org) está condicionada a una pregunta pendiente a
Gonza sobre términos de uso (`docs/plans/fase-6.md` §Paso 5) — el brief marca
explícitamente que no se accede a esos sitios sin preguntar antes.

El motor más fuerte disponible para construir el libro es `az` con la red
campeona (ADR 0016), apoyado por la sonda de tablas de finales donde llegue
(ADR 0014, incluido el trabajo del Paso 3 de esta misma fase sobre `kazakh`).

El brief §5 Fase 2 ya deja publicado conocimiento de dominio útil como
contraste independiente: la mejor primera jugada es `1.76`; también fuertes
`1.43`, `1.87`, `1.21`; `1.19` pierde casi de inmediato.

## Opciones

- **Formato de fichero.** (a) Estructura genérica (`serde`/JSON/SQLite). (b)
  Fichero binario propio, mismo espíritu que los otros tres formatos que ya
  usan este criterio en el proyecto: tablas de finales (ADR 0014 D5), dataset
  NNUE (ADR 0015 D1) y `.tkds` de autojuego (ADR 0016 D5) — registros de
  tamaño fijo, checksum CRC-32, sin dependencia nueva. Se elige (b) por
  consistencia y porque ya es un patrón probado tres veces en este repositorio.
- **Indexación.** (a) Por FEN/notación textual. (b) Por clave Zobrist
  (`tk-core`, ADR 0004), ya calculada para cada posición y ya usada como clave
  de la tabla de transposición de `tk-search`. Se elige (b): más barata de
  comparar y ordenar, y no exige serializar/parsear texto en la ruta de
  consulta.
- **Construcción.** (a) Solo la línea principal (una jugada por posición). (b)
  Expansión *best-first* con presupuesto fijo por posición, guardando varias
  jugadas candidatas por posición. Se elige (b): una única línea colapsaría el
  libro en una apertura fija y predecible, indefendible en partidas repetidas
  contra el mismo rival.
- **Consulta.** (a) Siempre activa cuando existe el fichero. (b) Opcional y
  explícita por parámetro, igual que `tb=`/`nnue=`/`net=`. Se elige (b): mismo
  criterio de "nada activado por defecto sin medir" que el resto del
  proyecto.
- **Contraste con partidas de maestros.** (a) Bloquear el libro hasta tener
  datos humanos. (b) Construir y medir el libro ya, contrastando solo con el
  conocimiento de dominio publicado, y dejar el contraste humano como
  limitación explícita, condicionado al Paso 5. Se elige (b): el Paso 4 no
  depende de una respuesta que puede no llegar o ser negativa, y el brief no
  bloquea el resto de la fase por esto.

## Decisión

- **D1 — Formato.** Fichero binario propio, indexado por clave Zobrist,
  entradas de tamaño fijo ordenadas por clave con búsqueda binaria, cabecera
  con versión de formato y reglamento, y checksum CRC-32 del cuerpo. Sin
  `serde`, sin dependencia nueva — mismo criterio que ADR 0014 D5, ADR 0015
  D1 y ADR 0016 D5. Cada entrada guarda al menos: clave Zobrist, jugada
  (`tk_core::Move`), y un peso o puntuación con el que elegir entre varias
  jugadas de la misma posición. Ruta prevista: `experiments/books/<ruleset>/*.tkbk`
  (gitignored, mismo criterio que tablas de finales y datasets — se
  regenera con la herramienta de construcción, no se commitea).
- **D2 — Construcción.** Expansión *best-first* desde la posición inicial con
  el motor más fuerte disponible (agente `az` con la red campeona, más la
  sonda de tablas de finales donde ya llegue el Paso 3 de esta fase), con
  presupuesto fijo por posición y una profundidad de libro acotada. Se
  guardan varias jugadas por posición, no solo la mejor, para que el libro no
  colapse en una única línea repetible.
- **D3 — Consulta.** El libro se mira antes de buscar. Es opcional y
  explícito, igual que `tb=`/`nnue=`/`net=`: ningún binario lo usa por
  defecto. En la arena, la elección entre varias jugadas del libro puede
  ponderarse al azar con la semilla del partido, para que un emparejamiento no
  repita siempre la misma apertura.
- **D4 — Medición.** El motor con libro tiene que ganar al motor sin libro
  por SPRT a control de reloj oficial (brief §7.1). La medición se hace desde
  la posición inicial real, no sobre aperturas impuestas por la arena: la
  arena ya reparte aperturas balanceadas entre los dos colores de un mismo
  par (ADR 0010), y medir el libro sobre esas aperturas impuestas anularía
  precisamente el mecanismo que se quiere medir — el libro no se ejerce si la
  posición de salida ya viene fijada desde fuera.
- **D5 — Contraste de cordura.** Se compara el libro construido contra el
  conocimiento de dominio ya publicado por el brief §5 Fase 2 (`1.76` mejor
  primera jugada; `1.43`, `1.87`, `1.21` también fuertes; `1.19` pierde casi
  de inmediato). Si el libro discrepa de esto, la discrepancia se documenta y
  se investiga — no se "corrige" el libro a mano para que encaje.
- **D6 — Limitación explícita sobre partidas de maestros.** Sin datos de
  partidas humanas, el contraste del brief se hace solo contra el
  conocimiento publicado (D5) y contra el propio análisis del motor. Esto
  queda anotado como limitación explícita del cierre de este paso, no como
  criterio del brief cumplido en su totalidad — condicionado a la respuesta
  de Gonza en el Paso 5 (`docs/plans/fase-6.md`).

## Consecuencias

- El libro es una mejora de fuerza medible y opcional más en la misma familia
  que `tb=`/`nnue=`/`net=`: no cambia el comportamiento por defecto de ningún
  binario y se activa explícitamente.
- Si el Paso 5 (datos humanos) resulta bloqueado por términos de uso, el
  cierre del libro se documenta con esa limitación explícita en vez de
  presentarse como un criterio del brief cumplido sin matices — decisión ya
  anticipada en `docs/plans/fase-6.md` §Riesgos.
- El formato binario propio evita una cuarta implementación de "índice +
  registros de tamaño fijo + CRC-32" que hiciera algo distinto de las tres
  que ya existen en el proyecto; quien mantenga esto después solo necesita
  aprender un patrón, no cuatro.

## Addendum (2026-09-18) — la probabilidad baja a `tk-book`, y el libro guarda más de lo que expande

Tres correcciones que salen de una pregunta de Gonza —"¿qué es el libro y cómo
se elige la jugada?"— y de intentar contestarla con una pantalla.

**1. La fórmula de probabilidad pasa de `tk-agents` a `tk-book`.** D3 dice que
convertir los pesos en una elección aleatoria es cosa del agente, y eso sigue
siendo cierto para la parte que necesita azar. Pero la aritmética que va de
pesos a probabilidades es otra cosa, y tenía que estar en dos sitios: el
explorador de libro vive en `bins/tk-play`, que **no puede depender de
`tk-agents`** sin arrastrar `tk-search` y `tk-net`. Duplicar la fórmula habría
significado que la pantalla que explica al motor calcula sus propios números, y
un explicador que puede desmentir a lo que explica no sirve de nada. Ahora el
motor que juega la jugada y la pantalla que dice cuán probable era leen la misma
función, en el crate que define la unidad de los pesos.

**2. Cuántas jugadas se guardan deja de ser lo mismo que cuántas se expanden.**
El constructor siempre evaluó las nueve jugadas legales de cada posición y luego
se quedaba con las primeras, así que **los pesos de las seis descartadas se
calculaban y se tiraban**. Eso tenía un coste que no se veía: cuando surgió la
discrepancia con la literatura sobre `1.76` (`docs/aperturas-fuentes.md`),
resultó que **la jugada que las fuentes dan por mejor ni siquiera estaba en el
fichero**, y el número más relevante de toda la discusión —cuánto vale `76`
según nuestra propia búsqueda— se había descartado en su día. Guardar las nueve
sale prácticamente gratis, porque ya están buscadas; expandirlas sí costaría, y
por eso son dos parámetros y no uno.

Consecuencia que hay que respetar: un libro que guarda nueve reparte la
probabilidad sobre un conjunto distinto que uno que guarda tres, así que **es un
libro distinto del que pasó el SPRT** aunque en la práctica la temperatura por
defecto concentre el 99,999 % en la mejor. Se construye aparte y no sustituye al
medido hasta que haya medición propia.

**3. Dos opciones nuevas del motor, las dos con el valor medido por defecto.**
`BookSeed`, porque la semilla era una constante y la misma configuración jugaba
siempre la misma apertura; y `BookTemperature`, para poder ensanchar la elección
de forma explícita. Las dos por defecto en lo que se midió, de modo que todo
experimento registrado reproduce byte a byte, y la de temperatura detrás de una
casilla que dice en su propia etiqueta lo que hace: reparte entre jugadas que el
motor considera peores. **El defecto no cambia sin medición**, que es la regla
del brief §7.1 y el motivo de que esto sea opt-in y no un ajuste "mejorado".

Nota de presentación, que parece menor y no lo es: las probabilidades se
escriben con los decimales que hagan falta. Redondear `99,9995 %` a `100 %`
convierte "astronómicamente improbable" en "imposible", y la diferencia entre
esas dos cosas era exactamente lo que la pregunta original quería saber.

## Addendum (2026-09-18) — la ruta y extensión efectivas no son las de D1

D1 fijaba `experiments/books/<ruleset>/*.tkbk` como ruta prevista. El código
construido no la sigue: `bins/tk-play/src/discovery.rs` solo reconoce la
extensión `tkb` (no `tkbk`) y la ruta `data/books/<stem>.tkb`, y todos los
comandos reales (`tk-tools book build`, `tk-play play`/`serve`) usan
`data/books/…tkb`. `experiments/books/` no llegó a existir. El código manda:
la ruta y extensión efectivas del libro de aperturas son `data/books/*.tkb`,
no las de D1. La decisión de fondo de D1 — fichero binario propio, sin
`serde`, gitignored, regenerado por herramienta — no cambia.

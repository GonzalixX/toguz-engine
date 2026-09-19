# ADR 0019 — Protocolo de medición y selección de modelo

- **Estado:** Aceptado
- **Fecha:** 2026-09-18
- **Fase:** 7

## Contexto

`docs/plans/fase-7.md` diagnostica que toda decisión de fuerza tomada por la
campaña de autojuego de la Fase 5 (`experiments/az-training.md`) se apoyó en
partidos de 24-60 pares, cuyo propio control nulo (Fase 5, ronda 8, dos redes
byte a byte idénticas) midió un suelo de ruido de **~±91 Elo**. Con ese suelo,
ninguna diferencia inferior a esa magnitud es distinguible de ruido, y la
propia campaña ya documentó el síntoma: `az-gen13` marcó +190,8 Elo con 32
pares y se desinfló a +46,6 al repetir la medición con 60 pares nuevos
(`experiments/az-training.md` Ronda 12).

Antes de gastar presupuesto de máquina en mejorar la red (Bloques B-E de
`docs/plans/fase-7.md`), hace falta un protocolo de medición que resuelva un
umbral razonable — el brief y el resto del proyecto ya usan `elo1 = 20` como
referencia de "mejora que importa" (ADR 0010, gauntlets de las Fases 4-6) —
con una muestra que quepa en el presupuesto de la fase (6-8 h de máquina).

## Opciones

- **Una sola etapa de medición, a `movetime=` directamente.** Es lo que ha
  hecho el proyecto hasta ahora. Descartada: a `movetime=100` el suelo de
  ruido medido (`experiments/ELO.md` §"Fase 7 — Bloque A", A4) es de
  ±15,45 Elo con 400 pares y ±12,61 con 600 — usable para decidir, pero cada
  corrida cuesta ~25 min a 400 pares, y cribar candidatas malas a ese coste
  agotaría el presupuesto de la fase antes de llegar a medir nada que
  importe.
- **Dos etapas, cribado barato + decisión cara**, al estilo del
  procedimiento obligatorio STC→LTC de Fishtest (motor de pruebas de
  Stockfish). Elegida: la etapa de cribado usa un control mucho más barato
  (`nodes=1000` mide a 66,8 pares/min frente a los 24,9 de
  `movetime=100`, `experiments/ELO.md` A0/A4) para descartar candidatas sin
  efecto antes de gastar el control caro en ellas.
- **Control de cribado por tiempo (`movetime=` corto) o por nodos
  (`nodes=`).** Se elige `nodes=` para la etapa de cribado: es determinista
  (mismo número de nodos en cualquier máquina, cualquier carga) e inmune a
  contención — justo el tipo de variable de confusión que ya produjo la
  anomalía de +62,0 Elo del motor TKP en la Fase 6
  (`docs/plans/fase-6.md` §Cierre, hallazgo 3), donde el reparto de CPU
  entre procesos nunca se llegó a instrumentar. Un control de tiempo para el
  cribado heredaría el mismo riesgo sin necesidad.
- **Qué hace cada etapa: SPRT en las dos, N fijo en las dos, o una de cada.**
  Elegida: SPRT en el cribado (parar en cuanto haya evidencia suficiente,
  optimizando el uso del presupuesto barato), **N fijo en la decisión**
  (para que el Elo que se publica en `experiments/ELO.md` tenga la cobertura
  de un intervalo de confianza real, ver D3).

## Decisión

- **D1 — Dos etapas: cribado por nodos, decisión por tiempo real.** Etapa 1,
  `--tc nodes=1000`, SPRT `--elo0 0 --elo1 20 --alpha 0.05 --beta 0.05
  --sprt-min-pairs 100`, tope 600 pares. Etapa 2, `--tc movetime=100`, **N
  fijo, sin `--sprt`**, 600 pares. Solo las candidatas que pasan la etapa 1
  llegan a gastar tiempo de la etapa 2. Detalle completo, con los comandos
  de reproducción, en `docs/plans/fase-7.md` §"El protocolo P7-SPRT".

- **D2 — `elo0 = 0`, `elo1 = 20` en la etapa de cribado.** Justificado con la
  varianza medida en el Bloque A de la Fase 7
  (`experiments/ELO.md` §"Fase 7 — Bloque A", var/par ≈ 0,056-0,064 a
  `nodes=1000`): el defecto habitual del proyecto para SPRT (`elo1 = 5`,
  usado en la mayoría de mediciones previas del repositorio) necesitaría
  **~7.280 pares solo para aceptar el nulo con esa varianza** — más de 4 h a
  los ~67 pares/min medidos, incompatible con el presupuesto de la fase.
  `[0, 20]` decide en 66-456 pares en todo el rango de interés medido (A2:
  330 pares para `H0`; A3: 223 pares para `H1` con un efecto de +37,5 Elo) y
  coincide con lo que OpenBench recomienda para motores de fuerza baja o
  media. Su zona muerta en +10 Elo real es **deliberada**: el cribado debe
  descartar mejoras demasiado pequeñas para ser rentables con este
  presupuesto, no solo mejoras nulas — eso es exactamente lo que separa un
  cribado de una medición final.

- **D3 — El SPRT decide, un partido de N fijo estima.** El Elo de una
  corrida que termina porque el SPRT alcanzó su frontera está sesgado por
  *parada opcional* (*optional stopping*): el punto muestral está inflado
  hacia la hipótesis que causó la parada, y el intervalo de confianza
  calculado como si la muestra fuera de tamaño fijo **no tiene la cobertura
  del 95 % que aparenta**. Por eso la etapa 2 de este protocolo, la única
  cuyo número se publica en `experiments/ELO.md`, corre siempre a **N fijo,
  sin `--sprt`**.

  **Consecuencia retroactiva que hay que dejar escrita.** Todas las cifras
  de cabecera de `experiments/ELO.md` anteriores a esta fase que salen de
  una corrida con `--sprt` — el +194,3 Elo de la Fase 4 (`ab-nnue` contra
  `ab-classic`), el +97,1 Elo de la Fase 5 (`az` contra `ab-nnue`), el
  +372,2 Elo del libro de aperturas y el +350,3 Elo del cierre de la Fase 6
  — son **decisiones correctas con estimaciones optimistas**. La decisión
  binaria (H1, la mejora es real y de al menos el orden de `elo1`) se
  sostiene: es justo lo que el SPRT está diseñado para decidir bien. El
  número exacto que las acompaña, no: probablemente esté inflado por el
  mismo mecanismo que A2/A3 del Bloque A de esta fase existen para
  cuantificar. **No se corrigen hacia atrás** — recalcularlas exigiría
  volver a jugar cada partido a N fijo, fuera del alcance de esta fase — pero
  la regla se fija para adelante (criterio C8 de `docs/plans/fase-7.md`):
  ninguna cifra nueva de Elo entra en `experiments/ELO.md` desde una corrida
  con `--sprt` activo.

- **D4 — Semillas separadas por potencias de dos altas
  (`1048576*K` = `2^20*K`).** Motivo medido, no cautela abstracta: con
  `pair_seed = mix(cfg.seed ^ index)` (`crates/tk-arena/src/tournament.rs`),
  dos semillas base que difieran en menos que el número de pares de la
  corrida recorren **el mismo conjunto de pares**, solo permutado — mismo
  mecanismo, mismo bug de forma, que ya se encontró en
  `bins/tk-selfplay` (`experiments/az-training.md` §"Hallazgo — `--seed` de
  `tk-selfplay` no genera datos independientes"). Medido en la práctica
  sobre corridas anteriores del proyecto: las semillas 8 y 9 de la campaña
  de autojuego comparten **32/32** semillas de par, y las 301 y 302 de la
  eliminatoria de la ronda 12, **60/60**. Las "semillas nuevas" de aquella
  eliminatoria eran menos nuevas de lo que su número sugería. `2^20` es
  mayor que cualquier número de pares usado en el proyecto hasta ahora, así
  que `K` distintos no pueden solaparse por esta vía.

- **D5 — No se construye ningún libro de aperturas de arena para las
  mediciones de esta fase.** El argumento que justificó los libros de
  aperturas de Stockfish/Fishtest se invierte aquí: allí el objetivo es
  reducir el ratio de tablas (partidas que terminan en empate y no aportan
  señal), que en Toguz Korgool es del 2-6 % y por tanto irrelevante. Lo que
  de verdad gobierna el coste de una medición aquí es la **casilla central
  del pentanomial** (la probabilidad de que un par termine "una victoria
  para cada color"), que en `az` contra `az` está en 0,68-0,74
  (`experiments/ELO.md` §"Fase 7 — Bloque A", A1 y A4) y está llena de
  **decisivas cruzadas**: el color decide qué lado gana, el par cancela ese
  efecto y deja solo la señal real. Eso ya compra un factor **2,3×** de
  muestra efectiva sin necesidad de ningún libro. El modo degenerado que
  provocaría un libro demasiado desequilibrado ya está documentado en datos
  reales del repositorio: `experiments/results/fase2-sprt-spsa-paso9b.json`
  tiene un pentanomial `[0, 0, 200, 0, 0]` (varianza cero, SPRT
  estructuralmente bloqueado, ni H0 ni H1 alcanzables nunca).

- **D6 — `--opening-plies 8` como política de la fase**, decidido por la
  medición A5 del Bloque A (`experiments/ELO.md` §"Fase 7 — Bloque A"): con
  una diferencia real fija entre dos redes conocidas, `P = 8` necesita menos
  pares esperados hasta decisión (103) que el defecto del proyecto, `P = 4`
  (116). `P = 6` mide un punto ligeramente mejor (98), pero la diferencia
  entre 98 y 103 es del 5 % con un error típico de la varianza medida del
  ~9 % a 250 pares por celda — indistinguible con esta muestra. La regla de
  desempate ("empate dentro del ruido → gana el `P` mayor") se declaró antes
  de medir, precisamente para no elegir el número más bonito después de
  verlo.

- **D7 — Selección de campeona por un bucle con puerta, estilo KataGo,
  nunca por el máximo de N estimaciones ruidosas.** Cita el precedente que
  motiva esta decisión: `az-gen13` marcó +190,8 Elo contra el ancla con 32
  pares y cayó a +46,6 al repetir la medición con 60 pares nuevos
  (`experiments/az-training.md` Ronda 12) — la campeona real de la campaña,
  `az-gen7`, no era la cifra más alta de la columna, era la que se sostuvo
  al repetir. El Bloque D de `docs/plans/fase-7.md` adopta un bucle donde
  (1) no hay un máximo de N generaciones prefijado (evita el sesgo de
  selección estructural de "coger la mejor de las N"), (2) el autojuego de
  la siguiente generación corre siempre con la **mejor red ya aceptada**,
  no con la última entrenada — la explicación más simple de por qué la
  campaña anterior osciló +190,8 → +38,2 → +83,0 es que entrenó la
  generación *g* con datos generados por una red *g−1* que en algún caso ya
  era peor que la campeona vigente — y (3) cada candidata solo reemplaza a
  la campeona si gana la puerta (etapa 1 de este mismo protocolo, SPRT
  `[0, 20]`).

## Consecuencias

- Toda medición de esta fase que decida algo (criterios C1-C8 de
  `docs/plans/fase-7.md`) sigue el protocolo de dos etapas; las mediciones
  de calibración del propio instrumento (Bloque A) no lo necesitan porque no
  deciden entre candidatas, solo caracterizan el ruido del instrumento
  mismo.
- El criterio C8 (ninguna cifra de `experiments/ELO.md` sale de una corrida
  con `--sprt`) se aplica desde esta fase en adelante; no reabre ni recalcula
  ninguna cifra anterior (D3).
- Cualquier fase futura que quiera reutilizar este protocolo hereda también
  D4 (semillas por potencias de dos) sin necesidad de repetir su
  justificación.

## Lo que este ADR no resuelve

- **La anomalía de dispersión de A1** (`experiments/ELO.md` §"Fase 7 —
  Bloque A"): las cuatro corridas del control nulo agregado tienen una
  desviación típica entre sí (1,79 Elo) mucho menor de lo que predice el
  ancho de sus propios intervalos individuales (~8,2 Elo esperados). Es
  ~4,6× más consistente de lo que daría el azar puro (p ≈ 1,4 % con 3
  grados de libertad). Las semillas son disjuntas por construcción (D4), así
  que la explicación no es una reutilización de pares. Dos lecturas
  posibles, ninguna descartada: es casualidad con una muestra de solo cuatro
  puntos, o las corridas están correlacionadas por algún mecanismo no
  identificado (¿orden de ejecución en la máquina, estado compartido entre
  hilos de arena, algo del propio generador de aperturas?), en cuyo caso el
  intervalo de confianza del agregado sería más optimista de lo que aparenta.
  No invalida el criterio C1, que se evalúa sobre el agregado tal cual, pero
  queda como pregunta abierta para quien reutilice esta cifra como referencia
  de suelo de ruido en una fase posterior.
- **La anomalía de +62,0 Elo del motor TKP** (Fase 6) sigue sin explicación
  de código confirmada; este ADR solo la esquiva (regla "se mide siempre en
  proceso", `docs/plans/fase-7.md`), no la resuelve.
- Los valores de partida de `c_visit`/`c_puct`/`m` de ADR 0016 D7 siguen sin
  barrer por SPRT bajo este protocolo; solo `c_scale` tiene una hipótesis
  dirigida y una bandera de CLI lista para medirse (ADR 0016, addendum
  2026-09-18).

## Addendum (2026-09-18) — Cierre de la Fase 7: el protocolo se validó a sí mismo en producción

Dos confirmaciones, ninguna de las dos previstas en el texto original de
este ADR, ambas con cifras en `experiments/ELO.md` §§"Fase 7 — Bloque B",
"Bloque D" y "Bloque E", y con el detalle completo en
`docs/plans/fase-7.md` §Cierre.

**1. `normalise_q` es el caso real que D1 y D3 predecían en abstracto, ahora
con números propios de este proyecto.** Pasa la etapa 1 de cribado
(`experiments/ELO.md` §"Fase 7 — Bloque B", B2: H1, +18,0 Elo
[+3,6, +32,4], 464 de 600 pares) y no pasa la etapa 2 de decisión
(`experiments/ELO.md` §"Fase 7 — Bloque E", E3: −2,32 Elo, IC 95 %
[−13,76, +9,12], el cero dentro). Con el criterio de una sola etapa que
regía el proyecto antes de esta fase — cribar por SPRT y publicar sin más —,
`normalise_q` estaría **activada por defecto hoy**, cambiando en silencio
todas las cifras de Elo de `az` que se midan de aquí en adelante, sin haber
aportado ninguna mejora que la segunda etapa pueda confirmar. Es la mejor
justificación posible de D1 (dos etapas) y D3 (el SPRT decide, un partido de
N fijo estima) que se podía pedir: no es un argumento hipotético sobre la
varianza medida en el Bloque A, es un caso concreto, con nombre de opción y
número de commit, donde el protocolo antiguo habría publicado algo que el
protocolo nuevo dice que no hay. Detalle completo (incluido el matiz de que
las dos etapas cambian método *y* control de tiempo a la vez, así que la
explicación por sesgo de parada opcional es la más probable pero no está
probada con lo medido aquí) en `docs/adr/0016-mcts-gumbel-alphazero.md`,
addendum "Cierre de la Fase 7".

**2. La regla de parada del Bloque D (dos rechazos consecutivos cierran el
bucle) se declaró antes de medir la generación 8, coherente con D7 y con
`docs/plans/fase-7.md` §"Punto de honestidad sobre el orden de los
criterios".** El bucle generacional corrió ocho vueltas de un máximo
planificado de doce (`experiments/az-p7-campaign-kazakh.csv`); las
generaciones 7 y 8 dieron H0 en la puerta de etapa 1, y el bloque se cerró
ahí, no en la generación 12. Los pares hasta decidir crecieron
monótonamente a lo largo de las ocho vueltas (129, 100, 279, 476, 600, 370,
557, 431) — la firma de acercarse al umbral de 20 Elo del cribado, que
anunció el final del bucle antes de que ocurriera. Seguir tirando
generaciones hasta que una pasara por azar habría sido exactamente el sesgo
de selección estructural que D7 ya identificó en la campaña de la Fase 5
(coger la mejor de N estimaciones ruidosas); la regla de parada de dos
rechazos, fijada antes de ver el dato que la disparó, es la aplicación
directa de D7 al bucle real de esta fase, no una decisión nueva.

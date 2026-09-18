# Formato de tablas de finales (`tk-tablebase`, ADR 0014)

Este documento describe lo que implementa `crates/tk-tablebase`: el índice
canónico sobre composiciones de piedras en hoyos (`crate::index` /
`crate::decode`, y sus variantes con tuzdik), y el formato binario de un
fichero de capa (`crate::format`). Cubre también el generador por punto fijo
(ADR 0014 D4, `solve_layer`) y la sonda de `tk-search` (`crate::probe`).

**Hay tres formatos conviviendo, no uno**, distinguidos únicamente por el
campo `version` de la cabecera al leer:

1. **Plano, sin tuzdik** (`FORMAT_VERSION = 1`, struct `Header`,
   `write_layer`/`read_layer`): el formato original de Bestemshi (Fase 3), un
   fichero por `(s, kazan_blanco)`. No ha cambiado ni un byte desde la Fase 3.
2. **Con tuzdik, ambos turnos** (`TUZDIK_FORMAT_VERSION = 1`, struct
   `TuzdikHeader`, `write_tuzdik_layer`/`read_tuzdik_layer`): un fichero por
   `(s, kazan_blanco, TuzdikKey)`, cuerpo con las entradas de los dos turnos
   (Fase 6 Paso 3).
3. **Con tuzdik, simetría de turno** (`TUZDIK_FORMAT_VERSION_SYMMETRIC = 2`,
   mismo `TuzdikHeader`, mismas funciones de lectura/escritura): igual que
   (2) pero el cuerpo solo guarda la mitad "blancas al mover" (Fase 6 Paso
   3b). Es el formato que escribe `bins/tk-tbgen` hoy para todo reglamento
   con tuzdik.

`TUZDIK_FORMAT_VERSION` y `TUZDIK_FORMAT_VERSION_SYMMETRIC` viven en un
espacio de numeración de versión **independiente** del `FORMAT_VERSION`
plano — los dos formatos con tuzdik usan `TuzdikHeader`, distinto en tamaño y
campos de `Header`, así que un `1` de un espacio nunca se confunde con un `1`
del otro: `read_layer` y `read_tuzdik_layer` son funciones distintas, cada
una con su propio campo `version` y su propio conjunto de valores
aceptados. `read_tuzdik_layer` acepta indistintamente la versión 1 (ambos
turnos) o la 2 (simétrica) del espacio de tuzdik; el valor de
`TuzdikHeader::version` que devuelve es cómo `crate::probe::Probe` sabe cuál
de las dos acaba de leer.

**Por qué conviven los tres y no se unifica en uno.** Las 21 capas de
Bestemshi generadas y verificadas en la Fase 3 (`s = 0..20`, formato 1 plano)
no se invalidan: cambiar su formato para aprovechar la simetría de turno
exigiría regenerarlas todas, y la Fase 3 ya decidió explícitamente no hacerlo
(ADR 0014, addendum 2026-09-15 "simetría de turno no aprovechada"). Los
reglamentos con tuzdik son un problema distinto (Fase 6): ahí sí se generó
desde cero con la simetría ya incorporada, así que no hay nada que
invalidar. El formato 2 (tuzdik, ambos turnos) quedó como paso intermedio de
Fase 6 Paso 3 antes de añadir la simetría; `read_tuzdik_layer` lo sigue
aceptando por si queda algún fichero así en disco, pero `tk-tbgen` ya no lo
escribe.

## El índice canónico

Una capa de tabla de finales agrupa todas las posiciones con exactamente `s`
piedras en juego (ADR 0014 D3). Descartando los kazanes (ADR 0014 D2: el
marcador se guarda aparte del índice), una posición dentro de una capa es una
**composición** de `s` piedras indistinguibles en `N = 2 · pits_per_side`
hoyos distinguibles — cada hoyo con `0..=s` piedras — cruzada con el turno (2
valores). `index`/`decode` son una biyección entre esas composiciones y
`0 .. layer_len(pits_per_side, s)`, calculada en `O(N)` con una tabla de
coeficientes binomiales, sin enumerar la capa.

### La fórmula

Fijados `s` piedras y `k` hoyos aún por rellenar, sea `x` el valor elegido
para el siguiente hoyo. El número de composiciones de las `s − v` piedras
restantes (para un `v` fijo) en los otros `k − 1` hoyos es el recuento
"stars and bars" `C((s − v) + (k − 2), k − 2)`. Sumando ese recuento para
todo `v` estrictamente menor que `x` se obtiene cuántas composiciones
preceden a las que empiezan por `x` (el primer hoyo es el dígito más
significativo). Ingenuamente esa suma tiene `x` términos; la identidad
"hockey-stick" `Σ_{i=m}^{n} C(i, m) = C(n + 1, m + 1)` la convierte en la
resta de dos binomios:

```
Σ_{v=0}^{x−1} C((s − v) + m, m) = C(s + m + 1, m + 1) − C(s − x + m + 1, m + 1),   m = k − 2
```

`index` acumula este término hoyo a hoyo (el último hoyo no aporta: absorbe
las piedras que queden, `x = s` restante). `decode` invierte la misma fórmula
cerrada hoyo a hoyo con una búsqueda binaria sobre `x` (el conteo acumulado es
monótono en `x`), en vez de probar cada valor uno a uno.

El turno se cruza multiplicando: `índice = índice_composición · 2 +
turno.index()` (blanco = 0, negro = 1); `layer_len(pits_per_side, s) = 2 ·
C(s + N − 1, N − 1)`.

Tabla de binomios: precalculada una vez (Pascal) hasta `MAX_N = 64` filas y
`MAX_K = 17` columnas (subida desde `15` en la Fase 6 Paso 3a, ver más abajo)
— cubre Bestemshi (`s` hasta 50, `N = 10`, por lo que el binomio más grande
que aparece es `C(59, 9)`), Kozdatu, cuya clave "sin tuzdik todavía" necesita
hasta `14` hoyos libres (`m + 1 <= 13`), y el juego real de 9×9 por lado
(kazakh/kyrgyz), cuya clave "sin tuzdik todavía" necesita `2 · 9 = 18` hoyos
libres (`m + 1 <= 17`) — el coeficiente más grande que la tabla llega a
almacenar en esa columna, con `MAX_N` en `64`, es `C(64, 17) =
1.379.370.175.283.520 ≈ 1,379×10¹⁵`, todavía cuatro órdenes de magnitud por
debajo de `u64::MAX` (`≈1,845×10¹⁹`).

Con `MAX_K = 15` (el valor original de la Fase 3), **toda** capa de
kazakh/kyrgyz, incluida `s = 0` (una sola posición), reportaba "no
representable": la clave más ancha de esas capas siempre desbordaba la
columna, sin relación con `s`. El bug se encontró midiendo `kazakh` con
`tablebase-stats` por primera vez (Fase 6 Paso 3a) y se corrigió subiendo
`MAX_K` a `17`. `kazakh` `s = 0..7` está generado y verificado con esta
corrección (más abajo, §Qué hay generado hoy). `MAX_N = 64` no se ha tocado:
cubre con margen el rango de `s` que un generador real llega a alcanzar hoy
(`bins/tk-tools tablebase-stats` corta antes por presupuesto de RAM/disco,
no por este límite); subirlo más allá exigiría su propia comprobación de
desbordamiento, igual que se hizo aquí para `MAX_K`.

### Ejemplo trabajado: `s = 2`, `pits_per_side = 1` (`N = 2` hoyos)

Las composiciones de 2 piedras en 2 hoyos son `(0,2)`, `(1,1)`, `(2,0)`
(`C(3,1) = 3`). Aplicando la fórmula (`m = 0` en el primer hoyo):

| Composición | Cálculo del primer hoyo (`x`, `m=0`) | Índice de composición |
| --- | --- | --- |
| `(0,2)` | `C(3,1) − C(3,1) = 3 − 3 = 0` | 0 |
| `(1,1)` | `C(3,1) − C(2,1) = 3 − 2 = 1` | 1 |
| `(2,0)` | `C(3,1) − C(1,1) = 3 − 1 = 2` | 2 |

Cruzando con el turno (`índice = composición · 2 + turno`, blanco=0, negro=1):

| Hoyos | Turno | Índice final |
| --- | --- | --- |
| `(0,2)` | blanco | 0 |
| `(0,2)` | negro | 1 |
| `(1,1)` | blanco | 2 |
| `(1,1)` | negro | 3 |
| `(2,0)` | blanco | 4 |
| `(2,0)` | negro | 5 |

`layer_len(1, 2) = 2 · 3 = 6`, sin huecos ni repetidos — comprobado por el
test `layer_len_matches_the_worked_example` y, de forma exhaustiva para capas
pequeñas de Bestemshi (`s` de 0 a 6), por `exhaustive_bijection_on_small_layers`
en `crates/tk-tablebase/src/canonical_index.rs`. `random_bijection_on_large_layers`
cubre capas grandes (`s` hasta 50) por muestreo aleatorio con semilla fija,
ya que enumerarlas por completo no es viable (la capa `s = 50` tiene
`C(59, 9) = 12.565.671.261 ≈ 1,26 · 10¹⁰` composiciones, ADR 0014 §Contexto).

## El fichero de una capa

Una jugada sin captura nunca toca los kazanes, así que dentro de una capa
`s`, los sub-grafos con distinto `kazan_blanco` (`kazan_negro` queda
determinado como `total_stones(rs) - s - kazan_blanco`) son completamente
independientes entre sí — ninguna arista los conecta (ADR 0014, addendum
2026-09-15, "la solución real es más simple"). Por eso el fichero es por
`(ruleset, s, kazan_blanco)`, no solo por `(ruleset, s)`: ruta
`experiments/tablebases/<ruleset>/<s>/<kazan_blanco>.tbz` (no versionado,
como `experiments/corpus/`; se regenera con `bins/tk-tbgen`). `kazan_blanco`
recorre `0..=total_stones(rs) - s`, es decir
`total_stones(rs) - s + 1` ficheros por capa (la mayoría triviales: ver
"Sub-grafos triviales por umbral" más abajo).

Cabecera de longitud fija seguida del cuerpo: un vector plano de `i16`
little-endian explícito, indexado por `index`/`decode` (el índice **no**
lleva `kazan_blanco` codificado — cada fichero ya es un único sub-grafo, así
que basta con hoyos + turno, igual que antes de este addendum).
`canonical_index.rs` también expone `index_with_kazan_blanco`/
`decode_with_kazan_blanco`, que anteponen `kazan_blanco` como un factor más
(`índice_final = kazan_blanco · layer_len(pits_per_side, s) + índice_actual`)
para dar una dirección densa única a toda una capa `s` a la vez (útil para
herramientas y verificación cruzada), pero ningún fichero en disco usa esa
indexación extendida — cada sub-grafo se guarda con la indexación de
siempre. El valor guardado es el margen relativo de piedras de ADR 0014 D2
(no un `Score`: la conversión a `Score` vive en la frontera con `tk-search`,
sumando los kazanes reales).

### Sub-grafos triviales por umbral

Cuando `kazan_blanco >= rs.win_threshold()` o `kazan_negro >=
rs.win_threshold()`, el sub-grafo entero es terminal por umbral para
**cualquier** composición de tablero y turno (ADR 0005: el umbral se
comprueba antes de mirar el tablero) — el valor de tabla (piedras que quedan
por ganar desde aquí) es `0` en todas las posiciones, sin construir ningún
grafo. `bins/tk-tbgen` sigue escribiendo el fichero de estos sub-grafos
triviales (todo ceros) para que la resolución sea uniforme y resumible, pero
no ejecuta el motor de punto fijo para generarlos.

**Aviso histórico.** Antes de este fix, `experiments/tablebases/` podía
contener ficheros `.tbz` (`s = 0..20` de Bestemshi, gitignored, no
comiteados) generados con un reparto de kazanes sintético único por capa que
no coincidía con el juego real desde `s = 3` en adelante (ADR 0014, addenda
2026-09-14/15). Esos ficheros usaban el esquema de nombres antiguo
(`<s>.tbz`, sin `kazan_blanco`) y ya no son compatibles ni válidos: hay que
regenerar todo con el `tk-tbgen` actual.

### Cabecera del formato plano, byte a byte (21 bytes, todos los enteros little-endian)

| Offset | Tamaño | Campo | Descripción |
| --- | --- | --- | --- |
| 0 | 4 | `version` (`u32`) | Versión del formato. `FORMAT_VERSION = 1`. `read_layer` rechaza cualquier otro valor. |
| 4 | 1 | `ruleset` (`u8`) | Reglamento de la capa. `0` = Bestemshi, `1` = kazakh, `2` = kyrgyz, `3` = Kozdatu (`RulesetTag`; cualquier otro byte es un error `UnknownRuleset`). Ningún fichero de un reglamento con tuzdik usa este formato (ver más abajo), pero el byte reconoce las cuatro etiquetas por igual. |
| 5 | 4 | `s` (`u32`) | Piedras en juego en esta capa (ADR 0014 D3). |
| 9 | 8 | `entries` (`u64`) | Número de entradas `i16` del cuerpo (debe coincidir con `layer_len(pits_per_side, s)` para una capa completa; el formato en sí no impone esa igualdad, solo que el cuerpo tenga exactamente `entries · 2` bytes). |
| 17 | 4 | `checksum` (`u32`) | CRC-32 (IEEE 802.3, el mismo que `zip`/`gzip`) del cuerpo tal como se escribió. |
| 21 | — | (cuerpo) | `entries` valores `i16`, little-endian, 2 bytes cada uno, en el mismo orden que `index` produce. |

`write_layer` recalcula siempre `checksum` a partir de `values`; el campo
`checksum` que se le pase en el `Header` de entrada se ignora. `read_layer`
recalcula el CRC-32 del cuerpo leído y lo compara con el de la cabecera:
si no coincide, devuelve `TablebaseError::ChecksumMismatch` en vez de
entregar datos silenciosamente corruptos (comprobado por el test
`a_flipped_byte_in_the_body_is_detected`, que voltea un bit del fichero ya
escrito).

## El fichero con tuzdik (Fase 6 Paso 3)

Con tuzdik habilitado (kazakh, kyrgyz, Kozdatu) el reparto por `kazan_blanco`
ya no basta para aislar sub-grafos independientes: una jugada puede sembrar a
través del hoyo de tuzdik del rival y acreditar piedras a un kazán sin ser
una jugada de captura clásica (`crates/tk-tablebase/src/lib.rs`, ADR 0014
addendum 2026-09-15 "`TuzdikKey` no trivial"). Por eso el sub-grafo
independiente es `(s, kazan_blanco, TuzdikKey)`, una dimensión más que el
formato plano, y necesita su propia cabecera (`TuzdikHeader`) porque el
fichero debe autodescribirse: si solo llevara los cinco campos del `Header`
plano, un lector tendría que confiar en que la ruta en la que encontró el
fichero (`<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`) coincide con lo que
de verdad contiene — y el orden en que `valid_tuzdik_keys` enumera las claves
de un reglamento es un detalle de implementación de `tk-tablebase`, no algo
que un fichero en disco deba dar por hecho que no cambiará nunca. Llevando
`kazan_blanco`/`tuzdik_white`/`tuzdik_black` explícitos en la cabecera, un
lector (`Probe`, `tk-tbgen` al reanudar) puede validar lo que lee contra lo
que pidió, no contra la ruta (`crates/tk-tablebase/src/probe.rs`,
`Probe::tuzdik_layer`; y los tests de `format.rs` y de `tk-tbgen` que
detectan un `kazan_blanco`/`TuzdikKey` desajustado sin tocar la ruta).

### Cabecera con tuzdik, byte a byte (25 bytes, todos los enteros little-endian)

| Offset | Tamaño | Campo | Descripción |
| --- | --- | --- | --- |
| 0 | 4 | `version` (`u32`) | `TUZDIK_FORMAT_VERSION = 1` (ambos turnos guardados) o `TUZDIK_FORMAT_VERSION_SYMMETRIC = 2` (solo la mitad "blancas al mover", ver más abajo). `read_tuzdik_layer` acepta ambos; cualquier otro valor es un error. |
| 4 | 1 | `ruleset` (`u8`) | Igual que en la cabecera plana (`RulesetTag`): `0` Bestemshi, `1` kazakh, `2` kyrgyz, `3` Kozdatu. |
| 5 | 4 | `s` (`u32`) | Piedras en juego en esta capa. |
| 9 | 8 | `entries` (`u64`) | Número de entradas `i16` del cuerpo: el total de ambos turnos si `version = 1`, la mitad (solo blancas) si `version = 2`. |
| 17 | 4 | `checksum` (`u32`) | CRC-32 del cuerpo, igual que en la cabecera plana. |
| 21 | 2 | `kazan_blanco` (`u16`) | Kazán de blancas de todo este sub-grafo. |
| 23 | 1 | `tuzdik_white` (`u8`) | Hoyo del tuzdik de blancas en la fila negra (`1..=pits_per_side`), o `0` si blancas todavía no lo han creado — misma convención que `tk_core::Position::tuzdik`. |
| 24 | 1 | `tuzdik_black` (`u8`) | Análogo para el tuzdik de negras en la fila blanca. |
| 25 | — | (cuerpo) | `entries` valores `i16`, little-endian. |

`kazan_blanco`/`tuzdik_white`/`tuzdik_black` son el mismo trío que compone la
clave del sub-grafo (`(s, kazan_blanco, TuzdikKey(tuzdik_white,
tuzdik_black))`, con `0` mapeado a `None`); llevarlos en la cabecera, en vez
de derivarlos solo del ordinal de la ruta, es lo que permite a un lector
detectar un fichero movido o mal generado sin tener que confiar en el orden
en que `tk-tablebase` enumera las claves de tuzdik.

### CRC-32

Implementación propia de ~30 líneas (`crates/tk-tablebase/src/format.rs`,
función `crc32`): tabla de 256 entradas precalculada una vez, polinomio
reflejado `0xEDB88320`, inicialización y complemento final estándar
(el mismo algoritmo que usan `zip`/`gzip`/Ethernet). No se añadió ninguna
dependencia nueva: se comprobó primero `Cargo.lock` y ningún crate del árbol
de dependencias del workspace expone ya un CRC-32 (CLAUDE.md). Vectores de
prueba estándar: `crc32(b"") == 0`, `crc32(b"123456789") == 0xCBF43926`
(test `crc32_matches_known_vectors`).

## El layout de directorios

Dos niveles para un reglamento sin tuzdik (Bestemshi, formato plano):

```
experiments/tablebases/<ruleset>/<s>/<kazan_blanco>.tbz
```

Tres niveles para un reglamento con tuzdik (kazakh, kyrgyz, Kozdatu): un
directorio más, indexado por el ordinal de la `TuzdikKey` dentro de
`valid_tuzdik_keys(rs)`:

```
experiments/tablebases/<ruleset>/<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz
```

`crate::layer_file_path` construye la primera ruta, `crate::
layer_file_path_with_tuzdik_key` la segunda; son la única fuente de verdad
del layout, compartida entre `tk-tbgen` (que escribe) y `Probe` (que lee).
Ninguno de los dos directorios está versionado (`.gitignore`, como
`experiments/corpus/`); se regeneran con `bins/tk-tbgen`.

## La simetría de turno (Fase 6 Paso 3b)

El valor guardado en cualquier formato es "piedras netas que gana el lado
**al mover**" (ADR 0014 D2), no "piedras netas de blancas". Por eso una
posición con negras al mover vale exactamente lo mismo que su espejo con
blancas al mover — filas de hoyos intercambiadas
(`crate::mirror_hoyos`), claves de tuzdik intercambiadas (`TuzdikKey(tw, tb)
→ TuzdikKey(tb, tw)`, `crate::mirror_tuzdik_key`) y kazán de blancas
complementado (`kazan_blanco' = total_stones - s - kazan_blanco`, que es
exactamente el `kazan_negro` original — el bando que en el espejo pasa a ser
blancas) — **el mismo valor, sin ningún cambio de signo**. El formato
`TUZDIK_FORMAT_VERSION_SYMMETRIC`
explota esto guardando en disco solo la mitad "blancas al mover" de cada
sub-grafo (`layer_len_for_tuzdik_key_symmetric`, exactamente la mitad de
`layer_len_for_tuzdik_key`): una consulta con negras al mover nunca se sirve
del propio fichero, se traduce a la consulta equivalente con blancas al mover
en el fichero del sub-grafo **espejo** (`crate::probe::Probe::
margin_with_tuzdik`) — que puede ser un fichero distinto en disco (si
`kazan_blanco ≠ kazan_negro` o la `TuzdikKey` no es simétrica) o el mismo
fichero (si el sub-grafo es su propio espejo).

**El punto que costó una ronda aclarar** (ADR 0014, addendum 2026-09-17): no
hay ningún caso de "punto fijo" que tratar aparte, a diferencia de lo que el
diseño original de esta simetría (addendum 2026-09-15) anticipaba como riesgo
tipo Burnside. La involución completa es `(hoyos, turno, tuzdik_key,
kazan_blanco) → (mirror_hoyos, turno.opponent(), mirror_tuzdik_key,
total_stones - s - kazan_blanco)`, y `turno.opponent()` nunca es igual a
`turno` — así que ninguna entrada puede ser su propio espejo, ni siquiera
cuando el tablero es palindrómico bajo el intercambio de filas o la
`TuzdikKey` es simétrica (`tw == tb`): el turno siempre cambia, y eso solo ya
basta para que la involución empareje dos conjuntos disjuntos ("blancas al
mover" y "negras al mover") sin dejar ningún elemento sin pareja. Es lo que
verifica
`crates/tk-tablebase/src/canonical_index.rs::tests::a_self_mirroring_board_is_still_not_a_fixed_point_because_turn_always_flips`.
Consecuencia práctica: `layer_len_for_tuzdik_key_symmetric` es exactamente la
mitad de `layer_len_for_tuzdik_key`, sin ningún término de corrección ni
entrada extra para un caso límite.

Una consulta cuyo fichero espejo falta, tiene una versión distinta de la
esperada, o no valida su propia cabecera, se responde como "no cubierto" —
nunca adivinada ni con pánico (`Probe::margin_with_tuzdik` y sus tests en
`probe.rs`).

## Qué hay generado de verdad hoy

- **Bestemshi**: `s = 0..20`, formato plano (`FORMAT_VERSION = 1`), sin
  cambios desde el cierre de la Fase 3.
- **kazakh** (juego real, 9 hoyos por lado): `s = 0..7`, formato con tuzdik y
  simetría de turno (`TUZDIK_FORMAT_VERSION_SYMMETRIC = 2`). Medido, no
  estimado: **5,75 GiB en disco**, **7,65 GiB de pico de RAM** (capa 7),
  **~10 minutos de cómputo** para generar el rango completo `0..=7`.
- kyrgyz y Kozdatu: sin generar todavía (mismo generador, mismo formato,
  reglamento distinto — cuestión de lanzar `tk-tbgen`, no de código
  pendiente).

## Dos limitaciones reales

- **Reanudar entre invocaciones (`--from-layer`) no funciona con datos en
  formato simétrico ya en disco.** `tk-tbgen` compara siempre el número de
  entradas de un fichero candidato contra el conteo de **ambos turnos**
  (`layer_len_for_tuzdik_key`), porque eso es lo que `solve_layer` necesita
  en memoria como dependencia de capas superiores. Un fichero ya escrito en
  formato simétrico solo tiene la mitad de esas entradas, así que esa
  comprobación siempre falla y la capa se regenera entera desde cero en vez
  de reanudarse — de forma explícita y ruidosa (`tk-tbgen` para con un
  mensaje de error), nunca en silencio ni con datos corruptos. La salida hoy
  es una única invocación que cubra el rango completo desde `s = 0` (los
  ~10 minutos medidos arriba para `kazakh 0..=7`), no encadenar
  `--from-layer` sobre un directorio ya generado en este formato.
- **`tk-tools tablebase-stats` subestima el pico de RAM para formatos con
  simetría.** Su modelo de coste no contempla la simetría de turno: para la
  capa 7 de `kazakh` predijo ~5,8 GiB, y la medición real dio 7,65 GiB. La
  causa es que el generador cachea de forma acumulativa todas las capas
  inferiores ya resueltas (`bins/tk-tbgen`, "Peak memory is *not* bounded to
  one sub-graph" en su doc de módulo) y ese acumulado pesa más de lo que el
  modelo de `tablebase-stats` cuenta. Sus cifras para reglamentos con tuzdik
  son aproximaciones a falta de mejorar el modelo, no mediciones — al
  contrario que las de esta sección, que sí lo son.

## La sonda en `tk-search` (Fase 3 Paso 4; tuzdik añadido en Fase 6 Paso 3e)

`tk_tablebase::Probe` (`crates/tk-tablebase/src/probe.rs`) es el mecanismo:
carga perezosa desde un directorio de ruleset (la misma ruta que escribe
`tk-tbgen` — única fuente de verdad del layout), con una caché en memoria
por formato (`HashMap` para el plano por `(s, kazan_blanco)`, otro `HashMap`
independiente para el de tuzdik por `(s, kazan_blanco, TuzdikKey)`) que no
desaloja nada. `Probe::probe` bifurca en `rs.tuzdik_enabled`: Bestemshi usa
el camino plano de siempre; kazakh/kyrgyz/Kozdatu derivan la `TuzdikKey` de
`pos.tuzdik(..)` y siguen el camino con tuzdik, que a su vez bifurca en la
`version` del fichero leído (ambos turnos o solo la mitad simétrica, ver
arriba). En cualquier caso el margen leído se convierte en un `Score`
completo con la misma fórmula: `Score::from_stones(kazan_propio -
kazan_rival + valor_tabla)` (ADR 0014 D2).

La sonda está protegida contra un fichero cargado para un `Ruleset` con
`pits_per_side` distinto del que generó los datos (p. ej. `TbPath` apuntando
a Bestemshi mientras se juega Kozdatu): comprueba la longitud esperada
contra la longitud real del fichero antes de indexar, y en el caso con
tuzdik además cruza `kazan_blanco`/`tuzdik_white`/`tuzdik_black` de la
cabecera contra lo que la consulta espera. Si algo no coincide, o si
`pits_per_side` ni siquiera cabe en la tabla binomial precalculada del
crate, la sonda responde "no cubierto" en vez de entrar en pánico o leer con
el índice equivocado.

Puntos de entrada, mismo patrón que `EvalFile`/`Weights::load`:

- `tb=<ruta>` en los agentes `ab`/`ab-classic` **y** `az`/`gumbel-az`
  (`crates/tk-agents/src/spec.rs`, este último desde Fase 6 Paso 3e): valida
  en el momento de construir el agente que `<ruta>` es un directorio
  existente — falla rápido, a diferencia de la carga perezosa de la propia
  sonda.
- La opción TKP `TbPath` de `bins/tk-engine` (`string`, vacía por defecto):
  valida igual que `tb=`, y se recarga si el `Searcher` se recrea (p. ej.
  al cambiar `Hash`).

### Limitaciones conocidas de la sonda (distintas de las dos de la sección "Dos limitaciones reales" de arriba, que son del generador)

- Ninguna de las dos cachés en memoria (plana, tuzdik) tiene límite ni
  desalojo: una partida o gauntlet largos que visiten muchos sub-grafos
  distintos los mantiene todos cargados durante la vida del `Searcher`. A la
  escala actual (Bestemshi `s <= 20`, kazakh `s = 0..7`) no es un problema;
  revisar si esto cambia.
- El valor de tabla asume profundidad de búsqueda ilimitada, así que puede
  no coincidir con el resultado real de una partida que solo terminase por
  `max_plies` en vez de por umbral/atsyrau/tablero vacío (un ciclo sin
  escape forzada se anota `0` por convención, D4, pero un corte por
  `max_plies` reparte la partida a cada lado según su propio kazan) — un
  caso astronómicamente improbable en la práctica para un `max_plies` en
  cientos y una capa cubierta tan pequeña, pero que este módulo no
  comprueba.

## Qué queda fuera de este documento

- La generación real de kyrgyz y Kozdatu (mismo generador, mismo formato con
  tuzdik, reglamento sin generar todavía por decisión de alcance, no por
  código pendiente — ver "Qué hay generado de verdad hoy").
- Leer capas inferiores de disco bajo demanda en vez de cachearlas todas en
  RAM durante la generación (ADR 0014, addendum 2026-09-17, "adoptada" como
  decisión de diseño, pero `bins/tk-tbgen` todavía no la implementa — su
  propio doc de módulo lo marca como trabajo futuro explícito, no una
  contradicción resuelta en este documento).

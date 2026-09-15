# Formato de tablas de finales (`tk-tablebase`, ADR 0014)

Este documento describe, para el Paso 1 del plan de la Fase 3
(`docs/plans/fase-3.md`), lo que ya implementa `crates/tk-tablebase`: el
índice canónico sobre composiciones de piedras en hoyos (`crate::index` /
`crate::decode`) y el formato binario de un fichero de capa (`crate::format`,
`write_layer` / `read_layer`). **No** describe el generador por punto fijo
(ADR 0014 D4) ni la sonda de `tk-search`: son pasos posteriores del plan.

Alcance actual: la generación real (este documento) cubre solo Bestemshi
(`Ruleset::bestemshi()`, sin tuzdik). Kozdatu y el juego completo necesitan
una `TuzdikKey` no trivial (ADR 0014 D2): ya está diseñada, implementada y
usada para *medir* el tamaño de una capa (`TuzdikKey`, `valid_tuzdik_keys`,
`layer_len_for_ruleset`, `crates/tk-tablebase/src/canonical_index.rs`, ADR
0014 addendum 2026-09-15 "`TuzdikKey` no trivial"), pero el formato de
fichero y `solve_layer` de este documento no la usan todavía — generar
Kozdatu de verdad queda como trabajo futuro (Fase 3 cerrada sin emprenderlo,
`docs/plans/fase-3.md` §Cierre).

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
`MAX_K = 15` columnas — cubre Bestemshi (`s` hasta 50, `N = 10`, por lo que el
binomio más grande que aparece es `C(59, 9)`) y también Kozdatu, cuya clave
"sin tuzdik todavía" necesita hasta `14` hoyos libres (`m + 1 <= 13`); `15`
deja un poco de margen, y el coeficiente más grande que la tabla llega a
almacenar en esa columna (`C(64, 15) = 159.518.999.862.720 ≈ 1,595×10¹⁴`)
queda muy lejos de `u64::MAX` (`≈1,8×10¹⁹`), con margen de sobra. Ampliar el
crate al juego completo 9×9 exige agrandar la
tabla **y** comprobar que los valores siguen cabiendo en `u64` (la propia ADR
0014 estima la capa mayor de ese juego en el orden de 10²⁵, que ya no cabe:
queda fuera del alcance actual).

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

### Cabecera, byte a byte (21 bytes, todos los enteros little-endian)

| Offset | Tamaño | Campo | Descripción |
| --- | --- | --- | --- |
| 0 | 4 | `version` (`u32`) | Versión del formato. Este documento describe `FORMAT_VERSION = 1`. `read_layer` rechaza cualquier otro valor. |
| 4 | 1 | `ruleset` (`u8`) | Reglamento de la capa. `0` = Bestemshi (único valor reconocido hoy; cualquier otro byte es un error `UnknownRuleset`). |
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

### CRC-32

Implementación propia de ~30 líneas (`crates/tk-tablebase/src/format.rs`,
función `crc32`): tabla de 256 entradas precalculada una vez, polinomio
reflejado `0xEDB88320`, inicialización y complemento final estándar
(el mismo algoritmo que usan `zip`/`gzip`/Ethernet). No se añadió ninguna
dependencia nueva: se comprobó primero `Cargo.lock` y ningún crate del árbol
de dependencias del workspace expone ya un CRC-32 (CLAUDE.md). Vectores de
prueba estándar: `crc32(b"") == 0`, `crc32(b"123456789") == 0xCBF43926`
(test `crc32_matches_known_vectors`).

## La sonda en `tk-search` (Fase 3 Paso 4)

`tk_tablebase::Probe` (`crates/tk-tablebase/src/probe.rs`) es el mecanismo:
carga perezosa por `(s, kazan_blanco)` desde un directorio de ruleset (la
misma ruta que escribe `tk-tbgen`, vía `layer_file_path` — única fuente de
verdad del layout), con una caché en memoria (`HashMap`) que no desaloja
nada. `Searcher::probe_tablebase` en `tk-search` convierte el margen leído
en un `Score` completo: `Score::from_stones(kazan_propio - kazan_rival +
valor_tabla)` (ADR 0014 D2).

La sonda está protegida contra un fichero cargado para un `Ruleset` con
`pits_per_side` distinto del que generó los datos (p. ej. `TbPath` apuntando
a Bestemshi mientras se juega Kozdatu): comprueba la longitud esperada
(`layer_len(rs.pits_per_side, s)`) contra la longitud real del fichero antes
de indexar. Si no coincide, o si `pits_per_side` ni siquiera cabe en la
tabla binomial precalculada del crate, la sonda responde "no cubierto" en
vez de entrar en pánico o leer con el índice equivocado.

Dos puntos de entrada, mismo patrón que `EvalFile`/`Weights::load`:

- `ab:tb=<ruta>` en el agente `ab`/`ab-classic` (`crates/tk-agents/src/spec.rs`):
  valida en el momento de construir el agente que `<ruta>` es un directorio
  existente — falla rápido, a diferencia de la carga perezosa de la propia
  sonda.
- La opción TKP `TbPath` de `bins/tk-engine` (`string`, vacía por defecto):
  valida igual que `ab:tb=`, y se recarga si el `Searcher` se recrea (p. ej.
  al cambiar `Hash`).

### Limitaciones conocidas

- La caché en memoria de la sonda no tiene límite ni desalojo: una partida o
  gauntlet largos que visiten muchos sub-grafos `(s, kazan_blanco)`
  distintos los mantiene todos cargados durante la vida del `Searcher`. A la
  escala actual (Bestemshi `s <= 20`) no es un problema; revisar si esto
  cambia.
- El valor de tabla asume profundidad de búsqueda ilimitada, así que puede
  no coincidir con el resultado real de una partida que solo terminase por
  `max_plies` en vez de por umbral/atsyrau/tablero vacío (un ciclo sin
  escape forzada se anota `0` por convención, D4, pero un corte por
  `max_plies` reparte la partida a cada lado según su propio kazan) — un
  caso astronómicamente improbable en la práctica para un `max_plies` en
  cientos y una capa cubierta tan pequeña, pero que este módulo no
  comprueba.

## Qué queda fuera de este documento

- El generador por punto fijo (ADR 0014 D4) y `bins/tk-tbgen`: Paso 3 del
  plan.
- `bins/tk-tools tablebase-stats` (medir antes de generar, ADR 0014 D6):
  Paso 2 del plan.
- El formato de fichero y `solve_layer` con `TuzdikKey` no trivial para
  Kozdatu y el juego completo: ADR 0014 D2 ya lo diseña y
  `canonical_index.rs` ya lo implementa para *medir* (`tablebase-stats`),
  pero el layout de fichero de tres niveles y la generalización de
  `solve_layer` para generar de verdad esas capas no están implementados —
  trabajo futuro explícito, ver `docs/plans/fase-3.md` §Cierre.

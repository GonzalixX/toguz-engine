# Resultados de rendimiento de `tk-core`

Registro histórico de las mediciones de `benches/movegen.rs`, `benches/eval.rs`, `benches/search.rs` y
`benches/mcts.rs`. Cada entrada
anota máquina, compilador y commit medido; sin esos tres datos las cifras no
son comparables entre sí.

Cómo reproducir:

```
cargo bench --workspace          # todas las mediciones
cargo bench -p tk-benches --bench movegen -- make_unmake   # solo el criterio 7
```

Criterion es monohilo a propósito: el criterio 7 del brief se mide **por
núcleo**. El corpus de posiciones se genera con semilla fija (`SEED` en
`movegen.rs`), así que dos ejecuciones en máquinas distintas miden exactamente
las mismas posiciones.

---

## 2026-09-13 — línea base de la Fase 0

| Dato | Valor |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 núcleos / 16 hilos, 3,80 GHz nominal) |
| Sistema | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc`, LLVM 22.1.8 |
| Perfil | `bench` (hereda `release`: `lto = "thin"`, `codegen-units = 1`; el perfil `profiling` añade `debug = 1`) |
| Criterion | 0.5.1, 100 muestras, 3 s de calentamiento, ~5 s de medición por bench |
| Commit de `tk-core` medido | `27fa69d` (`fix(core): atsyrau adjudication outside make_move…`) |
| Estado del árbol | limpio salvo `crates/tk-core/src/notation.rs` (trabajo en curso de otro agente, fuera del camino caliente) |

Los intervalos son los que da criterion (bootstrap al 95 %). Se descartó una
primera ejecución cuyos intervalos eran del ±8 % por contención con otro
proceso en la misma máquina; las dos ejecuciones limpias posteriores coinciden
dentro del 1 % y son las que se recogen aquí.

### Corpus de posiciones

64 posiciones por reglamento y fase, obtenidas jugando partidas aleatorias con
semilla fija desde `Position::initial` y quedándose con la posición alcanzada
en una semijugada concreta (las partidas que terminan antes se descartan). Las
semijugadas se eligieron a partir de la longitud observada de las partidas
aleatorias (mediana 119 semijugadas en kazakh, 71 en kozdatu, 57 en bestemshi):

| Reglamento | apertura | medio juego | final | Jugadas legales en el corpus |
| --- | --- | --- | --- | --- |
| kazakh (9×9, 162 piedras) | ply 4 | ply 40 | ply 100 | 538 / 498 / 402 |
| kozdatu (7×7, 98 piedras) | ply 4 | ply 30 | ply 70 | 400 / 376 / 267 |
| bestemshi (5×5, 50 piedras) | ply 4 | ply 20 | ply 45 | 279 / 265 / 222 |

La apertura se muestrea en la semijugada 4 y no en la 0 porque la posición
inicial es una sola posición; el caso "desde la posición inicial" lo cubre el
macro-benchmark `perft`. `kyrgyz` no se mide aparte: hoy es idéntica a
`kazakh` salvo `capture_leaves_one`, que sigue en `false` (Q6).

### `make_move` + `unmake_move` — criterio 7 del brief

Rendimiento en **jugadas por segundo y por núcleo**. Cada nodo se copia una
vez y sobre esa copia se juegan y se deshacen todas sus jugadas legales, que es
exactamente el bucle interior de una búsqueda.

| Reglamento / fase | Tiempo por nodo (media) | Jugadas/s (media) | IC 95 % | ns por jugada |
| --- | --- | --- | --- | --- |
| kazakh / apertura | 11,838 µs | **45,45 M** | 45,25 – 45,59 M | 22,0 |
| kazakh / medio juego | 9,2290 µs | **53,96 M** | 53,88 – 54,03 M | 18,5 |
| kazakh / final | 5,8638 µs | **68,56 M** | 68,42 – 68,67 M | 14,6 |
| kozdatu / apertura | 7,6573 µs | 52,24 M | 52,05 – 52,39 M | 19,1 |
| kozdatu / medio juego | 6,0535 µs | 62,11 M | 61,74 – 62,38 M | 16,1 |
| kozdatu / final | 3,9102 µs | 68,28 M | 68,05 – 68,47 M | 14,6 |
| bestemshi / apertura | 4,5135 µs | 61,82 M | 61,62 – 61,96 M | 16,2 |
| bestemshi / medio juego | 3,7089 µs | 71,45 M | 71,35 – 71,55 M | 14,0 |
| bestemshi / final | 2,8273 µs | 78,52 M | 78,19 – 78,81 M | 12,7 |

**Cifra clave: 45,4 M make+unmake por segundo y por núcleo en el peor caso
medido (kazakh, apertura), 68,6 M en el mejor; ~54 M en el medio juego, que es
donde pasará el tiempo la búsqueda.** El objetivo del brief es > 20 M, así que
el criterio 7 se cumple con un margen de **2,3× en el peor caso y 2,7× en el
caso representativo**. Esto confirma los ~50 M que midió la revisión previa.

El coste por jugada baja según avanza la partida porque hay menos piedras en
el tablero y las siembras son más cortas: en la apertura el hoyo de origen
tiene 9 piedras (media vuelta al anillo de 18 hoyos) y en el final suele tener
2 o 3.

### `legal_moves`

Rendimiento en posiciones por segundo (una llamada por posición, reutilizando
la misma `MoveList`).

| Reglamento / fase | Tiempo por 64 posiciones | Posiciones/s (media) | IC 95 % | ns por posición |
| --- | --- | --- | --- | --- |
| kazakh / apertura | 577,59 ns | 110,81 M | 110,38 – 111,14 M | 9,03 |
| kazakh / medio juego | 565,56 ns | 113,16 M | 112,80 – 113,45 M | 8,84 |
| kazakh / final | 530,36 ns | 120,67 M | 119,77 – 121,42 M | 8,29 |
| kozdatu / apertura | 460,62 ns | 138,94 M | 138,34 – 139,37 M | 7,20 |
| kozdatu / medio juego | 457,36 ns | 139,93 M | 139,58 – 140,19 M | 7,15 |
| kozdatu / final | 419,57 ns | 152,54 M | 152,22 – 152,80 M | 6,56 |
| bestemshi / apertura | 367,54 ns | 174,13 M | 172,68 – 175,23 M | 5,74 |
| bestemshi / medio juego | 359,47 ns | 178,04 M | 177,64 – 178,39 M | 5,62 |
| bestemshi / final | 351,84 ns | 181,90 M | 181,11 – 182,42 M | 5,50 |

Generar las jugadas de un nodo cuesta ~9 ns en kazakh, menos de la mitad de lo
que cuesta una sola pareja make/unmake. Con `tuzdik_mandatory = true` (el
valor por defecto de los cuatro reglamentos) el bucle no simula ninguna
siembra; con tuzdik opcional (Q1) sería bastante más caro, porque cada hoyo
candidato exigiría un `sow_preview`.

### `compute_key` (recálculo completo de Zobrist)

| Reglamento / fase | Tiempo por 64 claves | Claves/s (media) | ns por clave |
| --- | --- | --- | --- |
| kazakh / apertura | 373,80 ns | 171,22 M | 5,84 |
| kazakh / medio juego | 377,19 ns | 169,68 M | 5,89 |
| kazakh / final | 378,97 ns | 168,88 M | 5,92 |
| kozdatu / apertura | 393,09 ns | 162,81 M | 6,14 |
| kozdatu / medio juego | 379,52 ns | 168,63 M | 5,93 |
| kozdatu / final | 375,11 ns | 170,62 M | 5,86 |
| bestemshi / apertura | 392,99 ns | 162,86 M | 6,14 |
| bestemshi / medio juego | 438,62 ns | 145,91 M | 6,85 |
| bestemshi / final | 388,27 ns | 164,83 M | 6,09 |

El recálculo completo cuesta ~5,9 ns y es independiente del reglamento, como
cabía esperar: `compute_key` recorre siempre los 18 hoyos de `MAX_PITS`, no
solo los activos. Comparado con los 14–22 ns de una jugada completa, **el
recálculo entero de la clave cuesta entre un 27 % y un 40 % de lo que cuesta
una jugada**. Esto es la confirmación cuantitativa de lo que anticipa el
ADR 0004: en este juego la actualización incremental no ahorra gran cosa
frente al recálculo, porque una siembra toca casi todo el tablero. Ver la
optimización candidata C3.

### `perft(6)` desde la posición inicial kazakh — macro-benchmark

| Métrica | Valor |
| --- | --- |
| Tiempo | 2,0385 ms (IC 95 %: 2,0315 – 2,0466 ms) |
| Nodos del árbol | 409 114 (= 1 + 9 + 73 + 613 + 5 199 + 43 184 + 360 035) |
| **Nodos/s** | **200,7 M** (IC 95 %: 199,9 – 201,4 M) |
| Hojas/s | 176,6 M |
| make/unmake realmente ejecutados | 49 078 → **24,1 M/s de extremo a extremo** |
| `legal_moves` ejecutados | 49 079 |

`perft` corta en profundidad 1 y devuelve `moves.len()` sin jugar las hojas,
por eso los 409 114 nodos del árbol se enumeran con solo 49 078 parejas
make/unmake.

Este número es el importante para calibrar expectativas: **de extremo a
extremo, con recursión, detección de terminal, generación de jugadas y sin un
corpus caliente en L1, salen 24,1 M make/unmake por segundo, frente a los
45–69 M del microbenchmark.** El microbenchmark es optimista en un factor ~2
porque sus 64 posiciones y las filas de la tabla Zobrist que tocan caben
cómodamente en caché. Aun así, la cifra realista sigue por encima del objetivo
de 20 M.

Reparto aproximado del tiempo de `perft(6)`, con los costes unitarios medidos
arriba:

| Componente | Llamadas | Coste unitario | Tiempo | % |
| --- | --- | --- | --- | --- |
| `make_move` + `unmake_move` | 49 078 | ~22 ns | ~1,08 ms | ~53 % |
| `legal_moves` | 49 079 | ~9,0 ns | ~0,44 ms | ~22 % |
| Resto (recursión, `is_terminal`, `MoveList::new`, fallos de caché) | — | — | ~0,52 ms | ~25 % |

---

## Arena (Fase 1)

Medida con `tk-arena-cli`, no con `criterion` (es un macro-benchmark de todo
el sistema árbitro + agentes + escritura de resultados, no un camino
caliente de `tk-core`). Misma máquina y toolchain que la línea base de
arriba, 16 hilos lógicos, binario `--release`.

| Dato | Valor |
| --- | --- |
| Comando | `./target/release/tk-arena-cli match --agent random --agent random --pairs 5000 --seed 3 --threads 8` |
| Partidas | 5000 pares = 10.000 partidas, reglamento kazakh, `tc=depth=1`, aperturas aleatorias de 4 semijugadas |
| Hilos | 8 |
| Tiempo de juego (solo partidas) | 0,047 s → **≈ 212.000 partidas/s** |
| Tiempo de proceso completo (incluye escribir ~15 MB de TKN) | 0,37 s |
| Pico de memoria (10.000 partidas) | 168 MB |
| Pico de memoria (100.000 partidas, misma configuración) | 963 MB |
| Bloqueos observados | Ninguno |

Cumple el criterio de aceptación 2 del brief (Fase 1): 10.000 partidas
rápidas sin fugas de memoria ni bloqueos.

**Nota sobre retención en memoria:** el pico de memoria crece
aproximadamente lineal con el número de partidas (~10 KB por
`GameRecord`), porque `tk-arena::tournament` acumula todos los
`GameRecord` de la ejecución en memoria hasta el final, para escribir de
una vez el JSON y el TKN combinados (`report::to_json`/`to_tkn`). No es una
fuga — la memoria se libera al terminar el proceso y es proporcional al
número de partidas, no creciente sin límite dentro de una misma partida —,
pero para tiradas masivas (cientos de miles o millones de partidas, propias
de la Fase 5, entrenamiento) hará falta escribir las partidas en streaming
en lugar de acumularlas. Queda anotado como pendiente, no se ha tocado el
código de `tk-arena` en este cierre.

## Optimizaciones candidatas

Ninguna se ha aplicado. El criterio 7 ya se supera por 2,3× en el peor caso
medido y por 1,2× en la medida realista de `perft`, y el `tk-core` de la
Fase 0 lo está tocando otro agente; tocar el camino caliente ahora solo añade
riesgo de regresión de corrección sin ninguna necesidad. Se dejan aquí
documentadas con su evidencia para cuando la Fase 2 (búsqueda) las pida.

### C1 — `MoveList::new()` inicializa 18 bytes por nodo

`MoveList::new()` construye `[Move::NONE; MAX_PITS]`, es decir, escribe 18
bytes que `legal_moves` va a sobrescribir parcialmente y que nadie lee más
allá de `len`. `tk_core::perft::perft` y `perft_stats` crean una `MoveList`
nueva en cada nodo interno.

- **Evidencia:** en `perft(6)` hay ~49 000 nodos internos; 18 bytes de `memset`
  por nodo son ~0,9 MB de escrituras redundantes. Entra dentro del ~25 % de
  "resto" de la tabla de arriba. LLVM elimina parte de la inicialización
  cuando `legal_moves` está en línea, pero no toda.
- **Ganancia estimada:** 1–3 % en `perft`. Inapreciable en el microbenchmark,
  que reutiliza una sola `MoveList`.
- **Arreglo sin `unsafe`:** no hace falta tocar `MoveList`. Basta con que el
  llamador reutilice una `MoveList` por nivel de profundidad (`legal_moves` ya
  hace `out.clear()` al entrar). La búsqueda de la Fase 2 tendrá de todos
  modos un buffer de jugadas por ply, así que **esto se arregla solo** cuando
  exista la búsqueda; en `perft` se arreglaría pasando un `&mut [MoveList]`
  por la recursión, a costa de ensuciar una API que hoy es legible.
- **¿Merece la pena ahora?** No.

### C2 — `MoveList::push` usa `assert!` en vez de `debug_assert!`

`push` comprueba `assert!((self.len as usize) < Self::CAPACITY)` en cada
jugada generada, es decir 8–9 veces por nodo en kazakh, con su rama de pánico
en el camino caliente.

- **Evidencia:** `legal_moves` cuesta 9,0 ns por posición (≈1,07 ns por jugada
  generada) para un bucle que solo lee un `u8`, compara y escribe un `u8`.
  Hay margen, pero es poco margen absoluto: `legal_moves` es el 22 % del
  tiempo de `perft`.
- **Cuidado:** cambiarlo a `debug_assert!` a secas probablemente **no** mejore
  nada. Hoy el `assert!` es justo lo que le demuestra a LLVM que
  `self.moves[self.len as usize]` está dentro de rango; al quitarlo, el
  indexado recupera su propia comprobación de límites y su propia rama de
  pánico. La forma que sí elimina las dos es escribir por
  `self.moves.get_mut(self.len as usize)` y tratar el `None` como
  `debug_assert` fallido, o mantener `len` como un tipo que el compilador sepa
  acotado.
- **Ganancia estimada:** ≤ 2 % sobre `legal_moves`, ≤ 0,5 % sobre `perft`.
  Podría ser 0 o negativa si se hace de la forma ingenua.
- **¿Merece la pena ahora?** No. Si se hace alguna vez, con medición antes y
  después, no "porque un `assert!` en el camino caliente se ve mal".

### C3 — Clave Zobrist: recalcular al final en vez de incrementalmente

`make_move` mantiene la clave incrementalmente: cada `set_pit` hace dos
lecturas de `ZOBRIST.pit[i]` y dos XOR. Una siembra de una vuelta completa
toca los 18 hoyos, o sea ~36 lecturas dispersas, más kazanes, tuzdik y turno.

- **Evidencia:** `compute_key` recorre el tablero entero en 5,9 ns (18 + 4
  lecturas dispersas), mientras que una jugada completa cuesta 14–22 ns.
  Para siembras largas (medio juego y final, que es donde más nodos hay) el
  camino incremental hace **más** trabajo de tabla que un recálculo entero.
  Para siembras cortas (1–3 piedras) hace mucho menos.
- **Ganancia estimada:** entre −5 % y +10 % según la fase; la variante
  interesante no es "siempre recalcular" sino "recalcular cuando
  `touched == ring`", que es cuando el incremental pierde. Estimación
  optimista: 5 % en el medio juego. Hay que medirlo, no razonarlo.
- **Coste:** se pierde la propiedad de "la clave nunca se desincroniza por
  construcción" que el ADR 0004 valora explícitamente, y habría dos caminos
  de actualización de clave que mantener sincronizados. No cambia el valor de
  ninguna clave, así que no rompe formatos en disco.
- **¿Merece la pena ahora?** No. Revisar en la Fase 2, cuando la tabla de
  transposición dé una razón real para mirar el coste de la clave.

### C4 — Tamaño de las tablas Zobrist frente a la caché L1

Las tablas ocupan `18 × 163 + 2 × 163 + 2 × 10 + 1 = 3 281` valores de 64
bits = **26,2 KB**. La L1d de un núcleo Zen 4 es de 32 KB, así que las tablas
por sí solas son el 82 % de la L1d.

- **Evidencia:** en el microbenchmark, las 18 filas que toca `compute_key`
  están calientes y cada lectura dispersa sale a ~0,33 ns, o sea, todas
  aciertan en L1. Esa es precisamente la razón de que el microbenchmark dé
  45–69 M/s y `perft` solo 24,1 M/s: en cuanto el árbol de búsqueda mete
  presión de caché, las tablas dejan de estar todas residentes. Cada fila de
  hoyo mide 163 × 8 = 1 304 B, así que dos hoyos consecutivos nunca comparten
  línea de caché: una siembra de vuelta completa toca ~36 líneas distintas,
  ~2,3 KB.
- **Opción:** el propio ADR 0004 la contempla: reducir el rango de cantidades
  hasheadas (p. ej. `0..=63` plegando por módulo) llevaría la tabla de hoyos
  de 23,5 KB a 9,2 KB (total ~11,9 KB, un 2,2× menos), a costa de colisiones
  entre posiciones que difieren en múltiplos de 64 piedras en un hoyo.
- **Ganancia estimada:** 5–15 % en un contexto de búsqueda real (no se vería
  en el microbenchmark, que ya acierta siempre en L1). Es la candidata con
  más recorrido de las cuatro, y también la de mayor coste: cambia el valor de
  todas las claves, y el ADR 0004 declara la semilla y el orden de las tablas
  parte del formato de los ficheros en disco.
- **¿Merece la pena ahora?** No, y menos aún antes de tener una búsqueda que
  permita medir el efecto. En la Fase 2, con la tabla de transposición
  compitiendo por la caché, es lo primero que hay que volver a medir.

### C5 — `has_legal_move` en cada `make_move`

Tras cada jugada, `make_move` comprueba el umbral de victoria y, si no se ha
alcanzado, llama a `has_legal_move` para detectar el atsyrau: hasta 9 lecturas
más un `tuzdik_index`, en una jugada que cuesta 14–22 ns en total.

- **Evidencia:** indirecta. No está aislado en ningún bench; entra en el coste
  por jugada de la tabla del criterio 7.
- **Opción:** mantener en `Position` un contador de piedras por fila, o un
  bitset de hoyos no vacíos, y consultarlo en O(1).
- **Ganancia estimada:** 5–8 % sobre `make_move`, pero **requiere ADR**:
  cambia la representación de `Position` (ADR 0003) y el contenido de `Undo`,
  y añade estado redundante que hay que mantener sincronizado en cada
  `set_pit`, lo que se come parte de la ganancia.
- **¿Merece la pena ahora?** No.

## Recomendación

**No aplicar ninguna optimización ahora.** El criterio 7 se cumple con 45,4 M
make+unmake por segundo y por núcleo en el peor caso medido (2,3× el objetivo
de 20 M) y con 24,1 M en la medida realista de extremo a extremo de `perft`;
las cinco candidatas suman, siendo optimistas, un 15–25 % y tres de ellas
(C3, C4, C5) tocan invariantes que el ADR 0004 o el ADR 0003 declaran
estables.

**Posponer a la Fase 2**, y en este orden: C4 (tablas Zobrist frente a la
caché) es la única con ganancia de dos cifras y solo se puede medir de verdad
cuando la tabla de transposición compita por la L1; C3 y C5 se reevalúan
entonces con el perfil de la búsqueda delante; C1 desaparece sola en cuanto la
búsqueda tenga un buffer de jugadas por ply; C2 es ruido.

---

## Búsqueda (Fase 2)

Medida con `benches/search.rs` (criterion) y, para los experimentos A/B,
con un arnés externo que ejecuta las mismas diez posiciones y toma el mejor
de 30 tiempos (profundidad 7) o de 3 (profundidad 9). Criterio de
aceptación 4 del brief: **> 2 M nodos/s por núcleo** en el juego completo.

| Dato | Valor |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (mismo equipo que la línea base de la Fase 0) |
| Sistema | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Perfil | `bench` (hereda `release`: `lto = "thin"`, `codegen-units = 1`) |
| Fecha | 2026-09-13 |
| Commit medido | `7f26d9c` + este paso (Paso 4 de `docs/plans/fase-2.md`) |
| Comando | `cargo bench -p tk-benches --bench search` |
| Búsqueda | `Searcher::new(Weights::default(), Options { hash_mb: 16, ..Default })`, `Budget::depth(7)`, monohilo, `new_game()` antes de cada medición (tabla, killers e historial limpios, así cada repetición recorre el mismo árbol) |

### Corpus

Diez posiciones kazakh: la inicial y nueve muestreadas de partidas
aleatorias con semilla fija (`SEED = 0x7047_557A_0000_0003`) en las
semijugadas 10, 20, …, 90. El bench imprime el TK-FEN de cada una.

### Nodos por segundo a profundidad 7 — criterio 4

Sin cambios en el camino caliente (ver §Experimentos): "antes" y "después"
son la misma búsqueda; la segunda columna de tiempo es la segunda ejecución
de criterion y da la escala del ruido (±10 % en búsquedas de 1–3 ms).

| Posición | Nodos | Tiempo (1.ª ejec.) | Tiempo (2.ª ejec.) | M nodos/s (mediana criterion) |
| --- | --- | --- | --- | --- |
| ply000 (inicial) | 25 325 | 3,25 ms | 3,09 ms | 7,8 – 8,2 |
| ply010 | 9 515 | 1,22 ms | 1,11 ms | 7,8 – 8,6 |
| ply020 | 15 109 | 1,74 ms | 1,63 ms | 8,7 – 9,2 |
| ply030 | 9 206 | 1,03 ms | 1,04 ms | 8,9 |
| ply040 | 637 | 58,6 µs | 57,7 µs | 10,9 – 11,0 |
| ply050 | 12 342 | 1,39 ms | 1,32 ms | 8,9 – 9,3 |
| ply060 | 4 470 | 470 µs | 470 µs | 9,5 |
| ply070 | 4 593 | 469 µs | 377 µs | 9,8 – 12,2 |
| ply080 | 6 048 | 588 µs | 579 µs | 10,3 – 10,5 |
| ply090 | 5 943 | 578 µs | 499 µs | 10,3 – 11,9 |
| **Total (arnés, mejor de 30)** | **93 188** | **8,6 ms** | | **≈ 10,8** |

A profundidad 9 (592 057 nodos en total) el arnés da 57–66 ms según el
estado de la máquina, es decir **8,9 – 10,3 M nodos/s**. La cifra baja
al crecer la profundidad porque la tabla de transposición de 16 MB deja
de caber en caché (ver TT en §Experimentos).

**El criterio 4 se cumple con 4–5× de margen**: la peor posición del
corpus pasa de 7,8 M nodos/s. Ninguna optimización era necesaria para el
objetivo y, según el método del brief §8, no se ha aplicado ninguna que no
midiera mejora.

### Componentes de ordenación — posición inicial, profundidad 8

**Registro histórico.** `killers` y `static_order`/`static_order_min_depth`
se midieron aquí y en el Paso 5 (ver `experiments/ELO.md`), pero desde los
commits `a3e662f` y `384276f` **se eliminaron del código**, no solo se
desactivaron: no existen ni el campo ni las opciones `killers`/
`static_order`/`static_min_depth` en `AgentSpec` ni en
`crates/tk-search::Options`. Esta sección (y la siguiente, "Umbral de la
previsualización estática") se conserva como registro de por qué se
eliminaron, ya señalado en el addendum del ADR 0011 ("Estado vigente de la
ordenación"); no describen opciones vigentes.

Lo que importa es el **tiempo a profundidad fija**, no los nodos/s: una
heurística que ahorra nodos pero cuesta más de lo que ahorra pierde.
Una sola posición: son indicios para el SPRT del Paso 5, no conclusiones.

| Variante | Nodos | Tiempo (mediana criterion) | Nodos/s |
| --- | --- | --- | --- |
| Todo activado (defecto) | 74 428 | 8,9 – 10,3 ms | 5,7 – 8,4 M |
| `static_order_min_depth: 3` | 64 621 | 6,8 ms | 6,5 – 9,5 M |
| `static_order_min_depth: 4` | 69 414 | 7,2 ms | 6,8 – 9,6 M |
| `static_order: false` | 71 139 | 6,3 – 7,5 ms | 8,4 – 11,3 M |
| `killers: false` | 57 453 | 7,3 – 7,8 ms | 7,4 – 8,5 M |
| `history: false` | 64 691 | 7,8 – 8,7 ms | 7,4 – 8,3 M |
| `tt_move: false` | 104 704 | 13,9 – 16,1 ms | 6,5 – 7,5 M |

Lecturas: (1) la jugada de la TT es el único componente claramente
rentable (+40 % nodos y +60 % tiempo sin ella); (2) en esta posición los
killers y el historial **aumentan** los nodos a profundidad fija, a
comprobar por SPRT antes de tocarlos (plan §Paso 5, "los que no aporten
se eliminan"); (3) la previsualización estática a profundidad 2 cuesta más
de lo que ahorra, ver el experimento siguiente.

### Umbral de la previsualización estática (`static_order_min_depth`)

`order_moves` juega cada hijo con `make_move` para medir la ganancia
estática. Contadores temporales a profundidad 7 sobre el corpus:
**91 528 `make/unmake` de previsualización frente a 92 739 reales**: la
ordenación duplica el coste de `make_move` (≈ 2 ms de los 8,6 ms, un 23 %).
Nodos interiores: 29 928, de ellos 18 201 a profundidad restante 1 (sin
previsualización) y 11 727 a profundidad ≥ 2 (7,8 previsualizaciones
de media).

Arnés, 10 posiciones, tiempo total a profundidad fija (misma ventana de
medición, ejecuciones consecutivas):

| `static_order_min_depth` | Nodos prof. 7 | Tiempo prof. 7 | Nodos prof. 9 | Tiempo prof. 9 |
| --- | --- | --- | --- | --- |
| 2 (defecto, comportamiento previo) | 93 188 | 8,7 ms | 592 057 | 64 – 66 ms |
| 3 | 98 164 | 7,8 ms | 608 913 | 57 – 59 ms |
| 4 | 96 943 | 7,1 ms | 584 332 | 52 ms |
| `static_order: false` | 101 990 | 7,2 ms | 617 979 | 48,6 ms |

Con umbral 4 se buscan **menos nodos en menos tiempo** que con el
umbral 2 a profundidad 9; sin previsualización el tiempo es el menor con
un 4 % más de nodos. Como cambia el árbol (y por tanto potencialmente la
jugada), **no se cambia el valor por defecto**: queda como opción
`Options::static_order_min_depth` (parámetro `static_min_depth` de
`AgentSpec` para `ab`) y se mide por SPRT a nodos fijos en el Paso 5 junto
con killers e historial. Candidatos: `static_min_depth=4` y
`static_order=0`.

### Experimentos que conservan el árbol (todos revertidos)

Cada uno con `report.nodes` idéntico (93 188 / 592 057) y A/B intercalado
con binarios separados. Regla: sin mejora medible, se revierte.

| Cambio | Prof. 7 (base → cambio) | Prof. 9 (base → cambio) | Decisión |
| --- | --- | --- | --- |
| TT de 1 MB en vez de 16 MB (solo diagnóstico: mide el coste de los fallos de caché) | 8,6 → 8,3 ms | 69 → 58 ms (−15 %) | No aplicable (16 MB es el tamaño del bench; una TT pequeña pierde entradas en búsquedas largas). Cuantifica el techo de un *prefetch*. |
| "Prefetch" seguro: cargar el cubo de la TT del hijo durante la previsualización, resultado descartado con `black_box` | 8,7 → 9,0 ms | 69 → 76–80 ms (**peor**) | Revertido. `black_box` obliga a completar la carga: bloquea en vez de anticipar. Un `_mm_prefetch` real exige `unsafe`, ver §Propuestas. |
| Reutilizar las posiciones hijas calculadas en la previsualización en vez de repetir `make_move` en el bucle principal | 8,7 → 8,6 ms | 64 → 64 ms | Revertido: dentro del ruido. Las dos matrices de 18 `Position` (≈ 1,2 KB) que hay que inicializar por nodo interior se comen el ahorro; evitarlo requeriría `MaybeUninit` (`unsafe`). |
| Ordenación por inserción en tándem (claves + jugadas) sin la matriz de índices | 8,3 → 8,1 ms | 57,3 → 58,4 ms | Revertido: dentro del ruido (±3 %). Una primera medida daba −11 % pero era deriva de la máquina: la base repetida bajó igual. |

Descartados por razonamiento sin llegar a probar (coste estimado < 1 %):
`Instant::now()` cada 1 024 nodos (≈ 90 llamadas en 93 k nodos);
`update_pv` (solo al mejorar alfa, copia ≤ 128 bytes); `MoveList` devuelta
por valor (19 bytes); doble recorrido `is_terminal` + `legal_moves` (el
`has_legal_move` de `is_terminal` sale en la primera casilla no vacía);
`evaluate` (≈ 22 ns, dos pasadas de 9 casillas ya ajustadas, ≈ 1,4 ms de
los 8,6 ms, inherente al número de hojas).

### Atribución aproximada del tiempo (profundidad 7, 8,6 ms, 93 188 nodos)

| Concepto | Cuenta | Coste unitario (§Fase 0) | Total | % |
| --- | --- | --- | --- | --- |
| `make_move` + `unmake_move` reales | 92 739 | ≈ 22 ns | ≈ 2,0 ms | 23 % |
| `make_move` + `unmake_move` de previsualización | 91 528 | ≈ 22 ns | ≈ 2,0 ms | 23 % |
| `evaluate` en hojas | 64 734 | ≈ 22 ns | ≈ 1,4 ms | 17 % |
| TT: 36 099 sondeos + ≈ 30 k almacenados, mayoría con fallo de caché | — | — | ≈ 1 ms | 12 % |
| `legal_moves` | 29 928 | ≈ 9 ns | ≈ 0,3 ms | 3 % |
| Resto: recursión, `is_terminal`, ordenación, estadísticas | — | — | ≈ 2 ms | 22 % |

### Propuestas que necesitan decisión del coordinador

1. **`_mm_prefetch` del cubo de la TT del hijo** desde `order_moves`
   (donde ya se tiene la clave del hijo). Requiere `unsafe` en `tk-search`
   (hoy `#![forbid(unsafe_code)]`). Techo medido: −15 % de tiempo a
   profundidad 9 (diferencia TT 1 MB / 16 MB); la ganancia real será menor.
   No se ha medido directamente porque exige quitar el `forbid`.
2. **`Position::capture_preview(rs, m) -> (ganancia, crea_tuzdik)`** en
   `tk-core`: aritmética pura sobre `sow_preview` + `tuzdik_created_by` +
   piedras que caen en tuzdiks + barrido de atsyrau, sin mutar. Eliminaría
   los 91 k `make/unmake` de previsualización (≈ 23 % del tiempo) con el
   mismo árbol. Es API pública nueva de `tk-core` y duplica parte de la
   lógica de `make_move` (riesgo de divergencia: habría que verificarla
   contra `make_move` en todas las posiciones del corpus). Solo tiene
   sentido si el SPRT del Paso 5 confirma que la ordenación estática aporta
   fuerza; si `static_order=0` gana, sobra.

**Nota (2026-09-14):** el SPRT del Paso 5 (`docs/adr/0011-busqueda-pvs-tt-ordenacion.md`,
addendum 2026-09-14; cifras en `experiments/ELO.md`) cerró en contra de la
ordenación estática por ganancia (`static_order=0` y `static_min_depth=4`
ganan Elo frente a tenerla siempre activa) y sin evidencia a favor de los
killers; ambos mecanismos se eliminaron del código (commits `384276f` y
`a3e662f`). La propuesta 2 de más arriba (`capture_preview` en `tk-core`
para acelerar la previsualización estática) ya no aplica: no queda
previsualización estática que acelerar. La propuesta 1 (`_mm_prefetch` del
cubo de la TT del hijo "desde `order_moves`, donde ya se tiene la clave del
hijo") también queda obsoleta en ese punto de apoyo: `order_moves` ya no
calcula la clave del hijo (no hay previsualización), así que el prefetch
tendría que buscar otro sitio desde el que anticipar la clave. Las medidas
de esta sección (tablas de nodos/tiempo por componente) siguen siendo
datos históricos válidos de por qué se llegó a esa decisión; no se
reescriben.

---

## NNUE (Fase 4, Paso 6) — recálculo completo frente a actualización incremental

`[DECISIÓN A MEDIR]` del brief, con la metodología que fija el ADR 0015 D5:
dos medidas, no una. (a) microbenchmark de una evaluación aislada
(`benches/nnue.rs`, nuevo) y (b) nodos por segundo de una búsqueda real con
la red cargada (`benches/search_nnue.rs`, nuevo). La variante ganadora es la
que dé más nodos por segundo en (b); un empate dentro de ±5 % se resuelve a
favor de la más simple (recálculo completo).

| Dato | Valor |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (mismo equipo que las secciones anteriores) |
| Sistema | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Perfil | `bench` (hereda `release`: `lto = "thin"`, `codegen-units = 1`) |
| Fecha | 2026-09-16 |
| Commit medido | `a862c08` (Paso 5 cerrado) + los dos benchmarks nuevos |
| Comandos | `cargo bench -p tk-benches --bench nnue`, `--bench search_nnue`, `--bench eval` |
| Red | `experiments/nets/kazakh/nnue-v1.safetensors` (juego completo, `input_len = 237`, `hidden = 512,32,32`), con `Ruleset::kazakh()` |
| Implementación medida | `tk_nnue::quant::QuantizedNetwork`, recálculo completo en cada hoja; **no existe ninguna versión incremental**, la comparación de (a) y (b) es contra `tk_eval::evaluate` y contra el techo analítico de la incremental (más abajo) |

Las tres medidas de esta sección se tomaron en la misma sesión y son
comparables entre sí. **No** lo son contra la línea base de la Fase 0: en
esta sesión `evaluate` da ≈ 43 ns por llamada frente a los ≈ 22 ns
registrados en 2026-09-13, sin ningún cambio en `tk-eval` — deriva del
estado de la máquina (portátil, gestión térmica), el mismo efecto ya
anotado en §Búsqueda. Todas las razones de esta sección se calculan con
cifras de la misma sesión.

### (a) Una evaluación aislada — `benches/nnue.rs`

Mismo corpus que `benches/eval.rs` (256 posiciones por fase, partidas
aleatorias con semilla fija, `SEED = 0x7047_557A_0000_0004`), mismo
`Throughput::Elements`. Tiempo por llamada = tiempo del grupo / 256.

| Fase | `evaluate` (clásica) | `encode` (NNUE) | NNUE completa | NNUE / clásica |
| --- | --- | --- | --- | --- |
| `opening` (ply 4) | 42,9 ns | 130,6 ns | **87,0 µs** (11,50 K eval/s) | 2 029× |
| `midgame` (ply 40) | 46,4 ns | 119,2 ns | **90,1 µs** (11,10 K eval/s) | 1 941× |
| `endgame` (ply 100) | 48,0 ns | 114,4 ns | **84,5 µs** (11,84 K eval/s) | 1 761× |

La codificación de entrada es el 0,13 – 0,15 % del coste: **todo** el tiempo
está en el paso hacia delante. La red hace 121 344 + 16 384 + 1 024 + 32 =
**138 784 multiplicaciones-acumulaciones** por evaluación, luego 87 µs son
0,63 ns por MAC, es decir ≈ 2,4 ciclos a 3,8 GHz: aritmética escalar, sin
vectorizar (ver §Propuesta al coordinador).

### Cuánto invalida una jugada (el dato que decide D5)

`benches/nnue.rs` imprime, sobre todas las jugadas legales del corpus,
cuántos hoyos cambian de contenido y cuántas de las 237 entradas de la red
cambian de valor:

| Fase | Jugadas | Hoyos que cambian (media / máx. de 18) | Entradas que cambian (media / máx. de 237) |
| --- | --- | --- | --- |
| `opening` | 2 129 | 8,7 / 13 | 44,2 / 59 (18,6 %) |
| `midgame` | 1 970 | 5,1 / 18 | 59,9 / 77 (25,3 %) |
| `endgame` | 1 655 | 2,8 / 17 | 57,8 / 78 (24,4 %) |

El aviso del brief se confirma: una siembra llega a tocar los 18 hoyos, y
aun en el caso medio invalida ≈ 23 % del vector de entrada (frente al ~1 %
típico del ajedrez). Techo analítico de una actualización incremental
perfecta, sin coste de mantenimiento: ahorraría el 77 % de `fc1` y nada de
`fc2..fc4`, es decir 0,228 × 121 344 + 17 440 = 45 106 MAC, el **32,5 %** del
trabajo actual → **3,1× como máximo**. Sobre los 20 K nodos/s de (b) eso
daría ≈ 62 K nodos/s, todavía dos órdenes de magnitud por debajo de la
búsqueda clásica.

### (b) Búsqueda real — `benches/search_nnue.rs`

Mismo corpus y protocolo que el grupo `search` de `benches/search.rs` (la
posición inicial más nueve posiciones de partidas con semilla fija en las
semijugadas 10…90, `new_game()` antes de cada medición, TT de 16 MB,
monohilo). Profundidad **5**, no 7: con la hoja NNUE a 87 µs, la posición
inicial a profundidad 7 no baja de varios minutos por repetición y el
benchmark deja de ser ejecutable en la práctica; a profundidad 5 cada
repetición está por debajo del segundo y el árbol sigue siendo real (TT,
ordenación y profundización iterativa activas). Los dos motores **no
recorren el mismo árbol** (distinta evaluación → distintos cortes), por eso
se comparan nodos por segundo y se anota el número de nodos al lado.

| Posición | `classic` tiempo | nodos | Mnodos/s | `nnue` tiempo | nodos | Knodos/s | clásica / NNUE |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ply000` | 613,1 µs | 4 688 | 7,65 | 234,9 ms | 4 479 | 19,07 | 401× |
| `ply010` | 247,8 µs | 2 083 | 8,40 | 135,4 ms | 2 662 | 19,66 | 427× |
| `ply020` | 455,5 µs | 3 592 | 7,89 | 220,4 ms | 4 338 | 19,69 | 401× |
| `ply030` | 198,9 µs | 1 797 | 9,04 | 76,4 ms | 1 513 | 19,81 | 456× |
| `ply040` | 23,5 µs | 166 | 7,05 | 4,29 ms | 166 | 38,70 | 182× |
| `ply050` | 170,1 µs | 1 425 | 8,38 | 171,5 ms | 3 565 | 20,79 | 403× |
| `ply060` | 131,8 µs | 1 190 | 9,03 | 54,7 ms | 1 142 | 20,89 | 432× |
| `ply070` | 269,5 µs | 2 563 | 9,51 | 104,9 ms | 2 041 | 19,46 | 489× |
| `ply080` | 153,6 µs | 1 547 | 10,07 | 77,1 ms | 1 768 | 22,95 | 439× |
| `ply090` | 149,7 µs | 1 396 | 9,33 | 145,5 ms | 2 903 | 19,95 | 468× |
| **Mediana** | — | — | **8,72** | — | — | **19,88** | **437×** |

(`ply040` es un árbol de 166 nodos, casi todo raíz y TT; su razón no es
representativa.)

Contra el criterio 4 del brief (**> 2 M nodos/s por núcleo**): la búsqueda
clásica lo cumple con holgura (7,0 – 10,1 M nodos/s a profundidad 5);
la búsqueda con NNUE da **0,020 M nodos/s**, unas **100 veces por debajo del
objetivo** y **437 veces por debajo de la clásica** en la misma máquina, el
mismo corpus y la misma profundidad.

### Decisión (ADR 0015 D5)

**No se implementa actualización incremental.** Las dos medidas coinciden y
el margen no está ni cerca del ±5 % del criterio de desempate:

1. La incremental no puede ganar aquí. Su techo medido es 3,1× (arriba), y
   ese techo supone coste cero de mantenimiento del acumulador, que además
   habría que llevar en `make_move`/`unmake_move` de todos los nodos, no
   solo de las hojas. Añadiría una segunda ruta de código completa, con su
   riesgo de desincronización, para quedarse igualmente a dos órdenes de
   magnitud de la búsqueda clásica. Es exactamente lo que anticipaba el
   brief con "una siembra modifica hasta 18 hoyos", ahora con número:
   **23 % del vector de entrada invalidado por jugada**.
2. El problema real no es *recálculo vs. incremental*, es el coste absoluto
   del paso hacia delante: 0,63 ns por MAC, ≈ 2,4 ciclos, sin vectorizar.
   Ahí hay un factor potencial mucho mayor que 3,1× y no exige una segunda
   ruta de código (ver la propuesta de más abajo).

### Propuesta al coordinador (fuera del alcance del Paso 6)

Con 0,020 M nodos/s, el SPRT del Paso 7 con presupuestos de tiempo reales
(`movetime=100`) daría a `ab-nnue` unos 2 000 nodos por jugada frente a
≈ 10⁶ de `ab-classic`: la comparación mediría la lentitud de la
implementación, no la calidad de la red. Antes del Paso 7 conviene decidir
qué hacer con `crates/tk-nnue/src/quant.rs` (no tocado en este paso, por
especificación de la tarea). El diagnóstico medido apunta a
`Layer::accumulate`:

```rust
let mut acc = i64::from(self.biases[j]);
for (&xi, &wi) in input.iter().zip(row.iter()) {
    acc += i64::from(xi) * i64::from(wi);
}
```

acumula en `i64` a partir de entradas `i16`, lo que impide que LLVM emita
`pmaddwd` (`i16 × i16 → i32`, 8 MAC por instrucción con AVX2) y obliga a la
expansión escalar a 64 bits; además cada capa asigna un `Vec` nuevo por
llamada (cuatro asignaciones por evaluación). Un acumulador `i32` con
*buffers* reutilizados debería permitir la autovectorización sin `unsafe` y
sin cambiar ninguna API pública. Techo teórico por anchura de registro:
8 – 16 MAC por ciclo frente a los ≈ 0,42 actuales; incluso una décima parte
de eso deja la evaluación NNUE en el rango de los pocos microsegundos y el
Paso 7 pasa a ser viable. Requiere decidir dos cosas: (i) que se acepta
tocar la cuantización ya validada contra PyTorch en el Paso 4 (el test de
correspondencia debe seguir pasando con la misma tolerancia; con 237
entradas acotadas a `QSCALE = 256` el peor caso absoluto de un acumulador
`i32` es 237 × 256 × 32 767 = 1,99 × 10⁹ frente a `i32::MAX` = 2,15 × 10⁹,
margen estrecho que hay que acotar con los pesos reales, no suponer), y (ii) si además se recorta la
arquitectura (512 neuronas ocultas sobre 237 entradas es lo que domina el
coste: `fc1` son el 87 % de los MAC).

## NNUE (Fase 4) — acumulador `i32` y activaciones en la pila

Ejecución de la propuesta anterior, aprobada por el coordinador tras acotar
el caso peor con los pesos reales (`experiments/nets/kazakh/nnue-v1.pt`):
`237 × 256 × 268 ≈ 7,8 × 10⁷`, **27,6× por debajo** de `i32::MAX`, no el
`1,99 × 10⁹` del caso absoluto. Dos cambios en
`crates/tk-nnue/src/quant.rs`, ninguna API pública tocada, ningún `unsafe`,
ninguna actualización incremental (D5 sigue cerrado: recálculo completo):

1. `Layer::accumulate`/`forward_clipped_relu` acumulan en `i32` (antes
   `i64`), con `+`/`*` normales. Los `debug-assertions`/`overflow-checks`
   que este workspace deja activos en `dev`/`test` son la red de seguridad:
   un desbordamiento haría panicar `cargo test`, así que el camino caliente
   no lleva `checked_`/`saturating_`. La división de reescalado sigue en
   `i64` (una por neurona, no es el cuello de botella).
2. `QuantizedNetwork::evaluate` usa arrays de tamaño fijo en la pila
   (`[i16; 237]`, `[i16; 512]`, `[i16; 32]`, `[i16; 32]`, `[i32; 1]`) y las
   capas escriben en el *buffer* del llamador: **cero asignaciones** por
   hoja, frente a los cuatro `Vec` por evaluación de antes.

| Dato | Valor |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (mismo equipo que las secciones anteriores) |
| Sistema | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Perfil | `bench` (hereda `release`: `lto = "thin"`, `codegen-units = 1`), sin `target-cpu` (línea base `x86-64`, es decir SSE2) |
| Fecha | 2026-09-16 |
| Comandos | `cargo bench -p tk-benches --bench nnue`, `--bench search_nnue` |
| Red y corpus | los mismos de la sección anterior (`kazakh/nnue-v1`, `Ruleset::kazakh()`, profundidad 5 en la búsqueda) |

**El «antes» de esta sección se volvió a medir en esta misma sesión**, no se
copió de la anterior: la máquina ha derivado (`evaluate` de `tk-eval` y
`encode`, código intacto, salen ≈ 10 % más rápidos que hace unas horas).
Todas las cifras de más abajo son antes/después de la misma sesión, y donde
la deriva puede inflar el factor se da además la razón frente a la búsqueda
clásica medida en el mismo instante, que es inmune a ella.

### (a) Una evaluación aislada — `benches/nnue.rs`

Tiempo por evaluación = tiempo del grupo / 256 posiciones.

| Fase | Antes | Después | Factor | eval/s antes → después |
| --- | --- | --- | --- | --- |
| `opening` | 79,9 µs | **23,7 µs** | 3,37× | 12,5 K/s → **42,2 K/s** |
| `midgame` | 80,5 µs | **24,1 µs** | 3,35× | 12,4 K/s → **41,6 K/s** |
| `endgame` | 80,0 µs | **24,0 µs** | 3,34× | 12,5 K/s → **41,7 K/s** |

Control de deriva: el grupo `nnue_encode` (código no tocado) bajó un 8 – 13 %
entre las dos ejecuciones, así que la mejora atribuible al cambio es
≈ **3,0×**, no 3,37×. En MAC: 138 784 MAC / 23,7 µs = 5,85 G MAC/s,
≈ **1,54 MAC por ciclo** a 3,8 GHz frente a los 0,42 de antes.

### (b) Búsqueda real — `benches/search_nnue.rs`

Misma metodología, mismo corpus y misma profundidad 5 que la sección
anterior. El número de nodos de cada posición es idéntico antes y después
(el cambio es exacto, no altera ninguna evaluación), así que aquí la razón
de tiempos y la de nodos/s coinciden.

| Posición | nodos | `nnue` antes | `nnue` después | Knodos/s antes → después | Factor |
| --- | --- | --- | --- | --- | --- |
| `ply000` | 4 479 | 231,0 ms | 72,5 ms | 19,4 → **61,8** | 3,18× |
| `ply010` | 2 662 | 131,7 ms | 42,2 ms | 20,2 → **63,0** | 3,12× |
| `ply020` | 4 338 | 216,0 ms | 56,6 ms | 20,1 → **76,7** | 3,82× |
| `ply030` | 1 513 | 74,1 ms | 24,0 ms | 20,4 → **63,1** | 3,09× |
| `ply040` | 166 | 4,18 ms | 1,10 ms | 39,7 → **150,5** | 3,79× |
| `ply050` | 3 565 | 167,5 ms | 45,0 ms | 21,3 → **79,2** | 3,72× |
| `ply060` | 1 142 | 54,4 ms | 16,9 ms | 21,0 → **67,6** | 3,22× |
| `ply070` | 2 041 | 100,7 ms | 33,9 ms | 20,3 → **60,2** | 2,97× |
| `ply080` | 1 768 | 76,6 ms | 18,6 ms | 23,1 → **94,9** | 4,11× |
| `ply090` | 2 903 | 137,6 ms | 34,6 ms | 21,1 → **83,8** | 3,97× |
| **Mediana** | — | — | — | 20,7 → **72,2** | **3,49×** |

La cifra inmune a la deriva es la razón contra la búsqueda clásica del mismo
instante (mediana sobre las diez posiciones):

| | Antes | Después |
| --- | --- | --- |
| `classic` (mediana) | 8,98 M nodos/s | 10,0 M nodos/s |
| `nnue` (mediana) | 0,0207 M nodos/s | **0,0722 M nodos/s** |
| `classic` / `nnue` | **433×** | **145×** |

Es decir: **3,0× de mejora real**, de 433× a 145× más lenta que la
evaluación clásica. El criterio 4 del brief (> 2 M nodos/s) sigue sin
cumplirse con NNUE por un factor de 28 (cumplirlo con una red no es el
objetivo; ningún motor NNUE lo hace frente a su propia evaluación manual),
pero 72 K nodos/s en vez de 21 K sí cambia el orden de magnitud de lo que
`ab-nnue` ve en un `movetime=100`: ≈ 7 200 nodos por jugada en vez de
≈ 2 000.

### Corrección: sin cambios

`cargo test -p tk-nnue --test correspondence` sigue dando **exactamente**
`MAE = 0.1751 stones, max error = 1.1759 stones (case 205)`, bit a bit lo
mismo que con el acumulador `i64`, como tenía que ser: la aritmética entera
es exacta y el margen frente a `i32::MAX` es de 27×. El resto del workspace
(perft incluido) sigue en verde, y la búsqueda con NNUE recorre los mismos
nodos en las diez posiciones del corpus, lo que confirma que ninguna
evaluación cambió de valor.

### Experimento revertido

**Acumulación por carriles en `Layer::dot`.** Sospechando que LLVM no
vectorizaba bien un bucle de longitud desconocida, se probó la forma
canónica de ayudarle: `chunks_exact(16)` con 16 acumuladores `i32`
independientes y suma final de los carriles, más un bucle de resto.
Resultado: 6,18 / 6,33 / 6,47 ms (opening/midgame/endgame) frente a
6,07 / 6,16 / 6,14 ms del bucle simple, es decir entre un 2 % y un 5 % **peor**.
Revertido. LLVM ya está sacando del bucle limpio todo lo que el conjunto de
instrucciones permite.

### Lo que queda sobre la mesa (decisión del coordinador)

El techo no lo pone ya el código, lo pone el **conjunto de instrucciones
que se le permite usar al compilador**: el workspace no fija `target-cpu`,
así que se compila para `x86-64` genérico, es decir SSE2 (128 bits, sin
AVX2 ni VNNI). Medición de control, solo informativa, sin tocar ninguna
configuración del repositorio (`RUSTFLAGS="-C target-cpu=native"` y un
`CARGO_TARGET_DIR` aparte):

| Fase | Hoy (`x86-64` genérico) | Con `target-cpu=native` | Factor extra |
| --- | --- | --- | --- |
| `opening` | 23,7 µs | **10,8 µs** | 2,19× |
| `midgame` | 24,1 µs | **11,5 µs** | 2,10× |
| `endgame` | 24,0 µs | **14,0 µs** | 1,72× |

Con AVX2 la misma hoja costaría ≈ 11 µs, lo que dejaría la búsqueda NNUE
en torno a 150 K nodos/s y la razón contra la clásica en ≈ 70×: otro 2×
gratis, sin `unsafe` y sin tocar una línea de código, a cambio de un binario
que ya no arranca en una máquina sin AVX2 (decisión de portabilidad y de CI,
no de rendimiento; requeriría ADR). Las otras dos palancas siguen siendo
las de la sección anterior y ambas son más caras: SIMD manual con `unsafe`
y detección en tiempo de ejecución, o recortar la arquitectura (`fc1` es el
87 % de los MAC, y 512 neuronas ocultas sobre 237 entradas es mucha red para
este juego).

---

## 2026-09-20 — `search_gumbel` bajo presupuesto de tiempo: `NODE_CAPACITY_CAP` no frena nada

| Dato | Valor |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 núcleos / 16 hilos, 3,80 GHz nominal) |
| Sistema | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Perfil | `bench` (hereda `release`) |
| Criterion | 0.5.1, muestreo **plano**, 10 muestras de una búsqueda por punto (más una de calentamiento) |
| Red | `experiments/nets/kazakh/az-p7-gen6.onnx` (la campeona), `ort` con su configuración por defecto |
| Reglamento | `kazakh` |
| Commit medido | `fc5c3eb` (`docs(roadmap): corrige el mecanismo que explicaria el 32 % de nodos`) |
| Estado de la máquina | sin ningún `tk-*`, `cargo`, `rustc`, `python` ni `uv` ajeno corriendo, comprobado antes de cada tanda |

Motivo: `docs/roadmap.md` (ítem 1.2, "loose end") anotó que el mismo agente con
la misma red rendía 134 962 contra 104 541 nodos/s según el gestor de reloj, y
propuso como candidato `time_budget_capacity_hint`, que satura en
`NODE_CAPACITY_CAP` por encima de 1,11 s de presupuesto. Esta entrada mide esa
hipótesis. **Resultado: falsa.** Lo que sí explica la cifra está en el punto 5.

Benchmark nuevo: grupo `mcts_gumbel_time_budget` en `benches/mcts.rs`, el
primero que mide simulaciones por segundo de `search_gumbel` (hasta ahora no
había ninguno; el hueco lo pedía el propio ítem 1.2). Para medir la red de
verdad, `tk-benches` pasa a depender de `tk-net` y `tk-agents` en
`dev-dependencies`: dónde muerde el tope depende del coste real por
simulación, y un bucle de espera calibrado no puede situar ese umbral.

### 1. Curva base, con el tope actual (2 000 000)

Simulaciones por segundo, una búsqueda por muestra, 11 búsquedas por punto:

| Posición | 0,25 s | 0,5 s | 1,0 s | 1,5 s | 2,0 s | 3,0 s | 4,0 s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 53 651 | 42 276 | 42 202 | 42 060 | 42 012 | 41 688 | 41 685 |
| `ply040` | 42 764 | 42 193 | 40 612 | 42 254 | 42 306 | 41 875 | 41 785 |
| `ply090` | 42 974 | 42 817 | 42 925 | 41 509 | 42 492 | 41 188 | 41 387 |
| `ply130` | 12 036 779 | 14 053 030 | 14 191 301 | 13 953 213 | 15 217 627 | 15 105 164 | 15 735 147 |

**No hay rodilla, ni en 1,11 s ni en ningún otro sitio.** Las tres posiciones
del régimen "una simulación es una llamada a la red" son planas dentro del 3 %
entre 0,25 s y 4 s, y el número de simulaciones es lineal en el presupuesto
(`startpos`: 42 318 / 63 251 / 84 264 / 125 358 / 167 130 a 1 / 1,5 / 2 / 3 / 4 s).
El 53 651 de la primera celda es el único valor alto de la tabla y es el primer
punto que ejecuta el binario, con la CPU todavía fría.

### 2. Instrumentación del arena: 0 realojos en 231 búsquedas

Parche temporal en `search_gumbel_resumable` (retirado al terminar), tras la
última ronda y antes de construir el informe: imprime `capacity_hint`,
`nodes.len()` y `nodes.capacity()`. Sobre las 231 búsquedas de una curva
completa:

| `capacity_hint` | Búsquedas | `len` media | `len` máxima | Ocupación pico | Realojos |
| --- | --- | --- | --- | --- | --- |
| 450 000 (0,25 s) | 33 | 92 814 | 106 759 | 23,7 % | **0** |
| 900 000 (0,5 s) | 33 | 188 658 | 209 095 | 23,2 % | **0** |
| 1 800 000 (1,0 s) | 33 | 364 419 | 416 998 | 23,2 % | **0** |
| 2 000 000 (1,11 s o más, saturado) | 132 | 944 729 | **1 571 398** | 78,6 % | **0** |

`nodes.capacity()` coincidió con `capacity_hint` en las 231 búsquedas: el
`Vec` no creció **ni una sola vez**. La razón es aritmética: se miden 7,13
nodos por simulación, así que el arena llega a 2 000 000 de nodos a las 280 641
simulaciones, es decir, a unos **6,7 s** de presupuesto al ritmo medido
(unos 5,6 s al ritmo de 50 k/s de una máquina fría). El presupuesto individual
más grande del experimento que levantó la sospecha era de 3,3 s: el tope no
llegaba ni a tocarse.

### 3. La misma curva con el tope subido a 32 000 000

Comparación intercalada con dos binarios separados (`2M`, `32M`) ejecutados en
orden `2M, 32M, 2M, 32M` para que la deriva térmica afecte por igual a ambos.
Media de las dos rondas, simulaciones por segundo:

| Punto | Tope 2 M (antes) | Tope 32 M (después) | Diferencia |
| --- | --- | --- | --- |
| `startpos` 1,0 s (control: mismo `hint` en ambos) | 44 674 | 44 957 | +0,6 % |
| `startpos` 2,0 s | 41 484 | 41 625 | +0,3 % |
| `startpos` 3,0 s | 41 296 | 41 659 | +0,9 % |
| `startpos` 4,0 s | 41 218 | 41 577 | +0,9 % |
| `ply090` 1,0 s (control) | 42 018 | 42 115 | +0,2 % |
| `ply090` 2,0 s | 41 692 | 42 331 | +1,5 % |
| `ply090` 3,0 s | 41 793 | 42 585 | +1,9 % |
| `ply090` 4,0 s | 42 072 | 42 299 | +0,5 % |

Todas las diferencias son menores que la dispersión del **mismo** binario entre
sus dos rondas (hasta 3,7 %: `ply090` 3,0 s con tope 2 M dio 41 038 y 42 547).
Y los dos puntos de control a 1,0 s, donde `time_budget_capacity_hint` devuelve
1 800 000 en ambas compilaciones y el código ejecutado es idéntico, se mueven lo
mismo que el resto: eso es exactamente la magnitud del ruido. **Subir el tope no
cambia nada, porque no había nada que arreglar.**

### 4. Aviso de método: la máquina deriva un 20 % entre tandas

Una primera curva completa, con la máquina fría, dio 49 800–53 900 sim/s en las
posiciones ligadas a la red; una hora de carga sostenida después, el mismo
binario en los mismos puntos daba 40 600–45 300. La deriva (en torno al 20 %) es
mucho mayor que cualquier efecto que se estuviera buscando, y es la razón de que
la comparación de tope se haya hecho intercalada y no como "curva A, luego curva
B". Una primera ejecución de la curva con tope 32 M, medida sin intercalar,
parecía mostrar una caída del 17 % que resultó ser esto: la caída afectaba
también a puntos (`ply090` a 0,25 s) donde las dos compilaciones generan el
mismo `capacity_hint` y ejecutan el mismo código. Descartada.

### 5. Lo que sí explica el 32 %: el régimen terminal

La tasa de simulación de `search_gumbel` no depende del presupuesto, pero
depende brutalmente de la posición, y no por el factor de ramificación:

| Posición | Piedras en juego | Simulaciones/s a 1 s | Nodos en el arena |
| --- | --- | --- | --- |
| `startpos` | 162 | 42 202 | unos 390 000 |
| `ply090` | 30 | 42 925 | unos 390 000 |
| `ply110` | 25 | 44 221 | unos 390 000 |
| `ply150` | 20 | 333 849 | 210 000 |
| `ply130` | 31 | **14 191 301** | **70 342** |

Tres órdenes de magnitud. El mecanismo es que una simulación que termina en un
nodo ya expandido y terminal **no llama a la red**: cuesta un descenso por el
árbol y nada más. En `ply130` el árbol se satura en 70 342 nodos y deja de
crecer: a 4 s la búsqueda declara 62 963 527 simulaciones sobre un árbol que
lleva segundos congelado en esos mismos 70 342 nodos.

Con eso, la anomalía del roadmap se cierra sin necesidad de ningún fallo:

- El torneo (`2026-09-19_roadmap-1.6-paso0_adaptive-vs-trivial-clock60000.json`)
  declara 9 372 067 176 simulaciones en 6 778,23 s de reloj, es decir
  **1,383 M simulaciones/s** de máquina. Medido aquí con 12 búsquedas `az`
  concurrentes (lo que hace `--threads 12`), esta máquina da 18 900–23 900
  sim/s por búsqueda, es decir **unos 260 000 sim/s agregados**: 5,3 veces
  menos. En el régimen ligado a la red esa cifra del torneo es imposible.
- Es alcanzable, y de sobra, mezclando semijugadas del régimen terminal. La
  media de nodos por semijugada de una partida está **dominada por completo**
  por un puñado de finales saturados a 10^5–10^7 sim/s; las semijugadas de
  apertura y medio juego, a 4·10^4, no pesan nada en ella.
- Los dos gestores reparten su tiempo de forma distinta entre esos regímenes
  (A: 2100 a 975 ms, factor 2,2; B: 3300 a 600 ms, factor 5,5). B vuelca su
  tiempo en la apertura cara y estrangula el final barato; A hace lo contrario.
  Mismo tiempo total, recuentos de simulaciones muy distintos. El 32 % no es
  rendimiento: es composición de la media.

Consecuencia de método, más importante que el número: **"nodos/s" agregado
sobre una partida no es una métrica de rendimiento de este motor** y no debería
usarse para comparar dos configuraciones. La métrica utilizable es la de esta
entrada: simulaciones por segundo a presupuesto fijo sobre posiciones fijas,
separando los regímenes.

### 6. Hallazgo colateral: `size_of::<Node>` son 232 B, no 104

`cargo test -p tk-search --release diag_single_simulation_latency -- --ignored`
imprime `size_of::<Node> = 232`. Los comentarios de `CHECK_EVERY` y de
`NODE_CAPACITY_CAP` en `crates/tk-search/src/mcts.rs` dicen 104 bytes por nodo y
derivan de ahí el "~208 MiB" con el que se justifica el valor del tope. La
reserva real en el caso saturado es de 2 000 000 × 232 = **442,5 MiB por
búsqueda**, no 208; con `--threads 12` son 5,3 GiB de reserva simultánea (solo
se tocan las páginas que se escriben: el pico real observado son 1 571 398 nodos
= 348 MiB). Subir el tope a 32 M, como se probó aquí, pediría 7,1 GiB por
búsqueda a 4 s. No es un fallo de comportamiento, pero sí una cifra equivocada
justo en el sitio donde se decide cuánta memoria reservar.

### Veredicto

El tope **no** explica la diferencia del 32 %, y la explicación sí está medida:
es la mezcla de regímenes dentro de la media por partida. `NODE_CAPACITY_CAP` se
deja en 2 000 000 tal cual estaba. No hay nada que optimizar aquí.

---

## 2026-09-20 — inferencia por lotes en `search_gumbel` (ítem 1.2): 2,0–2,2× en el régimen ligado a la red

| Dato | Valor |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 núcleos / 16 hilos, 3,80 GHz nominal) |
| Sistema | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Perfil | `bench` (hereda `release`) |
| Criterion | 0.5.1, muestreo **plano**, 10 muestras de una búsqueda por punto (más una de calentamiento) |
| Red | `experiments/nets/kazakh/az-p7-gen6.onnx` (la campeona), fijada con `TK_BENCH_NET` para que las dos revisiones lean el mismo fichero |
| Reglamento | `kazakh` |
| Commit «después» | `4f7f6eb` (`perf(search): inferencia por lotes en search_gumbel (item 1.2)`) |
| Commit «antes» | `4ea62ac`, el inmediatamente anterior, compilado en un `git worktree` aparte |
| Estado de la máquina | sin ningún `cargo`, `rustc`, `tk-*`, `python` ni `uv` ajeno corriendo (comprobado con `tasklist` antes de empezar; los únicos procesos de desarrollo eran dos `node.exe` de la CLI, en reposo) |

Ésta es la medición «antes y después» que pide `docs/plans/search-speed.md`
§4.4 para cerrar el ítem 1.2. El benchmark es el grupo
`mcts_gumbel_time_budget` de `benches/mcts.rs`, el de la entrada anterior, sin
tocar: el único cambio que `4f7f6eb` hizo en ese fichero fue añadir
`evaluate_batch` a `NetworkLikeEvaluator`, que pertenece al grupo
`mcts_clock_overshoot`, así que **las dos revisiones ejecutan exactamente el
mismo benchmark**.

Método: dos curvas completas **intercaladas** en orden `antes, después, antes,
después` (la deriva térmica del 20 % documentada en la entrada anterior obliga a
esto), más una tercera ronda de control en orden **invertido** (`después,
antes`) sobre `startpos` y `ply130`, porque el orden fijo pone siempre al
«después» en segundo lugar y eso lo penalizaría sistemáticamente.

### 1. Curva completa, simulaciones por segundo

Media de las dos rondas intercaladas; entre paréntesis, las dos rondas
individuales de `startpos`, para que se vea la dispersión.

**Régimen ligado a la red** (una simulación = una llamada a la red):

| Posición | Presupuesto | Antes | Después | Factor |
| --- | --- | --- | --- | --- |
| `startpos` | 0,25 s | 54 128 (54 006 / 54 251) | 107 754 (107 163 / 108 346) | **1,99×** |
| `startpos` | 0,5 s | 42 630 (42 187 / 43 074) | 90 132 (89 651 / 90 614) | **2,11×** |
| `startpos` | 1,0 s | 42 188 (41 745 / 42 631) | 88 761 (88 183 / 89 339) | **2,10×** |
| `startpos` | 1,5 s | 41 984 (41 955 / 42 012) | 84 644 (84 237 / 85 050) | **2,02×** |
| `startpos` | 2,0 s | 42 030 (41 730 / 42 331) | 86 640 (86 071 / 87 209) | **2,06×** |
| `startpos` | 3,0 s | 41 716 (41 647 / 41 785) | 83 810 (83 662 / 83 959) | **2,01×** |
| `startpos` | 4,0 s | 41 730 (41 717 / 41 743) | 83 251 (82 609 / 83 893) | **1,99×** |
| `ply040` | 0,25 s | 42 686 | 92 566 | **2,17×** |
| `ply040` | 0,5 s | 42 524 | 90 772 | **2,13×** |
| `ply040` | 1,0 s | 40 214 | 87 148 | **2,17×** |
| `ply040` | 1,5 s | 42 356 | 85 434 | **2,02×** |
| `ply040` | 2,0 s | 42 590 | 87 950 | **2,07×** |
| `ply040` | 3,0 s | 42 229 | 84 534 | **2,00×** |
| `ply040` | 4,0 s | 42 188 | 84 711 | **2,01×** |
| `ply090` | 0,25 s | 43 921 | 90 469 | **2,06×** |
| `ply090` | 0,5 s | 43 444 | 90 616 | **2,09×** |
| `ply090` | 1,0 s | 42 766 | 88 940 | **2,08×** |
| `ply090` | 1,5 s | 43 227 | 85 912 | **1,99×** |
| `ply090` | 2,0 s | 42 446 | 86 960 | **2,05×** |
| `ply090` | 3,0 s | 42 948 | 84 404 | **1,97×** |
| `ply090` | 4,0 s | 42 763 | 84 703 | **1,98×** |

**Régimen terminal** (la mayoría de las simulaciones caen en un nodo ya
expandido como terminal y no llaman a la red):

| Posición | Presupuesto | Antes | Después | Factor |
| --- | --- | --- | --- | --- |
| `ply130` | 0,25 s | 11 974 566 | 10 068 108 | 0,84× |
| `ply130` | 0,5 s | 14 115 732 | 11 467 404 | 0,81× |
| `ply130` | 1,0 s | 14 085 954 | 12 237 777 | 0,87× |
| `ply130` | 1,5 s | 13 993 244 | 11 920 110 | 0,85× |
| `ply130` | 2,0 s | 15 524 572 | 11 900 536 | 0,77× |
| `ply130` | 3,0 s | 15 115 566 | 12 644 476 | 0,84× |
| `ply130` | 4,0 s | 15 641 008 | 12 764 410 | 0,82× |

Las dos rondas del **mismo** binario coinciden dentro del 2 % en los 28 puntos:
esta vez la máquina no derivó, y la dispersión es un orden de magnitud menor que
el efecto medido en las tres primeras posiciones.

### 2. Control de orden invertido (`después` primero, `antes` después)

Sobre `startpos` y `ply130`, para descartar que el factor venga del orden:

| Posición | Presupuesto | Antes | Después | Factor |
| --- | --- | --- | --- | --- |
| `startpos` | 0,25 s | 52 424 | 109 961 | **2,10×** |
| `startpos` | 0,5 s | 42 515 | 91 509 | **2,15×** |
| `startpos` | 1,0 s | 42 482 | 90 431 | **2,13×** |
| `startpos` | 1,5 s | 42 335 | 85 154 | **2,01×** |
| `startpos` | 2,0 s | 42 344 | 87 701 | **2,07×** |
| `startpos` | 3,0 s | 42 121 | 84 183 | **2,00×** |
| `startpos` | 4,0 s | 41 612 | 84 684 | **2,04×** |
| `ply130` | 0,25 s | 14 554 001 | 9 923 112 | 0,68× |
| `ply130` | 0,5 s | 17 139 096 | 11 459 927 | 0,67× |
| `ply130` | 1,0 s | 17 170 132 | 12 291 497 | 0,72× |
| `ply130` | 1,5 s | 16 662 323 | 12 198 389 | 0,73× |
| `ply130` | 2,0 s | 18 352 457 | 11 972 424 | 0,65× |
| `ply130` | 3,0 s | 17 660 643 | 12 566 048 | 0,71× |
| `ply130` | 4,0 s | 18 349 960 | 12 628 368 | 0,69× |

El factor de `startpos` es el mismo con los dos órdenes (2,00–2,15× frente a
1,99–2,11×): **el efecto no es deriva térmica**. En `ply130` la revisión «antes»
sí se movió bastante entre tandas (14,1–15,6 M en las rondas intercaladas,
17,1–18,4 M en ésta), mientras que la «después» dio prácticamente el mismo
número en las tres tandas (9,9–12,8 M). El signo es el mismo en las tres, la
magnitud no: la pérdida en el régimen terminal está entre el 13 % y el 35 %.

### 3. Desglose por régimen: lo esperado y lo que no

- **Ligado a la red (`startpos`, `ply040`, `ply090`): 2,0–2,2×, en los 21
  puntos, en las tres tandas y con los dos órdenes.** Es donde el lote puede
  actuar, y actúa. La ganancia es plana en el presupuesto, igual que lo era la
  curva base: el lote ahorra coste fijo por llamada, y ese ahorro no depende de
  cuánto dure la búsqueda.
- **Terminal (`ply130`): no mejora, empeora.** Era la comprobación pedida —«si
  `ply130` mejora mucho, algo va mal»— y sale al revés: entre un 13 % y un 35 %
  **más lento**. No es un fallo de corrección, es coste añadido en el único
  régimen donde el lote no tiene nada que ahorrar (punto 4).

El factor de 2,0–2,2× en tiempo se queda, como estaba previsto, por debajo del
3,5× en *número de llamadas* que dan los tamaños de lote de `kazakh`
(`[9, 5, 3, 3, 2, 2, 2, 2]`, 28 simulaciones en 8 llamadas): una llamada de lote
9 cuesta más que una de lote 1, y lo único que se ahorra es el coste fijo.

### 4. De dónde sale la pérdida del régimen terminal

`MctsSearcher::run_batch` recoge los descensos antes de resolverlos, y para eso
construye un `Vec<Descent>` por lote (`size_of::<Descent>` = 96 B, medido con un
test temporal ya retirado). En el régimen ligado a la red eso es ruido frente a
una llamada a ONNX. En el terminal, una simulación cuesta un descenso por el
árbol y nada más —unos 65 ns a 15 M sim/s—, y entonces un `malloc`/`free` por
lote más mover 96 B por simulación al `Vec` y sacarlos de él sí pesa. Encaja con
la magnitud observada y con que los lotes de las rondas tardías sean de 2
simulaciones, donde el coste fijo del `Vec` se reparte entre menos trabajo útil.

Detalle que descarta la sospecha obvia: `NetworkEvaluator::evaluate_batch`
(`crates/tk-agents/src/net_eval.rs:193`) devuelve sin hacer nada cuando
`items.is_empty()`, y `run_batch` filtra las hojas terminales antes de llamar,
así que un lote todo-terminal **no** llega a ejecutar la red con un tensor
vacío.

**Por qué esto no se traduce en pérdida de fuerza:** en `ply130` el árbol se
satura en unos 70 000 nodos y deja de crecer (entrada anterior, punto 5); a 4 s
la búsqueda declara decenas de millones de simulaciones sobre un árbol congelado
desde hace segundos. Hacer 12,6 M sim/s en vez de 15,6 M es dar menos vueltas a
una búsqueda que ya convergió: la jugada elegida es la misma. Es tiempo de CPU
desperdiciado con el cambio y sin él.

### 5. Reparto inferencia/búsqueda de `tk-selfplay --stats`

Lo que pide explícitamente `docs/plans/search-speed.md` §4.4. Corrida corta,
intercalada igual que las curvas: 24 partidas, `--threads 1`, `--seed 7`,
`--simulations 32`, la red campeona, `kazakh`.

| Revisión | Ronda | Posiciones/s | Reparto inferencia / búsqueda | ns por hoja (medio) |
| --- | --- | --- | --- | --- |
| Antes (`4ea62ac`) | 1 | 2 082,3 | 96,9 % / 3,1 % | 17 341 |
| Antes (`4ea62ac`) | 2 | 2 144,0 | 96,8 % / 3,2 % | 16 820 |
| Después (`4f7f6eb`) | 1 | 3 753,4 | 93,4 % / 6,6 % | 9 250 |
| Después (`4f7f6eb`) | 2 | 3 904,9 | 93,3 % / 6,7 % | 8 876 |

(La revisión «antes» no imprimía todavía el reparto en dos mitades, solo el
porcentaje del evaluador de hojas; el complemento es el mismo número.)

Autojuego **1,81× más rápido** (2 113 → 3 829 posiciones/s de media). El coste
amortizado por hoja evaluada baja de unos 17,1 µs a unos 9,1 µs (1,89×), el
mismo factor 2 de las curvas. La inferencia sigue dominando, pero baja del
96,9 % al 93,3 %: el 3,1 % de «búsqueda» de antes son los mismos nanosegundos
absolutos que ahora son el 6,6 %, solo que sobre un total que se ha reducido a
la mitad. Confirma también que la corrección de revisión sobre
`TimedEvaluator::evaluate_batch` hacía falta y funciona: sin ella el autojuego
no habría visto nada de este cambio.

### 6. Comprobación de corrección de propina: los datasets salen idénticos bit a bit

Las cuatro corridas de `tk-selfplay` de arriba —dos de cada revisión— produjeron
el **mismo** fichero: 3 307 posiciones, 3 297 108 bytes y SHA-256
`6f8e3abe…78cd` las cuatro, con el mismo recuento de hojas evaluadas (88 511).
Con el evaluador de producción (determinista) el lote no cambia ni las partidas,
ni las posiciones, ni los objetivos de política: es la versión de extremo a
extremo, sobre 3 307 posiciones, de la igualdad que §4.4 pedía comprobar con un
test.

### Veredicto

**La ganancia justifica el cambio, y con holgura.** 2,0–2,2× de simulaciones por
segundo en apertura y medio juego —el régimen en el que se deciden las
partidas—, reproducido en tres tandas independientes y con los dos órdenes de
medición, y 1,81× en el autojuego, que es el cuello de botella del
entrenamiento. Es la mejora de rendimiento más grande registrada en este
fichero.

La regresión del 13–35 % en el régimen terminal es real y hay que anotarla, pero
no cambia el veredicto: cuesta simulaciones sobre un árbol que ya dejó de crecer
y que devuelve la misma jugada. No se toca nada por ella ahora.

Queda una optimización pequeña identificada y **no** aplicada, para que decida
el coordinador: `run_batch` podría sacar su `Vec<Descent>` de un pool del
`MctsSearcher`, exactamente como ya hace con `descent_path_pool` para las rutas
de descenso. Recuperaría buena parte de ese 13–35 % y no debería tocar ni la API
ni el resultado de la búsqueda. Es un cambio aparte, con su propia medición.

## 2026-09-20 — los hilos de ONNX Runtime: la configuración por defecto cuesta un 2,1× con 8–12 búsquedas concurrentes

| Dato | Valor |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 núcleos / 16 hilos, 3,80 GHz nominal) |
| Sistema | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Perfil | `release` |
| Arnés | `crates/tk-arena/examples/ort_thread_scaling.rs` (nuevo), presupuesto 500 ms, 3 repeticiones, mediana |
| Red | `experiments/nets/kazakh/az-p7-gen6.onnx` (la campeona) |
| Reglamento | `kazakh` |
| Commit | `04078c0` más el arnés y `PolicyValueNet::load_with_threads` |
| Estado de la máquina | se esperó a que terminara el match en curso; `tasklist` sin ningún `tk-*`, `cargo`, `rustc`, `python` ni `uv` durante toda la medición |

### La hipótesis

`PolicyValueNet::load` construye la sesión con `Session::builder()?.commit_from_file(path)?`,
**sin tocar ninguna opción de hilos**, así que valen los defaults de ONNX
Runtime: `intra_op_num_threads = 0` (un hilo de trabajo por núcleo físico **por
sesión**) y `session.intra_op.allow_spinning = 1` (esos hilos giran esperando
trabajo). Pero aquí hay **una sesión por agente y por partida**
(`tk_arena::tournament`), así que un torneo con `--threads 12` tiene ~12
sesiones, cada una convencida de que la máquina es suya, sobre 16 hilos
lógicos. Para GEMMs de 237×256 y 256×256 —microsegundos de trabajo real—
despertar y sincronizar ese pool puede costar más que la aritmética.

### Método

`ort_thread_scaling` lanza `K` `search_gumbel` concurrentes, **cada uno con su
propia sesión**, todos con el mismo presupuesto de reloj, y reporta
`simulaciones de todos / tiempo transcurrido`: una tasa agregada, comparable
entre filas con distinta `K`. Las sesiones se cargan y se calientan con una
inferencia *antes* de arrancar el cronómetro. Las configuraciones se miden
**intercaladas** (la repetición es el bucle exterior), por la deriva del 20 %
de esta máquina bajo carga sostenida.

El grupo `mcts_gumbel_time_budget` de `benches/mcts.rs` **no** puede responder
a esto: mide una búsqueda sola, y la contención entre sesiones sólo existe
cuando hay más de una. De ahí el arnés aparte.

### 1. La rejilla completa: simulaciones/segundo agregadas

Mediana de 3 repeticiones. Entre paréntesis, el factor frente a `default`.

| posición | K | `default` | `intra1` | `intra1-nospin` | `intra2` | `intra4` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `startpos` | 1 | 101 176 | 146 397 (1,45×) | 150 370 (1,49×) | 123 143 (1,22×) | 113 856 (1,13×) |
| `startpos` | 4 | 219 347 | 429 335 (1,96×) | 458 582 (2,09×) | 347 973 (1,59×) | 251 014 (1,14×) |
| `startpos` | 8 | 321 762 | 678 723 (2,11×) | 681 250 (2,12×) | 509 781 (1,58×) | 379 692 (1,18×) |
| `startpos` | 12 | 421 693 | 840 656 (1,99×) | 867 444 (2,06×) | 671 506 (1,59×) | 515 162 (1,22×) |
| `ply040` | 1 | 99 135 | 153 920 (1,55×) | 152 195 (1,54×) | 139 183 (1,40×) | 118 673 (1,20×) |
| `ply040` | 4 | 233 071 | 482 006 (2,07×) | 482 761 (2,07×) | 378 928 (1,63×) | 254 711 (1,09×) |
| `ply040` | 8 | 325 984 | 701 143 (2,15×) | 688 370 (2,11×) | 517 489 (1,59×) | 382 770 (1,17×) |
| `ply040` | 12 | 438 840 | 870 165 (1,98×) | 904 458 (2,06×) | 675 749 (1,54×) | 494 749 (1,13×) |
| `ply090` | 1 | 105 513 | 153 116 (1,45×) | 146 395 (1,39×) | 133 756 (1,27×) | 122 736 (1,16×) |
| `ply090` | 4 | 226 808 | 491 703 (2,17×) | 470 100 (2,07×) | 380 204 (1,68×) | 253 606 (1,12×) |
| `ply090` | 8 | 310 829 | 664 556 (2,14×) | 688 431 (2,21×) | 521 269 (1,68×) | 370 476 (1,19×) |
| `ply090` | 12 | 412 922 | 894 751 (2,17×) | 880 649 (2,13×) | 674 733 (1,63×) | 485 620 (1,18×) |
| `ply130` | 1 | 15 582 158 | 16 198 823 (1,04×) | 16 167 943 (1,04×) | 15 558 591 (1,00×) | 15 530 945 (1,00×) |
| `ply130` | 4 | 43 956 230 | 56 055 288 (1,28×) | 53 122 421 (1,21×) | 43 616 996 (0,99×) | 41 376 761 (0,94×) |
| `ply130` | 8 | 62 450 156 | 69 372 464 (1,11×) | 69 395 017 (1,11×) | 61 445 667 (0,98×) | 59 814 287 (0,96×) |
| `ply130` | 12 | 80 619 923 | 90 241 359 (1,12×) | 95 612 981 (1,19×) | 81 458 906 (1,01×) | 81 659 231 (1,01×) |

`ply130` está tres órdenes de magnitud por encima porque es el régimen
terminal: casi ninguna simulación llega a llamar a la red (entrada de este
mismo fichero de hoy, §5 de la entrada del lote). Que ahí la mejora caiga a
1,0–1,2× no es una anomalía, es la comprobación de que lo que se está midiendo
es tiempo de red.

### 2. El caso real (8–12 concurrentes): **2,1×**

En apertura y medio juego —el régimen en el que se deciden las partidas— y con
la concurrencia con la que se corren los experimentos, `intra_op_num_threads = 1`
da entre **1,98× y 2,17×** la tasa agregada de hoy. La ganancia ya está
completa con `K = 4` y se mantiene plana hasta 12; con `K = 1` es menor pero
sigue siendo real (1,45–1,55×).

Mirado al revés: hoy se está tirando **más de la mitad** del rendimiento de la
red en arrancar y sincronizar pools de hilos que no hacen falta.

### 3. Control de orden invertido, y de dónde sale la ganancia

El orden fijo pone siempre a `default` primero, así que se repitió la medición
con `intra1` en primer lugar, añadiendo una configuración que aísla el
mecanismo: `nospin` = los 16 hilos por sesión de siempre, pero sin *spinning*.

| posición | K | `intra1` | `nospin` | `default` |
| --- | ---: | ---: | ---: | ---: |
| `startpos` | 1 | 130 317 | 106 610 (0,82×) | 99 114 (0,76×) |
| `startpos` | 8 | 693 137 | 318 884 (0,46×) | 321 212 (0,46×) |
| `startpos` | 12 | 905 267 | 447 589 (0,49×) | 423 799 (0,47×) |
| `ply090` | 1 | 140 661 | 101 210 (0,72×) | 96 354 (0,69×) |
| `ply090` | 8 | 701 935 | 317 859 (0,45×) | 306 828 (0,44×) |
| `ply090` | 12 | 864 282 | 416 786 (0,48×) | 424 939 (0,49×) |

Dos cosas. La primera: con el orden invertido la relación se mantiene
(`intra1` ≈ 2,1× `default` con K = 8 y 12), así que no es un artefacto del
orden de medición.

La segunda es la que explica el fenómeno: **`nospin` por sí solo no gana
nada** (0,98–1,05× frente a `default`). El coste no está en que los hilos
giren, sino en que existan: lo que se paga es repartir una GEMM de 237×256
entre 16 hilos y volver a juntarlos, no el *busy-wait*. Coherente con que
`intra1` e `intra1-nospin` salgan iguales en toda la rejilla del §1 — con un
solo hilo no hay pool que gire y la opción de *spinning* es letra muerta.

### 4. La búsqueda no cambia de resultado

El arnés compara, para cada configuración y cada una de las cuatro posiciones,
una búsqueda de nodos fijos (256) contra la misma búsqueda con los defaults de
ONNX Runtime: jugada elegida, `best_value`, `root_value` y simulaciones. Las
16 combinaciones dan **el mismo resultado exacto**. Era la duda razonable
—cambiar el número de hilos puede cambiar el orden de reducción en coma
flotante— y no se materializa: MLAS particiona la GEMM por filas de salida, no
por `K`, así que cada elemento se suma en el mismo orden con 1 hilo que con 16.

### Veredicto

**La hipótesis es cierta, y es la mejora de rendimiento más barata que queda
en el proyecto**: dos líneas en el constructor de la sesión por 2,1× de
rendimiento agregado en el caso real.

El óptimo es `intra_op_num_threads = 1` **en toda la rejilla**, incluida
`K = 1`: no depende de la concurrencia, así que puede ser una constante y no
hace falta convertirlo en un parámetro de la API. `intra2` e `intra4` quedan
sistemáticamente por debajo, y el *spinning* es irrelevante.

Caveat honesto: esto se midió en una máquina de 8 núcleos físicos con la red
campeona (237×256, 256×256). Con una red bastante más grande, o en una máquina
con muchos más núcleos que sesiones simultáneas, el óptimo podría no ser 1; el
arnés queda en el árbol precisamente para poder rehacer la rejilla ese día.

Lo medido **no cambia ningún valor por defecto**: `PolicyValueNet::load` sigue
haciendo exactamente lo de siempre. La decisión de qué configuración se queda
es del coordinador.

## 2026-09-20 — la ronda descartada de `search_gumbel` (ítem 1.7): **28 % del presupuesto de media, hasta el 50 %**

| Dato | Valor |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 núcleos / 16 hilos, 3,80 GHz nominal) |
| Sistema | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Perfil | `release` |
| Arnés | `crates/tk-arena/examples/gumbel_round_waste.rs` (nuevo), 19 presupuestos de 100 a 4000 ms en pasos de √2, 5 repeticiones, mediana |
| Red | `experiments/nets/kazakh/az-p7-gen6.onnx` (la campeona), una sesión, `intra_op = 1` (el default de hoy) |
| Reglamento | `kazakh`, opciones Gumbel de `az` (`root_simulations = 32`, `m = 16`) |
| Commit | `8c24e91` más el arnés |
| Estado de la máquina | ver la nota de abajo: **había ocho `yes.exe` huérfanos comiéndose ocho núcleos**, se mataron antes de medir |

### Nota previa: la máquina no estaba libre, y las entradas de hoy lo notaron

Antes de medir aparecieron **ocho procesos `C:\Program Files\Git\usr\bin\yes.exe`**
arrancados el 19/09 a la 1:44:56, con ~65 000 segundos de CPU cada uno: un
generador de carga huérfano de alguna sesión anterior (sin redirección, sin
padre vivo), quemando ocho hilos lógicos de forma continua durante ~18 horas.
Se mataron; la carga de la máquina pasó de ~87 % a 3–18 %.

Consecuencia: **las dos entradas de hoy se midieron con media máquina ocupada**.
Su comprobación («`tasklist` sin ningún `tk-*`, `cargo`, `rustc`, `python` ni
`uv`») era cierta y aun así insuficiente, porque el intruso no estaba en esa
lista. El efecto se ve: una búsqueda sola en `startpos` daba 146 397 sims/s con
`intra1` en la entrada de los hilos de ONNX, y aquí da **150 000–184 000
sims/s**, un 1,15–1,25× más. Las *relaciones* de aquella entrada (`intra1` vs
`default`, antes vs después del lote) siguen siendo válidas —se midieron
intercaladas, bajo la misma carga— pero las **tasas absolutas de hoy están
subestimadas en torno a un 20 %** y habría que rehacerlas si alguien las usa
como referencia.

### La pregunta

`run_anytime_rounds` (`crates/tk-search/src/mcts.rs`) programa rondas cuyo
presupuesto de simulaciones **dobla**: 32, 64, 128, 256… Cuando el reloj corta
una ronda a medias y ya había una ronda completa antes, esa ronda se
**descarta entera** (ADR 0016, addendum «Paso 4 (corrección)»: una ronda a
medias tiene un reparto de *sequential halving* sesgado y puede voltear al
ganador injustamente). El árbol que construyó sobrevive, pero la respuesta que
se devuelve es la de la ronda anterior, y el árbol se tira al acabar la jugada,
porque `AzAgent::choose` arranca cada jugada con árbol y arena nuevos.

Como cada ronda cuesta tanto como todas las anteriores juntas, un presupuesto
que caiga en un punto cualquiera de esa escalera desperdicia una fracción no
trivial de la jugada. `docs/roadmap.md` §1.7 la situaba «en torno a un cuarto o
un tercio» **por aritmética, sin medir**. Esto lo mide.

### Método: cero instrumentación nueva en `tk-search`

No hizo falta tocar `GumbelReport` ni añadir contadores. La API pública ya
daba todo lo necesario: `MctsSearcher::search_gumbel_watched` invoca su
callback `on_progress` **exactamente una vez por ronda completada**, con el
recuento acumulado de simulaciones, y `GumbelReport::nodes` trae el total
*incluyendo* lo que alcanzara a correr la ronda descartada. Por tanto, para
una búsqueda:

- rondas completas = número de callbacks;
- simulaciones que llegaron a la respuesta = `nodes` del último callback;
- simulaciones descartadas = `report.nodes` − las anteriores.

**Comprobación de que la instrumentación mide lo que dice**: tras `r` rondas
completas el calendario predice `32·(2^r − 1)` simulaciones acumuladas. En
`startpos` a 1600 ms se midieron 12 rondas y 130 947 simulaciones conservadas,
frente a 32·(2¹²−1) = **131 040** predichas (0,07 % de diferencia). En `ply130`
a 4000 ms, 21 rondas y 67 108 686 conservadas frente a 32·(2²¹−1) =
**67 108 832**. El pequeño exceso es el `max(1, …)` que redondea hacia arriba el
tamaño de lote dentro de una ronda.

La rejilla es de 19 presupuestos en pasos de √2 y no de los 6 que pedía el
ítem: la fracción desperdiciada es casi **periódica en log2 del presupuesto**,
con periodo de una octava, y seis puntos separados por octavas no pueden
mostrar un periodo de una octava. Cada repetición usa una semilla Gumbel
distinta (`GUMBEL_SEED + rep`), así que el rango cubre tanto el temblor del
reloj como un sorteo de candidatos distinto.

### 1. Régimen ligado a la red: `startpos`, `ply040`, `ply090`

Mediana de 5 repeticiones. «Desc.» = simulaciones de la ronda descartada.

| presup. | rondas | `startpos` sims | desc. | **%** | `ply040` sims | desc. | **%** | `ply090` sims | desc. | **%** |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 ms | 9 | 17 339 | 1 143 | 6,6 | 18 473 | 2 889 | 15,1 | 17 601 | 2 443 | 13,0 |
| 141 ms | 9 | 26 198 | 9 921 | 37,9 | 25 787 | 9 510 | 36,9 | 23 526 | 7 220 | 30,7 |
| 200 ms | 10 | 34 107 | 1 638 | 4,8 | 36 465 | 4 581 | 12,3 | 35 598 | 4 172 | 11,3 |
| 250 ms | 10 | 45 683 | 13 025 | 28,5 | 46 348 | 13 690 | 29,5 | 45 014 | 12 328 | 27,4 |
| 283 ms | 10 | 51 456 | 18 798 | 36,5 | 52 227 | 19 569 | 37,5 | 49 334 | 16 648 | 33,7 |
| 400 ms | 11 | 68 615 | 3 537 | 5,1 | 70 352 | 4 932 | 7,0 | 68 108 | 3 255 | 4,7 |
| 500 ms | 11 | 84 020 | 18 600 | 22,1 | 89 025 | 23 605 | 26,5 | 88 748 | 23 300 | 26,3 |
| 566 ms | 11 | 99 686 | 34 266 | 34,4 | 102 191 | 36 771 | 36,0 | 98 524 | 33 076 | 33,6 |
| 707 ms | 11 | 120 371 | 54 951 | 45,7 | 121 249 | 55 829 | 46,0 | 120 722 | 55 274 | 45,8 |
| 800 ms | 12 | 132 648 | 1 701 | **1,3** | 132 540 | 3 510 | 2,6 | 133 496 | 4 977 | 3,7 |
| 1000 ms | 12 | 171 627 | 40 680 | 23,7 | 167 812 | 36 865 | 22,0 | 174 159 | 43 183 | 24,8 |
| 1131 ms | 12 | 189 207 | 58 260 | 30,8 | 196 613 | 65 666 | 33,4 | 194 315 | 63 339 | 32,6 |
| 1414 ms | 12 | 233 948 | 103 001 | 44,0 | 238 668 | 107 721 | 45,1 | 234 167 | 103 191 | 44,1 |
| 1600 ms | 12 | 258 120 | 127 173 | 49,3 | 257 918 | 126 971 | 49,2 | 260 301 | 129 325 | **49,7** |
| 2000 ms | 13 | 317 095 | 55 089 | 17,4 | 324 538 | 62 532 | 19,3 | 331 320 | 69 279 | 20,9 |
| 2263 ms | 13 | 367 995 | 105 989 | 28,8 | 363 170 | 101 164 | 27,9 | 370 122 | 108 081 | 29,2 |
| 2828 ms | 13 | 452 767 | 190 761 | 42,1 | 457 366 | 195 360 | 42,7 | 454 848 | 192 807 | 42,4 |
| 3200 ms | 13 | 492 297 | 230 291 | 46,8 | 497 277 | 235 271 | 47,3 | 501 856 | 239 815 | 47,8 |
| 4000 ms | 14 | 603 323 | 79 182 | 13,1 | 606 977 | 82 836 | 13,6 | 637 078 | 112 896 | 17,7 |

**Media sobre los 19 presupuestos: 27,3 % (`startpos`), 28,9 % (`ply040`),
28,4 % (`ply090`) — 28,2 % en conjunto. Rango: 1,3 % a 49,7 %.**

La teoría, para un presupuesto distribuido log-uniformemente, predice
`1 − 1/(2·ln 2) = 27,87 %`. Lo medido cae encima. La aritmética del roadmap era
correcta.

### 2. La periodicidad: es un diente de sierra en log2, no una constante

Mirando la columna `startpos`, el dibujo es inequívoco:

```
 800 ms →  1,3 %   1000 → 23,7   1131 → 30,8   1414 → 44,0   1600 → 49,3
2000 ms → 17,4 %   2263 → 28,8   2828 → 42,1   3200 → 46,8   4000 → 13,1
```

Sube de ~0 a ~50 % y se reinicia al cruzar el siguiente escalón, con periodo
de **exactamente una octava** de presupuesto: el reinicio de 800 ms se repite
entre 1600 y 2000 ms, y otra vez entre 3200 y 4000 ms. El número de rondas
completas (9, 9, 10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 12, 13, 13, 13,
13, 14) confirma que cada tramo de la sierra es un escalón del calendario.

Los diez presupuestos que caen en la mitad alta de un escalón (≥ 30 %
desperdiciado) no son casos raros: son **la mitad del eje logarítmico**. Un
control cualquiera tiene ~50 % de probabilidad de caer ahí.

Tres detalles de lectura:

- **El máximo es 50 %, nunca más.** Es estructural: la ronda descartada, por
  construcción, no puede ser más grande que todas las anteriores juntas.
- **La fase deriva despacio** porque el calendario está en simulaciones y el
  presupuesto en tiempo, y la tasa cae al profundizarse el árbol (172k sims/s
  a 100 ms → 150k a 4000 ms en `startpos`). Por eso 100, 200, 400 y 800 ms —una
  octava exacta de distancia— no dan todos el mismo porcentaje.
- Las celdas con rango bimodal del tipo `[5,9–46,7]` son exactamente las que
  caen sobre un escalón: el temblor de unos milisegundos decide si la ronda
  siguiente cabe o no, y el desperdicio salta de un extremo al otro.

**Aviso para quien mida esto con la rejilla corta del ítem (0,1 / 0,25 / 0,5 /
1 / 2 / 4 s): esas seis dan una media de 20,4 %, no de 28 %.** Son seis puntos
separados por octavas, así que muestrean casi la misma fase de la sierra y
subestiman el promedio en 8 puntos. Es justamente el motivo de haber medido 19.

### 3. Régimen terminal: `ply130`, aparte

Casi ninguna simulación llega a la red, el árbol se congela y la tasa es de
~18 millones de simulaciones/segundo, tres órdenes de magnitud por encima.
Las rondas son baratísimas y llegan hasta la 21.

| presup. | rondas | sims | descartadas | **%** |
| ---: | ---: | ---: | ---: | ---: |
| 100 ms | 15 | 1 415 568 | 367 128 | 25,9 |
| 141 ms | 15 | 2 071 570 | 408 484 | 28,0 |
| 200 ms | 16 | 3 097 496 | 1 000 488 | 32,3 |
| 250 ms | 17 | 4 194 522 | 132 696 | 3,1 |
| 283 ms | 17 | 4 862 962 | 668 808 | 13,8 |
| 400 ms | 17 | 7 339 358 | 3 145 204 | 42,9 |
| 500 ms | 18 | 9 255 938 | 867 488 | 9,4 |
| 566 ms | 18 | 10 491 922 | 2 103 472 | 20,0 |
| 707 ms | 18 | 12 547 478 | 4 159 028 | 33,1 |
| 800 ms | 18 | 14 023 690 | 5 635 240 | 40,2 |
| 1000 ms | 19 | 18 032 596 | 1 255 544 | 7,0 |
| 1131 ms | 19 | 20 108 484 | 3 331 432 | 16,6 |
| 1414 ms | 19 | 24 963 120 | 8 186 068 | 32,8 |
| 1600 ms | 19 | 28 892 460 | 12 115 408 | 41,9 |
| 2000 ms | 20 | 36 746 204 | 3 191 944 | 8,7 |
| 2263 ms | 20 | 41 418 652 | 7 864 392 | 19,0 |
| 2828 ms | 20 | 52 289 536 | 18 735 276 | 35,8 |
| 3200 ms | 20 | 58 166 106 | 24 611 846 | 42,3 |
| 4000 ms | 21 | 73 966 718 | 6 858 032 | 9,3 |

**Media: 24,3 %. Rango: 3,1 % a 42,9 %.** La misma sierra, con la fase
desplazada (aquí la tasa es estable, así que el periodo es una octava limpia:
los reinicios caen en 250, 500, 1000, 2000 y 4000 ms). Que el desperdicio
relativo sea parecido al del régimen de red es lo esperado: la estructura de
la sierra sólo depende del calendario, no del coste de una simulación.

La lectura práctica es distinta, eso sí: en régimen terminal esas simulaciones
descartadas son descensos sobre un árbol congelado que ya no cambia de
opinión, así que valen mucho menos de lo que valdrían en apertura.

### 4. Qué recuperaría el arreglo

Si la última ronda se dimensionara al reloj que queda en vez de doblar a
ciegas, esas simulaciones contarían para la respuesta en vez de tirarse. En
simulaciones efectivas por jugada eso es un factor `1/(1 − desperdicio)`:

| desperdicio | caso | simulaciones efectivas |
| ---: | --- | ---: |
| 1,3 % | mejor celda medida (`startpos`, 800 ms) | 1,01× |
| 24,3 % | media, régimen terminal | 1,32× |
| **28,2 %** | **media, régimen de red** | **1,39×** |
| 49,7 % | peor celda medida (`ply090`, 1600 ms) | **1,99×** |

Es decir: en la mitad mala de cada escalón el arreglo vale entre 1,4× y 2× de
simulaciones útiles a igual reloj, y de media **1,39×**. Como referencia, la
entrada de los hilos de ONNX de hoy pagó +59,6 Elo a igual tiempo por una
aceleración de orden 1,45–2,1×.

Dos cautelas honestas antes de convertir 1,39× en Elo:

- El arreglo **no recupera el 100 %**. Dimensionar la última ronda al reloj
  restante exige estimar la tasa de simulación, y la tasa cae conforme el árbol
  crece (un 13 % entre 100 ms y 4 s en `startpos`); habrá que dejar margen, y
  el margen es desperdicio también. Un arreglo que recupere tres cuartas partes
  ya sería ~1,28×.
- Una ronda final de tamaño no potencia de dos cambia el reparto del
  *sequential halving* respecto al de hoy, así que **cambia la jugada devuelta
  a igual reloj**. Eso no es un bug aquí, pero es exactamente la clase de cosa
  que ADR 0016 §«Paso 4 (corrección)» quiso acotar, y por eso la decisión es
  del coordinador y no de esta medición.

### Veredicto

**El desperdicio es real y grande: 28,2 % de media en el régimen que decide
las partidas, con la mitad de los controles posibles por encima del 30 % y un
máximo estructural del 50 %.** No es el 5 % que habría enterrado el ítem. La
aritmética de `docs/roadmap.md` §1.7 («un cuarto o un tercio») era correcta y
ahora está verificada, incluida su forma: un diente de sierra periódico en
log2 del presupuesto, no una constante.

Esta medición **no cambia ningún valor por defecto ni ninguna línea de
`tk-search`**. El arnés se queda en el árbol para poder rehacer la rejilla el
día que el calendario de rondas cambie.

---

## 2026-09-25 — target-cpu=x86-64-v3 (roadmap 1.2)

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (8 cores / 16 threads, Zen 4) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `bench` (inherits `release`: thin LTO, `codegen-units = 1`) |
| Commit | `a9e3d74` on both sides; the only difference is `.cargo/config.toml` |
| Before (`v1`) | `RUSTFLAGS="-C target-cpu=x86-64"` (the rustc default, set explicitly so the config cannot apply), `CARGO_TARGET_DIR=target-v1` |
| After (`v3`) | `.cargo/config.toml`: `[target.'cfg(target_arch = "x86_64")'] rustflags = ["-C", "target-cpu=x86-64-v3"]`, `CARGO_TARGET_DIR=target-v3` |
| Networks | `nnue`/`search_nnue`: `data/nets/kazakh/nnue-v1.safetensors` (the kazakh network, not the Bestemshi fallback); `mcts`: `data/nets/kazakh/az-p7-gen6.onnx` (the champion, through ONNX Runtime) |
| Codegen check | `objdump -d` of the `nnue` bench binary: 257 lines with `ymm` registers in `v1`, 12 688 in `v3` |

Commands. Both variants were built first (`cargo bench -p tk-benches --no-run`)
and the bench executables were then run directly, so no `cargo` was running
during measurement:

```
<target-vN>/release/deps/movegen-*.exe     --bench --noplot
<target-vN>/release/deps/nnue-*.exe        --bench --noplot
<target-vN>/release/deps/search_nnue-*.exe --bench --noplot
<target-vN>/release/deps/mcts-*.exe        --bench --noplot 'mcts_gumbel_time_budget/.*/(250|1000|4000)ms$'
```

`mcts_gumbel_time_budget` ran three of its seven budgets (250 ms, 1 s, 4 s) on
all four positions, to keep one batch near 12 minutes.

**Method.** Two rounds, interleaved `v1, v3, v1, v3`. A third, reversed round
was cancelled by the coordinator to save wall-clock. Before every batch a
script required two things, and slept 60 s whenever either failed (ADR 0019,
third 2026-09-20 addendum):

- no `cargo`, `rustc` or bench process in `tasklist`;
- three readings of `Win32_Processor.LoadPercentage` below 10 %.

During the batches `tasklist` was polled every 30 s for foreign builds; none
appeared.

| Batch | Start | Loads at the idle check | Waited for |
| --- | --- | --- | --- |
| r1 `v1` | 10:11 | 0 / 3 / 3 % | a foreign `cargo` + `rustc` build (another worktree), 10:09-10:11 |
| r1 `v3` | 10:24 | 4 / 4 / 3 % | one reading of 27 %, no build running |
| r2 `v1` | 10:37 | 8 / 4 / 3 % | — |
| r2 `v3` | 11:00 | 3 / 3 / 5 % | 10 min of readings between 2 and 23 % with no build running (see below) |

During that last wait:

- **Top consumers by current CPU:** `Taskmgr` (11 %), then `WmiPrvSE`,
  `svchost` and the Claude CLI at 5 % each.
- **Top consumers by accumulated CPU time:** the Claude CLI processes,
  Cloudflare WARP and OneDrive. There was nothing like the orphaned
  `yes.exe` of 2026-09-20.

Medians are criterion's point estimate. **Speed-up** is before/after for times
and after/before for rates, so above 1 means `v3` is faster.

### 1. `nnue`: one full forward pass of the quantised network (256 positions per iteration)

| Benchmark | r1 before | r1 after | r1 | r2 before | r2 after | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `nnue/opening` | 3.53 ms | 2.26 ms | 1.56× | 3.52 ms | 2.25 ms | 1.57× | **1.57×** |
| `nnue/midgame` | 3.65 ms | 2.37 ms | 1.54× | 3.60 ms | 2.36 ms | 1.52× | **1.53×** |
| `nnue/endgame` | 3.67 ms | 2.41 ms | 1.52× | 3.65 ms | 2.39 ms | 1.53× | **1.52×** |
| `nnue_encode/opening` | 14.4 µs | 15.7 µs | 0.92× | 14.6 µs | 15.7 µs | 0.92× | 0.92× |
| `nnue_encode/midgame` | 14.8 µs | 15.9 µs | 0.93× | 14.7 µs | 15.9 µs | 0.92× | 0.93× |
| `nnue_encode/endgame` | 13.9 µs | 14.6 µs | 0.95× | 14.0 µs | 14.6 µs | 0.96× | 0.96× |

Per leaf this goes from **13.8 µs to 8.8 µs**, still about three times roadmap
2.2's ≤ 3 µs target. `nnue_encode` is 4-8 % slower: about 4 ns per position,
on about 56 ns. That is 0.05 % of a leaf, and the end-to-end numbers below
already include it.

### 2. `search_nnue`: alpha-beta at depth 5, classical vs NNUE evaluation

| Benchmark | r1 before | r1 after | r1 | r2 before | r2 after | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `nnue/ply000` | 42.1 ms | 26.7 ms | 1.58× | 41.7 ms | 26.5 ms | 1.57× | **1.57×** |
| `nnue/ply010` | 24.4 ms | 15.3 ms | 1.59× | 25.2 ms | 15.5 ms | 1.63× | **1.61×** |
| `nnue/ply020` | 39.2 ms | 25.2 ms | 1.56× | 39.7 ms | 25.0 ms | 1.59× | **1.57×** |
| `nnue/ply030` | 13.6 ms | 8.53 ms | 1.60× | 13.7 ms | 8.55 ms | 1.60× | **1.60×** |
| `nnue/ply040` | 765 µs | 440 µs | 1.74× | 794 µs | 440 µs | 1.80× | **1.77×** |
| `nnue/ply050` | 30.3 ms | 19.0 ms | 1.59× | 30.9 ms | 19.0 ms | 1.62× | **1.61×** |
| `nnue/ply060` | 9.84 ms | 6.14 ms | 1.60× | 9.85 ms | 5.99 ms | 1.64× | **1.62×** |
| `nnue/ply070` | 18.8 ms | 12.0 ms | 1.56× | 18.6 ms | 11.9 ms | 1.57× | **1.57×** |
| `nnue/ply080` | 13.7 ms | 8.59 ms | 1.59× | 13.7 ms | 8.56 ms | 1.60× | **1.59×** |
| `nnue/ply090` | 25.1 ms | 15.9 ms | 1.58× | 24.9 ms | 15.9 ms | 1.57× | **1.57×** |
| `classic/ply000` | 307 µs | 281 µs | 1.09× | 323 µs | 291 µs | 1.11× | 1.10× |
| `classic/ply010` | 126 µs | 124 µs | 1.01× | 151 µs | 122 µs | 1.24× | 1.13× |
| `classic/ply020` | 220 µs | 209 µs | 1.05× | 260 µs | 225 µs | 1.16× | 1.10× |
| `classic/ply030` | 104 µs | 99.0 µs | 1.05× | 109 µs | 100 µs | 1.09× | 1.07× |
| `classic/ply040` | 13.4 µs | 11.5 µs | 1.17× | 12.8 µs | 12.1 µs | 1.06× | 1.12× |
| `classic/ply050` | 87.8 µs | 82.6 µs | 1.06× | 90.2 µs | 83.9 µs | 1.08× | 1.07× |
| `classic/ply060` | 70.0 µs | 68.2 µs | 1.03× | 70.8 µs | 68.8 µs | 1.03× | 1.03× |
| `classic/ply070` | 141 µs | 127 µs | 1.11× | 139 µs | 129 µs | 1.07× | 1.09× |
| `classic/ply080` | 86.5 µs | 79.6 µs | 1.09× | 83.7 µs | 81.8 µs | 1.02× | 1.06× |
| `classic/ply090` | 78.4 µs | 75.9 µs | 1.03× | 79.5 µs | 75.3 µs | 1.06× | 1.04× |

NNUE alpha-beta goes from **0.107 to 0.168 M nodes/s** at `ply000`.

- **NNUE rows:** each binary's figures change by at most 4 % between rounds.
- **Classical rows:** these are microsecond-scale searches, and the same
  binary moved by up to 20 % between rounds (`classic/ply010` before: 126
  vs 151 µs). All twenty cells show a speed-up, but its size is only
  roughly known: somewhere in 3-13 %.

### 3. `mcts_gumbel_time_budget`: `search_gumbel` with the champion network, simulations/s

This group uses the **real network through ONNX Runtime**
(`tk_net::PolicyValueNet`), not a synthetic evaluator. ORT is a prebuilt
library that picks its own SIMD kernels at run time, so our `rustflags` do not
reach the forward pass. They only affect the Rust side: tree, input encoding
and batching.

| Position | Budget | r1 before | r1 after | r1 | r2 before | r2 after | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 0.25 s | 161 432 | 164 392 | 1.02× | 160 987 | 161 417 | 1.00× | 1.01× |
| `startpos` | 1 s | 154 414 | 156 367 | 1.01× | 154 691 | 155 177 | 1.00× | 1.01× |
| `startpos` | 4 s | 142 206 | 142 836 | 1.00× | 140 676 | 143 905 | 1.02× | 1.01× |
| `ply040` | 0.25 s | 164 729 | 168 137 | 1.02× | 161 636 | 166 981 | 1.03× | 1.03× |
| `ply040` | 1 s | 155 172 | 157 688 | 1.02× | 152 209 | 156 752 | 1.03× | 1.02× |
| `ply040` | 4 s | 140 234 | 143 117 | 1.02× | 136 411 | 136 277 | 1.00× | 1.01× |
| `ply090` | 0.25 s | 162 189 | 169 547 | 1.05× | 159 367 | 155 491 | 0.98× | 1.01× |
| `ply090` | 1 s | 153 756 | 159 350 | 1.04× | 153 747 | 151 477 | 0.99× | 1.01× |
| `ply090` | 4 s | 146 158 | 149 351 | 1.02× | 141 830 | 142 462 | 1.00× | 1.01× |
| `ply130` (terminal) | 0.25 s | 16 657 455 | 17 214 729 | 1.03× | 16 289 819 | 16 847 811 | 1.03× | 1.03× |
| `ply130` (terminal) | 1 s | 17 569 746 | 17 769 976 | 1.01× | 17 243 410 | 16 864 820 | 0.98× | 0.99× |
| `ply130` (terminal) | 4 s | 18 460 617 | 18 935 608 | 1.03× | 17 621 972 | 18 615 487 | 1.06× | 1.04× |

- **Network-bound regime:** neutral to +3 %, within the ±3 % the same binary
  moves between rounds. That is what we expected, because `az` spends its
  time inside ORT.
- **Terminal regime** (`ply130`, no network call): 0-4 %.
- **Absolute rates:** `startpos` runs at 142-161 k simulations/s. That is
  consistent with the 150-184 k clean-machine figure in ADR 0019's third
  2026-09-20 addendum.

### 4. `movegen` (control)

| Benchmark | r1 before | r1 after | r1 | r2 before | r2 after | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `perft/kazakh/depth6` | 1.94 ms | 1.93 ms | 1.01× | 1.94 ms | 1.93 ms | 1.01× | 1.01× |
| `make_unmake/kazakh/opening` | 11.5 µs | 11.6 µs | 0.99× | 11.8 µs | 11.4 µs | 1.04× | 1.02× |
| `make_unmake/kazakh/midgame` | 9.02 µs | 9.24 µs | 0.98× | 9.04 µs | 9.00 µs | 1.00× | 0.99× |
| `make_unmake/kazakh/endgame` | 5.78 µs | 5.93 µs | 0.97× | 5.79 µs | 5.83 µs | 0.99× | 0.98× |
| `legal_moves/kazakh/opening` | 569 ns | 573 ns | 0.99× | 577 ns | 565 ns | 1.02× | 1.01× |
| `legal_moves/kazakh/midgame` | 560 ns | 558 ns | 1.00× | 566 ns | 556 ns | 1.02× | 1.01× |
| `legal_moves/kazakh/endgame` | 521 ns | 520 ns | 1.00× | 530 ns | 517 ns | 1.02× | 1.01× |
| `compute_key/kazakh/opening` | 371 ns | 400 ns | 0.93× | 371 ns | 398 ns | 0.93× | 0.93× |
| `compute_key/kazakh/midgame` | 371 ns | 413 ns | 0.90× | 372 ns | 400 ns | 0.93× | 0.91× |
| `compute_key/kazakh/endgame` | 370 ns | 423 ns | 0.88× | 372 ns | 402 ns | 0.93× | 0.90× |

The kozdatu and bestemshi rows follow the same pattern:

- `legal_moves` and `make_unmake`: 0.99-1.02× in both rounds. The exception
  is `bestemshi/midgame` in round 1, where one slow "before" run (400 ns;
  355 ns in round 2) makes it 1.14×.
- `compute_key`: 0.87-0.95× in both rounds, apart from that same noisy
  `bestemshi/midgame` cell.

Move generation, make/unmake and perft are unchanged: 0.98-1.02×, within
noise.

`compute_key` is reproducibly 7-10 % slower, about 0.4 ns on a 5.8 ns full
Zobrist recompute. We did not profile why. Its only callers are the two
`Position` constructors (`crates/tk-core/src/position.rs`, lines 187 and 235);
search updates the key incrementally in make/unmake.

### 5. Results unchanged

- **Workspace tests.** `cargo test --workspace --quiet --no-fail-fast` with
  the flag (`CARGO_TARGET_DIR=<absolute>/target-v3`): every binary reports
  `test result: ok`, **684 passed, 0 failed, 14 ignored**. That covers:
  - `tests/perft.rs`: `kazakh_depths_1_to_8 ... ok`,
    `kozdatu_depths_1_to_8 ... ok`, `bestemshi_depths_1_to_10 ... ok`;
  - `tests/search.rs`: 12 passed;
  - the MCTS fixed-node tests in `tk-search`;
  - `tk-nnue/tests/correspondence.rs`.
- **Fixed-node match in both builds.** Command:
  `tk-arena-cli match --agent az:net=data/nets/kazakh/az-p7-gen6.onnx --agent ab-nnue:nnue=data/nets/kazakh/nnue-v1.safetensors --tc nodes=2000 --pairs 6 --seed 1048576 --threads 1`.
  The two `.tkn` game records are **byte-identical** (12 games, 21 820
  bytes), with `+10 =1 -1` in both runs.
- **Why this was expected.** Rust never fuses `a * b + c` into an FMA unless
  asked. Enabling AVX2/FMA changes which instructions are selected, not the
  floating-point results. The NNUE forward pass is integer arithmetic
  anyway.

A first test run used a *relative* `CARGO_TARGET_DIR` and failed two
`tk-play` `analyse` tests with
`fake_engine not found at "...\\target-v3\\debug\\fake_engine.exe" after building it`.
Those tests spawn a child `cargo build`, which resolves a relative target
directory from `apps/tk-play/`. This comes from how the measurement was set
up, not from the flag: with an absolute path both tests pass.

### Verdict

**Adopt.**

- **Gains.** The NNUE evaluation is 1.52-1.57× faster per call, and NNUE
  alpha-beta 1.57-1.77× faster end to end; the two rounds agree within 4 %.
  Classical alpha-beta gains 3-13 %.
- **Neutral.** `search_gumbel` does not change, because its cost is inside
  ONNX Runtime.
- **Regressions.** Nothing search spends time on regresses beyond noise.
  Two regressions do reproduce, but both are off the hot path and already
  counted in the end-to-end figures:
  - `compute_key`: 7-10 % slower, and it runs only when a `Position` is
    constructed;
  - `nnue_encode`: 4-8 % slower, about 4 ns out of an 8.8 µs leaf.
- **Correctness.** Games are identical move by move at fixed nodes.

The flag stays in `.cargo/config.toml`.

Consequences for the roadmap:

- **2.2:** autovectorisation alone leaves the NNUE leaf at 8.8 µs against the
  ≤ 3 µs target, so restructuring the `i16` accumulation is still needed.
- **2.1:** when `az`'s forward pass moves from ORT into Rust, this flag will
  apply to it as well.

## 2026-09-25 — in-process Rust inference vs ONNX Runtime (roadmap 2.1)

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (8 cores / 16 threads, Zen 4) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `bench` (inherits `release`: thin LTO, `codegen-units = 1`) |
| Codegen | `.cargo/config.toml` `target-cpu=x86-64-v3` (roadmap 1.2, merged in); no `RUSTFLAGS` in the environment |
| Commit | `5cd704c` (branch `roadmap-2.1-inproc-inference`) plus the uncommitted bench change below |
| `ort` backend | `data/nets/kazakh/az-p7-gen6.onnx`, ONNX Runtime, `SessionThreads::SINGLE_THREADED` |
| `native` backend | `data/nets/kazakh/az-p7-gen6.safetensors`, `crates/tk-net/src/mlp.rs` (`f32`, sparse-input axpy per layer, one position at a time) |

Both backends are the same champion weights loaded through
`PolicyValueNet::load`, which picks the backend from the extension.
`benches/mcts.rs` now runs `mcts_gumbel_time_budget` once per backend (ids
`<position>_ort` / `<position>_native`). The backend is the innermost loop, so
every `ort` point is immediately followed by the same `native` point in the same
process. A new `net_evaluate` group times one `PolicyValueNet::evaluate` and one
`evaluate_batch` of `az::DEFAULT_M` = 16 copies of the position (the widest
batch `search_gumbel` sends), for each backend on the same four positions. The
ORT half is the `("ort", "onnx")` entry of `BACKENDS` and nothing else.

Commands:

```
cargo bench -p tk-benches --bench mcts -- --noplot 'net_evaluate|mcts_gumbel_time_budget/.*/(250|1000|1500|3000|4000)ms$'   # round 1
target/release/deps/mcts-*.exe --bench --noplot 'net_evaluate|mcts_gumbel_time_budget/.*/(250|1000|1500|3000|4000)ms$'     # round 2
target/release/deps/mcts-*.exe --bench --noplot 'net_evaluate'                                                              # round 3, microbench only
```

Budgets 1.5 s and 3 s were added to the three requested (0.25 s, 1 s, 4 s)
because those three are exactly two octaves apart. They would all sample the
same phase of `search_gumbel`'s doubling round schedule (ADR 0019, third
2026-09-20 addendum, "do not sample it in doublings").

**Idle checks** (ADR 0019, third 2026-09-20 addendum). Before each batch,
`tasklist` showed no `cargo`/`rustc`/`yes.exe` other than our own, and three
readings of `Win32_Processor.LoadPercentage` were taken. By accumulated CPU,
the top consumers were the Claude CLI processes, `Taskmgr`, Cloudflare WARP and
OneDrive. During round 2, `tasklist` was polled every 30 s and showed no
foreign build.

| Batch | Start | Loads |
| --- | --- | --- |
| r1 (full, under `cargo bench`) | ~19:04 | 12 / 9 / 8 % |
| r2 (full, executable run directly) | 19:21 | 10 / 10 / 2 % |
| r3 (`net_evaluate` only) | 19:39 | 0 / 7 / 10 % |

### 1. `net_evaluate`: price of one network call

Criterion point estimates. Batch rows are per call (16 positions); the last
column divides the r2/r3 mean by 16.

| Position | `ort` single r1 / r2 / r3 | `native` single r1 / r2 / r3 | `ort` batch16 r2 / r3 | per position | `native` batch16 r2 / r3 | per position |
| --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 11.6 / 12.2 / 12.0 µs | 2.90 / 2.64 / 3.15 µs | 42.7 / 42.8 µs | 2.67 µs | 48.6 / 44.5 µs | 2.91 µs |
| `ply040` | 11.6 / 12.1 / 12.0 µs | 3.27 / 2.89 / 3.60 µs | 43.0 / 43.3 µs | 2.69 µs | 45.0 / 49.8 µs | 2.96 µs |
| `ply090` | 11.6 / 11.9 / 12.1 µs | 3.73 / 2.98 / 3.40 µs | 43.0 / 42.6 µs | 2.67 µs | 46.6 / 44.5 µs | 2.85 µs |
| `ply130` | 11.7 / 11.9 / 12.5 µs | 3.55 / 3.58 / 3.15 µs | 42.8 / 43.1 µs | 2.68 µs | 54.9 / 49.4 µs | 3.26 µs |

- **One position:** native is **3.3-4.5× faster** (2.6-3.7 µs against
  11.6-12.5 µs). Almost all of ORT's single-call time is a fixed cost per
  `Session::run`.
- **Batch of 16:** ORT amortises that fixed cost and runs a real GEMM, so it
  gets down to **2.7 µs per position**. Native runs the positions one after
  another and reuses no weights between them, so it stays at 2.8-3.3 µs per
  position: **0.87-0.96× of ORT**, i.e. slower.
- **Noise:** native's single-call figure moves by up to 20 % between rounds of
  the same binary, and ORT's by 3-7 %.

### 2. `mcts_gumbel_time_budget`: `search_gumbel` simulations/s, `ort` vs `native`

Ratio is native/ort, so above 1 means native is faster.

| Position | Budget | r1 ort | r1 native | r1 | r2 ort | r2 native | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 0.25 s | 162 448 | 167 162 | 1.03× | 155 653 | 150 800 | 0.97× | **1.00×** |
| `startpos` | 1 s | 154 952 | 158 753 | 1.02× | 150 896 | 149 627 | 0.99× | **1.01×** |
| `startpos` | 1.5 s | 149 730 | 157 003 | 1.05× | 149 872 | 149 902 | 1.00× | **1.02×** |
| `startpos` | 3 s | 146 433 | 155 069 | 1.06× | 144 925 | 141 712 | 0.98× | **1.02×** |
| `startpos` | 4 s | 142 057 | 144 895 | 1.02× | 140 862 | 143 194 | 1.02× | **1.02×** |
| `ply040` | 0.25 s | 159 153 | 179 710 | 1.13× | 161 835 | 165 513 | 1.02× | **1.08×** |
| `ply040` | 1 s | 152 384 | 161 662 | 1.06× | 155 907 | 151 545 | 0.97× | **1.02×** |
| `ply040` | 1.5 s | 153 362 | 162 176 | 1.06× | 149 455 | 151 937 | 1.02× | **1.04×** |
| `ply040` | 3 s | 145 163 | 155 373 | 1.07× | 143 054 | 141 746 | 0.99× | **1.03×** |
| `ply040` | 4 s | 139 909 | 145 500 | 1.04× | 138 016 | 139 024 | 1.01× | **1.02×** |
| `ply090` | 0.25 s | 160 947 | 183 356 | 1.14× | 162 008 | 164 015 | 1.01× | **1.08×** |
| `ply090` | 1 s | 151 196 | 170 376 | 1.13× | 154 160 | 156 406 | 1.01× | **1.07×** |
| `ply090` | 1.5 s | 150 115 | 172 670 | 1.15× | 142 006 | 157 371 | 1.11× | **1.13×** |
| `ply090` | 3 s | 136 214 | 163 229 | 1.20× | 141 959 | 147 057 | 1.04× | **1.12×** |
| `ply090` | 4 s | 142 137 | 163 297 | 1.15× | 145 725 | 147 576 | 1.01× | **1.08×** |
| `ply130` (terminal) | 0.25 s | 15 493 101 | 18 606 301 | 1.20× | 15 221 766 | 18 481 697 | 1.21× | **1.21×** |
| `ply130` (terminal) | 1 s | 16 555 531 | 18 281 525 | 1.10× | 16 617 576 | 17 958 042 | 1.08× | **1.09×** |
| `ply130` (terminal) | 1.5 s | 15 629 634 | 17 158 989 | 1.10× | 15 424 160 | 16 978 521 | 1.10× | **1.10×** |
| `ply130` (terminal) | 3 s | 17 352 994 | 18 416 245 | 1.06× | 17 106 129 | 18 118 433 | 1.06× | **1.06×** |
| `ply130` (terminal) | 4 s | 17 349 200 | 18 147 128 | 1.05× | 17 394 214 | 17 950 319 | 1.03× | **1.04×** |

- **Network-bound regime** (`startpos`, `ply040`, `ply090`):
  - Round 1 has native ahead by 2-20 %. Round 2 has the two at parity (0.97-1.04×
    everywhere except `ply090` at 1.5 s, 1.11×).
  - ORT's own figures agree between rounds to within about 4 %. Native's do not
    (`ply090` at 3 s: 163 k in r1, 147 k in r2), in line with its noisier
    microbench.
  - Across both rounds: **parity at `startpos`, +2-8 % at `ply040`, +7-13 % at
    `ply090`**.
- **Terminal regime** (`ply130`): **+4-21 %**, the same in both rounds. The
  gain shrinks as the budget grows. Short searches still expand non-terminal
  leaves, and there the native call, which has no fixed cost per call, wins.
  Deeper trees end mostly on terminal nodes, which call no network at all.

**Verdict.** Measured end to end, the native forward pass is **not the 2-4× the
roadmap estimated**: parity to +13 % in the network-bound regime and +4-21 % in
the terminal regime. The microbench explains why:

- **Where native wins, and why it barely shows.** It removes ORT's fixed cost
  per call (about 9 µs of a 12 µs single call). Since item 1.2, though,
  `search_gumbel` sends batches of up to 16 positions, and at batch 16 ORT
  already costs 2.7 µs per position.
- **Where native loses.** At batch 16 it costs 2.8-3.3 µs per position, because
  it evaluates positions one at a time. What it gains on small batches, it
  gives back on the widest ones.
- **What the rest of a simulation costs.** A simulation costs about 6.2-7 µs
  (140-165 k/s), and the network takes at most about 3 µs of that on either
  backend. The rest (encoding, softmax/masking, tree, allocation) is now at
  least as large as the forward pass, so making the forward pass even twice
  faster would buy at most about 25 %. This split is inferred from the two
  benches, not profiled.

The speed-up alone does not justify adopting native. The case for it is the
other half of 2.1: it removes the `ort` dependency and the per-call fixed cost
without losing throughput. What would recover the missing factor:

- a batched native kernel, in which each weight row loaded is applied to all
  positions of the batch (register-blocked over positions, still safe Rust);
- a profile of the non-network half of a simulation.

## 2026-09-25 — where a Gumbel simulation spends its time

The question: the previous section prices a `search_gumbel` simulation at about
6.2-7 µs in the network-bound regime, while `net_evaluate` prices the forward
pass at about 2.7-2.9 µs per position at batch 16. Where do the other
3.5-4 µs go?

**The short answer is that they mostly do not exist.** The batch-16 figure is
not the price the search pays:

- On `kazakh` a root has at most 9 legal moves, so `m = min(DEFAULT_M = 16,
  legal moves)` is at most 9. The halving phases send batches of 9, 5, 3 and 2
  leaves, each phase with the same number of simulations. That averages
  **3.5 leaves per `evaluate_batch` call** (3.49 measured at `startpos` and
  `ply040`, 3.36 at `ply090`). Batch 16 never happens.
- The native kernel's cost per position does not fall with the batch size in
  any case (table 2).
- In the search, the forward pass costs **about 1.3× its warm microbench**
  (8.4 µs against 6.0-6.9 µs per position in the same run). The tree's
  traffic evicts the 519 KB of weights between calls (table 3).

The forward pass is about **70 % of a simulation**. The tree takes about
24 %, and encoding and softmax about 2.5-3 % each. The rules themselves cost
nothing measurable.

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (8 cores / 16 threads, Zen 4) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, `target-cpu=x86-64-v3`, `bench` profile |
| Commit | `9f78f74` (branch `roadmap-2.1-inproc-inference`, tiled native kernel) plus the bench change below |
| Network | `data/nets/kazakh/az-p7-gen6.safetensors` (native backend), `az` defaults, no tablebase |

**Machine NOT idle.** A 12-thread fixed-node experiment (`tk-arena-cli`) ran
the whole time. `Win32_Processor.LoadPercentage` read 68-97 % before every
batch, and `tk-arena-cli` was the top consumer by accumulated CPU, far ahead
of the Claude CLI processes. Every absolute figure below is inflated, by
about 1.8× judging by the real search (12 µs/simulation against 6.2-7 µs
idle) and the native single call (5.7-6.5 µs against 2.6-3.7 µs idle).
**Only ratios within one run are meaningful**, and the share of each stage
may itself shift somewhat on an idle machine: memory-bound and compute-bound
code do not slow down equally under load. Repeat on an idle machine before
quoting any absolute figure.

### Method

`benches/mcts.rs` gets a new group, `mcts_gumbel_breakdown`. For each bench
position it runs `search_gumbel` at fixed nodes (`Budget::nodes(60 000)`, one
round, `GUMBEL_SEED`, `az` defaults, native champion). Each criterion
iteration runs four searches back to back, 11 iterations per position, and the
table reports the median of each column:

1. **real**: `tk_agents::net_eval::NetworkEvaluator`, unprofiled.
2. **profiled**: a bench-only copy of that evaluator that times its three
   stages with `Instant::now()`: collect and encode, `PolicyValueNet::
   evaluate_batch`, and masked softmax into `LeafEval`. `evaluate_batch`
   encodes again internally, so the encode is run once more on its own just
   to time it; `forward` is `evaluate_batch` minus that encode. Everything
   outside the evaluator is `tree(prof)`.
3. **memo**: answers each leaf from a table recorded, by Zobrist key, during
   an earlier real search of the same position. It grows **the same tree**
   while evaluation costs a hash lookup. `tree(memo)` is its time minus the
   lookups: the tree and the rules with no network in the cache.
4. **zero**: uniform priors and value 0. It grows a different, flatter tree,
   so it bounds the tree overhead rather than measuring it.

Every iteration asserts that the real, profiled and memo `GumbelReport`s are
equal to a reference search: the copy cannot drift, and the memo tree is the
real one. Profiling overhead is nil: `prof-enc` matches `real` to within 1 %.

Commands:

```
cargo bench -p tk-benches --bench mcts --no-run
target/release/deps/mcts-*.exe --bench --noplot 'net_evaluate|mcts_gumbel_breakdown'
TK_BENCH_BREAKDOWN_NODES=3000 target/release/deps/mcts-*.exe --bench --noplot 'mcts_gumbel_breakdown/(startpos|ply090)'   # and 15000, 200000
```

`net_evaluate` now also times batches of 2, 3, 5 and 9, the sizes the search
actually sends.

### 1. Breakdown, µs per simulation (loaded machine, 60 000 nodes, median of 11)

Run at 20:49; loads 76 / 86 / 85 %.

| Position | batch | real | encode | forward | finish | tree (in real run) | tree (memo) | zero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 3.49 | 12.09 | 0.31 | 8.41 | 0.34 | 2.97 | 2.36 | 2.09 |
| `ply040` | 3.49 | 11.91 | 0.28 | 8.37 | 0.34 | 2.89 | 2.39 | 1.96 |
| `ply090` | 3.36 | 11.60 | 0.26 | 8.33 | 0.31 | 2.60 | 2.15 | 1.89 |
| `ply130` (terminal) | 0.04 | 0.25 | 0.01 | 0.12 | 0.02 | 0.15 | 0.13 | 0.31 |

Share of a simulation, network-bound positions: **forward 69-72 %**,
**tree 22-25 %**, encode 2.2-2.6 %, finish (softmax, three `Vec`s per leaf)
2.7-2.8 %.

- The tree costs 0.45-0.6 µs more in the real run than in the memo run on the
  same tree. The network and the tree evict each other.
- Scaling the shares to the idle 6.2-7 µs gives roughly forward 4.5 µs, tree
  1.5 µs and encode plus softmax 0.35 µs. That is an estimate, not a
  measurement.
- `ply130` is the terminal regime (0.04 leaves per batch). `zero` is slower
  than `real` there because uniform priors grow a different tree.

### 2. `net_evaluate`, native and ORT, µs per call (same run as table 1)

| Position | native single | native b2 | b3 | b5 | b9 | b16 | per position, b2..b16 | ORT b3 per position |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 5.70 | 13.8 | 19.2 | 30.1 | 53.2 | 94.3 | 6.9 / 6.4 / 6.0 / 5.9 / 5.9 | 10.6 |
| `ply040` | 6.49 | 14.5 | 20.6 | 33.5 | 57.4 | 101.5 | 7.2 / 6.9 / 6.7 / 6.4 / 6.3 | 10.6 |
| `ply090` | 6.41 | 15.1 | 21.1 | 33.8 | 58.1 | 103.8 | 7.6 / 7.0 / 6.8 / 6.5 / 6.5 | 10.4 |

- **The tiled native kernel buys nothing per position.** A single call costs
  5.7-6.5 µs. Batches cost 5.9-7.6 µs per position, and batch 16 is no
  cheaper than one position.
- Weight reuse therefore is not the bottleneck at this size: the weights fit
  in L2. The inner axpy loads and stores its output row once per input
  feature, so the kernel is bound by loads and stores, not by FLOPs or weight
  bandwidth.
- At the batch the search really sends (about 3), ORT costs about 10.5 µs per
  position against native's 6.4-7.0 µs. The batch-16 comparison of the
  previous section is the one point where ORT looks as good.

### 3. The tree's cost grows with the tree, and so does the forward pass's

Same binary, `TK_BENCH_BREAKDOWN_NODES` varied. Each size ran as a separate
batch of runs (loads 84 / 68 / 90 / 80 %), so compare columns within one row
before comparing rows.

| Nodes | `startpos` forward | tree (memo) | real | `ply090` forward | tree (memo) | real |
| --- | --- | --- | --- | --- | --- | --- |
| 3 000 | 5.91 | 1.35 | 8.19 | 5.89 | 0.88 | 7.64 |
| 15 000 | 6.91 | 1.91 | 9.55 | 7.81 | 1.62 | 10.44 |
| 60 000 | 8.19 | 2.33 | 12.05 | 8.19 | 2.09 | 11.37 |
| 200 000 | 8.39 | 2.76 | 12.29 | 8.11 | 2.41 | 12.29 |

- At 3 000 nodes (about 27 000 nodes of 232 bytes, roughly 6 MB, which fits
  in L3), the in-search forward pass costs what the warm microbench says.
- At 60 000 nodes and more (125 MB of arena), the forward pass costs
  2.2-2.5 µs more and the tree 1-1.3 µs more.
- The arena is sized up front for `nodes × 9` nodes, and every expansion
  writes 9 × 232 bytes into pages touched for the first time. A synthetic
  test of exactly that write pattern (540 000 fresh 232-byte pushes) costs
  0.33 µs per 9 nodes on fresh pages and 0.13 µs on pages already mapped.

### 4. Tree details

- **Rules are free.** `legal_move_list` plus nine times (copy, `make_move`,
  `is_terminal`), which is everything an expansion asks of `tk-core`, costs
  **21-23 ns** per expansion. That is under 1 % of the tree's share. Rules
  are not where the time goes, and no legal-move generation is redundant:
  `descend_with` generates the leaf's moves once and `finish_expand` reuses
  them.
- **Node size.** Padding `Node` from 232 to 384 bytes (+65 %), with two
  interleaved runs per binary, cost +0.45-0.6 µs per simulation in `real`
  (+4-5 %) and +0.5 µs in the tree, and left `forward` unchanged. By linear
  extrapolation, shrinking `Node` to about 96 bytes would save about
  0.4 µs/simulation (~3-4 %) under this load.
- The clock check (`Instant::now()` once per batch, about 0.3 per simulation)
  and the per-batch `Vec`s (`descents`, `eval_items`, `positions`, `inputs`,
  `results`) are inside the memo run's 2.1-2.4 µs. There they are dwarfed by
  the tree's memory traffic.

### Changes tried

| Change | Metric | Before | After | Verdict |
| --- | --- | --- | --- | --- |
| `MlpWeights::evaluate_batch_inputs` sizes its two scratch buffers to `min(batch, TILE)` rows instead of always `TILE` (zeroing 32 KiB per call at 3.5 leaves per call) | `net_evaluate/native_batch{2,3,5}`, two interleaved runs per binary | 11.8-32.0 µs | 12.5-32.6 µs | within noise, both signs; **reverted** |

No change to engine code is kept. The bench additions are the only diff:
`mcts_gumbel_breakdown`, and batch sizes 2/3/5/9 in `net_evaluate`.
`cargo test --workspace --quiet` is green. The breakdown group itself asserts,
on every iteration, that its replicas reproduce the real `GumbelReport` bit for
bit.

### Proposals, ranked by expected gain

1. **An output-stationary forward kernel in `tk-net`** (expected 1.3-1.6×
   simulations/s in the network-bound regime).
   - For a block of outputs, for example 16-32 floats, and each position of
     the tile, keep the accumulators in registers and walk the input features
     in ascending order, skipping zeros (for the sparse first layer, gather
     the non-zero indices first).
   - Each weight vector is then loaded once per step and no output row is
     loaded or stored per input. That removes the load/store bound of table 2.
   - Per output it performs the same multiplies and adds in the same order as
     today, so the result can stay **bit-identical**, in safe Rust over
     fixed-size arrays.
   - Arithmetic: the trunk is 70 % of a simulation. If it becomes 2× faster,
     a simulation drops from 1 to 0.65 of its cost, i.e. 1.5×.
   - The tiled kernel of `9f78f74` would then be superseded and deleted
     (ADR 0021 D7).
2. **Compact the MCTS node, then split hot from cold** (expected 3-8 %).
   - `Children` is 152 of `Node`'s 232 bytes, but siblings are always pushed
     contiguously. `first_child: u32` plus the moves (or the move stored in
     the child) and `parent: Option<u32>` bring `Node` to about 96 bytes.
   - A further step would move `visits`, `value_sum` and `prior` into a
     separate array, so that `best_child` reads 2 cache lines per level
     instead of 9 and evicts fewer of the network's weights (table 3).
   - The change is private to `tk_search::mcts` (about 70 sites plus tests)
     and results stay bit-identical. Of the whole list, it is the item that
     attacks the forward pass's own 30 % cache penalty.
3. **Allocation-free leaf finishing** (at most 2-3 %).
   - `finish_leaf_eval` builds three `Vec`s per leaf, and `finish_expand` a
     fourth plus an O(n²) move lookup.
   - Stack arrays of `MAX_PITS_PER_SIDE` with the same operation order,
     including `finish_expand`'s renormalising division, keep the results
     identical.
   - The gain is small; do it only if it comes out readable.
4. **Smaller weights** (f16 or i8 storage, 519 KB down to 130-260 KB) would
   keep the network in L2 despite the tree. It changes the network's outputs,
   and hence the search at fixed nodes, so it needs an ADR and an
   `experiment-runner` measurement. Proposal only.
5. Not worth doing: encoding directly into the kernel's buffer (encode is
   2.4 % in all), trimming the per-batch `Vec`s, and the clock check.

## 2026-09-26 — native kernel shape

Goal: make `crates/tk-net/src/mlp.rs`'s forward pass faster at the batch sizes
`search_gumbel` actually sends (2-9 leaves, mean about 3.5; previous section),
without changing a single output bit.

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (Zen 4, 8 cores / 16 threads, 32 KiB L1D, 1 MiB L2 per core) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, `target-cpu=x86-64-v3`, `bench` profile |
| Before | `8ccc84e` (tiled axpy kernel of `9f78f74`) |
| Network | `data/nets/kazakh/az-p7-gen6.safetensors`: 237 → 256 → 256 → fused 16-wide head |

**Machine NOT idle for most of it.** A fixed-node `tk-arena-cli` experiment ran
until about 23:05. `Win32_Processor.LoadPercentage` read 100 % before round 1
of the final comparison and 12-32 % before rounds 2 and 3. Every figure below
is a **ratio within one interleaved run** (binaries built once, copied, and
run alternately `head, new, fma, head, new, fma, ...`). Absolute figures are
inflated and are not to be quoted.

### What the kernel does now

- **Sparse activations everywhere.** Each layer's input is a list of its
  non-zero `(index, value)` entries in ascending order. The encoded input has
  about 73 of 237 non-zero at `startpos`; after `ReLU` about 126 and 109 of
  256 survive. The input list is built branch-free, and so is each layer's
  output list, straight from the accumulators.
- **Output-stationary tiles.** For each block of 64 outputs, eight `[f32; 8]`
  accumulators stay in eight ymm registers while the kernel walks the active
  inputs. Per input it does one `vbroadcastss`, eight `vmulps` with the weight
  row as memory operand and eight `vaddps`. No output is loaded or stored per
  input. The fused head is the same kernel with two accumulators.
- **Bit-identical to `8ccc84e`.** It performs the same unfused multiply and
  add, per output, in the same ascending input order, skipping the same exact
  zeros. A fingerprint over the `f32` bits of all outputs, for 5 170 positions
  from 40 seeded random games on three networks (champion, `equiv_net`,
  `dummy`), single and batched, is the same before and after. Search at fixed
  nodes is therefore unchanged. PyTorch equivalence: max |diff| policy
  8.2e-8, value 6.7e-8, margin 4.5e-8 (tolerance 1e-5).
- A batch runs positions one after another through the same kernel, with one
  scratch buffer. Single and batch are bit-identical by construction.
  `9f78f74`'s tiled kernel (`TILE`, `forward_relu_tile`) is deleted.

### Asm findings

- **The `.s` from `cargo rustc --release -- --emit asm` is misleading here.**
  With `lto = "thin"`, rustc emits the pre-link module, and in that module the
  loop and SLP vectorisers have not run yet. The same kernel showed up there as
  scalar `vmulss`/`vaddss` over stack slots. Inspect with
  `CARGO_PROFILE_RELEASE_LTO=off cargo rustc --release -p tk-net --lib --
  --emit asm -C llvm-args=-x86-asm-syntax=intel`, or disassemble the final
  bench binary (`objdump -d -M intel`). This probably explains why
  "not vectorised" was inferred from the asm in earlier attempts.
- **What vectorises.** Accumulators as `[[f32; 8]; K]` (const `K`), rows taken
  as `as_chunks::<8>()`, and an inner `for l in 0..8 { a[l] += x * w[l] }`.
  In the final binary, the trunk tile loop keeps all eight accumulators in
  ymm1-ymm8, has no spills, and has one bounds check (two compares) per active
  input. A flat `[f32; 64]` accumulator also vectorises, but it is stored back
  to memory on every iteration.
- The per-lane compaction to the next layer's active list is scalar, about
  7 instructions per output.

### Relative numbers (3 interleaved rounds, mean; ratio to `head`)

| Id | `head` | new kernel | new + FMA (not kept) |
| --- | --- | --- | --- |
| `net_evaluate/native/startpos` | 1.00 | 0.91 | 0.81 |
| `net_evaluate/native/ply040` | 1.00 | 0.91 | 0.86 |
| `net_evaluate/native/ply090` | 1.00 | 0.93 | 0.85 |
| `native_batch2` (startpos / ply040 / ply090) | 1.00 | 0.77 / 0.78 / 0.81 | 0.68 / 0.71 / 0.78 |
| `native_batch3` | 1.00 | 0.76 / 0.84 / 0.84 | 0.70 / 0.71 / 0.75 |
| `native_batch5` | 1.00 | 0.80 / 0.81 / 0.88 | 0.76 / 0.74 / 0.78 |
| `native_batch9` | 1.00 | 0.88 / 0.90 / 0.91 | 0.79 / 0.80 / 0.82 |
| `mcts_gumbel_time_budget/startpos_native/1000ms` (sims/s) | 1.00 | **1.38×** | 1.38× |
| `…/ply040_native/1000ms` | 1.00 | **1.35×** | 1.40× |
| `…/ply090_native/1000ms` | 1.00 | **1.31×** | 1.36× |
| `…/{startpos,ply040,ply090}_ort/1000ms` (control) | 1.00 | 1.00 / 1.05 / 1.01 | 0.99 / 0.97 / 0.99 |
| `net_evaluate/ort*` (control) | 1.00 | 0.86-1.11 | 0.92-1.13 |

- The ORT rows are the control: they do not use this code. Their spread,
  ±5-10 % between binaries, is the noise floor of this run.
- The microbench gain (7-9 % single, 12-24 % at batch 2-5) is smaller than the
  search gain (+31-38 % simulations/s). The old kernel read and wrote a
  1 KiB output row once per active input. Inside the search, where the tree
  evicts the network from L1/L2 (previous section, table 3), that traffic cost
  more than it does in a warm microbench.
- An earlier two-round comparison against the same `head`, at 60-100 % load,
  gave the same picture: single 0.83-0.89, batch 2-5 0.71-0.83, simulations/s
  1.21-1.39×.

### Variants tried and not kept

| Variant | Metric | Result | Verdict |
| --- | --- | --- | --- |
| Batch loop with tiles outside and positions inside, so a tile's weight rows stay in L1 across sibling leaves | `native_batch{2..9}`, sims/s, two rounds | 2-7 % slower than positions-outside at every batch size; sims/s equal | **Reverted**: the weights are L2-resident and L2 bandwidth (~75 B/ns measured) is not the limit |
| `ReLU` as one `vmaxps` per accumulator block before compaction | `net_evaluate`, sims/s | within noise in the microbench; sims/s 0.84-0.97× of the kernel without it, under 100 % load | **Reverted**: no measurable gain |
| Weights stored tile-major (`Vec<[[f32; 8]; 8]>`, one contiguous block per tile) | same | batch 3-5 0.79-0.95×, single ±5 %, sims/s 0.88-0.95× | **Reverted**: not a clear win |
| `f32::mul_add` (a real `vfmadd`) instead of multiply plus add | same run as the table | a further 5-12 % in the microbench; sims/s +0-5 %, within noise | **Adopted afterwards**, by coordinator decision (see "FMA adopted" below) |

### Where the time goes now (warm, single position, `startpos`, loaded machine)

Gather of the input about 0.25 µs, layer 1 (73 active) about 1.4 µs, layer 2
(126 active) about 2.2 µs, head about 0.1 µs. A synthetic layer 1 that
repeats one row runs at about 0.9 µs, against 1.25 µs with 73 distinct rows.
The kernel sits close to its issue bound: 4 tiles × 8 multiplies per active
input, on two FP multiply pipes. What remains is the dependent chain of
unfused multiply-add, which FMA would halve.

### FMA adopted (coordinator decision, same day)

The kernel's step is now `a = x.mul_add(w, a)`: one `vfmadd231ps` per
eight outputs (checked in the final bench binary), one rounding instead of
two.

- **Why this was allowed.** It changes output bits: the fingerprint above
  differs from `8ccc84e`, so search at fixed nodes changes. No fixed-node
  result had yet been recorded with the native backend, so nothing needs
  replaying.
- **What still holds.** `evaluate_batch` stays bit-identical to `evaluate`,
  because both go through the same kernel. PyTorch equivalence: max |diff|
  policy 8.2e-8, value 6.0e-8, margin 3.4e-8 (tolerance 1e-5).
- **Relative gain.**
  - Three-round table above: a further 5-12 % in `net_evaluate`.
  - A one-round sanity check against the unfused kernel (load 36-43 %):
    `net_evaluate` at parity (0.99-1.05×) and simulations/s 1.07× at both
    `startpos` and `ply090`.
  - Within this run's noise either way, and never a loss.

## 2026-10-08 - `mcts_gumbel_threads`: one game on several threads (roadmap 4.3)

Bench `mcts_gumbel_threads`, champion `fb311c-gen10`, root-parallel search over
the sequential-halving candidates. Binary: main `f540b72` (`target/post63`).
Reference machine (Ryzen 7 8845HS, 8 cores / 16 threads), machine alone.
Median ms per search. Record: `experiments/log/2026-10-08-roadmap-4.3-threads.md`.

| Position | 1 | 2 | 4 | 8 | 16 | 8 vs 1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| startpos, 20k | 76.4 | 46.4 | 38.8 | 42.7 | 40.8 | 1.79x |
| ply040, 20k | 71.9 | 64.6 | 46.5 | 41.0 | 38.9 | 1.76x |
| ply090, 20k | 66.5 | 60.1 | 43.3 | 38.2 | 38.3 | 1.74x |
| startpos, 200k | 861.6 | 715.0 | 525.1 | 443.2 | 428.1 | 1.94x |
| ply040, 200k | 797.0 | 670.4 | 489.9 | 418.1 | 402.1 | 1.91x |
| ply090, 200k | 709.1 | 607.5 | 437.9 | 391.1 | 391.1 | 1.81x |
| startpos reuse, 200k | 1697.9 | 1382.6 | 1004.2 | 861.4 | 843.3 | 1.97x |

About 2x at 8 threads, against the plan's ceiling of about 3.2x, and nothing
past 8: the root has at most 9 live candidates, halving.

## Roadmap 4.8: lazy MCTS edges and chunked tree storage (2026-10-09)

`mcts_gumbel_threads`, ms per search (median, one run each, machine alone,
`fb311c-gen10`), main `d21cfab` vs branch `feat-4.8-tree-memory` `01b6135`;
raw output in `experiments/batch/runs/post-319/bench-{main,4.8}.txt`.

| Search | main | 4.8 | change |
| --- | ---: | ---: | ---: |
| startpos 20k, 1 thread | 75.9 | 79.3 | +4.5 % |
| startpos 20k, 8 threads | 27.5 | 28.2 | +2.5 % |
| ply040 20k, 1 thread | 72.9 | 74.9 | +2.7 % |
| ply040 20k, 8 threads | 25.7 | 26.4 | +2.5 % |
| startpos 200k, 1 thread | 884.3 | 903.8 | +2.2 % |
| startpos 200k, 8 threads | 298.9 | 311.6 | +4.3 % |
| ply040 200k, 1 thread | 846.8 | 832.5 | −1.7 % |
| ply040 200k, 8 threads | 264.4 | 278.9 | +5.5 % |
| ply090 200k, 1 thread | 681.5 | 737.8 | +8.3 % |
| ply090 200k, 8 threads | 231.6 | 243.5 | +5.1 % |

About 2-5 % slower per simulation below the cap (one ply090 cell +8 %, the
main ply090 20k/1 run was an outlier at 112.5 ms and is left out). Accepted:
the same memory now holds about 3.5× the simulations, so long searches stop
stalling at the cap, and in-search growth no longer copies the tree under a
deadline (the 4.3 time forfeits). No Elo measurement (Gonza, 2026-10-08).

## 2026-10-14 - cost per evaluation of the 237 and 407 network inputs (`net_inputs`)

New bench `benches/net_inputs.rs` (paper, referee question): the cost of one
`az` leaf evaluation (encode plus forward pass) with the 237-wide NNUE `encode`
against the 407-wide `encode_az` (roadmap 3.8), at batch 1 to 5, where a Gumbel
search lives (about 3.5 leaves per `evaluate_batch` on kazakh). Corpus: 240
positions, which are the end positions of `data/openings/kazakh-balanced-600.txt`
and each of them played on by 10, 30 and 60 seeded random plies (seed
`1048576`, terminals skipped, first 240 in file order). Every iteration
evaluates all 240 positions in consecutive batches of `n`, so the work is the
same at every batch size. The figures are criterion **medians divided by
240**, in ns per evaluation. Forward at batch `n` is `total - encode` (a batch
runs the same per-input kernel with one shared scratch buffer). Forward at
batch 1 is also measured directly (`evaluate_input` on inputs encoded
beforehand), as a cross-check.

| Data | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (8 cores / 16 threads), Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, `target-cpu=x86-64-v3`, profile `bench` |
| Code | `origin/main` `be9ea06` plus the new bench (branch `bench-encode-forward`) |
| Run | 2026-10-14 00:39-00:46, one run. The machine was alone: `LoadPercentage` read 5 / 9 / 12 % before the run. The PlayStrategy bot was connected and did not play during the run: its log shows no game between 00:35 and 03:34. Raw criterion output is in `target/criterion/net_inputs_*` |

Networks (all have a 256-wide second layer and three heads):

| Net | Input | First layer | Parameters |
| --- | ---: | ---: | ---: |
| `fb38-control237` | 237 | 256 | 129,547 |
| `fb38-control237-w344` | 237 | 344 | 173,019 |
| `fb38-new407` | 407 | 256 | 173,067 |
| `fb311c-gen20` (champion) | 407 | 256 | 173,067 |

Encoding alone, ns per position:

| Batch | `encode` 237 | `encode_az` 407 | 407/237 |
| ---: | ---: | ---: | ---: |
| 1 | 99.3 | 306.0 | 3.08 |
| 2 | 89.0 | 296.5 | 3.33 |
| 3 | 90.0 | 295.4 | 3.28 |
| 4 | 90.2 | 294.3 | 3.26 |
| 5 | 86.0 | 290.0 | 3.37 |

Total (`evaluate_batch`, encode plus forward), ns per evaluation:

| Batch | control237 | control237-w344 | new407 | gen20 | new407/control237 | gen20/control237 | new407/w344 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2565.9 | 2991.8 | 2638.7 | 2783.6 | 1.028 | 1.085 | 0.882 |
| 2 | 2491.3 | 2895.3 | 2535.9 | 2651.0 | 1.018 | 1.064 | 0.876 |
| 3 | 2449.1 | 2877.6 | 2508.8 | 2614.3 | 1.024 | 1.067 | 0.872 |
| 4 | 2433.3 | 2858.3 | 2493.7 | 2574.5 | 1.025 | 1.058 | 0.872 |
| 5 | 2436.7 | 2853.6 | 2488.9 | 2593.4 | 1.021 | 1.064 | 0.872 |

Forward pass (`total - encode`), ns per evaluation:

| Batch | control237 | control237-w344 | new407 | gen20 | new407/control237 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2466.6 | 2892.5 | 2332.7 | 2477.6 | 0.946 |
| 2 | 2402.3 | 2806.3 | 2239.4 | 2354.5 | 0.932 |
| 3 | 2359.1 | 2787.6 | 2213.4 | 2318.9 | 0.938 |
| 4 | 2343.1 | 2768.1 | 2199.4 | 2280.2 | 0.939 |
| 5 | 2350.7 | 2767.6 | 2198.9 | 2303.4 | 0.935 |
| 1, measured directly | 2392.8 | 2833.7 | 2238.4 | 2350.2 | 0.935 |

All 95 % confidence intervals of the medians are within ±0.8 % of the median.
The direct batch-1 forward is 2-5 % below `total - encode` at batch 1
(3.0 / 2.0 / 4.0 / 5.1 % for control237 / w344 / new407 / gen20). The cause
was not measured: both paths allocate an input buffer and a scratch buffer,
so possible contributors are the result `Vec` that only `evaluate_batch`
allocates and run-to-run noise between the two groups.

Reading:

- The 407 input costs 2-3 % more per evaluation than the 237 input at equal
  layer widths (new407 against control237, batch 1-5). The encoding is 3.1-3.4×
  dearer (about +200 ns), and that is the whole difference. The forward pass of
  new407 is 5-7 % *cheaper* than control237's, even though its first layer
  reads 170 more inputs.
- The forward pass does not depend on the input width alone. The kernel skips
  zero inputs and zero hidden activations, so trained weights change the cost.
  new407 and gen20 have the same shape, and gen20's forward is 5 % slower. This
  is as large as the gap between the two inputs, so input width is not what
  decides the forward cost. That the reason is how many hidden units are active
  is an inference from the kernel; it was not measured.
- Against the equal-parameter control (`control237-w344`, 344-wide first
  layer), the 407 nets are 12-13 % cheaper (new407) and 7-10 % cheaper (gen20),
  presumably because of its 344-wide hidden layer feeding the second layer
  (not measured; the kernel skips zero hidden activations, so that layer is
  not dense).
- At equal net, batch 5 against batch 1 saves 5-7 % per evaluation
  (4.6-6.8 %); that the saving is one scratch buffer and one allocation shared
  across the batch is inferred from the code, not measured. Encoding is 3-4 %
  of the total with the 237 input (3.5-3.9 % for control237, 3.0-3.3 % for
  w344) and 11-12 % with the 407 input.

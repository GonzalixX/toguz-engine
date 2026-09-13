# Resultados de rendimiento de `tk-core`

Registro histórico de las mediciones de `benches/movegen.rs`. Cada entrada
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
| Perfil | `bench` (hereda `release`: `lto = "thin"`, `codegen-units = 1`, `debug = 1`) |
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

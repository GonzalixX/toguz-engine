# `selfplay-fixture.tkds` y `selfplay-fixture-v2.tkds`

Dos ficheros `.tkds` reales, generados por `bins/tk-selfplay` (no fabricados
a mano), usados como ancla de contrato entre el escritor Rust
(`crates/tk-formats/src/selfplay_dataset.rs`) y el lector Python
(`tkformats.selfplay_dataset`): ver `test_selfplay_fixture.py` y, del lado
Rust, `crates/tk-formats/src/selfplay_dataset.rs::tests::the_shared_python_fixture_*`.

| fichero | versión del formato | quién lo lee |
| --- | --- | --- |
| `selfplay-fixture.tkds` | 1 (990 bytes/registro) | solo Python |
| `selfplay-fixture-v2.tkds` | 2 (997 bytes/registro) | Python y Rust |

**El fichero de la versión 1 está congelado a propósito.** Desde la Fase 7 el
escritor de Rust solo produce la versión 2 y su lector solo acepta la
versión 2, pero `tkformats.selfplay_dataset` sigue leyendo las dos, y este fichero
es el único artefacto **real** —no sintético— que lo demuestra. No se
regenera: si alguna vez deja de leerse, la compatibilidad hacia atrás se ha
roto de verdad.

Los dos se generaron con la misma orden y la misma semilla, con las opciones
nuevas de la Fase 7 (`--opening-plies`, `--temperature`,
`--temperature-plies`) en su valor por defecto. Por eso
`test_v2_conserva_bit_a_bit_los_campos_que_ya_existian_en_v1` puede afirmar
que los cinco campos que ya existían en la versión 1 valen exactamente lo
mismo en los dos, registro a registro: es la prueba de que subir el formato y
añadir las opciones de diversidad **no cambió ni un bit** del comportamiento
por defecto del autojuego.

Regenerar el de la versión 2 (determinista, misma semilla, mismo resultado
siempre) con, desde la raíz del repositorio:

```
cargo build --release -p tk-selfplay
./target/release/tk-selfplay --rollout --ruleset bestemshi --games 3 --threads 1 --seed 1 --simulations 8 --m 4 --stats --out python/az/tests/fixtures/selfplay-fixture-v2.tkds
```

`--rollout` evita necesitar una red entrenada (arranque en frío); `bestemshi`
(5x5, 50 piedras) y solo 3 partidas mantienen el fichero pequeño
(156 registros, ~152 KiB). Si se regenera, hay que actualizar a mano los
valores concretos que ambos tests afirman (número de registros y los campos
de un par de registros conocidos).

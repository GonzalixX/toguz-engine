# `selfplay-fixture.tkds`

Fichero `.tkds` real, generado por `bins/tk-selfplay` (no fabricado a mano),
usado como ancla de contrato entre el escritor Rust
(`bins/tk-selfplay/src/dataset.rs`) y el lector Python
(`python/az/dataset.py`): ver `test_selfplay_fixture.py` y, del lado Rust,
`bins/tk-selfplay/src/dataset.rs::tests::the_shared_python_fixture_*`.

Regenerar (determinista, misma semilla, mismo resultado siempre) con, desde
la raíz del repositorio:

```
cargo build --release -p tk-selfplay
./target/release/tk-selfplay --rollout --ruleset bestemshi --games 3 --threads 1 --seed 1 --simulations 8 --m 4 --stats --out python/az/tests/fixtures/selfplay-fixture.tkds
```

`--rollout` evita necesitar una red entrenada (arranque en frío); `bestemshi`
(5x5, 50 piedras) y solo 3 partidas mantienen el fichero pequeño
(156 registros, ~150 KiB). Si se regenera, hay que actualizar a mano los
valores concretos que ambos tests afirman (número de registros y los campos
de un par de registros conocidos).

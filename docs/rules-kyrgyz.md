# Reglas: toguz korgool (kirguís)

`Ruleset::kyrgyz()` (`crates/tk-core/src/ruleset.rs`) es hoy, campo a
campo, una copia de `Ruleset::kazakh()`:

```rust
pub const fn kyrgyz() -> Self {
    Self {
        capture_leaves_one: false,
        ..Self::kazakh()
    }
}
```

La única diferencia declarada en el código es el campo
`capture_leaves_one`, y en ambos reglamentos vale `false`. Por eso
`Ruleset::kyrgyz() == Ruleset::kazakh()` (test
`kyrgyz_matches_kazakh_until_q6_is_closed` en `ruleset.rs`) y el perft de
`kyrgyz` reproduce exactamente el árbol de `kazakh` (test
`kyrgyz_matches_kazakh_while_q6_is_open` en `tests/perft.rs`, profundidades
1–6). Todas las reglas de `docs/rules-kazakh.md` aplican tal cual.

## Qué cambiaría si `capture_leaves_one = true`

Es la respuesta a
[Q6](rules-open-questions.md#q6--regla-kirguisa-una-piedra-permanece), la
frase de la Wikipedia en inglés "al capturar piedras de un hoyo, una piedra
permanece". Si se activara, en `make_move` (`crates/tk-core/src/rules.rs`)
una captura dejaría **una piedra** en el hoyo capturado en vez de vaciarlo
del todo:

```rust
if rs.capture_leaves_one {
    self.set_pit(last, 1);
    self.add_to_kazan(mover, stones - 1);
} else {
    self.set_pit(last, 0);
    self.add_to_kazan(mover, stones);
}
```

Es decir, de un hoyo con `n` piedras (par) se capturarían `n - 1`, no `n`, y
el hoyo quedaría con 1 en vez de 0. Ya está implementado y probado (test
`capture_leaves_one_when_the_option_is_set` en `rules.rs`); lo único que
falta para activarlo por defecto es confirmación documental de la
federación. El brief sospecha que la frase original describe en realidad la
regla de siembra común a ambos reglamentos (la primera piedra vuelve al
hoyo vaciado, `docs/rules-kazakh.md` §Siembra), no una regla de captura
distinta — no se ha implementado como tal sin esa confirmación.

## Contexto: Juegos Mundiales Nómadas

El reglamento kirguís es el que se juega en los Juegos Mundiales Nómadas
(Kazán, 2028), el objetivo deportivo del proyecto (brief §0, §2.2). La
competición se disputa por sistema suizo, en equipos de 5 personas (2
hombres, 2 mujeres, 1 entrenador), a 7 rondas.

## Notación: por qué las partidas kirguisas se escriben `[Ruleset "kazakh"]`

`Game::to_tkn` deriva la cabecera `Ruleset` buscando, en el orden de
`RULESET_NAMES` (`["kazakh", "kyrgyz", "kozdatu", "bestemshi"]`), el primer
nombre cuyo `Ruleset::by_name` sea igual **por valor** al de la partida
(`crates/tk-core/src/game.rs`, función `ruleset_name`). Como
`Ruleset::kyrgyz() == Ruleset::kazakh()` mientras Q6 siga abierta, una
partida jugada con `Ruleset::kyrgyz()` se escribe con `[Ruleset "kazakh"]`,
no `[Ruleset "kyrgyz"]` — es el primer nombre que coincide, no una pérdida
de información deliberada. En cuanto Q6 se cierre con `capture_leaves_one =
true` para el kirguís, los dos reglamentos dejan de ser iguales por valor y
`to_tkn` volverá a escribir `[Ruleset "kyrgyz"]` para esas partidas sin
ningún cambio de código. Ver `docs/notation.md` §3.1 y ADR 0008.

# Gráficas de la documentación

Todas se generan con código a partir de los datos de `experiments/`; ninguna se
dibuja a mano ni se retoca después. El generador vive en `python/plots/`
(proyecto `uv` propio, matplotlib) y se vuelve a ejecutar así:

```sh
cd python/plots && uv run python az_campaign.py
```

Cada gráfica se emite en dos variantes, `-light` y `-dark`, pensadas para
incrustarse con `<picture>` y `prefers-color-scheme` de modo que sean legibles
con el tema claro y con el oscuro de GitHub. La variante oscura no es una
inversión automática de la clara: son dos juegos de colores elegidos y
validados por separado contra su propia superficie.

| Fichero | Qué muestra | Datos |
| --- | --- | --- |
| `az-campana-elo-{light,dark}.svg` | Elo de cada generación de la campaña de autojuego AlphaZero (Fase 5) contra el ancla fija `ab-nnue`, con intervalo de confianza del 95 %, más las dos repeticiones con datos nuevos que decidieron la campeona | `experiments/az-campaign-kazakh.csv` y las rondas 9, 12 y 14 de `experiments/az-training.md` |

El corte en la línea entre las generaciones 11 y 12 no es un hueco de datos:
marca que las generaciones 12–15 no continúan el bucle 4–11, sino que son una
segunda tanda arrancada de nuevo desde `az-gen7`, con ventana de repetición de
dos generaciones (ronda 13 de `experiments/az-training.md`).

## Colores

La paleta categórica es azul `#2a78d6` / naranja `#eb6834` en claro y azul
`#3987e5` / naranja `#d95926` en oscuro. El par pasa las seis comprobaciones
de la guía de visualización en los dos modos y con todos los pares en juego:
banda de luminosidad, suelo de croma, separación bajo daltonismo (ΔE 24,7
protan en claro, 26,8 en oscuro; el objetivo es ≥ 8), suelo de visión normal
(ΔE 33,6 y 31,8; el suelo es 15) y contraste ≥ 3:1 contra la superficie.

La identidad de las series nunca depende solo del color: la leyenda está
siempre presente y la campeona lleva además un anillo alrededor de su punto,
que es codificación secundaria y no un matiz distinto.

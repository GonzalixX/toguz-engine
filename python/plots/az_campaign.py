#!/usr/bin/env python3
"""Grafica de la campana de autojuego AlphaZero (Fase 5, ADR 0016).

Lee `experiments/az-campaign-kazakh.csv` --una fila por generacion, con el Elo
contra el ancla fija `ab-nnue` y su intervalo de confianza al 95 %-- y escribe
`docs/img/az-campana-elo-{light,dark}.svg`.

Dos series, y por que:

- **Campana**: cada generacion medida contra el ancla con 32 pares. Es la
  columna `elo_vs_ancla` del CSV.
- **Repeticion**: `az-gen7` y `az-gen13` vueltos a medir contra el mismo ancla
  con 60 pares y datos nuevos (rondas 12 y 14 de `experiments/az-training.md`).
  No estan en el CSV; se declaran abajo con su origen citado. Son el punto de
  la grafica: la marca alta de `az-gen13` no se sostuvo al repetirla y la de
  `az-gen7` si, que es el motivo por el que la campeona es `az-gen7`.

Uso:
    cd python/plots && uv run python az_campaign.py
"""

from __future__ import annotations

import csv
import pathlib

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402  (tras fijar el backend)

ROOT = pathlib.Path(__file__).resolve().parents[2]
CSV_PATH = ROOT / "experiments" / "az-campaign-kazakh.csv"
OUT_DIR = ROOT / "docs" / "img"

# Red de partida de la campana generacional: la ronda 9 la midio contra el
# mismo ancla con 24 pares antes de empezar el bucle.
START = ("partida", -154.1, -303.7, -45.4)

# Repeticiones con datos nuevos y mas pares (60), rondas 12 y 14.
REPEATS = {"7": (164.8, 106.5, 233.4), "13": (46.6, -16.8, 113.3)}

# La campana no es una sola cadena. La ronda 13 arranca una SEGUNDA tanda
# (generaciones 12-15) desde `az-gen7`, no desde `az-gen11`, y con ventana de
# repeticion de 2 generaciones: son dos trayectorias paralelas de cuatro
# vueltas con el mismo origen. Unir 11 con 12 con linea continua sugeriria una
# continuidad que no existe, asi que ese tramo se corta.
BREAK_BEFORE = "12"

CHAMPION = "7"

# Paleta validada con el script de la guia de visualizacion (seis
# comprobaciones, modos claro y oscuro, todos los pares): ver
# `docs/img/README.md`.
THEMES = {
    "light": dict(
        surface="#fcfcfb", text="#0b0b0b", muted="#52514e",
        grid="#e3e2de", zero="#6f6e69", s1="#2a78d6", s2="#eb6834",
    ),
    "dark": dict(
        surface="#1a1a19", text="#ffffff", muted="#c3c2b7",
        grid="#343431", zero="#8d8c85", s1="#3987e5", s2="#d95926",
    ),
}


def load_campaign() -> list[tuple[str, float, float, float]]:
    """Devuelve [(etiqueta, elo, ic_bajo, ic_alto)], con la red de partida delante."""
    rows = [START]
    with CSV_PATH.open(encoding="utf-8") as fh:
        for row in csv.DictReader(fh):
            rows.append((
                row["gen"],
                float(row["elo_vs_ancla"]),
                float(row["elo_lo"]),
                float(row["elo_hi"]),
            ))
    return rows


def render(rows, theme: dict[str, str], out_path: pathlib.Path) -> None:
    labels = [r[0] for r in rows]
    elo = [r[1] for r in rows]
    lo_err = [r[1] - r[2] for r in rows]
    hi_err = [r[3] - r[1] for r in rows]
    xs = list(range(len(rows)))
    index = {lab: i for i, lab in enumerate(labels)}

    fig, ax = plt.subplots(figsize=(11.0, 5.6), dpi=100)
    fig.patch.set_facecolor(theme["surface"])
    ax.set_facecolor(theme["surface"])

    # Rejilla recesiva y solo horizontal: el eje x es ordinal, no continuo.
    ax.set_axisbelow(True)
    ax.yaxis.grid(True, color=theme["grid"], linewidth=1)
    ax.xaxis.grid(False)
    for side in ("top", "right", "left"):
        ax.spines[side].set_visible(False)
    ax.spines["bottom"].set_color(theme["grid"])

    # El cero es el umbral que da sentido a todo el grafico.
    ax.axhline(0, color=theme["zero"], linewidth=1.5, zorder=2)

    # Serie 1: la campana. El salto desde la red de partida va punteado porque
    # es otra medicion, no otra vuelta del bucle.
    ax.plot(xs[:2], elo[:2], color=theme["s1"], linewidth=2,
            linestyle=(0, (4, 3)), alpha=0.55, zorder=3)
    # Dos tramos sin unir: la segunda tanda (12-15) nace de `az-gen7`, no de
    # `az-gen11`, asi que no hay ninguna arista entre 11 y 12 que dibujar.
    brk = index[BREAK_BEFORE]
    ax.plot(xs[1:brk], elo[1:brk], color=theme["s1"], linewidth=2, zorder=3)
    ax.plot(xs[brk:], elo[brk:], color=theme["s1"], linewidth=2, zorder=3)
    ax.errorbar(xs, elo, yerr=[lo_err, hi_err], fmt="none",
                ecolor=theme["s1"], elinewidth=1.5, capsize=3.5,
                capthick=1.5, alpha=0.5, zorder=3)
    ax.plot(xs, elo, "o", markersize=8, color=theme["s1"],
            markeredgecolor=theme["surface"], markeredgewidth=2, zorder=5,
            label="Campaña (32 pares por generación)")

    # Serie 2: las dos repeticiones, desplazadas para no taparse con su punto.
    dx = 0.28
    for gen, (value, lo, hi) in REPEATS.items():
        i = index[gen]
        ax.annotate(
            "", xy=(i + dx, value), xytext=(i, elo[i]),
            arrowprops=dict(arrowstyle="->", color=theme["s2"],
                            linewidth=1.5, linestyle=(0, (2, 2)),
                            shrinkA=6, shrinkB=6, alpha=0.9),
            zorder=4,
        )
        ax.errorbar([i + dx], [value],
                    yerr=[[value - lo], [hi - value]], fmt="none",
                    ecolor=theme["s2"], elinewidth=1.5, capsize=3.5,
                    capthick=1.5, alpha=0.5, zorder=4)
    repeat_x = [index[g] + dx for g in REPEATS]
    repeat_y = [v[0] for v in REPEATS.values()]
    ax.plot(repeat_x, repeat_y, "o", markersize=8, color=theme["s2"],
            markeredgecolor=theme["surface"], markeredgewidth=2, zorder=5,
            label="Repetición con datos nuevos (60 pares)")

    # La campeona, marcada con un anillo: codificacion secundaria, no color.
    champ = index[CHAMPION]
    ax.plot([champ], [elo[champ]], "o", markersize=17, markerfacecolor="none",
            markeredgecolor=theme["s1"], markeredgewidth=1.5, alpha=0.85,
            zorder=4)

    ax.set_xticks(xs)
    ax.set_xticklabels(labels, fontsize=10, color=theme["muted"])
    ax.set_xlim(-0.6, len(rows) - 0.25)
    ax.set_ylim(-340, 360)
    ax.set_yticks(range(-300, 301, 100))
    ax.set_yticklabels([f"{v:+d}" if v else "0" for v in range(-300, 301, 100)],
                       fontsize=10, color=theme["muted"])
    ax.tick_params(length=0, colors=theme["muted"])
    ax.set_xlabel("generación de autojuego", fontsize=11, color=theme["muted"],
                  labelpad=8)

    ax.set_title(
        "La campaña de autojuego, generación a generación",
        fontsize=17, fontweight="bold", color=theme["text"],
        loc="left", pad=34,
    )
    ax.text(
        0, 1.045,
        "Elo contra el ancla fija ab-nnue, con intervalo de confianza del 95 %. "
        "Por encima de 0, la red gana al ancla.",
        transform=ax.transAxes, fontsize=11, color=theme["muted"],
        va="bottom", ha="left",
    )

    legend = ax.legend(loc="lower right", frameon=False, fontsize=10,
                       handletextpad=0.4, borderpad=0.2)
    for text in legend.get_texts():
        text.set_color(theme["muted"])

    # La lectura, escrita en la zona vacia de debajo del cero.
    ax.text(
        0.8, -145,
        "az-gen7 (campeona) sube de +124,5 a +164,8 al repetirla;\n"
        "az-gen13, la marca más alta, cae de +190,8 a +46,6: era ruido.\n"
        "Las generaciones 12-15 son una segunda tanda desde az-gen7,\n"
        "no la continuación de la 11 — de ahí el corte en la línea.",
        fontsize=10.5, color=theme["text"], va="top", ha="left", linespacing=1.55,
    )

    fig.tight_layout()
    fig.savefig(out_path, format="svg", facecolor=theme["surface"])
    plt.close(fig)


def main() -> None:
    rows = load_campaign()
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    for name, theme in THEMES.items():
        path = OUT_DIR / f"az-campana-elo-{name}.svg"
        render(rows, theme, path)
        print(f"escrito {path.relative_to(ROOT)} ({path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()

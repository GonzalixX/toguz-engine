"""README figures (``docs/media``), light and dark, from repository records.

Usage (from ``python/plots``)::

    uv run python readme_figures.py --out ../../docs/media

Two charts, each in a ``-light`` and a ``-dark`` variant for ``<picture>``:

* ``training-curve``: the final self-play campaign against its seed network
  (fixed nodes), read from ``experiments/results`` through ``paper_figures``.
* ``head-to-head``: the champion's decisive matches, figures copied from
  ``experiments/ELO.md`` (never recomputed, never chained: each row is its own
  pairing, as the README table says).
"""

from __future__ import annotations

import argparse
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

import paper_figures as pf

THEMES = {
    "dark": {"bg": "#0d1117", "fg": "#c9d1d9", "muted": "#8b949e", "grid": "#21262d",
             "main": "#58a6ff", "accent": "#f0883e", "ok": "#3fb950", "bands": ("#d29922", "#3fb950", "#db61a2")},
    "light": {"bg": "#ffffff", "fg": "#1f2328", "muted": "#59636e", "grid": "#eaeef2",
              "main": "#0969da", "accent": "#bc4c00", "ok": "#1a7f37", "bands": ("#9a6700", "#1a7f37", "#bf3989")},
}

# (label, detail, elo, lo, hi, kind) -- copied from experiments/ELO.md and the README.
HEAD_TO_HEAD = [
    ("vs classical alpha-beta", "ab-classic · 100 ms · 200 pairs", 627.6, 550.7, 763.0, "rival"),
    ("vs alpha-beta + NNUE", "ab-nnue · 100 ms · 200 pairs", 699.6, 618.6, 851.1, "rival"),
    ("Opening book vs no book", "100 ms · 37 pairs · screening", 285.2, 204.8, 403.8, "feature"),
    ("fb311c-gen10 vs v35c-gen115", "previous champion · 600 pairs", 197.9, 177.1, 220.0, "lineage"),
    ("8 threads vs 1 thread", "100 ms · same net", 120.1, 89.4, 152.6, "feature"),
    ("fb311c-gen20 vs fb311c-gen10", "current champion · 600 pairs", 52.8, 35.9, 70.0, "lineage"),
]


def apply(t: dict) -> None:
    plt.rcParams.update({
        "font.family": "DejaVu Sans", "font.size": 10,
        "axes.facecolor": t["bg"], "figure.facecolor": t["bg"], "savefig.facecolor": t["bg"],
        "axes.edgecolor": t["muted"], "axes.labelcolor": t["fg"], "text.color": t["fg"],
        "xtick.color": t["muted"], "ytick.color": t["muted"],
        "axes.spines.top": False, "axes.spines.right": False,
        "svg.fonttype": "none", "svg.hashsalt": "toguz-readme", "savefig.bbox": "tight",
    })


def save(fig: plt.Figure, path: Path) -> None:
    """Write the SVG with a sans-serif fallback chain for browsers without DejaVu."""
    fig.savefig(path, metadata={"Date": None})
    plt.close(fig)
    svg = path.read_text(encoding="utf-8")
    path.write_text(svg.replace("font-family: 'DejaVu Sans'",
                                "font-family: 'DejaVu Sans', 'Segoe UI', Helvetica, Arial, sans-serif"), encoding="utf-8")


def training_curve(t: dict, out: Path, name: str) -> None:
    pts, old = pf.curve_points(), pf.earlier_champions()
    gens = sorted(pts)
    fig, ax = plt.subplots(figsize=(8, 4.2))
    ax.grid(axis="y", color=t["grid"], lw=0.8)
    ax.set_axisbelow(True)
    ys = [pts[g].elo for g in gens]
    ax.fill_between(gens, [pts[g].lo for g in gens], [pts[g].hi for g in gens], color=t["main"], alpha=0.18, lw=0)
    ax.plot(gens, ys, "o-", color=t["main"], lw=2.4, ms=6, label="final campaign (95 % CI)")
    for (role, e), c in zip(old.items(), t["bands"]):
        ax.axhline(e.elo, color=c, ls="--", lw=1.2)
        ax.text(20.6, e.elo, pf.ROLE_NAMES.get(role, role), color=c, va="center", fontsize=9, clip_on=False)
    ax.axhline(0, color=t["muted"], lw=0.8)
    ax.annotate(f"+{ys[-1]:.0f}", (gens[-1], ys[-1]), textcoords="offset points", xytext=(0, 10),
                ha="center", color=t["main"], fontweight="bold")
    ax.set_xticks(gens)
    ax.set_xlim(1.2, 20.4)
    ax.set_xlabel("Self-play generation (18,000 games each)")
    ax.set_ylabel("Elo vs seed network\n(nodes=1000, 300 pairs)")
    ax.set_title("Self-play training: every generation gated by SPRT, then measured",
                 loc="left", fontsize=12, fontweight="bold", color=t["fg"], pad=12)
    ax.legend(frameon=False, loc="center left", bbox_to_anchor=(0.0, 0.62), labelcolor=t["fg"])
    save(fig, out / name)


def head_to_head(t: dict, out: Path, name: str) -> None:
    rows = HEAD_TO_HEAD[::-1]
    fig, ax = plt.subplots(figsize=(8, 4.2))
    ax.grid(axis="x", color=t["grid"], lw=0.8)
    ax.set_axisbelow(True)
    colors = {"rival": t["accent"], "lineage": t["main"], "feature": t["ok"]}
    for i, (_, _, elo, lo, hi, kind) in enumerate(rows):
        c = colors[kind]
        ax.barh(i, elo, height=0.55, color=c, alpha=0.85)
        ax.plot([lo, hi], [i, i], color=t["fg"], lw=1.4)
        ax.text(hi + 12, i, f"+{elo:.0f}", va="center", color=c, fontweight="bold")
    ax.set_yticks(range(len(rows)))
    ax.set_yticklabels([f"{r[0]}\n{r[1]}" for r in rows], fontsize=9)
    for lbl in ax.get_yticklabels():
        lbl.set_color(t["fg"])
    ax.set_xlim(0, 960)
    ax.set_xlabel("Elo of the first over the second (pairs with swapped colours, 95 % CI)")
    ax.set_title("Head to head: each row is its own fixed pairing, never chained",
                 loc="left", fontsize=12, fontweight="bold", color=t["fg"], pad=12)
    ax.spines["left"].set_visible(False)
    ax.tick_params(axis="y", length=0)
    save(fig, out / name)


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, default=pf.REPO / "docs" / "media")
    out = p.parse_args().out
    out.mkdir(parents=True, exist_ok=True)
    for mode, t in THEMES.items():
        apply(t)
        training_curve(t, out, f"training-curve-{mode}.svg")
        head_to_head(t, out, f"head-to-head-{mode}.svg")


if __name__ == "__main__":
    main()

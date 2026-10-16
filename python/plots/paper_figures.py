"""Publication figures of the paper (``docs/paper/figures``), from repository records.

Usage (from ``python/plots``)::

    uv run python paper_figures.py --out ../../docs/paper/figures

Reads arena result JSONs (``experiments/results/*.json``, ``matches[0]``) and the
opening-book analysis under ``experiments/paper/book/``; writes one SVG and one
PDF per figure. Missing optional result files are skipped so the script can be
re-run when later measurements land. Light on CPU: plain matplotlib only.
"""

from __future__ import annotations

import argparse
import json
import math
import re
from dataclasses import dataclass
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.patches import Circle, FancyArrowPatch, Rectangle  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
RESULTS = REPO / "experiments" / "results"
BOOK = REPO / "experiments" / "paper" / "book"

# Okabe-Ito colour-blind-safe palette.
BLUE, ORANGE, GREEN, VERMILION, SKY, PURPLE, GREY = (
    "#0072B2", "#E69F00", "#009E73", "#D55E00", "#56B4E9", "#CC79A7", "#7F7F7F",
)

GAMES_PER_GENERATION = 18_000
CURVE_GENERATIONS = tuple(range(2, 21, 2))
EARLIER_CHAMPIONS = ("v34-gen60", "v35b-gen75", "v35c-gen115")
# Role names used in the paper (draft Table A1).
ROLE_NAMES = {"v34-gen60": "Previous champion A", "v35b-gen75": "Previous champion B", "v35c-gen115": "Previous champion C"}
# Shambayev (habr.com/ru/articles/800993), best to worst, as listed in
# experiments/log/2026-10-10-book-fb311c-gen20.md.
HUMAN_ORDER = ("76", "43", "87", "21", "32", "54", "65", "98", "19")


@dataclass(frozen=True)
class Elo:
    """An Elo estimate with its 95 % confidence interval and pair count."""

    elo: float
    lo: float
    hi: float
    pairs: int

    @property
    def err(self) -> tuple[float, float]:
        """Distances to the lower and upper bounds (for ``errorbar``)."""
        return (self.elo - self.lo, self.hi - self.elo)


def load_match(path: Path) -> Elo:
    """Read ``matches[0]`` of an arena result JSON as an :class:`Elo`."""
    m = json.loads(Path(path).read_text(encoding="utf-8"))["matches"][0]
    lo, hi = m["elo_ci95"]
    return Elo(float(m["elo"]), float(lo), float(hi), int(m["pairs"]))


def pentanomial_elo(penta: list[int]) -> Elo:
    """Elo and 95 % interval from a pentanomial count, as the arena computes them
    (normal approximation on the pair score, bounds mapped through the logistic)."""
    n = sum(penta)
    values = (0.0, 0.25, 0.5, 0.75, 1.0)
    s = sum(c * v for c, v in zip(penta, values)) / n
    se = math.sqrt(sum(c * (v - s) ** 2 for c, v in zip(penta, values)) / n / n)

    def elo(x: float) -> float:
        return -400 * math.log10(1 / x - 1)

    return Elo(elo(s), elo(s - 1.96 * se), elo(s + 1.96 * se), n)


def load_combined(paths: list[Path]) -> Elo:
    """One match played in several resumed segments: sum the pentanomials."""
    penta = [0] * 5
    for path in paths:
        m = json.loads(Path(path).read_text(encoding="utf-8"))["matches"][0]
        penta = [a + b for a, b in zip(penta, m["pentanomial"])]
    return pentanomial_elo(penta)


def load_optional(path: Path) -> Elo | None:
    """Like :func:`load_match` but ``None`` when the file does not exist yet."""
    return load_match(path) if Path(path).is_file() else None


def curve_points(results: Path = RESULTS) -> dict[int, Elo]:
    """Final-campaign generations (even, 2..20) against the seed network."""
    out: dict[int, Elo] = {}
    for g in CURVE_GENERATIONS:
        p = Path(results) / f"2026-10-10-paper-curve-fb311c-gen{g}-vs-fb38-new407-n1000.json"
        if p.is_file():
            out[g] = load_match(p)
    return out


def earlier_champions(results: Path = RESULTS) -> dict[str, Elo]:
    """The three earlier champions against the same seed network."""
    out: dict[str, Elo] = {}
    for name in EARLIER_CHAMPIONS:
        p = Path(results) / f"2026-10-10-paper-curve-{name}-vs-fb38-new407-n1000.json"
        if p.is_file():
            out[name] = load_match(p)
    return out


def budget_points(results: Path = RESULTS) -> tuple[Elo | None, dict[int, Elo]]:
    """Residual net vs champion: the fixed-nodes point and {movetime ms: Elo}."""
    nodes = load_optional(Path(results) / "2026-10-09-3.6-fb36-res3-vs-fb311c-gen20-n1000.json")
    clock: dict[int, Elo] = {}
    for ms in (100, 300, 1000, 3000):
        for stem in (
            f"2026-10-09-3.6-fb36-res3-vs-fb311c-gen20-movetime{ms}",
            f"2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime{ms}",
        ):
            e = load_optional(Path(results) / f"{stem}.json")
            if e is not None:
                clock[ms] = e
                break
    long = [Path(results) / f"2026-10-15-res3-vs-gen20-movetime10000-reserve-{part}.json" for part in ("p1-20", "p21-50")]
    if all(p.is_file() for p in long):
        clock[10000] = load_combined(long)
    return nodes, clock


def first_move_values(jsonl: Path = BOOK / "fb311c-gen20-v1.1.jsonl") -> dict[str, float]:
    """Root entries of the book dump: first move -> value (weight / 10000, White's view)."""
    for line in Path(jsonl).read_text(encoding="utf-8").splitlines():
        row = json.loads(line)
        if row["ply"] == 0:
            return {mv: w / 10000.0 for mv, w in row["entries"]}
    raise ValueError("no root entry in book dump")


def old_book_ranks(analysis: Path = BOOK / "analysis.txt") -> dict[str, int]:
    """Rank (1 = best) of each first move in the old ``az-gen7`` book."""
    text = Path(analysis).read_text(encoding="utf-8")
    sec = text.split("== Root, old book", 1)[1].split("==", 1)[0]
    moves = re.findall(r"^\s+(\d\d)\s+[+-]?\d+\.\d+", sec, flags=re.M)
    return {mv: i + 1 for i, mv in enumerate(moves)}


def human_ranks() -> dict[str, int]:
    """Rank (1 = best) of each first move in Shambayev's listing."""
    return {mv: i + 1 for i, mv in enumerate(HUMAN_ORDER)}


@dataclass(frozen=True)
class Ablation:
    """One row of the ablation forest plot.

    Rows with ``json_stem`` are read from that result file at run time; rows
    with a ``literal`` copy the value from the cited log (combined legs or
    partial files that no single JSON holds).
    """

    label: str
    protocol: str  # "nodes" or "clock"
    json_stem: str | None
    literal: Elo | None
    log: str


ABLATIONS: tuple[Ablation, ...] = (
    Ablation("407-wide input (nodes=1000)", "nodes", "2026-10-05-fb-3.8-new407-vs-control237-n1000", None, "2026-10-06-roadmap-3.8-move-features"),
    Ablation("Margin loss (nodes=1000)", "nodes", None, Elo(18.3, 5.7, 30.9, 1200), "2026-10-06-roadmap-3.14-margin-loss"),
    Ablation("EMA of weights (nodes=1000)", "nodes", "2026-09-27-ema-vs-raw-n1000", None, "2026-09-27-roadmap-3.7-ema"),
    Ablation("Visit-dependent c_base (180k nodes)", "nodes", "2026-10-05-fb-4.7-cbase2000-vs-const-n180k", None, "2026-10-07-roadmap-4.7-confirmation"),
    Ablation("Visit-dependent c_base (750k nodes)", "nodes", "2026-10-05-fb-4.7-cbase2000-vs-const-n750k", None, "2026-10-07-roadmap-4.7-confirmation"),
    Ablation("Tree reuse (nodes=8600)", "nodes", "2026-09-27-reuse-vs-fresh-n8600", None, "2026-09-27-roadmap-4.1-tree-reuse"),
    Ablation("Campaign preset (nodes=1000)", "nodes", "2026-10-05-fb-3.11-treatment-vs-control-n1000", None, "2026-10-06-roadmap-3.11-campaign-preset"),
    Ablation("407-wide input (100 ms)", "clock", "2026-10-05-fb-3.8-new407-vs-control237-movetime100", None, "2026-10-06-roadmap-3.8-move-features"),
    Ablation("Result-valued terminals (100 ms)", "clock", "2026-10-07-terminal-result-vs-margin-movetime100", None, "2026-10-07-mcts-terminal-value-screen"),
    Ablation("8 threads (100 ms)", "clock", "2026-10-05-fb-4.3-t8-vs-t1-movetime100", None, "2026-10-08-roadmap-4.3-threads"),
    Ablation("8 threads (1000 ms)", "clock", None, Elo(65.0, 23.8, 108.1, 100), "2026-10-08-roadmap-4.3-threads"),
    Ablation("int8 trunk (100 ms)", "clock", "2026-10-09-3.21-int8-vs-f32-movetime100", None, "roadmap 3.21"),
    Ablation("Residual network (100 ms)", "clock", "2026-10-09-3.6-fb36-res3-vs-fb311c-gen20-movetime100", None, "2026-10-09-roadmap-3.6-res3"),
)


def ablation_value(a: Ablation, results: Path = RESULTS) -> Elo | None:
    """Value of a row: from its result JSON when it has one, else the literal."""
    if a.json_stem is not None:
        return load_optional(Path(results) / f"{a.json_stem}.json")
    return a.literal


def style() -> None:
    """Global matplotlib style: one font, light chart furniture."""
    plt.rcParams.update({
        "font.family": "DejaVu Sans", "font.size": 9, "axes.titlesize": 10,
        "axes.spines.top": False, "axes.spines.right": False,
        "axes.linewidth": 0.8, "svg.fonttype": "none", "pdf.fonttype": 42,
        "figure.dpi": 120, "savefig.bbox": "tight",
        # Byte-stable output: re-running the script changes only what the data changes.
        "svg.hashsalt": "toguz-paper",
    })


def save(fig: plt.Figure, out: Path, name: str) -> None:
    """Write ``name`` as SVG and the same figure as PDF."""
    out.mkdir(parents=True, exist_ok=True)
    fig.savefig(out / name, metadata={"Date": None})
    fig.savefig(out / Path(name).with_suffix(".pdf"), metadata={"CreationDate": None})
    plt.close(fig)


def fig_training_curve(out: Path, results: Path = RESULTS) -> None:
    """Figure 2: Elo of each generation vs the seed network."""
    pts, old = curve_points(results), earlier_champions(results)
    fig, ax = plt.subplots(figsize=(6.4, 3.8))
    gens = sorted(pts)
    ax.errorbar(gens, [pts[g].elo for g in gens],
                yerr=[[pts[g].err[0] for g in gens], [pts[g].err[1] for g in gens]],
                fmt="o-", color=BLUE, capsize=3, lw=1.4, ms=4, label="final campaign")
    for (name, e), c in zip(old.items(), (ORANGE, GREEN, PURPLE)):
        ax.axhline(e.elo, color=c, ls="--", lw=1)
        ax.axhspan(e.lo, e.hi, color=c, alpha=0.10, lw=0)
        ax.text(20.7, e.elo, ROLE_NAMES.get(name, name), color=c, va="center", fontsize=8, clip_on=False)
    ax.axhline(0, color="black", lw=0.6)
    ax.set_xlabel("Training generation of the final campaign")
    ax.set_ylabel("Elo vs seed network (nodes=1000, 300 pairs, 95 % CI)")
    ax.set_xticks(range(2, 21, 2))
    ax.set_xlim(1, 20.5)
    top = ax.secondary_xaxis(
        "top", functions=(lambda g: g * GAMES_PER_GENERATION / 1000,
                          lambda k: k * 1000 / GAMES_PER_GENERATION))
    top.set_xlabel("Cumulative self-play games (thousands)")
    top.spines["top"].set_visible(True)
    ax.legend(frameon=False, loc="upper left")
    save(fig, out, "fig2-training-curve.svg")


def time_fit(clock: dict[int, Elo]) -> tuple[float, float]:
    """Pre-specified fit of Section 7.5: weighted least squares of Elo on
    log10(seconds), weights 1/SE^2 with SE = CI width / (2 * 1.96).
    Returns (intercept at 1 s, slope per decade)."""
    xs = [math.log10(ms / 1000) for ms in clock]
    ys = [clock[ms].elo for ms in clock]
    ws = [(2 * 1.96 / (clock[ms].hi - clock[ms].lo)) ** 2 for ms in clock]
    sw = sum(ws)
    mx = sum(w * x for w, x in zip(ws, xs)) / sw
    my = sum(w * y for w, y in zip(ws, ys)) / sw
    slope = sum(w * (x - mx) * (y - my) for w, x, y in zip(ws, xs, ys)) / sum(w * (x - mx) ** 2 for w, x in zip(ws, xs))
    return my - slope * mx, slope


def fig_strength_vs_budget(out: Path, results: Path = RESULTS) -> None:
    """Figure 3: residual network vs champion across search budgets."""
    nodes, clock = budget_points(results)
    fig, (a0, a1) = plt.subplots(1, 2, sharey=True, figsize=(6.4, 3.6),
                                 gridspec_kw={"width_ratios": [1, 4], "wspace": 0.06})
    if nodes is not None:
        a0.errorbar([0], [nodes.elo], yerr=[[nodes.err[0]], [nodes.err[1]]],
                    fmt="s", color=VERMILION, capsize=3, ms=5)
    a0.set_xticks([0], ["1000\nnodes"])
    a0.set_xlim(-0.6, 0.6)
    a0.axhline(0, color="black", lw=0.6)
    a0.set_ylabel("Elo of residual net vs champion (95 % CI)")
    ms = sorted(clock)
    # The 10 s cell was played later, on another build (time reserve, Table 4
    # note): an open marker, and the fit is drawn with and without it.
    main = [m for m in ms if m <= 3000]
    if main:
        a1.errorbar(main, [clock[m].elo for m in main],
                    yerr=[[clock[m].err[0] for m in main], [clock[m].err[1] for m in main]],
                    fmt="o", color=BLUE, capsize=3, ms=5)
    if 10000 in clock:
        c = clock[10000]
        a1.errorbar([10000], [c.elo], yerr=[[c.err[0]], [c.err[1]]],
                    fmt="o", mfc="white", color=BLUE, capsize=3, ms=5)
    grid = [70, 15000]
    if len(main) >= 3:
        a, b = time_fit({m: clock[m] for m in main})
        a1.plot(grid, [a + b * math.log10(t / 1000) for t in grid], "--", color=BLUE, lw=1.0,
                label=f"fit, 100 ms-3 s: {b:+.1f} Elo per decade")
    if len(main) >= 3 and 10000 in clock:
        a, b = time_fit(clock)
        a1.plot(grid, [a + b * math.log10(t / 1000) for t in grid], ":", color=BLUE, lw=1.0,
                label=f"fit with 10 s: {b:+.1f} Elo per decade")
    if len(main) >= 3:
        a1.legend(loc="upper left", frameon=False, fontsize=8)
    a1.axhline(0, color="black", lw=0.6)
    a1.set_xscale("log")
    a1.set_xticks([100, 300, 1000, 3000, 10000], ["100", "300", "1000", "3000", "10000"])
    a1.minorticks_off()
    a1.set_xlim(70, 15000)
    a1.set_xlabel("Time per move (ms, log scale)")
    a1.tick_params(axis="y", left=False)
    a1.spines["left"].set_visible(False)
    save(fig, out, "fig3-strength-vs-budget.svg")


def fig_ablations(out: Path, results: Path = RESULTS) -> None:
    """Figure 4: forest plot of ablation Elo, grouped by protocol."""
    rows: list[tuple[str, str, Elo]] = []
    for a in ABLATIONS:
        v = ablation_value(a, results)
        if v is not None:
            rows.append((a.label, a.protocol, v))
    fig, ax = plt.subplots(figsize=(6.6, 0.32 * len(rows) + 1.6))
    y, ticks, labels, last = 0.0, [], [], None
    for label, proto, e in rows:
        if last is not None and proto != last:
            y += 0.8
        last = proto
        c = BLUE if proto == "nodes" else VERMILION
        ax.errorbar([e.elo], [-y], xerr=[[e.err[0]], [e.err[1]]], fmt="o", color=c, capsize=3, ms=4.5)
        ax.text(e.hi + 4, -y, f"{e.elo:+.1f}".replace("-", "−"), va="center", fontsize=8, color=c)
        ticks.append(-y)
        labels.append(label)
        y += 1
    ax.axvline(0, color="black", lw=0.6)
    ax.set_yticks(ticks, labels)
    ax.set_xlabel("Elo effect of the change (95 % CI)")
    ax.set_xlim(None, max(e.hi for _, _, e in rows) + 30)
    ax.plot([], [], "o", color=BLUE, label="fixed nodes")
    ax.plot([], [], "o", color=VERMILION, label="clock (movetime)")
    ax.legend(frameon=False, loc="lower right")
    save(fig, out, "fig4-ablations.svg")


def fig_first_moves(out: Path) -> None:
    """Figure 5: book value of each first move with human and old-book ranks."""
    vals = first_move_values()
    order = sorted(vals, key=vals.get, reverse=True)
    old, human = old_book_ranks(), human_ranks()
    fig, ax = plt.subplots(figsize=(6.6, 3.8))
    colours = [BLUE if vals[m] >= 0 else VERMILION for m in order]
    ax.bar(range(len(order)), [vals[m] for m in order], color=colours, width=0.65)
    for i, m in enumerate(order):
        v = vals[m]
        ax.text(i, v + (0.02 if v >= 0 else -0.02), f"{v:+.2f}".replace("-", "−"), ha="center",
                va="bottom" if v >= 0 else "top", fontsize=8)
        ax.annotate(f"human {human[m]}\nold {old[m]}", xy=(i, 0), xycoords=("data", "axes fraction"),
                    xytext=(0, -26), textcoords="offset points", ha="center", va="top",
                    fontsize=7.5, color=GREY)
    ax.set_xticks(range(len(order)), order)
    ax.axhline(0, color="black", lw=0.6)
    ax.set_ylim(-0.95, 0.3)
    ax.set_xlabel("First move (White's pit), ordered by v1 book value", labelpad=30)
    ax.set_ylabel("Book value (completed Q, White's view)")
    save(fig, out, "fig5-first-moves.svg")


def fig_board(out: Path) -> None:
    """Figure 1: schematic of the board, pits, kazans and sowing direction."""
    fig, ax = plt.subplots(figsize=(7.2, 3.4))
    ax.set_xlim(-1.2, 10.4)
    ax.set_ylim(-1.6, 4.6)
    ax.set_aspect("equal")
    ax.axis("off")
    r = 0.42
    for i in range(9):
        x = i + 0.5
        ax.add_patch(Circle((x, 0.6), r, fc="#f3e3c3", ec="black", lw=0.8))
        ax.text(x, 0.6, "9", ha="center", va="center", fontsize=10)
        ax.text(x, 0.05, str(i + 1), ha="center", va="top", fontsize=8, color=GREY)
        ax.add_patch(Circle((x, 3.0), r, fc="#d9e4ee", ec="black", lw=0.8))
        ax.text(x, 3.0, "9", ha="center", va="center", fontsize=10)
        # Black numbers its pits from its own left, i.e. right to left here.
        ax.text(x, 3.55, str(9 - i), ha="center", va="bottom", fontsize=8, color=GREY)
    ax.add_patch(Rectangle((2.6, 1.35), 2.0, 0.9, fc="#f3e3c3", ec="black", lw=0.8))
    ax.add_patch(Rectangle((5.4, 1.35), 2.0, 0.9, fc="#d9e4ee", ec="black", lw=0.8))
    ax.text(3.6, 1.8, "White kazan", ha="center", va="center", fontsize=8)
    ax.text(6.4, 1.8, "Black kazan", ha="center", va="center", fontsize=8)
    ax.text(-0.8, 0.6, "White", ha="center", va="center", fontsize=9, rotation=90)
    ax.text(-0.8, 3.0, "Black", ha="center", va="center", fontsize=9, rotation=90)
    arrow = {"arrowstyle": "-|>", "mutation_scale": 14, "color": ORANGE, "lw": 1.8}
    ax.add_patch(FancyArrowPatch((0.5, -0.45), (8.5, -0.45), **arrow))
    ax.add_patch(FancyArrowPatch((9.75, 0.6), (9.75, 3.0), connectionstyle="arc3,rad=-0.35", **arrow))
    ax.add_patch(FancyArrowPatch((8.5, 4.35), (0.5, 4.35), **arrow))
    ax.text(4.5, -0.8, "Sowing runs counter-clockwise; the first stone goes back into the origin pit.",
            ha="center", va="top", fontsize=8, color="black")
    save(fig, out, "fig1-board.svg")


def main() -> None:
    """Command-line entry point."""
    ap = argparse.ArgumentParser(description="Regenerate the paper figures.")
    ap.add_argument("--out", type=Path, default=REPO / "docs" / "paper" / "figures")
    args = ap.parse_args()
    style()
    fig_board(args.out)
    fig_training_curve(args.out)
    fig_strength_vs_budget(args.out)
    fig_ablations(args.out)
    fig_first_moves(args.out)
    print(f"figures written to {args.out}")


if __name__ == "__main__":
    main()

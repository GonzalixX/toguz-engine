"""Paper statistics (docs/plans/paper.md items 5 and 6).

Two outputs, both written under ``--out-dir`` (default ``experiments/paper``):

* ``selfplay-stats.csv`` / ``.md``: per-file game statistics of the archived
  self-play datasets (``.tksp``), read through ``tkformats`` with a memmap and
  in small chunks, so a 3.5 GB file never sits in RAM.
* ``compute.csv`` / ``.md``: wall-clock accounting of the training campaigns
  (``experiments/*-campaign-kazakh.csv`` + ``*-campaign-config.json``) and of
  the measurement matches (``experiments/results/*.json``, key ``elapsed_s``).

Conventions used for the self-play statistics:

* The random opening plies (``--opening-plies``) are played but **not
  recorded**, so a game's first record has ``ply == opening_plies``. A game's
  length is ``last recorded ply + 1`` (absolute half-moves, opening included).
* Every position after the opening is recorded (one record per ply), which
  ``recorded_fraction`` verifies.
* Each record's ``result`` is from the mover's perspective; the side to move
  is the parity of ``ply`` (white moves on even plies). The game's colour
  outcome is derived from its first record.
"""

from __future__ import annotations

import argparse
import csv
import json
import re
from collections import defaultdict
from pathlib import Path

import numpy as np

REPO_ROOT = Path(__file__).resolve().parents[2]
CHUNK = 20_000  # records per memmap read (~34 MB for 407-wide records)

STATS_COLUMNS = [
    "file", "campaign", "generation", "version", "input_len", "games", "positions",
    "len_mean", "len_median", "len_p90", "len_max", "recorded_fraction",
    "white_win", "draw", "black_win", "decisive_rate", "mean_abs_margin",
    "sign_mismatch_games", "split_game_ids",
    "tz_white", "tz_black", "tz_both", "tz_none",
    "tz_white_ply_q1", "tz_white_ply_median", "tz_white_ply_q3",
    "tz_black_ply_q1", "tz_black_ply_median", "tz_black_ply_q3",
]

AZ_INPUT_LEN = 407
# 407-wide layout (docs/az-encoding.md): one-hot of the side to move's own tuzdik
# at 180..189, of the rival's at 189..198; all zero when there is none.
OWN_TZ = slice(180, 189)
RIVAL_TZ = slice(189, 198)


# --------------------------------------------------------------------------- pure functions


def parse_dataset_name(name: str) -> tuple[str, int | None]:
    """Campaign prefix and generation from a file name, e.g.
    ``selfplay-fb311c-gen10.tksp`` -> ``("fb311c", 10)``; no ``-genN`` suffix
    gives the stem (without ``selfplay-``) and ``None``."""
    stem = name.removesuffix(".tksp").removeprefix("selfplay-")
    m = re.fullmatch(r"(.+?)-gen(\d+)", stem)
    if m:
        return m.group(1), int(m.group(2))
    return stem, None


def game_boundaries(game_id: np.ndarray, ply: np.ndarray, has_game_id: bool) -> np.ndarray:
    """Start index of every game, assuming a game's records are contiguous.

    With a version 2 file a game starts where ``game_id`` changes; a version 1
    file has no ids, so a game starts where ``ply`` does not increase.
    """
    n = len(ply)
    if n == 0:
        return np.zeros(0, dtype=np.int64)
    if has_game_id:
        change = game_id[1:] != game_id[:-1]
    else:
        change = ply[1:] <= ply[:-1]
    return np.concatenate([[0], np.flatnonzero(change) + 1]).astype(np.int64)


def aggregate_games(
    game_id: np.ndarray,
    ply: np.ndarray,
    result: np.ndarray,
    margin: np.ndarray,
    has_game_id: bool = True,
) -> dict[str, np.ndarray]:
    """Collapse per-position columns into per-game arrays.

    Returns ``first_ply``, ``last_ply``, ``n_records``, ``white_result``
    (+1 white won, 0 draw, -1 black won), ``abs_margin`` (final stone margin,
    from the first record), ``sign_mismatch`` (margin sign contradicts the
    result) and ``length`` (``last_ply + 1``).
    """
    starts = game_boundaries(game_id, ply, has_game_id)
    ends = np.append(starts[1:], len(ply)) - 1
    first_ply = ply[starts].astype(np.int64)
    last_ply = ply[ends].astype(np.int64)
    first_result = result[starts].astype(np.int64)
    first_margin = margin[starts].astype(np.int64)
    white_moves = (first_ply % 2) == 0
    white_result = np.where(white_moves, first_result, -first_result)
    mismatch = (first_margin != 0) & (np.sign(first_margin) != first_result)
    return {
        "first_ply": first_ply,
        "last_ply": last_ply,
        "n_records": (ends - starts + 1).astype(np.int64),
        "white_result": white_result,
        "abs_margin": np.abs(first_margin),
        "sign_mismatch": mismatch,
        "length": last_ply + 1,
    }


def tuzdik_colours(
    ply: np.ndarray, own: np.ndarray, rival: np.ndarray
) -> tuple[np.ndarray, np.ndarray]:
    """Map side-to-move-relative tuzdik flags to ``(white, black)`` flags.

    White moves on even plies: there ``own`` is White's and ``rival`` Black's;
    on odd plies the roles are swapped.
    """
    white_moves = (ply % 2) == 0
    return np.where(white_moves, own, rival), np.where(white_moves, rival, own)


def tuzdik_first_plies(
    starts: np.ndarray, ply: np.ndarray, white_tz: np.ndarray, black_tz: np.ndarray
) -> tuple[np.ndarray, np.ndarray]:
    """Per game, the ply of the first recorded position in which White (Black)
    owns a tuzdik; ``-1`` when the side never has one.

    ``white_tz``/``black_tz`` are per-record booleans already mapped from the
    side-to-move-relative encoding. A record at ply ``p`` shows the position
    *before* move ``p``, so the value is the ply at which the tuzdik is first
    visible (creation move ply + 1); a tuzdik already present in a game's first
    recorded position (made during the unrecorded opening) reports that first ply.
    """
    if len(starts) == 0:
        return np.zeros(0, dtype=np.int64), np.zeros(0, dtype=np.int64)
    big = np.iinfo(np.int64).max
    out = []
    for flag in (white_tz, black_tz):
        first = np.minimum.reduceat(np.where(flag, ply.astype(np.int64), big), starts)
        out.append(np.where(first == big, -1, first))
    return out[0], out[1]


def _quartiles(plies: np.ndarray) -> tuple:
    if len(plies) == 0:
        return "", "", ""
    q = np.percentile(plies, [25, 50, 75])
    return float(q[0]), float(q[1]), float(q[2])


def summarise_tuzdik(white_first: np.ndarray, black_first: np.ndarray) -> dict:
    """Shares of games with a White/Black/both/no tuzdik and the quartiles of the
    first-appearance ply of each side (over the games where it appears)."""
    if len(white_first) == 0:
        return {}
    w = white_first >= 0
    b = black_first >= 0
    wq = _quartiles(white_first[w])
    bq = _quartiles(black_first[b])
    return {
        "tz_white": float(w.mean()), "tz_black": float(b.mean()),
        "tz_both": float((w & b).mean()), "tz_none": float((~w & ~b).mean()),
        "tz_white_ply_q1": wq[0], "tz_white_ply_median": wq[1], "tz_white_ply_q3": wq[2],
        "tz_black_ply_q1": bq[0], "tz_black_ply_median": bq[1], "tz_black_ply_q3": bq[2],
    }


def summarise_games(g: dict[str, np.ndarray]) -> dict[str, float | int]:
    """Headline statistics of the per-game arrays of ``aggregate_games``."""
    n = len(g["length"])
    if n == 0:
        return {"games": 0, "positions": 0}
    span = (g["last_ply"] - g["first_ply"] + 1).sum()
    wr = g["white_result"]
    return {
        "games": n,
        "positions": int(g["n_records"].sum()),
        "len_mean": float(g["length"].mean()),
        "len_median": float(np.median(g["length"])),
        "len_p90": float(np.percentile(g["length"], 90)),
        "len_max": int(g["length"].max()),
        "recorded_fraction": float(g["n_records"].sum() / span),
        "white_win": float((wr == 1).mean()),
        "draw": float((wr == 0).mean()),
        "black_win": float((wr == -1).mean()),
        "decisive_rate": float((wr != 0).mean()),
        "mean_abs_margin": float(g["abs_margin"].mean()),
        "sign_mismatch_games": int(g["sign_mismatch"].sum()),
    }


# --------------------------------------------------------------------------- self-play stats


def read_columns(path: Path) -> tuple[dict[str, np.ndarray], object]:
    """Copy the needed columns of a ``.tksp`` file in chunks. For 407-wide files
    also ``own_tz``/``rival_tz``: per-record booleans, side-to-move-relative."""
    from tkformats.selfplay_dataset import open_tksp_memmap

    mm = open_tksp_memmap(path)
    n = len(mm)
    gid = np.empty(n, dtype=np.int64)
    ply = np.empty(n, dtype=np.int64)
    res = np.empty(n, dtype=np.int16)
    mar = np.empty(n, dtype=np.int16)
    wide = mm.input_len == AZ_INPUT_LEN
    own = np.zeros(n, dtype=bool)
    rival = np.zeros(n, dtype=bool)
    for i in range(0, n, CHUNK):
        rows = mm.records[i : i + CHUNK]
        j = i + len(rows)
        ply[i:j] = rows["ply"]
        res[i:j] = rows["result"]
        mar[i:j] = rows["margin"]
        gid[i:j] = rows["game_id"] if mm.has_game_id else -1
        if wide:
            inp = rows["input"]
            own[i:j] = inp[:, OWN_TZ].any(axis=1)
            rival[i:j] = inp[:, RIVAL_TZ].any(axis=1)
    cols = {"game_id": gid, "ply": ply, "result": res, "margin": mar}
    if wide:
        cols.update(own_tz=own, rival_tz=rival)
    return cols, mm


def dataset_row(path: Path) -> dict:
    """One CSV row for a dataset file."""
    cols, mm = read_columns(path)
    g = aggregate_games(cols["game_id"], cols["ply"], cols["result"], cols["margin"], mm.has_game_id)
    campaign, gen = parse_dataset_name(path.name)
    row = summarise_games(g)
    if "own_tz" in cols:
        white_tz, black_tz = tuzdik_colours(cols["ply"], cols["own_tz"], cols["rival_tz"])
        starts = game_boundaries(cols["game_id"], cols["ply"], mm.has_game_id)
        row.update(summarise_tuzdik(*tuzdik_first_plies(starts, cols["ply"], white_tz, black_tz)))
    split = 0
    if mm.has_game_id:
        split = int(len(g["length"]) - len(np.unique(cols["game_id"])))
    row.update(
        file=path.name, campaign=campaign, generation=gen if gen is not None else "",
        version=mm.version, input_len=mm.input_len, split_game_ids=split,
    )
    del mm
    return row


def fmt(row: dict, key: str, spec: str) -> str:
    """Format ``row[key]`` with ``spec``, empty when absent."""
    v = row.get(key, "")
    return format(v, spec) if v != "" and v is not None else ""


def stats_markdown(rows: list[dict], skipped: list[str] | None = None) -> str:
    """Markdown summary of the self-play statistics."""

    def table(sel: list[dict]) -> list[str]:
        out = [
            "| file | games | positions | len mean | median | p90 | white | draw | black | decisive | mean abs margin |",
            "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
        ]
        for r in sel:
            out.append(
                f"| {r['file']} | {r['games']} | {r['positions']} | {fmt(r,'len_mean','.1f')} | "
                f"{fmt(r,'len_median','.0f')} | {fmt(r,'len_p90','.0f')} | {fmt(r,'white_win','.3f')} | "
                f"{fmt(r,'draw','.3f')} | {fmt(r,'black_win','.3f')} | {fmt(r,'decisive_rate','.3f')} | "
                f"{fmt(r,'mean_abs_margin','.1f')} |"
            )
        return out

    def tz_table(sel: list[dict]) -> list[str]:
        out = [
            "| file | white | black | both | none | white ply q1/med/q3 | black ply q1/med/q3 |",
            "|---|---:|---:|---:|---:|---:|---:|",
        ]
        for r in sel:
            if "tz_white" not in r:
                out.append(f"| {r['file']} | n/a (input {r['input_len']} wide) | | | | | |")
                continue
            wp = "/".join(fmt(r, f"tz_white_ply_{k}", ".0f") for k in ("q1", "median", "q3"))
            bp = "/".join(fmt(r, f"tz_black_ply_{k}", ".0f") for k in ("q1", "median", "q3"))
            out.append(
                f"| {r['file']} | {fmt(r,'tz_white','.3f')} | {fmt(r,'tz_black','.3f')} | "
                f"{fmt(r,'tz_both','.3f')} | {fmt(r,'tz_none','.3f')} | {wp} | {bp} |"
            )
        return out

    lineage = [r for r in rows if r["campaign"] == "fb311c" and r["generation"] != "" and r["generation"] >= 10]
    lineage.sort(key=lambda r: r["generation"])
    tg = sum(r["games"] for r in rows)
    tp = sum(r["positions"] for r in rows)
    lines = [
        "# Self-play game statistics",
        "",
        "Generated by `python/plots/paper_stats.py` from the archived `.tksp` datasets "
        "(`data/archive/datasets/kazakh/`). Rates are over games.",
        "",
        f"Total: {len(rows)} files, {tg} games, {tp} positions.",
        "",
        "## Notes",
        "",
        "- **Opening randomisation affects the first-player figures.** The fb311c campaign "
        "plays the first 4 plies uniformly at random and samples moves with temperature 1 up to "
        "ply 12 (`experiments/fb311c-campaign-config.json`); earlier campaigns used other "
        "settings. The random plies are not recorded, so the first record of a game is at ply "
        "`opening_plies`. White/black win rates are therefore the outcome of games from a "
        "random, not a balanced, opening, played by a stochastic policy, and are not the "
        "first-player advantage of the game under best play.",
        "- Game length is `last recorded ply + 1` (half-moves, random opening included). "
        "Every ply after the opening is recorded (`recorded_fraction` in the CSV is 1.0 when so).",
        "- White/black is derived from the first record: `result` is from the mover's view and "
        "the mover is white on even plies.",
        *(
            [f"- Skipped, not in the `.tksp` format (pre-magic legacy files): {', '.join(skipped)}."]
            if skipped
            else []
        ),
        "- Datasets older than the archive (before 2026-10-09) are mostly gone, so campaigns "
        "v33-v35 and fb311c gens 1-9 are partial or absent.",
        "",
        "## Champion lineage (fb311c, generation 10 and later)",
        "",
        *table(lineage),
        "",
        "## Tuzdik frequency and time of creation (407-wide datasets only)",
        "",
        "Share of games in which White / Black owns a tuzdik at some recorded position, "
        "and quartiles of the ply at which it is first visible (creation move ply + 1; "
        "over the games that have one). 237-wide datasets are skipped (n/a): their encoding "
        "is not read here. The side-to-move-relative slots (`docs/az-encoding.md`, "
        "`180..198`) are mapped to colours by ply parity. A tuzdik made during the "
        "unrecorded random opening shows at the game's first recorded ply.",
        "",
        *tz_table(lineage),
        "",
        "## All files",
        "",
        *table(rows),
        "",
        "## Tuzdik, all files",
        "",
        *tz_table(rows),
        "",
    ]
    return "\n".join(lines)


def run_selfplay(datasets_dir: Path, out_dir: Path, pattern: str = "*.tksp") -> list[dict]:
    """Compute and write the self-play statistics."""
    from tkformats.selfplay_dataset import TkspError

    rows: list[dict] = []
    skipped: list[str] = []
    for p in sorted(datasets_dir.glob(pattern)):
        print(f"[stats] {p.name}", flush=True)
        try:
            rows.append(dataset_row(p))
        except TkspError as e:
            print(f"  skipped (unreadable by tkformats): {str(e)[:100]}", flush=True)
            skipped.append(p.name)
    rows.sort(key=lambda r: (r["campaign"], r["generation"] if r["generation"] != "" else -1))
    with open(out_dir / "selfplay-stats.csv", "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=STATS_COLUMNS, extrasaction="ignore")
        w.writeheader()
        for r in rows:
            w.writerow({k: (round(v, 5) if isinstance(v, float) else v) for k, v in r.items()})
    (out_dir / "selfplay-stats.md").write_text(stats_markdown(rows, skipped), encoding="utf-8")
    return rows


# --------------------------------------------------------------------------- compute accounting


def _num(s: str | None) -> float | None:
    try:
        return float(s)  # type: ignore[arg-type]
    except (TypeError, ValueError):
        return None


def campaign_row(csv_path: Path, config_path: Path | None) -> dict:
    """Compute-accounting row of one campaign CSV (+ optional config)."""
    with open(csv_path, newline="", encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    cfg = json.loads(config_path.read_text()) if config_path and config_path.exists() else {}
    sp = cfg.get("selfplay", {})
    secs = [_num(r.get("segundos")) for r in rows]
    known = [s for s in secs if s is not None]
    pos = [_num(r.get("posiciones_gen") or r.get("posiciones")) or 0 for r in rows]
    games_per_gen = sp.get("games")
    gens = [int(r["gen"]) for r in rows]
    wall_h = sum(known) / 3600
    threads = sp.get("threads")
    return {
        "campaign": csv_path.name.removesuffix("-campaign-kazakh.csv"),
        "first_gen": min(gens), "last_gen": max(gens), "generations": len(rows),
        "generations_without_seconds": len(rows) - len(known),
        "wall_hours": round(wall_h, 3),
        "wall_hours_estimated": round(sum(known) / len(known) * len(rows) / 3600, 3) if known else "",
        "games_per_gen_config": games_per_gen if games_per_gen is not None else "",
        "games": games_per_gen * len(rows) if games_per_gen else "",
        "positions": int(sum(pos)),
        "simulations": sp.get("simulations", ""),
        "threads": threads if threads is not None else "",
        "thread_hours_upper": round(wall_h * threads, 2) if threads else "",
        "config_generations": f"{cfg['generations']['first']}-{cfg['generations']['last']}" if cfg else "",
    }


def measurement_by_month(results_dir: Path) -> list[dict]:
    """Sum ``elapsed_s`` of the arena result JSONs, grouped by month of the file name."""
    acc: dict[str, list[float]] = defaultdict(lambda: [0.0, 0])
    for p in sorted(results_dir.glob("*.json")):
        try:
            d = json.loads(p.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, UnicodeDecodeError):
            continue
        if not isinstance(d, dict) or "elapsed_s" not in d:
            continue
        m = re.match(r"(\d{4}-\d{2})", p.name)
        key = m.group(1) if m else "undated"
        acc[key][0] += float(d["elapsed_s"])
        acc[key][1] += 1
    return [
        {"month": k, "files": int(v[1]), "wall_hours": round(v[0] / 3600, 2)}
        for k, v in sorted(acc.items())
    ]


def machines(runs_dir: Path) -> list[dict]:
    """Distinct hardware descriptions found in ``runs/*/*/machine.json``."""
    seen: dict[tuple, dict] = {}
    for p in sorted(runs_dir.glob("*/*/machine.json")):
        d = json.loads(p.read_text())
        key = (d.get("cpu_model"), d.get("logical_cores"), d.get("ram_gb"), d.get("gpu"))
        seen.setdefault(key, {k: d.get(k) for k in ("os", "cpu_model", "logical_cores", "ram_gb", "gpu")})
    return list(seen.values())


def compute_markdown(camps: list[dict], meas: list[dict], mach: list[dict]) -> str:
    """Markdown compute report."""
    tw = sum(c["wall_hours"] for c in camps)
    tg = sum(c["games"] for c in camps if c["games"] != "")
    tp = sum(c["positions"] for c in camps)
    tm = sum(m["wall_hours"] for m in meas)
    te = sum(c["wall_hours_estimated"] for c in camps if c["wall_hours_estimated"] != "")
    lines = [
        "# Compute accounting",
        "",
        "Generated by `python/plots/paper_stats.py`.",
        "",
        "## Machine",
        "",
    ]
    for m in mach:
        lines.append(
            f"- {m['cpu_model']}, {m['logical_cores']} logical cores, {m['ram_gb']} GB RAM, "
            f"GPU {m['gpu']}, {m['os']}"
        )
    lines += [
        "",
        "One laptop; every campaign ran on it (self-play on the CPU with the in-process Rust "
        "network, training on the GPU, gates on the CPU).",
        "",
        "## Training campaigns (self-play + training + gate, per generation)",
        "",
        "| campaign | gens | wall h | games | positions | sims | threads | gens without seconds |",
        "|---|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for c in camps:
        lines.append(
            f"| {c['campaign']} | {c['first_gen']}-{c['last_gen']} ({c['generations']}) | {c['wall_hours']:.2f} | "
            f"{c['games']} | {c['positions']} | {c['simulations']} | {c['threads']} | "
            f"{c['generations_without_seconds']} |"
        )
    lines += [
        "",
        f"**Totals:** {sum(c['generations'] for c in camps)} generations, {tw:.1f} h wall-clock "
        f"({tw / 24:.1f} days) recorded; {te:.1f} h if the generations "
        f"without `segundos` cost their campaign's mean; {tg} games, {tp} positions.",
        "",
        "## Measurement compute (arena matches, `experiments/results/*.json`)",
        "",
        "| month | result files | wall h (sum of elapsed_s) |",
        "|---|---:|---:|",
    ]
    for m in meas:
        lines.append(f"| {m['month']} | {m['files']} | {m['wall_hours']:.2f} |")
    lines += [
        f"| **total** | {sum(m['files'] for m in meas)} | {tm:.2f} |",
        "",
        "## Caveats and what is NOT covered",
        "",
        "- Wall-clock only. `thread_hours_upper` in the CSV is wall x configured self-play threads, "
        "an upper bound (the training and gate phases do not use that many threads; GPU hours are "
        "not separated from the CPU phases, and the CSV has only the per-generation total).",
        "- Games per generation come from the campaign config, which is overwritten when a campaign "
        "is resumed, so it describes the last run; generations before `config_generations` are "
        "assumed to have used the same number of games. Positions are exact (CSV `posiciones_gen`).",
        "- `segundos` is `n/d` for some generations (counted in the last column, contributing 0 h).",
        "- Matches in `experiments/results/` are summed by file; matches that ran concurrently "
        "(fixed-node runs sharing the machine) overlap, so the sum over-states elapsed time. "
        "Result files without `elapsed_s` and `.tkn`/game files are not counted.",
        "- Not covered: the NNUE (`ab-nnue`) generation and training, tablebase generation, "
        "classical-engine tuning (SPSA), perft and benchmarks, `experiments/log` ad-hoc runs "
        "with no result JSON, failed or discarded runs, development builds and tests, and idle "
        "waiting time.",
        "- The `az` and `az-p7` campaigns used the older `.tkds` / 237-wide pipeline.",
        "",
    ]
    return "\n".join(lines)


def run_compute(exp_dir: Path, out_dir: Path) -> tuple[list[dict], list[dict]]:
    """Compute and write the compute accounting."""
    camps = []
    for c in sorted(exp_dir.glob("*-campaign-kazakh.csv")):
        cfg = exp_dir / c.name.replace("-campaign-kazakh.csv", "-campaign-config.json")
        camps.append(campaign_row(c, cfg))
    meas = measurement_by_month(exp_dir / "results")
    mach = machines(exp_dir / "batch" / "runs")
    cols = list(camps[0].keys())
    with open(out_dir / "compute.csv", "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=cols)
        w.writeheader()
        w.writerows(camps)
        for m in meas:
            w.writerow({"campaign": f"measurement-{m['month']}", "wall_hours": m["wall_hours"]})
    (out_dir / "compute.md").write_text(compute_markdown(camps, meas, mach), encoding="utf-8")
    return camps, meas


def main() -> None:
    """CLI entry point."""
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--datasets-dir", type=Path, default=REPO_ROOT / "data/archive/datasets/kazakh")
    ap.add_argument("--experiments-dir", type=Path, default=REPO_ROOT / "experiments")
    ap.add_argument("--out-dir", type=Path, default=REPO_ROOT / "experiments/paper")
    ap.add_argument("--glob", default="*.tksp", help="dataset file glob inside --datasets-dir")
    ap.add_argument("--skip-selfplay", action="store_true")
    ap.add_argument("--skip-compute", action="store_true")
    a = ap.parse_args()
    a.out_dir.mkdir(parents=True, exist_ok=True)
    if not a.skip_compute:
        camps, meas = run_compute(a.experiments_dir, a.out_dir)
        print(
            f"campaign hours {sum(c['wall_hours'] for c in camps):.1f}, "
            f"measurement hours {sum(m['wall_hours'] for m in meas):.1f}"
        )
    if not a.skip_selfplay:
        rows = run_selfplay(a.datasets_dir, a.out_dir, a.glob)
        print(f"{sum(r['games'] for r in rows)} games, {sum(r['positions'] for r in rows)} positions")


if __name__ == "__main__":
    main()

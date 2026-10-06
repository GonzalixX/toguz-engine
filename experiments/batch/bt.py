#!/usr/bin/env python
"""Helpers of the final measurement batch (stdlib only).

Used by `batch.sh` and `status.py`; never run by hand except for debugging.
Subcommands: `header`, `net-width`, `arena-record`, `train-record`,
`summarize`. Everything a run records lives under its run directory
(`experiments/batch/runs/<step>/<mode>-<UTC>/`):

* `phases.tsv`   one row per measured phase (unit, units done, seconds, ...);
* `results.tsv`  one row per arena match (agents, pairs, Elo and CI, seconds);
* `monitor.csv`  the resource sampler's rows;
* `summary.json` written by `summarize` when the run ends.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import os
import platform
import struct
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

# A validation row costs two forward passes (raw weights and EMA) and no
# backward pass, against one forward+backward for a training row. One forward
# is about a third of forward+backward, so a validation row weighs ~2/3 of a
# training row. An assumption of the projection, not a measurement.
VAL_WEIGHT = 2.0 / 3.0

PHASE_COLS = [
    "name", "kind", "unit", "done_units", "seconds", "full_units", "scale",
    "pilot_conc", "full_conc", "overhead_s", "start_utc", "end_utc", "note",
]
RESULT_COLS = ["phase", "out", "a", "b", "tc", "pairs", "elo", "lo", "hi", "elapsed_s", "skipped"]
MONITOR_COLS = [
    "utc", "cpu_pct", "ram_used_gb", "ram_total_gb", "gpu_util_pct", "gpu_mem_mb", "gpu_power_w",
]

# .tksp header: magic(4) version(4) ruleset(1) input_len(4) policy_len(4)
# record_count(8) checksum(4) = 29 bytes; one record is
# 4 * (input_len + policy_len) + 13 bytes (crates/tk-formats).
TKSP_HEADER_LEN = 29


def utc_parse(text: str) -> datetime:
    """Parse the `YYYY-mm-ddTHH:MM:SSZ` stamps the shell writes."""
    return datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)


def utc_now() -> str:
    """Current UTC time in the shell's stamp format."""
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


# --------------------------------------------------------------------------
# Small file readers
# --------------------------------------------------------------------------


def tksp_header(path: Path) -> dict:
    """Read a `.tksp` header and check the file length against it."""
    size = path.stat().st_size
    with open(path, "rb") as fh:
        head = fh.read(TKSP_HEADER_LEN)
    if len(head) < TKSP_HEADER_LEN or head[:4] != b"TKSP":
        raise ValueError(f"{path}: not a TKSP file")
    input_len = struct.unpack("<I", head[9:13])[0]
    policy_len = struct.unpack("<I", head[13:17])[0]
    record_count = struct.unpack("<Q", head[17:25])[0]
    record_len = 4 * (input_len + policy_len) + 13
    complete = size == TKSP_HEADER_LEN + record_count * record_len
    return {
        "record_count": record_count,
        "input_len": input_len,
        "policy_len": policy_len,
        "bytes": size,
        "complete": complete,
    }


def safetensors_input_width(path: Path) -> int:
    """First-layer input width (`trunk.0.weight`) read from a safetensors header."""
    with open(path, "rb") as fh:
        (n,) = struct.unpack("<Q", fh.read(8))
        header = json.loads(fh.read(n))
    return int(header["trunk.0.weight"]["shape"][1])


def read_tsv(path: Path, cols: list[str]) -> list[dict]:
    """Rows of a headerless TSV written by the shell helpers (missing file = none)."""
    rows: list[dict] = []
    if not path.is_file():
        return rows
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            line = line.rstrip("\n")
            if not line:
                continue
            parts = line.split("\t")
            parts += [""] * (len(cols) - len(parts))
            rows.append(dict(zip(cols, parts)))
    return rows


def append_tsv(path: Path, row: list) -> None:
    """Append one tab-separated row."""
    with open(path, "a", encoding="utf-8") as fh:
        fh.write("\t".join("" if x is None else str(x) for x in row) + "\n")


def _num(text: str):
    try:
        return float(text)
    except (TypeError, ValueError):
        return None


def read_monitor(path: Path) -> list[dict]:
    """Parse `monitor.csv` into rows with a datetime and float-or-None columns."""
    rows: list[dict] = []
    if not path.is_file():
        return rows
    with open(path, encoding="utf-8", newline="") as fh:
        for rec in csv.DictReader(fh):
            try:
                t = utc_parse(rec["utc"])
            except (KeyError, ValueError):
                continue
            row = {"t": t}
            for col in MONITOR_COLS[1:]:
                row[col] = _num(rec.get(col, ""))
            rows.append(row)
    return rows


def stats(rows: list[dict], col: str) -> tuple[float | None, float | None]:
    """(mean, max) of a monitor column over the rows that have it."""
    vals = [r[col] for r in rows if r.get(col) is not None]
    if not vals:
        return None, None
    return sum(vals) / len(vals), max(vals)


def resources(rows: list[dict]) -> dict:
    """Resource means and maxima over a window of monitor rows."""
    cpu_mean, cpu_max = stats(rows, "cpu_pct")
    ram_mean, ram_max = stats(rows, "ram_used_gb")
    _, ram_total = stats(rows, "ram_total_gb")
    gpu_mean, gpu_max = stats(rows, "gpu_util_pct")
    _, vram_max = stats(rows, "gpu_mem_mb")
    pw_mean, pw_max = stats(rows, "gpu_power_w")
    out = {
        "samples": len(rows),
        "cpu_mean_pct": cpu_mean,
        "cpu_max_pct": cpu_max,
        "ram_mean_gb": ram_mean,
        "ram_max_gb": ram_max,
        "ram_total_gb": ram_total,
        "gpu_util_mean_pct": gpu_mean,
        "gpu_util_max_pct": gpu_max,
        "gpu_mem_max_mb": vram_max,
        "gpu_power_mean_w": pw_mean,
        "gpu_power_max_w": pw_max,
    }
    return {k: (round(v, 2) if isinstance(v, float) else v) for k, v in out.items()}


# --------------------------------------------------------------------------
# Machine information
# --------------------------------------------------------------------------


def _run(cmd: list[str]) -> str:
    try:
        out = subprocess.run(cmd, capture_output=True, text=True, timeout=30, check=False)
        return out.stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def machine_info() -> dict:
    """CPU model, logical cores, RAM, GPU and OS of this machine."""
    info: dict = {"os": platform.platform(), "logical_cores": os.cpu_count()}
    cpu = ""
    ram_gb = None
    if os.name == "nt":
        cpu = _run(["powershell", "-NoProfile", "-Command", "(Get-CimInstance Win32_Processor).Name"])
        mem = _run(["powershell", "-NoProfile", "-Command",
                    "(Get-CimInstance Win32_OperatingSystem).TotalVisibleMemorySize"])
        if mem.isdigit():
            ram_gb = round(int(mem) / 1048576, 1)
    else:
        try:
            with open("/proc/cpuinfo", encoding="utf-8") as fh:
                for line in fh:
                    if line.lower().startswith("model name"):
                        cpu = line.split(":", 1)[1].strip()
                        break
            with open("/proc/meminfo", encoding="utf-8") as fh:
                for line in fh:
                    if line.startswith("MemTotal:"):
                        ram_gb = round(int(line.split()[1]) / 1048576, 1)
                        break
        except OSError:
            pass
    info["cpu_model"] = cpu.splitlines()[0] if cpu else None
    info["ram_gb"] = ram_gb
    gpu = _run(["nvidia-smi", "--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])
    info["gpu"] = gpu.splitlines()[0].strip() if gpu else None
    info["git_commit"] = _run(["git", "rev-parse", "--short", "HEAD"]) or None
    return info


# --------------------------------------------------------------------------
# arena-record
# --------------------------------------------------------------------------


def cmd_arena_record(args: argparse.Namespace) -> int:
    """Append the matches of one or more result JSONs to `results.tsv`.

    Prints `<pairs> <elapsed_s>` (sums over the given files) on stdout.
    """
    run_dir = Path(args.run_dir)
    total_pairs = 0
    total_elapsed = 0.0
    for name in args.json:
        path = Path(name)
        with open(path, encoding="utf-8") as fh:
            data = json.load(fh)
        cfg = data.get("config", {})
        n_matches = max(1, len(data["matches"]))
        for m in data["matches"]:
            ci = m.get("elo_ci95") or [None, None]
            elapsed = m.get("elapsed_s")
            if elapsed is None:
                elapsed = (data.get("elapsed_s") or 0.0) / n_matches
            append_tsv(run_dir / "results.tsv", [
                args.phase, path.stem, m.get("a"), m.get("b"), cfg.get("time_control"),
                m.get("pairs"),
                None if m.get("elo") is None else round(m["elo"], 2),
                None if ci[0] is None else round(ci[0], 2),
                None if ci[1] is None else round(ci[1], 2),
                round(elapsed, 1), "1" if args.skipped else "",
            ])
            elo = m.get("elo")
            elo_txt = "n/a" if elo is None else f"{elo:+.1f}"
            ci_txt = "" if ci[0] is None or ci[1] is None else f" [{ci[0]:+.1f}, {ci[1]:+.1f}]"
            print(f"RESULT {path.stem}: {m.get('a')} vs {m.get('b')}  "
                  f"{m.get('pairs')} pairs  Elo {elo_txt}{ci_txt}  "
                  f"pentanomial {m.get('pentanomial')}  ({elapsed:.0f} s)", file=sys.stderr)
            total_pairs += int(m.get("pairs") or 0)
            total_elapsed += float(elapsed)
    print(total_pairs, round(total_elapsed, 1))
    return 0


# --------------------------------------------------------------------------
# train-record
# --------------------------------------------------------------------------


def _flag(tokens: list[str], name: str, cast=float):
    """Value of `--name X` in a token list, or None."""
    for i, tok in enumerate(tokens):
        if tok == name and i + 1 < len(tokens):
            return cast(tokens[i + 1])
        if tok.startswith(name + "="):
            return cast(tok.split("=", 1)[1])
    return None


def full_train_units(full_args: str, counts: list[int]) -> tuple[float, float, float]:
    """Units of the FULL training: (units, epoch rows, epochs).

    One unit is a training row seen once, plus `VAL_WEIGHT` per validation row
    per epoch. Everything comes from the arguments the full run will use and
    the record counts of its dataset files (`counts`, oldest first; the last
    one is the newest generation).
    """
    tokens = full_args.split()
    total = sum(counts)
    val_fraction = _flag(tokens, "--val-fraction") or 0.1
    n_val = round(total * val_fraction)
    n_train = total - n_val
    cap = _flag(tokens, "--window-max-records", int)
    if cap is not None:
        n_train = min(n_train, cap)
    epoch_rows = n_train
    spnr = _flag(tokens, "--samples-per-new-row")
    if spnr is not None:
        budget = max(1, round(spnr * counts[-1]))
        epochs = budget / epoch_rows
    else:
        epochs = _flag(tokens, "--epochs", int) or 16
    units = (epoch_rows + VAL_WEIGHT * n_val) * epochs
    return units, epoch_rows, epochs


def cmd_train_record(args: argparse.Namespace) -> int:
    """Append one training phase to `phases.tsv` from `<out>.train.json`.

    Pilot units: rows actually trained plus weighted validation rows, per
    epoch actually run; seconds: the sum of the epoch durations; the rest of
    the run (start-up, window caching, export) goes to `overhead_s`. Full
    units come from `--full-args` and `--full-datasets`.
    """
    with open(args.train_json, encoding="utf-8") as fh:
        data = json.load(fh)
    meta = data["metadata"]
    split = meta["split"]
    epochs = data["epochs"]
    n_val = split["n_val"]
    seconds = 0.0
    units = 0.0
    for ep in epochs:
        rec = ep.get("train_records") or {}
        rows = rec.get("samples_trained") or rec.get("total") or split["n_train"]
        units += rows + VAL_WEIGHT * n_val
        seconds += ep["duration_seconds"]
    overhead = max(0.0, meta["duration_seconds"] - seconds)
    full_units = ""
    counts: list[int] = []
    if args.full_datasets:
        counts = [tksp_header(Path(p))["record_count"] for p in args.full_datasets]
    elif args.full_window_rows and args.full_newest_rows:
        counts = [max(0, args.full_window_rows - args.full_newest_rows), args.full_newest_rows]
    if args.full_args is not None and counts:
        full_units = f"{full_train_units(args.full_args, counts)[0] * args.full_multiplier:.0f}"
    device = meta.get("device")
    note = f"device={device}; gpu={meta.get('gpu_name')}; rows/epoch={split['n_train']}; " \
           f"val={n_val}; epochs_run={len(epochs)}"
    t1 = args.end_utc or utc_now()
    t0 = args.start_utc or datetime.fromtimestamp(
        datetime.now(timezone.utc).timestamp() - meta["duration_seconds"], timezone.utc
    ).strftime("%Y-%m-%dT%H:%M:%SZ")
    append_tsv(Path(args.run_dir) / "phases.tsv", [
        args.phase, "train", "row-epoch", f"{units:.0f}", f"{seconds:.3f}", full_units, 1, 1, 1,
        f"{overhead:.1f}", t0, t1, note,
    ])
    print(f"TRAIN {args.phase}: {units:.0f} weighted row-epochs in {seconds:.1f} s "
          f"(+{overhead:.1f} s start-up/export), device {device}", file=sys.stderr)
    if device != "cuda":
        print(f"WARNING: {args.phase} trained on {device}, not on the GPU", file=sys.stderr)
    return 0


# --------------------------------------------------------------------------
# summarize
# --------------------------------------------------------------------------


def phase_rows(run_dir: Path) -> list[dict]:
    """Phases of a run with units, rates and (pilot) projection filled in."""
    meta = load_json(run_dir / "meta.json") or {}
    mode = meta.get("mode")
    monitor = read_monitor(run_dir / "monitor.csv")
    out = []
    for row in read_tsv(run_dir / "phases.tsv", PHASE_COLS):
        done = _num(row["done_units"]) or 0.0
        secs = _num(row["seconds"]) or 0.0
        full = _num(row["full_units"])
        scale = _num(row["scale"]) or 1.0
        overhead = _num(row["overhead_s"]) or 0.0
        pilot_conc = _num(row["pilot_conc"]) or 1.0
        full_conc = _num(row["full_conc"]) or 1.0
        per_unit = secs / done if done > 0 else None
        projected = None
        if mode == "pilot" and full and done > 0:
            # An arena runs one pair per worker thread, so a pilot of fewer pairs
            # than threads under-uses the machine: scale by the concurrency ratio.
            projected = overhead + full / done * secs * scale * (pilot_conc / full_conc)
        window = []
        try:
            t0, t1 = utc_parse(row["start_utc"]), utc_parse(row["end_utc"])
            window = [r for r in monitor if t0 <= r["t"] <= t1]
        except ValueError:
            pass
        res = resources(window) if window else {}
        out.append({
            "name": row["name"],
            "kind": row["kind"],
            "unit": row["unit"],
            "units_done": done,
            "seconds": round(secs, 1),
            "seconds_per_unit": None if per_unit is None else round(per_unit, 4),
            "full_units": full,
            "scale": scale,
            "pilot_concurrency": pilot_conc,
            "full_concurrency": full_conc,
            "overhead_s": round(overhead, 1),
            "projected_full_s": None if projected is None else round(projected),
            "note": row["note"],
            "cpu_mean_pct": res.get("cpu_mean_pct"),
            "cpu_max_pct": res.get("cpu_max_pct"),
            "ram_max_gb": res.get("ram_max_gb"),
            "gpu_util_mean_pct": res.get("gpu_util_mean_pct"),
            "gpu_mem_max_mb": res.get("gpu_mem_max_mb"),
            "gpu_power_mean_w": res.get("gpu_power_mean_w"),
            "samples": res.get("samples", 0),
        })
    return out


def under_use_flags(phases: list[dict], res: dict, machine: dict | None) -> list[str]:
    """Human-readable hints that the machine is under-used or over-subscribed."""
    flags: list[str] = []
    for ph in phases:
        cpu = ph.get("cpu_mean_pct")
        gpu = ph.get("gpu_util_mean_pct")
        if ph.get("samples", 0) < 2:
            continue
        kind, name = ph.get("kind"), ph["name"]
        if kind == "arena-nodes" and cpu is not None and cpu < 60 and name in ("c750k", "cell11"):
            flags.append(f"{name}: long-tree arena at mean CPU {cpu:.0f} % (< 60 %): these cells are RAM-bound "
                         "(two trees of up to 1 GiB per game); raise THREADS_ARENA_LONG only if peak RAM "
                         "stays below ~12 GB, otherwise leave it")
        elif kind == "arena-nodes" and cpu is not None and cpu < 60:
            flags.append(f"{name}: fixed-node arena at mean CPU {cpu:.0f} % (< 60 %): "
                         "raise THREADS_ARENA (or THREADS_PANEL) in config.sh")
        if kind == "selfplay" and cpu is not None and cpu < 60:
            flags.append(f"{name}: self-play at mean CPU {cpu:.0f} % (< 60 %): "
                         "raise THREADS_SELFPLAY in config.sh")
        if kind == "train":
            if gpu is None:
                flags.append(f"{name}: no GPU sample (nvidia-smi absent or the net trained on CPU)")
            elif gpu < 50:
                flags.append(f"{name}: training at mean GPU util {gpu:.0f} % (< 50 %): "
                             "data-loading bottleneck (disk or window cache); check run.log "
                             "for the device and the dataset path, and that nothing else is reading the disk")
        if kind == "arena-clock" and cpu is not None and cpu > 90:
            flags.append(f"{name}: clock match at mean CPU {cpu:.0f} % (> 90 %): oversubscribed, "
                         "lower THREADS_CLOCK; the result is not trustworthy under a clock")
    total = (res.get("ram_total_gb") or (machine or {}).get("ram_gb"))
    if total and res.get("ram_max_gb") and res["ram_max_gb"] > 0.9 * total:
        flags.append(f"RAM peaked at {res['ram_max_gb']:.1f} of {total:.1f} GB (> 90 %): "
                     "lower the threads of the heaviest phase")
    return flags


def load_json(path: Path):
    """JSON file or None."""
    try:
        with open(path, encoding="utf-8") as fh:
            return json.load(fh)
    except (OSError, ValueError):
        return None


def build_summary(run_dir: Path) -> dict:
    """Assemble the summary of a run from its files (also used for live runs)."""
    meta = load_json(run_dir / "meta.json") or {}
    code_txt = (run_dir / "exit_code").read_text().strip() if (run_dir / "exit_code").is_file() else None
    exit_code = int(code_txt) if code_txt not in (None, "") else None
    start = meta.get("start_utc")
    end_file = run_dir / "end_utc"
    end_utc = end_file.read_text().strip() if end_file.is_file() else None
    end = end_utc or (utc_now() if exit_code is None else None)
    duration = None
    if start and end:
        duration = int((utc_parse(end) - utc_parse(start)).total_seconds())
    monitor = read_monitor(run_dir / "monitor.csv")
    phases = phase_rows(run_dir)
    res = resources(monitor)
    projected = None
    if meta.get("mode") == "pilot":
        parts = [p["projected_full_s"] for p in phases if p["projected_full_s"] is not None]
        unprojected = [p["name"] for p in phases if p["projected_full_s"] is None]
        projected = {
            "seconds": sum(parts) if parts else None,
            "hours": round(sum(parts) / 3600, 2) if parts else None,
            "phases_without_projection": unprojected,
            "caveat": "per-phase full units / pilot units x pilot seconds; small pilots "
                      "overestimate tail effects and underestimate long-tree costs",
        }
    machine = load_json(run_dir / "machine.json")
    results = []
    for r in read_tsv(run_dir / "results.tsv", RESULT_COLS):
        results.append({
            "phase": r["phase"], "out": r["out"], "a": r["a"], "b": r["b"], "tc": r["tc"],
            "pairs": _num(r["pairs"]), "elo": _num(r["elo"]), "lo": _num(r["lo"]),
            "hi": _num(r["hi"]), "elapsed_s": _num(r["elapsed_s"]), "skipped": bool(r["skipped"]),
        })
    state = "running"
    if exit_code is not None:
        state = "done" if exit_code == 0 else "failed"
    return {
        "step": meta.get("step"),
        "mode": meta.get("mode"),
        "start_utc": start,
        "end_utc": end_utc,
        "duration_s": duration,
        "exit_code": exit_code,
        "state": state,
        "units": [
            {k: p[k] for k in ("name", "unit", "units_done", "seconds", "seconds_per_unit")}
            for p in phases
        ],
        "phases": phases,
        "projected_full": projected,
        "results": results,
        "resources": res,
        "machine": machine,
        "flags": under_use_flags(phases, res, machine),
        "git_commit": meta.get("git_commit") or (machine or {}).get("git_commit"),
        "run_dir": str(run_dir),
    }


def cmd_summarize(args: argparse.Namespace) -> int:
    """Write `summary.json` (and `machine.json` if absent) for a finished run."""
    run_dir = Path(args.run_dir)
    if not (run_dir / "machine.json").is_file():
        with open(run_dir / "machine.json", "w", encoding="utf-8") as fh:
            json.dump(machine_info(), fh, indent=2)
    summary = build_summary(run_dir)
    with open(run_dir / "summary.json", "w", encoding="utf-8") as fh:
        json.dump(summary, fh, indent=2)
        fh.write("\n")
    proj = summary["projected_full"]
    if proj and proj["seconds"]:
        print(f"PROJECTION: full run ~ {proj['hours']} h "
              f"({proj['seconds']} s) from this pilot; see {run_dir}/summary.json")
    for flag in summary["flags"]:
        print(f"FLAG: {flag}")
    return 0



# --------------------------------------------------------------------------
# Resume checks: an existing output is only skipped if it was made by the
# recipe that is being asked for now.
# --------------------------------------------------------------------------

# train_az.py defaults of the flags a batch step may set (python/az/train_az.py).
TRAIN_DEFAULTS = {
    "lr": 1e-3, "value_mix": 0.0, "lr_schedule": "constant", "w_margin": 0.2,
    "w_policy": 1.0, "w_value": 1.0, "w_result": 1.0,
    "samples_per_new_row": None,
    "window_max_records": None, "val_fraction": 0.1, "weight_decay": 0.01,
    "seed": 0, "batch_size": 1024, "ema_decay": 0.9995, "patience": 5,
}
TRAIN_STR_FLAGS = {"lr_schedule"}


def parse_train_args(text: str) -> dict:
    """`--value-mix 0.75 --epochs 6 ...` as {key: value} with train_az's key names."""
    out: dict = {}
    toks = text.split()
    i = 0
    while i < len(toks):
        tok = toks[i]
        if not tok.startswith("--"):
            i += 1
            continue
        name, eq, val = tok[2:].partition("=")
        key = name.replace("-", "_")
        if not eq:
            i += 1
            val = toks[i] if i < len(toks) else ""
        out[key] = val if key in TRAIN_STR_FLAGS else _cast_num(val)
        i += 1
    return out


def _cast_num(text: str):
    try:
        return int(text)
    except ValueError:
        try:
            return float(text)
        except ValueError:
            return text


def _same(a, b) -> bool:
    if isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool):
        return math.isclose(float(a), float(b), rel_tol=1e-9, abs_tol=1e-12)
    return a == b


def _norm_path(p: str) -> str:
    return os.path.basename(p.replace("\\", "/"))


def cmd_check_train(args: argparse.Namespace) -> int:
    """Exit 1 (with the differences) if `<out>.train.json` was not made by this recipe."""
    data = load_json(Path(args.train_json))
    if data is None:
        print(f"cannot read {args.train_json}")
        return 1
    meta = data["metadata"]
    old = meta["args"]
    want = parse_train_args(args.args)
    problems = []
    # A run made before the policy loss masked illegal pits (roadmap 3.18,
    # 2026-10-06) did not log `policy_target_mass_on_illegal` in its training
    # rows: it is a different recipe, as is any run that thinned the late plies
    # (the removed `--late-keep`).
    epochs_log = data.get("epochs") or []
    if not epochs_log or "policy_target_mass_on_illegal" not in epochs_log[0].get("train", {}):
        problems.append("policy loss: existing run did not mask illegal pits (made before roadmap 3.18)")
    if not _same(old.get("late_keep", 1.0), 1.0):
        problems.append(f"--late-keep: existing run used {old.get('late_keep')!r}, the flag no longer exists")
    for key in sorted(set(want) | set(TRAIN_DEFAULTS)):
        w = want.get(key, TRAIN_DEFAULTS.get(key))
        o = old.get(key, TRAIN_DEFAULTS.get(key))
        if key in want or key in old:
            if not _same(w, o):
                problems.append(f"--{key.replace('_', '-')}: existing run used {o!r}, requested {w!r}")
        elif not _same(w, o):
            problems.append(f"--{key.replace('_', '-')}: existing run used {o!r}, default is {w!r}")
    if "epochs" in want and not _same(want["epochs"], old.get("epochs")):
        problems.append(f"--epochs: existing run used {old.get('epochs')!r}, requested {want['epochs']!r}")
    if "epochs" not in want and "samples_per_new_row" not in want and old.get("epochs") not in (None, 16):
        problems.append(f"--epochs: existing run used {old.get('epochs')!r}, requested the default")
    old_ds = [_norm_path(p) for p in old.get("dataset", [])]
    want_ds = [_norm_path(p) for p in args.datasets]
    if old_ds != want_ds:
        problems.append(f"datasets: existing run used {old_ds}, requested {want_ds}")
    old_init = (meta.get("init") or {}).get("path")
    want_init = args.init
    if (old_init is None) != (want_init is None) or (
        old_init is not None and _norm_path(old_init) != _norm_path(want_init)
    ):
        problems.append(f"--init: existing run used {old_init!r}, requested {want_init!r}")
    for p in problems:
        print(p)
    return 1 if problems else 0


def cmd_check_arena(args: argparse.Namespace) -> int:
    """Exit 1 (with the differences) if a result JSON is not the match being asked for."""
    data = load_json(Path(args.json))
    if data is None:
        print(f"cannot read {args.json}")
        return 1
    cfg = data["config"]
    problems = []
    if args.agents and cfg.get("agents") != args.agents:
        problems.append(f"agents: existing {cfg.get('agents')}, requested {args.agents}")
    if args.tc and cfg.get("time_control") != args.tc:
        problems.append(f"time control: existing {cfg.get('time_control')}, requested {args.tc}")
    if args.pairs is not None and cfg.get("pairs") != args.pairs:
        problems.append(f"pairs: existing {cfg.get('pairs')}, requested {args.pairs}")
    if args.seed is not None and cfg.get("seed") != args.seed:
        problems.append(f"seed: existing {cfg.get('seed')}, requested {args.seed}")
    for p in problems:
        print(p)
    return 1 if problems else 0


def cmd_check_campaign(args: argparse.Namespace) -> int:
    """Exit 1 if a campaign's config JSON (written at its last launch) differs from the request."""
    data = load_json(Path(args.config))
    if data is None:
        return 0  # nothing launched yet
    problems = []
    sp = data.get("selfplay", {})
    checks = [
        ("games", sp.get("games"), args.games), ("simulations", sp.get("simulations"), args.sims),
        ("window", str(sp.get("window")), args.window), ("train_from", data.get("train_from", "champion"), args.train_from),
        ("train args", data.get("train_args"), args.train_args.split()),
    ]
    for name, old, want in checks:
        if isinstance(want, str) and name != "window" and name != "train_from":
            continue
        if old != want and not (isinstance(old, (int, float)) and _same(old, want)):
            problems.append(f"{name}: existing campaign used {old!r}, requested {want!r}")
    for p in problems:
        print(p)
    return 1 if problems else 0

# --------------------------------------------------------------------------
# misc
# --------------------------------------------------------------------------


def cmd_header(args: argparse.Namespace) -> int:
    """Print `<records> <input_len> <complete|truncated>` of a `.tksp`."""
    try:
        h = tksp_header(Path(args.path))
    except (OSError, ValueError, struct.error) as err:
        print(f"unreadable: {err}")
        return 1
    print(h["record_count"], h["input_len"], "complete" if h["complete"] else "truncated")
    return 0 if h["complete"] else 1


def cmd_net_width(args: argparse.Namespace) -> int:
    """Print the input width of a `.safetensors` net."""
    try:
        print(safetensors_input_width(Path(args.path)))
    except (OSError, KeyError, ValueError, struct.error) as err:
        print(f"unreadable: {err}")
        return 1
    return 0


def cmd_csv_last(args: argparse.Namespace) -> int:
    """Print `<last gen> <champion file>` of an az-campaign CSV (empty if no rows)."""
    path = Path(args.path)
    if not path.is_file():
        return 0
    with open(path, encoding="utf-8", newline="") as fh:
        rows = list(csv.DictReader(fh))
    if rows:
        last = rows[-1]
        print(last["gen"], last["campeona"], last["red"])
    return 0


def main() -> int:
    """Dispatch the subcommand."""
    # Windows text mode would turn every "\n" into "\r\n" and the shell reads our stdout.
    sys.stdout.reconfigure(newline="\n")
    sys.stderr.reconfigure(newline="\n")
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("header")
    p.add_argument("path")
    p.set_defaults(fn=cmd_header)
    p = sub.add_parser("net-width")
    p.add_argument("path")
    p.set_defaults(fn=cmd_net_width)
    p = sub.add_parser("csv-last")
    p.add_argument("path")
    p.set_defaults(fn=cmd_csv_last)
    p = sub.add_parser("arena-record")
    p.add_argument("run_dir")
    p.add_argument("phase")
    p.add_argument("json", nargs="+")
    p.add_argument("--skipped", action="store_true")
    p.set_defaults(fn=cmd_arena_record)
    p = sub.add_parser("train-record")
    p.add_argument("run_dir")
    p.add_argument("phase")
    p.add_argument("train_json")
    p.add_argument("--full-args", default=None)
    p.add_argument("--full-datasets", nargs="*", default=[])
    p.add_argument("--full-window-rows", type=int, default=0,
                   help="window size when the full run's files do not exist yet")
    p.add_argument("--full-newest-rows", type=int, default=0)
    p.add_argument("--full-multiplier", type=float, default=1.0,
                   help="number of trainings the full run does (generations)")
    p.add_argument("--start-utc", default=None)
    p.add_argument("--end-utc", default=None)
    p.set_defaults(fn=cmd_train_record)
    p = sub.add_parser("check-train")
    p.add_argument("train_json")
    p.add_argument("--datasets", nargs="+", required=True)
    p.add_argument("--init", default=None)
    p.add_argument("--args", default="")
    p.set_defaults(fn=cmd_check_train)
    p = sub.add_parser("check-arena")
    p.add_argument("json")
    p.add_argument("--agents", nargs="*", default=None)
    p.add_argument("--tc", default=None)
    p.add_argument("--pairs", type=int, default=None)
    p.add_argument("--seed", type=int, default=None)
    p.set_defaults(fn=cmd_check_arena)
    p = sub.add_parser("check-campaign")
    p.add_argument("config")
    p.add_argument("--games", type=int, required=True)
    p.add_argument("--sims", type=int, required=True)
    p.add_argument("--window", required=True)
    p.add_argument("--train-from", required=True)
    p.add_argument("--train-args", default="")
    p.set_defaults(fn=cmd_check_campaign)
    p = sub.add_parser("summarize")
    p.add_argument("run_dir")
    p.set_defaults(fn=cmd_summarize)
    args = ap.parse_args()
    return args.fn(args)


if __name__ == "__main__":
    sys.exit(main())

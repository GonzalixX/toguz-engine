#!/usr/bin/env python
"""Status of the final measurement batch (stdlib only; run with plain `python`).

    python experiments/batch/status.py              table per step
    python experiments/batch/status.py --json       machine-readable
    python experiments/batch/status.py --step 3.11-campaigns

For every step it prints the last pilot (duration, seconds per unit, projected
full duration, mean CPU/GPU, peak RAM/VRAM), the last full run (running / done /
failed / dead, elapsed, progress where measurable) and, when the arena result
JSONs a run's `command.txt` points at exist, the Elo and its 95 % CI. It flags
under-use of the machine (a fixed-node arena below 60 % CPU, training below 50 %
GPU, a clock match above 90 % CPU, RAM above 90 %).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shlex
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import bt  # noqa: E402  (sibling helper module)

REPO = HERE.parent.parent
RUNS = HERE / "runs"
HEARTBEAT_S = 150


def step_table() -> list[tuple[int, str, str, bool]]:
    """(order, name, description, clock) of every step file, in batch order."""
    out = []
    for f in sorted((HERE / "steps").glob("*.sh")):
        text = f.read_text(encoding="utf-8")
        order = re.search(r"^STEP_ORDER=(\d+)", text, re.M)
        desc = re.search(r'^STEP_DESC="(.*)"', text, re.M)
        clock = re.search(r"^STEP_CLOCK=(\d)", text, re.M)
        out.append((int(order.group(1)) if order else 99, f.stem,
                    desc.group(1) if desc else "", bool(clock and clock.group(1) == "1")))
    return sorted(out)


def process_alive(pid: int, winpid: int) -> bool:
    """Is the run's process still there? (pid on POSIX, tasklist on Windows)"""
    if os.name == "nt":
        target = winpid or pid
        if not target:
            return False
        try:
            res = subprocess.run(["tasklist", "/FI", f"PID eq {target}", "/NH"],
                                 capture_output=True, text=True, timeout=20, check=False)
            return re.search(rf"\b{target}\b", res.stdout) is not None
        except (OSError, subprocess.SubprocessError):
            return False
    if not pid:
        return False
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    return True


def run_state(run_dir: Path, meta: dict) -> str:
    """running | done | failed | dead (no exit code and no sign of life)."""
    code = run_dir / "exit_code"
    if code.is_file():
        return "done" if code.read_text().strip() == "0" else "failed"
    if process_alive(int(meta.get("pid") or 0), int(meta.get("winpid") or 0)):
        return "running"
    mon = run_dir / "monitor.csv"
    if mon.is_file() and time.time() - mon.stat().st_mtime < HEARTBEAT_S:
        return "running"
    return "dead"


def fmt_dur(seconds) -> str:
    """Seconds as 1h02m03s."""
    if seconds is None:
        return "-"
    seconds = int(seconds)
    h, rem = divmod(seconds, 3600)
    m, s = divmod(rem, 60)
    if h:
        return f"{h}h{m:02d}m"
    if m:
        return f"{m}m{s:02d}s"
    return f"{s}s"


def tail_progress(run_dir: Path) -> str | None:
    """Last `a/b pairs` line of run.log (tk-arena-cli's progress), if any."""
    log = run_dir / "run.log"
    if not log.is_file():
        return None
    with open(log, "rb") as fh:
        fh.seek(0, os.SEEK_END)
        size = fh.tell()
        fh.seek(max(0, size - 65536))
        text = fh.read().decode("utf-8", errors="replace")
    last = None
    for line in text.splitlines():
        if re.search(r"\d+/\d+ pairs", line):
            last = line.strip()
    return last


def command_results(run_dir: Path) -> list[dict]:
    """Result JSONs the run's command.txt points at (`--out NAME`, `--results-dir D`)."""
    cmd = run_dir / "command.txt"
    if not cmd.is_file():
        return []
    found = []
    seen = set()
    for line in cmd.read_text(encoding="utf-8").splitlines():
        try:
            toks = shlex.split(line)
        except ValueError:
            continue
        if "--out" not in toks:
            continue
        name = toks[toks.index("--out") + 1]
        rdir = toks[toks.index("--results-dir") + 1] if "--results-dir" in toks else "experiments/results"
        path = Path(rdir) if Path(rdir).is_absolute() else REPO / rdir
        js = path / f"{name}.json"
        if js in seen or not js.is_file():
            continue
        seen.add(js)
        try:
            data = json.loads(js.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        for m in data.get("matches", []):
            ci = m.get("elo_ci95") or [None, None]
            found.append({
                "out": name, "a": m.get("a"), "b": m.get("b"),
                "tc": data.get("config", {}).get("time_control"),
                "pairs": m.get("pairs"), "elo": m.get("elo"), "lo": ci[0], "hi": ci[1],
                "elapsed_s": m.get("elapsed_s"),
            })
    return found


def outputs_progress(run_dir: Path) -> tuple[int, int] | None:
    """(present, expected) of the files `outputs.txt` lists (full runs)."""
    f = run_dir / "outputs.txt"
    if not f.is_file():
        return None
    paths = [p.strip() for p in f.read_text(encoding="utf-8").splitlines() if p.strip()]
    if not paths:
        return None
    present = 0
    for p in paths:
        full = Path(p) if Path(p).is_absolute() else REPO / p
        if full.is_file():
            present += 1
    return present, len(paths)


def campaign_generations(run_dir: Path) -> str | None:
    """`control 4/10, treatment 0/10`-style progress for campaign runs."""
    f = run_dir / "outputs.txt"
    if not f.is_file():
        return None
    parts = []
    for p in f.read_text(encoding="utf-8").splitlines():
        if p.endswith("-campaign-kazakh.csv"):
            path = REPO / p
            n = max(0, len(path.read_text(encoding="utf-8").splitlines()) - 1) if path.is_file() else 0
            parts.append(f"{Path(p).name.split('-campaign')[0]}: {n} gen(s)")
    return ", ".join(parts) or None


def describe_run(run_dir: Path) -> dict:
    """One run as a dict: summary plus live state, progress and results."""
    meta = bt.load_json(run_dir / "meta.json") or {}
    summary = bt.build_summary(run_dir)
    state = run_state(run_dir, meta)
    summary["state"] = state
    start = meta.get("start_utc")
    if state == "running" and start:
        summary["elapsed_s"] = int(time.time() - bt.utc_parse(start).timestamp())
    else:
        summary["elapsed_s"] = summary.get("duration_s")
    summary["progress"] = {
        "outputs": outputs_progress(run_dir),
        "arena": tail_progress(run_dir) if state == "running" else None,
        "campaigns": campaign_generations(run_dir),
    }
    results = command_results(run_dir)
    if not results:
        results = [r for r in summary["results"]]
    summary["results"] = results
    summary["run_name"] = run_dir.name
    return summary


def collect(step_filter: str | None) -> list[dict]:
    """Every step with its runs (oldest first)."""
    steps = []
    for order, name, desc, clock in step_table():
        if step_filter and name != step_filter:
            continue
        runs = []
        sdir = RUNS / name
        if sdir.is_dir():
            for d in sorted(sdir.iterdir()):
                if d.is_dir() and (d.name.startswith("pilot-") or d.name.startswith("full-")):
                    runs.append(describe_run(d))
        steps.append({"step": name, "order": order, "description": desc, "clock": clock, "runs": runs})
    return steps


def fnum(x, digits=0, suffix="") -> str:
    """Number or '-'."""
    return "-" if x is None else f"{x:.{digits}f}{suffix}"


def short_agent(spec) -> str:
    """Agent spec without its directories (`az:net=v35b-gen75.safetensors,tb=kazakh`)."""
    return re.sub(r"(net|tb|book|nnue)=[^,]*[/\\]", r"\1=", str(spec))


def print_run(r: dict) -> None:
    """Human-readable lines of one run."""
    mode = r["mode"] or r["run_name"].split("-")[0]
    head = f"  {mode:5s} {r['run_name'].split('-', 1)[1]}  {r['state']:7s}"
    code = r.get("exit_code")
    if code not in (None, 0):
        head += f" exit {code}"
    head += f"  elapsed {fmt_dur(r.get('elapsed_s'))}"
    prog = r["progress"]
    if mode == "full":
        if prog["outputs"]:
            head += f"  outputs {prog['outputs'][0]}/{prog['outputs'][1]}"
        if prog["campaigns"]:
            head += f"  [{prog['campaigns']}]"
    print(head)
    if prog.get("arena"):
        print(f"        now: {prog['arena']}")
    for ph in r["phases"]:
        spu = ph["seconds_per_unit"]
        line = f"        {ph['name']}: {ph['units_done']:.0f} {ph['unit']} in {fmt_dur(ph['seconds'])}"
        if spu is not None:
            line += f" ({spu:.4g} s/{ph['unit']})"
        if ph.get("projected_full_s") is not None:
            line += f" -> full ~{fmt_dur(ph['projected_full_s'])}"
        res = []
        if ph.get("cpu_mean_pct") is not None:
            res.append(f"CPU {ph['cpu_mean_pct']:.0f}%")
        if ph.get("gpu_util_mean_pct") is not None:
            res.append(f"GPU {ph['gpu_util_mean_pct']:.0f}%")
        if res:
            line += "  [" + " ".join(res) + "]"
        if ph.get("note", "").startswith("extrapolated"):
            line += "  (extrapolated)"
        print(line)
    proj = r.get("projected_full")
    if proj and proj.get("seconds"):
        print(f"        PROJECTED FULL RUN: ~{proj['hours']} h ({fmt_dur(proj['seconds'])})"
              + (f"; no projection for {', '.join(proj['phases_without_projection'])}"
                 if proj["phases_without_projection"] else ""))
    res = r["resources"]
    if res.get("samples"):
        print(f"        machine: CPU mean {fnum(res['cpu_mean_pct'], 0, '%')} max {fnum(res['cpu_max_pct'], 0, '%')}"
              f" | RAM max {fnum(res['ram_max_gb'], 1)}/{fnum(res['ram_total_gb'], 1)} GB"
              f" | GPU util mean {fnum(res['gpu_util_mean_pct'], 0, '%')}, VRAM max {fnum(res['gpu_mem_max_mb'], 0)} MB,"
              f" power mean {fnum(res['gpu_power_mean_w'], 0)} W  ({res['samples']} samples)")
    for m in r["results"]:
        if m.get("elo") is None:
            elo = "Elo n/a (infinite or undefined: a sweep)"
        else:
            elo = f"Elo {m['elo']:+.1f}"
            if m.get("lo") is not None and m.get("hi") is not None:
                elo += f" [{m['lo']:+.1f}, {m['hi']:+.1f}]"
        a = short_agent(m.get("a"))
        b = short_agent(m.get("b"))
        pairs = int(m["pairs"]) if m.get("pairs") is not None else "?"
        print(f"        result {m.get('out') or ''}: {a} vs {b}  {pairs} pairs  {elo}")
    for flag in r["flags"]:
        print(f"        FLAG: {flag}")
    if r["state"] == "dead":
        print("        FLAG: no exit code and no heartbeat: the run was killed or the machine rebooted; "
              "`batch.sh <step> full` resumes (finished outputs are skipped)")


def main() -> int:
    """CLI entry point."""
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--json", action="store_true", help="machine-readable output")
    ap.add_argument("--step", default=None, help="only this step")
    ap.add_argument("--last", type=int, default=1,
                    help="show the last N runs per mode (default 1)")
    args = ap.parse_args()
    steps = collect(args.step)
    if args.step and not steps:
        print(f"unknown step {args.step!r}", file=sys.stderr)
        return 2
    if args.json:
        print(json.dumps(steps, indent=2, default=str))
        return 0
    for s in steps:
        tag = "  [clock: machine alone]" if s["clock"] else ""
        print(f"== {s['step']}: {s['description']}{tag}")
        shown = 0
        for mode in ("pilot", "full"):
            runs = [r for r in s["runs"] if (r["mode"] or r["run_name"].split("-")[0]) == mode]
            if not runs:
                print(f"  {mode:5s} not run yet")
                continue
            for r in runs[-args.last:]:
                print_run(r)
                shown += 1
        print()
    return 0


if __name__ == "__main__":
    sys.exit(main())

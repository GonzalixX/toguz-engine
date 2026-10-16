"""tk-engine vs the 9qum.com AI: a match through the public API.

Pairs of games from the initial position (colours swapped, not opening-matched),
resumable (per-pair journal). Every server move is checked against our own rules
(``tkrules``): a systematic disagreement stops the run (skipping it would bias
the result). Our rules and referee decide the result (threefold repetition draw,
500-ply cap); the server's own verdict is only recorded for comparison.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import math
import re
import sys
from collections import Counter
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Protocol

_PSBOT = Path(__file__).resolve().parents[1] / "playstrategy-bot"
if str(_PSBOT) not in sys.path:
    sys.path.insert(0, str(_PSBOT))

from qum_api import ApiError, QumClient, ensure_token  # noqa: E402
from tkn_out import game_to_tkn  # noqa: E402  (shared TKN writer)
from tkp_engine import EngineError  # noqa: E402
from tkp_options import build_options  # noqa: E402  (shared with playok-bot)
from tkrules import NotationError, Position  # noqa: E402  (path set up above)

REPO = Path(__file__).resolve().parents[2]
EXE = "tk-engine.exe" if sys.platform == "win32" else "tk-engine"
DEFAULT_ENGINE = REPO / "target" / "release" / EXE
DEFAULT_NET = REPO / "data" / "nets" / "kazakh" / "fb311c-gen20.safetensors"
DEFAULT_BOOK = REPO / "data" / "books" / "kazakh-fb311c-gen20.tkb"
DEFAULT_TB = REPO / "data" / "tablebases" / "kazakh"
DEFAULT_LONG_NET = REPO / "data" / "nets" / "kazakh" / "fb36-res3.safetensors"
DEFAULT_SESSION = REPO / "data" / "ext" / "9qum" / "session.json"
SITE = "https://9qum.com"


class MatchAbort(RuntimeError):
    """A systematic disagreement (rules, notation, state) that would bias the
    result if skipped: the run stops and journals nothing for the pair."""


class Engine(Protocol):
    """What the runner needs from a TKP engine (``TkpEngine``)."""

    def new_game(self) -> None: ...
    def bestmove(self, moves: Any, *, movetime_ms: int | None = None) -> str | None: ...


# --------------------------------------------------------------------- picks


def pick_best(think: dict) -> int:
    """The hole the server will accept for its side: the think's ``best``."""
    best = think["best"]
    if isinstance(best, dict):
        best = best["hole"]
    return int(best)


# ------------------------------------------------------------- normalisation


def norm_notation(text: str) -> str:
    """``"76(10)"`` / ``"76x"`` -> ``"76"``: only the two digits are compared."""
    return re.sub(r"\(.*?\)", "", str(text)).strip().rstrip("xX*").strip()


def norm_winner(value: Any) -> str | None:
    """Server winner -> ``white``/``black``/``draw``/``None`` (not decided)."""
    if value is None or isinstance(value, bool):
        return None
    if value in (0, "0", "white", "w"):
        return "white"
    if value in (1, "1", "black", "b"):
        return "black"
    if value in (-1, 2, "2", "draw", "d", "1/2-1/2"):
        return "draw"
    return None


def holes_of(legal: Any) -> list[int]:
    """Server ``legal_moves`` (ints or dicts with ``hole``) -> sorted holes."""
    return sorted(int(m["hole"] if isinstance(m, dict) else m) for m in legal)


def check_state(st: dict, pos: Position, *, expect_ply: int, last: str | None, terminal: bool) -> str | None:
    """Compares a server state with our position; returns a mismatch text.

    ``tuzdyk`` is a list of absolute pit indices (0..17) of the tuzdiks, one
    slot per owner, ``null`` when none (confirmed live: after player 0's
    ``24X`` it is ``[12, null]``)."""
    moves = st.get("moves") or []
    if len(moves) != expect_ply:
        return f"server has {len(moves)} moves, expected {expect_ply}"
    if last is not None and norm_notation(moves[-1].get("notation", "")) != norm_notation(last):
        return f"notation: server {moves[-1].get('notation')!r} vs ours {last!r}"
    if terminal:
        return None  # end-of-game sweeps may be reported differently
    if list(st.get("pits", [])) != pos.pits:
        return f"pits differ: server {st.get('pits')} vs ours {pos.pits}"
    if list(st.get("kazan", [])) != pos.kazan:
        return f"kazan differ: server {st.get('kazan')} vs ours {pos.kazan}"
    ours_t = [pos.tuzdik_index(0), pos.tuzdik_index(1)]
    srv_t = [None if t is None else int(t) for t in (st.get("tuzdyk") or [])]
    if ours_t != srv_t:
        return f"tuzdik differ: server {srv_t} vs ours {ours_t}"
    if st.get("to_move") != pos.side:
        return f"to_move: server {st.get('to_move')} vs ours {pos.side}"
    if holes_of(st.get("legal_moves") or []) != sorted(pos.legal_moves()):
        return f"legal moves differ: server {holes_of(st.get('legal_moves') or [])} vs ours {sorted(pos.legal_moves())}"
    return None


def pos_key(pos: Position) -> tuple:
    """Repetition key: board, kazans, tuzdiks, side to move."""
    return (tuple(pos.pits), tuple(pos.kazan), tuple(pos.tuzdik), pos.side)


# ---------------------------------------------------------------------- game


@dataclass
class GameParams:
    """What one game needs (all also stored in the journal header)."""

    level: str
    movetime_ms: int
    repetition: bool = True  # referee: threefold repetition is a draw


def play_game(
    client: QumClient,
    engine: Engine,
    *,
    our_side: int,
    params: GameParams,
    say=lambda msg: None,
) -> dict:
    """Plays one game; returns a record with ``result`` in
    ``win``/``draw``/``loss`` (ours) or ``void`` (only a transient engine
    failure with the engine still alive). Systematic disagreements raise
    ``MatchAbort``; API failures (``ApiError``) and a dead engine
    (``EngineError``) propagate."""
    rec: dict[str, Any] = {
        "our_side": our_side, "result": "void", "void_reason": None, "qum_game_id": None,
        "server_result": None, "disagree": False, "tkn_moves": [], "dists": [],
        "net_version": None, "ai_level": None, "termination": None,
        "date": dt.date.today().isoformat(),
    }
    engine.new_game()
    pos = Position.initial()
    keys: Counter = Counter({pos_key(pos): 1})
    sent: list[str] = []  # two-digit moves without x, for the engine
    canon: list[str] = []  # canonical TKN (x where tk-core writes it)

    def void(reason: str) -> dict:
        rec["void_reason"] = reason
        rec["result"] = "void"
        rec["tkn_moves"] = canon
        say(f"  VOID: {reason}")
        return rec

    st = client.new_game(our_side, params.level)
    rec["qum_game_id"] = st.get("game_id")
    rec["net_version"] = st.get("net_version")
    rec["ai_level"] = st.get("ai_level")

    def abort(reason: str) -> MatchAbort:
        return MatchAbort(
            f"{reason}\n  game {rec['qum_game_id']}, our side {our_side}, plies {len(canon)}, moves {' '.join(canon)}"
            f"\n  last server state: {json.dumps(st)}"
        )

    if st.get("moves") or st.get("to_move") != 0:
        raise abort(f"unexpected fresh state: to_move={st.get('to_move')} moves={len(st.get('moves') or [])}")
    if holes_of(st.get("legal_moves") or []) != sorted(pos.legal_moves()):
        raise abort("legal moves differ at the start")

    ply = 0
    while True:
        outcome = pos.is_terminal()
        if outcome is not None:
            end = (outcome.winner, outcome.termination)
            break
        if params.repetition and keys[pos_key(pos)] >= 3:
            end = ("draw", "repetition")
            break
        if st.get("finished"):
            raise abort("server finished before our rules did")
        source = "engine"
        try:
            if pos.side == our_side:
                mv = engine.bestmove(list(sent), movetime_ms=params.movetime_ms)
                if mv is None:
                    raise abort("engine answered bestmove none")
                hole = pos.parse_move(mv)
            else:
                source = "qum"
                # The server only accepts the AI side's `best` of the think
                # immediately before (HTTP 403 otherwise).
                think = client.think(rec["qum_game_id"])
                rec["dists"].append({"ply": ply, "think": think})
                hole = pick_best(think)
            if hole not in pos.legal_moves():
                raise abort(f"{source} chose illegal hole {hole} at ply {ply}")
            notation = pos.move_to_notation(hole)
            pos.apply(hole)
            st = client.move(rec["qum_game_id"], hole)
        except (NotationError, ValueError, KeyError) as exc:
            raise abort(f"{source} step failed at ply {ply}: {exc!r}") from exc
        except EngineError as exc:
            if not getattr(engine, "alive", True):
                raise  # dead engine: the run stops, the pair is not journaled
            return void(f"engine failed at ply {ply}: {exc}")
        ply += 1
        keys[pos_key(pos)] += 1
        canon.append(notation)
        sent.append(notation.rstrip("x"))
        say(f"  ply {ply} {source}: {notation} (hole {hole + 1})")
        bad = check_state(st, pos, expect_ply=ply, last=notation, terminal=pos.is_terminal() is not None)
        if bad:
            raise abort(f"mismatch at ply {ply}: {bad}")

    winner, termination = end
    rec["termination"] = termination
    rec["ours_winner"] = winner
    server = norm_winner(st.get("winner")) if st.get("finished") else None
    rec["server_result"] = server
    # Only max-plies and repetition may leave the server's game unfinished.
    by_rules = termination in {"threshold", "atsyrau", "board-empty"}
    rec["disagree"] = (server is not None and server != winner) or (by_rules and not st.get("finished"))
    rec["server_finished"] = bool(st.get("finished"))
    our_color = "white" if our_side == 0 else "black"
    rec["result"] = "draw" if winner == "draw" else ("win" if winner == our_color else "loss")
    rec["tkn_moves"] = canon
    rec["void_reason"] = None
    say(f"  result {rec['result']} by our rules ({termination}); server: {server}")
    return rec


# ---------------------------------------------------------------- statistics

SCORE = {"win": 1.0, "draw": 0.5, "loss": 0.0}


def elo_from_score(s: float) -> float:
    """``-400 log10(1/s - 1)``; +-inf at the extremes."""
    if s <= 0.0:
        return -math.inf
    if s >= 1.0:
        return math.inf
    return -400.0 * math.log10(1.0 / s - 1.0)


def pentanomial_elo(counts: list[int]) -> tuple[float, float, float] | None:
    """tk-arena's estimate: bins regularised by 1e-3 if any is empty, score
    ``s`` over the pair values 0,.25,.5,.75,1, ``s +- 1.96 sqrt(var/n)``."""
    pairs = sum(counts)
    if pairs == 0:
        return None
    c = [float(x) for x in counts]
    if 0 in counts:
        c = [x + 1e-3 for x in c]
    n = sum(c)
    s = sum(x * i / 4.0 for i, x in enumerate(c)) / n
    s2 = sum(x * (i / 4.0) ** 2 for i, x in enumerate(c)) / n
    var = s2 - s * s
    margin = 1.96 * math.sqrt(var / pairs)
    lo = min(max(s - margin, 0.0), 1.0)
    hi = min(max(s + margin, 0.0), 1.0)
    return elo_from_score(s), elo_from_score(lo), elo_from_score(hi)


def wilson(points: float, n: int) -> tuple[float, float]:
    """95 % Wilson interval of a game score (draws as half points)."""
    if n == 0:
        return 0.0, 1.0
    z = 1.96
    p = points / n
    den = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / den
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / den
    return max(centre - half, 0.0), min(centre + half, 1.0)


def fmt_signed(v: float) -> str:
    """``+12.3`` / ``-4.5`` / ``+inf``."""
    if math.isinf(v):
        return "+inf" if v > 0 else "-inf"
    return f"{'+' if v >= 0 else '-'}{abs(v):.1f}"


def score_elo(points: float, n: int) -> dict:
    """Wilson 95 % interval of a game score, with the Elo conversions."""
    lo, hi = wilson(points, n)
    s = points / n
    return {
        "games": n, "score": s, "score_low": lo, "score_high": hi,
        "elo": elo_from_score(s), "low": elo_from_score(lo), "high": elo_from_score(hi),
    }


def summarise(pair_records: list[dict]) -> dict:
    """Totals over the journal's pair records.

    Headline: Wilson interval of the game score over the games of complete
    pairs. Secondary: the pentanomial estimate (tk-arena's formula) over the
    same pairs. ``distinct_games`` counts unique move sequences per colour."""
    w = d = l = void = disagree = 0
    cw = cd = 0
    penta = [0] * 5
    seen: set[tuple] = set()
    for pr in pair_records:
        complete = all(g["result"] != "void" for g in pr["games"])
        for g in pr["games"]:
            r = g["result"]
            if r == "void":
                void += 1
                continue
            w += r == "win"
            d += r == "draw"
            l += r == "loss"
            disagree += bool(g.get("disagree"))
            seen.add((g.get("our_side"), tuple(g.get("tkn_moves", []))))
            if complete:
                cw += r == "win"
                cd += r == "draw"
        if complete:
            penta[int(sum(2 * SCORE[g["result"]] for g in pr["games"]))] += 1
    n = w + d + l
    pairs = sum(penta)
    out: dict[str, Any] = {
        "wins": w, "draws": d, "losses": l, "void": void, "games": n, "pairs": pairs,
        "pentanomial": penta, "disagreements": disagree,
        "distinct_games": {"games": n, "distinct": len(seen)},
    }
    out["headline"] = {"method": "wilson-game-score", **score_elo(cw + 0.5 * cd, 2 * pairs)} if pairs else None
    pe = pentanomial_elo(penta)
    s_pairs = sum(c * i / 4 for i, c in enumerate(penta)) / pairs if pairs else None
    if pe and 0.0 < s_pairs < 1.0:
        out["pentanomial_elo"] = {"method": "pentanomial", "elo": pe[0], "low": pe[1], "high": pe[2]}
    else:
        out["pentanomial_elo"] = None
    return out


def format_summary(s: dict, title: str) -> str:
    """Printable table."""
    lines = [
        title,
        f"  games   W-D-L {s['wins']}-{s['draws']}-{s['losses']}  (VOID {s['void']}, server disagreements {s['disagreements']})",
        f"  pairs   {s['pairs']} complete, pentanomial {s['pentanomial']}",
    ]
    h = s["headline"]
    if h:
        lines.append(
            f"  HEADLINE  Wilson game score over {h['games']} games of complete pairs: {h['score'] * 100:.1f} % "
            f"[{h['score_low'] * 100:.1f}, {h['score_high'] * 100:.1f}] -> Elo {fmt_signed(h['elo'])} "
            f"[{fmt_signed(h['low'])}, {fmt_signed(h['high'])}]"
        )
    e = s["pentanomial_elo"]
    if e:
        lines.append(f"  secondary pentanomial Elo {fmt_signed(e['elo'])} [{fmt_signed(e['low'])}, {fmt_signed(e['high'])}]")
    elif s["pairs"]:
        lines.append("  secondary pentanomial Elo: undefined (pair score is 0 or 1)")
    dg = s["distinct_games"]
    lines.append(f"  distinct games (per colour) {dg['distinct']} of {dg['games']}")
    if dg["distinct"] < dg["games"]:
        lines.append("  WARNING: repeated games; the sample is smaller than the game count")
    return "\n".join(lines)


# ------------------------------------------------------------------- journal


class JournalMismatch(RuntimeError):
    """Resuming with different parameters."""


class Journal:
    """JSONL: a header line with the run parameters, then one pair per line
    (the last record of a pair wins). A truncated last line is dropped."""

    def __init__(self, path: Path, header: dict) -> None:
        self.path = path
        self.header = header
        self.pairs: dict[int, dict] = {}
        lines: list[dict] = []
        if path.is_file():
            raw = [x for x in path.read_text(encoding="utf-8").splitlines() if x.strip()]
            for n, x in enumerate(raw):
                try:
                    lines.append(json.loads(x))
                except json.JSONDecodeError:
                    if n != len(raw) - 1:
                        raise
                    # Killed mid-write: drop the partial last line.
                    path.write_text("".join(json.dumps(r) + "\n" for r in lines), encoding="utf-8")
        if not lines:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps({"header": header}) + "\n", encoding="utf-8")
            return
        if lines[0].get("header") != header:
            raise JournalMismatch(
                f"{path}: parameters differ from the journal's header (journal {lines[0].get('header')}, now {header})"
            )
        for rec in lines[1:]:
            self.pairs[rec["pair"]] = rec

    def done(self, pair: int, retry_void: bool) -> bool:
        """Whether ``pair`` needs no (re)run."""
        rec = self.pairs.get(pair)
        if rec is None:
            return False
        return not (retry_void and any(g["result"] == "void" for g in rec["games"]))

    def add(self, rec: dict) -> None:
        """Appends a finished pair."""
        self.pairs[rec["pair"]] = rec
        with self.path.open("a", encoding="utf-8") as fh:
            fh.write(json.dumps(rec) + "\n")


def ai_label(level: str, game: dict) -> str:
    """``i (90 sims, mix 0.5, drop 0.0, net v3)`` from the game's own state."""
    al = game.get("ai_level") if isinstance(game.get("ai_level"), dict) else {}
    return f"{level} ({al.get('sims')} sims, mix {al.get('mix')}, drop {al.get('drop')}, net {game.get('net_version')})"


def build_tkn(pair_records: list[dict], params: dict, engine_label: str) -> str:
    """All non-void games of the journal as one multi-game TKN text."""
    chunks = []
    for pr in sorted(pair_records, key=lambda r: r["pair"]):
        for g in pr["games"]:
            if g["result"] == "void":
                continue
            ours = f"tk-engine v1 {engine_label}"
            theirs = "9qum AI " + ai_label(params["level"], g)
            white, black = (ours, theirs) if g["our_side"] == 0 else (theirs, ours)
            final = Position.initial()
            for t in g["tkn_moves"]:
                final.apply(final.parse_move(t))
            result = {"white": "1-0", "black": "0-1", "draw": "1/2-1/2"}[g["ours_winner"]]
            book = sum(1 for d in g.get("dists", []) if d["think"].get("from_book"))
            chunks.append(
                game_to_tkn(
                    event=theirs,
                    white=white,
                    black=black,
                    tkn_moves=g["tkn_moves"],
                    final=final,
                    adjudication=(result, g["termination"]),
                    time_control=engine_label,
                    date=dt.date.fromisoformat(g["date"]) if g.get("date") else None,
                    headers={"QumBookMoves": str(book), "QumGame": str(g["qum_game_id"]), "Site": SITE},
                )
            )
    return "\n".join(chunks)


# ----------------------------------------------------------------------- CLI


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Command line."""
    p = argparse.ArgumentParser(
        description="tk-engine vs the 9qum.com AI through its public API (match in pairs, resumable)"
    )
    p.add_argument("--name", required=True, help="run name; output goes to data/games/9qum/<name>/")
    p.add_argument("--out-dir", type=Path, default=None, help="override the output directory")
    p.add_argument("--level", default="i", help="9qum AI level id (iii, ii, i free; kms, ms, msmk, zms paid)")
    p.add_argument("--movetime", type=int, default=1000, help="our engine's fixed movetime in ms")
    p.add_argument("--pairs", type=int, default=20)
    p.add_argument("--min-gap", type=float, default=0.5, help="minimum seconds between requests")
    p.add_argument("--token-env", default="QUM_TOKEN", help="env var holding an account token (else a cached guest)")
    p.add_argument("--session-file", type=Path, default=DEFAULT_SESSION)
    p.add_argument("--retry-void", action="store_true", help="rerun pairs that contain a VOID game")
    p.add_argument("--dry-run", action="store_true", help="one game, every step printed, no journal")
    p.add_argument("--games-limit", type=int, default=None,
                   help="stop after the pair in which this many games have been played (counted per game)")
    p.add_argument("--engine", default=str(DEFAULT_ENGINE))
    p.add_argument("--net", default=str(DEFAULT_NET), help="NetFile; '' for the classic searcher")
    p.add_argument("--book", default=str(DEFAULT_BOOK), help="BookFile; '' for none")
    p.add_argument("--tb", default=str(DEFAULT_TB) if DEFAULT_TB.is_dir() else "", help="TbPath; '' for none")
    p.add_argument("--long-net", default=str(DEFAULT_LONG_NET) if DEFAULT_LONG_NET.is_file() else "",
                   help="LongNetFile; '' for none")
    p.add_argument("--no-repetition-draw", action="store_true",
                   help="turn off threefold repetition for both the engine (RepetitionDraw) and our referee")
    p.add_argument("--threads", type=int, default=1, help="engine Threads (default 1; 0 = engine auto)")
    p.add_argument("--tree-mb", type=int, default=1024, help="engine TreeMB (default 1024; 0 = engine auto)")
    p.add_argument("--opt", action="append", help="extra TKP option Name=Value")
    args = p.parse_args(argv)
    args.repetition_draw = not args.no_repetition_draw
    return args


def sha256_file(path: str | Path | None) -> str | None:
    """SHA-256 of a file, ``None`` for an empty option or a missing file."""
    if not path or not Path(path).is_file():
        return None
    h = hashlib.sha256()
    with Path(path).open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def run(args: argparse.Namespace, client: QumClient, engine: Engine, out_dir: Path, say=print) -> dict:
    """Runs (or resumes) the match; returns the summary."""
    levels = {str(lv.get("id")): lv for lv in client.levels()}
    if args.level not in levels:
        raise SystemExit(f"unknown level {args.level!r}; the server offers {sorted(levels)}")
    lv = levels[args.level]
    say(f"level {args.level}: {lv.get('name')} sims={lv.get('sims')} price={lv.get('price')}")
    label = f"movetime={args.movetime}"
    params = GameParams(args.level, args.movetime, args.repetition_draw)
    header = {
        "level": args.level, "movetime": args.movetime, "pairs": args.pairs,
        "repetition": args.repetition_draw,
        "engine_options": build_options(args),
        "engine_sha256": sha256_file(args.engine),
        "net_sha256": sha256_file(args.net),
        "long_net_sha256": sha256_file(args.long_net),
        "book_sha256": sha256_file(args.book),
        "tb_path": str(args.tb) if args.tb else "",
    }
    run_params = {"level": args.level}

    if args.dry_run:
        say("dry run: one game, no journal")
        rec = play_game(client, engine, our_side=0, params=params, say=say)
        return {"dry_run": True, "game": {k: v for k, v in rec.items() if k != "dists"}}

    out_dir.mkdir(parents=True, exist_ok=True)
    journal = Journal(out_dir / "journal.jsonl", header)
    played = 0
    for p in range(args.pairs):
        if journal.done(p, args.retry_void):
            continue
        if args.games_limit is not None and played >= args.games_limit:
            break
        games = []
        for side in (0, 1):
            say(f"pair {p} our side {'white' if side == 0 else 'black'}")
            g = play_game(client, engine, our_side=side, params=params)
            detail = g["void_reason"] if g["void_reason"] else f"{g['termination']}, server {g['server_result']}"
            say(f"  -> {g['result']} ({detail})")
            games.append(g)
            played += 1
        journal.add({"pair": p, "games": games})

    records = [journal.pairs[p] for p in range(args.pairs) if p in journal.pairs]
    summary = summarise(records)
    summary["params"] = header
    summary["ai"] = sorted(
        {ai_label(args.level, g) for pr in records for g in pr["games"] if g.get("qum_game_id") is not None}
    )
    (out_dir / "games.tkn").write_text(build_tkn(records, run_params, label), encoding="utf-8")
    (out_dir / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    say(format_summary(summary, f"9qum AI {'; '.join(summary['ai']) or args.level} vs tk-engine {label}: result for tk-engine"))
    return summary


def main(argv: list[str] | None = None) -> int:
    """Entry point."""
    # 9qum's level names are Cyrillic; a Windows console defaults to cp1252.
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    args = parse_args(argv)
    out_dir = args.out_dir or REPO / "data" / "games" / "9qum" / args.name
    out_dir.mkdir(parents=True, exist_ok=True)
    log_fh = (out_dir / "requests.jsonl").open("a", encoding="utf-8")

    def log(ev: dict) -> None:
        log_fh.write(json.dumps(ev) + "\n")
        log_fh.flush()

    client = QumClient(min_gap=args.min_gap, log=log)
    source = ensure_token(client, args.session_file, args.token_env)
    print(f"auth: {source}")
    from tkp_engine import TkpEngine

    engine = TkpEngine([args.engine], build_options(args), grace_s=5.0)
    resume = "rerun the same command to resume"
    try:
        run(args, client, engine, out_dir)
    except JournalMismatch as exc:
        print(f"refusing to resume: {exc}", file=sys.stderr)
        return 2
    except MatchAbort as exc:
        print(f"STOPPED on a systematic disagreement (nothing journaled for this pair):\n{exc}", file=sys.stderr)
        return 1
    except ApiError as exc:
        if exc.status == 401 and source == "cached-guest":
            args.session_file.unlink(missing_ok=True)
            print("401: cached guest token deleted; a new guest is created on the next run", file=sys.stderr)
        print(f"API failure: {exc}; {resume}", file=sys.stderr)
        return 1
    except EngineError as exc:
        print(f"engine failure: {exc}; {resume}", file=sys.stderr)
        return 1
    finally:
        engine.quit()
        log_fh.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())

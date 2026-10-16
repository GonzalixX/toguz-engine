"""PlayStrategy bot for Togyzqumalaq, played by ``tk-engine`` over TKP.

    uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py whoami
    uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play [--matchmaking]

The token comes from ``PLAYSTRATEGY_TOKEN`` (scope ``bot:play``); nothing
here reads or writes it anywhere else. Every game gets its own engine
process (``NetFile`` and ``BookFile`` by default: the current champion and
its own opening book; ``--book ''`` plays without one), its own thread and its own TKN file under
``data/games/playstrategy/``.

Rules stay in ``ps_moves``/``tkrules``: this module only turns PlayStrategy
JSON into TKP lines and back.
"""

from __future__ import annotations

import argparse
import datetime as dt
import logging
import os
import sys
import threading
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

import requests

import ps_moves as pm
from matchmaking import Matchmaker, MatchmakingConfig
from ps_client import ApiError, PlayStrategy
from tkn_out import game_to_tkn, ps_adjudication
from tkp_engine import EngineError, TkpEngine
from tkrules import BLACK, WHITE, NotationError

log = logging.getLogger("bot")

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
DEFAULT_ENGINE = REPO / "target" / "release" / ("tk-engine.exe" if os.name == "nt" else "tk-engine")
DEFAULT_NET = REPO / "data" / "nets" / "kazakh" / "fb311c-gen20.safetensors"
DEFAULT_BOOK = REPO / "data" / "books" / "kazakh-fb311c-gen20.tkb"
DEFAULT_TB = REPO / "data" / "tablebases" / "kazakh"
DEFAULT_GAMES_DIR = REPO / "data" / "games" / "playstrategy"
# Longest pause between reconnections to an event stream that keeps closing
# empty. Bounded from above by how long a challenge waits to be answered.
IDLE_RECONNECT_CAP_S = 10
DEFAULT_STATE = HERE / "state.json"


@dataclass
class Config:
    engine: Path = DEFAULT_ENGINE
    options: dict[str, str] = field(default_factory=dict)
    min_initial_s: int = 180
    min_increment_s: int = 0
    max_games: int = 1
    accept_bots: bool = True
    accept_rated: bool = True
    accept_casual: bool = True
    latency_ms: int = 500
    correspondence_movetime_ms: int = 30_000
    games_dir: Path = DEFAULT_GAMES_DIR
    greeting: str | None = "Hi! I am tk-engine, a Togyzqumalaq engine. Good game!"


# ---------------------------------------------------------------- decisions


def decide_challenge(challenge: dict, cfg: Config, games_in_progress: int) -> str | None:
    """``None`` to accept, otherwise the TKP-independent decline reason key."""
    variant = (challenge.get("variant") or {}).get("key")
    if variant != pm.VARIANT_KEY:
        return "variant"
    challenger = challenge.get("challenger") or {}
    if challenger.get("title") == "BOT" and not cfg.accept_bots:
        return "noBot"
    rated = bool(challenge.get("rated"))
    if rated and not cfg.accept_rated:
        return "casual"
    if not rated and not cfg.accept_casual:
        return "rated"
    tc = challenge.get("timeControl") or {}
    if tc.get("type") != "clock":
        return "timeControl"
    if challenge.get("speed") == "ultraBullet":
        return "tooFast"
    if int(tc.get("limit", 0)) < cfg.min_initial_s:
        return "tooFast"
    if int(tc.get("increment", 0)) < cfg.min_increment_s:
        return "tooFast"
    if games_in_progress >= cfg.max_games:
        return "later"
    return None


def our_color(game_full: dict, me: str) -> int | None:
    for key, color in pm.PLAYER_INDEX.items():
        player = game_full.get(key)
        if isinstance(player, dict) and (player.get("id") or "").lower() == me:
            return color
    return None


def player_name(game_full: dict, color: int) -> str:
    for key, c in pm.PLAYER_INDEX.items():
        if c == color and isinstance(game_full.get(key), dict):
            p = game_full[key]
            if "aiLevel" in p:
                return f"AI level {p['aiLevel']}"
            return p.get("name") or p.get("id") or "?"
    return "?"


# --------------------------------------------------------------------- game


class Game:
    """One game: the state machine between the game stream and the engine.

    ``on_state`` is pure with respect to I/O other than ``client`` and
    ``engine`` so it can be driven by fakes in the tests."""

    #: maximum number of engine restarts per game before giving up on it
    #: entirely and falling back to :func:`ps_moves.any_legal_ps_move`.
    MAX_ENGINE_RESTARTS = 2

    def __init__(
        self,
        client: PlayStrategy,
        engine_factory: Callable[[], TkpEngine],
        game_id: str,
        me: str,
        cfg: Config,
    ) -> None:
        self.client = client
        self.engine_factory = engine_factory
        self.engine = engine_factory()
        self.id = game_id
        self.me = me.lower()
        self.cfg = cfg
        self.color: int | None = None
        self.full: dict = {}
        self.moved_at: int | None = None  # number of moves the last posted move was for
        self.final_state: dict | None = None
        self.ps_moves: list[str] = []
        self.opponent: str | None = None
        self.engine_restarts = 0

    # ------------------------------------------------------------ events

    def on_event(self, event: dict) -> None:
        kind = event.get("type")
        if kind == "gameFull":
            self.full = event
            self.color = our_color(event, self.me)
            if self.color is None:
                raise RuntimeError(f"{self.id}: {self.me} is not a player of this game")
            rival = BLACK if self.color == WHITE else WHITE
            self.opponent = player_name(event, rival)
            log.info("%s: playing %s as %s", self.id, self.opponent, "P1/White" if self.color == WHITE else "P2/Black")
            try:
                self.engine.new_game()
            except EngineError as exc:
                log.error("%s: engine failed on new_game (%s)", self.id, exc)
                if not self._restart_engine():
                    log.error("%s: engine unavailable; will fall back to legal moves", self.id)
            self.on_state(event.get("state") or {})
        elif kind == "gameState":
            self.on_state(event)
        elif kind == "chatLine":
            log.info("%s chat [%s] %s: %s", self.id, event.get("room"), event.get("username"), event.get("text"))
        elif kind == "opponentGone":
            log.info("%s: opponent gone (%s)", self.id, event)

    def on_state(self, state: dict) -> None:
        if self.color is None:
            return
        moves = (state.get("moves") or "").split()
        status = state.get("status", "started")
        try:
            pos, tkn = pm.replay(moves, strict=False)
        except NotationError as exc:
            log.error("%s: cannot replay PlayStrategy moves (%s); not moving", self.id, exc)
            return
        self.ps_moves = moves
        if status != "started":
            self.final_state = state
            return
        if pos.side != self.color:
            return
        if self.moved_at == len(moves):
            return  # already answered this position (stream echo / reconnection)
        outcome = pos.is_terminal()
        if outcome is not None:
            # tk-core adjudicates here (in practice only its 500-ply cap, which
            # PlayStrategy does not have) but the server says the game is on:
            # the engine would refuse the position, so keep playing legal moves.
            log.warning("%s: tk-core sees the game over (%s) but PlayStrategy does not; playing any legal move", self.id, outcome.termination)
            ps_move = pm.any_legal_ps_move(pos)
        else:
            ps_move = self.choose(pos, tkn, state)
        if ps_move is None:
            log.warning("%s: no move available", self.id)
            return
        if not self._post_move(ps_move):
            return
        self.moved_at = len(moves)
        log.info("%s: move %d %s (%s) %s", self.id, len(moves) + 1, ps_move, pm.ps_to_tkn(pos, ps_move), self.engine.last_info[:90])

    def _post_move(self, ps_move: str) -> bool:
        """Posts a move, retrying transient failures up to 4 attempts total
        (0.5/1/2/4 s between them). A 400 (the game ended, or it is not our
        turn any more) is not retried. A 429 waits ``retry_after`` before the
        next attempt. Returns whether the move was accepted."""
        delays = (0.5, 1.0, 2.0, 4.0)
        for attempt in range(4):
            try:
                self.client.make_move(self.id, ps_move)
                return True
            except ApiError as exc:
                if exc.status == 400:
                    log.warning("%s: move %s rejected: %s", self.id, ps_move, exc)
                    return False
                if attempt == 3:
                    log.warning("%s: move %s failed after %d attempts: %s", self.id, ps_move, attempt + 1, exc)
                    return False
                if exc.status == 429:
                    log.warning("%s: move %s rate limited, retrying in %.0f s", self.id, ps_move, exc.retry_after)
                    time.sleep(exc.retry_after)
                else:
                    log.warning("%s: move %s failed (%s), retrying in %.1f s", self.id, ps_move, exc, delays[attempt])
                    time.sleep(delays[attempt])
            except (OSError, requests.RequestException) as exc:
                if attempt == 3:
                    log.warning("%s: move %s failed after %d attempts: %s", self.id, ps_move, attempt + 1, exc)
                    return False
                log.warning("%s: move %s failed (%s), retrying in %.1f s", self.id, ps_move, exc, delays[attempt])
                time.sleep(delays[attempt])
        return False

    def _restart_engine(self) -> bool:
        """Replaces a dead engine with a fresh one from the factory, up to
        ``MAX_ENGINE_RESTARTS`` per game. Returns whether a usable engine is
        now in ``self.engine``."""
        if self.engine_restarts >= self.MAX_ENGINE_RESTARTS:
            return False
        self.engine_restarts += 1
        log.warning("%s: restarting the engine (%d/%d)", self.id, self.engine_restarts, self.MAX_ENGINE_RESTARTS)
        try:
            self.engine.quit()
        except EngineError:
            pass
        try:
            self.engine = self.engine_factory()
            self.engine.new_game()
        except EngineError as exc:
            log.error("%s: cannot restart the engine: %s", self.id, exc)
            return False
        return True

    def _bestmove(self, tkn: list[str], state: dict) -> str | None:
        wtime = state.get("wtime")
        btime = state.get("btime")
        if isinstance(wtime, int) and isinstance(btime, int) and wtime < 2**31 and btime < 2**31:
            margin = self.cfg.latency_ms
            if self.color == WHITE:
                wtime = max(50, wtime - margin)
            else:
                btime = max(50, btime - margin)
            return self.engine.bestmove(
                tkn,
                wtime_ms=wtime,
                btime_ms=btime,
                winc_ms=int(state.get("winc") or 0),
                binc_ms=int(state.get("binc") or 0),
            )
        # correspondence / unlimited: PlayStrategy sends huge or missing clocks
        return self.engine.bestmove(tkn, movetime_ms=self.cfg.correspondence_movetime_ms)

    def choose(self, pos, tkn: list[str], state: dict) -> str | None:
        try:
            best = self._bestmove(tkn, state)
        except EngineError as exc:
            log.error("%s: engine failed (%s)", self.id, exc)
            if not self._restart_engine():
                log.error("%s: engine unavailable; playing any legal move", self.id)
                return pm.any_legal_ps_move(pos)
            try:
                best = self._bestmove(tkn, state)
            except EngineError as exc2:
                log.error("%s: engine failed again after restart (%s); playing any legal move", self.id, exc2)
                return pm.any_legal_ps_move(pos)
        if best is None:
            # The engine considers the game over (e.g. its 500-ply cap) but
            # PlayStrategy does not: keep the game alive with a legal move.
            log.warning("%s: engine answered 'bestmove none' with the game still on", self.id)
            return pm.any_legal_ps_move(pos)
        try:
            return pm.tkn_to_ps(pos, best)
        except NotationError as exc:
            log.error("%s: engine move %s is not legal here (%s)", self.id, best, exc)
            return pm.any_legal_ps_move(pos)

    # ------------------------------------------------------------ closing

    def finished(self) -> bool:
        return self.final_state is not None

    def to_tkn(self) -> str:
        pos, tkn = pm.replay(self.ps_moves)
        state = self.final_state or {}
        clock = self.full.get("clock") or {}
        tc = f"{int(clock.get('initial', 0)) // 1000}+{int(clock.get('increment', 0)) // 1000}" if clock else "-"
        created = self.full.get("createdAt")
        date = dt.datetime.fromtimestamp(created / 1000, tz=dt.UTC).date() if created else None
        return game_to_tkn(
            event=f"PlayStrategy {self.id}",
            white=player_name(self.full, WHITE),
            black=player_name(self.full, BLACK),
            tkn_moves=tkn,
            final=pos,
            adjudication=ps_adjudication(
                state.get("status", "unknownFinish"),
                {"p1": "white", "p2": "black", "white": "white", "black": "black"}.get(state.get("winner") or ""),
            ),
            time_control=tc,
            date=date,
            headers={"Site": f"https://playstrategy.org/{self.id}"},
        )


# ---------------------------------------------------------------------- bot


class Bot:
    def __init__(self, client: PlayStrategy, cfg: Config, me: str, engine_factory: Callable[[], TkpEngine]) -> None:
        self.client = client
        self.cfg = cfg
        self.me = me.lower()
        self.engine_factory = engine_factory
        self.games: dict[str, threading.Thread] = {}
        self.lock = threading.Lock()
        self.matchmaker: Matchmaker | None = None

    def games_in_progress(self) -> int:
        with self.lock:
            return sum(1 for t in self.games.values() if t.is_alive())

    # ----------------------------------------------------------- events

    def handle(self, event: dict) -> None:
        kind = event.get("type")
        if kind == "challenge":
            c = event["challenge"]
            if (c.get("challenger") or {}).get("id", "").lower() == self.me:
                if self.matchmaker:
                    self.matchmaker.on_outgoing_challenge(c)
                return
            reason = decide_challenge(c, self.cfg, self.games_in_progress())
            who = (c.get("challenger") or {}).get("name", "?")
            try:
                if reason is None:
                    log.info("accepting challenge %s from %s (%s, %s)", c.get("id"), who, (c.get("timeControl") or {}).get("show"), "rated" if c.get("rated") else "casual")
                    self.client.accept_challenge(c["id"])
                else:
                    log.info("declining challenge %s from %s: %s", c.get("id"), who, reason)
                    self.client.decline_challenge(c["id"], reason)
            except ApiError as exc:
                log.warning("challenge %s: %s", c.get("id"), exc)
        elif kind == "gameStart":
            game = event.get("game") or {}
            self.start_game(game.get("id", ""), (game.get("opponent") or {}).get("id"))
        elif kind == "gameFinish":
            game = event.get("game") or {}
            log.info("game %s finished", game.get("id"))
        elif kind == "challengeDeclined":
            if self.matchmaker:
                self.matchmaker.on_declined(event.get("challenge") or {})
        elif kind == "challengeCanceled":
            if self.matchmaker:
                self.matchmaker.on_canceled(event.get("challenge") or {})

    def start_game(self, game_id: str, opponent: str | None) -> None:
        if not game_id:
            return
        with self.lock:
            if game_id in self.games and self.games[game_id].is_alive():
                return
            thread = threading.Thread(target=self.play, args=(game_id,), name=f"game-{game_id}", daemon=True)
            self.games[game_id] = thread
        if self.matchmaker:
            self.matchmaker.on_game_start(opponent)
        thread.start()

    # ------------------------------------------------------------- games

    def play(self, game_id: str) -> None:
        log.info("game %s: https://playstrategy.org/%s", game_id, game_id)
        try:
            game = Game(self.client, self.engine_factory, game_id, self.me, self.cfg)
        except EngineError as exc:
            log.error("game %s: cannot start the engine: %s", game_id, exc)
            return
        greeted = False
        try:
            consecutive_failures = 0
            while not game.finished():
                try:
                    for event in self.client.stream_game(game_id):
                        consecutive_failures = 0
                        game.on_event(event)
                        if not greeted and self.cfg.greeting and game.color is not None:
                            greeted = True
                            try:
                                self.client.chat(game_id, self.cfg.greeting)
                            except ApiError:
                                pass
                        if game.finished():
                            break
                    if game.finished():
                        break
                    log.info("game %s: stream closed, reconnecting", game_id)
                except (ApiError, OSError) as exc:
                    if isinstance(exc, ApiError) and exc.status == 404:
                        log.warning("game %s: not found", game_id)
                        break
                    consecutive_failures += 1
                    log.warning("game %s: stream error (%s), consecutive failure %d/6", game_id, exc, consecutive_failures)
                    if consecutive_failures >= 6:
                        log.warning("game %s: giving up after %d consecutive stream failures", game_id, consecutive_failures)
                        break
                time.sleep(min(30, 2**consecutive_failures))
        except Exception:  # noqa: BLE001 - one game must never take the bot down
            log.exception("game %s: unexpected failure", game_id)
        finally:
            game.engine.quit()
            self.save(game)

    def save(self, game: Game) -> None:
        if not game.full:
            return
        try:
            self.cfg.games_dir.mkdir(parents=True, exist_ok=True)
            stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
            path = self.cfg.games_dir / f"{stamp}-{game.id}.tkn"
            path.write_text(game.to_tkn(), encoding="utf-8")
            state = game.final_state or {}
            log.info("game %s: %s, winner %s, saved to %s", game.id, state.get("status"), state.get("winner", "-"), path)
        except (OSError, NotationError, ValueError) as exc:
            log.warning("game %s: cannot save TKN: %s", game.id, exc)

    # -------------------------------------------------------------- loop

    def run(self, stop: threading.Event) -> None:
        backoff = 1
        idle_backoff = 1
        while not stop.is_set():
            try:
                log.info("listening for events as %s", self.me)
                for event in self.client.stream_events():
                    backoff = 1
                    idle_backoff = 1
                    self.handle(event)
                    if stop.is_set():
                        break
                else:
                    # The stream closed cleanly (no exception). PlayStrategy
                    # ends an idle event stream after well under a second, so a
                    # fixed pace here is ~86k requests a day against a server
                    # whose terms forbid unreasonable load. Back off while the
                    # stream carries nothing; any event resets it. The cap stays
                    # low because an incoming challenge is only seen on
                    # reconnect, and challenges expire.
                    if not stop.is_set():
                        log.info("event stream closed cleanly, reconnecting in %d s", idle_backoff)
                        stop.wait(idle_backoff)
                        idle_backoff = min(IDLE_RECONNECT_CAP_S, idle_backoff * 2)
            except (ApiError, OSError) as exc:
                log.warning("event stream error: %s (retry in %d s)", exc, backoff)
                stop.wait(backoff)
                backoff = min(60, backoff * 2)


# --------------------------------------------------------------------- CLI


def engine_factory(cfg: Config) -> Callable[[], TkpEngine]:
    def make() -> TkpEngine:
        return TkpEngine([str(cfg.engine)], cfg.options)

    return make


def token_from_env() -> str:
    token = os.environ.get("PLAYSTRATEGY_TOKEN", "").strip()
    if not token:
        sys.exit("PLAYSTRATEGY_TOKEN is not set (an OAuth token with the bot:play scope)")
    return token


def parse_clock(text: str) -> tuple[int, int]:
    """``"5+2"`` (minutes+seconds) or ``"300+2"`` (seconds when >= 60)."""
    base, _, inc = text.partition("+")
    limit = int(base)
    limit_s = limit * 60 if limit < 60 else limit
    return limit_s, int(inc or 0)


def build_config(args: argparse.Namespace) -> Config:
    options: dict[str, str] = {
        # PlayStrategy does not apply the threefold-repetition rule (ADR
        # 0020, ADR 0023): the engine's own search would otherwise treat a
        # repeated position as a draw the platform itself never calls one.
        # `--opt RepetitionDraw=true` still overrides this, applied below.
        "RepetitionDraw": "false",
    }
    # A bare tk-engine defaults to the v1 files (ADR 0013 addendum
    # 2026-10-10), so an empty flag must be sent as an empty value to turn the
    # file off.
    options["NetFile"] = str(Path(args.net).resolve()) if args.net else ""
    options["BookFile"] = str(Path(args.book).resolve()) if args.book else ""
    options["TbPath"] = str(Path(args.tb).resolve()) if args.tb else ""
    options["LongNetFile"] = str(Path(args.long_net).resolve()) if args.long_net else ""
    if args.hash:
        options["Hash"] = str(args.hash)
    for item in args.opt or []:
        name, _, value = item.partition("=")
        if not value:
            sys.exit(f"--opt expects Name=Value, got {item!r}")
        options[name] = value
    return Config(
        engine=Path(args.engine).resolve(),
        options=options,
        min_initial_s=args.min_initial,
        min_increment_s=args.min_increment,
        max_games=args.max_games,
        accept_bots=not args.no_bots,
        accept_rated=not args.casual_only,
        accept_casual=not args.rated_only,
        latency_ms=args.latency_ms,
        games_dir=Path(args.games_dir),
        greeting=None if args.no_greeting else Config.greeting,
    )


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("-v", "--verbose", action="store_true", help="debug logging, including every TKP line")
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("whoami", help="show the account behind PLAYSTRATEGY_TOKEN")
    sub.add_parser("upgrade", help="turn the account into a BOT account (irreversible; no games played yet)")

    play = sub.add_parser("play", help="accept challenges and play")
    play.add_argument("--engine", default=str(DEFAULT_ENGINE))
    play.add_argument("--net", default=str(DEFAULT_NET), help="NetFile (.safetensors); '' for the classic searcher")
    play.add_argument("--book", default=str(DEFAULT_BOOK), help="BookFile (.tkb); default: the champion's own book; '' plays without a book")
    play.add_argument("--long-net", default="", help="LongNetFile (.safetensors) played at long time budgets; '' plays without one")
    play.add_argument("--hash", type=int, default=0, help="Hash option in MiB (0 = engine default)")
    play.add_argument(
        "--tb",
        default=str(DEFAULT_TB) if DEFAULT_TB.is_dir() else "",
        help="TbPath (tablebase root); default: data/tablebases/kazakh when present; '' plays without tablebases",
    )
    play.add_argument("--opt", action="append", metavar="Name=Value", help="extra setoption (repeatable)")
    play.add_argument("--min-initial", type=int, default=180, help="minimum initial clock in seconds (default 180)")
    play.add_argument("--min-increment", type=int, default=0, help="minimum increment in seconds")
    play.add_argument("--max-games", type=int, default=1, help="concurrent games (default 1: one engine, all the CPU)")
    play.add_argument("--no-bots", action="store_true", help="decline challenges from other bots")
    play.add_argument("--casual-only", action="store_true")
    play.add_argument("--rated-only", action="store_true")
    play.add_argument("--latency-ms", type=int, default=500, help="clock margin kept back for the network")
    play.add_argument("--games-dir", default=str(DEFAULT_GAMES_DIR), help="where finished games are saved as .tkn")
    play.add_argument("--no-greeting", action="store_true")
    mm = play.add_argument_group("outgoing challenges")
    mm.add_argument("--matchmaking", action="store_true", help="challenge online humans while idle")
    mm.add_argument("--challenge", action="append", metavar="USER", default=[], help="user to challenge (repeatable); implies --matchmaking")
    mm.add_argument("--mm-clock", default="5+2", help="clock of outgoing challenges (default 5+2)")
    mm.add_argument("--mm-rated", action="store_true", help="outgoing challenges rated (default casual)")
    mm.add_argument("--mm-interval", type=float, default=300.0, help="seconds between outgoing challenges")
    mm.add_argument("--mm-no-leaderboard", action="store_true", help="do not read the Togyzqumalaq top-200 page for candidates")
    mm.add_argument("--mm-bots", action="store_true", help="also challenge other bots")
    mm.add_argument("--state", default=str(DEFAULT_STATE), help="file remembering who declined")
    mm.add_argument("--dry-run", action="store_true", help="log who would be challenged, send nothing")

    args = parser.parse_args(argv)
    logging.basicConfig(
        level=logging.DEBUG if args.verbose else logging.INFO,
        format="%(asctime)s %(levelname).1s %(name)s: %(message)s",
        datefmt="%H:%M:%S",
    )
    logging.getLogger("urllib3").setLevel(logging.WARNING)

    client = PlayStrategy(token_from_env())
    if args.command == "whoami":
        acct = client.account()
        print(f"{acct.get('username')} (id {acct.get('id')}), title: {acct.get('title') or '-'}")
        if acct.get("title") != "BOT":
            print("not a BOT account yet: run `bot.py upgrade` (irreversible, requires zero games played)")
        return
    if args.command == "upgrade":
        acct = client.account()
        if acct.get("title") == "BOT":
            print(f"{acct.get('username')} is already a BOT account")
            return
        print(client.upgrade_to_bot())
        print(f"{acct.get('username')} is now a BOT account")
        return

    cfg = build_config(args)
    if not cfg.engine.exists():
        sys.exit(f"engine not found: {cfg.engine} (cargo build --release -p tk-engine)")
    acct = client.account()
    me = acct["id"]
    if acct.get("title") != "BOT":
        sys.exit(f"{acct.get('username')} is not a BOT account: run `bot.py upgrade` first")
    log.info("engine %s with %s", cfg.engine.name, ", ".join(f"{k}={Path(v).name if os.sep in v or '/' in v else v}" for k, v in cfg.options.items()) or "defaults")
    # Fail early if the engine or the network file is broken, not at the first challenge.
    engine_factory(cfg)().quit()

    bot = Bot(client, cfg, me, engine_factory(cfg))
    stop = threading.Event()
    threads: list[threading.Thread] = []
    if args.matchmaking or args.challenge:
        limit_s, inc_s = parse_clock(args.mm_clock)
        mm_cfg = MatchmakingConfig(
            interval_s=args.mm_interval,
            clock_limit_s=limit_s,
            clock_increment_s=inc_s,
            rated=args.mm_rated,
            users=args.challenge,
            use_leaderboard=not args.mm_no_leaderboard,
            challenge_bots=args.mm_bots,
            dry_run=args.dry_run,
            state_path=Path(args.state),
        )
        bot.matchmaker = Matchmaker(client, mm_cfg, me, bot.games_in_progress)
        t = threading.Thread(target=bot.matchmaker.run_forever, args=(stop,), name="matchmaking", daemon=True)
        threads.append(t)
        t.start()
    try:
        bot.run(stop)
    except KeyboardInterrupt:
        log.info("stopping")
    finally:
        stop.set()


if __name__ == "__main__":
    main()

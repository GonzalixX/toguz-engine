"""The game state machine and the challenge policy, driven by fakes."""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import pytest

import bot as b
import ps_moves as pm
from matchmaking import Matchmaker, MatchmakingConfig
from ps_client import ApiError
from tkp_engine import EngineError
from tkrules import BLACK, WHITE, Position

HERE = Path(__file__).resolve().parent
ME = "priapo"


class FakeClient:
    def __init__(self) -> None:
        self.moves: list[tuple[str, str]] = []
        self.chat_lines: list[str] = []
        self.accepted: list[str] = []
        self.declined: list[tuple[str, str]] = []
        self.challenges: list[dict] = []
        self.cancelled: list[str] = []
        self.status: list[dict] = []
        self.reject_moves = False
        self.move_errors: list[Exception] = []  # popped, in order, before any real attempt
        self.move_call_count = 0

    def make_move(self, game_id, move, offering_draw=False):
        self.move_call_count += 1
        if self.move_errors:
            raise self.move_errors.pop(0)
        if self.reject_moves:
            raise ApiError(400, '{"error":"Not your turn, or game already over"}', "/move")
        self.moves.append((game_id, move))
        return {"ok": True}

    def chat(self, game_id, text, room="player"):
        self.chat_lines.append(text)

    def accept_challenge(self, cid):
        self.accepted.append(cid)

    def decline_challenge(self, cid, reason="generic"):
        self.declined.append((cid, reason))

    def challenge(self, username, **kw):
        self.challenges.append({"user": username, **kw})
        return {"challenge": {"id": f"ch-{len(self.challenges)}", "url": "u"}}

    def cancel_challenge(self, cid):
        self.cancelled.append(cid)

    def users_status(self, ids):
        return [s for s in self.status if s["id"] in ids]

    def user_games(self, username, perf, max_games=100):
        return []

    def leaderboard_usernames(self, perf, top=200):
        return ["esentai_a", "mbappe29", "PS-Greedy-Two-Move"]


class FakeEngine:
    """Answers with the first legal TKN move, or a scripted reply."""

    def __init__(self, replies: list[str | None] | None = None) -> None:
        self.replies = list(replies or [])
        self.calls: list[dict] = []
        self.new_games = 0
        self.last_info = "info depth 1 score 0"
        self.quit_called = False

    def new_game(self):
        self.new_games += 1

    def bestmove(self, moves, **kw):
        self.calls.append({"moves": list(moves), **kw})
        if self.replies:
            return self.replies.pop(0)
        pos, _ = pm.replay([])
        for m in moves:
            pos.apply(pos.parse_move(m))
        return pos.move_to_notation(pos.legal_moves()[0])

    def quit(self, timeout=5.0):
        self.quit_called = True


class FailingEngine:
    """``new_game`` succeeds; every ``bestmove`` raises. For engine-restart tests."""

    def __init__(self) -> None:
        self.quit_called = False
        self.last_info = ""

    def new_game(self):
        pass

    def bestmove(self, moves, **kw):
        raise EngineError("the engine died")

    def quit(self, timeout=5.0):
        self.quit_called = True


class FlakyStream:
    """A ``client.stream_game`` replacement scripted with a fixed sequence.

    Each item is either an ``Exception`` instance (raised on the first
    ``next()`` of that connection attempt) or an iterable of events (yielded
    in full, then the connection closes cleanly). Once the sequence is
    exhausted, the last item repeats."""

    def __init__(self, sequence: list) -> None:
        self.sequence = list(sequence)
        self.call_count = 0

    def __call__(self, game_id: str):
        item = self.sequence[min(self.call_count, len(self.sequence) - 1)]
        self.call_count += 1
        return self._replay(item)

    def _replay(self, item):
        if isinstance(item, Exception):
            raise item
            yield  # pragma: no cover - unreachable, keeps this a generator
        yield from item


def game_full(me_as: str, moves: str = "", **state) -> dict:
    players = {"p1": {"id": "rival", "name": "Rival", "rating": 1800}, "p2": {"id": "rival", "name": "Rival", "rating": 1800}}
    players[me_as] = {"id": ME, "name": "Priapo", "title": "BOT", "rating": 1500}
    st = {"type": "gameState", "moves": moves, "wtime": 300000, "btime": 300000, "winc": 2000, "binc": 2000, "status": "started"}
    st.update(state)
    return {
        "type": "gameFull",
        "id": "abcd1234",
        "rated": False,
        "variant": {"key": "togyzkumalak"},
        "clock": {"initial": 300000, "increment": 2000},
        "createdAt": 1789767576436,
        "p1": players["p1"],
        "p2": players["p2"],
        "initialFen": "startpos",
        "state": st,
    }


def make_game(engine=None, client=None, cfg=None):
    client = client or FakeClient()
    engine = engine or FakeEngine()
    game = b.Game(client, lambda: engine, "abcd1234", ME, cfg or b.Config())
    return game, client, engine


# ------------------------------------------------------------------ colour


def test_our_color_reads_p1_p2_and_legacy_keys():
    assert b.our_color(game_full("p1"), ME) == WHITE
    assert b.our_color(game_full("p2"), ME) == BLACK
    legacy = {"white": {"id": "x"}, "black": {"id": ME}}
    assert b.our_color(legacy, ME) == BLACK
    assert b.our_color({"p1": {"id": "a"}, "p2": {"id": "b"}}, ME) is None


# ------------------------------------------------------------- state machine


def test_as_p1_the_bot_moves_first_with_the_real_clocks():
    game, client, engine = make_game()
    game.on_event(game_full("p1"))
    assert engine.new_games == 1
    assert len(client.moves) == 1
    game_id, move = client.moves[0]
    assert game_id == "abcd1234"
    # The engine got our clock minus the latency margin and the rival's as is.
    call = engine.calls[0]
    assert call["moves"] == []
    assert call["wtime_ms"] == 300000 - 500 and call["btime_ms"] == 300000
    assert call["winc_ms"] == 2000 and call["binc_ms"] == 2000
    # The posted move is a legal PlayStrategy move from the initial position.
    pm.ps_to_move(Position.initial(), move)
    assert game.moved_at == 0


def test_as_p2_the_bot_waits_for_p1():
    game, client, engine = make_game()
    game.on_event(game_full("p2"))
    assert client.moves == [] and engine.calls == []
    game.on_event({"type": "gameState", "moves": "e1f2", "wtime": 299000, "btime": 300000, "winc": 2000, "binc": 2000, "status": "started"})
    assert len(client.moves) == 1
    assert engine.calls[0]["moves"] == ["54"]
    assert engine.calls[0]["btime_ms"] == 300000 - 500
    pos, _ = pm.replay(["e1f2"])
    pm.ps_to_move(pos, client.moves[0][1])


def test_the_echo_of_our_own_move_and_reconnections_do_not_move_twice():
    game, client, engine = make_game()
    game.on_event(game_full("p1"))
    # Same position again (reconnection replays gameFull): no second move.
    game.on_event(game_full("p1"))
    assert len(client.moves) == 1
    # Our move echoed by the server: it is the rival's turn, nothing to do.
    ours = client.moves[0][1]
    game.on_event({"type": "gameState", "moves": ours, "wtime": 299500, "btime": 300000, "winc": 2000, "binc": 2000, "status": "started"})
    assert len(client.moves) == 1
    assert len(engine.calls) == 1


def test_bestmove_none_falls_back_to_a_legal_move():
    game, client, engine = make_game(engine=FakeEngine(replies=[None]))
    game.on_event(game_full("p1"))
    assert client.moves == [("abcd1234", "a1i1")]


def test_illegal_engine_move_falls_back_to_a_legal_move():
    game, client, engine = make_game(engine=FakeEngine(replies=["99"]))
    game.on_event(game_full("p1"))
    assert client.moves == [("abcd1234", "a1i1")]


def test_rejected_move_is_not_marked_as_played():
    game, client, engine = make_game()
    client.reject_moves = True
    game.on_event(game_full("p1"))
    assert game.moved_at is None


def test_correspondence_clocks_use_a_fixed_movetime():
    cfg = b.Config(correspondence_movetime_ms=1234)
    game, client, engine = make_game(cfg=cfg)
    game.on_event(game_full("p1", wtime=2**31, btime=2**31))
    assert engine.calls[0]["movetime_ms"] == 1234
    assert len(client.moves) == 1


def test_finished_game_is_recorded_and_written_as_valid_tkn(tmp_path):
    fixture = json.loads((HERE / "data" / "PBykA9XB.json").read_text(encoding="utf-8-sig"))
    moves = fixture["moves"].split()
    game, client, engine = make_game()
    game.on_event(game_full("p2"))
    # Feed the whole real game, then its end.
    game.on_event({"type": "gameState", "moves": " ".join(moves), "wtime": 1, "btime": 1, "winc": 0, "binc": 0, "status": "variantEnd", "winner": "p2"})
    assert game.finished()
    text = game.to_tkn()
    assert '[Result "0-1"]' in text
    assert '[Termination "threshold"]' in text or '[Termination "atsyrau"]' in text
    assert text.rstrip().endswith("0-1")
    assert f"{(len(moves) + 1) // 2}." in text
    out = tmp_path / "g.tkn"
    out.write_text(text, encoding="utf-8")
    tools = b.REPO / "target" / "release" / ("tk-tools.exe" if b.os.name == "nt" else "tk-tools")
    if tools.exists():
        import subprocess

        res = subprocess.run([str(tools), "tkn", "check", "--quiet", str(out)], capture_output=True, text=True)
        assert res.returncode == 0, res.stdout + res.stderr


def test_game_aborted_before_any_move_is_written_with_a_star(tmp_path):
    game, client, engine = make_game()
    game.on_event(game_full("p2"))
    game.on_event({"type": "gameState", "moves": "", "wtime": 300000, "btime": 300000, "winc": 2000, "binc": 2000, "status": "aborted"})
    text = game.to_tkn()
    assert '[Result "*"]' in text and text.rstrip().endswith("*")
    assert "Termination" not in text


# ---------------------------------------------------------------- challenges


def challenge(**over) -> dict:
    c = {
        "id": "ch1",
        "challenger": {"id": "rival", "name": "Rival", "title": None, "rating": 1800},
        "variant": {"key": "togyzkumalak"},
        "rated": True,
        "speed": "blitz",
        "timeControl": {"type": "clock", "limit": 300, "increment": 2, "show": "5+2"},
    }
    c.update(over)
    return c


def test_challenge_policy():
    cfg = b.Config()
    assert b.decide_challenge(challenge(), cfg, 0) is None
    assert b.decide_challenge(challenge(variant={"key": "standard"}), cfg, 0) == "variant"
    assert b.decide_challenge(challenge(timeControl={"type": "correspondence", "daysPerTurn": 2}), cfg, 0) == "timeControl"
    assert b.decide_challenge(challenge(timeControl={"type": "clock", "limit": 60, "increment": 0}), cfg, 0) == "tooFast"
    assert b.decide_challenge(challenge(), cfg, 1) == "later"
    assert b.decide_challenge(challenge(challenger={"id": "b", "title": "BOT"}), b.Config(accept_bots=False), 0) == "noBot"
    assert b.decide_challenge(challenge(rated=True), b.Config(accept_rated=False), 0) == "casual"
    assert b.decide_challenge(challenge(rated=False), b.Config(accept_casual=False), 0) == "rated"
    assert b.decide_challenge(challenge(), b.Config(min_increment_s=3), 0) == "tooFast"


def test_bot_accepts_and_declines_through_the_client():
    client = FakeClient()
    bot = b.Bot(client, b.Config(), ME, FakeEngine)
    bot.handle({"type": "challenge", "challenge": challenge()})
    bot.handle({"type": "challenge", "challenge": challenge(id="ch2", variant={"key": "oware"})})
    # Our own outgoing challenge echoed back must not be accepted or declined.
    bot.handle({"type": "challenge", "challenge": challenge(id="ch3", challenger={"id": ME, "name": "Priapo", "title": "BOT"})})
    assert client.accepted == ["ch1"]
    assert client.declined == [("ch2", "variant")]


# --------------------------------------------------------------- matchmaking


def test_matchmaker_challenges_one_online_idle_human_and_respects_declines(tmp_path):
    client = FakeClient()
    client.status = [
        {"id": "esentai_a", "online": False},
        {"id": "mbappe29", "online": True, "playing": False},
        {"id": "PS-Greedy-Two-Move", "online": True, "playing": False, "title": "BOT"},
    ]
    clock = {"t": 1000.0}
    cfg = MatchmakingConfig(interval_s=300, challenge_timeout_s=60, state_path=tmp_path / "state.json", use_past_opponents=False)
    mm = Matchmaker(client, cfg, ME, lambda: 0, now=lambda: clock["t"])
    assert mm.tick() == "mbappe29"
    sent = client.challenges[0]
    assert sent["variant"] == "togyzkumalak" and sent["rated"] is False
    assert sent["limit_s"] == 300 and sent["increment_s"] == 2
    # A pending challenge blocks further ones; after the timeout it is cancelled.
    assert mm.tick() is None
    clock["t"] += 61
    assert mm.tick() is None
    assert client.cancelled == ["ch-1"]
    # Declined with noBot: never again, persisted.
    mm.on_declined({"id": "ch-1", "destUser": {"id": "mbappe29"}, "declineReasonKey": "noBot"})
    clock["t"] += 400
    assert mm.tick() is None
    assert json.loads((tmp_path / "state.json").read_text())["blocked"] == {"mbappe29": "nobot"}
    # Bots are skipped unless asked for.
    cfg.challenge_bots = True
    clock["t"] += 400
    assert mm.tick() == "PS-Greedy-Two-Move"


def test_matchmaker_cools_down_a_user_who_leaves_a_challenge_unanswered(tmp_path):
    client = FakeClient()
    client.status = [{"id": "mbappe29", "online": True, "playing": False}]
    clock = {"t": 1000.0}
    cfg = MatchmakingConfig(interval_s=300, challenge_timeout_s=60, state_path=tmp_path / "state.json", use_past_opponents=False)
    mm = Matchmaker(client, cfg, ME, lambda: 0, now=lambda: clock["t"])
    assert mm.tick() == "mbappe29"
    clock["t"] += 61
    assert mm.tick() is None
    assert client.cancelled == ["ch-1"]
    # The only candidate is not asked again within 24 h, and the cooldown is persisted.
    clock["t"] += 400
    assert mm.tick() is None
    assert len(client.challenges) == 1
    assert "mbappe29" in json.loads((tmp_path / "state.json").read_text())["cooldown"]
    clock["t"] += 24 * 3600
    assert mm.tick() == "mbappe29"


def test_matchmaker_never_challenges_while_a_game_is_on_or_in_dry_run(tmp_path):
    client = FakeClient()
    client.status = [{"id": "mbappe29", "online": True, "playing": False}]
    cfg = MatchmakingConfig(interval_s=0, use_past_opponents=False, dry_run=True)
    mm = Matchmaker(client, cfg, ME, lambda: 1)
    assert mm.tick() is None
    mm = Matchmaker(client, cfg, ME, lambda: 0)
    assert mm.tick() == "mbappe29"
    assert client.challenges == []


def test_parse_clock():
    assert b.parse_clock("5+2") == (300, 2)
    assert b.parse_clock("300+2") == (300, 2)
    assert b.parse_clock("20+10") == (1200, 10)
    assert b.parse_clock("3") == (180, 0)


# ------------------------------------------------------------ resilience


@pytest.fixture
def no_sleep(monkeypatch):
    monkeypatch.setattr(b.time, "sleep", lambda s: None)


def started_state(moves: str = "") -> dict:
    return {"type": "gameState", "moves": moves, "wtime": 300000, "btime": 300000, "winc": 2000, "binc": 2000, "status": "started"}


def make_bot(client, tmp_path, factory=None):
    cfg = b.Config(games_dir=tmp_path, greeting=None)
    return b.Bot(client, cfg, ME, factory or FakeEngine)


def test_play_reconnects_after_stream_errors_and_saves_the_game(tmp_path, no_sleep):
    client = FakeClient()
    stream = FlakyStream([OSError("reset"), OSError("reset"), [game_full("p2"), dict(started_state(), status="aborted")]])
    client.stream_game = stream
    make_bot(client, tmp_path).play("abcd1234")
    assert stream.call_count == 3
    assert len(list(tmp_path.glob("*.tkn"))) == 1


def test_play_only_counts_consecutive_failures(tmp_path, no_sleep):
    client = FakeClient()
    sequence: list = [[game_full("p2")]]
    for _ in range(8):  # eight failures, each followed by a working connection
        sequence += [OSError("reset"), [started_state()]]
    sequence.append([dict(started_state(), status="aborted")])
    stream = FlakyStream(sequence)
    client.stream_game = stream
    make_bot(client, tmp_path).play("abcd1234")
    assert stream.call_count == len(sequence)
    assert len(list(tmp_path.glob("*.tkn"))) == 1


def test_play_gives_up_after_six_consecutive_failures(tmp_path, no_sleep):
    client = FakeClient()
    stream = FlakyStream([OSError("down")])
    client.stream_game = stream
    make_bot(client, tmp_path).play("abcd1234")
    assert stream.call_count == 6
    assert list(tmp_path.glob("*.tkn")) == []


def test_engine_death_restarts_the_engine_once_and_moves():
    client = FakeClient()
    dead, alive = FailingEngine(), FakeEngine()
    engines = [dead, alive]
    game = b.Game(client, lambda: engines.pop(0), "abcd1234", ME, b.Config())
    game.on_event(game_full("p1"))
    assert game.engine is alive
    assert game.engine_restarts == 1
    assert dead.quit_called
    assert len(client.moves) == 1
    assert len(alive.calls) == 1  # the move came from the new engine, not the fallback


def test_engine_death_beyond_the_restart_budget_falls_back_to_legal_moves():
    client = FakeClient()
    game = b.Game(client, FailingEngine, "abcd1234", ME, b.Config())
    # One restart per failed move, never more than MAX_ENGINE_RESTARTS per game;
    # each time both the old and the new engine fail, a legal move is played.
    game.on_event(game_full("p1"))
    assert game.engine_restarts == 1
    assert client.moves == [("abcd1234", "a1i1")]
    ours = client.moves[0][1]
    pos, _ = pm.replay([ours])
    rival = pm.any_legal_ps_move(pos)
    pos.apply(pm.ps_to_move(pos, rival))
    game.on_event(started_state(f"{ours} {rival}"))
    assert game.engine_restarts == 2
    game.on_event(started_state(f"{ours} {rival} {client.moves[1][1]} {pm.any_legal_ps_move(pos.apply(pm.ps_to_move(pos, client.moves[1][1])))}"))
    assert game.engine_restarts == b.Game.MAX_ENGINE_RESTARTS  # budget exhausted, still moving
    assert len(client.moves) == 3


def test_transient_post_failures_are_retried(no_sleep):
    game, client, engine = make_game()
    client.move_errors = [ApiError(502, "bad gateway", "/move"), ApiError(503, "unavailable", "/move")]
    game.on_event(game_full("p1"))
    assert client.move_call_count == 3
    assert len(client.moves) == 1
    assert game.moved_at == 0


def test_a_400_on_the_post_is_not_retried(no_sleep):
    game, client, engine = make_game()
    client.move_errors = [ApiError(400, '{"error":"Not your turn"}', "/move")]
    game.on_event(game_full("p1"))
    assert client.move_call_count == 1
    assert game.moved_at is None


def test_past_tk_core_ply_cap_the_bot_keeps_playing_legal_moves(monkeypatch):
    game, client, engine = make_game()
    game.on_event(game_full("p2"))
    # PlayStrategy is still playing at ply 500, where tk-core adjudicates
    # (max-plies) -- the only rule the two implementations do not share.
    late = Position(pits=[0] * 9 + [18] * 9, side=BLACK, ply=500)
    assert late.is_terminal() is not None and late.is_terminal().termination == "max-plies"
    monkeypatch.setattr(b.pm, "replay", lambda moves, start=None, strict=True: (late.copy(), []))
    game.on_event(started_state("e1f2"))
    assert client.moves == [("abcd1234", "i2i1")]
    assert engine.calls == []  # the engine was not asked: it would refuse the position


class RecordingStop:
    """A ``threading.Event`` stand-in that records every wait and stops the
    loop once it has been asked to wait ``limit`` times."""

    def __init__(self, limit: int) -> None:
        self.waits: list[float] = []
        self.limit = limit

    def is_set(self) -> bool:
        return len(self.waits) >= self.limit

    def wait(self, timeout: float) -> bool:
        self.waits.append(timeout)
        return self.is_set()


def test_idle_event_stream_backs_off_instead_of_reconnecting_every_second(tmp_path):
    # PlayStrategy closes an idle event stream in well under a second. A fixed
    # reconnection pace would be tens of thousands of requests a day, which its
    # terms of service forbid, so an empty stream has to back off.
    class EmptyStreamClient(FakeClient):
        def __init__(self) -> None:
            super().__init__()
            self.connections = 0

        def stream_events(self):
            self.connections += 1
            return iter(())

    client = EmptyStreamClient()
    stop = RecordingStop(limit=6)
    make_bot(client, tmp_path).run(stop)

    assert stop.waits == [1, 2, 4, 8, 10, 10]  # doubling, capped
    assert client.connections == 6


def test_an_event_resets_the_reconnection_backoff(tmp_path):
    # A stream that actually carried something is not an idle stream: the next
    # reconnection must be immediate again, or the bot would grow sluggish
    # exactly while it is busy.
    class OneEventThenEmpty(FakeClient):
        def __init__(self) -> None:
            super().__init__()
            self.connections = 0

        def stream_events(self):
            self.connections += 1
            if self.connections == 3:
                return iter([{"type": "challengeCanceled", "challenge": {"id": "x"}}])
            return iter(())

    client = OneEventThenEmpty()
    stop = RecordingStop(limit=5)
    make_bot(client, tmp_path).run(stop)

    # 1, 2 while idle; the third stream carries an event and resets it to 1.
    assert stop.waits == [1, 2, 1, 2, 4]


def _play_args(**overrides):
    """A `Namespace` matching the `play` subcommand's own argparse defaults
    (`bot.main`), for `build_config` tests that never invoke the CLI parser
    itself."""
    defaults = dict(
        engine=str(b.DEFAULT_ENGINE),
        net=str(b.DEFAULT_NET),
        book=str(b.DEFAULT_BOOK),
        tb="",
        long_net="",
        hash=0,
        opt=None,
        min_initial=180,
        min_increment=0,
        max_games=1,
        no_bots=False,
        casual_only=False,
        rated_only=False,
        latency_ms=500,
        games_dir=str(b.DEFAULT_GAMES_DIR),
        no_greeting=False,
    )
    defaults.update(overrides)
    return argparse.Namespace(**defaults)


def test_build_config_defaults_repetition_draw_to_false():
    # PlayStrategy does not apply the threefold-repetition rule (ADR 0020,
    # ADR 0023): the engine must be told so, by default, without the operator
    # having to remember `--opt RepetitionDraw=false` every time.
    cfg = b.build_config(_play_args())
    assert cfg.options["RepetitionDraw"] == "false"


def test_build_config_lets_opt_override_repetition_draw():
    cfg = b.build_config(_play_args(opt=["RepetitionDraw=true"]))
    assert cfg.options["RepetitionDraw"] == "true"


def test_build_config_sends_empty_values_to_turn_files_off():
    # `--net '' --book '' --tb ''` must switch the engine's own v1 defaults off.
    cfg = b.build_config(_play_args(net="", book="", tb=""))
    assert cfg.options["NetFile"] == ""
    assert cfg.options["BookFile"] == ""
    assert cfg.options["TbPath"] == ""
    assert cfg.options["LongNetFile"] == ""


def test_build_config_passes_the_long_net(tmp_path):
    long_net = tmp_path / "long.safetensors"
    cfg = b.build_config(_play_args(long_net=str(long_net)))
    assert cfg.options["LongNetFile"] == str(long_net.resolve())


def test_build_config_passes_book_and_tablebases(tmp_path):
    tb = tmp_path / "tb"
    book = tmp_path / "book.tkb"
    config = b.build_config(_play_args(tb=str(tb), book=str(book)))
    assert config.options["TbPath"] == str(tb.resolve())
    assert config.options["BookFile"] == str(book.resolve())

"""No network: fake transport and fake engine."""

import argparse
import json
import subprocess
import sys
from pathlib import Path

import pytest
from fake_qum import FakeEngine, FakeQum
from qum_api import ApiError, QumClient, ensure_token, redact

import qum_match as qm
from tkp_engine import EngineError
from tkrules import Position

HERE = Path(__file__).resolve().parents[1]
REPO = HERE.parents[1]


def client(transport, sleeps=None, **kw):
    sl = sleeps if sleeps is not None else []
    return QumClient(transport=transport, sleep=sl.append, min_gap=0.0, token="t", **kw)


def quiet(*a, **k):
    return None


def ok(body=b"{}", headers=None):
    return 200, body, headers or {}


# --------------------------------------------------------------------- API


def test_429_backoff_then_success():
    seq = [(429, b"{}", {}), (429, b"{}", {}), ok(b'{"ok": 1}')]
    sleeps: list[float] = []
    c = client(lambda *a: seq.pop(0), sleeps)
    assert c.request("GET", "/x") == {"ok": 1}
    assert sleeps == [4.0, 6.0]


def test_429_honours_retry_after():
    seq = [(429, b"{}", {"retry-after": "11"}), ok()]
    sleeps: list[float] = []
    client(lambda *a: seq.pop(0), sleeps).request("POST", "/game/move", {}, idempotent=False)
    assert sleeps == [11.0]


def test_idempotent_requests_retry_network_and_5xx_but_400_does_not():
    state = {"n": 0}

    def flaky(*a):
        state["n"] += 1
        if state["n"] == 1:
            raise OSError("boom")
        if state["n"] == 2:
            return 503, b"", {}
        return ok(b'{"a": 2}')

    assert client(flaky).request("GET", "/x") == {"a": 2}
    with pytest.raises(ApiError):
        client(lambda *a: (400, b"bad", {})).request("GET", "/x")


@pytest.mark.parametrize("call", ["new_game", "move", "think"])
@pytest.mark.parametrize("failure", ["network", "5xx"])
def test_state_changing_posts_are_not_retried(call, failure):
    n = {"n": 0}

    def tr(*a):
        n["n"] += 1
        if failure == "network":
            raise OSError("boom")
        return 502, b"", {}

    c = client(tr)
    with pytest.raises(ApiError):
        {"new_game": lambda: c.new_game(0, "i"), "move": lambda: c.move(1, 0), "think": lambda: c.think(1)}[call]()
    assert n["n"] == 1


def test_retries_exhausted():
    c = QumClient(transport=lambda *a: (429, b"", {}), sleep=lambda s: None, min_gap=0.0, max_retries=2)
    with pytest.raises(ApiError):
        c.request("GET", "/x")


def test_min_gap_and_headers():
    seen = {}
    sleeps: list[float] = []

    def tr(method, url, headers, body):
        seen.update(headers)
        return ok()

    c = QumClient(transport=tr, sleep=sleeps.append, clock=lambda: 0.0, min_gap=0.5, token="abc")
    c.request("GET", "/x")
    c.request("GET", "/y")
    assert sleeps == [0.5]
    assert seen["Authorization"] == "Bearer abc" and "9qum owners" in seen["User-Agent"]


def test_auth_contract_new_with_token_move_and_think_without():
    fake = FakeQum()
    c = client(fake)
    st = c.new_game(0, "i")
    c.move(st["game_id"], 0)
    c.think(st["game_id"])
    assert fake.auth["/game/new"] == {True}
    assert fake.auth["/game/move"] == {False}
    assert fake.auth["/ai/think"] == {False}


def test_token_env_cache_and_guest(tmp_path, monkeypatch):
    fake = FakeQum()
    sess = tmp_path / "s" / "session.json"
    c = client(fake)
    monkeypatch.delenv("QUM_TOKEN", raising=False)
    assert ensure_token(c, sess, "QUM_TOKEN") == "new-guest" and c.token == "tok" and sess.is_file()
    c2 = client(fake)
    assert ensure_token(c2, sess, "QUM_TOKEN") == "cached-guest"
    monkeypatch.setenv("QUM_TOKEN", "mine")
    assert ensure_token(c2, sess, "QUM_TOKEN") == "env" and c2.token == "mine"
    assert [p for _, p in fake.calls].count("/guest") == 1


def test_log_redacts_tokens_in_requests_and_responses():
    events: list[dict] = []
    guest = QumClient(transport=FakeQum(), sleep=quiet, min_gap=0.0, log=events.append)
    guest.guest()
    other = client(lambda *a: ok(b'{"access_token": "SECRET"}'), log=events.append)
    other.request("POST", "/x", {"token": "SECRET", "nested": [{"Authorization": "Bearer SECRET"}]})
    text = json.dumps(events)
    assert "SECRET" not in text and '"tok"' not in text
    assert events[0]["response"]["token"] == "<redacted>"
    assert redact({"access_token": "a", "x": 1}) == {"access_token": "<redacted>", "x": 1}


# -------------------------------------------------------------- state check


def test_picks_and_notation():
    assert qm.pick_best({"best": 3}) == 3 and qm.pick_best({"best": {"hole": 5}}) == 5
    assert qm.norm_notation("76(10)") == "76"
    assert qm.norm_notation("67x") == "67"
    assert qm.norm_notation("24X(9)") == "24"


def test_live_tuzdyk_fixture_matches_our_encoding():
    """Seen live after player 0's ``24X``: tuzdyk [12, null], pits[12] == 0."""
    pits = [12, 1, 3, 2, 13, 3, 13, 13, 3, 2, 15, 4, 0, 0, 12, 12, 12, 1]
    pos = Position(pits=pits, kazan=[30, 11], tuzdik=[4, 0], side=1, ply=1)
    st = {
        "pits": pits, "kazan": [30, 11], "tuzdyk": [12, None], "to_move": 1,
        "legal_moves": pos.legal_moves(), "moves": [{"notation": "24(9)", "tuzdyk": True}],
    }
    assert qm.check_state(st, pos, expect_ply=1, last="24x", terminal=False) is None
    st["tuzdyk"] = [None, 12]
    assert "tuzdik differ" in qm.check_state(st, pos, expect_ply=1, last="24x", terminal=False)


# -------------------------------------------------------------------- games

PARAMS = qm.GameParams("i", 10)


def test_full_game_is_verified_and_scored():
    rec = qm.play_game(client(FakeQum()), FakeEngine(), our_side=0, params=PARAMS)
    assert rec["result"] in {"win", "draw", "loss"}, rec["void_reason"]
    assert len(rec["tkn_moves"]) >= 2 and rec["disagree"] is False
    assert rec["qum_game_id"] == 1 and rec["dists"] and rec["ai_level"]["mix"] == 0.5 and rec["date"]


def test_black_side_game():
    rec = qm.play_game(client(FakeQum()), FakeEngine(), our_side=1, params=PARAMS)
    assert rec["result"] != "void", rec["void_reason"]


def test_mismatch_aborts_with_a_full_diagnostic():
    with pytest.raises(qm.MatchAbort) as err:
        qm.play_game(client(FakeQum(corrupt_at=3)), FakeEngine(), our_side=0, params=PARAMS)
    text = str(err.value)
    assert "mismatch at ply 4" in text and "last server state" in text and "game 1" in text


def test_server_legal_moves_differ_aborts():
    class Odd(FakeQum):
        def state(self, g):
            st = super().state(g)
            if g["moves"]:
                st["legal_moves"] = st["legal_moves"][:-1]
            return st

    with pytest.raises(qm.MatchAbort, match="legal moves differ"):
        qm.play_game(client(Odd()), FakeEngine(), our_side=0, params=PARAMS)


def test_server_finishing_first_aborts():
    class Early(FakeQum):
        def state(self, g):
            st = super().state(g)
            st["finished"] = len(g["moves"]) >= 4
            return st

    with pytest.raises(qm.MatchAbort, match="server finished before our rules"):
        qm.play_game(client(Early()), FakeEngine(), our_side=0, params=PARAMS)


def test_our_rules_end_early_on_repetition(monkeypatch):
    monkeypatch.setattr(qm, "pos_key", lambda pos: 0)
    rec = qm.play_game(client(FakeQum()), FakeEngine(), our_side=0, params=PARAMS)
    assert rec["result"] == "draw" and rec["termination"] == "repetition"
    assert rec["server_finished"] is False and rec["server_result"] is None and rec["disagree"] is False
    assert len(rec["tkn_moves"]) == 2


def test_repetition_off_in_referee(monkeypatch):
    monkeypatch.setattr(qm, "pos_key", lambda pos: 0)
    rec = qm.play_game(client(FakeQum()), FakeEngine(), our_side=0, params=qm.GameParams("i", 10, False))
    assert rec["termination"] != "repetition" and len(rec["tkn_moves"]) > 2


def test_rules_ending_with_server_unfinished_is_a_disagreement(monkeypatch):
    class Never(FakeQum):
        def state(self, g):
            st = super().state(g)
            st["finished"] = False
            st["winner"] = None
            return st

    # threshold/atsyrau/board-empty by our rules while the server says "not finished"
    rec = qm.play_game(client(Never()), FakeEngine(), our_side=0, params=PARAMS)
    if rec["termination"] in {"threshold", "atsyrau", "board-empty"}:
        assert rec["disagree"] is True
    else:
        pytest.skip("this game ended by max-plies")


def test_transient_engine_failure_voids_but_dead_engine_propagates():
    rec = qm.play_game(client(FakeQum()), FakeEngine(fail_at=2), our_side=0, params=PARAMS)
    assert rec["result"] == "void" and "engine failed" in rec["void_reason"]
    with pytest.raises(EngineError):
        qm.play_game(client(FakeQum()), FakeEngine(fail_at=2, dies=True), our_side=0, params=PARAMS)


def test_api_failure_propagates():
    class Down(FakeQum):
        def __call__(self, method, url, headers, body):
            if url.endswith("/game/new"):
                return 403, b'{"detail": "no"}', {}
            return super().__call__(method, url, headers, body)

    with pytest.raises(ApiError):
        qm.play_game(client(Down()), FakeEngine(), our_side=0, params=PARAMS)


# ------------------------------------------------------------ journal / run


def args_for(tmp_path, **kw):
    base = dict(
        level="i", movetime=10, pairs=1, retry_void=False, dry_run=False, games_limit=None, engine="", net="",
        book="", tb="", long_net="", repetition_draw=True, threads=1, tree_mb=1024, opt=None,
    )
    base.update(kw)
    return argparse.Namespace(**base)


def n_new(fake):
    return len([c for c in fake.calls if c[1] == "/game/new"])


def test_run_resume_and_refusal(tmp_path):
    fake = FakeQum()
    out = tmp_path / "out"
    s = qm.run(args_for(tmp_path), client(fake), FakeEngine(), out, say=quiet)
    assert s["void"] == 0 and s["games"] == 2 and sum(s["pentanomial"]) == 1
    assert (out / "games.tkn").is_file() and (out / "summary.json").is_file()
    assert n_new(fake) == 2
    s2 = qm.run(args_for(tmp_path), client(fake), FakeEngine(), out, say=quiet)
    assert n_new(fake) == 2 and s2["pentanomial"] == s["pentanomial"]
    for changed in ({"pairs": 2}, {"movetime": 20}, {"repetition_draw": False}, {"threads": 2}):
        with pytest.raises(qm.JournalMismatch):
            qm.run(args_for(tmp_path, **changed), client(fake), FakeEngine(), out, say=quiet)


def test_header_pins_binaries_and_files(tmp_path):
    f = tmp_path / "net.bin"
    f.write_bytes(b"abc")
    out = tmp_path / "out"
    s = qm.run(args_for(tmp_path, net=str(f), engine=str(f)), client(FakeQum()), FakeEngine(), out, say=quiet)
    h = s["params"]
    assert h["net_sha256"] == h["engine_sha256"] and len(h["net_sha256"]) == 64
    assert h["long_net_sha256"] is None and h["engine_options"]["Threads"] == "1" and h["engine_options"]["TreeMB"] == "1024"
    assert h["engine_options"]["RepetitionDraw"] == "true"
    # a different file content is refused on resume
    f.write_bytes(b"abd")
    with pytest.raises(qm.JournalMismatch):
        qm.run(args_for(tmp_path, net=str(f), engine=str(f)), client(FakeQum()), FakeEngine(), out, say=quiet)


def test_abort_journals_nothing_for_the_pair(tmp_path):
    out = tmp_path / "out"
    with pytest.raises(qm.MatchAbort):
        qm.run(args_for(tmp_path), client(FakeQum(corrupt_at=3)), FakeEngine(), out, say=quiet)
    lines = (out / "journal.jsonl").read_text().splitlines()
    assert len(lines) == 1 and "header" in json.loads(lines[0])


def test_second_game_failure_leaves_pair_unjournaled(tmp_path):
    out = tmp_path / "out"
    eng = FakeEngine()
    real = eng.new_game

    def new_game():
        real()
        if eng.games == 2:
            raise EngineError("dead")

    eng.new_game = new_game
    with pytest.raises(EngineError):
        qm.run(args_for(tmp_path), client(FakeQum()), eng, out, say=quiet)
    assert len((out / "journal.jsonl").read_text().splitlines()) == 1
    # rerun replays the whole pair
    s = qm.run(args_for(tmp_path), client(FakeQum()), FakeEngine(), out, say=quiet)
    assert s["pairs"] == 1


def test_void_pair_is_skipped_unless_retry(tmp_path):
    out = tmp_path / "out"
    qm.run(args_for(tmp_path), client(FakeQum()), FakeEngine(fail_at=2), out, say=quiet)
    s = qm.run(args_for(tmp_path), client(FakeQum()), FakeEngine(), out, say=quiet)
    assert s["void"] == 1 and s["pairs"] == 0
    s = qm.run(args_for(tmp_path, retry_void=True), client(FakeQum()), FakeEngine(), out, say=quiet)
    assert s["void"] == 0 and s["pairs"] == 1


def test_journal_skips_truncated_last_line(tmp_path):
    out = tmp_path / "out"
    qm.run(args_for(tmp_path, pairs=2, games_limit=2), client(FakeQum()), FakeEngine(), out, say=quiet)
    j = out / "journal.jsonl"
    j.write_text(j.read_text() + '{"pair": 1, "games": [{"res')
    fake = FakeQum()
    s = qm.run(args_for(tmp_path, pairs=2), client(fake), FakeEngine(), out, say=quiet)
    assert s["pairs"] == 2 and n_new(fake) == 2


def test_games_limit_and_dry_run(tmp_path):
    fake = FakeQum()
    qm.run(args_for(tmp_path, pairs=3, games_limit=2), client(fake), FakeEngine(), tmp_path / "o", say=quiet)
    assert n_new(fake) == 2
    fake = FakeQum()
    out = qm.run(args_for(tmp_path, dry_run=True), client(fake), FakeEngine(), tmp_path / "d", say=quiet)
    assert out["dry_run"] and n_new(fake) == 1
    assert not (tmp_path / "d" / "journal.jsonl").exists()


def test_tkn_headers_and_date(tmp_path):
    out = tmp_path / "out"
    s = qm.run(args_for(tmp_path), client(FakeQum()), FakeEngine(), out, say=quiet)
    text = (out / "games.tkn").read_text()
    assert '[Event "9qum AI i (90 sims, mix 0.5, drop 0.0, net fake-net)"]' in text
    assert "QumGame" in text and s["ai"] == ["i (90 sims, mix 0.5, drop 0.0, net fake-net)"]
    today = __import__("datetime").date.today().isoformat().replace("-", ".")
    assert f'[Date "{today}"]' in text


# -------------------------------------------------------------------- stats


def test_elo_matches_the_arena():
    e, lo, hi = qm.pentanomial_elo([3, 6, 19, 7, 15])
    assert f"{e:+.1f} [{lo:+.1f}, {hi:+.1f}]" == "+88.7 [+28.9, +154.2]"


def g(result, side=0, moves=("76",), **kw):
    return {"result": result, "our_side": side, "tkn_moves": list(moves), **kw}


def test_headline_is_wilson_and_pentanomial_is_secondary():
    pairs = [{"pair": i, "games": [g("win"), g("win", 1)]} for i in range(10)]
    s = qm.summarise(pairs)
    h = s["headline"]
    assert h["method"] == "wilson-game-score" and h["games"] == 20 and h["score"] == 1.0
    assert h["high"] == float("inf") and 0 < h["low"] < 1000
    assert s["pentanomial_elo"] is None
    text = qm.format_summary(s, "t")
    assert "HEADLINE" in text and "secondary" in text


def test_summary_uses_complete_pairs_for_headline():
    pairs = [
        {"pair": 0, "games": [g("win", 0, disagree=True), {"result": "void"}]},
        {"pair": 1, "games": [g("loss", 0, ("1",)), g("draw", 1, ("2",))]},
        {"pair": 2, "games": [g("win", 0, ("3",)), g("draw", 1, ("4",))]},
    ]
    s = qm.summarise(pairs)
    assert (s["wins"], s["draws"], s["losses"], s["void"], s["disagreements"]) == (2, 2, 1, 1, 1)
    assert s["pentanomial"] == [0, 1, 0, 1, 0]
    assert s["headline"]["games"] == 4 and s["headline"]["score"] == 0.5
    assert s["pentanomial_elo"]["method"] == "pentanomial"


def test_distinct_games_and_warning():
    same = [{"pair": i, "games": [g("win", 0, ("76",)), g("win", 1, ("76",))]} for i in range(3)]
    s = qm.summarise(same)
    assert s["distinct_games"] == {"games": 6, "distinct": 2}
    assert "WARNING" in qm.format_summary(s, "t")
    varied = [{"pair": i, "games": [g("win", 0, (f"7{i}",)), g("win", 1, (f"7{i}",))]} for i in range(1, 4)]
    s = qm.summarise(varied)
    assert s["distinct_games"]["distinct"] == 6 and "WARNING" not in qm.format_summary(s, "t")


# ---------------------------------------------------------------------- CLI


def test_tkn_accepted_by_tk_tools(tmp_path):
    tools = REPO / "target" / "release" / ("tk-tools.exe" if sys.platform == "win32" else "tk-tools")
    if not tools.exists():
        pytest.skip(f"{tools} not built")
    out = tmp_path / "out"
    qm.run(args_for(tmp_path), client(FakeQum()), FakeEngine(), out, say=quiet)
    res = subprocess.run([str(tools), "tkn", "check", "--quiet", str(out / "games.tkn")], capture_output=True, text=True)
    assert res.returncode == 0, res.stdout + res.stderr


def test_cli_defaults_and_repetition_switch():
    a = qm.parse_args(["--name", "x"])
    assert a.threads == 1 and a.tree_mb == 1024 and a.repetition_draw is True
    assert not hasattr(a, "archive") and not hasattr(a, "sims") and not hasattr(a, "pick")
    b = qm.parse_args(["--name", "x", "--no-repetition-draw"])
    assert b.repetition_draw is False
    assert qm.build_options(b)["RepetitionDraw"] == "false" and qm.build_options(a)["RepetitionDraw"] == "true"
    r = subprocess.run([sys.executable, str(HERE / "qum_match.py"), "--help"], capture_output=True, text=True)
    assert r.returncode == 0 and "--games-limit" in r.stdout and "--archive" not in r.stdout

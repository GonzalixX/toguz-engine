"""An in-memory 9qum server (transport) that uses our own rules, for tests."""

from __future__ import annotations

import json

from tkp_engine import EngineError
from tkrules import Position

LEVELS = [
    {"id": "iii", "name": "Level III", "sims": 40, "price": 0},
    {"id": "i", "name": "Level I", "sims": 90, "price": 0},
    {"id": "kms", "name": "KMS", "sims": 160, "price": 5},
]


class FakeQum:
    """``__call__`` is a ``Transport``; ``corrupt_at`` breaks that ply's notation."""

    def __init__(self, corrupt_at: int | None = None) -> None:
        self.games: dict[int, dict] = {}
        self.next_id = 1
        self.corrupt_at = corrupt_at
        self.calls: list[tuple[str, str]] = []
        self.auth: dict[str, set[bool]] = {}  # path -> {request carried a Bearer token?}

    def state(self, g: dict) -> dict:
        pos: Position = g["pos"]
        out = pos.is_terminal()
        return {
            "game_id": g["id"],
            "human_player": g["human"],
            "ai_level": {"id": g["level"], "sims": 90, "mix": 0.5, "drop": 0.0},
            "net_version": "fake-net",
            "pits": list(pos.pits),
            "kazan": list(pos.kazan),
            "tuzdyk": [pos.tuzdik_index(0), pos.tuzdik_index(1)],
            "to_move": pos.side,
            "finished": out is not None,
            "winner": None if out is None else {"white": 0, "black": 1, "draw": None}[out.winner],
            "legal_moves": [] if out else pos.legal_moves(),
            "move_count": len(g["moves"]),
            "moves": list(g["moves"]),
        }

    def __call__(self, method, url, headers, body):
        path = url.split("/api", 1)[1]
        self.calls.append((method, path))
        self.auth.setdefault(path, set()).add("Authorization" in headers)
        data = json.loads(body) if body else {}
        if path == "/guest":
            return 200, json.dumps({"name": "g", "token": "tok", "guest": True}).encode(), {}
        if path == "/ai/levels":
            return 200, json.dumps({"levels": LEVELS}).encode(), {}
        if path == "/game/new":
            g = {
                "id": self.next_id,
                "human": data["human_player"],
                "level": data["ai_level"],
                "pos": Position.initial(),
                "moves": [],
                "pending": None,
            }
            self.games[g["id"]] = g
            self.next_id += 1
            return 200, json.dumps(self.state(g)).encode(), {}
        g = self.games[data["game_id"]]
        if path == "/game/move":
            pos: Position = g["pos"]
            if pos.side != g["human"]:  # rule of the real server: AI side = last think's best
                pending, g["pending"] = g["pending"], None
                if pending != data["hole"]:
                    return 403, json.dumps({"detail": "AI move is computed by the server"}).encode(), {}
            note = pos.move_to_notation(data["hole"])
            player = pos.side
            pos.apply(data["hole"])
            shown = note.rstrip("x") + "(3)"
            if self.corrupt_at is not None and len(g["moves"]) == self.corrupt_at:
                shown = "99(1)"
            g["moves"].append({"player": player, "hole": data["hole"], "notation": shown})
            return 200, json.dumps(self.state(g)).encode(), {}
        if path == "/ai/think":
            assert set(data) == {"game_id"}, "think takes the game id only"
            legal = g["pos"].legal_moves()
            moves = [{"hole": h, "N": 10 + h, "P": 0.1} for h in legal]
            g["pending"] = legal[-1]
            return 200, json.dumps(
                {"moves": moves, "best": legal[-1], "n_sims": 90, "value": 0.0, "from_book": False}
            ).encode(), {}
        return 404, b"{}", {}


class FakeEngine:
    """Plays the lowest legal hole. ``fail_at`` (a move count) raises
    ``EngineError`` there; ``dies`` also marks the process dead."""

    def __init__(self, fail_at: int | None = None, dies: bool = False) -> None:
        self.games = 0
        self.alive = True
        self.fail_at = fail_at
        self.dies = dies
        self.seen: list[int | None] = []

    def new_game(self) -> None:
        self.games += 1

    def bestmove(self, moves, *, movetime_ms=None):
        if self.fail_at is not None and len(moves) == self.fail_at:
            self.fail_at = None
            self.alive = not self.dies
            raise EngineError("search timed out")
        pos = Position.initial()
        for m in moves:
            pos.apply(pos.parse_move(m))
        return pos.move_to_notation(pos.legal_moves()[0]).rstrip("x")

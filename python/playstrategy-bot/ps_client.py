"""Thin client for the PlayStrategy Bot API.

PlayStrategy is a Lichess fork, and its Bot API is Lichess's
(``https://playstrategy.org/api``, spec in ``Mind-Sports-Games/api``) with
one rename: players are ``p1``/``p2`` instead of ``white``/``black``. Clocks
keep the Lichess names ``wtime``/``btime``/``winc``/``binc``.

Only the calls the bot needs are wrapped, and nothing here knows about the
game: it moves JSON around, streams ndjson, and reports the one rule the
spec insists on — after a 429, wait before the next request — through
``ApiError.retry_after`` instead of sleeping itself, so the caller (who
knows whether it is worth waiting at all) decides.
"""

from __future__ import annotations

import json
import logging
import re
from collections.abc import Iterator

import requests

log = logging.getLogger("playstrategy")

BASE_URL = "https://playstrategy.org"
USER_AGENT = "tk-playstrategy-bot/0.1 (toguz engine; https://github.com/gonzabobillo/toguz)"
DEFAULT_RETRY_AFTER = 60.0

_USERNAME_LINK = re.compile(r'href="/@/([A-Za-z0-9_-]+)"')


class ApiError(RuntimeError):
    """A non-2xx answer, with the status code and the body PlayStrategy sent.

    ``retry_after`` is only meaningful for a 429 (seconds to wait before the
    next request, from the ``Retry-After`` header or ``DEFAULT_RETRY_AFTER``
    if absent); it is ``None`` for every other status.
    """

    def __init__(self, status: int, body: str, path: str, retry_after: float | None = None) -> None:
        super().__init__(f"{path}: HTTP {status}: {body[:200]}")
        self.status = status
        self.body = body
        self.retry_after = retry_after


class PlayStrategy:
    def __init__(self, token: str, base_url: str = BASE_URL, session: requests.Session | None = None) -> None:
        if not token:
            raise ValueError("an OAuth token with the bot:play scope is required")
        self.base_url = base_url.rstrip("/")
        self.session = session or requests.Session()
        self.session.headers.update({"Authorization": f"Bearer {token}", "User-Agent": USER_AGENT})

    # -------------------------------------------------------------- transport

    def _request(self, method: str, path: str, *, stream: bool = False, **kw) -> requests.Response:
        url = self.base_url + path
        kw.setdefault("timeout", (10, 120) if stream else (10, 30))
        resp = self.session.request(method, url, stream=stream, **kw)
        if resp.status_code >= 400:
            body = resp.text if not stream else ""
            retry_after = None
            if resp.status_code == 429:
                try:
                    retry_after = float(resp.headers.get("Retry-After", DEFAULT_RETRY_AFTER))
                except ValueError:
                    retry_after = DEFAULT_RETRY_AFTER
            resp.close()
            raise ApiError(resp.status_code, body, path, retry_after)
        return resp

    def get_json(self, path: str, **params) -> dict | list:
        return self._request("GET", path, params=params or None, headers={"Accept": "application/json"}).json()

    def post(self, path: str, data: dict | None = None) -> dict:
        resp = self._request("POST", path, data=data, headers={"Accept": "application/json"})
        return resp.json() if resp.content else {}

    def _stream(self, path: str, **params) -> Iterator[dict]:
        resp = self._request("GET", path, stream=True, params=params or None, headers={"Accept": "application/x-ndjson"})
        with resp:
            for raw in resp.iter_lines():
                if not raw:
                    continue  # keep-alive newline
                yield json.loads(raw)

    # ---------------------------------------------------------------- account

    def account(self) -> dict:
        return self.get_json("/api/account")

    def upgrade_to_bot(self) -> dict:
        return self.post("/api/bot/account/upgrade")

    # ------------------------------------------------------------ bot streams

    def stream_events(self) -> Iterator[dict]:
        """``/api/stream/event``: ``challenge``, ``challengeCanceled``,
        ``challengeDeclined``, ``gameStart``, ``gameFinish``."""
        return self._stream("/api/stream/event")

    def stream_game(self, game_id: str) -> Iterator[dict]:
        """``/api/bot/game/stream/{id}``: ``gameFull`` first, then ``gameState``
        (and ``chatLine``/``opponentGone``)."""
        return self._stream(f"/api/bot/game/stream/{game_id}")

    # ------------------------------------------------------------- bot actions

    def make_move(self, game_id: str, move: str, offering_draw: bool = False) -> dict:
        params = {"offeringDraw": "true"} if offering_draw else None
        resp = self._request("POST", f"/api/bot/game/{game_id}/move/{move}", params=params)
        return resp.json() if resp.content else {}

    def chat(self, game_id: str, text: str, room: str = "player") -> dict:
        return self.post(f"/api/bot/game/{game_id}/chat", {"room": room, "text": text})

    def resign(self, game_id: str) -> dict:
        return self.post(f"/api/bot/game/{game_id}/resign")

    def abort(self, game_id: str) -> dict:
        return self.post(f"/api/bot/game/{game_id}/abort")

    # -------------------------------------------------------------- challenges

    def accept_challenge(self, challenge_id: str) -> dict:
        return self.post(f"/api/challenge/{challenge_id}/accept")

    def decline_challenge(self, challenge_id: str, reason: str = "generic") -> dict:
        return self.post(f"/api/challenge/{challenge_id}/decline", {"reason": reason})

    def cancel_challenge(self, challenge_id: str) -> dict:
        return self.post(f"/api/challenge/{challenge_id}/cancel")

    def challenge(
        self,
        username: str,
        *,
        variant: str,
        limit_s: int,
        increment_s: int,
        rated: bool,
        player_index: str = "random",
    ) -> dict:
        """``POST /api/challenge/{username}``. The spec's ``variant`` enum only
        lists chess variants (stale documentation); the server resolves the key
        across every game logic, and an unknown key silently falls back to
        standard chess — hence the caller passes ``ps_moves.VARIANT_KEY``.

        PlayStrategy also runs byoyomi and delay clocks, which Lichess does not,
        and its endpoint **requires** those three fields even for a plain
        Fischer clock: leaving them out is an HTTP 400 listing them as missing,
        not a default. ``periods`` is 1 rather than 0 because a clock always has
        at least one period.
        """
        data = {
            "rated": "true" if rated else "false",
            "clock.limit": str(limit_s),
            "clock.increment": str(increment_s),
            "clock.byoyomi": "0",
            "clock.periods": "1",
            "clock.delay": "0",
            "variant": variant,
            "playerIndex": player_index,
        }
        return self.post(f"/api/challenge/{username}", data)

    # ------------------------------------------------------------------ users

    def users_status(self, ids: list[str]) -> list[dict]:
        """``online``/``playing``/``title`` of up to 50 users per call."""
        out: list[dict] = []
        for start in range(0, len(ids), 50):
            chunk = ids[start : start + 50]
            out.extend(self.get_json("/api/users/status", ids=",".join(chunk)))
        return out

    def user_games(self, username: str, perf: str, max_games: int = 100) -> list[dict]:
        return list(
            self._stream(
                f"/api/games/user/{username}",
                perfType=perf,
                max=max_games,
                moves="false",
            )
        )

    def leaderboard_usernames(self, perf: str, top: int = 200) -> list[str]:
        """Usernames of the ``/player/top/{n}/{perf}`` page, best first.

        The JSON route of the spec (``/api/player/top/...``) answers 404 on
        PlayStrategy today; the HTML page is the only public source of who
        plays a variant. One request, cached by the caller."""
        resp = self._request("GET", f"/player/top/{top}/{perf}", headers={"Accept": "text/html"})
        seen: dict[str, None] = {}
        for name in _USERNAME_LINK.findall(resp.text):
            seen.setdefault(name, None)
        return list(seen)

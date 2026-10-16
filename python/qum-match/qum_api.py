"""HTTP client for the 9qum.com API (permission from the site's owners).

Only the standard library. The transport is injectable so tests run without a
network: ``transport(method, url, headers, body) -> (status, bytes)``, raising
``OSError`` for network failures.
"""

from __future__ import annotations

import json
import os
import time
import urllib.error
import urllib.request
from collections.abc import Callable
from pathlib import Path
from typing import Any

BASE_URL = "https://9qum.com/api"
USER_AGENT = "toguz-engine-research/1.0 (permission from 9qum owners)"

Transport = Callable[[str, str, dict[str, str], bytes | None], tuple[int, bytes, dict[str, str]]]

SECRET_KEYS = frozenset({"token", "access_token", "authorization"})


def redact(value: Any) -> Any:
    """Copy of ``value`` with every secret key replaced by ``"<redacted>"``."""
    if isinstance(value, dict):
        return {k: "<redacted>" if str(k).lower() in SECRET_KEYS else redact(v) for k, v in value.items()}
    if isinstance(value, list):
        return [redact(v) for v in value]
    return value


class ApiError(RuntimeError):
    """A request failed for good (non-retryable status or retries exhausted)."""

    def __init__(self, message: str, status: int | None = None) -> None:
        super().__init__(message)
        self.status = status


def urllib_transport(
    method: str, url: str, headers: dict[str, str], body: bytes | None
) -> tuple[int, bytes, dict[str, str]]:
    """Default transport over ``urllib``."""
    req = urllib.request.Request(url, data=body, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            return resp.status, resp.read(), {k.lower(): v for k, v in resp.headers.items()}
    except urllib.error.HTTPError as exc:
        return exc.code, exc.read(), {k.lower(): v for k, v in exc.headers.items()}
    except urllib.error.URLError as exc:
        raise OSError(str(exc)) from exc


class QumClient:
    """One authenticated session against the 9qum API."""

    def __init__(
        self,
        *,
        base_url: str = BASE_URL,
        transport: Transport = urllib_transport,
        sleep: Callable[[float], None] = time.sleep,
        clock: Callable[[], float] = time.monotonic,
        min_gap: float = 0.5,
        max_retries: int = 6,
        token: str | None = None,
        log: Callable[[dict[str, Any]], None] | None = None,
    ) -> None:
        self.base_url = base_url.rstrip("/")
        self.transport = transport
        self.sleep = sleep
        self.clock = clock
        self.min_gap = min_gap
        self.max_retries = max_retries
        self.token = token
        self.log = log
        self._last = -1e18

    def _emit(self, **event: Any) -> None:
        if self.log is not None:
            self.log({"ts": time.time(), **redact(event)})

    def request(
        self, method: str, path: str, payload: dict | None = None, *, auth: bool = True, idempotent: bool = True
    ) -> Any:
        """Sends one request with throttling and retries; returns decoded JSON.

        HTTP 429 (not processed) is always retried, honouring ``Retry-After``.
        Network errors and 5xx are retried only if ``idempotent``: a state
        changing POST may have been applied, so it raises instead."""
        url = self.base_url + path
        headers = {"User-Agent": USER_AGENT, "Accept": "application/json"}
        body = None
        if payload is not None:
            body = json.dumps(payload).encode()
            headers["Content-Type"] = "application/json"
        if auth and self.token:
            headers["Authorization"] = f"Bearer {self.token}"
        for attempt in range(self.max_retries + 1):
            wait = self.min_gap - (self.clock() - self._last)
            if wait > 0:
                self.sleep(wait)
            self._last = self.clock()
            try:
                status, raw, resp_headers = self.transport(method, url, headers, body)
            except OSError as exc:
                self._emit(method=method, path=path, request=payload, error=str(exc), attempt=attempt)
                if not idempotent or attempt == self.max_retries:
                    raise ApiError(f"{method} {path}: network error {exc}") from exc
                self.sleep(4.0 + 2.0 * attempt)
                continue
            text = raw.decode("utf-8", errors="replace")
            try:
                data: Any = json.loads(text) if text else None
            except json.JSONDecodeError:
                data = None
            self._emit(method=method, path=path, request=payload, status=status, response=data if data is not None else text[:500], attempt=attempt)
            if status == 429 or status >= 500:
                if attempt == self.max_retries or (status >= 500 and not idempotent):
                    raise ApiError(f"{method} {path}: HTTP {status} after {attempt + 1} attempts", status)
                backoff = 4.0 + 2.0 * attempt
                if status == 429:
                    try:
                        backoff = max(float(resp_headers.get("retry-after", "")), 0.0)
                    except ValueError:
                        pass
                self.sleep(backoff)
                continue
            if status >= 400:
                raise ApiError(f"{method} {path}: HTTP {status}: {text[:200]}", status)
            return data
        raise ApiError(f"{method} {path}: retries exhausted")  # pragma: no cover

    # ------------------------------------------------------------ endpoints

    def guest(self) -> dict:
        """``POST /guest``: a fresh guest account."""
        return self.request("POST", "/guest", {}, auth=False)

    def levels(self) -> list[dict]:
        """``GET /ai/levels`` as a list of level dicts."""
        data = self.request("GET", "/ai/levels", auth=False)
        if isinstance(data, dict):
            data = data.get("levels", data)
        return list(data)

    def new_game(self, human_player: int, ai_level: str) -> dict:
        """``POST /game/new``."""
        return self.request("POST", "/game/new", {"human_player": human_player, "ai_level": ai_level}, idempotent=False)

    def move(self, game_id: Any, hole: int) -> dict:
        """``POST /game/move`` (used for both sides). Sent without the token, as
        9qum's own web client does: with it the server refuses the AI side's move."""
        return self.request("POST", "/game/move", {"game_id": game_id, "hole": hole}, auth=False, idempotent=False)

    def think(self, game_id: Any) -> dict:
        """``POST /ai/think`` with only the game id (the server uses the level's
        sims), without the token, like 9qum's web client. The AI side's next
        ``game/move`` must be this answer's ``best``."""
        return self.request("POST", "/ai/think", {"game_id": game_id}, auth=False, idempotent=False)

    def game(self, game_id: Any) -> dict:
        """``GET /game/{id}``."""
        return self.request("GET", f"/game/{game_id}")


def ensure_token(client: QumClient, session_file: Path, token_env: str) -> str:
    """Sets ``client.token``: the env var if set, else the cached guest token,
    else a new guest (cached in ``session_file``)."""
    env = os.environ.get(token_env)
    if env:
        client.token = env
        return "env"
    if session_file.is_file():
        try:
            cached = json.loads(session_file.read_text(encoding="utf-8"))
            client.token = cached["token"]
            return "cached-guest"
        except (ValueError, KeyError):
            pass
    data = client.guest()
    client.token = data["token"]
    session_file.parent.mkdir(parents=True, exist_ok=True)
    session_file.write_text(json.dumps(data), encoding="utf-8")
    return "new-guest"

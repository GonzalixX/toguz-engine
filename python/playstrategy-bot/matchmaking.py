"""Outgoing challenges: find a human who is online and ask for a game.

Bots cannot use the lobby, seeks, pools or tournaments on PlayStrategy: a
bot only ever plays challenge games, so without this module the bot would
sit idle until someone finds it on ``/player/bots``. There is no endpoint
listing who is online *per variant*, so candidates come from three places
(the explicit ``--challenge`` list, the Togyzqumalaq leaderboard page, and
the bot's own past opponents) and are filtered through
``/api/users/status``.

Manners, enforced here and not negotiable from the command line:

- one outgoing challenge at a time, cancelled if unanswered;
- never while a game is being played;
- a user who declines with ``noBot``/``onlyBot``/``variant`` is never asked
  again; any other decline, and a challenge left unanswered until it is
  cancelled, puts them on a 24 h cooldown, and a finished game on a shorter
  one — nobody gets pestered;
- at least ``interval_s`` between challenges (default five minutes).
"""

from __future__ import annotations

import json
import logging
import random
import threading
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from ps_client import DEFAULT_RETRY_AFTER, ApiError, PlayStrategy
from ps_moves import VARIANT_KEY

log = logging.getLogger("matchmaking")

PERMANENT_DECLINES = {"nobot", "onlybot", "variant"}
DECLINE_COOLDOWN_S = 24 * 3600
REMATCH_COOLDOWN_S = 3600
CACHE_TTL_S = 3600


@dataclass
class MatchmakingConfig:
    interval_s: float = 300.0
    challenge_timeout_s: float = 60.0
    clock_limit_s: int = 300
    clock_increment_s: int = 2
    rated: bool = False
    users: list[str] = field(default_factory=list)
    use_leaderboard: bool = True
    use_past_opponents: bool = True
    challenge_bots: bool = False
    dry_run: bool = False
    state_path: Path | None = None


@dataclass
class Pending:
    challenge_id: str
    user: str
    since: float


class Matchmaker:
    def __init__(
        self,
        client: PlayStrategy,
        cfg: MatchmakingConfig,
        me: str,
        games_in_progress: Callable[[], int],
        now: Callable[[], float] = time.time,
    ) -> None:
        self.client = client
        self.cfg = cfg
        self.me = me.lower()
        self.games_in_progress = games_in_progress
        self.now = now
        self.pending: Pending | None = None
        self.blocked: dict[str, str] = {}
        self.cooldown: dict[str, float] = {}
        self.last_challenge_at = 0.0
        #: last time :meth:`pick` was tried, sent challenge or not (throttles
        #: how often the online/leaderboard endpoints are hit, independently
        #: of ``interval_s`` which throttles actual challenges).
        self.last_poll_at = 0.0
        self.poll_interval_s = min(cfg.interval_s, 60.0)
        #: set past ``now()`` after a 429, however it was hit; nothing runs
        #: until it elapses (``ps_client.ApiError.retry_after``).
        self.rate_limited_until = 0.0
        self._cache: dict[str, tuple[float, list[str]]] = {}
        self._lock = threading.Lock()
        self._load_state()

    # -------------------------------------------------------------- state

    def _load_state(self) -> None:
        path = self.cfg.state_path
        if path is None or not path.exists():
            return
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            log.warning("cannot read %s: %s", path, exc)
            return
        self.blocked = {k.lower(): str(v) for k, v in data.get("blocked", {}).items()}
        self.cooldown = {k.lower(): float(v) for k, v in data.get("cooldown", {}).items()}

    def _save_state(self) -> None:
        path = self.cfg.state_path
        if path is None:
            return
        data = {"blocked": self.blocked, "cooldown": self.cooldown}
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps(data, indent=1, sort_keys=True), encoding="utf-8")
        except OSError as exc:
            log.warning("cannot write %s: %s", path, exc)

    def _excluded(self, user: str) -> bool:
        u = user.lower()
        if u == self.me or u in self.blocked:
            return True
        until = self.cooldown.get(u)
        return until is not None and until > self.now()

    # ---------------------------------------------------------- candidates

    def _cached(self, key: str, fetch: Callable[[], list[str]]) -> list[str]:
        hit = self._cache.get(key)
        if hit is not None and self.now() - hit[0] < CACHE_TTL_S:
            return hit[1]
        try:
            value = fetch()
        except (ApiError, OSError, ValueError) as exc:
            log.warning("cannot refresh %s: %s", key, exc)
            value = hit[1] if hit else []
        self._cache[key] = (self.now(), value)
        return value

    def _past_opponents(self) -> list[str]:
        games = self.client.user_games(self.me, VARIANT_KEY, max_games=100)
        names: dict[str, None] = {}
        for g in games:
            for side in ("p1", "p2", "white", "black"):
                user = (g.get("players", {}).get(side) or {}).get("user") or {}
                if user.get("id") and user["id"].lower() != self.me:
                    names.setdefault(user["id"], None)
        return list(names)

    def candidates(self) -> list[str]:
        """Ordered, de-duplicated usernames worth asking, before the online check."""
        ordered: dict[str, None] = {}
        for u in self.cfg.users:
            ordered.setdefault(u, None)
        if self.cfg.use_leaderboard:
            for u in self._cached("leaderboard", lambda: self.client.leaderboard_usernames(VARIANT_KEY)):
                ordered.setdefault(u, None)
        if self.cfg.use_past_opponents:
            for u in self._cached("opponents", self._past_opponents):
                ordered.setdefault(u, None)
        return [u for u in ordered if not self._excluded(u)]

    def pick(self) -> str | None:
        """A random online, idle candidate, or ``None``."""
        names = self.candidates()
        if not names:
            return None
        statuses = self.client.users_status(names)
        free = [
            s["id"]
            for s in statuses
            if s.get("online")
            and not s.get("playing")
            and (self.cfg.challenge_bots or s.get("title") != "BOT")
        ]
        if not free:
            return None
        return random.choice(free)

    # --------------------------------------------------------------- events

    def on_outgoing_challenge(self, challenge: dict) -> None:
        """Our own challenge echoed by the event stream (nothing to do, logged)."""
        log.debug("outgoing challenge %s to %s acknowledged", challenge.get("id"), (challenge.get("destUser") or {}).get("id"))

    def on_declined(self, challenge: dict) -> None:
        user = ((challenge.get("destUser") or {}).get("id") or "").lower()
        reason = (challenge.get("declineReasonKey") or challenge.get("declineReason") or "generic").lower()
        with self._lock:
            if self.pending and self.pending.challenge_id == challenge.get("id"):
                self.pending = None
            if user:
                if reason in PERMANENT_DECLINES:
                    self.blocked[user] = reason
                    log.info("%s declined (%s): never asking again", user, reason)
                else:
                    self.cooldown[user] = self.now() + DECLINE_COOLDOWN_S
                    log.info("%s declined (%s): cooling down 24 h", user, reason)
            self._save_state()

    def on_canceled(self, challenge: dict) -> None:
        with self._lock:
            if self.pending and self.pending.challenge_id == challenge.get("id"):
                self.pending = None

    def on_game_start(self, opponent: str | None) -> None:
        with self._lock:
            self.pending = None
            if opponent:
                self.cooldown[opponent.lower()] = self.now() + REMATCH_COOLDOWN_S
                self._save_state()

    # ----------------------------------------------------------------- tick

    def tick(self) -> str | None:
        """One matchmaking step. Returns the user challenged, if any."""
        with self._lock:
            if self.pending is not None:
                if self.now() - self.pending.since > self.cfg.challenge_timeout_s:
                    log.info("challenge to %s unanswered: cancelling, cooling down 24 h", self.pending.user)
                    try:
                        self.client.cancel_challenge(self.pending.challenge_id)
                    except ApiError as exc:
                        log.debug("cancel failed: %s", exc)
                    self.cooldown[self.pending.user.lower()] = self.now() + DECLINE_COOLDOWN_S
                    self._save_state()
                    self.pending = None
                return None
            if self.games_in_progress() > 0:
                return None
            if self.now() < self.rate_limited_until:
                return None
            if self.now() - self.last_poll_at < self.poll_interval_s:
                return None
            self.last_poll_at = self.now()
        try:
            user = self.pick()
        except ApiError as exc:
            log.warning("cannot check who is online: %s", exc)
            if exc.status == 429:
                self._set_rate_limit(exc)
            return None
        if user is None:
            log.debug("nobody suitable is online")
            return None
        with self._lock:
            if self.now() - self.last_challenge_at < self.cfg.interval_s:
                return None
        if self.cfg.dry_run:
            log.info("dry run: would challenge %s (%d+%d, %s)", user, self.cfg.clock_limit_s, self.cfg.clock_increment_s, "rated" if self.cfg.rated else "casual")
            with self._lock:
                self.last_challenge_at = self.now()
            return user
        with self._lock:
            # Re-checked right before the request: a game may have started,
            # or another challenge may have become pending, while polling.
            if self.games_in_progress() > 0 or self.pending is not None:
                log.debug("aborting tick: a game or a challenge started meanwhile")
                return None
        try:
            answer = self.client.challenge(
                user,
                variant=VARIANT_KEY,
                limit_s=self.cfg.clock_limit_s,
                increment_s=self.cfg.clock_increment_s,
                rated=self.cfg.rated,
            )
        except ApiError as exc:
            log.warning("challenge to %s failed: %s", user, exc)
            with self._lock:
                self.last_challenge_at = self.now()
                if exc.status in (400, 404):
                    self.cooldown[user.lower()] = self.now() + DECLINE_COOLDOWN_S
            if exc.status in (400, 404):
                self._save_state()
            elif exc.status == 429:
                self._set_rate_limit(exc)
            return None
        challenge = answer.get("challenge", answer)
        with self._lock:
            self.pending = Pending(challenge.get("id", ""), user, self.now())
            self.last_challenge_at = self.now()
        log.info("challenged %s (%d+%d, %s): %s", user, self.cfg.clock_limit_s, self.cfg.clock_increment_s, "rated" if self.cfg.rated else "casual", challenge.get("url", challenge.get("id")))
        return user

    def _set_rate_limit(self, exc: ApiError) -> None:
        """On a 429, pauses matchmaking (``pick``/``challenge``) until
        ``exc.retry_after`` elapses. Must be called with ``self._lock`` not
        held by the caller."""
        wait = exc.retry_after if exc.retry_after is not None else DEFAULT_RETRY_AFTER
        with self._lock:
            self.rate_limited_until = self.now() + wait
        log.warning("rate limited: pausing matchmaking for %.0f s", wait)

    def run_forever(self, stop: threading.Event, poll_s: float = 15.0) -> None:
        while not stop.is_set():
            try:
                self.tick()
            except Exception:  # noqa: BLE001 - the matchmaker must never kill the bot
                log.exception("matchmaking tick failed")
            stop.wait(poll_s)

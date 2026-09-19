"""``PlayStrategy`` transport against a fake ``requests.Session`` (no network)."""

from __future__ import annotations

import json

import pytest

from ps_client import DEFAULT_RETRY_AFTER, ApiError, PlayStrategy


class FakeResponse:
    def __init__(self, status_code=200, json_data=None, text=None, headers=None, lines=None):
        self.status_code = status_code
        self._json = json_data
        self.text = text if text is not None else (json.dumps(json_data) if json_data is not None else "")
        self.content = self.text.encode()
        self.headers = headers or {}
        self._lines = lines or []
        self.closed = False

    def json(self):
        return self._json if self._json is not None else json.loads(self.text)

    def iter_lines(self):
        return iter(self._lines)

    def close(self):
        self.closed = True

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()


class FakeSession:
    def __init__(self, responses):
        self.responses = list(responses)
        self.calls: list[tuple] = []
        self.headers: dict[str, str] = {}

    def request(self, method, url, stream=False, **kw):
        self.calls.append((method, url, stream, kw))
        return self.responses.pop(0)


def client_with(*responses) -> tuple[PlayStrategy, FakeSession]:
    session = FakeSession(list(responses))
    ps = PlayStrategy("token", session=session)
    return ps, session


# ------------------------------------------------------------------ 429


def test_429_raises_api_error_with_default_retry_after():
    ps, session = client_with(FakeResponse(status_code=429, text="slow down"))
    with pytest.raises(ApiError) as exc_info:
        ps.get_json("/api/account")
    exc = exc_info.value
    assert exc.status == 429
    assert exc.retry_after == DEFAULT_RETRY_AFTER
    assert session.responses == []  # only one request: no retry inside the transport


def test_429_reads_retry_after_header():
    ps, session = client_with(FakeResponse(status_code=429, text="slow down", headers={"Retry-After": "5"}))
    with pytest.raises(ApiError) as exc_info:
        ps.get_json("/api/account")
    assert exc_info.value.retry_after == 5.0


def test_429_with_a_non_numeric_retry_after_header_falls_back_to_the_default():
    ps, session = client_with(FakeResponse(status_code=429, text="slow down", headers={"Retry-After": "soon"}))
    with pytest.raises(ApiError) as exc_info:
        ps.get_json("/api/account")
    assert exc_info.value.retry_after == DEFAULT_RETRY_AFTER


# --------------------------------------------------------------- streaming


def test_stream_skips_empty_lines_and_parses_json():
    lines = [b"", b'{"type": "gameFull"}', b"", b'{"type": "gameState"}', b""]
    ps, session = client_with(FakeResponse(status_code=200, lines=lines))
    events = list(ps.stream_events())
    assert events == [{"type": "gameFull"}, {"type": "gameState"}]


# --------------------------------------------------------------------- 4xx


def test_other_4xx_closes_the_response_and_raises_with_the_status():
    resp = FakeResponse(status_code=404, text="no such game")
    ps, session = client_with(resp)
    with pytest.raises(ApiError) as exc_info:
        ps.get_json("/api/account")
    assert exc_info.value.status == 404
    assert exc_info.value.retry_after is None
    assert resp.closed


def test_success_does_not_raise_and_retry_after_is_absent():
    ps, session = client_with(FakeResponse(status_code=200, json_data={"id": "me"}))
    assert ps.account() == {"id": "me"}


# ------------------------------------------------------------ challenge clock


def test_challenge_sends_the_byoyomi_fields_playstrategy_requires():
    # A live challenge without these three came back as
    # HTTP 400 {"clock.byoyomi": ["This field is required"], "clock.periods":
    # [...], "clock.delay": [...]}. They are required even for a plain Fischer
    # clock, so they are not optional extras and must not be dropped again.
    ps, session = client_with(FakeResponse(status_code=200, json_data={"challenge": {"id": "c1"}}))
    ps.challenge("marlin", variant="togyzkumalak", limit_s=300, increment_s=2, rated=False)

    _method, url, _stream, kw = session.calls[0]
    assert url.endswith("/api/challenge/marlin")
    sent = kw["data"]
    assert sent["clock.limit"] == "300"
    assert sent["clock.increment"] == "2"
    assert sent["clock.byoyomi"] == "0"
    assert sent["clock.periods"] == "1"
    assert sent["clock.delay"] == "0"
    assert sent["rated"] == "false"
    assert sent["variant"] == "togyzkumalak"

"""A fake 9Qumalaqv2 ``serve`` process for ``test_adapter.py``.

Independent of the adapter's own position code: it parses the external
position string by hand. Every line received (and the environment it was
started with) is appended to the file named by ``FAKE_9Q_LOG``.
``FAKE_9Q_MODE`` picks what ``go`` answers:

- ``first`` (default): the first playable pit (non-empty and not under the
  rival's tuzdik) as ``bestmove <pit> score 7 depth 5 nodes 100 time 3 nps 9``.
- ``pit<N>``: always ``bestmove N`` (may be illegal, to test the guard).
- ``terminal``: ``terminal white_win``.
- ``die``: exits with status 3 on ``go``.
"""

from __future__ import annotations

import os
import sys

MODE = os.environ.get("FAKE_9Q_MODE", "first")
LOG = os.environ.get("FAKE_9Q_LOG")


def log(text: str) -> None:
    if LOG:
        with open(LOG, "a", encoding="ascii") as fh:
            fh.write(text + "\n")


def playable(pos: str) -> list[int]:
    w, b, _k, t, side = pos.split("/")
    mine = [int(v) for v in (w if side == "0" else b).split(",")]
    rival_tuzdik = int(t.split(",")[1 if side == "0" else 0])
    return [i for i, v in enumerate(mine) if v > 0 and i != rival_tuzdik]


def say(text: str) -> None:
    print(text)
    sys.stdout.flush()


def main() -> None:
    assert sys.argv[1:] == ["serve"], sys.argv
    log(f"env threads={os.environ.get('ENGINE_THREADS')} tt={os.environ.get('TT_SIZE_MB')}")
    say("ready")
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        log(line)
        parts = line.split()
        if parts[0] == "newgame":
            say("ready")
        elif parts[0] == "position":
            say("ready")
        elif parts[0] == "go":
            if MODE == "die":
                sys.exit(3)
            pos = parts[parts.index("pos") + 1]
            if MODE == "terminal":
                say("terminal white_win")
            elif MODE.startswith("pit"):
                say(f"bestmove {MODE[3:]} score 0 depth 1 nodes 1 time 1 nps 1")
            else:
                say(f"bestmove {playable(pos)[0]} score 7 depth 5 nodes 100 time 3 nps 9")
        elif parts[0] == "quit":
            return
        else:
            say(f"error unknown command: {parts[0]}")


if __name__ == "__main__":
    main()

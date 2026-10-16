"""A fake TKP engine over stdin/stdout, for ``test_tkp_engine.py``.

Speaks just enough TKP for :class:`tkp_engine.TkpEngine` to complete its
handshake and run one search. ``FAKE_TKP_MODE`` (default ``normal``) picks
what ``go`` does:

- ``normal``: answers ``info depth 1`` then ``bestmove 54`` right away.
- ``hang``: never answers ``go`` on its own, but does answer ``stop`` with
  ``bestmove 54`` after a short delay (so the searcher looks wedged until
  the client sends ``stop``, as a real engine would when time runs out).
- ``die``: exits with status 3 as soon as it sees ``go`` (simulating a
  crash mid-search).
"""

from __future__ import annotations

import os
import sys
import time

MODE = os.environ.get("FAKE_TKP_MODE", "normal")


def main() -> None:
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        cmd = line.split()[0]
        if cmd == "tkp":
            print("id name fake")
            print("option name Hash type spin default 16 min 1 max 64")
            if os.environ.get("FAKE_TKP_LONG_NET"):
                print("option name LongNetFile type string default <empty>")
            print("tkpok")
        elif cmd == "isready":
            print("readyok")
        elif cmd == "setoption":
            log_path = os.environ.get("FAKE_TKP_SETOPTION_LOG")
            if log_path:
                with open(log_path, "a", encoding="ascii") as log:
                    log.write(line.split()[2] + "\n")
        elif cmd == "newgame":
            pass
        elif cmd == "position":
            pass
        elif cmd == "go":
            if MODE == "die":
                sys.stdout.flush()
                sys.exit(3)
            elif MODE == "hang":
                pass  # only "stop" gets an answer, below
            else:
                print("info depth 1")
                print("bestmove 54")
        elif cmd == "stop":
            if MODE == "hang":
                time.sleep(0.2)
                print("bestmove 54")
        elif cmd == "quit":
            sys.stdout.flush()
            return
        sys.stdout.flush()


if __name__ == "__main__":
    main()

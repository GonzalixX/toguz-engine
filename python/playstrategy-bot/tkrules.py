"""Re-export of the pure-Python port of the Kazakh rules.

``python/alphazero-bridge/kazakh_rules.py`` is a literal translation of
``tk-core`` for ``Ruleset::kazakh()`` and is already validated against TKN
games written by the Rust core. This project needs the very same rules to
translate PlayStrategy moves (whose destination square depends on the stone
count of the origin pit), so it imports that file instead of copying it: one
source of truth for the Python side, next to the Rust one.

The import goes through ``sys.path`` on purpose: neither project is a
package (``tool.uv.package = false``), and a path dependency between two
script projects would pull the bridge's torch dependencies into this one.
"""

from __future__ import annotations

import sys
from pathlib import Path

_BRIDGE = Path(__file__).resolve().parents[1] / "alphazero-bridge"
if str(_BRIDGE) not in sys.path:
    sys.path.insert(0, str(_BRIDGE))

from kazakh_rules import (  # noqa: E402  (path set up above)
    BLACK,
    PITS_PER_SIDE,
    TOTAL_PITS,
    WHITE,
    NotationError,
    Outcome,
    Position,
    opponent,
    row_base,
)

__all__ = [
    "BLACK",
    "PITS_PER_SIDE",
    "TOTAL_PITS",
    "WHITE",
    "NotationError",
    "Outcome",
    "Position",
    "opponent",
    "row_base",
]

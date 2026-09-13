"""Reader/writer for the flat `key: value` weights format read by
`crates/tk-eval/src/weights.rs` (`Weights::from_yaml` / `Weights::to_yaml`).

It is not real YAML: one `key: value` pair per line, `#` starts a comment
(inline or full-line), blank lines and a lone `---` are ignored. This module
mirrors that exact grammar in Python so `texel.py` and `spsa.py` can read
`experiments/configs/*.yaml` and write new ones the Rust side accepts
byte-for-byte, without pulling in a real YAML dependency for a format that
deliberately isn't one.

Kept intentionally dumb (no validation beyond "is it an int that fits in
i16") — the Rust parser is the source of truth and re-validates on load.
"""

from __future__ import annotations

from pathlib import Path

# Same order as `weights::KEYS` in crates/tk-eval/src/weights.rs. Keep in
# sync by hand; `tests/test_weights_io.py` cross-checks the count against
# `tk_eval::N_FEATURES` + the 3 threshold keys.
KEYS: list[str] = [
    "kazan",
    "row_stones",
    "tuzdik_pit_1",
    "tuzdik_pit_2",
    "tuzdik_pit_3",
    "tuzdik_pit_4",
    "tuzdik_pit_5",
    "tuzdik_pit_6",
    "tuzdik_pit_7",
    "tuzdik_pit_8",
    "tuzdik_pit_9",
    "parity",
    "mobility",
    "atsyrau",
    "atsyrau_threshold",
    "transit",
    "transit_pits",
    "big_pit",
    "big_pit_threshold",
]

# The 3 keys that are not linear weights but integer thresholds shaping how
# atsyrau/transit/big_pit are computed (D5, docs/plans/fase-2.md Paso 9b).
# Not touched by texel.py's L-BFGS-B fit.
THRESHOLD_KEYS: list[str] = ["atsyrau_threshold", "transit_pits", "big_pit_threshold"]

# Mirrors `Weights::default()` in crates/tk-eval/src/weights.rs (Paso 9
# values: uniform tuzdik at 280, parity disabled). Used to fill in any key
# missing from a parsed file, exactly like the Rust side does.
DEFAULTS: dict[str, int] = {
    "kazan": 100,
    "row_stones": 10,
    **{f"tuzdik_pit_{i}": 280 for i in range(1, 10)},
    "parity": 0,
    "mobility": 20,
    "atsyrau": 30,
    "atsyrau_threshold": 12,
    "transit": 5,
    "transit_pits": 3,
    "big_pit": 10,
    "big_pit_threshold": 12,
}

_I16_MIN, _I16_MAX = -(2**15), 2**15 - 1


class WeightsError(ValueError):
    """Raised on anything the Rust parser would also reject."""


def _strip_comment(line: str) -> str:
    idx = line.find("#")
    return line if idx < 0 else line[:idx]


def parse_weights(text: str) -> dict[str, int]:
    """Parses the flat `key: value` text, returning every key in `KEYS`
    (missing keys fall back to `DEFAULTS`, a key repeated keeps the last
    value) — the same semantics as `Weights::from_yaml`.
    """
    weights = dict(DEFAULTS)
    for lineno, raw in enumerate(text.splitlines(), start=1):
        line = _strip_comment(raw).strip()
        if not line or line == "---":
            continue
        if ":" not in line:
            raise WeightsError(f"line {lineno}: expected `key: value`, found `{raw}`")
        key, value = line.split(":", 1)
        key = key.strip()
        if key not in DEFAULTS:
            raise WeightsError(f"unknown weight `{key}`")
        try:
            v = int(value.strip())
        except ValueError as exc:
            raise WeightsError(f"bad value `{value}` for weight `{key}`") from exc
        if not (_I16_MIN <= v <= _I16_MAX):
            raise WeightsError(f"value `{v}` for `{key}` does not fit in i16")
        weights[key] = v
    return weights


def load_weights(path: str | Path) -> dict[str, int]:
    """Reads and parses a weights file."""
    return parse_weights(Path(path).read_text(encoding="utf-8"))


def dump_weights(weights: dict[str, int], comment: list[str] | None = None) -> str:
    """Serialises `weights` (any subset of `KEYS`; missing keys fall back to
    `DEFAULTS`) to the flat format, one key per line in `KEYS` order, with an
    optional leading `#`-comment block.
    """
    lines: list[str] = []
    if comment:
        lines.extend(f"# {c}" if c else "#" for c in comment)
    for key in KEYS:
        value = weights.get(key, DEFAULTS[key])
        v = int(round(value))
        if not (_I16_MIN <= v <= _I16_MAX):
            raise WeightsError(f"value `{v}` for `{key}` does not fit in i16")
        lines.append(f"{key}: {v}")
    return "\n".join(lines) + "\n"


def save_weights(weights: dict[str, int], path: str | Path, comment: list[str] | None = None) -> None:
    Path(path).write_text(dump_weights(weights, comment), encoding="utf-8")

"""Round-trip and validation tests for weights_io.py (Paso 9b)."""

from __future__ import annotations

import pytest

from weights_io import DEFAULTS, KEYS, WeightsError, dump_weights, load_weights, parse_weights, save_weights


def test_defaults_round_trip_without_loss():
    text = dump_weights(DEFAULTS)
    parsed = parse_weights(text)
    assert parsed == DEFAULTS
    # Every value must come back as a real int, not e.g. "100" or 100.0.
    assert all(isinstance(v, int) for v in parsed.values())


def test_round_trip_preserves_negative_and_zero_values():
    odd = dict(DEFAULTS)
    odd["kazan"] = 77
    odd["tuzdik_pit_5"] = -3
    odd["parity"] = 0
    odd["transit_pits"] = 0
    parsed = parse_weights(dump_weights(odd))
    assert parsed == odd
    assert isinstance(parsed["tuzdik_pit_5"], int)


def test_missing_keys_fall_back_to_defaults():
    parsed = parse_weights("kazan: 42\n")
    assert parsed["kazan"] == 42
    assert parsed["mobility"] == DEFAULTS["mobility"]


def test_comments_and_blank_lines_are_ignored():
    text = "---\n# a comment\n\nkazan: 55   # inline\n"
    parsed = parse_weights(text)
    assert parsed["kazan"] == 55


def test_unknown_key_is_rejected():
    with pytest.raises(WeightsError):
        parse_weights("kazam: 1\n")


def test_out_of_range_value_is_rejected():
    with pytest.raises(WeightsError):
        parse_weights("kazan: 99999\n")


def test_non_integer_value_is_rejected():
    with pytest.raises(WeightsError):
        parse_weights("kazan: fast\n")


def test_load_and_save_weights_file_round_trip(tmp_path):
    path = tmp_path / "eval-test.yaml"
    save_weights(DEFAULTS, path, comment=["a test file"])
    text = path.read_text(encoding="utf-8")
    assert text.startswith("# a test file\n")
    assert load_weights(path) == DEFAULTS


def test_keys_cover_every_default():
    assert set(KEYS) == set(DEFAULTS)
    assert len(KEYS) == len(DEFAULTS)


def test_real_eval_default_yaml_parses(repo_root):
    """Cross-checks against the real file the Rust side ships, so this
    module stays honest about the format it claims to mirror.

    Values as of the Step 9b Texel-tuned weights (`experiments/ELO.md` sec.
    "Step 9b"); `kazan` stays fixed at 100 (D5) across every weight set."""
    path = repo_root / "experiments" / "configs" / "eval-default.yaml"
    parsed = load_weights(path)
    assert parsed["kazan"] == 100
    assert parsed["tuzdik_pit_1"] == 1088
    assert parsed["parity"] == 65

"""Roadmap 3.18: `--mask-illegal-policy`, the policy cross-entropy over legal
pits only, and `model.legal_pit_mask` that derives the mask from the input row.

Synthetic rows and tensors only.
"""

from __future__ import annotations

import json
import math
import struct
import zlib
from pathlib import Path

import numpy as np
import pytest
import torch

from model import AZ_INPUT_LEN, INPUT_LEN, POLICY_LEN, legal_pit_mask
from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V2,
    HEADER_LEN,
    MAGIC,
    read_tksp,
    record_len,
)
from train_az import LossAccumulator, per_row_losses, row_stats, train

from test_margin_loss import _args

LEGAL_AZ = [True, False, True, True, False, False, True, False, True]


def _az_row(legal: list[bool]) -> torch.Tensor:
    row = torch.zeros(AZ_INPUT_LEN)
    row[:200] = 0.3  # base block: irrelevant to the mask
    for i, ok in enumerate(legal):
        base = 200 + 23 * i
        if ok:
            row[base + (i * 5) % 18] = 1.0  # landing one-hot somewhere
        # The tail of the block (captures, kazan deltas, ...) is set even for
        # an illegal pit: only the landing one-hot decides.
        row[base + 18 : base + 23] = 0.0 if not ok else 0.5
    return row


def _nnue_row(counts: list[int], in_row: list[int] | None = None) -> torch.Tensor:
    row = torch.zeros(INPUT_LEN)
    for c in range(18):
        n = counts[c] if c < len(counts) else 0
        present = 1 if in_row is None or c >= 9 else in_row[c]
        base = c * 11
        row[base] = n / 162.0
        if present:
            row[base + 1 + min(n, 7)] = 1.0
            row[base + 9] = float(n % 2)
            row[base + 10] = 1.0
    return row


def test_mask_from_a_407_wide_row() -> None:
    rows = torch.stack([_az_row(LEGAL_AZ), _az_row([True] * 9), _az_row([False] * 9)])
    mask = legal_pit_mask(rows)
    assert mask.dtype == torch.bool and mask.shape == (3, POLICY_LEN)
    assert mask[0].tolist() == LEGAL_AZ
    assert mask[1].tolist() == [True] * 9
    assert mask[2].tolist() == [False] * 9


def test_mask_from_a_237_wide_row() -> None:
    counts = [9, 0, 3, 0, 1, 12, 0, 7, 9] + [4] * 9
    in_row = [1, 1, 1, 1, 1, 1, 0, 0, 0]  # a 6-pit ruleset: pits 6..8 do not exist
    mask = legal_pit_mask(torch.stack([_nnue_row(counts, in_row), _nnue_row([5] * 18)]))
    assert mask[0].tolist() == [True, False, True, False, True, True, False, False, False]
    assert mask[1].tolist() == [True] * 9
    # The rival's row never leaks into the mask.
    only_rival = legal_pit_mask(_nnue_row([0] * 9 + [9] * 9)[None])
    assert only_rival[0].tolist() == [False] * 9


def test_rival_tuzdik_pit_is_illegal_even_if_it_holds_stones() -> None:
    """Under `tuzdik_captures_on_creation = false` the rival's tuzdik (in our
    row) keeps its stones: only the rival tuzdik mask tells it is not playable.
    """
    counts = [4, 3, 5, 0, 2, 6, 1, 8, 9] + [4] * 9
    row = _nnue_row(counts)
    row[216 + 1] = 1.0  # rival tuzdik on our pit 1, which holds 3 stones
    mask = legal_pit_mask(row[None])[0].tolist()
    assert mask == [True, False, True, False, True, True, True, True, True]


def test_mask_rejects_other_widths() -> None:
    with pytest.raises(ValueError):
        legal_pit_mask(torch.zeros(2, 100))


def _batch(n: int = 4):
    gen = torch.Generator().manual_seed(11)
    logits = torch.randn(n, POLICY_LEN, generator=gen)
    legal = torch.tensor([LEGAL_AZ] * n)
    target = torch.zeros(n, POLICY_LEN)
    target[:, 0] = 0.6
    target[:, 3] = 0.4  # legal pits only
    return logits, legal, target


def _loss(logits, target, legal):
    n = logits.shape[0]
    return per_row_losses(
        logits, torch.zeros(n, 1), torch.zeros(n, 1), target, torch.zeros(n), torch.zeros(n),
        torch.zeros(n), 50.0, 1.0, 0.0, legal=legal,
    )[0]


def test_masked_loss_is_the_cross_entropy_over_the_legal_pits() -> None:
    logits, legal, target = _batch()
    loss = _loss(logits, target, legal)
    idx = [i for i, ok in enumerate(LEGAL_AZ) if ok]
    log_probs = torch.log_softmax(logits[:, idx], dim=-1)
    expected = -(target[:, idx] * log_probs).sum(dim=-1)
    torch.testing.assert_close(loss, expected)
    # Logits of illegal pits do not matter at all.
    shifted = logits.clone()
    shifted[:, ~legal[0]] += 100.0
    torch.testing.assert_close(_loss(shifted, target, legal), loss)


def test_no_mask_is_the_old_formula_bit_for_bit() -> None:
    logits, _legal, target = _batch()
    log_probs = logits - torch.logsumexp(logits, dim=-1, keepdim=True)
    assert torch.equal(_loss(logits, target, None), -(target * log_probs).sum(dim=-1))


def test_target_mass_on_an_illegal_pit_is_finite_and_counted() -> None:
    logits, legal, target = _batch()
    logits.requires_grad_(True)
    bad = target.clone()
    bad[1] = 0.0
    bad[1, 1] = 1.0  # pit 1 is illegal in LEGAL_AZ
    loss = _loss(logits, bad, legal)
    assert torch.isfinite(loss).all()
    loss.sum().backward()
    assert torch.isfinite(logits.grad).all()
    assert (logits.grad[:, ~legal[0]] == 0).all()

    n = logits.shape[0]
    stats = row_stats(
        logits.detach(), torch.zeros(n, 1), torch.zeros(n, 1), bad, torch.zeros(n),
        torch.zeros(n), torch.zeros(n), 50.0, 1.0, 0.0, 1.0, 1.0, 0.01, legal=legal,
    )
    acc = LossAccumulator()
    acc.add(stats)
    assert acc.summary(with_metrics=True)["policy_target_mass_on_illegal"] == 1
    # Without the mask the statistic is not even reported.
    plain = LossAccumulator()
    plain.add(row_stats(
        logits.detach(), torch.zeros(n, 1), torch.zeros(n, 1), bad, torch.zeros(n),
        torch.zeros(n), torch.zeros(n), 50.0, 1.0, 0.0, 1.0, 1.0, 0.01,
    ))
    assert "policy_target_mass_on_illegal" not in plain.summary(with_metrics=True)


def test_a_row_without_legal_pits_does_not_produce_nan() -> None:
    logits, _legal, target = _batch(2)
    logits.requires_grad_(True)
    loss = _loss(logits, target, torch.zeros(2, POLICY_LEN, dtype=torch.bool))
    loss.sum().backward()
    assert torch.isfinite(loss).all() and torch.isfinite(logits.grad).all()


def test_top1_is_scored_among_legal_pits() -> None:
    n = 1
    logits = torch.zeros(n, POLICY_LEN)
    logits[0, 1] = 5.0  # illegal pit has the highest logit
    logits[0, 2] = 1.0
    target = torch.zeros(n, POLICY_LEN)
    target[0, 2] = 1.0
    legal = torch.tensor([LEGAL_AZ])
    args = (
        torch.zeros(n, 1), torch.zeros(n, 1), target, torch.zeros(n), torch.zeros(n),
        torch.zeros(n), 50.0, 1.0, 0.0, 1.0, 1.0, 0.01,
    )
    assert row_stats(logits, *args, legal=legal)["policy_correct"].item() == 1.0
    assert row_stats(logits, *args)["policy_correct"].item() == 0.0


# -- train(): end to end ------------------------------------------------------

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")


def _write_az_dataset(path: Path, n: int = 40) -> None:
    records = []
    for r in range(n):
        row = _az_row(LEGAL_AZ).numpy().astype("<f4")
        policy = np.zeros(POLICY_LEN, dtype="<f4")
        policy[[0, 2, 3, 6, 8][r % 5]] = 1.0
        body = row.tobytes() + policy.tobytes()
        body += struct.pack("<hhH", 1 if r % 2 == 0 else -1, (r % 21) - 10, r % 40)
        body += struct.pack("<IhB", r, 0, 0)
        assert len(body) == record_len(FORMAT_VERSION_V2, AZ_INPUT_LEN)
        records.append(body)
    body = b"".join(records)
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, 3, AZ_INPUT_LEN, POLICY_LEN, n, zlib.crc32(body) & 0xFFFFFFFF
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def test_train_with_the_mask_logs_zero_illegal_target_rows(tmp_path: Path) -> None:
    data = tmp_path / "az.tksp"
    _write_az_dataset(data)
    out = tmp_path / "net"
    train(_args(
        data, out, margin_scale=1.0, margin_huber=False, select_on="total",
        mask_illegal_policy=True, epochs=2,
    ))
    stats = json.loads(out.with_suffix(".train.json").read_text(encoding="utf-8"))
    assert stats["metadata"]["args"]["mask_illegal_policy"] is True
    for epoch in stats["epochs"]:
        assert epoch["train"]["policy_target_mass_on_illegal"] == 0
        assert epoch["val"]["total"]["policy_target_mass_on_illegal"] == 0
        assert math.isfinite(epoch["train"]["policy_loss"])

    # Default off: the key is absent and nothing else changes shape.
    out2 = tmp_path / "net2"
    train(_args(data, out2, margin_scale=1.0, margin_huber=False, select_on="total", epochs=1))
    stats2 = json.loads(out2.with_suffix(".train.json").read_text(encoding="utf-8"))
    assert "policy_target_mass_on_illegal" not in stats2["epochs"][0]["train"]


# -- the real checked-in fixtures --------------------------------------------

FIXTURES = Path(__file__).parent / "fixtures"


@pytest.mark.parametrize(
    "name, width",
    [("selfplay-fixture-az.tksp", AZ_INPUT_LEN), ("selfplay-fixture-v2.tksp", INPUT_LEN)],
)
def test_real_fixture_rows_have_a_legal_pit_and_no_target_mass_on_illegal_ones(
    name: str, width: int
) -> None:
    data = read_tksp(FIXTURES / name)
    assert data.inputs.shape[1] == width
    inputs = torch.from_numpy(data.inputs)
    legal = legal_pit_mask(inputs).numpy()
    assert legal.any(axis=1).all()
    assert (data.policy[~legal] == 0.0).all()

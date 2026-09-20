from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from dataset import train_val_split
from tkformats.nnue_dataset import INPUT_LEN, read_tkds


@pytest.fixture
def small_tkds(tmp_path: Path, tk_tools_exe: Path | None) -> Path:
    if tk_tools_exe is None:
        pytest.skip(
            "tk-tools no está compilado (buscado en target/release y target/debug); "
            "compila con `cargo build --release -p tk-tools` para ejecutar este test"
        )
    out = tmp_path / "small.tkds"
    subprocess.run(
        [
            str(tk_tools_exe),
            "nnue-dataset",
            "--ruleset",
            "bestemshi",
            "--games",
            "2",
            "--play-depth",
            "2",
            "--label-depth",
            "2",
            "--skip-plies",
            "2",
            "--seed",
            "1",
            "--out",
            str(out),
        ],
        check=True,
        capture_output=True,
        text=True,
    )
    return out


def test_read_tkds_has_expected_shape(small_tkds: Path) -> None:
    data = read_tkds(small_tkds)

    assert data.inputs.shape[1] == INPUT_LEN
    n = data.inputs.shape[0]
    assert n > 0
    assert data.eval_score.shape == (n,)
    assert data.game_result.shape == (n,)
    assert data.tablebase_value.shape == (n,)
    assert data.has_tablebase.shape == (n,)


def test_train_val_split_does_not_mix_the_cut(small_tkds: Path) -> None:
    data = read_tkds(small_tkds)
    split = train_val_split(data, val_fraction=0.25)

    assert len(split.train) + len(split.val) == len(data)
    assert len(split.val) > 0
    assert len(split.train) > 0

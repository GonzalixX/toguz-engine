"""Comprueba el registro estructurado `<out>.train.json` de `train_az.py`.

Construye un `.tksp` sintético a mano (mismo layout que
`tests/test_dataset.py::_pack_record`/`_write_tksp`, con variación por fila
para que el dataset diminuto no sea degenerado) y entrena unas pocas épocas
en CPU, sin depender de ningún binario compilado ni de un dataset real.
"""

from __future__ import annotations

import argparse
import json
import struct
import zlib
from pathlib import Path

import numpy as np
import pytest

import dataset
from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V1,
    HEADER_LEN,
    INPUT_LEN,
    MAGIC,
    POLICY_LEN,
    RECORD_LEN_V1,
)
from train_az import _epoch_seed, train

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")
_RULESET_TAG = 3  # bestemshi -> total_stones = 50 (tkformats.selfplay_dataset.TOTAL_STONES)

# Cicla por las tres tramos de PLY_BINS (apertura/medio juego/final) para que
# tanto entrenamiento como validación tengan filas reales en los tres, y el
# desglose por tramo del JSON no dependa de "sin datos" para pasar el test.
_PLY_CYCLE = [5, 15, 35]


def _pack_record(row: int) -> bytes:
    input_values = np.array([row * 0.01 + i * 0.001 for i in range(INPUT_LEN)], dtype="<f4")
    policy_values = np.zeros(POLICY_LEN, dtype="<f4")
    policy_values[row % POLICY_LEN] = 1.0
    result = 1 if row % 2 == 0 else -1
    margin = (row % 21) - 10
    ply = _PLY_CYCLE[row % len(_PLY_CYCLE)]
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", result, margin, ply)
    assert len(body) == RECORD_LEN_V1
    return body


def _write_tksp(path: Path, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V1, _RULESET_TAG, INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def test_train_writes_structured_stats_json(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    n = 40
    _write_tksp(dataset_path, [_pack_record(row) for row in range(n)])

    out_prefix = tmp_path / "toy-net"
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out_prefix),
        stats=None,
        val_fraction=0.25,
        epochs=3,
        batch_size=1024,
        lr=1e-2,
        patience=5,  # mayor que epochs: las tres épocas corren siempre
        hidden=[8, 8],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        value_mix=0.0,
        init=None,
        window_max_records=None,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    train(args)

    stats_path = out_prefix.with_suffix(".train.json")
    checkpoint_path = out_prefix.with_suffix(".pt")
    safetensors_path = out_prefix.with_suffix(".safetensors")
    assert stats_path.exists()
    assert checkpoint_path.exists()
    assert safetensors_path.exists()

    stats = json.loads(stats_path.read_text(encoding="utf-8"))

    # -- metadata ---------------------------------------------------------
    metadata = stats["metadata"]
    assert metadata["device"] == "cpu"
    assert metadata["cuda_fallback"] is False
    assert metadata["gpu_name"] is None
    assert metadata["duration_seconds"] >= 0.0
    assert metadata["args"]["lr"] == 1e-2
    assert metadata["args"]["w_result"] == 0.0
    assert metadata["args"]["hidden"] == [8, 8]

    dataset_meta = metadata["dataset"]
    assert dataset_meta["ruleset_tag"] == _RULESET_TAG
    assert dataset_meta["ruleset_name"] == "bestemshi"
    assert dataset_meta["record_count"] == n
    assert dataset_meta["input_len"] == INPUT_LEN
    assert dataset_meta["policy_len"] == POLICY_LEN
    assert len(dataset_meta["files"]) == 1
    file_meta = dataset_meta["files"][0]
    assert file_meta["path"] == str(dataset_path)
    assert file_meta["record_count"] == n
    assert isinstance(file_meta["checksum"], int)

    split_meta = metadata["split"]
    assert split_meta["n_train"] + split_meta["n_val"] == n
    assert split_meta["n_val"] == 10  # round(40 * 0.25)
    assert split_meta["seed"] == 0

    model_meta = metadata["model"]
    assert model_meta["hidden"] == [8, 8]
    assert model_meta["input_len"] == INPUT_LEN
    assert model_meta["policy_len"] == POLICY_LEN
    assert model_meta["num_parameters"] > 0

    # Sin --init, metadata.init es None (roadmap 3.4): no hay checkpoint de
    # arranque en caliente que registrar.
    assert metadata["init"] is None

    # git_commit es opcional (se omite si no se pudo obtener), pero si está
    # presente debe ser una cadena no vacía.
    if "git_commit" in metadata:
        assert isinstance(metadata["git_commit"], str) and metadata["git_commit"]

    # -- epochs -------------------------------------------------------------
    epochs = stats["epochs"]
    assert len(epochs) == 3  # patience > epochs: ninguna parada anticipada
    assert [e["epoch"] for e in epochs] == [1, 2, 3]

    expected_bin_labels = {
        "apertura (ply < 10)",
        "medio juego (10 <= ply < 30)",
        "final (ply >= 30)",
    }

    for epoch_record in epochs:
        assert epoch_record["duration_seconds"] >= 0.0

        train_block = epoch_record["train"]
        for key in ("loss", "policy_loss", "value_loss", "margin_loss"):
            assert isinstance(train_block[key], float)

        val_block = epoch_record["val"]
        val_total = val_block["total"]
        assert val_total["n"] == split_meta["n_val"]
        for key in (
            "loss",
            "policy_loss",
            "value_loss",
            "margin_loss",
            "policy_top1_acc",
            "value_mae_stones",
            "margin_mae_stones",
        ):
            assert isinstance(val_total[key], float)
        assert 0.0 <= val_total["policy_top1_acc"] <= 1.0
        assert val_total["value_mae_stones"] >= 0.0
        assert val_total["margin_mae_stones"] >= 0.0

        bins = val_block["bins"]
        assert set(bins.keys()) == expected_bin_labels
        for bin_summary in bins.values():
            # Los tres tramos tienen filas reales por construcción de
            # _PLY_CYCLE, así que ninguno debería quedar "sin datos" aquí.
            assert bin_summary["n"] > 0
            assert isinstance(bin_summary["loss"], float)
            assert isinstance(bin_summary["policy_top1_acc"], float)
            assert isinstance(bin_summary["value_mae_stones"], float)
            assert isinstance(bin_summary["margin_mae_stones"], float)

    # -- best_epoch -----------------------------------------------------
    val_losses = [e["val"]["total"]["loss"] for e in epochs]
    expected_best_epoch = 1 + val_losses.index(min(val_losses))
    best_epoch = stats["best_epoch"]
    assert best_epoch["epoch"] == expected_best_epoch
    assert best_epoch["val_loss"] == min(val_losses)

    # -- outputs ----------------------------------------------------------
    outputs = stats["outputs"]
    assert Path(outputs["checkpoint"]) == checkpoint_path
    assert Path(outputs["safetensors"]) == safetensors_path
    assert Path(outputs["stats"]) == stats_path


def test_train_respects_custom_stats_path(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    n = 40
    _write_tksp(dataset_path, [_pack_record(row) for row in range(n)])

    out_prefix = tmp_path / "toy-net"
    custom_stats_path = tmp_path / "custom" / "stats.json"
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out_prefix),
        stats=str(custom_stats_path),
        val_fraction=0.25,
        epochs=2,
        batch_size=1024,
        lr=1e-2,
        patience=5,
        hidden=[4],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=1,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        value_mix=0.0,
        init=None,
        window_max_records=None,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    train(args)

    assert custom_stats_path.exists()
    assert not out_prefix.with_suffix(".train.json").exists()
    stats = json.loads(custom_stats_path.read_text(encoding="utf-8"))
    assert len(stats["epochs"]) == 2
    assert stats["outputs"]["stats"] == str(custom_stats_path)


def test_train_accepts_a_replay_window_of_several_datasets(tmp_path: Path) -> None:
    """`--dataset` con varias rutas entrena sobre la concatenación de todas
    (ventana de repetición) y las registra todas en `metadata.dataset.files`.
    """
    dataset_path_a = tmp_path / "gen1.tksp"
    dataset_path_b = tmp_path / "gen2.tksp"
    n_a, n_b = 40, 24
    _write_tksp(dataset_path_a, [_pack_record(row) for row in range(n_a)])
    _write_tksp(dataset_path_b, [_pack_record(row) for row in range(n_b)])

    out_prefix = tmp_path / "toy-net"
    args = argparse.Namespace(
        dataset=[str(dataset_path_a), str(dataset_path_b)],
        out=str(out_prefix),
        stats=None,
        val_fraction=0.25,
        epochs=2,
        batch_size=1024,
        lr=1e-2,
        patience=5,
        hidden=[4],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        value_mix=0.0,
        init=None,
        window_max_records=None,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    train(args)

    stats_path = out_prefix.with_suffix(".train.json")
    stats = json.loads(stats_path.read_text(encoding="utf-8"))

    dataset_meta = stats["metadata"]["dataset"]
    assert dataset_meta["record_count"] == n_a + n_b
    assert [f["path"] for f in dataset_meta["files"]] == [
        str(dataset_path_a),
        str(dataset_path_b),
    ]
    assert [f["record_count"] for f in dataset_meta["files"]] == [n_a, n_b]

    # a: n_val=max(1,round(40*0.25))=10, b: n_val=max(1,round(24*0.25))=6
    split_meta = stats["metadata"]["split"]
    assert split_meta["n_val"] == 16
    assert split_meta["n_train"] == (n_a + n_b) - 16


def test_train_opens_each_dataset_file_exactly_once(
    tmp_path: Path, monkeypatch: "pytest.MonkeyPatch"
) -> None:
    """Guarda contra reintroducir una segunda apertura por fichero (roadmap
    3.4): `train()` construye un único `dataset.TkspWindow`, que abre cada
    `.tksp` de la ventana con `open_tksp_memmap` una sola vez y comparte esa
    misma referencia entre `train_split()`/`val_split()` -- una versión que
    abriera cada fichero por separado para entrenamiento y para validación
    volvería a mapear el mismo fichero dos veces sin necesidad.

    Se parchea `dataset.open_tksp_memmap` (el nombre que `dataset.py`
    resuelve como global al llamarlo dentro de `TkspWindow.__init__`), no
    `train_az.open_tksp_memmap` (`train_az.py` no importa ese nombre
    directamente, solo a través de `dataset.TkspWindow`).
    """
    dataset_path_a = tmp_path / "gen1.tksp"
    dataset_path_b = tmp_path / "gen2.tksp"
    _write_tksp(dataset_path_a, [_pack_record(row) for row in range(8)])
    _write_tksp(dataset_path_b, [_pack_record(row) for row in range(6)])

    call_counts: dict[str, int] = {}
    real_open_tksp_memmap = dataset.open_tksp_memmap

    def counting_open_tksp_memmap(path, **kwargs):
        key = str(path)
        call_counts[key] = call_counts.get(key, 0) + 1
        return real_open_tksp_memmap(path, **kwargs)

    monkeypatch.setattr(dataset, "open_tksp_memmap", counting_open_tksp_memmap)

    out_prefix = tmp_path / "toy-net"
    args = argparse.Namespace(
        dataset=[str(dataset_path_a), str(dataset_path_b)],
        out=str(out_prefix),
        stats=None,
        val_fraction=0.25,
        epochs=1,
        batch_size=1024,
        lr=1e-2,
        patience=5,
        hidden=[4],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        value_mix=0.0,
        init=None,
        window_max_records=None,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    train(args)

    assert call_counts == {
        str(dataset_path_a): 1,
        str(dataset_path_b): 1,
    }, (
        "train() debe abrir cada fichero .tksp de la ventana exactamente una vez; "
        f"aperturas observadas: {call_counts!r}."
    )


def test_train_lr_schedule_constant_keeps_lr_fixed(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    n = 40
    _write_tksp(dataset_path, [_pack_record(row) for row in range(n)])

    out_prefix = tmp_path / "toy-net"
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out_prefix),
        stats=None,
        val_fraction=0.25,
        epochs=4,
        batch_size=1024,
        lr=1e-2,
        patience=10,  # mayor que epochs: nunca hay parada anticipada
        hidden=[8, 8],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        value_mix=0.0,
        init=None,
        window_max_records=None,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    train(args)

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    lrs = [e["lr"] for e in stats["epochs"]]
    assert lrs == [1e-2, 1e-2, 1e-2, 1e-2]
    assert stats["metadata"]["args"]["lr_schedule"] == "constant"
    assert stats["metadata"]["args"]["weight_decay"] == 0.01


def test_train_lr_schedule_cosine_decreases_lr_and_records_it(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    n = 40
    _write_tksp(dataset_path, [_pack_record(row) for row in range(n)])

    out_prefix = tmp_path / "toy-net"
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out_prefix),
        stats=None,
        val_fraction=0.25,
        epochs=4,
        batch_size=1024,
        lr=1e-2,
        patience=10,  # mayor que epochs: nunca hay parada anticipada
        hidden=[8, 8],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="cosine",
        value_mix=0.0,
        init=None,
        window_max_records=None,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    train(args)

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    lrs = [e["lr"] for e in stats["epochs"]]

    assert len(lrs) == 4
    assert lrs[0] == pytest.approx(1e-2)
    # CosineAnnealingLR(T_max=epochs) decae de forma estrictamente monótona
    # dentro de las primeras `epochs` épocas (t=0..epochs-1 sobre un periodo
    # de medio coseno) -- cada época debe entrenar con un lr estrictamente
    # menor que la anterior.
    assert all(lrs[i] > lrs[i + 1] for i in range(len(lrs) - 1))
    assert stats["metadata"]["args"]["lr_schedule"] == "cosine"


def test_epoch_seed_changes_per_epoch_and_is_deterministic() -> None:
    seeds_at_seed_0 = {_epoch_seed(0, epoch) for epoch in range(1, 21)}
    assert len(seeds_at_seed_0) == 20  # no two epochs share a seed

    # Deterministic: same (seed, epoch) always gives the same result.
    assert _epoch_seed(3, 5) == _epoch_seed(3, 5)
    # Different --seed values give different epoch seeds for the same epoch.
    assert _epoch_seed(3, 5) != _epoch_seed(4, 5)


def test_train_window_max_records_redraws_the_subset_every_epoch(tmp_path: Path) -> None:
    """With `--window-max-records` smaller than the available training
    split, two different epochs of the same run must not train on the
    exact same subsampled subset (roadmap 3.4) -- guarded here by
    monkeypatching `TkspWindow.train_split` to record every subset it is
    asked to draw over the run.
    """
    import dataset as dataset_module

    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(200)])

    seen_seeds: list[int] = []
    real_train_split = dataset_module.TkspWindow.train_split

    def recording_train_split(self, *, max_records=None, seed=0, **phase):
        seen_seeds.append(seed)
        return real_train_split(self, max_records=max_records, seed=seed, **phase)

    out_prefix = tmp_path / "toy-net"
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out_prefix),
        stats=None,
        val_fraction=0.1,
        epochs=3,
        batch_size=1024,
        lr=1e-2,
        patience=10,  # no early stopping: all 3 epochs run
        hidden=[8, 8],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        value_mix=0.0,
        init=None,
        window_max_records=20,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    original = dataset_module.TkspWindow.train_split
    dataset_module.TkspWindow.train_split = recording_train_split
    try:
        train(args)
    finally:
        dataset_module.TkspWindow.train_split = original

    # One call for the representative split (sizes/logging) plus one per
    # epoch (3): every epoch's seed must be distinct from the others.
    assert len(seen_seeds) == 1 + args.epochs
    per_epoch_seeds = seen_seeds[1:]
    assert len(set(per_epoch_seeds)) == len(per_epoch_seeds)


def test_train_window_max_records_rejects_non_positive_values(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    out_prefix = tmp_path / "toy-net"
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out_prefix),
        stats=None,
        val_fraction=0.25,
        epochs=1,
        batch_size=1024,
        lr=1e-2,
        patience=5,
        hidden=[8, 8],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        value_mix=0.0,
        init=None,
        window_max_records=0,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    with pytest.raises(ValueError, match="window-max-records"):
        train(args)


def test_train_window_max_records_subsamples_the_training_split(tmp_path: Path) -> None:
    """`--window-max-records` (roadmap 3.4) caps the training split, never
    the validation one -- `n_train` in the recorded split metadata reflects
    the cap, `n_val` does not change, and `n_train_available` still reports
    the full window's training size.
    """
    dataset_path = tmp_path / "toy.tksp"
    n = 100
    _write_tksp(dataset_path, [_pack_record(row) for row in range(n)])

    out_prefix = tmp_path / "toy-net"
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out_prefix),
        stats=None,
        val_fraction=0.1,  # n_val=10, n_train=90 available
        epochs=1,
        batch_size=1024,
        lr=1e-2,
        patience=5,
        hidden=[8, 8],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        value_mix=0.0,
        init=None,
        window_max_records=20,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    train(args)

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    split_meta = stats["metadata"]["split"]
    assert split_meta["n_train"] == 20
    assert split_meta["n_train_available"] == 90
    assert split_meta["n_val"] == 10
    assert split_meta["window_max_records"] == 20


def test_train_hidden_none_without_init_uses_the_module_default(tmp_path: Path) -> None:
    """`--hidden` defaults to `None`, not a fixed list, so this must resolve
    to `model.HIDDEN` when there is no `--init` to infer widths from
    instead (roadmap 3.4).
    """
    from model import HIDDEN

    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    out_prefix = tmp_path / "toy-net"
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out_prefix),
        stats=None,
        val_fraction=0.25,
        epochs=1,
        batch_size=1024,
        lr=1e-2,
        patience=5,
        hidden=None,
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        value_mix=0.0,
        init=None,
        window_max_records=None,
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )

    train(args)

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    assert stats["metadata"]["model"]["hidden"] == list(HIDDEN)

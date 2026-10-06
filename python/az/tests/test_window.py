"""Tests for `window.py` (roadmap 3.11): the growing replay window.

The record counts come from `.tksp` headers, so most fixtures here are
header-only files (29 bytes claiming `n` records, no body): `window.py` never
reads a body. One test uses the real, generated `fixtures/selfplay-fixture-v2.tksp`.
"""

from __future__ import annotations

import random
import struct
from pathlib import Path

import pytest

from tkformats.selfplay_dataset import FORMAT_VERSION_V2, AZ_INPUT_LEN, MAGIC, POLICY_LEN, TkspError
from window import (
    csv_rows_total,
    main,
    select_first_index,
    select_window,
    target_rows,
)

FIXTURE_V2 = Path(__file__).parent / "fixtures" / "selfplay-fixture-v2.tksp"
FIXTURE_V2_RECORDS = 156

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")


def _header_only(path: Path, records: int) -> Path:
    path.write_bytes(
        _HEADER_STRUCT.pack(MAGIC, FORMAT_VERSION_V2, 3, AZ_INPUT_LEN, POLICY_LEN, records, 0)
    )
    return path


def _datasets(tmp_path: Path, counts: list[int]) -> list[Path]:
    return [_header_only(tmp_path / f"gen{i + 1}.tksp", n) for i, n in enumerate(counts)]


# --- formula -----------------------------------------------------------------


def test_target_is_n_up_to_c() -> None:
    assert target_rows(0, 2_000_000, 0.75, 0.4) == 0
    assert target_rows(1_234_567, 2_000_000, 0.75, 0.4) == 1_234_567
    assert target_rows(2_000_000, 2_000_000, 0.75, 0.4) == 2_000_000


def test_target_known_values() -> None:
    c, alpha, beta = 2_000_000, 0.75, 0.4
    assert target_rows(4_000_000, c, alpha, beta) == pytest.approx(2_727_245.69, abs=0.01)
    assert target_rows(20_000_000, c, alpha, beta) == pytest.approx(6_931_640.80, abs=0.01)
    # alpha = 1, beta = 1: c * (1 + (n/c - 1)) = n.
    assert target_rows(5_000, 1_000, 1.0, 1.0) == pytest.approx(5_000)


def test_target_is_monotone_non_decreasing() -> None:
    previous = -1.0
    for n in range(0, 40_000_001, 250_000):
        value = target_rows(n, 2_000_000, 0.75, 0.4)
        assert value >= previous
        previous = value


def test_target_grows_slower_than_the_data() -> None:
    assert target_rows(20_000_000, 2_000_000, 0.75, 0.4) < 20_000_000


@pytest.mark.parametrize(
    "kwargs",
    [
        dict(c=0, alpha=0.75, beta=0.4),
        dict(c=1, alpha=0, beta=0.4),
        dict(c=1, alpha=1.5, beta=0.4),  # would grow faster than the data
        dict(c=1, alpha=1, beta=-1),
        dict(c=1, alpha=1, beta=1.5),  # would grow faster than the data
    ],
)
def test_target_rejects_bad_parameters(kwargs: dict[str, float]) -> None:
    with pytest.raises(ValueError):
        target_rows(10, **kwargs)


# --- selection ---------------------------------------------------------------


def test_selection_always_includes_the_newest() -> None:
    assert select_first_index([100, 100, 100], 0) == 2
    assert select_first_index([100, 100, 100], 1) == 2
    assert select_first_index([5], 1_000) == 0


def test_selection_stops_once_the_target_is_reached() -> None:
    counts = [100, 100, 100, 100]
    assert select_first_index(counts, 100) == 3  # newest alone reaches it
    assert select_first_index(counts, 101) == 2  # needs two files
    assert select_first_index(counts, 300) == 1
    assert select_first_index(counts, 301) == 0
    assert select_first_index(counts, 10_000) == 0  # everything, no more files to add


def test_selection_rejects_no_candidates() -> None:
    with pytest.raises(ValueError):
        select_first_index([], 10)


def test_select_window_returns_oldest_first(tmp_path: Path) -> None:
    paths = _datasets(tmp_path, [100, 100, 100, 100])
    # N = 400 <= c, so the target is N = 400: every file.
    selected, n, target = select_window(
        paths, prior_rows=0, csv_rows=300, c=1_000, alpha=0.75, beta=0.4
    )
    assert n == 400 and target == 400
    assert selected == paths


def test_select_window_uses_prior_and_csv_rows(tmp_path: Path) -> None:
    paths = _datasets(tmp_path, [100, 100, 100, 100])
    # N = 1000 + 300 + 100 = 1400 > c = 200: target = 200 * (1 + 0.1 * (7**0.5 - 1) / 0.5) ~ 265.8.
    selected, n, target = select_window(
        paths, prior_rows=1_000, csv_rows=300, c=200, alpha=0.5, beta=0.1
    )
    assert n == 1_400
    assert target == pytest.approx(200 * (1 + 0.1 * (7**0.5 - 1) / 0.5))
    assert selected == paths[1:]  # 200 rows < 265.8 <= 300 rows


# --- CSV ---------------------------------------------------------------------

# The campaign script's real CSV header (17 columns) and a row with a quoted
# pentanomial cell.
_CSV_HEADER = (
    "gen,dataset,red,posiciones_gen,posiciones_ventana,val_loss,best_epoch,pares,"
    "veredicto,llr,elo,elo_lo,elo_hi,pentanomial,puerta,campeona,segundos"
)


def _csv_row(gen: int, rows: int) -> str:
    return (
        f'{gen},selfplay-az-gen{gen}.tksp,az-gen{gen},{rows},{rows * 2},0.5,3,200,H1,2.9,'
        f'25.1,3.0,47.2,"1 20 70 90 19",aceptada,az-gen{gen}.safetensors,3600\n'
    )


def test_csv_rows_total_counts_only_earlier_generations(tmp_path: Path) -> None:
    csv_path = tmp_path / "campaign.csv"
    csv_path.write_text(
        _CSV_HEADER + "\n" + _csv_row(1, 1_000) + _csv_row(2, 2_500) + _csv_row(3, 4_000),
        encoding="utf-8",
    )
    assert csv_rows_total(csv_path, 3) == 3_500
    assert csv_rows_total(csv_path, 1) == 0
    assert csv_rows_total(csv_path, 99) == 7_500
    assert csv_rows_total(tmp_path / "missing.csv", 3) == 0


def test_csv_rows_total_keeps_the_last_row_per_generation(tmp_path: Path) -> None:
    csv_path = tmp_path / "campaign.csv"
    # Generation 2 ran twice (a pilot, then the real run): only the last counts.
    csv_path.write_text(
        _CSV_HEADER + "\n" + _csv_row(1, 1_000) + _csv_row(2, 10) + _csv_row(2, 2_500),
        encoding="utf-8",
    )
    assert csv_rows_total(csv_path, 3) == 3_500


def test_csv_without_the_rows_column_is_a_clear_error(tmp_path: Path) -> None:
    csv_path = tmp_path / "campaign.csv"
    csv_path.write_text("gen,dataset\n1,a\n", encoding="utf-8")
    with pytest.raises(ValueError, match="posiciones_gen"):
        csv_rows_total(csv_path, 2)
    assert main(["--csv", str(csv_path), "--current-gen", "2", str(_header_only(tmp_path / "g.tksp", 5))]) == 2


# --- CLI ---------------------------------------------------------------------


def test_cli_prints_selected_oldest_first(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    paths = _datasets(tmp_path, [100, 100, 100])
    code = main(
        ["--prior-rows", "200", "--c", "150", "--alpha", "1", "--beta", "1"]
        + [str(p) for p in paths]
    )
    out = capsys.readouterr().out.splitlines()
    # N = 200 + 100 (newest) = 300 > c = 150; alpha = beta = 1: target = N = 300, all three files.
    assert code == 0
    assert out == [p.as_posix() for p in paths]


def test_cli_with_csv_and_a_small_target(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    paths = _datasets(tmp_path, [100, 100, 100, 100])
    csv_path = tmp_path / "campaign.csv"
    csv_path.write_text("gen,posiciones_gen\n1,100\n2,100\n3,100\n4,9999\n", encoding="utf-8")
    code = main(
        ["--prior-rows", "10000", "--c", "100", "--alpha", "0.5", "--beta", "0.05",
         "--csv", str(csv_path), "--current-gen", "4"]
        + [str(p) for p in paths]
    )
    out = capsys.readouterr().out.splitlines()
    # N = 10400, target = 100 * (1 + 0.05 * (104**0.5 - 1) / 0.5) ~ 192: two files.
    assert code == 0
    assert out == [paths[2].as_posix(), paths[3].as_posix()]


def test_cli_on_a_real_fixture(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    older = _header_only(tmp_path / "gen1.tksp", FIXTURE_V2_RECORDS)
    code = main(["--prior-rows", "156", "--c", "100", "--alpha", "0.75", "--beta", "0.4", str(older), str(FIXTURE_V2)])
    out = capsys.readouterr().out.splitlines()
    # N = 156 + 156 = 312 > c = 100: target = 100 * (1 + 0.4 * (3.12**0.75 - 1) / 0.75) ~ 171 > 156, both files.
    assert code == 0
    assert out == [older.as_posix(), FIXTURE_V2.as_posix()]


def test_cli_reports_a_bad_header(tmp_path: Path) -> None:
    bad = tmp_path / "bad.tksp"
    bad.write_bytes(b"NOPE" + bytes(40))
    assert main([str(bad)]) == 2
    with pytest.raises(TkspError):
        select_window([bad], prior_rows=0, csv_rows=0, c=1, alpha=0.75, beta=0.4)


def test_cli_csv_requires_current_gen(tmp_path: Path) -> None:
    csv_path = tmp_path / "campaign.csv"
    csv_path.write_text("gen,posiciones_gen\n1,100\n", encoding="utf-8")
    with pytest.raises(SystemExit):
        main(["--csv", str(csv_path), str(_header_only(tmp_path / "g.tksp", 5))])


# --- deletion safety ---------------------------------------------------------


@pytest.mark.parametrize("seed", range(20))
def test_deleting_older_files_never_removes_one_a_later_step_wants(
    tmp_path: Path, seed: int
) -> None:
    """Simulates a campaign: after each generation the datasets older than the
    oldest selected one are deleted. The selection over the files left on disk
    must equal the selection over every file ever generated, and the oldest
    selected index must never move back."""
    rng = random.Random(seed)
    c = rng.choice([500, 2_000, 10_000])
    alpha = rng.choice([0.3, 0.5, 0.75, 1.0])
    beta = rng.choice([0.1, 0.4, 0.8, 1.0])
    prior_rows = rng.choice([0, 700, 25_000])
    generations = 40

    all_counts: list[int] = []
    all_paths: list[Path] = []
    on_disk = 0  # absolute index of the oldest file still on disk
    previous_oldest = 0
    generated = 0
    for gen in range(generations):
        rows = rng.randint(50, 3_000)
        all_counts.append(rows)
        all_paths.append(_header_only(tmp_path / f"s{seed}-gen{gen}.tksp", rows))
        generated += rows
        n = prior_rows + generated
        target = target_rows(n, c, alpha, beta)

        # Selection over everything ever generated (what no deletion would give)
        # versus over what is still on disk.
        wanted = select_first_index(all_counts, target)
        left = on_disk + select_first_index(all_counts[on_disk:], target)
        assert left == wanted
        assert left >= previous_oldest
        # Reaches the target unless every file on disk together falls short.
        selected_rows = sum(all_counts[left:])
        assert selected_rows >= min(target, sum(all_counts[on_disk:]))

        previous_oldest = left
        on_disk = left  # delete everything older than the oldest selected

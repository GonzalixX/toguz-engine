from __future__ import annotations

from pathlib import Path

import pytest


@pytest.fixture
def repo_root() -> Path:
    # python/tuning/tests/conftest.py -> repo root
    return Path(__file__).resolve().parents[3]

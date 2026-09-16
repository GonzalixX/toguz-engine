from __future__ import annotations

from pathlib import Path

import pytest


@pytest.fixture
def repo_root() -> Path:
    # python/nnue/tests/conftest.py -> repo root
    return Path(__file__).resolve().parents[3]


@pytest.fixture
def tk_tools_exe(repo_root: Path) -> Path | None:
    """Ruta al binario `tk-tools` ya compilado, o `None` si no existe.

    Prueba primero `target/release/`, luego `target/debug/`; en cada uno
    busca tanto el nombre Windows (`tk-tools.exe`) como el de Unix
    (`tk-tools`).
    """
    for profile in ("release", "debug"):
        for name in ("tk-tools.exe", "tk-tools"):
            candidate = repo_root / "target" / profile / name
            if candidate.exists():
                return candidate
    return None

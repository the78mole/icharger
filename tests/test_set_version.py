"""Tests for ``tools/set_version.py``.

@relation(DEL-002, scope=file)
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

from set_version import set_version  # noqa: E402


@pytest.fixture
def copy(tmp_path: Path) -> Path:
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(ROOT / name, tmp_path / name)
    return tmp_path


def test_all_packages_get_the_version(copy: Path) -> None:
    set_version(copy, "1.2.3")
    assert (copy / "Cargo.toml").read_text(encoding="utf-8").count('version = "1.2.3"') == 1
    lock = (copy / "Cargo.lock").read_text(encoding="utf-8")
    for name in ("icharger", "icharger-python"):
        assert f'name = "{name}"\nversion = "1.2.3"' in lock


def test_a_second_time_is_an_error(copy: Path) -> None:
    set_version(copy, "1.2.3")
    with pytest.raises(ValueError, match="0 times"):
        set_version(copy, "1.2.4")


@pytest.mark.parametrize("version", ["", "v1.2.3", '1.2.3"\n[evil]'])
def test_other_text_is_refused(copy: Path, version: str) -> None:
    with pytest.raises(ValueError, match="not a version"):
        set_version(copy, version)

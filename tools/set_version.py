"""Writes the version of a release into ``Cargo.toml`` and ``Cargo.lock``.

Usage: ``python tools/set_version.py 1.2.3``

In the repository, the version is always 0.0.0. The workflow computes the real
one from the commit messages and sets it right before it builds the packages.

@relation(DEL-002, scope=file)
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PLACEHOLDER = 'version = "0.0.0"'


def set_version(root: Path, version: str) -> None:
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError(f"not a version: {version}")
    # The packages of this repository are the only ones with this version.
    for name, expected in (("Cargo.toml", 1), ("Cargo.lock", 2)):
        file = root / name
        text = file.read_text(encoding="utf-8")
        if (found := text.count(PLACEHOLDER)) != expected:
            raise ValueError(f"{name} contains the version 0.0.0 {found} times, not {expected} times")
        file.write_text(text.replace(PLACEHOLDER, f'version = "{version}"'), encoding="utf-8")


if __name__ == "__main__":
    try:
        set_version(ROOT, sys.argv[1])
    except (IndexError, ValueError) as error:
        sys.exit(f"{error}\n{__doc__}")

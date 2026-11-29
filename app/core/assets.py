"""Пути к общим ресурсам приложения и сборки PyInstaller."""

import sys
from pathlib import Path


def asset_path(relative_path: str) -> Path:
    """Возвращает абсолютный путь внутри каталога ресурсов."""
    bundle_root = getattr(sys, "_MEIPASS", None)
    root = Path(bundle_root) if bundle_root else Path(__file__).resolve().parents[2]
    return root / "assets" / relative_path

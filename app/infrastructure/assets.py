"""Пути к общим ресурсам приложения и сборки PyInstaller."""

import os
import sys
from pathlib import Path


def application_root() -> Path:
    """Возвращает корень дерева исходников или ресурсов PyInstaller."""
    bundle_root = getattr(sys, "_MEIPASS", None)
    return Path(bundle_root) if bundle_root else Path(__file__).resolve().parents[2]


def application_entry_path() -> Path:
    """Возвращает путь для повторного запуска приложения из Windows."""
    entry = Path(sys.argv[0]).absolute()
    root = application_root()
    if entry == root / "app" / "main.py":
        return root / "multifora_start.py"
    return entry


def gui_python_executable() -> str:
    """Возвращает pythonw.exe на Windows, если он доступен."""
    executable = Path(sys.executable).absolute()
    if os.name == "nt" and executable.name.lower() == "python.exe":
        pythonw = executable.with_name("pythonw.exe")
        if pythonw.is_file():
            return str(pythonw)
    return str(executable)


def asset_path(relative_path: str) -> Path:
    """Возвращает абсолютный путь внутри каталога ресурсов."""
    return application_root() / "assets" / relative_path


def license_notice_path() -> Path:
    """Возвращает путь к лицензиям и уведомлениям об авторстве."""
    return application_root() / "licenses" / "Multifora-and-ArtCraft.txt"

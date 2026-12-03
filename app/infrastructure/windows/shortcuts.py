"""Создание ярлыков для приложения и исходной точки входа."""

import os
import subprocess
import sys
from pathlib import Path

from app.infrastructure.app_icons import _get_shortcut_icon_path
from app.infrastructure.assets import application_entry_path, gui_python_executable


def _ps_string(value: str) -> str:
    return "'" + value.replace("'", "''") + "'"


def write_shortcut(shortcut_path: str) -> bool:
    """Возвращает False, если существующий ярлык сохранён из-за отсутствия иконки."""
    shortcut = Path(shortcut_path)
    shortcut.parent.mkdir(parents=True, exist_ok=True)
    icon = _get_shortcut_icon_path()
    if not icon and shortcut.exists():
        return False
    entry = application_entry_path()
    args = "" if getattr(sys, "frozen", False) else f'"{entry}"'
    script = (
        "$shell = New-Object -ComObject WScript.Shell; "
        f"$shortcut = $shell.CreateShortcut({_ps_string(shortcut_path)}); "
        f"$shortcut.TargetPath = {_ps_string(gui_python_executable())}; "
        f"$shortcut.Arguments = {_ps_string(args)}; "
        f"$shortcut.WorkingDirectory = {_ps_string(str(entry.parent))}; "
    )
    if icon:
        script += f"$shortcut.IconLocation = {_ps_string(icon + ',0')}; "
    result = subprocess.run(
        ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script + "$shortcut.Save();"],
        capture_output=True,
        text=True,
        timeout=15,
        creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
    )
    if result.returncode:
        raise OSError(result.stderr.strip() or f"PowerShell завершился с кодом {result.returncode}")
    return True


def remove_shortcut(shortcut_path: str) -> None:
    Path(shortcut_path).unlink(missing_ok=True)

"""Регистрация команд Проводника для текущего пользователя."""

import ctypes
import os

from app.infrastructure.app_icons import _get_shortcut_icon_path
from app.infrastructure.assets import application_entry_path, gui_python_executable

try:
    import winreg
except ImportError:
    winreg = None


_CONTEXT_MENU_ROOTS = (
    r"Software\Classes\*\shell\AddToMultifora",
    r"Software\Classes\Directory\shell\AddToMultifora",
)
_OBSOLETE_CONTEXT_MENU_ROOTS = (
    r"Software\Classes\*\shell\Multifora",
    r"Software\Classes\Directory\shell\Multifora",
    r"Software\Classes\Directory\Background\shell\Multifora",
    r"Software\Classes\Directory\Background\shell\AddToMultifora",
)
# Player оставляет команду доступной при массовом выделении.
_CONTEXT_MENU_MULTISELECT_MODEL = "Player"


def available() -> bool:
    return os.name == "nt" and winreg is not None


def _context_menu_command() -> str:
    exe_path = str(application_entry_path())
    base_cmd = f'"{gui_python_executable()}" "{exe_path}"' if exe_path.lower().endswith(".py") else f'"{exe_path}"'
    return f'{base_cmd} "%1"'


def is_registered(*, verify_multiselect: bool = False) -> bool:
    """Проверяет команды для файлов и папок, при необходимости сверяя режим множественного выбора."""
    if not available():
        return False
    expected_command = _context_menu_command()
    try:
        for root in _CONTEXT_MENU_ROOTS:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, root + r"\command") as key:
                command, _ = winreg.QueryValueEx(key, "")
                if str(command).strip() != expected_command:
                    return False
            if verify_multiselect:
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, root) as key:
                    model, _ = winreg.QueryValueEx(key, "MultiSelectModel")
                    if str(model).strip().lower() != _CONTEXT_MENU_MULTISELECT_MODEL.lower():
                        return False
    except OSError:
        return False
    return True


def register() -> str:
    """Обновляет команды в профиле пользователя, убирает прежние пункты и возвращает строку запуска."""
    if not available():
        raise OSError("Регистрация контекстного меню доступна только в Windows.")
    exe_path = str(application_entry_path())
    command = _context_menu_command()
    icon_path = _get_shortcut_icon_path()
    if not icon_path:
        icon_path = gui_python_executable() if exe_path.lower().endswith(".py") else exe_path
    icon = f'"{icon_path}",0' if icon_path.lower().endswith((".exe", ".dll")) else f'"{icon_path}"'
    for root in _CONTEXT_MENU_ROOTS:
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, root) as key:
            winreg.SetValueEx(key, "MUIVerb", 0, winreg.REG_SZ, "Добавить в Мультифору")
            winreg.SetValueEx(key, "MultiSelectModel", 0, winreg.REG_SZ, _CONTEXT_MENU_MULTISELECT_MODEL)
            winreg.SetValueEx(key, "Icon", 0, winreg.REG_SZ, icon)
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, root + r"\command") as key:
            winreg.SetValueEx(key, "", 0, winreg.REG_SZ, command)
    for root in _OBSOLETE_CONTEXT_MENU_ROOTS:
        _delete_tree(root)
    return command


def _delete_tree(subkey: str) -> None:
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, subkey) as key:
            children = [winreg.EnumKey(key, index) for index in range(winreg.QueryInfoKey(key)[0])]
        for child in children:
            _delete_tree(subkey + "\\" + child)
        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, subkey)
    except FileNotFoundError:
        return


def unregister() -> None:
    if available():
        for root in (*_CONTEXT_MENU_ROOTS, *_OBSOLETE_CONTEXT_MENU_ROOTS):
            _delete_tree(root)


def refresh_shell() -> None:
    if available():
        ctypes.windll.shell32.SHChangeNotify(0x08000000, 0x0000, None, None)

from contextlib import nullcontext
from unittest.mock import Mock

import pytest

from app.infrastructure.windows import context_menu

FILE_MENU = r"Software\Classes\*\shell\AddToMultifora"
FOLDER_MENU = r"Software\Classes\Directory\shell\AddToMultifora"
FOLDER_COMMAND = FOLDER_MENU + r"\command"


@pytest.fixture
def registry(monkeypatch):
    keys = {}
    winreg = Mock(HKEY_CURRENT_USER=object(), REG_SZ=1)

    def create_key(hive, path):
        assert hive is winreg.HKEY_CURRENT_USER
        return nullcontext(keys.setdefault(path, {}))

    def open_key(hive, path):
        assert hive is winreg.HKEY_CURRENT_USER
        if path not in keys:
            raise FileNotFoundError(path)
        return nullcontext(keys[path])

    def set_value(key, name, reserved, value_type, value):
        assert reserved == 0
        key[name] = (value, value_type)

    def get_value(key, name):
        if name not in key:
            raise FileNotFoundError(name)
        return key[name]

    winreg.CreateKey.side_effect = create_key
    winreg.OpenKey.side_effect = open_key
    winreg.SetValueEx.side_effect = set_value
    winreg.QueryValueEx.side_effect = get_value
    monkeypatch.setattr(context_menu, "winreg", winreg)
    monkeypatch.setattr(context_menu, "available", lambda: True)
    monkeypatch.setattr(context_menu, "application_entry_path", lambda: r"C:\Multifora App\multifora_start.py")
    monkeypatch.setattr(context_menu, "gui_python_executable", lambda: r"C:\Python Env\pythonw.exe")
    monkeypatch.setattr(context_menu, "_get_shortcut_icon_path", lambda: None)
    return keys


def test_register_supports_large_file_and_folder_selections(registry):
    command = context_menu.register()

    assert command == r'"C:\Python Env\pythonw.exe" "C:\Multifora App\multifora_start.py" "%1"'
    for path in (FILE_MENU, FOLDER_MENU):
        assert registry[path]["MultiSelectModel"][0] == "Player"
        assert registry[path + r"\command"][""][0] == command
    assert context_menu.is_registered(verify_multiselect=True)


def test_multiselect_verification_detects_outdated_model(registry):
    context_menu.register()
    registry[FOLDER_MENU]["MultiSelectModel"] = ("Single", 1)

    assert context_menu.is_registered()
    assert not context_menu.is_registered(verify_multiselect=True)


@pytest.mark.parametrize("remove_key", [False, True], ids=["stale-command", "missing-command"])
def test_registered_command_must_match_for_files_and_folders(registry, remove_key):
    context_menu.register()
    if remove_key:
        del registry[FOLDER_COMMAND]
    else:
        registry[FOLDER_COMMAND][""] = (r'"C:\Old Multifora\Multifora.exe" "%1"', 1)

    assert not context_menu.is_registered()

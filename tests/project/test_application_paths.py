import sys
from pathlib import Path

from app.infrastructure.assets import application_entry_path, asset_path
from app.integrations.craft.bridge import CraftBridge


def test_source_module_launch_uses_compatible_script_for_windows_commands(monkeypatch):
    root = Path(__file__).resolve().parents[2]
    monkeypatch.setattr(sys, "argv", [str(root / "app" / "main.py")])

    assert application_entry_path() == root / "multifora_start.py"
    assert asset_path("icon.ico").is_file()
    assert (CraftBridge().root / "releases.json").is_file()


def test_frozen_launch_uses_executable_and_lookup_inside_bundle(monkeypatch, tmp_path):
    executable = tmp_path / "Multifora.exe"
    bundle = tmp_path / "_internal"
    monkeypatch.setattr(sys, "_MEIPASS", str(bundle), raising=False)
    monkeypatch.setattr(sys, "argv", [str(executable)])

    assert application_entry_path() == executable
    assert asset_path("icon.ico") == bundle / "assets" / "icon.ico"
    assert CraftBridge().root == bundle / "engines"

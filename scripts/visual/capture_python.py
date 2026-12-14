"""Capture the actual original Qt window with an isolated user profile."""
import argparse
import json
import os
from pathlib import Path
import sys
import time

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--profile", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--theme", choices=("dark", "light"), required=True)
    parser.add_argument("--scenario", required=True)
    parser.add_argument("files", nargs="*", type=Path)
    args = parser.parse_args()
    args.profile.mkdir()
    args.output.mkdir()
    os.environ["USERPROFILE"] = str(args.profile.resolve())
    os.environ["HOME"] = str(args.profile.resolve())
    os.environ["APPDATA"] = str(args.profile.resolve() / "AppData" / "Roaming")
    os.environ["LOCALAPPDATA"] = str(args.profile.resolve() / "AppData" / "Local")
    settings = Path(os.environ["APPDATA"]) / "Multifora" / "multifora_settings.json"
    settings.parent.mkdir(parents=True)
    settings.write_text(json.dumps({
        "theme_mode": args.theme, "auto_check_updates": False, "auto_update_engines": False,
        "windows_context_menu": False, "window_size": [1128, 804],
        "window_maximized": False, "operations_tab_id": "rename"
    }), encoding="utf-8")
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    from PySide6.QtCore import QPoint, QTimer
    from app.main import MultiforaApplication, _configure_application_font
    from app.ui.window.main import MultiforaMainWindow
    # Test isolation only: never register shell verbs or open the production pipe.
    MultiforaMainWindow.create_ipc_server = lambda self: None
    MultiforaMainWindow.ensure_context_menu_registration = lambda self: None
    app = MultiforaApplication([])
    app.setStyle("Fusion")
    _configure_application_font(app)
    window = MultiforaMainWindow()
    window.apply_theme_mode(args.theme)
    window.resize(1128, 804)
    window.show()
    app.processEvents()
    if args.scenario.startswith("settings-"):
        window.operations_tab_bar.setCurrentIndex(window._settings_tab_index)
        index = {"settings-general": 0, "settings-queue": 1, "settings-windows": 2, "settings-engines": 3}[args.scenario]
        window.settings_pages.setCurrentIndex(index)
        window.settings_nav.setCurrentIndex(index)
    elif args.scenario in {"help", "about", "operation-log"}:
        window.operations_tab_bar.setCurrentIndex(window._help_tab_index)
    else:
        page = "rename" if args.scenario == "rename-filled" else args.scenario
        index = next(i for i in range(window._settings_tab_index) if window.operations_tab_bar.tabData(i) == page)
        window.operations_tab_bar.setCurrentIndex(index)
        if page == "rename":
            window.restore_template_session_state({"selected_template":"Добавить текст","template_data":{"position":"start","text":"префикс_"}})
    if args.files:
        window.add_files([str(path.resolve()) for path in args.files])
    deadline = time.monotonic() + 30
    while True:
        app.processEvents()
        worker = getattr(window, "_file_metadata_worker", None)
        engine_task = getattr(getattr(window, "craft_settings", None), "_future", None)
        if (worker is None or not worker.isRunning()) and engine_task is None:
            break
        if time.monotonic() > deadline:
            raise TimeoutError("Qt capture did not become ready")
        time.sleep(0.02)
    # Settle real Qt animations and layout before capturing the client area.
    settle = time.monotonic() + 0.8
    while time.monotonic() < settle:
        app.processEvents()
        time.sleep(0.02)
    if args.scenario == "rename-filled" and len(window.files) != len(args.files):
        raise RuntimeError(f"Incorrect fixture rows: {len(window.files)}")
    if args.scenario in {"about", "operation-log"}:
        screenshot = capture_dialog(app, window, args.scenario, QTimer)
        regions = {}
    else:
        screenshot = window.grab()
        regions = window_regions(window, QPoint)
    if screenshot.isNull() or not screenshot.save(str(args.output / "window.png")):
        raise RuntimeError("Qt window capture failed")
    (args.output / "geometry.json").write_text(json.dumps({
        "scenario":args.scenario, "theme":args.theme, "pixels":[screenshot.width(), screenshot.height()],
        "pixels_per_point":screenshot.devicePixelRatio(), "rows":len(window.files), "regions":regions
    }, ensure_ascii=False, indent=2), encoding="utf-8")
    window.close()
    app.processEvents()

def capture_dialog(app, window, scenario, timer):
    screenshot = None

    def grab():
        nonlocal screenshot
        dialog = app.activeModalWidget()
        if dialog is not None:
            screenshot = dialog.grab()
            dialog.reject()
        else:
            app.closeAllWindows()

    timer.singleShot(500, grab)
    window.support_page.commands["help" if scenario == "about" else "save"].click()
    if screenshot is None:
        raise RuntimeError(f"Qt modal did not open: {scenario}")
    return screenshot

def window_regions(window, point):
    regions = {}
    for key, attr in {
        "navigation":"operations_header_widget", "options":"ribbon_panel",
        "files":"files_panel", "footer":"queue_summary", "settings":"settings_panel_widget",
        "help":"support_page"
    }.items():
        widget = getattr(window, attr, None)
        if widget is not None and widget.isVisible():
            pos = widget.mapTo(window, point(0, 0))
            regions[key] = [pos.x(), pos.y(), widget.width(), widget.height()]
    if window.input_search.isVisible():
        toolbar = window._list_header_layout.geometry()
        pos = window.input_search.parentWidget().mapTo(window, toolbar.topLeft())
        regions["queue_toolbar"] = [pos.x(), pos.y(), toolbar.width(), toolbar.height()]
    return regions

if __name__ == "__main__":
    main()

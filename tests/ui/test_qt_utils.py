from importlib import import_module

import pytest
from PySide6.QtCore import QObject

from app.ui.qt_utils import signals_blocked


@pytest.mark.parametrize(
    ("legacy", "canonical", "name"),
    [
        ("core.craft_install", "app.integrations.craft.install", "install_engine"),
        ("app.core.settings", "app.ui.settings.bindings", "load_settings"),
        ("app.core.conversion_formats", "app.ui.operations.conversion.formats", "compatible_targets_for_source"),
        ("app.core.app_utils", "app.ui.qt_utils", "signals_blocked"),
        ("app.ui.ui_components", "app.ui.queue.table", "FileListWidget"),
    ],
)
def test_legacy_imports_expose_canonical_implementation(legacy, canonical, name):
    assert getattr(import_module(legacy), name) is getattr(import_module(canonical), name)


@pytest.mark.parametrize("initially_blocked", [False, True])
def test_signal_guard_restores_previous_state_after_error(initially_blocked):
    widget = QObject()
    widget.blockSignals(initially_blocked)

    with pytest.raises(ValueError, match="failed update"), signals_blocked(widget):
        assert widget.signalsBlocked()
        raise ValueError("failed update")

    assert widget.signalsBlocked() == initially_blocked


def test_nested_signal_guards_do_not_unblock_outer_update():
    widget = QObject()
    with signals_blocked(widget):
        with signals_blocked(widget):
            assert widget.signalsBlocked()
        assert widget.signalsBlocked()
    assert not widget.signalsBlocked()

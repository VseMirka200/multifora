"""Управление сигналами при программном обновлении состояния виджета."""

from collections.abc import Iterator
from contextlib import contextmanager


@contextmanager
def signals_blocked(widget) -> Iterator[None]:
    if widget is None or not hasattr(widget, "blockSignals"):
        yield
        return
    previous = widget.blockSignals(True)
    try:
        yield
    finally:
        widget.blockSignals(previous)

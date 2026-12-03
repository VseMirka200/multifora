"""Тема виджета и повторное применение стиля."""

from PySide6.QtWidgets import (
    QWidget,
)

from app.infrastructure.app_data import _log_ignored_error


def resolve_widget_theme_mode(widget, preferred: str | None = None) -> str:
    """Возвращает заданную тему или наследует её от родительских виджетов."""
    if preferred in ("light", "dark"):
        return preferred
    if widget is None:
        return "dark"
    current = widget
    while current is not None:
        mode = getattr(current, "_effective_theme_mode", None)
        if mode in ("light", "dark"):
            return mode
        mode = getattr(current, "theme_mode", None)
        if mode in ("light", "dark"):
            return mode
        next_widget = None
        try:
            next_widget = current.parentWidget()
        except Exception:
            next_widget = None
        if next_widget is None:
            try:
                next_widget = current.parent()
            except Exception:
                next_widget = None
        current = next_widget
    try:
        top = widget.window()
        if top is not None:
            mode = getattr(top, "_effective_theme_mode", None)
            if mode in ("light", "dark"):
                return mode
            parent = top.parent()
            while parent is not None:
                mode = getattr(parent, "_effective_theme_mode", None)
                if mode in ("light", "dark"):
                    return mode
                parent = parent.parent() if hasattr(parent, "parent") else None
    except Exception as error:
        _log_ignored_error("resolve_widget_theme_mode", error)
    return "dark"


def _refresh_widget_style(widget: QWidget) -> None:
    """Переприменяет QSS к виджету после изменения variant/objectName."""
    try:
        widget.style().unpolish(widget)
        widget.style().polish(widget)
        widget.update()
    except Exception as error:
        _log_ignored_error("_refresh_widget_style", error)

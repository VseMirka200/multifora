"""Цвета поверхностей, текста и состояний интерфейса."""

from functools import lru_cache
from types import MappingProxyType


def _mix(first, second, weight):
    channels = (
        round(int(first[i : i + 2], 16) * (1 - weight) + int(second[i : i + 2], 16) * weight) for i in (1, 3, 5)
    )
    return "#" + "".join(f"{channel:02x}" for channel in channels)


@lru_cache(maxsize=2)
def standard_palette(theme):
    light = str(theme).lower() == "light"
    if light:
        window, nav, surface, raised = "#f3f5f8", "#ffffff", "#ffffff", "#e6eaf0"
        text, muted, accent, ink = "#202832", "#596474", "#2862b8", "#ffffff"
        border, selection, alternate = "#c9d0dc", "#e5eefc", "#f4f6f9"
        success, warning, error = "#22794d", "#8a560e", "#a52b38"
    else:
        window, nav, surface, raised = "#191b20", "#14161a", "#22252c", "#2b3039"
        text, muted, accent, ink = "#f2f4f7", "#a7b0bf", "#95b9ff", "#14243e"
        border, selection, alternate = "#383e48", "#293b57", "#252932"
        success, warning, error = "#84d5a5", "#f2c277", "#f2989b"

    danger = "#a52b38"
    return MappingProxyType(
        {
            "window_bg": window,
            "nav_bg": nav,
            "bg": surface,
            "raised": raised,
            "alternate": alternate,
            "fg": text,
            "accent": accent,
            "on_accent": ink,
            "success_fg": success,
            "warning_fg": warning,
            "error_fg": error,
            "danger": danger,
            "on_danger": "#ffffff",
            "accent_hover": _mix(accent, text, 0.18),
            "accent_pressed": _mix(accent, text, 0.30),
            "danger_hover": _mix(danger, "#000000", 0.12),
            "danger_pressed": _mix(danger, "#000000", 0.24),
            "border": border,
            "disabled_border": border,
            "separator": border,
            "hover_border": _mix(surface, text, 0.50),
            "command_hover": _mix(surface, accent, 0.30),
            "inactive_accent": selection,
            "progress": _mix(surface, accent, 0.45),
            "hover_bg": _mix(surface, accent, 0.18),
            "disabled_bg": raised,
            "disabled_fg": muted,
            "placeholder": muted,
        }
    )

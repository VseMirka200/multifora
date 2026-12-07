from functools import lru_cache

from PySide6.QtCore import QSize
from PySide6.QtGui import QIcon
from PySide6.QtWidgets import QAbstractButton

from app.infrastructure.assets import asset_path

UI_ICON_SIZE = QSize(18, 18)
NAVIGATION_ICON_SIZE = QSize(16, 16)
SUPPORT_ICON_SIZE = QSize(22, 22)

_ICON_ALIASES = {
    "copy": "document",
    "details": "help",
    "feedback": "queue",
    "files-and-folders": "queue",
    "open": "choose-folder",
    "reset-filters": "updates",
    "retry": "updates",
    "windows": "choose-folder",
}


def ui_icon(name, variant):
    path = asset_path(f"ui/icons/{variant}/{_ICON_ALIASES.get(name, name)}.svg")
    return QIcon(str(path)) if path.is_file() else QIcon()


@lru_cache(maxsize=256)
def button_icon(name, mode, role):
    """Подбирает обычный и отключённый варианты для фона кнопки."""
    variant = mode
    if role == "danger" or (role == "primary" and mode == "light"):
        variant = "on-color"
    elif role == "primary":
        variant = "ink"
    icon = ui_icon(name, variant)
    disabled_source = ui_icon(name, mode)
    if icon.isNull():
        icon = QIcon(disabled_source)
    # Белый on-color Qt не затемняет. Берём отключённый вариант с обычной
    # поверхности и сохраняем размеры для распространённых масштабов экрана.
    for size in (18, 27, 36, 54):
        icon.addPixmap(disabled_source.pixmap(size, size, QIcon.Mode.Disabled), QIcon.Mode.Disabled)
    return icon


def apply_button_icon(button, mode):
    """Обновляет явно заданную иконку с учётом фона кнопки."""
    name = button.property("buttonIconName")
    if not name:
        return
    role = button.property("buttonVariant") or "secondary"
    button.setIcon(button_icon(str(name), mode, str(role)))
    button.setIconSize(UI_ICON_SIZE)


def apply_window_icons(window, mode):
    controls = (
        (window._clear_ext_filter_action, "clear-selection"),
        (window._clear_type_filter_action, "clear-selection"),
        (window._select_all_ext_filter_action, "select-all"),
        (window._select_all_type_filter_action, "select-all"),
        (window.search_icon_action, "search"),
        (window.btn_select_image_output_path, "choose-folder"),
        (window.pdf_output_path_section.browse_button, "choose-folder"),
        (window.btn_select_conversion_output_folder, "choose-folder"),
        (window.operation_result_panel.open_result, "open"),
        (window.operation_result_panel.open_folder, "choose-folder"),
        (window.operation_result_panel.details, "details"),
        (window.btn_apply_rename, "rename"),
        (window.btn_convert, "convert"),
        (window.btn_merge, "merge"),
        (window.btn_compress, "compress"),
    )
    for control, name in controls:
        if isinstance(control, QAbstractButton):
            control.setProperty("buttonIconName", name)
            apply_button_icon(control, mode)
        else:
            control.setIcon(ui_icon(name, mode))

    for index, name in enumerate(("rename", "convert", "compress", "merge", "settings", "help")):
        button = window.operations_tab_bar.group.button(index)
        button.setIcon(navigation_icon(name, mode))
        button.setIconSize(NAVIGATION_ICON_SIZE)

    for button in window.settings_nav.findChildren(QAbstractButton):
        if name := button.property("navigationIcon"):
            button.setIcon(navigation_icon(name, mode))
            button.setIconSize(NAVIGATION_ICON_SIZE)

    for key, label in window.support_page.icons.items():
        icon = ui_icon("document" if key == "save" else key, f"{mode}-accent")
        label.setPixmap(icon.pixmap(SUPPORT_ICON_SIZE, label.devicePixelRatioF()))
    for arrow in window.support_page.arrows:
        arrow.setPixmap(ui_icon("next", mode).pixmap(NAVIGATION_ICON_SIZE, arrow.devicePixelRatioF()))


def navigation_icon(name, mode):
    icon = ui_icon(name, mode)
    selected = ui_icon(name, f"{mode}-accent")
    for ratio in (1, 1.5, 2, 3):
        icon.addPixmap(selected.pixmap(NAVIGATION_ICON_SIZE, ratio), QIcon.Mode.Normal, QIcon.State.On)
    return icon

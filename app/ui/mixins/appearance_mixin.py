from PySide6.QtCore import Qt
from PySide6.QtGui import QColor, QGuiApplication, QPalette
from PySide6.QtWidgets import (
    QApplication,
    QComboBox,
    QMessageBox,
)

from app.infrastructure.app_data import _log_ignored_error
from app.infrastructure.assets import asset_path
from app.ui.checkbox_style import install_checkbox_style
from app.ui.message_boxes import show_app_confirmation
from app.ui.palette import standard_palette
from app.ui.qt_utils import signals_blocked
from app.ui.theme_styles import APPLICATION_STYLES
from app.ui.ui_styles import build_settings_navigation_style, build_tab_content_style_block
from app.ui.widgets.buttons import refresh_standard_button_styles
from app.ui.widgets.fields import refresh_standard_field_styles, setup_standard_dropdown


class AppearanceMixin:
    # Управляет темой главного окна, отдельных диалогов и системным переключением.
    def _theme_asset_url(self, filename: str) -> str:
        """Возвращает QSS-совместимый путь к ресурсу общей темы."""
        return asset_path(f"theme/scrollbar/{filename}").as_posix()

    def _apply_detached_theme_style(self, style: str):
        """Применяет тему к отдельным окнам, не входящим в иерархию главного окна."""
        dialog = getattr(self, "_settings_dialog", None)
        if dialog is None:
            return
        try:
            dialog.setStyleSheet("")
            refresh_standard_button_styles(dialog)
            refresh_standard_field_styles(dialog)
        except Exception as error:
            _log_ignored_error(
                "AppearanceMixin._apply_detached_theme_style", error
            )

    def apply_dark_style(self):
        """Применяет тёмную тему к главному окну и диалогам."""
        self._apply_application_style("dark")

    def apply_light_style(self):
        """Применяет светлую тему к главному окну и диалогам."""
        self._apply_application_style("light")

    def _apply_application_style(self, theme: str) -> None:
        # Общий порядок обновления сохраняет оформление отдельных окон и списков.
        style = (
            APPLICATION_STYLES[theme]
            + build_tab_content_style_block(theme)
            + build_settings_navigation_style(theme)
        )
        style = style.replace(
            "__SCROLL_UP_URL__", self._theme_asset_url("scroll_up.svg")
        )
        style = style.replace(
            "__SCROLL_DOWN_URL__", self._theme_asset_url("scroll_down.svg")
        )
        app = QApplication.instance()
        if app is not None:
            install_checkbox_style(app)
            colors = standard_palette(theme)
            palette = app.palette()
            roles = QPalette.ColorRole
            for role, key in (
                (roles.Window, "window_bg"), (roles.Base, "bg"), (roles.Button, "bg"),
                (roles.AlternateBase, "window_bg"), (roles.Text, "fg"), (roles.WindowText, "fg"),
                (roles.ButtonText, "fg"), (roles.Highlight, "accent"), (roles.HighlightedText, "on_accent"),
                (roles.PlaceholderText, "placeholder"), (roles.Mid, "hover_border"),
                (roles.Link, "accent"), (roles.ToolTipBase, "bg"), (roles.ToolTipText, "fg"),
            ):
                palette.setColor(role, QColor(colors[key]))
            for role in (roles.Text, roles.ButtonText, roles.WindowText):
                palette.setColor(QPalette.ColorGroup.Disabled, role, QColor(colors["disabled_fg"]))
            app.setPalette(palette)
            app.setStyleSheet(style)
            self.setStyleSheet("")
        else:
            self.setStyleSheet(style)
        self._apply_detached_theme_style(style)
        self._refresh_combo_popup_styles()

    def _refresh_combo_popup_styles(self):
        """Обновляет раскрывающиеся списки QComboBox после смены темы."""
        try:
            combos = self.findChildren(QComboBox)
        except Exception:
            combos = []
        if not combos:
            return
        for combo in combos:
            try:
                setup_standard_dropdown(combo)
            except Exception as error:
                _log_ignored_error(
                    "AppearanceMixin._refresh_combo_popup_styles", error
                )
                continue

    def _get_system_theme_mode(self):
        try:
            hints = QGuiApplication.styleHints()
            color_scheme = hints.colorScheme()
            if color_scheme == Qt.ColorScheme.Dark:
                return "dark"
            return "light"
        except Exception:
            try:
                color = self.palette().window().color()
                return "dark" if color.lightness() < 128 else "light"
            except Exception:
                return "dark"

    def apply_theme_mode(self, mode=None):
        normalized = (
            str(mode or getattr(self, "theme_mode", "system")).strip().lower()
        )
        if normalized not in ("system", "dark", "light"):
            normalized = "system"
        self.theme_mode = normalized

        effective_mode = (
            self._get_system_theme_mode()
            if normalized == "system"
            else normalized
        )
        self._effective_theme_mode = effective_mode
        if (
            getattr(self, "_applied_effective_theme_mode", None)
            != effective_mode
        ):
            if effective_mode == "light":
                self.apply_light_style()
            else:
                self.apply_dark_style()
            self._applied_effective_theme_mode = effective_mode

            try:
                if callable(
                    getattr(self, "_apply_theme_runtime_widgets", None)
                ):
                    self._apply_theme_runtime_widgets()
            except Exception as error:
                _log_ignored_error("AppearanceMixin.apply_theme_mode", error)

        if (
            hasattr(self, "theme_mode_combo")
            and self.theme_mode_combo is not None
        ):
            try:
                idx = self.theme_mode_combo.findData(self.theme_mode)
                if idx >= 0 and self.theme_mode_combo.currentIndex() != idx:
                    with signals_blocked(self.theme_mode_combo):
                        self.theme_mode_combo.setCurrentIndex(idx)
            except Exception as error:
                _log_ignored_error("AppearanceMixin.apply_theme_mode", error)

    def setup_system_theme_tracking(self):
        if getattr(self, "_system_theme_tracking_connected", False):
            return
        try:
            hints = QGuiApplication.styleHints()
            if hasattr(hints, "colorSchemeChanged"):
                hints.colorSchemeChanged.connect(self._on_system_theme_changed)
                self._system_theme_tracking_connected = True
        except Exception as error:
            _log_ignored_error(
                "AppearanceMixin.setup_system_theme_tracking", error
            )

    def _on_system_theme_changed(self, _scheme):
        if getattr(self, "theme_mode", "system") == "system":
            self.apply_theme_mode("system")

    def show_russian_message_box(
        self, title, text, icon=QMessageBox.Icon.Question, default_no=True, **button_options
    ):
        """Показывает диалог подтверждения с русскими кнопками Да/Нет."""
        return show_app_confirmation(
            self,
            title,
            text,
            icon=icon,
            default_no=default_no,
            **button_options,
        )

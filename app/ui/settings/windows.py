import os

from PySide6.QtCore import QStandardPaths, Qt
from PySide6.QtWidgets import QMessageBox

from app.config.app_identity import APP_DISPLAY_NAME
from app.infrastructure.app_data import _debug_log, _log_ignored_error
from app.infrastructure.windows import context_menu, shortcuts
from app.ui.qt_utils import signals_blocked
from app.ui.theme.control_styles import SETTINGS_ACTION_BUTTON_MIN_WIDTH
from app.ui.widgets.buttons import setup_standard_action_button


class WindowsIntegrationMixin:
    # Поддерживает ярлыки и меню Проводника с учётом запуска из исходников или сборки.
    def register_context_menu(self) -> bool:
        try:
            self.log_event("Регистрирую контекстное меню")
            command = context_menu.register()
            self.log_event("✓ Контекстное меню успешно добавлено!")
            self.log_event(f"Команда: {command}", "INFO")
            return True
        except Exception as exc:
            self.log_event(f"Ошибка регистрации контекстного меню: {exc}", "ERROR")
            try:
                QMessageBox.critical(self, "Ошибка", f"Не удалось добавить контекстное меню.\n\n{exc}")
            except Exception as error:
                _log_ignored_error("WindowsIntegrationMixin.register_context_menu", error)
            return False

    def ensure_context_menu_registration(self) -> bool:
        if not context_menu.available() or not getattr(self, "windows_context_menu_enabled", False):
            return False
        try:
            if context_menu.is_registered(verify_multiselect=True):
                return True
            self.log_event("Обновляю обработчик множественного выбора контекстного меню", "INFO")
            success = self.register_context_menu()
            if success:
                self.refresh_shell_context_menu()
            return success
        except Exception as error:
            _debug_log(f"Ошибка обновления регистрации контекстного меню: {error}")
            return False

    def unregister_context_menu(self):
        """Удаляет контекстное меню (HKCU, без админ-прав)."""
        try:
            context_menu.unregister()
            return True
        except Exception as exc:
            self.log_event(f"Ошибка удаления контекстного меню: {exc}", "ERROR")
            try:
                QMessageBox.critical(
                    self,
                    "Ошибка",
                    f"Не удалось удалить контекстное меню.\n\n{exc}",
                )
            except Exception as error:
                _log_ignored_error("WindowsIntegrationMixin.unregister_context_menu", error)
            return False

    def toggle_context_menu(self, state):
        """Вкл/выкл пункта контекстного меню."""
        if not getattr(self, "initial_load_complete", False):
            return
        checked = state == Qt.CheckState.Checked.value
        if getattr(self, "_context_menu_toggle_in_progress", False):
            return

        self._context_menu_toggle_in_progress = True
        try:
            if checked:
                success = self.register_context_menu()
                if success:
                    self.windows_context_menu_enabled = True
                    self.save_settings()
                    self.status_bar.showMessage("✓ Контекстное меню добавлено")
                    self.refresh_shell_context_menu()
                    QMessageBox.information(
                        self,
                        "Контекстное меню добавлено",
                        "Пункт «Добавить в Мультифору» добавлен в контекстное меню.\n\n"
                        "Теперь вы можете:\n"
                        "1. Выделить файлы или папки.\n"
                        "2. Нажать правой кнопкой мыши.\n"
                        "3. Выбрать «Добавить в Мультифору».",
                    )
                else:
                    with signals_blocked(self.context_menu_checkbox):
                        self.context_menu_checkbox.setChecked(False)
                    QMessageBox.warning(
                        self,
                        "Ошибка",
                        "Не удалось добавить контекстное меню. Проверьте права доступа.",
                    )
            else:
                success = self.unregister_context_menu()
                if success:
                    self.windows_context_menu_enabled = False
                    self.save_settings()
                    self.status_bar.showMessage("✓ Контекстное меню удалено")
                    self.refresh_shell_context_menu()
                else:
                    with signals_blocked(self.context_menu_checkbox):
                        self.context_menu_checkbox.setChecked(True)
                    QMessageBox.warning(
                        self,
                        "Ошибка",
                        "Не удалось удалить контекстное меню. Возможно, нет прав доступа.",
                    )
        finally:
            self._context_menu_toggle_in_progress = False

    def refresh_shell_context_menu(self) -> None:
        try:
            context_menu.refresh_shell()
        except Exception as error:
            _log_ignored_error("WindowsIntegrationMixin.refresh_shell_context_menu", error)

    def create_context_menu_entry(self):
        if self.register_context_menu():
            self.windows_context_menu_enabled = True
            self.save_settings()
            self.refresh_shell_context_menu()
            self._show_windows_integration_status("Пункт добавлен в меню Проводника.")
        else:
            self._show_windows_integration_status("Не удалось добавить пункт в меню Проводника.")

    def _show_windows_integration_status(self, message: str) -> None:
        self.status_bar.showMessage(message)
        status = getattr(self, "windows_integration_status", None)
        if status is not None:
            status.setText(message)
            status.show()

    def context_menu_installed(self) -> bool:
        return context_menu.is_registered()

    def update_context_menu_button(self):
        button = getattr(self, "context_menu_button", None)
        if button is None:
            return
        button.setEnabled(context_menu.available())
        installed = self.context_menu_installed()
        button.setText("Удалить пункт" if installed else "Добавить пункт")
        setup_standard_action_button(button, variant="danger" if installed else "secondary", expand=False)
        button.setMinimumWidth(SETTINGS_ACTION_BUTTON_MIN_WIDTH)

    def toggle_context_menu_entry(self):
        if self.context_menu_installed():
            if self.unregister_context_menu() and not self.context_menu_installed():
                self.windows_context_menu_enabled = False
                self.save_settings()
                self.refresh_shell_context_menu()
                self._show_windows_integration_status("Пункт удалён из меню Проводника.")
            else:
                self._show_windows_integration_status("Не удалось удалить пункт из меню Проводника.")
        else:
            self.create_context_menu_entry()
        self.update_context_menu_button()

    def get_desktop_shortcut_path(self):
        """Возвращает путь ярлыка на рабочем столе."""
        try:
            desktop_dir = QStandardPaths.writableLocation(QStandardPaths.StandardLocation.DesktopLocation)
            if not desktop_dir:
                desktop_dir = os.path.join(os.path.expanduser("~"), "Desktop")
        except Exception:
            desktop_dir = os.path.join(os.path.expanduser("~"), "Desktop")
        return os.path.join(desktop_dir, f"{APP_DISPLAY_NAME}.lnk")

    def get_start_menu_shortcut_path(self):
        """Возвращает путь ярлыка в меню Пуск."""
        try:
            start_dir = QStandardPaths.writableLocation(QStandardPaths.StandardLocation.ApplicationsLocation)
            if not start_dir:
                start_dir = os.path.join(
                    os.path.expanduser("~"),
                    "AppData",
                    "Roaming",
                    "Microsoft",
                    "Windows",
                    "Start Menu",
                    "Programs",
                )
        except Exception:
            start_dir = os.path.join(
                os.path.expanduser("~"),
                "AppData",
                "Roaming",
                "Microsoft",
                "Windows",
                "Start Menu",
                "Programs",
            )
        return os.path.join(start_dir, f"{APP_DISPLAY_NAME}.lnk")

    def create_windows_shortcut(self, shortcut_path: str, silent: bool = False) -> bool:
        try:
            if not shortcuts.write_shortcut(shortcut_path):
                self.log_event(
                    f"Иконка ярлыка недоступна, сохраняю существующий ярлык без изменений: {shortcut_path}",
                    "INFO",
                )
            return True
        except Exception as exc:
            if not silent:
                QMessageBox.warning(self, "Ошибка", f"Не удалось создать ярлык: {exc}")
            self.log_event(f"Ошибка создания ярлыка: {exc}", "ERROR")
            return False

    def remove_windows_shortcut(self, shortcut_path: str, silent: bool = False) -> bool:
        """Удаляет ярлык Windows (.lnk)."""
        try:
            shortcuts.remove_shortcut(shortcut_path)
            return True
        except Exception as exc:
            if not silent:
                QMessageBox.warning(self, "Ошибка", f"Не удалось удалить ярлык: {exc}")
            self.log_event(f"Ошибка удаления ярлыка: {exc}", "ERROR")
            return False

    def apply_shortcut_settings(self, silent: bool = False):
        """Применяет настройки ярлыков без запуска PowerShell без необходимости."""
        if not silent:
            self.status_bar.showMessage("Настройки ярлыков применены")

    def toggle_desktop_shortcut(self, state):
        enabled = state == Qt.CheckState.Checked.value
        self.desktop_shortcut_enabled = enabled
        if enabled:
            ok = self.create_windows_shortcut(self.get_desktop_shortcut_path())
        else:
            ok = self.remove_windows_shortcut(self.get_desktop_shortcut_path())
        if ok:
            self.save_settings()

    def toggle_start_menu_shortcut(self, state):
        enabled = state == Qt.CheckState.Checked.value
        self.start_menu_shortcut_enabled = enabled
        if enabled:
            ok = self.create_windows_shortcut(self.get_start_menu_shortcut_path())
        else:
            ok = self.remove_windows_shortcut(self.get_start_menu_shortcut_path())
        if ok:
            self.save_settings()

    def create_start_menu_shortcut(self):
        if self.create_windows_shortcut(self.get_start_menu_shortcut_path()):
            self._show_windows_integration_status("Ярлык в меню «Пуск» создан.")
        else:
            self._show_windows_integration_status("Не удалось создать ярлык в меню «Пуск».")

    def create_desktop_shortcut(self):
        if self.create_windows_shortcut(self.get_desktop_shortcut_path()):
            self._show_windows_integration_status("Ярлык на рабочем столе создан.")
        else:
            self._show_windows_integration_status("Не удалось создать ярлык на рабочем столе.")

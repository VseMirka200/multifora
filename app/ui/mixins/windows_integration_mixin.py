import ctypes
import os
import subprocess
import sys

from app.ui.qt_utils import signals_blocked

try:
    import winreg
except ImportError:
    winreg = None

from PySide6.QtCore import QStandardPaths, Qt
from PySide6.QtWidgets import QMessageBox

from app.config.app_identity import APP_DISPLAY_NAME
from app.infrastructure.app_data import _debug_log, _log_ignored_error
from app.infrastructure.app_icons import _get_shortcut_icon_path
from app.infrastructure.assets import application_entry_path
from app.ui.ui_styles import SETTINGS_ACTION_BUTTON_MIN_WIDTH
from app.ui.widgets.buttons import setup_standard_action_button


def _gui_python_executable() -> str:
    """Возвращает pythonw.exe, когда он доступен, чтобы не показывать консоль."""
    executable = os.path.abspath(sys.executable)
    if os.name != "nt" or os.path.basename(executable).lower() != "python.exe":
        return executable
    pythonw = os.path.join(os.path.dirname(executable), "pythonw.exe")
    return pythonw if os.path.isfile(pythonw) else executable


def _context_menu_command() -> str:
    exe_path = str(application_entry_path())
    base_cmd = (
        f'"{_gui_python_executable()}" "{exe_path}"'
        if exe_path.lower().endswith(".py")
        else f'"{exe_path}"'
    )
    return f'{base_cmd} "%1"'


class WindowsIntegrationMixin:
    # Поддерживает ярлыки и меню Проводника с учётом запуска из исходников или сборки.
    _CONTEXT_MENU_ROOTS = (
        r"Software\Classes\*\shell\AddToMultifora",
        r"Software\Classes\Directory\shell\AddToMultifora",
    )
    # Player оставляет команду доступной при массовом выделении вместо ограничения
    # legacy-verb в 15 элементов.
    _CONTEXT_MENU_MULTISELECT_MODEL = "Player"

    def register_context_menu(self):
        """Регистрирует пункт контекстного меню Windows (HKCU, без админа)."""
        try:
            exe_path = str(application_entry_path())
            context_menu_command = _context_menu_command()

            icon_path = _get_shortcut_icon_path()
            if not icon_path:
                icon_path = (
                    _gui_python_executable()
                    if exe_path.lower().endswith(".py")
                    else exe_path
                )
            icon_value = (
                (
                    f'"{icon_path}",0'
                    if icon_path.lower().endswith((".exe", ".dll"))
                    else f'"{icon_path}"'
                )
                if icon_path
                else None
            )

            self.unregister_context_menu_silent()
            self.log_event("Регистрирую контекстное меню...")
            for root in self._CONTEXT_MENU_ROOTS:
                with winreg.CreateKey(winreg.HKEY_CURRENT_USER, root) as key:
                    winreg.SetValueEx(
                        key,
                        "MUIVerb",
                        0,
                        winreg.REG_SZ,
                        "Добавить в Мультифору",
                    )
                    # Player поддерживает массовое выделение для legacy-команды.
                    winreg.SetValueEx(
                        key,
                        "MultiSelectModel",
                        0,
                        winreg.REG_SZ,
                        self._CONTEXT_MENU_MULTISELECT_MODEL,
                    )
                    if icon_value:
                        winreg.SetValueEx(
                            key, "Icon", 0, winreg.REG_SZ, icon_value
                        )
                cmd_key = root + r"\command"
                with winreg.CreateKey(
                    winreg.HKEY_CURRENT_USER, cmd_key
                ) as key:
                    winreg.SetValueEx(
                        key, "", 0, winreg.REG_SZ, context_menu_command
                    )

            self.log_event("✓ Контекстное меню успешно добавлено!")
            self.log_event(f"Команда: {context_menu_command}", "INFO")
            return True
        except Exception as exc:
            self.log_event(
                f"Ошибка регистрации контекстного меню: {exc}", "ERROR"
            )
            try:
                QMessageBox.critical(
                    self,
                    "Ошибка",
                    f"Не удалось добавить контекстное меню.\n\n{exc}",
                )
            except Exception as error:
                _log_ignored_error(
                    "WindowsIntegrationMixin.register_context_menu", error
                )
            return False

    def ensure_context_menu_registration(self):
        """Обновляет старую регистрацию контекстного меню, если настройка включена."""
        if os.name != "nt" or not getattr(
            self, "windows_context_menu_enabled", False
        ):
            return False
        if winreg is None:
            return False

        try:
            needs_refresh = False
            expected_command = _context_menu_command()
            for root in self._CONTEXT_MENU_ROOTS:
                try:
                    with winreg.OpenKey(
                        winreg.HKEY_CURRENT_USER, root, 0, winreg.KEY_READ
                    ) as key:
                        value, _value_type = winreg.QueryValueEx(
                            key, "MultiSelectModel"
                        )
                    if (
                        str(value).strip().lower()
                        != self._CONTEXT_MENU_MULTISELECT_MODEL.lower()
                    ):
                        needs_refresh = True
                        break
                    with winreg.OpenKey(
                        winreg.HKEY_CURRENT_USER,
                        root + r"\command",
                        0,
                        winreg.KEY_READ,
                    ) as key:
                        command, _value_type = winreg.QueryValueEx(key, "")
                    if str(command).strip() != expected_command:
                        needs_refresh = True
                        break
                except (FileNotFoundError, OSError):
                    needs_refresh = True
                    break

            if not needs_refresh:
                return True

            self.log_event(
                "Обновляю обработчик множественного выбора контекстного меню...",
                "INFO",
            )
            success = self.register_context_menu()
            if success:
                self.refresh_shell_context_menu()
            return success
        except Exception as error:
            _debug_log(
                f"Ошибка обновления регистрации контекстного меню: {error}"
            )
            return False

    def unregister_context_menu_silent(self):
        def _del_tree(root_key, subkey):
            try:
                with winreg.OpenKey(
                    root_key, subkey, 0, winreg.KEY_READ | winreg.KEY_WRITE
                ) as key:
                    i = 0
                    while True:
                        try:
                            child = winreg.EnumKey(key, i)
                            _del_tree(root_key, subkey + "\\" + child)
                        except OSError:
                            break
                        i += 1
            except Exception:
                return
            try:
                winreg.DeleteKey(root_key, subkey)
            except Exception as error:
                _log_ignored_error("WindowsIntegrationMixin._del_tree", error)

        try:
            for sub in [
                r"Software\Classes\*\shell\Multifora",
                r"Software\Classes\Directory\shell\Multifora",
                r"Software\Classes\Directory\Background\shell\Multifora",
            ]:
                _del_tree(winreg.HKEY_CURRENT_USER, sub)
            for sub in [
                r"Software\Classes\*\shell\AddToMultifora",
                r"Software\Classes\Directory\shell\AddToMultifora",
                r"Software\Classes\Directory\Background\shell\AddToMultifora",
            ]:
                _del_tree(winreg.HKEY_CURRENT_USER, sub)
        except Exception as error:
            _log_ignored_error(
                "WindowsIntegrationMixin.unregister_context_menu_silent", error
            )

    def unregister_context_menu(self):
        """Удаляет контекстное меню (HKCU, без админ-прав)."""
        try:
            self.unregister_context_menu_silent()
            return True
        except Exception as exc:
            self.log_event(
                f"Ошибка удаления контекстного меню: {exc}", "ERROR"
            )
            try:
                QMessageBox.critical(
                    self,
                    "Ошибка",
                    f"Не удалось удалить контекстное меню.\n\n{exc}",
                )
            except Exception as error:
                _log_ignored_error(
                    "WindowsIntegrationMixin.unregister_context_menu", error
                )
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

    def refresh_shell_context_menu(self):
        """Обновляет кэш контекстного меню Windows Explorer."""
        if os.name != "nt":
            return
        try:
            SHCNE_ASSOCCHANGED = 0x08000000
            SHCNF_IDLIST = 0x0000
            ctypes.windll.shell32.SHChangeNotify(
                SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None
            )
        except Exception as error:
            _log_ignored_error(
                "WindowsIntegrationMixin.refresh_shell_context_menu", error
            )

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

    def context_menu_installed(self):
        if os.name != "nt" or winreg is None:
            return False
        try:
            command = _context_menu_command()
            for root in self._CONTEXT_MENU_ROOTS:
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, root + r"\command", 0, winreg.KEY_READ) as key:
                    value, _ = winreg.QueryValueEx(key, "")
                    if str(value).strip() != command:
                        return False
            return True
        except OSError:
            return False

    def update_context_menu_button(self):
        button = getattr(self, "context_menu_button", None)
        if button is None:
            return
        button.setEnabled(os.name == "nt" and winreg is not None)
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
            desktop_dir = QStandardPaths.writableLocation(
                QStandardPaths.StandardLocation.DesktopLocation
            )
            if not desktop_dir:
                desktop_dir = os.path.join(os.path.expanduser("~"), "Desktop")
        except Exception:
            desktop_dir = os.path.join(os.path.expanduser("~"), "Desktop")
        return os.path.join(desktop_dir, f"{APP_DISPLAY_NAME}.lnk")

    def get_start_menu_shortcut_path(self):
        """Возвращает путь ярлыка в меню Пуск."""
        try:
            start_dir = QStandardPaths.writableLocation(
                QStandardPaths.StandardLocation.ApplicationsLocation
            )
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

    def _escape_ps(self, value: str) -> str:
        return value.replace("'", "''")

    def create_windows_shortcut(
        self, shortcut_path: str, silent: bool = False
    ) -> bool:
        """Создает ярлык Windows (.lnk)."""
        try:
            try:
                os.makedirs(os.path.dirname(shortcut_path), exist_ok=True)
            except Exception as error:
                _log_ignored_error(
                    "WindowsIntegrationMixin.create_windows_shortcut", error
                )
            shortcut_exists = os.path.exists(shortcut_path)
            target_path = _gui_python_executable()
            args = ""
            try:
                if not getattr(sys, "frozen", False):
                    script_path = str(application_entry_path())
                    args = f'"{script_path}"'
            except Exception:
                args = ""

            working_dir = str(application_entry_path().parent)
            icon_path = _get_shortcut_icon_path()
            if not icon_path and shortcut_exists:
                # Не затираем уже существующий ярлык, если иконка временно недоступна.
                self.log_event(
                    f"Иконка ярлыка недоступна, сохраняю существующий ярлык без изменений: {shortcut_path}",
                    "INFO",
                )
                return True
            ps_target = self._escape_ps(target_path)
            ps_args = self._escape_ps(args)
            ps_workdir = self._escape_ps(working_dir)
            ps_shortcut = self._escape_ps(shortcut_path)
            ps_icon = self._escape_ps(icon_path) if icon_path else ""
            ps_script = (
                f"$WshShell = New-Object -ComObject WScript.Shell; "
                f"$Shortcut = $WshShell.CreateShortcut('{ps_shortcut}'); "
                f"$Shortcut.TargetPath = '{ps_target}'; "
                f"$Shortcut.Arguments = '{ps_args}'; "
                f"$Shortcut.WorkingDirectory = '{ps_workdir}'; "
                f"if (Test-Path '{ps_icon}') {{ $Shortcut.IconLocation = '{ps_icon},0'; }} "
                f"$Shortcut.Save();"
            )

            result = subprocess.run(
                [
                    "powershell",
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    ps_script,
                ],
                capture_output=True,
                text=True,
                timeout=15,
                creationflags=subprocess.CREATE_NO_WINDOW
                if os.name == "nt"
                else 0,
            )
            if result.returncode != 0:
                if not silent:
                    QMessageBox.warning(
                        self,
                        "Ошибка",
                        f"Не удалось создать ярлык: {result.stderr}",
                    )
                self.log_event(
                    f"Ошибка создания ярлыка: {result.stderr}", "ERROR"
                )
                return False
            return True
        except Exception as exc:
            if not silent:
                QMessageBox.warning(
                    self, "Ошибка", f"Не удалось создать ярлык: {exc}"
                )
            self.log_event(f"Ошибка создания ярлыка: {exc}", "ERROR")
            return False

    def remove_windows_shortcut(
        self, shortcut_path: str, silent: bool = False
    ) -> bool:
        """Удаляет ярлык Windows (.lnk)."""
        try:
            if os.path.exists(shortcut_path):
                os.remove(shortcut_path)
            return True
        except Exception as exc:
            if not silent:
                QMessageBox.warning(
                    self, "Ошибка", f"Не удалось удалить ярлык: {exc}"
                )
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
            ok = self.create_windows_shortcut(
                self.get_start_menu_shortcut_path()
            )
        else:
            ok = self.remove_windows_shortcut(
                self.get_start_menu_shortcut_path()
            )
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

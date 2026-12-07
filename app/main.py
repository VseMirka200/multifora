"""Запуск Мультифоры и передача файлов уже открытому окну."""

import sys
from pathlib import Path

from PySide6.QtCore import QEvent, QTimer
from PySide6.QtGui import QIcon
from PySide6.QtWidgets import QApplication

from app.config.app_identity import APP_DISPLAY_NAME
from app.infrastructure.app_data import _debug_log
from app.infrastructure.app_icons import _get_app_icon_qt_path, _set_app_user_model_id, set_windows_taskbar_icon
from app.infrastructure.app_ipc import (
    _enqueue_files,
    _ensure_ipc_token,
    collect_startup_files,
    is_first_instance,
    send_files_to_running_instance,
)
from app.infrastructure.runtime_logging import install_runtime_logging
from app.ui.theme.typography import BODY_PX, FONT_FAMILY
from app.ui.window.main import MultiforaMainWindow


class MultiforaApplication(QApplication):
    def notify(self, receiver, event):
        # У Qt есть встроенные контекстные меню, например у полос прокрутки.
        if event.type() == QEvent.Type.ContextMenu:
            event.accept()
            return True
        return super().notify(receiver, event)


def _configure_application_font(application: QApplication) -> None:
    font = application.font()
    font.setFamily(FONT_FAMILY)
    font.setPixelSize(BODY_PX)
    application.setFont(font)


def main() -> None:
    """Открывает главное окно или передаёт файлы запущенной копии приложения."""
    smoke_directory = None
    if len(sys.argv) == 3 and sys.argv[1] == "--release-smoke-test":
        smoke_directory = Path(sys.argv[2]).resolve(strict=True)
    install_runtime_logging()
    _set_app_user_model_id()
    app = MultiforaApplication(sys.argv)
    app.setApplicationName(APP_DISPLAY_NAME)
    app.setApplicationDisplayName(APP_DISPLAY_NAME)
    app.setStyle("Fusion")
    _configure_application_font(app)
    try:
        icon_path = _get_app_icon_qt_path()
        if icon_path:
            app.setWindowIcon(QIcon(icon_path))
    except Exception as exc:
        _debug_log(f"Ошибка иконки приложения: {exc}")

    startup_files = [] if smoke_directory is not None else collect_startup_files()
    first = is_first_instance()

    if not first:
        if smoke_directory is not None:
            sys.exit(1)
        sent = send_files_to_running_instance(startup_files)
        if startup_files and not sent:
            _debug_log("Не удалось передать стартовые файлы уже запущенному экземпляру")
            # Если окно ещё не открыло соединение, оно заберёт файлы из очереди позже.
            _enqueue_files(startup_files)
        sys.exit(0)

    _ensure_ipc_token()
    window = MultiforaMainWindow()
    if app.platformName() == "windows":
        set_windows_taskbar_icon(int(window.winId()))
    window.show()
    if smoke_directory is not None:
        from app.diagnostics.release_smoke import run_release_smoke_test

        QTimer.singleShot(0, window, lambda: app.exit(run_release_smoke_test(window, smoke_directory)))
    elif startup_files:
        QTimer.singleShot(0, lambda: window.add_files(startup_files))

    sys.exit(app.exec())


if __name__ == "__main__":
    main()

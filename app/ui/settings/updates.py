"""Проверяет обновления Мультифоры в фоне и показывает, что можно установить."""

from concurrent.futures import Future, ThreadPoolExecutor

from PySide6.QtCore import QObject, QTimer, Signal
from PySide6.QtWidgets import QMessageBox, QWidget

from app.integrations.updates.checker import check_for_installable_updates as check_for_updates
from app.integrations.updates.installer import automatic_updates_supported, download_and_launch_latest_installer
from app.ui.widgets.message_boxes import show_app_choice


class UpdateController(QObject):
    status_changed = Signal(str)
    action_enabled = Signal(bool)

    def __init__(self, window: QWidget) -> None:
        super().__init__(window)
        self._window = window
        self._executor: ThreadPoolExecutor | None = None
        self._future: Future | None = None
        self._silent = False
        self._installing = False
        self._stopped = False
        self._timer = QTimer(self, interval=150)
        self._timer.timeout.connect(self._poll)

    def check(self, *, silent: bool = False) -> None:
        if self._stopped:
            return
        if self._future is not None:
            if not silent and not self._installing:
                self._silent = False
            return

        if self._executor is None:
            self._executor = ThreadPoolExecutor(max_workers=1)
        self._silent = silent
        if not silent:
            self.status_changed.emit("Проверяем обновления")
        self.action_enabled.emit(False)
        self._future = self._executor.submit(check_for_updates)
        self._timer.start()

    def stop(self) -> None:
        self._stopped = True
        self._timer.stop()
        self._future = None
        self._installing = False
        if self._executor is not None:
            self._executor.shutdown(wait=False, cancel_futures=True)
            self._executor = None

    def _poll(self) -> None:
        future = self._future
        if future is None or not future.done() or not self._timer.isActive():
            return

        # Пока открыто окно с итогом проверки, Qt продолжает обрабатывать события.
        # Храним завершившийся запрос до закрытия окна, чтобы не запустить проверку повторно.
        self._timer.stop()
        completing_install = self._installing
        try:
            if completing_install:
                self._show_install_result(future)
            else:
                self._show_check_result(future)
        finally:
            if self._future is future:
                self._future = None
                self._installing = False
                self.action_enabled.emit(True)

    def _show_check_result(self, future: Future) -> None:
        try:
            result = future.result()
        except Exception as error:
            self._show_check_error(error)
            return

        current = result.get("current_version", "unknown")
        latest = result.get("latest_version", "-")
        comparison = result.get("comparison")
        if comparison == -1:
            message = f"Доступно обновление: {current} → {latest}."
        elif comparison == 1:
            message = f"Локальная версия новее GitHub: {current}"
        elif comparison == 0:
            message = f"У вас актуальная версия: {current}"
        else:
            message = f"Проверка завершена. Текущая: {current}, GitHub: {latest}"
        if not self._silent or comparison == -1:
            self.status_changed.emit(message)
        if self._silent:
            return
        if comparison != -1:
            QMessageBox.information(self._window, "Проверка обновлений", message)
            return
        if result.get("installer_available") is False:
            QMessageBox.information(
                self._window,
                "Проверка обновлений",
                f"{message}\n\nДля этой версии на GitHub пока нет установщика с контрольной суммой.",
            )
            return
        if not automatic_updates_supported():
            QMessageBox.information(
                self._window,
                "Проверка обновлений",
                f"{message}\n\nАвтоматическое обновление доступно в установленной Windows-версии.",
            )
            return

        confirmation = QMessageBox.question(
            self._window,
            "Установка обновления",
            f"{message}\n\nСкачать установщик с GitHub и запустить установку?",
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No,
            QMessageBox.StandardButton.No,
        )
        if confirmation == QMessageBox.StandardButton.Yes and self._executor is not None:
            self.status_changed.emit("Загрузка обновления")
            self._future = self._executor.submit(download_and_launch_latest_installer, expected_tag=latest)
            self._installing = True
            self._timer.start()

    def _show_check_error(self, error: Exception) -> None:
        if self._silent:
            return
        self.status_changed.emit("Не удалось проверить обновления")
        choice = show_app_choice(
            self._window,
            "Проверка обновлений",
            f"Не удалось проверить обновления: {error!s}",
            (("retry", "Повторить", "primary"), ("close", "Закрыть", "secondary")),
            icon=QMessageBox.Icon.Warning,
            default_key="close",
            cancel_key="close",
        )
        if choice == "retry":
            QTimer.singleShot(0, self, self.check)

    def _show_install_result(self, future: Future) -> None:
        try:
            installer_name = future.result()
        except Exception as error:
            QMessageBox.warning(self._window, "Обновление", f"Не удалось установить обновление: {error!s}")
            return
        QMessageBox.information(
            self._window,
            "Обновление",
            f"Установщик {installer_name} запущен. Программа будет закрыта для обновления.",
        )
        QTimer.singleShot(0, self, self._window.close)

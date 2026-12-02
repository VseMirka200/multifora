"""Установка и обновление Craft CLI из настроек Multifora."""

from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass, replace
from pathlib import Path
from queue import Empty, SimpleQueue
from threading import Event

from PySide6.QtCore import QSize, Qt, QTimer, QUrl
from PySide6.QtGui import QDesktopServices
from PySide6.QtWidgets import QFrame, QGridLayout, QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from app.infrastructure.assets import license_notice_path
from app.integrations.craft_bridge import bridge
from app.integrations.craft_install import ENGINE_NAMES, CraftError, EngineRelease, release_version
from app.integrations.craft_releases import ReleaseRateLimitError, fetch_latest_release, version_key
from app.ui.palette import standard_palette
from app.ui.ui_icons import ui_icon
from app.ui.ui_styles import ACTION_BUTTON_HEIGHT, MARGINS_NONE, PAGE_SECTION_SPACING, SPACE_SM
from app.ui.widgets.buttons import IconButton, setup_standard_action_button, setup_standard_secondary_button

_ENGINE_FORMATS = {
    "pdfcraft": "PDF",
    "wordcraft": "Документы",
    "deckcraft": "Презентации",
    "gridcraft": "Таблицы",
    "photocraft": "Изображения",
}


@dataclass(frozen=True)
class EngineStatus:
    path: Path | None = None
    version: str | None = None
    latest: EngineRelease | None = None
    error: str = ""
    rate_limited: bool = False


class CraftSettings(QWidget):
    def __init__(self, parent: QWidget | None = None):
        super().__init__(parent)
        self._executor = ThreadPoolExecutor(max_workers=1, thread_name_prefix="craft-settings")
        self._future: Future[dict[str, EngineStatus]] | None = None
        self._cancel = Event()
        self._messages: SimpleQueue[str] = SimpleQueue()
        self._timer = QTimer(self, interval=100)
        self._timer.timeout.connect(self._poll)
        self._states: dict[str, EngineStatus] = {}
        self._labels: dict[str, QLabel] = {}
        self._buttons: dict[str, QPushButton] = {}
        self._repository_links: dict[str, tuple[QLabel, QLabel]] = {}

        layout = QVBoxLayout(self)
        layout.setContentsMargins(*MARGINS_NONE)
        layout.setSpacing(PAGE_SECTION_SPACING)

        header = QHBoxLayout()
        header.setSpacing(PAGE_SECTION_SPACING)
        heading = QLabel("Установка и обновления")
        heading.setObjectName("settings_group_heading")
        heading.setWordWrap(True)
        header.addWidget(heading, 1)

        self.check_button = IconButton("Проверить обновления")
        setup_standard_secondary_button(self.check_button, expand=False, icon_name="updates")
        self.check_button.clicked.connect(lambda: self._start(check_online=True))
        header.addWidget(self.check_button)
        self.update_all_button = QPushButton("Обновить всё")
        setup_standard_secondary_button(self.update_all_button, expand=False)
        self.update_all_button.setEnabled(False)
        self.update_all_button.hide()
        self.update_all_button.clicked.connect(lambda: self._start(update_all=True))
        header.addWidget(self.update_all_button)
        layout.addLayout(header)
        layout.addWidget(self._divider())

        grid = QGridLayout()
        grid.setHorizontalSpacing(PAGE_SECTION_SPACING)
        grid.setVerticalSpacing(SPACE_SM)
        grid.setColumnStretch(0, 1)
        grid.setColumnStretch(1, 1)
        for column, heading_text in enumerate(("Движок", "Состояние", "Действие")):
            column_heading = QLabel(heading_text)
            column_heading.setObjectName("settings_description")
            grid.addWidget(column_heading, 0, column)
        layout.addLayout(grid)
        for index, (engine, name) in enumerate(ENGINE_NAMES.items()):
            row = index * 2 + 1
            title = QLabel()
            title.setObjectName("settings_option_label")
            title.setTextFormat(Qt.TextFormat.RichText)
            title.setTextInteractionFlags(
                Qt.TextInteractionFlag.LinksAccessibleByMouse | Qt.TextInteractionFlag.LinksAccessibleByKeyboard
            )
            title.setToolTip(f"Открыть репозиторий {name} на GitHub")
            title.linkActivated.connect(lambda url: QDesktopServices.openUrl(QUrl(url)))
            category = QLabel(_ENGINE_FORMATS[engine])
            category.setObjectName("settings_description")
            identity = QVBoxLayout()
            identity.setSpacing(0)
            identity.addWidget(title)
            identity.addWidget(category)
            icon = QLabel()
            icon.setAlignment(Qt.AlignmentFlag.AlignVCenter)
            engine_row = QHBoxLayout()
            engine_row.setSpacing(SPACE_SM)
            engine_row.addWidget(icon)
            engine_row.addLayout(identity, 1)
            self._repository_links[engine] = (title, icon)
            state = QLabel("—")
            state.setObjectName("settings_description")
            state.setTextFormat(Qt.TextFormat.PlainText)
            state.setWordWrap(True)
            button = QPushButton("Установить")
            setup_standard_secondary_button(button, expand=False)
            button.setEnabled(False)
            button.hide()
            button.clicked.connect(lambda _checked=False, key=engine: self._start(engine=key))
            grid.setRowMinimumHeight(row, ACTION_BUTTON_HEIGHT + 8)
            grid.addLayout(engine_row, row, 0)
            grid.addWidget(state, row, 1)
            grid.addWidget(button, row, 2, Qt.AlignmentFlag.AlignRight)
            if index < len(ENGINE_NAMES) - 1:
                grid.addWidget(self._divider(), row + 1, 0, 1, 3)
            self._labels[engine] = state
            self._buttons[engine] = button

        licenses = IconButton("Лицензии и авторство")
        setup_standard_action_button(licenses, variant="command", expand=False, icon_name="guide")
        licenses.clicked.connect(lambda: QDesktopServices.openUrl(QUrl.fromLocalFile(str(license_notice_path()))))
        layout.addWidget(licenses, 0, Qt.AlignmentFlag.AlignLeft)

        self.feedback = QLabel()
        self.feedback.setObjectName("settings_feedback")
        self.feedback.setWordWrap(True)
        self.feedback.setTextFormat(Qt.TextFormat.PlainText)
        self.feedback.hide()
        layout.addWidget(self.feedback)
        self.apply_theme("dark")

    def apply_theme(self, mode: str) -> None:
        accent = standard_palette(mode)["accent"]
        icon = ui_icon("document", f"{mode}-accent")
        for engine, (link, glyph) in self._repository_links.items():
            repository = f"https://github.com/storytold/{engine}"
            link.setText(f'<a href="{repository}" style="color: {accent}">{ENGINE_NAMES[engine]}</a>')
            glyph.setPixmap(icon.pixmap(QSize(18, 18), glyph.devicePixelRatioF()))

    @staticmethod
    def _divider() -> QFrame:
        line = QFrame()
        line.setObjectName("section_line")
        line.setFixedHeight(1)
        return line

    def _show_feedback(self, message: str) -> None:
        self.feedback.setText(message)
        self.feedback.setVisible(bool(message))

    def showEvent(self, event):
        super().showEvent(event)
        if not self._states and self._future is None:
            self._start()

    def update_at_startup(self) -> None:
        self._start(auto_update=True)

    def stop(self) -> None:
        self._cancel.set()
        self._timer.stop()
        self._executor.shutdown(wait=False, cancel_futures=True)

    def _checkpoint(self) -> None:
        if self._cancel.is_set():
            raise CraftError("Действие отменено.")

    def _inspect(
        self,
        engine: str,
        *,
        check_online: bool = False,
        install: EngineRelease | None = None,
        auto_update: bool = False,
    ) -> EngineStatus:
        self._checkpoint()
        path, version, latest = None, None, install
        try:
            path, version = bridge.inspect_installation(engine)
            auto_candidate = auto_update and path is not None and version is not None
            if install is None and (check_online or auto_candidate):
                latest = fetch_latest_release(engine)
                if auto_candidate and version is not None and latest is not None:
                    latest_version = release_version(engine, latest)
                    if latest_version is not None and version_key(latest_version) > version_key(version):
                        install = latest
            if install is not None:
                bridge.install_release(engine, install, checkpoint=self._checkpoint, status=self._messages.put)
                path, version = bridge.inspect_installation(engine)
        except (CraftError, OSError) as exc:
            return EngineStatus(path, version, latest, str(exc), rate_limited=isinstance(exc, ReleaseRateLimitError))
        return EngineStatus(path, version, latest)

    @staticmethod
    def _can_install(state: EngineStatus, latest: str | None) -> bool:
        return latest is not None and (state.version is None or version_key(latest) > version_key(state.version))

    def _available_updates(self) -> dict[str, EngineRelease]:
        return {
            engine: state.latest
            for engine, state in self._states.items()
            if state.path is not None
            and state.latest is not None
            and self._can_install(state, release_version(engine, state.latest))
        }

    def _start(
        self,
        *,
        check_online: bool = False,
        engine: str | None = None,
        update_all: bool = False,
        auto_update: bool = False,
    ) -> None:
        if self._future is not None or self._cancel.is_set():
            return
        if update_all:
            updates = self._available_updates()
            if not updates:
                return
        self.check_button.setEnabled(False)
        self.update_all_button.setEnabled(False)
        for button in self._buttons.values():
            button.setEnabled(False)
        if update_all:
            self._show_feedback("Подготовка обновлений…")
            self._future = self._executor.submit(
                lambda: {key: self._inspect(key, install=release) for key, release in updates.items()}
            )
        elif engine is None:
            if auto_update:
                self._show_feedback("Автоматическое обновление движков…")
            else:
                self._show_feedback("Проверка выпусков на GitHub…" if check_online else "Проверка установок…")
            self._future = self._executor.submit(
                lambda: {
                    key: self._inspect(key, check_online=check_online, auto_update=auto_update) for key in ENGINE_NAMES
                }
            )
        else:
            self._show_feedback(f"Подготовка {ENGINE_NAMES[engine]}…")
            release = self._states[engine].latest
            self._future = self._executor.submit(lambda: {engine: self._inspect(engine, install=release)})
        self._timer.start()

    def _poll(self) -> None:
        try:
            while True:
                self._show_feedback(self._messages.get_nowait())
        except Empty:
            pass
        if self._future is None or not self._future.done():
            return
        self._timer.stop()
        try:
            states = self._future.result()
        except Exception as error:
            self._show_feedback(str(error))
        else:
            for engine, state in states.items():
                previous = self._states.get(engine)
                if state.rate_limited and previous is not None:
                    state = replace(state, latest=previous.latest)
                self._states[engine] = state
            messages = []
            for engine, state in self._states.items():
                if state.rate_limited:
                    messages.append(state.error)
                elif state.error:
                    messages.append(f"{ENGINE_NAMES[engine]}: {state.error.removeprefix(f'{engine}: ')}")
            self._show_feedback("\n".join(dict.fromkeys(messages)))
        finally:
            self._future = None
            self.check_button.setEnabled(True)
            self._render_states()

    def _render_states(self) -> None:
        has_updates = bool(self._available_updates())
        self.update_all_button.setEnabled(has_updates)
        self.update_all_button.setVisible(has_updates)
        for engine, state in self._states.items():
            latest = release_version(engine, state.latest) if state.latest else None
            can_install = self._can_install(state, latest)
            if state.version:
                label = state.version
                if latest and not can_install and not state.rate_limited:
                    label += " · актуальна"
            else:
                label = "Не установлен" if state.path is None else "Установлен · версия неизвестна"
            if can_install:
                label += f" · доступна {latest}"
            self._labels[engine].setText(label)
            self._labels[engine].setToolTip(str(state.path) if state.path else "")
            appearance = "warning" if can_install or state.path is None else "success"
            state_label = self._labels[engine]
            state_label.setProperty("engineState", appearance)
            state_label.style().unpolish(state_label)
            state_label.style().polish(state_label)
            button = self._buttons[engine]
            button.setText("Обновить" if state.path else "Установить")
            button.setAccessibleName(f"{button.text()} {ENGINE_NAMES[engine]}")
            button.setEnabled(can_install)
            button.setVisible(can_install)

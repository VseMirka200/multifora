from collections.abc import Callable, Iterable

from PySide6.QtGui import QAction, QIcon, QKeySequence
from PySide6.QtWidgets import QGridLayout, QLineEdit
from shiboken6 import isValid

from app.domain.conversion_formats import FORMAT_EXTENSIONS
from app.domain.craft_routes import COMPRESSION_EXTENSIONS, MERGE_EXTENSIONS
from app.infrastructure.app_data import _log_ignored_error
from app.ui.qt_utils import signals_blocked
from app.ui.ui_styles import (
    MARGINS_NONE,
    PAGE_SECTION_SPACING,
    SPACE_SM,
)
from app.ui.widgets.buttons import FilterToolButton, IconButton, setup_standard_secondary_button
from app.ui.widgets.fields import setup_standard_header_dropdown, setup_standard_line_input
from app.ui.widgets.menus import ScrollableFilterMenu, sync_standard_menu_width


class QueueFiltersMixin:
    """Меню и состояние фильтров очереди файлов."""

    @staticmethod
    def _set_header_menu_open_state(button, is_open: bool) -> None:
        try:
            button.setProperty("menuOpen", bool(is_open))
            button.style().unpolish(button)
            button.style().polish(button)
            button.update()
        except RuntimeError as error:
            _log_ignored_error("MultiforaMainWindow._set_header_menu_open_state", error)

    def _bind_header_menu_state(self, button, menu) -> None:
        menu.aboutToShow.connect(lambda: self._set_header_menu_open_state(button, True))
        menu.aboutToHide.connect(lambda: self._set_header_menu_open_state(button, False))

    @staticmethod
    def _set_filter_actions_checked(menu: ScrollableFilterMenu, actions: dict[str, QAction], checked: bool) -> None:
        for action in actions.values():
            with signals_blocked(action):
                action.setChecked(checked)
        menu.sync_filter_items()

    def _add_filter_selection_actions(
        self,
        menu: ScrollableFilterMenu,
        actions: dict[str, QAction],
        changed: Callable[[bool], None],
    ) -> tuple[QAction, QAction]:
        def set_all(checked: bool) -> None:
            self._set_filter_actions_checked(menu, actions, checked)
            changed(False)

        controls = []
        for label, icon, checked in (
            ("Снять все отметки", "clear-selection", False),
            ("Вернуть все отметки", "select-all", True),
        ):
            action = QAction(label, menu)
            action.setProperty("keepOpen", True)
            action.setProperty("menuIconName", icon)
            action.triggered.connect(lambda _checked=False, value=checked: set_all(value))
            menu.addAction(action)
            controls.append(action)
        menu.addSeparator()
        return controls[0], controls[1]

    def _create_queue_filter(
        self,
        object_name: str,
        title: str,
        options: Iterable[tuple[str, str]],
        changed: Callable[[bool], None],
    ) -> tuple[FilterToolButton, ScrollableFilterMenu, dict[str, QAction], QAction, QAction]:
        button = FilterToolButton()
        button.setObjectName(object_name)
        setup_standard_header_dropdown(button)
        menu = ScrollableFilterMenu(button, title=title)
        menu.setObjectName("header_dropdown_popup")
        menu.setProperty("preferredPopupWidth", 252)
        actions: dict[str, QAction] = {}
        clear, select_all = self._add_filter_selection_actions(menu, actions, changed)
        for label, value in options:
            action = QAction(label, menu)
            action.setCheckable(True)
            action.setChecked(True)
            action.toggled.connect(changed)
            menu.add_filter_action(action)
            actions[value] = action

        button.setMenu(menu)
        menu.aboutToShow.connect(lambda: sync_standard_menu_width(menu, button))
        self._bind_header_menu_state(button, menu)
        return button, menu, actions, clear, select_all

    def _create_extension_filter(self) -> None:
        extensions = MERGE_EXTENSIONS.union(*FORMAT_EXTENSIONS.values(), *COMPRESSION_EXTENSIONS.values())
        options = (
            *((extension[1:].upper(), extension) for extension in sorted(extensions)),
            ("Папки", "__folder__"),
            ("Другое", "__otherext__"),
        )
        (
            self.btn_ext_filter,
            self._ext_filter_menu,
            self._ext_filter_actions,
            self._clear_ext_filter_action,
            self._select_all_ext_filter_action,
        ) = self._create_queue_filter("header_cell_tl", "Расширения", options, self.on_extension_filter_changed)
        self._update_ext_filter_button_text()

    def _create_type_filter(self) -> None:
        options = (
            ("Документы", "document"),
            ("Презентации", "presentation"),
            ("Таблицы", "spreadsheet"),
            ("Изображения", "image"),
            ("Архивы", "archive"),
            ("Папки", "folder"),
            ("Другое", "other"),
        )
        (
            self.btn_type_filter,
            self._type_filter_menu,
            self._type_filter_actions,
            self._clear_type_filter_action,
            self._select_all_type_filter_action,
        ) = self._create_queue_filter("header_cell_tr", "Типы файлов", options, self.on_file_type_filter_changed)
        self._update_type_filter_button_text()

    def _create_list_header(self) -> QGridLayout:
        """Создаёт поиск и фильтры списка файлов без отдельного поля сортировки."""
        list_header = QGridLayout()
        self._list_header_layout = list_header
        list_header.setContentsMargins(*MARGINS_NONE)
        list_header.setHorizontalSpacing(PAGE_SECTION_SPACING)
        list_header.setVerticalSpacing(SPACE_SM)

        self._create_extension_filter()
        self._create_type_filter()

        self.input_search = QLineEdit()
        self.input_search.setObjectName("header_cell_br")
        self.input_search.setPlaceholderText("Поиск по имени")
        self.input_search.setClearButtonEnabled(True)
        self.search_icon_action = self.input_search.addAction(QIcon(), QLineEdit.ActionPosition.LeadingPosition)
        setup_standard_line_input(self.input_search)
        self.input_search.setMinimumWidth(0)
        self.input_search.textChanged.connect(self.on_search_text_changed)

        for column, (attribute, label, icon, callback) in enumerate(
            (
                ("btn_queue_add_files", "Добавить файлы", "add-file", self.select_files),
                ("btn_queue_add_folder", "Добавить папку", "add-folder", self.select_folder),
                (
                    "btn_queue_remove",
                    "Убрать",
                    "remove",
                    lambda: self.remove_selected_files_from_list(items=self._queue_removal_items()),
                ),
            )
        ):
            button = IconButton(label)
            button.setProperty("buttonIconName", icon)
            setup_standard_secondary_button(button, expand=False)
            button.clicked.connect(callback)
            setattr(self, attribute, button)
            list_header.addWidget(button, 0, column)
        self.btn_queue_remove.setEnabled(False)
        self.btn_queue_reset = IconButton()
        self.btn_queue_reset.setProperty("buttonIconName", "reset-filters")
        self.btn_queue_reset.setToolTip("Сбросить фильтры")
        self.btn_queue_reset.setAccessibleName("Сбросить фильтры")
        setup_standard_secondary_button(self.btn_queue_reset, expand=False)
        self.btn_queue_reset.setFixedSize(self.btn_ext_filter.height(), self.btn_ext_filter.height())
        self.btn_queue_reset.setEnabled(False)
        self.btn_queue_reset.clicked.connect(self._reset_queue_filters)
        list_header.addWidget(self.input_search, 0, 3)
        list_header.addWidget(self.btn_ext_filter, 0, 4)
        list_header.addWidget(self.btn_type_filter, 0, 5)
        list_header.addWidget(self.btn_queue_reset, 0, 6)
        self.input_search.setAccessibleName("Поиск по имени файла")
        self.input_search.setToolTip("Поиск по имени файла (Ctrl+F)")
        self.btn_ext_filter.setAccessibleName("Фильтр по расширениям")
        self.btn_type_filter.setAccessibleName("Фильтр по типам")
        for label, shortcut, callback in (
            ("Добавить файлы…", QKeySequence.StandardKey.Open, self.select_files),
            ("Добавить папку…", QKeySequence("Ctrl+Shift+O"), self.select_folder),
        ):
            action = QAction(label, self)
            action.setShortcut(shortcut)
            action.triggered.connect(callback)
            self.addAction(action)
        find_action = QAction("Поиск", self)
        find_action.setShortcut(QKeySequence.StandardKey.Find)
        find_action.triggered.connect(self.input_search.setFocus)
        self.addAction(find_action)
        list_header.setColumnStretch(3, 1)
        return list_header

    def _update_type_filter_button_text(self):
        if not hasattr(self, "_type_filter_actions") or not self._type_filter_actions:
            return
        total = len(self._type_filter_actions)
        checked = sum(1 for a in self._type_filter_actions.values() if a.isChecked())
        if hasattr(self, "_clear_type_filter_action"):
            self._clear_type_filter_action.setEnabled(checked > 0)
        if hasattr(self, "_select_all_type_filter_action"):
            self._select_all_type_filter_action.setEnabled(checked < total)
        if checked == total:
            self.btn_type_filter.setText("Все типы")
        else:
            self.btn_type_filter.setText(f"Типы: {checked}")

    def _update_ext_filter_button_text(self):
        if not hasattr(self, "_ext_filter_actions") or not self._ext_filter_actions:
            return
        total = len(self._ext_filter_actions)
        checked = sum(1 for a in self._ext_filter_actions.values() if a.isChecked())
        if hasattr(self, "_clear_ext_filter_action"):
            self._clear_ext_filter_action.setEnabled(checked > 0)
        if hasattr(self, "_select_all_ext_filter_action"):
            self._select_all_ext_filter_action.setEnabled(checked < total)
        if checked == total:
            self.btn_ext_filter.setText("Расширения")
        else:
            self.btn_ext_filter.setText(f"Расширения: {checked}")

    def _reset_queue_filters(self) -> None:
        with signals_blocked(self.input_search):
            self.input_search.clear()
        for menu, actions, update in (
            (self._ext_filter_menu, self._ext_filter_actions, self._update_ext_filter_button_text),
            (self._type_filter_menu, self._type_filter_actions, self._update_type_filter_button_text),
        ):
            self._set_filter_actions_checked(menu, actions, True)
            update()
        self.update_file_list()
        self.input_search.setFocus()

    def _schedule_filter_button_refresh(self):
        timer = getattr(self, "_filter_button_timer", None)
        if timer is not None and isValid(timer):
            timer.start(0)

    def _refresh_filter_button(self):
        self.btn_queue_reset.setEnabled(self._is_any_filter_active())

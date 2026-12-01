from PySide6.QtCore import Qt
from PySide6.QtGui import QAction, QIcon, QKeySequence
from PySide6.QtWidgets import (
    QGridLayout,
    QLabel,
    QLineEdit,
)
from shiboken6 import isValid

from app.infrastructure.app_data import _log_ignored_error
from app.ui.conversion_formats import (
    KNOWN_FILE_EXTENSIONS,
)
from app.ui.qt_utils import signals_blocked
from app.ui.ui_styles import (
    MARGINS_NONE,
    PAGE_SECTION_SPACING,
    SPACE_SM,
)
from app.ui.widgets.buttons import FilterToolButton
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
    def _set_filter_actions_checked(menu, actions: dict, checked: bool, changed_callback) -> None:
        for action in actions.values():
            with signals_blocked(action):
                action.setChecked(checked)
        if callable(getattr(menu, "sync_filter_items", None)):
            menu.sync_filter_items()
        changed_callback(False)

    def _add_filter_selection_actions(self, menu, actions: dict, changed_callback):
        clear_action = QAction("Снять все отметки", menu)
        clear_action.setProperty("keepOpen", True)
        clear_action.setProperty("menuIconName", "clear-selection")
        clear_action.triggered.connect(
            lambda _checked=False: self._set_filter_actions_checked(
                menu,
                actions,
                False,
                changed_callback,
            )
        )
        menu.addAction(clear_action)

        select_all_action = QAction("Вернуть все отметки", menu)
        select_all_action.setProperty("keepOpen", True)
        select_all_action.setProperty("menuIconName", "select-all")
        select_all_action.triggered.connect(
            lambda _checked=False: self._set_filter_actions_checked(
                menu,
                actions,
                True,
                changed_callback,
            )
        )
        menu.addAction(select_all_action)
        menu.addSeparator()
        return clear_action, select_all_action

    def _create_extension_filter(self) -> None:
        self._list_header_ext_label = QLabel("Расширения:")
        self._list_header_ext_label.setAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
        self._list_header_ext_label.setFixedWidth(90)
        self._list_header_ext_label.setVisible(False)

        self.btn_ext_filter = FilterToolButton()
        self.btn_ext_filter.setObjectName("header_cell_tl")
        setup_standard_header_dropdown(self.btn_ext_filter)
        self._ext_filter_menu = ScrollableFilterMenu(self.btn_ext_filter)
        self._ext_filter_menu.setObjectName("header_dropdown_popup")
        self._ext_filter_actions = {}
        (
            self._clear_ext_filter_action,
            self._select_all_ext_filter_action,
        ) = self._add_filter_selection_actions(
            self._ext_filter_menu,
            self._ext_filter_actions,
            self.on_extension_filter_changed,
        )

        options = (
            *((extension[1:].upper(), extension) for extension in sorted(KNOWN_FILE_EXTENSIONS)),
            ("Папки", "__folder__"),
            ("Другое", "__otherext__"),
        )
        for label, value in options:
            action = QAction(label, self._ext_filter_menu)
            action.setCheckable(True)
            action.setChecked(True)
            action.toggled.connect(self.on_extension_filter_changed)
            self._ext_filter_menu.add_filter_action(action)
            self._ext_filter_actions[value] = action

        self.btn_ext_filter.setMenu(self._ext_filter_menu)
        self._ext_filter_menu.aboutToShow.connect(
            lambda: sync_standard_menu_width(
                self._ext_filter_menu,
                self.btn_ext_filter,
            )
        )
        self._bind_header_menu_state(self.btn_ext_filter, self._ext_filter_menu)
        self._update_ext_filter_button_text()

    def _create_type_filter(self) -> None:
        self._list_header_type_label = QLabel("Тип:")
        self._list_header_type_label.setAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
        self._list_header_type_label.setFixedWidth(90)
        self._list_header_type_label.setVisible(False)

        self.btn_type_filter = FilterToolButton()
        self.btn_type_filter.setObjectName("header_cell_tr")
        setup_standard_header_dropdown(self.btn_type_filter)
        self._type_filter_menu = ScrollableFilterMenu(self.btn_type_filter)
        self._type_filter_menu.setObjectName("header_dropdown_popup")
        self._type_filter_actions = {}
        (
            self._clear_type_filter_action,
            self._select_all_type_filter_action,
        ) = self._add_filter_selection_actions(
            self._type_filter_menu,
            self._type_filter_actions,
            self.on_file_type_filter_changed,
        )

        options = (
            ("Документы", "document"),
            ("Презентации", "presentation"),
            ("Таблицы", "spreadsheet"),
            ("Изображения", "image"),
            ("Архивы", "archive"),
            ("Папки", "folder"),
            ("Другое", "other"),
        )
        for label, value in options:
            action = QAction(label, self._type_filter_menu)
            action.setCheckable(True)
            action.setChecked(True)
            action.toggled.connect(self.on_file_type_filter_changed)
            self._type_filter_menu.add_filter_action(action)
            self._type_filter_actions[value] = action

        self.btn_type_filter.setMenu(self._type_filter_menu)
        self._type_filter_menu.aboutToShow.connect(
            lambda: sync_standard_menu_width(
                self._type_filter_menu,
                self.btn_type_filter,
            )
        )
        self._bind_header_menu_state(self.btn_type_filter, self._type_filter_menu)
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

        self._list_header_search_label = QLabel("Поиск:")
        self._list_header_search_label.setAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
        self._list_header_search_label.setFixedWidth(90)
        self._list_header_search_label.setVisible(False)
        self.input_search = QLineEdit()
        self.input_search.setObjectName("header_cell_br")
        self.input_search.setPlaceholderText("Поиск")
        self.input_search.setClearButtonEnabled(True)
        self.search_icon_action = self.input_search.addAction(QIcon(), QLineEdit.ActionPosition.LeadingPosition)
        setup_standard_line_input(self.input_search)
        self.input_search.setMinimumWidth(0)
        self.input_search.textChanged.connect(self.on_search_text_changed)

        list_header.addWidget(self.btn_ext_filter, 0, 0)
        list_header.addWidget(self.btn_type_filter, 0, 1)
        list_header.addWidget(self.input_search, 0, 2)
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
        list_header.setColumnStretch(0, 0)
        list_header.setColumnStretch(1, 0)
        list_header.setColumnStretch(2, 1)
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

    def _reset_queue_filters(self):
        with signals_blocked(self.input_search):
            self.input_search.clear()
        for menu, actions, update in (
            (self._ext_filter_menu, self._ext_filter_actions, self._update_ext_filter_button_text),
            (self._type_filter_menu, self._type_filter_actions, self._update_type_filter_button_text),
        ):
            self._set_filter_actions_checked(menu, actions, True, lambda _checked, callback=update: callback())
        self.update_file_list()
        self.input_search.setFocus()

    def _schedule_filter_button_refresh(self):
        timer = getattr(self, "_filter_button_timer", None)
        if timer is not None and isValid(timer):
            timer.start(0)

    def _refresh_filter_button(self):
        visible = self.list_files.model().rowCount()
        self.btn_clear_active_filters.setVisible(bool(visible) and self._is_any_filter_active())

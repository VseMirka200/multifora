from collections.abc import Callable

from PySide6.QtCore import Qt, QUrl
from PySide6.QtGui import QDesktopServices, QIcon
from PySide6.QtWidgets import (
    QApplication,
    QButtonGroup,
    QCheckBox,
    QDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QScrollArea,
    QSizePolicy,
    QStackedWidget,
    QVBoxLayout,
    QWidget,
)

from app.config.app_identity import APP_DISPLAY_NAME, APP_VERSION, DOCUMENTATION_URL, REPO_PAGE
from app.infrastructure.app_data import _log_ignored_error
from app.infrastructure.app_icons import _get_app_icon_qt_path
from app.infrastructure.assets import asset_path, license_notice_path
from app.ui.settings.engines import CraftSettings
from app.ui.settings.switch import SettingsSwitch
from app.ui.theme.control_styles import (
    DIALOG_MARGINS,
    MAIN_BUTTON_HEIGHT,
    MARGINS_NONE,
    PAGE_CONTENT_MARGINS,
    PAGE_SECTION_SPACING,
    SETTINGS_ACTION_BUTTON_MIN_WIDTH,
    SETTINGS_PANEL_MARGINS,
    SPACE_LG,
    SPACE_NONE,
    SPACE_SM,
)
from app.ui.widgets.buttons import setup_standard_secondary_button
from app.ui.widgets.dialogs import set_dialog_button_shortcut, setup_standard_dialog
from app.ui.widgets.fields import ChoiceButtons, setup_clickable_checkbox_label


class SettingsPanelMixin:
    def _create_settings_control_row(self, title: str, control: QWidget, detail: str = "") -> QWidget:
        row = QWidget()
        row.setObjectName("settings_row")
        layout = QHBoxLayout(row)
        layout.setContentsMargins(0, SPACE_SM, 0, SPACE_SM)
        layout.setSpacing(PAGE_SECTION_SPACING)

        label = QLabel(title)
        label.setObjectName("settings_option_label")
        label.setWordWrap(True)
        label.setBuddy(control)
        if isinstance(control, QCheckBox):
            setup_clickable_checkbox_label(label, control)
        if isinstance(control, QPushButton):
            control.setAccessibleDescription(f"{title}. {detail}" if detail else title)
        else:
            control.setAccessibleName(title)
            control.setAccessibleDescription(detail)

        text = QVBoxLayout()
        text.setSpacing(SPACE_SM)
        text.addWidget(label)
        if detail:
            description = QLabel(detail)
            description.setObjectName("settings_description")
            description.setWordWrap(True)
            text.addWidget(description)
        layout.addLayout(text, 1)
        layout.addWidget(control, 0, Qt.AlignmentFlag.AlignVCenter)
        return row

    def _create_settings_checkbox_row(self, title: str, detail: str = "") -> tuple[QWidget, SettingsSwitch]:
        checkbox = SettingsSwitch()
        checkbox.stateChanged.connect(lambda _state: self._schedule_settings_save(notify=True))
        return self._create_settings_control_row(title, checkbox, detail), checkbox

    def _create_windows_action_row(
        self,
        title: str,
        button_text: str,
        action: Callable[[], None],
        detail: str = "",
    ) -> tuple[QWidget, QPushButton]:
        button = QPushButton(button_text)
        setup_standard_secondary_button(button, expand=False)
        button.setMinimumWidth(SETTINGS_ACTION_BUTTON_MIN_WIDTH)
        button.clicked.connect(action)
        return self._create_settings_control_row(title, button, detail), button

    def _create_settings_page_card(self) -> tuple[QWidget, QVBoxLayout]:
        page = QWidget()
        page.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        page_layout = QVBoxLayout(page)
        page_layout.setContentsMargins(*MARGINS_NONE)
        page_layout.setSpacing(SPACE_NONE)
        page_layout.setAlignment(Qt.AlignmentFlag.AlignTop)

        scroll = QScrollArea()
        scroll.setObjectName("settings_page_scroll")
        scroll.setWidgetResizable(True)
        scroll.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        scroll.setFrameShape(QFrame.Shape.NoFrame)
        scroll.setLayoutDirection(Qt.LayoutDirection.LeftToRight)
        scroll.setContentsMargins(*MARGINS_NONE)
        scroll.setViewportMargins(0, 0, 0, 0)
        page_layout.addWidget(scroll, 1)

        content = QWidget()
        content.setObjectName("settings_page_content")
        content.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        content_layout = QVBoxLayout(content)
        content_layout.setContentsMargins(*MARGINS_NONE)
        content_layout.setSpacing(SPACE_NONE)
        content_layout.setAlignment(Qt.AlignmentFlag.AlignTop)

        card = QFrame()
        card.setObjectName("settings_card")
        card.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        card_layout = QVBoxLayout(card)
        card_layout.setContentsMargins(*MARGINS_NONE)
        card_layout.setSpacing(SPACE_NONE)
        card_layout.setAlignment(Qt.AlignmentFlag.AlignTop)

        content_layout.addWidget(card, 1)
        scroll.setWidget(content)
        return page, card_layout

    def _add_help_page(self, *, compact: bool = False) -> QVBoxLayout:
        if compact:
            # Небольшая страница «О программе»: без растягиваемой прокрутки,
            # карточка имеет только необходимую содержимому высоту.
            page = QWidget()
            page_layout = QVBoxLayout(page)
            page_layout.setContentsMargins(*MARGINS_NONE)
            page_layout.setSpacing(SPACE_NONE)
            page_layout.setAlignment(Qt.AlignmentFlag.AlignTop)
            card = QFrame(page)
            card.setObjectName("settings_card")
            card.setSizePolicy(QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Maximum)
            card_layout = QVBoxLayout(card)
            card_layout.setContentsMargins(*MARGINS_NONE)
            card_layout.setSpacing(SPACE_SM)
            page_layout.addWidget(card, 0, Qt.AlignmentFlag.AlignTop)
            self.help_stack.addWidget(page)
            return card_layout
        page, card_layout = self._create_settings_page_card()
        self.help_stack.addWidget(page)
        return card_layout

    def _ensure_settings_panel_widget(self):
        if not hasattr(self, "settings_panel_widget") or self.settings_panel_widget is None:
            self.settings_panel_widget = self.create_settings_tab()

        host = getattr(self, "settings_panel_host", None)
        if host is not None:
            host_layout = host.layout()
            if host_layout is not None and host_layout.indexOf(self.settings_panel_widget) < 0:
                self.settings_panel_widget.setParent(None)
                host_layout.addWidget(self.settings_panel_widget)
        return self.settings_panel_widget

    def _ensure_help_panel_widget(self):
        if not hasattr(self, "help_panel_widget") or self.help_panel_widget is None:
            self.help_panel_widget = self.create_help_tab()

        host = getattr(self, "settings_panel_host", None)
        if host is not None:
            host_layout = host.layout()
            if host_layout is not None and host_layout.indexOf(self.help_panel_widget) < 0:
                self.help_panel_widget.setParent(None)
                host_layout.addWidget(self.help_panel_widget)
        return self.help_panel_widget

    def _show_header_panel(self, panel: QWidget) -> None:
        for widget_name in ("settings_panel_widget", "help_panel_widget", "support_page"):
            widget = getattr(self, widget_name, None)
            if widget is not None:
                widget.setVisible(widget is panel)

        host = getattr(self, "settings_panel_host", None)
        if host is not None:
            host.setVisible(True)
            host.adjustSize()
            host.updateGeometry()
        self.queue_panel.hide()
        self.ribbon_panel.hide()

        tab_bar = getattr(self, "operations_tab_bar", None)
        if tab_bar is not None:
            self._apply_operations_tab_bar_theme()

    def show_settings_modal(self):
        """Показывает панель настроек поверх рабочей области."""
        settings_widget = self._ensure_settings_panel_widget()
        self.update_context_menu_button()
        self._show_header_panel(settings_widget)

        if callable(getattr(self, "attach_action_logging", None)):
            self.attach_action_logging(settings_widget)

        self.log_event("Открыта панель настроек")

    def show_help_modal(self):
        """Компактные окна справки с фиксированной геометрией.

        Окно «О программе» занимает столько места, сколько нужно его содержимому.
        """
        help_widget = self._ensure_help_panel_widget()
        self.help_stack.setCurrentIndex(0)
        if callable(getattr(self, "attach_action_logging", None)):
            self.attach_action_logging(help_widget)

        title = "О программе"
        dialog = QDialog(self)
        setup_standard_dialog(dialog, title=title)
        dialog.setWindowFlag(Qt.WindowType.MSWindowsFixedSizeDialogHint, True)
        dialog.setWindowFlag(Qt.WindowType.WindowMaximizeButtonHint, False)
        dialog.setSizeGripEnabled(False)

        layout = QVBoxLayout(dialog)
        layout.setContentsMargins(*DIALOG_MARGINS)
        layout.setSpacing(SPACE_LG)
        host = getattr(self, "settings_panel_host", None)
        host_layout = host.layout() if host is not None else None
        if host_layout is not None:
            host_layout.removeWidget(help_widget)
        help_widget.setParent(dialog)
        help_widget.setVisible(True)
        layout.addWidget(help_widget)

        # Ограничиваем размеры экраном: окно нельзя растянуть за заголовок.
        screen = dialog.screen() or QApplication.primaryScreen()
        screen_size = screen.availableGeometry() if screen else None
        requested_width, requested_height = (510, 330)
        width = min(requested_width, screen_size.width() - 32) if screen_size else requested_width
        height = min(requested_height, screen_size.height() - 48) if screen_size else requested_height
        dialog.setFixedSize(max(320, width), max(280, height))

        self.log_event(f"Открыт раздел справки: {title}")
        try:
            return dialog.exec()
        finally:
            layout.removeWidget(help_widget)
            help_widget.setParent(None)
            help_widget.setVisible(False)
            if host_layout is not None:
                host_layout.addWidget(help_widget)
            dialog.deleteLater()

    def hide_settings_panel(self):
        tab_bar = getattr(self, "operations_tab_bar", None)
        if tab_bar is not None:
            self._apply_operations_tab_bar_theme()
        host = getattr(self, "settings_panel_host", None)
        was_open = host is not None and not host.isHidden()
        if host is not None:
            host.setVisible(False)
        if was_open:
            self.queue_panel.show()
            if tab_bar.currentIndex() in (self._settings_tab_index, self._help_tab_index):
                tab_bar.setCurrentIndex(self.operations_stack.currentIndex())
        self._sync_ribbon_visibility()

    def _ensure_about_help_page(self):
        """Показывает сведения о Мультифоре, версии и лицензии."""
        if hasattr(self, "_about_help_row"):
            return
        self._about_help_row = self.help_stack.count()
        layout = self._add_help_page(compact=True)
        layout.setSpacing(SPACE_LG)
        layout.setAlignment(Qt.AlignmentFlag.AlignTop)

        about_header = QWidget()
        about_header.setObjectName("about_header")
        about_header_layout = QVBoxLayout(about_header)
        about_header_layout.setContentsMargins(0, SPACE_SM, 0, SPACE_SM)
        about_header_layout.setSpacing(SPACE_SM)
        about_header_layout.setAlignment(Qt.AlignmentFlag.AlignHCenter)

        self.about_icon_label = QLabel()
        self.about_icon_label.setPixmap(QIcon(_get_app_icon_qt_path() or "").pixmap(52, 52))
        self.about_icon_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        about_header_layout.addWidget(self.about_icon_label, 0, Qt.AlignmentFlag.AlignHCenter)

        self.about_title_label = QLabel(APP_DISPLAY_NAME)
        self.about_title_label.setObjectName("about_title")
        self.about_title_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        about_header_layout.addWidget(self.about_title_label, 0, Qt.AlignmentFlag.AlignHCenter)

        self.about_version_label = QLabel(f"Версия: {APP_VERSION}")
        self.about_version_label.setProperty("aboutVersionBadge", True)
        self.about_version_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.about_version_label.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        about_header_layout.addWidget(self.about_version_label, 0, Qt.AlignmentFlag.AlignHCenter)
        layout.addWidget(about_header)

        description = QLabel(
            "Мультифора — приложение с открытым исходным кодом для "
            "пакетной обработки документов и изображений в Windows."
        )
        description.setWordWrap(True)
        description.setAlignment(Qt.AlignmentFlag.AlignCenter)
        description.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        layout.addWidget(description)

        separator = QFrame()
        separator.setFrameShape(QFrame.Shape.HLine)
        separator.setFrameShadow(QFrame.Shadow.Plain)
        layout.addWidget(separator)

        capabilities = QLabel("Пакетное переименование · Конвертация · Объединение PDF/DOCX · Сжатие изображений и PDF")
        capabilities.setWordWrap(True)
        capabilities.setAlignment(Qt.AlignmentFlag.AlignCenter)
        capabilities.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        layout.addWidget(capabilities)

        credits = QLabel(
            "Конвертация, объединение и сжатие используют CLI, разработанные командой ArtCraft. "
            '<a href="licenses">Лицензии и авторство</a>'
        )
        credits.setTextFormat(Qt.TextFormat.RichText)
        credits.setTextInteractionFlags(Qt.TextInteractionFlag.TextBrowserInteraction)
        credits.setAlignment(Qt.AlignmentFlag.AlignCenter)
        credits.setWordWrap(True)
        credits.linkActivated.connect(
            lambda _: QDesktopServices.openUrl(QUrl.fromLocalFile(str(license_notice_path())))
        )
        layout.addWidget(credits)

        links = QHBoxLayout()
        self.about_github_button = QPushButton("GitHub")
        self.about_github_button.clicked.connect(lambda: QDesktopServices.openUrl(QUrl(REPO_PAGE)))
        self.about_guide_button = QPushButton("Документация")
        self.about_guide_button.clicked.connect(lambda: QDesktopServices.openUrl(QUrl(DOCUMENTATION_URL)))
        copy_version = QPushButton("Скопировать версию")
        copy_version.clicked.connect(lambda: QApplication.clipboard().setText(f"{APP_DISPLAY_NAME} {APP_VERSION}"))
        for button, key in ((self.about_github_button, "G"), (self.about_guide_button, "D"), (copy_version, "C")):
            set_dialog_button_shortcut(button, key)
            setup_standard_secondary_button(button)
            links.addWidget(button, 1)
        layout.addLayout(links)

    @staticmethod
    def _add_settings_separator(layout):
        line = QFrame()
        line.setObjectName("section_line")
        line.setFixedHeight(1)
        layout.addWidget(line)

    def _add_settings_section(self, page: QVBoxLayout, title: str = "") -> QVBoxLayout:
        section = QFrame()
        section.setObjectName("settings_section")
        layout = QVBoxLayout(section)
        layout.setContentsMargins(*PAGE_CONTENT_MARGINS)
        layout.setSpacing(SPACE_SM)
        if title:
            heading = QLabel(title)
            heading.setObjectName("settings_group_heading")
            layout.addWidget(heading)
        page.addWidget(section)
        return layout

    def _add_settings_page(self, title: str) -> QVBoxLayout:
        scroll = QScrollArea()
        scroll.setObjectName("settings_page_scroll")
        scroll.setAccessibleName(title)
        scroll.setWidgetResizable(True)
        scroll.setFrameShape(QFrame.Shape.NoFrame)
        scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        content = QWidget()
        content.setObjectName("settings_page_content")
        layout = QVBoxLayout(content)
        layout.setContentsMargins(0, 0, SPACE_LG, 0)
        layout.setSpacing(PAGE_SECTION_SPACING)
        scroll.setWidget(content)
        self.settings_pages.addWidget(scroll)
        return layout

    def create_settings_tab(self) -> QWidget:
        """Группирует настройки по разделам с отдельной прокруткой для каждого."""
        tab = QWidget()
        root_layout = QHBoxLayout(tab)
        root_layout.setContentsMargins(*MARGINS_NONE)
        root_layout.setSpacing(PAGE_CONTENT_MARGINS[0])

        self.settings_nav = QWidget()
        self.settings_nav.setObjectName("settings_nav")
        self.settings_nav.setAccessibleName("Разделы настроек")
        self.settings_nav.setFixedWidth(184)
        navigation = QVBoxLayout(self.settings_nav)
        navigation.setContentsMargins(SPACE_LG, SPACE_LG, SPACE_LG, SPACE_LG)
        navigation.setSpacing(SPACE_SM)
        group = QButtonGroup(self.settings_nav)
        root_layout.addWidget(self.settings_nav)

        self.settings_pages = QStackedWidget()
        root_layout.addWidget(self.settings_pages, 1)
        self.settings_feedback = QLabel()
        self.settings_feedback.setObjectName("settings_feedback")
        self.settings_feedback.setTextFormat(Qt.TextFormat.PlainText)
        self.settings_feedback.setWordWrap(True)
        self.settings_feedback.hide()
        self._pending_update_feedback = ""
        for index, (name, title, icon, build_page) in enumerate(
            (
                ("Основные", "Основные настройки", "settings", self._build_general_settings),
                ("Очередь файлов", "Очередь файлов", "queue", self._build_queue_settings),
                ("Windows", "Интеграция Windows", "windows", self._build_windows_settings),
                ("Движки", "Движки ArtCraft", "convert", self._build_craft_settings),
            )
        ):
            button = QPushButton(name)
            button.setObjectName("settings_nav_item")
            button.setProperty("navigationIcon", icon)
            button.setCheckable(True)
            button.setFixedHeight(MAIN_BUTTON_HEIGHT)
            button.setCursor(Qt.CursorShape.PointingHandCursor)
            button.setChecked(index == 0)
            group.addButton(button, index)
            navigation.addWidget(button)
            page = self._add_settings_page(title)
            build_page(page)
            page.addStretch()
        navigation.addStretch()
        self.settings_pages.currentChanged.connect(self._place_settings_feedback)
        self._place_settings_feedback(self.settings_pages.currentIndex())
        group.idToggled.connect(lambda index, checked: checked and self.settings_pages.setCurrentIndex(index))
        return tab

    def _place_settings_feedback(self, index: int) -> None:
        self.settings_feedback.hide()
        page = self.settings_pages.widget(index)
        layout = page.widget().layout()
        layout.insertWidget(layout.count() - 1, self.settings_feedback)
        if index == 0 and self._pending_update_feedback:
            self._show_settings_feedback(self._pending_update_feedback)
            self._pending_update_feedback = ""

    def _show_settings_feedback(self, message: str) -> None:
        self.settings_feedback.setText(message)
        self.settings_feedback.show()

    def _show_update_check_feedback(self, message: str) -> None:
        if self.settings_pages.currentIndex() == 0:
            self._show_settings_feedback(message)
        else:
            self._pending_update_feedback = message

    def _build_general_settings(self, page: QVBoxLayout) -> None:
        appearance_layout = self._add_settings_section(page, "Оформление")

        self.theme_mode_combo = ChoiceButtons(
            (
                ("Как в системе", "system"),
                ("Тёмная", "dark"),
                ("Светлая", "light"),
            ),
            spacing=PAGE_SECTION_SPACING,
            previews=tuple(
                QIcon(str(asset_path(f"ui/theme-previews/{mode}.svg"))) for mode in ("system", "dark", "light")
            ),
        )
        self.theme_mode_combo.currentIndexChanged.connect(self._on_theme_mode_changed)
        theme_label = QLabel("Тема")
        theme_label.setObjectName("settings_description")
        theme_label.setBuddy(self.theme_mode_combo)
        appearance_layout.addWidget(theme_label)
        appearance_layout.addWidget(self.theme_mode_combo)

        alerts = self._add_settings_section(page, "Уведомления")
        disable_warning_row, self.disable_warning_dialogs_checkbox = self._create_settings_checkbox_row(
            "Предупреждения в строке состояния",
            "Показывать предупреждения внизу окна без всплывающих диалогов.",
        )
        self.disable_warning_dialogs_checkbox.toggled.connect(self._on_disable_warning_dialogs_changed)
        alerts.addWidget(disable_warning_row)
        skip_copy_row, self.skip_copy_confirmations_checkbox = self._create_settings_checkbox_row(
            "Пропускать подтверждение при сохранении копий",
            "Действует для конвертации, объединения и сжатия с сохранением исходников.",
        )
        self.skip_copy_confirmations_checkbox.toggled.connect(self._on_skip_copy_confirmations_changed)
        alerts.addWidget(skip_copy_row)

        updates = self._add_settings_section(page, "Обновления")
        auto_update_row, self.auto_update_check_checkbox = self._create_settings_checkbox_row(
            "Проверять обновления при запуске",
        )
        updates.addWidget(auto_update_row)
        self.check_updates_button = QPushButton("Проверить обновления")
        setup_standard_secondary_button(self.check_updates_button, expand=False)
        self.check_updates_button.clicked.connect(self.check_updates_now)
        updates.addWidget(self.check_updates_button, alignment=Qt.AlignmentFlag.AlignRight)

    def _build_craft_settings(self, page: QVBoxLayout) -> None:
        section = self._add_settings_section(page, "Обновления движков")
        row, self.auto_update_engines_checkbox = self._create_settings_checkbox_row(
            "Автоматически обновлять движки при запуске",
            "Обновляются уже установленные движки.",
        )
        section.addWidget(row)
        self.craft_settings = CraftSettings()
        engines = self._add_settings_section(page)
        engines.addWidget(self.craft_settings)
        page.addWidget(self.craft_settings.feedback)

    def _build_queue_settings(self, page: QVBoxLayout) -> None:
        auto_clear_layout = self._add_settings_section(page, "Автоочистка")
        auto_clear_enabled_row, self.auto_clear_enabled_checkbox = self._create_settings_checkbox_row(
            "Очищать очередь автоматически",
            "После успешной операции записи удаляются из очереди. Файлы остаются на диске.",
        )
        self.auto_clear_enabled_checkbox.stateChanged.connect(self._sync_auto_clear_controls)
        auto_clear_layout.addWidget(auto_clear_enabled_row)

        self._add_settings_separator(auto_clear_layout)
        self.auto_clear_options = QWidget()
        self.auto_clear_options.setObjectName("settings_row")
        options = QVBoxLayout(self.auto_clear_options)
        options.setContentsMargins(0, SPACE_LG, 0, 0)
        options.setSpacing(SPACE_LG)
        operations_label = QLabel("После каких операций очищать очередь")
        operations_label.setObjectName("settings_option_label")
        operations_label.setWordWrap(True)
        options.addWidget(operations_label)
        operations = QVBoxLayout()
        operations.setSpacing(SPACE_LG)
        options.addLayout(operations)
        auto_clear_layout.addWidget(self.auto_clear_options)
        for index in range(self._settings_tab_index):
            operation = self.operations_tab_bar.tabData(index)
            checkbox = QCheckBox(self.operations_tab_bar.tabText(index))
            setattr(self, f"auto_clear_{operation}_checkbox", checkbox)
            checkbox.stateChanged.connect(lambda _state: self._schedule_settings_save(notify=True))
            if operation == "merge":
                # Для объединения очередь сохраняется даже после успешного завершения.
                checkbox.setParent(self.auto_clear_options)
                checkbox.hide()
            else:
                operations.addWidget(checkbox, 0, Qt.AlignmentFlag.AlignLeft)
        self._sync_auto_clear_controls()

    def _build_windows_settings(self, page: QVBoxLayout) -> None:
        shortcuts_layout = self._add_settings_section(page, "Ярлыки")
        desktop_shortcut_row, self.desktop_shortcut_button = self._create_windows_action_row(
            "Ярлык на рабочем столе",
            "Создать ярлык",
            self.create_desktop_shortcut,
        )
        shortcuts_layout.addWidget(desktop_shortcut_row)
        self._add_settings_separator(shortcuts_layout)

        start_row, self.start_menu_shortcut_button = self._create_windows_action_row(
            "Ярлык в меню «Пуск»",
            "Создать ярлык",
            self.create_start_menu_shortcut,
        )
        shortcuts_layout.addWidget(start_row)

        explorer_layout = self._add_settings_section(page, "Проводник")
        context_row, self.context_menu_button = self._create_windows_action_row(
            "«Добавить в Мультифору»",
            "Добавить пункт",
            self.toggle_context_menu_entry,
            "Команда появляется в меню по правому щелчку на файле или папке.",
        )
        explorer_layout.addWidget(context_row)

    def create_help_tab(self):
        """Собирает панель справки и ссылки для пользователя."""
        tab = QWidget()
        tab.setLayoutDirection(Qt.LayoutDirection.LeftToRight)
        root_layout = QHBoxLayout(tab)
        root_layout.setContentsMargins(*SETTINGS_PANEL_MARGINS)
        root_layout.setSpacing(SPACE_NONE)

        self.help_stack = QStackedWidget()
        root_layout.addWidget(self.help_stack, 1)

        self._ensure_about_help_page()

        return tab

    def _on_theme_mode_changed(self, _index=0):
        mode = "system"
        try:
            mode = self.theme_mode_combo.currentData() or "system"
        except Exception as error:
            _log_ignored_error("SettingsPanelMixin._on_theme_mode_changed", error)
        self.apply_theme_mode(mode)
        self._schedule_settings_save(notify=True)

    def _sync_auto_clear_controls(self, *_args):
        if hasattr(self, "auto_clear_options"):
            self.auto_clear_options.setEnabled(self.auto_clear_enabled_checkbox.isChecked())

    def _on_disable_warning_dialogs_changed(self, checked: bool) -> None:
        self.disable_warning_dialogs = checked

    def _on_skip_copy_confirmations_changed(self, checked: bool) -> None:
        self.skip_copy_confirmations = checked

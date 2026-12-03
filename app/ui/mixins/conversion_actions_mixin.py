from __future__ import annotations

import os

from PySide6.QtWidgets import QFileDialog, QMessageBox

from app.domain.craft_routes import route, route_for_path
from app.domain.file_models import FileItem
from app.domain.operation_requests import ConversionRequest
from app.integrations.craft_install import ENGINE_NAMES
from app.ui.conversion_formats import (
    CONVERSION_CATEGORIES,
    PRESENTATION_CATEGORY,
    compatible_targets_for_source,
    conversion_type_for_formats,
    format_for_path,
    matches_format,
    source_formats_for_category,
)
from app.ui.file_table import operation_file_items
from app.ui.message_boxes import show_app_choice
from app.ui.qt_utils import signals_blocked

_CATEGORY_PLACEHOLDER = "Выберите тип"


class ConversionActionsMixin:
    """Содержит UI-логику запуска конвертации файлов."""

    def _schedule_conversion_settings_save(self) -> None:
        callback = getattr(self, "_schedule_settings_save", None)
        if callable(callback):
            callback()

    def _conversion_custom_output_path(self) -> str:
        field = getattr(self, "input_conversion_output_path", None)
        if field is not None:
            return str(field.text() or "").strip()
        return str(getattr(self, "conversion_output_path", "") or "").strip()

    def _update_inline_conversion_output_controls(self) -> None:
        combo = getattr(self, "combo_conversion_output_mode", None)
        mode = str(combo.currentData() if combo is not None else getattr(self, "conversion_output_mode", "ask"))
        custom_enabled = mode == "custom"

        section = getattr(self, "conversion_output_path_section", None)
        if section is not None:
            section.setVisible(custom_enabled)
        field = getattr(self, "input_conversion_output_path", None)
        if field is not None:
            field.setEnabled(custom_enabled)
        button = getattr(self, "btn_select_conversion_output_folder", None)
        if button is not None:
            button.setEnabled(custom_enabled)

    def on_conversion_output_mode_changed(self, *_args) -> None:
        combo = getattr(self, "combo_conversion_output_mode", None)
        if combo is None:
            return

        mode = str(combo.currentData() or "ask")
        self.conversion_output_mode = mode
        self._update_inline_conversion_output_controls()

        self.update_convert_button_state()
        self._schedule_conversion_settings_save()

    def _selected_file_items(self) -> list[FileItem]:
        """Возвращает область текущей операции.

        Отметки имеют приоритет; если их нет, операция
        применяется ко всем файлам списка.
        """
        resolver = getattr(self, "_get_operation_file_items", None)
        if callable(resolver):
            return resolver(files_only=True)
        return operation_file_items(getattr(self, "files", []) or [], files_only=True)

    def _initial_conversion_folder(self) -> str:
        current_path = self._conversion_custom_output_path()
        if current_path and os.path.isdir(current_path):
            return current_path

        selected_files = self._selected_file_items()
        if selected_files:
            return os.path.dirname(selected_files[0].path)

        files = getattr(self, "files", []) or []
        if not files:
            return ""
        return os.path.dirname(str(getattr(files[0], "path", "") or ""))

    def select_conversion_output_folder(self) -> str:
        """Запрашивает общую папку результата; пустая строка означает отмену."""
        folder = QFileDialog.getExistingDirectory(
            self,
            "Выберите папку для сконвертированных файлов",
            self._initial_conversion_folder(),
            options=QFileDialog.Option.ShowDirsOnly,
        )
        if not folder:
            return ""

        normalized_folder = os.path.normpath(folder)
        self.conversion_output_path = normalized_folder
        field = getattr(self, "input_conversion_output_path", None)
        if field is not None and field.text() != normalized_folder:
            field.setText(normalized_folder)
        self.update_convert_button_state()
        self._schedule_conversion_settings_save()
        return normalized_folder

    def _ask_conversion_output_destination(
        self,
        *,
        file_count: int,
        source_label: str,
        target_label: str,
    ) -> tuple[bool, str, str]:
        """Запрашивает место сохранения результатов конвертации.

        Возвращает ``(подтверждено, режим, папка)``.
        """
        while True:
            prompt = "Куда сохранить сконвертированные файлы?"
            selected = show_app_choice(
                self,
                "Сохранение конвертации",
                f"{prompt}\n\n"
                f"Файлов: {file_count}\n"
                f"Конвертация: {source_label} → {target_label}\n\n"
                "Можно сохранить результат рядом с исходным файлом, создать "
                "папку «Конвертированные» рядом с ним или выбрать общую папку.",
                (
                    ("alongside", "Рядом с файлом", "secondary"),
                    (
                        "source_subfolder",
                        "В папку «Конвертированные»",
                        "secondary",
                    ),
                    ("custom", "Выбрать папку…", "secondary"),
                    ("cancel", "Отмена", "secondary"),
                ),
                icon=QMessageBox.Icon.Question,
                default_key="alongside",
                cancel_key="cancel",
            )
            if selected == "alongside":
                return True, "alongside", ""

            if selected == "source_subfolder":
                return True, "source_subfolder", ""

            if selected == "custom":
                folder = self.select_conversion_output_folder()
                if folder:
                    return True, "custom", folder
                # Возвращаемся к выбору назначения, чтобы отмена системного
                # диалога папки не запускала и не отменяла конвертацию сама.
                continue

            return False, "", ""

    def _resolve_conversion_output_destination(
        self,
        *,
        file_count: int,
        source_label: str,
        target_label: str,
    ) -> tuple[bool, str, str]:
        mode = str(getattr(self, "conversion_output_mode", "ask") or "ask").strip()
        if mode == "ask":
            return self._ask_conversion_output_destination(
                file_count=file_count,
                source_label=source_label,
                target_label=target_label,
            )
        if mode == "custom":
            folder = self._conversion_custom_output_path()
            if not folder:
                folder = self.select_conversion_output_folder()
            return (bool(folder), "custom", folder)
        if mode in {"alongside", "source_subfolder"}:
            return True, mode, ""
        return True, "source_subfolder", ""

    def _selected_convert_category(self) -> str:
        combo = getattr(self, "convert_file_type_combo", None)
        if combo is None:
            return ""
        return str(combo.currentText() or "").strip()

    def _file_matches_convert_category(
        self,
        file_item: FileItem,
        category_label: str,
    ) -> bool:
        normalized_category = str(category_label or "").strip()
        if not normalized_category or normalized_category == _CATEGORY_PLACEHOLDER:
            return True
        return format_for_path(file_item.path) in source_formats_for_category(normalized_category)

    def update_to_combo_based_on_from(self) -> None:
        """Обновляет список целей для выбранного исходного формата."""
        category_label = self._selected_convert_category()
        source_combo = getattr(self, "from_convert_combo", None)
        target_combo = getattr(self, "to_convert_combo", None)
        if source_combo is None or target_combo is None:
            return

        source_label = str(source_combo.currentText() or "").strip()
        previous_target = str(target_combo.currentText() or "").strip()
        try:
            with signals_blocked(target_combo):
                target_combo.clear()

                valid_source = (
                    category_label in CONVERSION_CATEGORIES and source_combo.currentIndex() >= 0 and bool(source_label)
                )
                if not valid_source:
                    target_combo.setEnabled(False)
                    return

                targets = compatible_targets_for_source(category_label, source_label)
                for target in targets:
                    target_combo.addItem(target)
                target_combo.setEnabled(bool(targets))
                if previous_target in targets:
                    target_combo.setCurrentText(previous_target)
        finally:
            self.update_convert_button_state()

    def on_conversion_category_changed(self):
        self._conversion_category_override = self._selected_convert_category()
        self._conversion_source_override = None
        self.update_file_list()

    def on_conversion_source_changed(self):
        category = self._selected_convert_category()
        self._conversion_category_override = category
        self._conversion_source_override = (category, self.from_convert_combo.currentText())
        self.update_file_list()

    def update_convert_button_state(self) -> None:
        """Синхронизирует доступность кнопки с текущим выбором пользователя."""
        button = getattr(self, "btn_convert", None)
        if button is None:
            return
        source_combo = getattr(self, "from_convert_combo", None)
        target_combo = getattr(self, "to_convert_combo", None)
        category_selected = self._selected_convert_category()
        source_selected = source_combo is not None and source_combo.currentIndex() >= 0
        target_selected = target_combo is not None and target_combo.currentIndex() >= 0
        formats_ready = category_selected in CONVERSION_CATEGORIES and source_selected and target_selected
        files = []
        if formats_ready:
            files = self._collect_compatible_conversion_files(
                category_selected, source_combo.currentText(), target_combo.currentText()
            )
        if target_combo is not None:
            hint = ""
            if category_selected == PRESENTATION_CATEGORY and target_combo.currentText() == "PNG":
                hint = "DeckCraft создаёт отдельный PNG для каждого слайда."
            elif category_selected == "Таблицы" and target_combo.currentText() == "PDF":
                hint = "GridCraft: PDF содержит активный лист, а не всю книгу."
            target_combo.setToolTip(hint)
            panel = getattr(self, "conversion_panel", None)
            if panel is not None:
                conversion_type = (
                    conversion_type_for_formats(
                        category_selected, source_combo.currentText(), target_combo.currentText()
                    )
                    if formats_ready
                    else None
                )
                craft_route = (
                    route(source_combo.currentText(), target_combo.currentText(), conversion_type)
                    if (formats_ready and conversion_type is not None)
                    else None
                )
                engine_text = hint or (ENGINE_NAMES[craft_route.engine] if craft_route else "")
                panel.engine_hint.setText(engine_text)
                panel.engine_hint.setVisible(bool(engine_text))
        output_ready = not (
            str(getattr(self, "conversion_output_mode", "ask") or "ask") == "custom"
            and not self._conversion_custom_output_path()
        )

        reason = self._operation_start_block_reason()
        button.setEnabled(bool(files) and output_ready and not reason)
        button.setToolTip(
            reason
            or (
                "Конвертировать файлы"
                if files and output_ready
                else "Выберите подходящие файлы, форматы и папку результата"
            )
        )
        refresh_preview = getattr(self, "refresh_conversion_preview", None)
        if callable(refresh_preview):
            refresh_preview(show_empty_warning=False)

    def _validate_conversion_selection(
        self,
        category_label: str,
        source_label: str,
        target_label: str,
    ) -> bool:
        if category_label not in CONVERSION_CATEGORIES:
            QMessageBox.warning(self, "Ошибка", "Выберите тип файла для конвертации!")
            return False

        source_combo = getattr(self, "from_convert_combo", None)
        target_combo = getattr(self, "to_convert_combo", None)
        if (
            source_combo is None
            or target_combo is None
            or source_combo.currentIndex() < 0
            or target_combo.currentIndex() < 0
        ):
            QMessageBox.warning(
                self,
                "Ошибка",
                "Выберите исходный и целевой форматы!",
            )
            return False

        if target_label not in compatible_targets_for_source(category_label, source_label):
            QMessageBox.warning(
                self,
                "Ошибка",
                f"Конвертация {source_label} → {target_label} недоступна для типа «{category_label}».",
            )
            return False

        return True

    def _collect_compatible_conversion_files(
        self,
        category_label: str,
        source_label: str,
        target_label: str,
    ) -> list[FileItem]:
        conversion_type = conversion_type_for_formats(category_label, source_label, target_label)
        return [
            item
            for item in self._selected_file_items()
            if self._file_matches_convert_category(item, category_label)
            and matches_format(item.path, source_label)
            and route_for_path(item.path, target_label, conversion_type) is not None
        ]

    def convert_files_dual_combo(self) -> None:
        """Конвертирует файлы выбранного формата."""
        if not self._ensure_operation_can_start():
            return
        source_combo = getattr(self, "from_convert_combo", None)
        target_combo = getattr(self, "to_convert_combo", None)
        if source_combo is None or target_combo is None:
            return

        category_label = self._selected_convert_category()
        source_label = str(source_combo.currentText() or "").strip()
        target_label = str(target_combo.currentText() or "").strip()

        if not self._validate_conversion_selection(
            category_label,
            source_label,
            target_label,
        ):
            return

        selected_files = self._selected_file_items()
        if not selected_files:
            QMessageBox.warning(self, "Ошибка", "Добавьте файлы для конвертации!")
            return

        files = self._collect_compatible_conversion_files(
            category_label,
            source_label,
            target_label,
        )
        if not files:
            QMessageBox.warning(
                self,
                "Ошибка",
                f"Среди файлов для обработки нет совместимых с форматом {source_label}.",
            )
            return
        accepted, output_mode, output_dir = self._resolve_conversion_output_destination(
            file_count=len(files),
            source_label=source_label,
            target_label=target_label,
        )
        if not accepted:
            return
        self._conversion_source_override = (category_label, source_label)
        show_starting = getattr(self, "_show_operation_starting", None)
        if callable(show_starting):
            show_starting(f"Подготовка конвертации {len(files)} файлов...")
        conversion_type = conversion_type_for_formats(
            category_label,
            source_label,
            target_label,
        )
        request = ConversionRequest(
            conversion_type,
            target_label,
            output_mode=output_mode,
            output_dir=output_dir,
            source_format=source_label,
        )
        if not self._start_operation(request, files):
            return

        show_progress = getattr(self, "_show_progress_dialog", None)
        if callable(show_progress):
            show_progress(f"Конвертация {len(files)} файлов в {target_label}...")

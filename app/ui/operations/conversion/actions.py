from __future__ import annotations

from PySide6.QtWidgets import QMessageBox

from app.domain.craft_routes import route_for_path
from app.domain.file_models import FileItem
from app.domain.operation_requests import ConversionRequest
from app.ui.operations.conversion.formats import (
    CONVERSION_CATEGORIES,
    PRESENTATION_CATEGORY,
    compatible_targets_for_source,
    conversion_type_for_formats,
    format_for_path,
    matches_format,
    source_formats_for_category,
)
from app.ui.qt_utils import signals_blocked
from app.ui.queue.selection import operation_file_items
from app.ui.widgets.message_boxes import show_app_choice
from app.ui.widgets.output_folder import OUTPUT_MODE_LABELS

_CATEGORY_PLACEHOLDER = "Выберите тип"


class ConversionActionsMixin:
    """Проверяет выбор форматов и папки перед запуском конвертации."""

    def _schedule_conversion_settings_save(self) -> None:
        callback = getattr(self, "_schedule_settings_save", None)
        if callable(callback):
            callback()

    def on_conversion_output_mode_changed(self) -> None:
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

    def select_conversion_output_folder(self) -> str:
        items = self._selected_file_items() or self.files
        source_path = items[0].path if items else ""
        return self.conversion_output_path_section.choose(
            self, "Выберите папку для сконвертированных файлов", source_path
        )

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
                    ("alongside", OUTPUT_MODE_LABELS["alongside"], "secondary"),
                    ("source_subfolder", OUTPUT_MODE_LABELS["source_subfolder"], "secondary"),
                    ("custom", OUTPUT_MODE_LABELS["custom"], "secondary"),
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
                # Если окно выбора папки закрыли, снова показываем способы сохранения.
                continue

            return False, "", ""

    def _resolve_conversion_output_destination(
        self,
        *,
        file_count: int,
        source_label: str,
        target_label: str,
    ) -> tuple[bool, str, str]:
        mode = self.conversion_output_path_section.mode
        if mode == "ask":
            return self._ask_conversion_output_destination(
                file_count=file_count,
                source_label=source_label,
                target_label=target_label,
            )
        if mode == "custom":
            folder = self.conversion_output_path_section.path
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

    def update_convert_button_state(self, *, update_preview: bool = True) -> None:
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
            elif target_combo.currentText() == "SVG" and source_selected and source_combo.currentText() == "PDF":
                hint = "VectorCraft создаёт отдельный SVG для каждой страницы PDF."
            elif category_selected == "Таблицы" and target_combo.currentText() == "PDF":
                hint = "GridCraft: PDF содержит активный лист, а не всю книгу."
            target_combo.setToolTip(hint)
        output_ready = not (
            self.conversion_output_path_section.mode == "custom"
            and not self.conversion_output_path_section.path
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
        if update_preview and callable(refresh_preview):
            refresh_preview(show_empty_warning=False, compatible_files=files)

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
        *,
        candidates: list[FileItem] | None = None,
    ) -> list[FileItem]:
        conversion_type = conversion_type_for_formats(category_label, source_label, target_label)
        if candidates is None:
            candidates = self._selected_file_items()
        return [
            item
            for item in candidates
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
            candidates=selected_files,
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
        destination = output_dir if output_mode == "custom" else OUTPUT_MODE_LABELS[output_mode]
        warn_about_layout = source_label == "PDF" and target_label == "DOCX"
        message = f"Конвертировать файлы ({len(files)}) из {source_label} в {target_label}?\nСохранение: {destination}"
        if warn_about_layout:
            message += (
                "\n\nПри преобразовании PDF в Word часть оформления может потеряться. "
                "Проверьте шрифты, выравнивание, таблицы и расположение изображений после конвертации."
            )
        if not self.show_russian_message_box(
            "Подтверждение конвертации",
            message,
            icon=QMessageBox.Icon.Warning if warn_about_layout else QMessageBox.Icon.Question,
            yes_text="Конвертировать",
            no_text="Отмена",
            can_skip=not warn_about_layout,
        ):
            return
        self._conversion_category_override = category_label
        self._conversion_source_override = (category_label, source_label)
        show_starting = getattr(self, "_show_operation_starting", None)
        if callable(show_starting):
            show_starting(f"Подготовка конвертации {len(files)} файлов")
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
            show_progress(f"Конвертация {len(files)} файлов в {target_label}")

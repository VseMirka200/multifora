import os
from pathlib import Path

from PySide6.QtWidgets import QFileDialog

from app.domain.craft_routes import COMPRESSION_EXTENSIONS, IMAGE_QUALITY_EXTENSIONS
from app.infrastructure.app_data import _log_ignored_error


class OperationsCompressUiMixin:
    # Согласует параметры сжатия с типами выбранных файлов и доступными средствами.
    def _auto_select_compress_type(self):
        if not hasattr(self, "list_files") or not hasattr(
            self, "combo_compress_type"
        ):
            return

        extensions = {Path(item.path).suffix.lower() for item in self._get_selected_or_all_file_items()}
        candidates = [kind for kind, supported in COMPRESSION_EXTENSIONS.items() if extensions & supported]
        if len(candidates) == 1:
            self.combo_compress_type.setCurrentIndex(self.combo_compress_type.findData(candidates[0]))

    @staticmethod
    def _image_quality_applies(files) -> bool:
        return any(Path(file.path).suffix.lower() in IMAGE_QUALITY_EXTENSIONS for file in files)

    def _update_compress_button(self):
        if not hasattr(self, "btn_compress"):
            return

        files = self._compression_files(self._get_selected_or_all_file_items()) if hasattr(self, "list_files") else []
        can_compress = bool(files)
        level = getattr(self, "compression_level_widget", None)
        if level is not None:
            show_quality = self._image_quality_applies(files)
            if level.isHidden() == show_quality:
                level.setVisible(show_quality)
                self._sync_compress_mode_stack_height()

        if (
            hasattr(self, "combo_compress_type")
            and self.combo_compress_type.currentData() == "image"
            and self._image_output_mode() == "custom"
        ):
            can_compress = can_compress and bool(self._image_output_path())

        # Не импортируем библиотеки конвертации при запуске интерфейса.
        # Рабочий поток проверяет наличие нужного движка при запуске операции.
        reason = self._operation_start_block_reason()
        self.btn_compress.setEnabled(can_compress and not reason)
        self.btn_compress.setToolTip(reason or (
            "Сжать файлы" if can_compress else "Выберите подходящие файлы и папку результата"
        ))

    def _image_output_mode(self) -> str:
        combo = getattr(self, "combo_image_output_mode", None)
        mode = (
            str(combo.currentData() or "alongside")
            if combo is not None
            else "alongside"
        )
        return (
            mode if mode in {"replace", "alongside", "custom"} else "alongside"
        )

    def _image_output_path(self) -> str:
        field = getattr(self, "input_image_output_path", None)
        if field is not None:
            return str(field.text() or "").strip()
        return str(
            getattr(self, "image_compression_output_path", "") or ""
        ).strip()

    def _sync_compress_mode_stack_height(self, target=None) -> None:
        """Подстраивает размер области под элементы текущей страницы."""
        stack = getattr(self, "compress_mode_stack", None)
        if stack is None:
            return
        target = target or stack.currentWidget()
        if target is None:
            return

        try:
            target_layout = target.layout()
            if target_layout is not None:
                target_layout.invalidate()
                target_layout.activate()
            target.updateGeometry()
            stack.setFixedHeight(target.sizeHint().height())
            stack.updateGeometry()
        except Exception as error:
            _log_ignored_error(
                "OperationsCompressUiMixin._sync_compress_mode_stack_height",
                error,
            )

    def on_image_output_mode_changed(self, *_args):
        mode = self._image_output_mode()
        self.image_compression_output_mode = mode
        custom_enabled = mode == "custom"

        path_section = getattr(self, "image_output_path_section", None)
        if path_section is not None:
            path_section.setVisible(custom_enabled)
        path_field = getattr(self, "input_image_output_path", None)
        if path_field is not None:
            path_field.setEnabled(custom_enabled)
        select_button = getattr(self, "btn_select_image_output_path", None)
        if select_button is not None:
            select_button.setEnabled(custom_enabled)

        self._sync_compress_mode_stack_height()

        self._update_compress_button()
        callback = getattr(self, "_schedule_settings_save", None)
        if callable(callback):
            callback()
        self._refresh_compression_preview_if_available()

    def select_image_output_folder(self):
        initial_path = self._image_output_path()
        if not initial_path or not os.path.isdir(initial_path):
            selected_files = self._get_selected_or_all_file_items()
            if selected_files:
                file_item = selected_files[0]
                initial_path = os.path.dirname(
                    str(getattr(file_item, "path", "") or "")
                )

        folder = QFileDialog.getExistingDirectory(
            self,
            "Выберите папку для сжатых изображений",
            initial_path,
            options=QFileDialog.Option.ShowDirsOnly,
        )
        if not folder:
            return

        normalized_path = os.path.normpath(folder)
        self.image_compression_output_path = normalized_path
        self.input_image_output_path.setText(normalized_path)
        self._update_compress_button()
        callback = getattr(self, "_schedule_settings_save", None)
        if callable(callback):
            callback()

    def on_compress_type_changed(self, index: int) -> None:
        # Пустые подсказки не должны увеличивать высоту панели сжатия.
        tips_text = ""
        if (
            hasattr(self, "compress_tips_label")
            and self.compress_tips_label is not None
        ):
            tips_text = self.compress_tips_label.text().strip()

        if (
            hasattr(self, "compress_mode_stack")
            and self.compress_mode_stack is not None
        ):
            self.compress_mode_stack.setCurrentIndex(index)
            self._sync_compress_mode_stack_height()

        if (
            hasattr(self, "compress_tips_label")
            and self.compress_tips_label is not None
        ):
            self.compress_tips_label.setVisible(bool(tips_text))
            self.compress_tips_label.setMaximumHeight(
                16777215 if tips_text else 0
            )

        if (
            hasattr(self, "compress_info_label")
            and self.compress_info_label is not None
        ):
            self.compress_info_label.setVisible(False)
            self.compress_info_label.setMaximumHeight(0)

        self._update_compress_button()
        if callable(getattr(self, "refresh_compression_preview", None)):
            self.refresh_compression_preview(show_empty_warning=False)

    def _refresh_compression_preview_if_available(self, *_args):
        refresh_preview = getattr(self, "refresh_compression_preview", None)
        if callable(refresh_preview):
            refresh_preview(show_empty_warning=False)

    def on_pdf_method_changed(self, method_text: str):
        if not hasattr(self, "pdf_method_warning_label"):
            return
        if "Максимальное сжатие" in method_text:
            self.pdf_method_warning_label.setVisible(True)
        else:
            self.pdf_method_warning_label.setVisible(False)
        self._refresh_compression_preview_if_available()

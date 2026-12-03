import os
from pathlib import Path

from PySide6.QtWidgets import QMessageBox

from app.domain.craft_routes import COMPRESSION_EXTENSIONS, IMAGE_QUALITY_EXTENSIONS
from app.domain.operation_requests import CompressionRequest
from app.infrastructure.app_data import _log_ignored_error


class OperationsCompressUiMixin:
    # Согласует параметры сжатия с типами выбранных файлов и доступными средствами.
    def _auto_select_compress_type(self):
        if not hasattr(self, "list_files") or not hasattr(self, "combo_compress_type"):
            return

        extensions = {Path(item.path).suffix.lower() for item in self._get_operation_file_items(files_only=True)}
        candidates = [kind for kind, supported in COMPRESSION_EXTENSIONS.items() if extensions & supported]
        if len(candidates) == 1:
            self.combo_compress_type.setCurrentIndex(self.combo_compress_type.findData(candidates[0]))

    @staticmethod
    def _image_quality_applies(files) -> bool:
        return any(Path(file.path).suffix.lower() in IMAGE_QUALITY_EXTENSIONS for file in files)

    def _update_compress_button(self):
        if not hasattr(self, "btn_compress"):
            return

        candidates = self._get_operation_file_items(files_only=True) if hasattr(self, "list_files") else []
        files = self._compression_files(candidates)
        can_compress = bool(files)
        if self.combo_compress_type.currentData() == "image":
            show_quality = not files or self._image_quality_applies(files)
            self.image_compression_method.setCurrentWidget(
                self.combo_compression_level if show_quality else self.image_optimization_method
            )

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
        self.btn_compress.setToolTip(
            reason or ("Сжать файлы" if can_compress else "Выберите подходящие файлы и папку результата")
        )

    def _image_output_mode(self) -> str:
        return self.image_output_path_section.mode

    def _image_output_path(self) -> str:
        return self.image_output_path_section.path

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

    def on_image_output_mode_changed(self) -> None:
        self._sync_compress_mode_stack_height()
        self._update_compress_button()
        self._schedule_settings_save()
        self._refresh_compression_preview_if_available()

    def select_image_output_folder(self) -> None:
        selected_files = self._get_operation_file_items(files_only=True)
        source_path = selected_files[0].path if selected_files else ""
        self.image_output_path_section.choose(self, "Выберите папку для сжатых изображений", source_path)

    def on_compress_type_changed(self, index: int) -> None:
        if hasattr(self, "compress_mode_stack") and self.compress_mode_stack is not None:
            self.compress_mode_stack.setCurrentIndex(index)
            self._sync_compress_mode_stack_height()

        self._update_compress_button()
        if callable(getattr(self, "refresh_compression_preview", None)):
            self.refresh_compression_preview(show_empty_warning=False)

    def _refresh_compression_preview_if_available(self, *_args):
        refresh_preview = getattr(self, "refresh_compression_preview", None)
        if callable(refresh_preview):
            refresh_preview(show_empty_warning=False)

    def _compression_files(self, candidates):
        extensions = COMPRESSION_EXTENSIONS[self.combo_compress_type.currentData()]
        return [item for item in candidates if os.path.splitext(item.path)[1].lower() in extensions]

    def compress_files(self):
        """Сжатие файлов."""
        if not self._ensure_operation_can_start():
            return
        selected_files = self._get_operation_file_items(files_only=True)
        if not selected_files:
            QMessageBox.warning(self, "Ошибка", "Добавьте файлы для сжатия!")
            return

        compression_type = self.combo_compress_type.currentData()
        file_type = self.combo_compress_type.currentText().lower()
        files = self._compression_files(selected_files)

        if not files:
            extensions = COMPRESSION_EXTENSIONS[compression_type]
            supported = ", ".join(extension[1:].upper() for extension in sorted(extensions))
            QMessageBox.warning(self, "Ошибка", f"В списке нет подходящих файлов. Поддерживаются {supported}.")
            return

        pdf_method = "auto"
        replace_pdf = False
        image_output_mode = "alongside"
        image_output_dir = ""
        method_text = ""
        if compression_type == "pdf":
            method_text = self.combo_pdf_method.currentText()
            pdf_method = str(self.combo_pdf_method.currentData())
            replace_pdf = self.checkbox_replace_pdf.isChecked() if hasattr(self, "checkbox_replace_pdf") else False
        else:
            image_output_mode = self._image_output_mode()
            if image_output_mode == "custom":
                image_output_dir = self._image_output_path()
                if not image_output_dir:
                    QMessageBox.warning(
                        self,
                        "Ошибка",
                        "Выберите папку для сжатых изображений.",
                    )
                    return

        compression_level = 85
        if compression_type == "image" and hasattr(self, "combo_compression_level"):
            try:
                selected_level = self.combo_compression_level.currentData()
                if isinstance(selected_level, int):
                    compression_level = selected_level
            except Exception:
                compression_level = 85
        replaces_source = replace_pdf or image_output_mode == "replace"
        if compression_type != "image":
            destination = "с заменой исходников" if replaces_source else "с созданием копий"
            details = f" ({method_text}) · {destination}"
        else:
            destination_labels = {
                "replace": "с заменой исходников",
                "alongside": "рядом с исходниками",
                "custom": f"в папку {image_output_dir}",
            }
            quality = f"качество JPEG/WebP: {compression_level}%, " if self._image_quality_applies(files) else ""
            details = f" ({quality}{destination_labels[image_output_mode]})"
        reply = self.show_russian_message_box(
            "Подтверждение",
            f"Сжать файлы ({file_type}, {len(files)}){details}?",
            QMessageBox.Icon.Question,
            True,
            yes_text="Заменить исходники" if replaces_source else "Сжать файлы",
            no_text="Отмена",
            destructive=replaces_source,
        )
        if not reply:
            return

        show_starting = getattr(self, "_show_operation_starting", None)
        if callable(show_starting):
            show_starting(f"Подготовка сжатия {len(files)} файлов")
        request = CompressionRequest(
            compression_level,
            compression_type,
            pdf_method,
            replace_pdf,
            image_output_mode,
            image_output_dir,
        )
        if not self._start_operation(request, files):
            return
        self.log_event(f"Сжатие: {len(files)} файлов ({file_type}){details}")
        if callable(getattr(self, "_show_progress_dialog", None)):
            self._show_progress_dialog(f"Сжатие {len(files)} файлов")
        if callable(getattr(self, "_update_compress_button", None)):
            self._update_compress_button()
        self.status_bar.showMessage(f"Сжатие {len(files)} файлов")

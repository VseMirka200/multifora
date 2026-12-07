import os

from PySide6.QtWidgets import QFileDialog, QMessageBox

from app.domain.file_models import FileItem
from app.domain.merge import plan_merge


class MergeActionsMixin:
    def _select_merge_output_path_for_format(
        self, output_format: str, files: list[FileItem], *, allow_pdf=False
    ) -> str:
        extension = "docx" if output_format == "docx" else "pdf"
        filter_text = "Документ DOCX (*.docx)" if extension == "docx" else "PDF Document (*.pdf)"
        start_folder = os.path.dirname(files[0].path) if files else ""
        default_path = os.path.join(start_folder, f"Объединенный_документ.{extension}")

        pdf_filter = "PDF Document (*.pdf)"
        filters = [filter_text]
        if allow_pdf:
            filters.append(pdf_filter)
        filters.append("Все файлы (*.*)")
        file_path, selected_filter = QFileDialog.getSaveFileName(
            self,
            "Куда сохранить объединенный документ",
            default_path,
            ";;".join(filters),
        )
        if not file_path:
            return ""

        if allow_pdf and selected_filter == pdf_filter:
            extension = "pdf"
        base, ext = os.path.splitext(file_path)
        if ext.lower() != f".{extension}":
            file_path = f"{base}.{extension}" if base else f"{file_path}.{extension}"
        return file_path

    def _update_merge_button_state(self, *_args):
        button = getattr(self, "btn_merge", None)
        if button is None:
            return

        files = self._get_operation_file_items(files_only=True) if hasattr(self, "list_files") else []
        valid_files = plan_merge([file.path for file in files]) is not None
        reason = self._operation_start_block_reason()
        panel = getattr(self, "merge_pages_panel", None)
        if panel is not None and self._active_operation_id() == "merge":
            panel.set_files(files)
            reason = reason or panel.merge_block_reason()
        button.setEnabled(valid_files and not reason)
        button.setToolTip(
            reason
            or ("Объединить выбранные документы" if valid_files else "Добавьте не менее двух документов PDF или DOCX")
        )

    def merge_files(self) -> None:
        if not self._ensure_operation_can_start():
            return
        files = self._get_operation_file_items(files_only=True)
        panel = getattr(self, "merge_pages_panel", None)
        order = ()
        stamps = ()
        review_required = False
        if panel is not None:
            panel.set_files(files)
            if reason := panel.merge_block_reason():
                QMessageBox.warning(self, "Объединение", reason)
                return
            order = panel.custom_page_order()
            stamps = panel.source_stamps
            review_required = panel.page_selection_reset and not order
        plan = plan_merge([file.path for file in files], page_order=order, source_stamps=stamps)
        if plan is None:
            QMessageBox.warning(self, "Объединение", "Выберите минимум два файла PDF или DOCX.")
            return
        # Редактируемый DOCX можно собрать только из целых документов в исходном порядке.
        output = self._select_merge_output_path_for_format(
            plan.output_formats[0], files, allow_pdf=len(plan.output_formats) > 1
        )
        if not output:
            return
        if os.path.exists(output):
            QMessageBox.warning(self, "Объединение", "Выберите новое имя: существующие файлы не перезаписываются.")
            return
        request = plan.request(output)
        output_kind = request.output_format
        warning = "\nПроверьте разделы, колонтитулы и разметку после объединения." if output_kind == "docx" else ""
        if review_required:
            warning += "\nПрежний порядок страниц сброшен после изменения исходников. Будут объединены целые документы."
        if not self.show_russian_message_box(
            "Подтверждение",
            f"Объединить документы в {output_kind.upper()}?\n{output}{warning}",
            QMessageBox.Icon.Question,
            True,
            yes_text="Объединить",
            no_text="Отмена",
            can_skip=not review_required,
        ):
            return
        if panel is not None:
            current_files = self._get_operation_file_items(files_only=True)
            panel.set_files(current_files)
            current_plan = plan_merge(
                [file.path for file in current_files],
                page_order=panel.custom_page_order(),
                source_stamps=panel.source_stamps,
            )
            if current_plan != plan:
                QMessageBox.warning(
                    self, "Объединение", "Исходные файлы изменились. Проверьте предпросмотр и повторите."
                )
                return
        if self._start_operation(request, files):
            self._show_progress_dialog("Объединение документов")

import os

from PySide6.QtWidgets import QMessageBox

from app.domain.operation_requests import RenameRequest
from app.services.rename_plan import resolve_rename_targets
from app.services.rename_validation import analyze_rename_plan, format_rename_plan_issues


class RenamePreviewMixin:
    def refresh_rename_preview(self, show_empty_warning=False):
        """Пересчитывает будущие имена и отмечает проблемы до переименования."""
        summary = getattr(self, "queue_summary", None)
        label = summary.rename_validation_label if summary is not None else None
        if label is not None:
            label.setToolTip("")
        issue_button = summary.btn_locate_rename_issue if summary is not None else None
        if issue_button is not None:
            issue_button.hide()
        if not getattr(self, "files", None):
            if label is not None:
                label.setText("Нет файлов")
            if hasattr(self, "btn_apply_rename"):
                self.btn_apply_rename.setEnabled(False)
                self.btn_apply_rename.setToolTip("Переименовать")
            self._set_preview_names_to_original()
            self._refresh_list_preview()
            if show_empty_warning:
                QMessageBox.warning(self, "Ошибка", "Добавьте файлы для переименования")
                self.log_event("Предпросмотр: нет файлов для переименования", "WARN")
            return

        if not getattr(self, "current_template", None):
            if label is not None:
                label.setText("Выберите правило")
            if hasattr(self, "btn_apply_rename"):
                self.btn_apply_rename.setEnabled(False)
                self.btn_apply_rename.setToolTip("Переименовать")
            self._set_preview_names_to_original()
            self._refresh_list_preview()
            return

        self.apply_template_logic()
        if getattr(self, "_rename_template_error", ""):
            self._rename_plan_issues = []
            self.btn_apply_rename.setEnabled(False)
            self.btn_apply_rename.setToolTip("Переименовать")
            if label is not None:
                label.setText("Ошибка правила")
                label.setToolTip(self._rename_template_error)
            self.status_bar.showMessage(self._rename_template_error)
            self._refresh_list_preview()
            return

        changed_pairs = self._rename_preview_pairs()
        has_changes = bool(changed_pairs)
        self._rename_plan_issues = analyze_rename_plan(
            [item for item, _name in changed_pairs],
            [name for _item, name in changed_pairs],
        )
        issues_by_path = {issue.source: issue for issue in self._rename_plan_issues}
        blocking = any(issue.blocking for issue in self._rename_plan_issues)
        if issue_button is not None:
            issue_button.setVisible(bool(self._rename_plan_issues))
        if has_changes and not blocking:
            try:
                actual_paths = resolve_rename_targets(
                    [item for item, _name in changed_pairs],
                    [name for _item, name in changed_pairs],
                )
                for (item, _name), target in zip(changed_pairs, actual_paths, strict=True):
                    self.list_files.model().preview_for(item).preview_name = os.path.basename(target)
            except ValueError as error:
                blocking = True
                self._rename_template_error = str(error)
        reason = self._operation_start_block_reason()
        self.btn_apply_rename.setEnabled(has_changes and not blocking and not reason)
        self.btn_apply_rename.setToolTip(
            reason or (f"Переименовать ({len(changed_pairs)})" if has_changes and not blocking else "Переименовать")
        )
        model = self.list_files.model()
        touched = {id(item) for item, _ in changed_pairs}
        for item in self.files:
            preview = model.preview_for(item)
            issue = issues_by_path.get(item.path)
            if issue is not None:
                preview.rename_status = issue.message if issue.blocking else "Конфликт разрешён"
                preview.rename_status_tone = "error_fg" if issue.blocking else "warning_fg"
            else:
                preview.rename_status = "Новое имя" if id(item) in touched else "Без изменений"
                preview.rename_status_tone = "placeholder"
        self._refresh_list_preview()
        if label is not None:
            if blocking:
                label.setText("Ошибка имени")
                label.setToolTip(
                    self._rename_template_error or format_rename_plan_issues(self._rename_plan_issues, limit=3)
                )
            elif self._rename_plan_issues:
                label.setText(f"Конфликты: {len(self._rename_plan_issues)}")
                label.setToolTip("Свободные имена показаны в предпросмотре.")
            else:
                label.setText("Имена проверены" if has_changes else "Без изменений")
        if has_changes:
            self.status_bar.showMessage("Предпросмотр обновлен автоматически.")
        else:
            self.status_bar.showMessage("Правило не изменяет текущие имена файлов.")

    def _rename_preview_pairs(self):
        model = self.list_files.model()
        return [
            (item, name)
            for item in self._preview_operation_items()
            if (name := model.preview_for(item).preview_name) != item.name
        ]

    def _locate_rename_issue(self):
        issues = self._rename_plan_issues
        if not issues:
            return
        issue = next((item for item in issues if item.blocking), issues[0])
        table = self.list_files
        model = table.model()
        for row, item in enumerate(model.files()):
            if item.path == issue.source:
                table.scrollTo(model.index(row, model.COLUMN_NEW_NAME))
                table.setFocus()
                break

    def apply_rename(self):
        """Проверяет план и запускает переименование после подтверждения."""
        if not self._ensure_operation_can_start():
            return
        if not self.files:
            return

        pairs = self._rename_preview_pairs()
        if not pairs:
            QMessageBox.information(self, "Информация", "Нет изменений для применения")
            self.log_event("Переименование: нет изменений для применения", "INFO")
            return
        files_to_rename, new_names = zip(*pairs, strict=True)

        issues = analyze_rename_plan(files_to_rename, new_names)
        blocking_issues = [issue for issue in issues if issue.blocking]
        if blocking_issues:
            QMessageBox.warning(
                self,
                "Некорректные имена",
                format_rename_plan_issues(blocking_issues),
            )
            return

        conflict_details = ""
        if issues:
            conflict_details = f"\n\n{format_rename_plan_issues(issues)}\nКонфликтующие файлы получат свободный номер."

        reply = self.show_russian_message_box(
            "Переименование исходников",
            f"Изменятся имена {len(files_to_rename)} файлов или папок в их исходных папках.{conflict_details}",
            QMessageBox.Icon.Question,
            True,
            yes_text="Переименовать",
            no_text="Отмена",
            destructive=True,
        )

        if reply:
            show_starting = getattr(self, "_show_operation_starting", None)
            if callable(show_starting):
                show_starting(f"Подготовка переименования {len(files_to_rename)} файлов")
            request = RenameRequest(
                tuple((file.path, name) for file, name in zip(files_to_rename, new_names, strict=True))
            )
            if not self._start_operation(request, files_to_rename):
                return
            self.log_event(f"Переименование: {len(files_to_rename)} файлов")
            if callable(getattr(self, "_show_progress_dialog", None)):
                self._show_progress_dialog(f"Переименование {len(files_to_rename)} файлов")

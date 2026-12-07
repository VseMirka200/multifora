"""Сведения о файлах в очереди и данные, которые окно передаёт в фоновую задачу."""

from __future__ import annotations

import os
import re
import stat
from dataclasses import dataclass

from app.domain.file_types import FILE_TYPE_EXTENSIONS


class FileItem:
    """Хранит путь и вычисляемые метаданные файла или папки."""

    def __init__(self, path: str) -> None:
        self.path = path
        self._refresh_path_metadata()

    def _refresh_path_metadata(self) -> None:
        try:
            path_stat = os.stat(self.path)
        except OSError:
            path_stat = None
        self.is_file = bool(path_stat and stat.S_ISREG(path_stat.st_mode))
        self.name = os.path.basename(self.path)
        self.folder = os.path.dirname(self.path)
        self.size = path_stat.st_size if self.is_file else 0
        self.file_type = self._detect_file_type()

    def _detect_file_type(self) -> str:
        """Определяет внутренний тип файла по расширению."""
        if not self.is_file:
            return "folder"

        extension = os.path.splitext(self.name)[1].lower()
        for file_type, extensions in FILE_TYPE_EXTENSIONS.items():
            if extension in extensions:
                return file_type
        return "other"

    def update_info(self) -> bool:
        """Повторно считывает метаданные пути, если он ещё существует."""
        if not os.path.exists(self.path):
            return False
        self._refresh_path_metadata()
        return True


@dataclass(frozen=True, slots=True)
class OperationFile:
    """Сведения об исходном файле, сохранённые на момент начала операции."""

    path: str
    name: str
    folder: str
    is_file: bool
    file_type: str

    @classmethod
    def from_item(cls, item: FileItem) -> OperationFile:
        return cls(item.path, item.name, item.folder, item.is_file, item.file_type)


OperationSource = FileItem | OperationFile


def natural_sort_key(value: object) -> tuple:
    """Разбирает имя для сортировки, в которой file2 идёт перед file10."""
    return tuple(
        (0, int(part)) if part.isdecimal() else (1, part.casefold()) for part in re.split(r"(\d+)", str(value))
    )


def file_item_parent_folder(file_item: object) -> str:
    """Возвращает родительскую папку элемента очереди."""
    return str(getattr(file_item, "folder", "") or os.path.dirname(str(getattr(file_item, "path", ""))))


def file_item_source_folder(file_item: object) -> str:
    """Возвращает исходную папку файла или путь самой папки."""
    if not getattr(file_item, "is_file", True):
        return str(getattr(file_item, "path", ""))
    return file_item_parent_folder(file_item)


def file_item_type_label(file_item: object) -> str:
    """Возвращает отображаемый тип файла или папки."""
    if not getattr(file_item, "is_file", True):
        return "Папка"
    extension = os.path.splitext(str(getattr(file_item, "path", "")))[1]
    return extension[1:].upper() if extension else "Файл"

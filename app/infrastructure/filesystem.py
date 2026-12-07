"""Проверка путей и запись готовых файлов без случайной перезаписи."""

from __future__ import annotations

import os
import stat
import sys
import tempfile
from collections.abc import Iterator
from contextlib import contextmanager

from app.domain.operation_requests import FileStamp

CONVERTED_FOLDER_NAME = "Конвертированные"


def file_stamp(path: str) -> FileStamp:
    """Возвращает устройство, индекс, размер и время изменения обычного файла."""
    info = os.stat(path)
    if not stat.S_ISREG(info.st_mode):
        raise OSError(f"Путь не указывает на файл: {path}")
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns


def normalized_path_key(path: object) -> str:
    """Приводит путь к виду, в котором можно сравнить его с другим без учёта регистра."""
    try:
        normalized = os.path.abspath(os.fspath(path))
    except (OSError, TypeError, ValueError):
        normalized = str(path)
    return os.path.normcase(normalized).casefold()


def publish_new_file(source: str | os.PathLike[str], destination: str | os.PathLike[str]) -> None:
    """Переносит готовый файл в пределах одной файловой системы. Занятое имя вызывает FileExistsError."""
    if sys.platform == "win32":
        os.rename(source, destination)
    else:
        # На POSIX переименование может заменить занятый путь. Жёсткая ссылка создаётся только на свободном пути.
        os.link(source, destination)
        os.unlink(source)


@contextmanager
def atomic_output_path(destination: str, *, allow_empty: bool = False) -> Iterator[str]:
    """Даёт временный путь рядом с местом сохранения результата.

    Временный файл уже существует и имеет расширение результата. Вызывающий код
    записывает его содержимое. После успешного выхода из блока файл публикуется
    по конечному пути, если этот путь свободен.
    Пустой файл считается ошибкой, если не указан параметр `allow_empty=True`.
    При ошибке временный файл удаляется, а существующий остаётся на месте.
    """
    folder = os.path.dirname(os.path.abspath(destination))
    suffix = os.path.splitext(destination)[1]
    handle, temporary = tempfile.mkstemp(prefix=".__multifora_", suffix=suffix, dir=folder)
    os.close(handle)
    try:
        yield temporary
        if not os.path.isfile(temporary) or (not allow_empty and os.path.getsize(temporary) == 0):
            raise OSError("Операция не создала корректный выходной файл")
        publish_new_file(temporary, destination)
    finally:
        try:
            os.remove(temporary)
        except FileNotFoundError:
            pass


def get_unique_path(path: str) -> str:
    """Подбирает свободное имя с суффиксом _1, _2 и далее без резервирования пути."""
    base, extension = os.path.splitext(path)
    counter = 1
    candidate = path
    while os.path.lexists(candidate):
        candidate = f"{base}_{counter}{extension}"
        counter += 1
    return candidate


def conversion_directory(source_folder: str, mode: str, custom_dir: str) -> str:
    if mode == "custom" and custom_dir:
        return custom_dir
    if mode == "alongside":
        return source_folder
    return os.path.join(source_folder, CONVERTED_FOLDER_NAME)


def converted_name(name: str, extension: str) -> str:
    if not extension:
        return name
    return os.path.splitext(name)[0] + extension


def compressed_name(name: str, extension: str) -> str:
    if extension and not extension.startswith("."):
        extension = "." + extension
    return os.path.splitext(name)[0] + "_compressed" + extension

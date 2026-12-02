"""Безопасное создание выходного файла рядом с конечным расположением."""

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
    """Возвращает метаданные, по которым определяется замена или правка файла."""
    info = os.stat(path)
    if not stat.S_ISREG(info.st_mode):
        raise OSError(f"Путь не указывает на файл: {path}")
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns


def normalized_path_key(path: object) -> str:
    """Возвращает устойчивый к регистру ключ пути для сравнений."""
    try:
        normalized = os.path.abspath(os.fspath(path))
    except (OSError, TypeError, ValueError):
        normalized = str(path)
    return os.path.normcase(normalized).casefold()


def publish_new_file(source: str | os.PathLike[str], destination: str | os.PathLike[str]) -> None:
    """Публикует готовый файл в той же файловой системе, не заменяя существующий."""
    if sys.platform == "win32":
        os.rename(source, destination)
    else:
        os.link(source, destination)
        os.unlink(source)


@contextmanager
def atomic_output_path(destination: str, *, allow_empty: bool = False) -> Iterator[str]:
    """Пишет во временный файл и публикует результат только при полном успехе.

    Вызывающий код должен проверить корректность созданного файла перед выходом
    из блока. Если конечный путь уже занят, публикация завершается ошибкой.
    При ошибке временный файл удаляется, старый результат не меняется.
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
    """Подбирает незанятый путь с числовым суффиксом, не резервируя его."""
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

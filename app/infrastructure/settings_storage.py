"""Чтение настроек из профиля Windows, перенос старых файлов и сохранение JSON."""

import json
import os
import tempfile

from app.infrastructure.app_data import _debug_log, _get_app_data_dir

_SETTINGS_FILENAME = "multifora_settings.json"


def log_settings_error(context: str, error: Exception) -> None:
    _debug_log(f"Ошибка {context}: {error}")


def _legacy_settings_candidates() -> tuple[str, ...]:
    user_dir = os.path.expanduser("~")
    roaming_dir = os.path.join(user_dir, "AppData", "Roaming")
    return (
        os.path.join(roaming_dir, "Multifora", _SETTINGS_FILENAME),
        os.path.join(roaming_dir, "python", "Multifora", _SETTINGS_FILENAME),
        os.path.join(roaming_dir, _SETTINGS_FILENAME),
        os.path.join(user_dir, "Documents", "Multifora", _SETTINGS_FILENAME),
    )


def _migrate_legacy_settings(target_file: str) -> None:
    """Копирует самый свежий читаемый профиль из прежних расположений, если он новее текущего."""
    try:
        target_modified = os.path.getmtime(target_file)
    except FileNotFoundError:
        target_modified = float("-inf")
    except OSError as error:
        log_settings_error("проверки текущего файла настроек", error)
        return

    target_key = os.path.normcase(os.path.abspath(target_file))
    candidates = []
    for candidate in _legacy_settings_candidates():
        if os.path.normcase(os.path.abspath(candidate)) == target_key:
            continue
        try:
            modified = os.path.getmtime(candidate)
        except FileNotFoundError:
            continue
        except OSError as error:
            log_settings_error(f"проверки старого файла настроек {candidate}", error)
            continue
        if modified > target_modified:
            candidates.append((modified, candidate))

    for modified, candidate in sorted(candidates, key=lambda entry: entry[0], reverse=True):
        try:
            data = read_settings(candidate)
        except (OSError, ValueError) as error:
            log_settings_error(f"чтения старого файла настроек {candidate}", error)
            continue
        if data is None:
            continue

        try:
            try:
                # Пока читали старый профиль, другая копия приложения могла записать настройки.
                if os.path.getmtime(target_file) >= modified:
                    return
            except FileNotFoundError:
                pass
            write_settings(target_file, data)
        except OSError as error:
            log_settings_error("миграции файла настроек", error)
        return


def get_settings_file_path() -> str:
    """Переносит настройки при необходимости и возвращает путь к текущему профилю."""
    target_dir = _get_app_data_dir()
    target_file = os.path.join(target_dir, _SETTINGS_FILENAME)
    _migrate_legacy_settings(target_file)
    return target_file


def read_settings(settings_file: str) -> dict | None:
    """Читает объект JSON. Для отсутствующего файла возвращает None, для повреждённого поднимает исключение."""
    if not os.path.exists(settings_file):
        return None
    with open(settings_file, encoding="utf-8") as settings_stream:
        data = json.load(settings_stream)
    if not isinstance(data, dict):
        raise ValueError("корневое значение файла настроек должно быть объектом")
    return data


def write_settings(settings_file: str, data: dict) -> None:
    """Заменяет настройки через временный файл в той же папке. Ошибки записи передаются вызывающему коду."""
    temporary = None
    try:
        folder = os.path.dirname(os.path.abspath(settings_file))
        with tempfile.NamedTemporaryFile(
            mode="w",
            encoding="utf-8",
            dir=folder,
            prefix=".__multifora_settings_",
            suffix=".tmp",
            delete=False,
        ) as settings_stream:
            temporary = settings_stream.name
            json.dump(data, settings_stream, ensure_ascii=False, indent=2)
            settings_stream.flush()
            os.fsync(settings_stream.fileno())
        os.replace(temporary, settings_file)
        temporary = None
    finally:
        if temporary and os.path.exists(temporary):
            try:
                os.remove(temporary)
            except OSError as error:
                log_settings_error("удаления временных настроек", error)

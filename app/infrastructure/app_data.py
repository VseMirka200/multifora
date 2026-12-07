"""Папка Мультифоры в профиле Windows и запись в журнал."""

import os
from datetime import datetime

LOG_DIRECTORY_NAME = "logs"
LOG_FILENAME = "multifora_logs.txt"


def _profile_directory() -> str:
    return os.path.join(os.path.expanduser("~"), "AppData", "Roaming", "Multifora")


def format_log_line(message: str, level: str) -> str:
    timestamp = datetime.now().strftime("%Y-%m-%d %H:%M:%S")
    return f"[{timestamp}] [{level}] {message}"


def append_log_line(path: str, line: str) -> None:
    with open(path, "a", encoding="utf-8") as log_file:
        log_file.write(line + "\n")


def _debug_log(message: str, level: str = "DEBUG") -> None:
    """Добавляет техническое сообщение в тот же файл, который открывается из справки."""
    try:
        base_dir = _profile_directory()
        logs_dir = os.path.join(base_dir, LOG_DIRECTORY_NAME)
        os.makedirs(logs_dir, exist_ok=True)
        log_path = os.path.join(logs_dir, LOG_FILENAME)
        append_log_line(log_path, format_log_line(message, level))
    except OSError:
        return


def _log_ignored_error(context: str, error: Exception) -> None:
    _debug_log(f"{context}: {error}", "WARNING")


def _get_app_data_dir() -> str:
    """Возвращает папку программы в AppData и создаёт её при необходимости."""
    base_dir = _profile_directory()
    try:
        os.makedirs(base_dir, exist_ok=True)
    except Exception as error:
        _debug_log(f"Ошибка получения каталога данных приложения: {error}")
    return base_dir

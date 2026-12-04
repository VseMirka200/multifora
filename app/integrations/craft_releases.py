"""Поиск последних стабильных выпусков движков Craft для Windows."""

from __future__ import annotations

import json
import re
from http.client import HTTPException
from threading import Lock
from time import time
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from app.infrastructure.app_data import _debug_log
from app.integrations.craft_install import ENGINES, VERSION, CraftError, EngineRelease

_request_lock = Lock()
_retry_at = 0.0


class ReleaseRateLimitError(CraftError):
    def __init__(self) -> None:
        super().__init__("GitHub временно ограничил проверку обновлений движков. Повторите попытку позже.")


def _rate_limit_deadline(error: HTTPError) -> float | None:
    """Отличает ограничение запросов от других ошибок GitHub и рассчитывает время ожидания."""
    if error.code not in (403, 429):
        return None

    headers = error.headers or {}
    retry_after = headers.get("Retry-After")
    remaining = headers.get("X-RateLimit-Remaining")
    if error.code == 403 and retry_after is None and remaining != "0" and "rate limit" not in str(error.reason).lower():
        try:
            body = error.read(4096)
        except (OSError, HTTPException, AttributeError):
            return None
        if b"rate limit" not in body.lower():
            return None

    now = time()
    deadlines = []
    for value, base in ((retry_after, now), (headers.get("X-RateLimit-Reset") if remaining == "0" else None, 0)):
        if value and value.isascii() and value.isdecimal() and len(value) <= 12:
            deadlines.append(base + int(value))
    deadline = max(deadlines, default=now)
    return deadline if deadline > now else now + 60


def _request_latest_release(request: Request) -> dict:
    global _retry_at
    with _request_lock:
        if time() < _retry_at:
            raise ReleaseRateLimitError()
        try:
            with urlopen(request, timeout=8) as response:
                return json.load(response)
        except HTTPError as error:
            with error:
                deadline = _rate_limit_deadline(error)
            if deadline is None:
                raise
            _retry_at = deadline
            raise ReleaseRateLimitError() from error


def version_key(version: str) -> tuple[int, ...]:
    return tuple(map(int, version.split(".")))


def fetch_latest_release(engine: str) -> EngineRelease:
    """Проверяет официальный выпуск и возвращает данные архива для установки."""
    if engine not in ENGINES:
        raise CraftError(f"Неизвестный движок: {engine}")
    request = Request(
        f"https://api.github.com/repos/storytold/{engine}/releases/latest",
        headers={"Accept": "application/vnd.github+json", "User-Agent": "Multifora"},
    )
    try:
        release = _request_latest_release(request)
        tag = release["tag_name"]
        if release.get("draft") or release.get("prerelease") or not re.fullmatch(rf"v{VERSION}", tag):
            raise ValueError("выпуск не является стабильной версией")
        name = f"{engine}-{tag[1:]}-windows-x64-portable.zip"
        asset = next((item for item in release["assets"] if item["name"] == name), None)
        if asset is None:
            raise ValueError("в выпуске нет переносимого ZIP для Windows x64")
        digest = re.fullmatch(r"sha256:([0-9a-f]{64})", asset.get("digest") or "")
        size = asset["size"]
        expected_url = f"https://github.com/storytold/{engine}/releases/download/{tag}/{name}"
        if digest is None or type(size) is not int or size <= 0 or asset["browser_download_url"] != expected_url:
            raise ValueError("GitHub не предоставил корректные URL, размер или SHA-256 архива")
        return EngineRelease(expected_url, size, digest[1])
    except HTTPError as error:
        raise CraftError(
            f"{engine}: GitHub вернул ошибку {error.code}. Повторите проверку обновлений позже."
        ) from error
    except (OSError, HTTPException) as error:
        # Подробности SSL нужны для диагностики, а в настройках достаточно короткого объяснения.
        _debug_log(f"{engine}: запрос обновлений GitHub завершился ошибкой: {error!r}", "WARNING")
        raise CraftError(
            f"{engine}: не удалось связаться с GitHub. "
            "Проверьте подключение к интернету и повторите проверку обновлений."
        ) from error
    except (KeyError, TypeError, ValueError, AttributeError) as error:
        raise CraftError(f"{engine}: не удалось проверить выпуск GitHub: {error}") from error

"""Метаданные стабильных Windows-релизов из официальных репозиториев Craft."""

from __future__ import annotations

import json
import re
from http.client import HTTPException
from urllib.request import Request, urlopen

from core.craft_install import ENGINES, VERSION, CraftError, EngineRelease


def version_key(version: str) -> tuple[int, ...]:
    return tuple(map(int, version.split(".")))


def fetch_latest_release(engine: str) -> EngineRelease:
    if engine not in ENGINES:
        raise CraftError(f"Неизвестный движок: {engine}")
    request = Request(
        f"https://api.github.com/repos/storytold/{engine}/releases/latest",
        headers={"Accept": "application/vnd.github+json", "User-Agent": "Multifora"},
    )
    try:
        with urlopen(request, timeout=8) as response:
            release = json.load(response)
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
    except (OSError, HTTPException, KeyError, TypeError, ValueError, AttributeError) as error:
        raise CraftError(f"{engine}: не удалось проверить выпуск GitHub: {error}") from error

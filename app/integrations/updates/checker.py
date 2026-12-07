"""Сравнивает версии Мультифоры и проверяет наличие установщика в официальном выпуске."""

import json
import os
import re
from typing import TypedDict
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from app.config.app_identity import APP_VERSION, RELEASES_LATEST_API, RELEASES_URL, TAGS_API

_INSTALLER_PREFIX = "Multifora-Setup-"
_MAX_INSTALLER_BYTES = 750 * 1024 * 1024
_MAX_CHECKSUM_BYTES = 4096
_RELEASE_TAG_PATTERN = re.compile(r"v[0-9]+(?:\.[0-9]+){2}(?:-[A-Za-z0-9][A-Za-z0-9.-]*)?\Z")
_RELEASE_ASSET_ROOT = f"{RELEASES_URL}/download"


class UpdateCheckResult(TypedDict):
    current_version: str
    latest_version: str
    comparison: int | None


class InstallerUpdateCheckResult(UpdateCheckResult):
    installer_available: bool


def _parse_version(version: str) -> tuple[int, ...]:
    if not version:
        return ()
    parts = re.findall(r"\d+", str(version))
    return tuple(int(p) for p in parts)


def compare_versions(current_version: str, latest_version: str) -> int | None:
    """Сравнивает числовые части версий. Возвращает −1, 0 или 1, а если в одной из версий нет чисел, то None."""
    cur = _parse_version(current_version)
    lat = _parse_version(latest_version)
    if not cur or not lat:
        return None

    max_len = max(len(cur), len(lat))
    cur = cur + (0,) * (max_len - len(cur))
    lat = lat + (0,) * (max_len - len(lat))
    if cur < lat:
        return -1
    if cur > lat:
        return 1
    return 0


def _fetch_json(url: str, timeout: int = 6):
    req = Request(
        url,
        headers={
            "Accept": "application/vnd.github+json",
            "User-Agent": "multifora-update-checker",
        },
    )
    with urlopen(req, timeout=timeout) as response:
        payload = response.read().decode("utf-8", errors="replace")
    return json.loads(payload)


def get_local_version() -> str:
    from_env = os.environ.get("MULTIFORA_VERSION")
    if from_env:
        return from_env.strip()

    return APP_VERSION or "unknown"


def _find_asset(release: dict, name: str) -> dict:
    assets = release.get("assets", [])
    if not isinstance(assets, list):
        raise RuntimeError("Некорректный список файлов выпуска.")
    for asset in assets:
        if isinstance(asset, dict) and asset.get("name") == name:
            return asset
    raise RuntimeError(f"В выпуске не найден файл {name}.")


def _validate_release_asset(asset: dict, *, tag: str, expected_name: str, max_bytes: int) -> None:
    expected_url = f"{_RELEASE_ASSET_ROOT}/{tag}/{expected_name}"
    url = asset.get("browser_download_url")
    if url != expected_url:
        raise RuntimeError("Файл обновления должен загружаться из официального GitHub Release.")
    size = asset.get("size")
    if isinstance(size, bool) or not isinstance(size, int) or not 0 < size <= max_bytes:
        raise RuntimeError("Некорректный или слишком большой файл обновления.")


def _release_tag(release: dict) -> str | None:
    tag = release.get("tag_name")
    if (
        isinstance(tag, str)
        and _RELEASE_TAG_PATTERN.fullmatch(tag)
        and not release.get("draft")
        and not release.get("prerelease")
    ):
        return tag
    return None


def _installer_assets(release: dict, tag: str) -> tuple[dict, dict]:
    installer_name = f"{_INSTALLER_PREFIX}{tag[1:]}.exe"
    checksum_name = f"{_INSTALLER_PREFIX}{tag[1:]}.sha256"
    installer_asset = _find_asset(release, installer_name)
    checksum_asset = _find_asset(release, checksum_name)
    _validate_release_asset(
        installer_asset,
        tag=tag,
        expected_name=installer_name,
        max_bytes=_MAX_INSTALLER_BYTES,
    )
    _validate_release_asset(
        checksum_asset,
        tag=tag,
        expected_name=checksum_name,
        max_bytes=_MAX_CHECKSUM_BYTES,
    )

    return installer_asset, checksum_asset


def _latest_version(timeout: int) -> tuple[str, bool]:
    try:
        release = _fetch_json(RELEASES_LATEST_API, timeout=timeout)
    except HTTPError as error:
        if error.code != 404:
            raise
        error.close()
    else:
        if isinstance(release, dict) and (tag := _release_tag(release)):
            try:
                _installer_assets(release, tag)
            except RuntimeError:
                return tag, False
            return tag, True

    # Тег позволяет сообщить о версии, но сам по себе не подтверждает наличие установщика.
    tags = _fetch_json(TAGS_API, timeout=timeout)
    if isinstance(tags, list):
        for item in tags:
            if (
                isinstance(item, dict)
                and isinstance(tag := item.get("name"), str)
                and re.fullmatch(r"v[0-9]+(?:\.[0-9]+){2}", tag)
            ):
                return tag, False

    raise RuntimeError("Не удалось получить выпуск или тег версии из GitHub.")


def fetch_github_latest(timeout: int = 6) -> str:
    return _latest_version(timeout)[0]


def _compare_update(current_version: str | None, latest_version: str) -> UpdateCheckResult:
    current = (current_version or "").strip() or get_local_version()
    return {
        "current_version": current,
        "latest_version": latest_version,
        "comparison": compare_versions(current, latest_version),
    }


def check_for_updates(current_version: str | None = None, timeout: int = 6) -> UpdateCheckResult:
    """Сравнивает текущую версию с выпуском или тегом GitHub."""
    return _compare_update(current_version, fetch_github_latest(timeout=timeout))


def check_for_installable_updates(current_version: str | None = None, timeout: int = 6) -> InstallerUpdateCheckResult:
    """Дополняет сравнение признаком наличия установщика и его контрольной суммы в выпуске."""
    latest_version, installer_available = _latest_version(timeout)
    return {**_compare_update(current_version, latest_version), "installer_available": installer_available}

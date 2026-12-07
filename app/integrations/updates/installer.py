"""Загрузка и запуск обновления Мультифоры в Windows."""

import hashlib
import hmac
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener

from app.config.app_identity import RELEASES_LATEST_API, REPO
from app.integrations.updates.checker import (
    _MAX_CHECKSUM_BYTES,
    _MAX_INSTALLER_BYTES,
    _fetch_json,
    _installer_assets,
    _release_tag,
    compare_versions,
    get_local_version,
)

_USER_AGENT = "multifora-updater"
_ALLOWED_DOWNLOAD_HOSTS = frozenset(
    {"github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"}
)


def automatic_updates_supported() -> bool:
    """Проверяет наличие файлов деинсталлятора в установленной версии для Windows."""
    if sys.platform != "win32" or not getattr(sys, "frozen", False):
        return False
    folder = Path(sys.executable).parent
    return any(
        uninstaller.is_file() and uninstaller.with_suffix(".dat").is_file()
        for uninstaller in folder.glob("unins[0-9][0-9][0-9].exe")
    )


def _approved_download_url(url: str) -> bool:
    try:
        parsed = urlsplit(url)
        if parsed.hostname == "github.com" and not parsed.path.startswith(f"/{REPO}/releases/download/"):
            return False
        return (
            parsed.scheme == "https"
            and parsed.hostname in _ALLOWED_DOWNLOAD_HOSTS
            and parsed.username is None
            and parsed.password is None
            and parsed.port in (None, 443)
            and bool(parsed.path)
        )
    except ValueError:
        return False


class _SafeReleaseRedirects(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not _approved_download_url(newurl):
            raise RuntimeError("Недопустимый адрес перенаправления при загрузке обновления.")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def _download(
    url: str,
    destination: Path,
    timeout: int = 30,
    *,
    max_bytes: int = _MAX_INSTALLER_BYTES,
    expected_size: int | None = None,
) -> None:
    if not _approved_download_url(url):
        raise RuntimeError("Недопустимый адрес загрузки обновления.")
    request = Request(url, headers={"User-Agent": _USER_AGENT})
    opener = build_opener(_SafeReleaseRedirects())
    total = 0
    with opener.open(request, timeout=timeout) as response, destination.open("wb") as output:
        while chunk := response.read(min(1024 * 1024, max_bytes - total + 1)):
            total += len(chunk)
            if total > max_bytes:
                raise RuntimeError("Превышен максимальный размер загружаемого обновления.")
            output.write(chunk)
    if expected_size is not None and total != expected_size:
        raise RuntimeError("Размер скачанного файла не соответствует данным GitHub Release.")


def _verify_checksum(installer: Path, checksum_file: Path) -> None:
    parts = checksum_file.read_text(encoding="utf-8").split()
    if len(parts) != 2 or not re.fullmatch(r"[0-9a-fA-F]{64}", parts[0]) or parts[1] != installer.name:
        raise RuntimeError("Контрольная сумма установщика имеет неверный формат или имя файла.")
    expected = parts[0].lower()
    digest = hashlib.sha256()
    with installer.open("rb") as source:
        while chunk := source.read(1024 * 1024):
            digest.update(chunk)
    if not hmac.compare_digest(expected, digest.hexdigest()):
        raise RuntimeError("Контрольная сумма загруженного установщика не совпадает.")


def download_and_launch_latest_installer(timeout: int = 30, *, expected_tag: str | None = None) -> str:
    """Проверяет версию, размер и контрольную сумму, затем запускает установщик.

    При ошибке загрузки, проверки или запуска удаляет временную папку.
    После успешного запуска оставляет файлы установщику и возвращает его имя.
    """
    if not automatic_updates_supported():
        raise RuntimeError("Автоматическое обновление доступно только в установленной Windows-версии.")
    release = _fetch_json(RELEASES_LATEST_API, timeout=timeout)
    if not isinstance(release, dict):
        raise RuntimeError("Некорректный ответ GitHub о последнем выпуске.")
    tag = _release_tag(release)
    if tag is None:
        raise RuntimeError("Некорректный тег GitHub Release.")
    if expected_tag is not None and tag != expected_tag:
        raise RuntimeError("Версия обновления изменилась. Сначала проверьте обновления ещё раз.")
    if compare_versions(get_local_version(), tag) != -1:
        raise RuntimeError("Доступная версия не новее установленной программы.")

    installer_asset, checksum_asset = _installer_assets(release, tag)
    installer_name = installer_asset["name"]
    checksum_name = checksum_asset["name"]
    installer_url = installer_asset["browser_download_url"]
    checksum_url = checksum_asset["browser_download_url"]

    download_dir = Path(tempfile.mkdtemp(prefix="multifora-update-"))
    launched = False
    try:
        installer_path = download_dir / installer_name
        checksum_path = download_dir / checksum_name
        _download(
            installer_url,
            installer_path,
            timeout,
            max_bytes=_MAX_INSTALLER_BYTES,
            expected_size=installer_asset["size"],
        )
        _download(
            checksum_url,
            checksum_path,
            timeout,
            max_bytes=_MAX_CHECKSUM_BYTES,
            expected_size=checksum_asset["size"],
        )
        _verify_checksum(installer_path, checksum_path)

        subprocess.Popen(
            [
                str(installer_path),
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/CLOSEAPPLICATIONS",
            ],
            close_fds=True,
        )
        launched = True
        return installer_name
    finally:
        if not launched:
            shutil.rmtree(download_dir, ignore_errors=True)

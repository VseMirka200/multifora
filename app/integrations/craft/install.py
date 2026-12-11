"""Загрузка, проверка и установка отдельных движков Craft."""

from __future__ import annotations

import hashlib
import json
import os
import re
import tempfile
from collections.abc import Callable
from dataclasses import dataclass
from http.client import HTTPException
from pathlib import Path, PurePosixPath
from threading import Lock
from urllib.request import urlopen
from zipfile import BadZipFile, ZipFile

from app.infrastructure.assets import application_root

ENGINE_NAMES = {
    "pdfcraft": "PdfCraft",
    "wordcraft": "WordCraft",
    "deckcraft": "DeckCraft",
    "gridcraft": "GridCraft",
    "photocraft": "PhotoCraft",
    "vectorcraft": "VectorCraft",
}
ENGINES = tuple(ENGINE_NAMES)
VERSION = r"[0-9]+\.[0-9]+\.[0-9]+"
# Короткие имена папок помогают уложиться в ограничение Inno Setup 6 на длину пути.
BUNDLE_KEY_LENGTH = 24
_INSTALL_LOCKS = {engine: Lock() for engine in ENGINES}
_CORE_LICENSE_FILES = ("LICENSE-MIT", "LICENSE-APACHE", "NOTICE")
_FOXIT_LICENSE = "licenses/pdf-backend/hayro-interpret/assets/LICENSE_FOXIT"
_ASSETS_REFERENCE = re.compile(r"(?<![\w/.-])ASSETS\.md\b")


class CraftError(RuntimeError):
    """Движок недоступен или операция Craft завершилась ошибкой."""


@dataclass(frozen=True)
class EngineRelease:
    """Описывает архив движка и ожидаемые размер и SHA-256 для проверки загрузки."""

    url: str
    size: int
    sha256: str


def read_engine_releases(manifest: Path) -> dict[str, EngineRelease]:
    """Читает записи поддерживаемых движков. При ошибке манифеста поднимает CraftError."""
    try:
        data = json.loads(manifest.read_text(encoding="utf-8"))
        return {engine: EngineRelease(**data[engine]) for engine in ENGINES}
    except (OSError, ValueError, TypeError, KeyError) as error:
        raise CraftError(f"Не удалось прочитать манифест движков Craft: {error}") from error


def release_version(engine: str, release: EngineRelease) -> str | None:
    match = re.fullmatch(
        rf"https://github\.com/storytold/{engine}/releases/download/v({VERSION})/"
        rf"{engine}-\1-windows-x64-portable\.zip",
        release.url,
    )
    return match[1] if match else None


def find_cli(directory: Path, engine: str) -> Path | None:
    """Ищет CLI внутри каталога. Несколько подходящих файлов считаются ошибкой упаковки."""
    matches = [path for path in directory.rglob(f"{engine}-cli.exe") if path.is_file()]
    if len(matches) > 1:
        raise CraftError(f"{engine}: найдено несколько копий CLI в {directory}.")
    return matches[0].resolve() if matches else None


def _download(
    release: EngineRelease,
    archive: Path,
    engine: str,
    checkpoint: Callable[[], None],
    status: Callable[[str], None],
) -> None:
    digest = hashlib.sha256()
    received = 0
    next_percent = 10
    status(f"Загрузка {engine} ({release.size / 1024**2:.0f} МиБ)")
    with urlopen(release.url, timeout=30) as response, archive.open("wb") as output:
        while True:
            checkpoint()
            chunk = response.read(1024 * 1024)
            if not chunk:
                break
            received += len(chunk)
            if received > release.size:
                raise CraftError(f"{engine}: размер архива превышает указанный в манифесте.")
            output.write(chunk)
            digest.update(chunk)
            percent = received * 100 // release.size
            if percent >= next_percent:
                status(f"Загрузка {engine}: {percent}%")
                next_percent = percent + 10
    if received != release.size or digest.hexdigest() != release.sha256:
        raise CraftError(f"{engine}: размер или контрольная сумма архива не совпали с манифестом.")


def _has_license_file(path: Path) -> bool:
    return path.is_file() and path.stat().st_size > 0


def _extra_license_files(engine: str, documents: str) -> list[str]:
    files = ["ASSETS.md"] if _ASSETS_REFERENCE.search(documents) else []
    if engine == "pdfcraft" and _FOXIT_LICENSE in documents:
        files.append(_FOXIT_LICENSE)
    return files


def engine_licenses_missing(cli: Path, engine: str) -> bool:
    directory = cli.parent
    if any(not _has_license_file(directory / name) for name in (*_CORE_LICENSE_FILES, "ATTRIBUTION.md")):
        return True
    documents = (directory / "NOTICE").read_text(encoding="utf-8")
    documents += (directory / "ATTRIBUTION.md").read_text(encoding="utf-8")
    return any(not _has_license_file(directory / name) for name in _extra_license_files(engine, documents))


def _read_or_restore_license(
    directory: Path, name: str, engine: str, version: str, checkpoint: Callable[[], None]
) -> str:
    path = directory / name
    if _has_license_file(path):
        return path.read_text(encoding="utf-8")
    checkpoint()
    reference = application_root() / "licenses" / "craft" / engine / version / name
    limit = 1024 * 1024
    if reference.is_file():
        content = reference.read_bytes()
    else:
        url = f"https://raw.githubusercontent.com/storytold/{engine}/v{version}/{name}"
        with urlopen(url, timeout=15) as response:
            content = response.read(limit + 1)
    if not content.strip() or len(content) > limit:
        raise CraftError(f"{engine}: не удалось получить {name} из тега v{version}.")
    decoded = content.decode("utf-8")
    checkpoint()
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".license-", delete=False) as stream:
            temporary = Path(stream.name)
            stream.write(content)
        if not _has_license_file(path):
            os.replace(temporary, path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)
    return decoded


def complete_engine_licenses(
    cli: Path, engine: str, version: str, *, checkpoint: Callable[[], None], repair: bool = False
) -> None:
    """Добавляет недостающие лицензии из выпуска той версии движка, которая установлена."""
    directory = cli.parent
    try:
        for name in _CORE_LICENSE_FILES:
            if _has_license_file(directory / name):
                continue
            if not repair:
                raise CraftError(f"{engine}: в официальном архиве отсутствует {name}.")
            _read_or_restore_license(directory, name, engine, version, checkpoint)

        notice = (directory / "NOTICE").read_text(encoding="utf-8")
        attribution = _read_or_restore_license(directory, "ATTRIBUTION.md", engine, version, checkpoint)
        for name in _extra_license_files(engine, f"{notice}\n{attribution}"):
            _read_or_restore_license(directory, name, engine, version, checkpoint)
    except (OSError, HTTPException, UnicodeError) as error:
        raise CraftError(f"{engine}: не удалось сохранить лицензии v{version}: {error}") from error


def install_engine(
    engine: str,
    release: EngineRelease,
    destination: Path,
    *,
    checkpoint: Callable[[], None],
    status: Callable[[str], None],
) -> Path:
    """Проверяет архив и переносит в кеш только полностью готовую папку движка."""
    lock = _INSTALL_LOCKS[engine]
    while not lock.acquire(timeout=0.2):
        checkpoint()
    try:
        checkpoint()
        version = release_version(engine, release)
        installed = find_cli(destination, engine)
        if installed is not None:
            if version is not None:
                complete_engine_licenses(installed, engine, version, checkpoint=checkpoint, repair=True)
            return installed

        destination.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix=".download-", dir=destination.parent) as directory:
            temporary = Path(directory)
            archive = temporary / "package.zip"
            content = temporary / "package"
            _download(release, archive, engine, checkpoint, status)
            status(f"Распаковка {engine}")
            with ZipFile(archive) as package:
                for member in package.infolist():
                    checkpoint()
                    if PurePosixPath(member.filename).name.lower() != f"{engine}.exe":
                        package.extract(member, content)
            cli = find_cli(content, engine)
            if cli is None:
                raise CraftError(f"{engine}: в пакете отсутствует {engine}-cli.exe.")
            if version is not None:
                complete_engine_licenses(cli, engine, version, checkpoint=checkpoint)
            cli_relative = cli.relative_to(content.resolve())
            checkpoint()
            try:
                os.rename(content, destination)
            except OSError:
                # Другая копия приложения могла установить тот же пакет.
                installed = find_cli(destination, engine)
                if installed is not None:
                    if version is not None:
                        complete_engine_licenses(installed, engine, version, checkpoint=checkpoint, repair=True)
                    return installed
                raise
            return (destination / cli_relative).resolve()
    except (OSError, HTTPException, BadZipFile, ValueError) as error:
        raise CraftError(f"{engine}: не удалось установить движок: {error}") from error
    finally:
        lock.release()

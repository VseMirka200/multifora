"""Загрузка переносимых пакетов Craft, используемых для конвертации."""

from __future__ import annotations

import hashlib
import os
import tempfile
from collections.abc import Callable
from dataclasses import dataclass
from http.client import HTTPException
from pathlib import Path, PurePosixPath
from threading import Lock
from urllib.request import urlopen
from zipfile import BadZipFile, ZipFile

ENGINES = ("pdfcraft", "wordcraft", "deckcraft", "gridcraft", "photocraft", "vectorcraft")
_INSTALL_LOCKS = {engine: Lock() for engine in ENGINES}


class CraftError(RuntimeError):
    """Движок недоступен или операция Craft завершилась ошибкой."""


@dataclass(frozen=True)
class EngineRelease:
    url: str
    size: int
    sha256: str


def find_cli(directory: Path, engine: str) -> Path | None:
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
    status(f"Загрузка {engine} ({release.size / 1024**2:.0f} МиБ)…")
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


def install_engine(
    engine: str,
    release: EngineRelease,
    destination: Path,
    *,
    checkpoint: Callable[[], None],
    status: Callable[[str], None],
) -> Path:
    """Публикует полностью распакованный CLI в кеше одной операцией."""
    lock = _INSTALL_LOCKS[engine]
    while not lock.acquire(timeout=0.2):
        checkpoint()
    try:
        checkpoint()
        installed = find_cli(destination, engine)
        if installed is not None:
            return installed

        destination.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix=".download-", dir=destination.parent) as directory:
            temporary = Path(directory)
            archive = temporary / "package.zip"
            content = temporary / "package"
            _download(release, archive, engine, checkpoint, status)
            status(f"Распаковка {engine}…")
            with ZipFile(archive) as package:
                for member in package.infolist():
                    checkpoint()
                    if PurePosixPath(member.filename).name.lower() != f"{engine}.exe":
                        package.extract(member, content)
            cli = find_cli(content, engine)
            if cli is None:
                raise CraftError(f"{engine}: в пакете отсутствует {engine}-cli.exe.")
            cli_relative = cli.relative_to(content.resolve())
            checkpoint()
            try:
                os.rename(content, destination)
            except OSError:
                # Другая копия приложения могла установить тот же пакет.
                installed = find_cli(destination, engine)
                if installed is not None:
                    return installed
                raise
            return (destination / cli_relative).resolve()
    except (OSError, HTTPException, BadZipFile, ValueError) as error:
        raise CraftError(f"{engine}: не удалось установить движок: {error}") from error
    finally:
        lock.release()

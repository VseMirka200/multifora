"""Выбирает тег автоматического выпуска и задаёт версию на этапе сборки."""

import argparse
import re
import subprocess
from pathlib import Path

_VERSION = r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
_TAG = re.compile(rf"v{_VERSION}")
_APP_VERSION = re.compile(rf'^APP_VERSION = "{_VERSION}"$', re.MULTILINE)
_IDENTITY = Path("app/config/app_identity.py")


def select_release_tag(source: str, tags: list[str], current_tags: list[str]) -> str:
    """Повторно использует тег текущего коммита или выбирает следующую версию."""
    base = _APP_VERSION.search(source)
    if base is None:
        raise ValueError("APP_VERSION должна иметь формат X.Y.Z")
    version = tuple(map(int, base.groups()))
    current = [tuple(map(int, match.groups())) for tag in current_tags if (match := _TAG.fullmatch(tag))]
    if current and max(current) >= version:
        version = max(current)
    else:
        versions = [tuple(map(int, match.groups())) for tag in tags if (match := _TAG.fullmatch(tag))]
        if versions and max(versions) >= version:
            major, minor, patch = max(versions)
            version = (major, minor, patch + 1)
    return "v" + ".".join(map(str, version))


def stamp_version(source: str, tag: str) -> str:
    if not _TAG.fullmatch(tag):
        raise ValueError("Тег выпуска должен иметь формат vX.Y.Z")
    updated, count = _APP_VERSION.subn(f'APP_VERSION = "{tag[1:]}"', source)
    if count != 1:
        raise ValueError("Не удалось однозначно определить APP_VERSION")
    return updated


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stamp", metavar="TAG")
    args = parser.parse_args()
    try:
        source = _IDENTITY.read_text(encoding="utf-8")
        if args.stamp:
            _IDENTITY.write_text(stamp_version(source, args.stamp), encoding="utf-8", newline="\n")
        else:
            tags = subprocess.check_output(["git", "tag", "--list", "v*"], text=True, encoding="utf-8")
            current = subprocess.check_output(["git", "tag", "--points-at", "HEAD"], text=True, encoding="utf-8")
            print(select_release_tag(source, tags.splitlines(), current.splitlines()))
    except ValueError as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()

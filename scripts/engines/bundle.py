"""Собирает версии движков Craft из манифеста для установщика, который работает без сети."""

import hashlib
import re
import sys
from pathlib import Path

from app.integrations.craft.install import (
    BUNDLE_KEY_LENGTH,
    CraftError,
    install_engine,
    read_engine_releases,
    release_version,
)


def bundle_engines(manifest: Path, output: Path) -> str:
    """Собирает проверенные движки в отдельную папку для этого манифеста."""
    releases = read_engine_releases(manifest)
    bundle_key = hashlib.sha256(manifest.read_bytes()).hexdigest()[:BUNDLE_KEY_LENGTH]
    for engine, release in releases.items():
        if not (
            isinstance(release.url, str)
            and release_version(engine, release)
            and type(release.size) is int
            and release.size > 0
            and isinstance(release.sha256, str)
            and re.fullmatch(r"[a-f0-9]{64}", release.sha256)
        ):
            raise CraftError(f"{engine}: некорректная запись в манифесте установщика.")
        install_engine(
            engine,
            release,
            output / bundle_key / engine / release.sha256[:BUNDLE_KEY_LENGTH],
            checkpoint=lambda: None,
            status=lambda message: print(message, file=sys.stderr, flush=True),
        )
    return bundle_key


def main() -> int:
    manifest = Path("dist/Multifora/_internal/engines/releases.json")
    try:
        print(bundle_engines(manifest, Path("dist/installer-engines")))
    except (CraftError, OSError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

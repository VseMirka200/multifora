"""Метаданные для полей шаблонов имён."""

import os
from datetime import datetime
from functools import lru_cache

from PIL import Image

from app.domain.file_types import FILE_TYPE_EXTENSIONS
from app.domain.rename_templates import IMAGE_FIELDS


@lru_cache(maxsize=256)
def _image_metadata(path: str, _revision: tuple[int, int, int, int]) -> dict[str, str]:
    try:
        with open(path, "rb") as source, Image.open(source) as image:
            width, height = image.size
            raw_date = None
            try:
                exif = image.getexif()
                photo = exif.get_ifd(34665)
                raw_date = photo.get(36867) or photo.get(36868) or exif.get(36867) or exif.get(306)
            except (OSError, TypeError, ValueError):
                pass
    except (OSError, TypeError, ValueError, Image.DecompressionBombError):
        return {}
    values = {"width": str(width), "height": str(height)}
    if isinstance(raw_date, str):
        try:
            values["exif_date"] = datetime.strptime(raw_date.strip("\x00"), "%Y:%m:%d %H:%M:%S").date().isoformat()
        except ValueError:
            pass
    return values


def rename_metadata(path: str, fields: frozenset[str], *, is_file: bool) -> dict[str, str]:
    values = {}
    if "parent" in fields:
        values["parent"] = os.path.basename(os.path.dirname(os.path.normpath(path)))
    if not fields - {"parent"}:
        return values
    try:
        info = os.stat(path)
    except OSError:
        return values
    if is_file and "size" in fields:
        values["size"] = str(info.st_size)
    if fields & {"modified", "file_date"}:
        date = datetime.fromtimestamp(info.st_mtime).date().isoformat()
        values.update(modified=date, file_date=date)
    if "created" in fields:
        values["created"] = datetime.fromtimestamp(getattr(info, "st_birthtime", info.st_ctime)).date().isoformat()
    if is_file and fields & IMAGE_FIELDS and os.path.splitext(path)[1].lower() in FILE_TYPE_EXTENSIONS["image"]:
        revision = (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns)
        values.update(_image_metadata(path, revision))
    return values

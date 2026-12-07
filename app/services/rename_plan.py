"""Один расчёт новых имён для предпросмотра и обработки.

Занятые имена учитываются при составлении плана. Если два файла меняются именами,
рабочий поток сначала перемещает их под временные имена.
"""

from __future__ import annotations

import os
from collections.abc import Callable, Sequence

from app.domain.file_models import OperationSource
from app.infrastructure.filesystem import normalized_path_key as path_key
from app.services.rename_validation import _windows_name_error


def resolve_rename_targets(
    files: Sequence[OperationSource],
    new_names: Sequence[str],
    *,
    exists: Callable[[str], bool] = os.path.lexists,
) -> list[str]:
    """Подбирает полные пути с учётом занятых имён и порядка файлов во всём списке."""
    if len(files) != len(new_names):
        raise ValueError("Количество файлов и новых имён не совпадает")
    originals = [str(item.path) for item in files]
    keys = [path_key(path) for path in originals]
    if len(set(keys)) != len(keys):
        raise ValueError("Один файл добавлен в переименование несколько раз")

    requested = []
    for item, name in zip(files, new_names, strict=True):
        name = str(name)
        error = _windows_name_error(name)
        if error:
            raise ValueError(f"Недопустимое имя «{name}»: {error}")
        requested.append(os.path.join(str(item.folder), name))

    # Путь можно занять повторно только тогда, когда другой файл действительно уйдёт с него.
    vacated = {source_key for source_key, target in zip(keys, requested, strict=True) if source_key != path_key(target)}
    reserved: set[str] = set()
    result: list[str] = []
    for own_key, target in zip(keys, requested, strict=True):
        stem, extension = os.path.splitext(target)
        candidate = target
        number = 0
        while True:
            key = path_key(candidate)
            unavailable = key in reserved or (key != own_key and key not in vacated and exists(candidate))
            if not unavailable:
                break
            number += 1
            if number > 10000:
                raise ValueError(f"Не удалось найти свободное имя для {target}")
            candidate = f"{stem}_{number}{extension}"
            if _windows_name_error(os.path.basename(candidate)):
                raise ValueError(f"Невозможно подобрать свободное имя для {target}")
        result.append(candidate)
        reserved.add(key)
    return result

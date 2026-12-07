"""Переименование группы файлов, в том числе обмен именами между ними."""

from __future__ import annotations

import os
import uuid
from collections.abc import Callable, Sequence

from app.infrastructure.filesystem import normalized_path_key as path_key


def _move_without_overwriting(source: str, target: str) -> None:
    if path_key(source) != path_key(target) and os.path.lexists(target):
        raise FileExistsError(f"Целевой путь уже занят: {target}")
    os.rename(source, target)


def _temp_path(source: str) -> str:
    folder = os.path.dirname(source)
    while True:
        candidate = os.path.join(folder, f".__multifora_{uuid.uuid4().hex}.tmp")
        if not os.path.lexists(candidate):
            return candidate


def rename_batch(
    sources: Sequence[str],
    targets: Sequence[str],
    *,
    cancelled: Callable[[], bool] = lambda: False,
    on_done: Callable[[int], None] = lambda _index: None,
) -> tuple[list[tuple[int, str]], list[tuple[int, Exception]]]:
    """Возвращает новые пути и ошибки с номерами файлов в исходном списке.

    При отмене независимых переименований уже завершённые изменения сохраняются.
    Если файлы занимают имена друг друга, сначала перемещает их под временные имена.
    При ошибке или отмене такого переименования пытается вернуть исходные имена.
    Если вернуть имя не удалось, в первом списке остаётся фактический путь файла,
    а во втором сохраняется ошибка отката. Вызов `on_done` сообщает о завершении
    шага и может предшествовать откату всей связанной группы.
    """
    if len(sources) != len(targets):
        raise ValueError("Размеры списков файлов и целевых имён различаются")
    moves = []
    for source, target in zip(sources, targets, strict=True):
        source_key, target_key = path_key(source), path_key(target)
        if source_key != target_key:
            moves.append((source_key, target_key))
    vacated_sources = {source for source, _target in moves}
    dependencies = any(target in vacated_sources for _source, target in moves)
    successes: list[tuple[int, str]] = []
    errors: list[tuple[int, Exception]] = []
    if not dependencies:
        for index, (source, target) in enumerate(zip(sources, targets, strict=True)):
            if cancelled():
                break
            try:
                _move_without_overwriting(source, target)
                successes.append((index, target))
            except OSError as exc:
                errors.append((index, exc))
            on_done(index)
        return successes, errors

    temporary: dict[int, str] = {}
    placed: list[int] = []
    failure: tuple[int, Exception] | None = None
    current_index = 0
    try:
        for index, source in enumerate(sources):
            current_index = index
            if cancelled():
                raise InterruptedError("Операция отменена пользователем")
            if os.path.normpath(source) == os.path.normpath(targets[index]):
                continue
            temp = _temp_path(source)
            _move_without_overwriting(source, temp)
            temporary[index] = temp

        for index, (_source, target) in enumerate(zip(sources, targets, strict=True)):
            current_index = index
            if cancelled():
                raise InterruptedError("Операция отменена пользователем")
            if index in temporary:
                _move_without_overwriting(temporary[index], target)
                placed.append(index)
            successes.append((index, target))
            on_done(index)
        return successes, []
    except OSError as exc:
        if not (isinstance(exc, InterruptedError) and cancelled()):
            failure = (current_index, exc)

    # Освобождаем конечные пути: некоторые из них понадобятся как исходные имена при откате.
    if failure is not None:
        errors.append(failure)
    successes.clear()
    remaining_targets: set[int] = set()
    for index in reversed(placed):
        try:
            _move_without_overwriting(targets[index], temporary[index])
        except OSError as exc:
            errors.append((index, exc))
            remaining_targets.add(index)
    for index, temp in reversed(list(temporary.items())):
        if not os.path.lexists(temp):
            continue
        try:
            _move_without_overwriting(temp, sources[index])
            del temporary[index]
        except OSError as exc:
            errors.append((index, exc))
    # Передаём окну фактические пути, чтобы пользователь мог найти файлы после ошибки.
    for index, target in enumerate(targets):
        if index in remaining_targets and os.path.lexists(target):
            successes.append((index, target))
        elif index in temporary and os.path.lexists(temporary[index]):
            successes.append((index, temporary[index]))
    return successes, errors

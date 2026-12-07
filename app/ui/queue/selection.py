"""Определяет, какие файлы обрабатывать при отметках и включённых фильтрах."""

from collections.abc import Callable, Iterable
from dataclasses import dataclass

from app.domain.file_models import FileItem


@dataclass(frozen=True, slots=True)
class QueueSelection:
    """Хранит видимые элементы для обработки и число отмеченных строк, скрытых фильтром."""

    items: tuple[FileItem, ...]
    hidden_checked: int

    def files_only(self) -> list[FileItem]:
        return [item for item in self.items if getattr(item, "is_file", False)]


def resolve_selection(
    files: Iterable[FileItem],
    visible_files: Iterable[FileItem] | None,
    is_checked: Callable[[FileItem], bool],
) -> QueueSelection:
    """Берёт видимые отмеченные строки. Все видимые строки берутся при отсутствии отметок во всей очереди."""
    queue = tuple(files)
    visible = queue if visible_files is None else tuple(visible_files)
    checked = {id(item) for item in queue if is_checked(item)}
    if not checked:
        return QueueSelection(visible, 0)
    items = tuple(item for item in visible if id(item) in checked)
    return QueueSelection(items, len(checked - {id(item) for item in items}))


def operation_file_items(files, *, files_only=False, visible_files=None, is_checked=None):
    """Возвращает выбранные элементы и при необходимости исключает папки."""
    checked = is_checked if is_checked is not None else lambda item: getattr(item, "checked", False)
    selection = resolve_selection(files, visible_files, checked)
    return selection.files_only() if files_only else list(selection.items)

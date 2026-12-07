"""Правила выбора документов, страниц и формата результата при объединении."""

from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from app.domain.craft_routes import MERGE_EXTENSIONS
from app.domain.operation_requests import FileStamp, MergeRequest


@dataclass(frozen=True, slots=True)
class MergePlan:
    """Хранит исходники и порядок страниц до выбора имени результата."""

    paths: tuple[str, ...]
    source_stamps: tuple[FileStamp, ...]
    page_order: tuple[tuple[int, int], ...]
    output_formats: tuple[str, ...]

    def request(self, output_path: str) -> MergeRequest:
        output_format = Path(output_path).suffix.lower().removeprefix(".")
        if output_format not in self.output_formats:
            raise ValueError(f"Формат {output_format} не подходит для выбранных документов и страниц")
        return MergeRequest(output_format, output_path, self.page_order, self.source_stamps)


def plan_merge(
    paths: Sequence[str],
    *,
    page_order: tuple[tuple[int, int], ...] = (),
    source_stamps: tuple[FileStamp, ...] = (),
) -> MergePlan | None:
    """Проверяет входные файлы и определяет, в какой формат их можно объединить."""
    extensions = {Path(path).suffix.lower() for path in paths}
    if len(paths) < 2 or not extensions <= MERGE_EXTENSIONS:
        return None
    # В DOCX можно объединять целые документы. Для отдельных страниц нужен PDF.
    formats = ("docx", "pdf") if extensions == {".docx"} and not page_order else ("pdf",)
    return MergePlan(tuple(paths), source_stamps, page_order, formats)

"""Результаты файловых операций и сведения о проблемах отдельных файлов."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import NotRequired, TypedDict

from app.domain.file_models import FileItem, OperationSource
from app.domain.operation_requests import PageExportProgress


class OperationIssue(TypedDict):
    """Описывает проблему с файлом или со всей операцией."""

    message: str
    path: NotRequired[str | None]
    name: NotRequired[str]
    explanation: NotRequired[str]
    retryable: NotRequired[bool]
    page_export: NotRequired[PageExportProgress]


@dataclass(frozen=True, slots=True)
class CompressionSize:
    path: str
    before: int
    after: int


@dataclass(slots=True)
class OperationResult:
    """Собирает всё, что окно получит после обработки: файлы, проблемы и отметку об отмене."""

    new_files: list[FileItem] = field(default_factory=list)
    updated_files: list[tuple[OperationSource, str]] = field(default_factory=list)
    errors: list[OperationIssue] = field(default_factory=list)
    warnings: list[OperationIssue] = field(default_factory=list)
    cancelled: bool = False
    compression_sizes: list[CompressionSize] = field(default_factory=list)

    @property
    def outcome(self) -> str:
        """Выбирает итог для окна и журнала. Отмена важнее остальных признаков."""
        if self.cancelled:
            return "cancelled"
        if self.errors:
            return "partial" if self.new_files or self.updated_files else "failed"
        return "warning" if self.warnings else "success"

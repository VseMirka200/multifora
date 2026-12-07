"""Данные, которые окно передаёт фоновой операции при запуске."""

from dataclasses import dataclass, replace
from typing import ClassVar

type FileStamp = tuple[int, int, int, int]


@dataclass(frozen=True, slots=True)
class PageExportProgress:
    """Хранит метки исходника и готовых страниц. Каждая запись содержит индекс с нуля, путь и метку файла."""

    source: str
    source_stamp: FileStamp
    pages: tuple[tuple[int, str, FileStamp], ...]


@dataclass(frozen=True, slots=True)
class RenameRequest:
    """Пары исходных путей и новых имён для пакетного переименования."""

    kind: ClassVar[str] = "rename"
    pairs: tuple[tuple[str, str], ...]

    def for_retry(self, paths: list[str]) -> "RenameRequest":
        """Готовит повтор с теми же новыми именами только для файлов из списка путей."""
        names = dict(self.pairs)
        return replace(self, pairs=tuple((path, names[path]) for path in paths if path in names))


@dataclass(frozen=True, slots=True)
class ConversionRequest:
    """Задаёт форматы и размещение результатов.

    В режиме `sample` поток пробует обработать первый файл, а при экспорте страниц берёт только первую страницу.
    """

    kind: ClassVar[str] = "convert"
    conversion_type: str
    target_format: str
    output_mode: str
    output_dir: str
    sample: bool = False
    source_format: str | None = None
    page_exports: tuple[PageExportProgress, ...] = ()


@dataclass(frozen=True, slots=True)
class CompressionRequest:
    """Параметры сжатия и размещения результата."""

    kind: ClassVar[str] = "compress"
    level: int
    compression_type: str
    pdf_method: str
    replace_pdf: bool
    image_output_mode: str
    image_output_dir: str
    pdf_output_dir: str = ""


@dataclass(frozen=True, slots=True)
class MergeRequest:
    """Задаёт формат и путь результата объединения.

    Пары `page_order` содержат индексы документа и страницы с нуля. Пустой порядок
    означает объединение документов целиком. `source_stamps` идут в порядке исходников.
    """

    kind: ClassVar[str] = "merge"
    output_format: str
    output_path: str
    page_order: tuple[tuple[int, int], ...] = ()
    source_stamps: tuple[FileStamp, ...] = ()


OperationRequest = RenameRequest | ConversionRequest | CompressionRequest | MergeRequest

"""Улучшение оформления редактируемого DOCX по стилям, извлечённым из исходного PDF."""

from __future__ import annotations

import re
import tempfile
from dataclasses import dataclass
from html.parser import HTMLParser
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile

_W_NS = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
_W = f"{{{_W_NS}}}"
_TOKEN = re.compile(r"\w+|[^\w\s]+", re.UNICODE)
_SIZE = re.compile(r"^([0-9]+(?:\.[0-9]+)?)\s*pt$", re.IGNORECASE)
_MAX_STYLE_TOKENS = 1_000_000


@dataclass(frozen=True, slots=True)
class TextStyle:
    """Форматирование одного фрагмента текста, прочитанное из HTML PdfCraft."""

    family: str | None = None
    size_pt: float | None = None
    bold: bool = False
    italic: bool = False
    color: str = "000000"
    has_style: bool = False
    bold_specified: bool = False
    italic_specified: bool = False
    color_specified: bool = False


class _RichTextParser(HTMLParser):
    """Собирает слова и стили из HTML-фрагментов, возвращаемых text_extract."""

    def __init__(self, token_limit: int = _MAX_STYLE_TOKENS) -> None:
        super().__init__(convert_charrefs=True)
        self._stack: list[tuple[str, TextStyle]] = [("", TextStyle())]
        self.tokens: list[tuple[str, TextStyle]] = []
        self.token_limit = token_limit
        self.truncated = False

    @staticmethod
    def _css(value: str) -> dict[str, str]:
        result: dict[str, str] = {}
        for declaration in value.split(";"):
            name, separator, content = declaration.partition(":")
            if separator:
                result[name.strip().lower()] = content.strip()
        return result

    @staticmethod
    def _family(value: str | None) -> str | None:
        if not value:
            return None
        first = value.split(",", 1)[0].strip()
        if len(first) >= 2 and first[0] == first[-1] and first[0] in {"'", '"'}:
            first = first[1:-1]
        first = first.strip()
        return first[:255] or None

    @staticmethod
    def _colour(value: str | None) -> str | None:
        if not value:
            return None
        value = value.strip()
        if re.fullmatch(r"#[0-9a-fA-F]{6}", value):
            return value[1:].upper()
        if re.fullmatch(r"#[0-9a-fA-F]{3}", value):
            return "".join(char * 2 for char in value[1:]).upper()
        return None

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        style = self._stack[-1][1]
        current = {
            "family": style.family,
            "size_pt": style.size_pt,
            "bold": style.bold,
            "italic": style.italic,
            "color": style.color,
            "has_style": style.has_style,
            "bold_specified": style.bold_specified,
            "italic_specified": style.italic_specified,
            "color_specified": style.color_specified,
        }
        attributes = dict(attrs)
        css = self._css(attributes.get("style") or "")
        family = self._family(css.get("font-family"))
        if family:
            current["family"] = family
            current["has_style"] = True
        size = _SIZE.fullmatch(css.get("font-size", ""))
        if size:
            current["size_pt"] = float(size.group(1))
            current["has_style"] = True
        colour = self._colour(css.get("color"))
        if colour:
            current["color"] = colour
            current["color_specified"] = True
            current["has_style"] = True
        weight = css.get("font-weight", "").lower()
        if weight:
            current["bold"] = weight in {"bold", "bolder"} or (
                weight.isdigit() and int(weight) >= 600
            )
            current["bold_specified"] = True
            current["has_style"] = True
        font_style = css.get("font-style", "").lower()
        if font_style:
            current["italic"] = font_style in {"italic", "oblique"}
            current["italic_specified"] = True
            current["has_style"] = True
        if tag in {"strong", "b"}:
            current["bold"] = True
            current["bold_specified"] = True
            current["has_style"] = True
        elif tag in {"em", "i"}:
            current["italic"] = True
            current["italic_specified"] = True
            current["has_style"] = True
        self._stack.append((tag, TextStyle(**current)))

    def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        self.handle_starttag(tag, attrs)
        self.handle_endtag(tag)

    def handle_endtag(self, tag: str) -> None:
        for index in range(len(self._stack) - 1, 0, -1):
            if self._stack[index][0] == tag:
                del self._stack[index:]
                break

    def handle_data(self, data: str) -> None:
        style = self._stack[-1][1]
        for token in _TOKEN.findall(data):
            if len(self.tokens) >= self.token_limit:
                self.truncated = True
                break
            self.tokens.append((token.casefold(), style))


def _source_tokens(pages: list[dict]) -> tuple[list[tuple[str, TextStyle]], int, int]:
    tokens: list[tuple[str, TextStyle]] = []
    incomplete = 0
    truncated = 0
    for page in pages:
        if page.get("styles_incomplete"):
            incomplete += 1
        if page.get("truncated"):
            truncated += 1
        parser = _RichTextParser(max(0, _MAX_STYLE_TOKENS - len(tokens)))
        parser.feed(str(page.get("html") or ""))
        parser.close()
        tokens.extend(parser.tokens)
        if parser.truncated:
            truncated += 1
    return tokens, incomplete, truncated


def _match_style(
    token: str, source: list[tuple[str, TextStyle]], cursor: int, lookahead: int = 80
) -> tuple[TextStyle | None, int]:
    end = min(len(source), cursor + lookahead)
    for index in range(cursor, end):
        if source[index][0] == token.casefold():
            return source[index][1], index + 1
    return None, cursor


def _set_property(run_props: ET.Element, name: str, value: str | None, **attributes: str) -> None:
    tag = _W + name
    existing = run_props.find(tag)
    if value is None:
        if existing is not None:
            run_props.remove(existing)
        return
    if existing is None:
        existing = ET.SubElement(run_props, tag)
    existing.attrib.clear()
    if attributes:
        existing.attrib.update({_W + key: item for key, item in attributes.items()})
    else:
        existing.set(_W + "val", value)


def _apply_style(run: ET.Element, style: TextStyle) -> None:
    run_props = run.find(_W + "rPr")
    if run_props is None:
        run_props = ET.Element(_W + "rPr")
        run.insert(0, run_props)

    if style.family:
        fonts = run_props.find(_W + "rFonts")
        if fonts is None:
            fonts = ET.SubElement(run_props, _W + "rFonts")
        for name in ("ascii", "hAnsi", "eastAsia", "cs"):
            fonts.set(_W + name, style.family)
    if style.size_pt is not None and 0 < style.size_pt <= 1000:
        half_points = str(max(2, min(2000, round(style.size_pt * 2))))
        _set_property(run_props, "sz", half_points)
        _set_property(run_props, "szCs", half_points)

    if style.bold_specified:
        _set_property(run_props, "b", "1" if style.bold else "0")
        _set_property(run_props, "bCs", "1" if style.bold else "0")
    if style.italic_specified:
        _set_property(run_props, "i", "1" if style.italic else "0")
        _set_property(run_props, "iCs", "1" if style.italic else "0")
    if style.color_specified:
        _set_property(run_props, "color", style.color)


def _register_xml_namespaces(data: bytes) -> dict[str, str]:
    from io import BytesIO

    namespaces: dict[str, str] = {}
    for _, (prefix, uri) in ET.iterparse(BytesIO(data), events=("start-ns",)):
        namespaces[prefix] = uri
        if not re.fullmatch(r"ns[0-9]+", prefix):
            ET.register_namespace(prefix, uri)
    return namespaces


def _restore_unused_namespaces(data: bytes, namespaces: dict[str, str]) -> bytes:
    """Возвращает объявления пространств имён, которые ElementTree считает неиспользуемыми."""
    declaration_end = data.find(b"?>") if data.startswith(b"<?xml") else -1
    root_start = data.find(b"<", declaration_end + 2 if declaration_end >= 0 else 0)
    end = data.find(b">", root_start)
    if root_start < 0 or end < 0:
        return data
    opening = data[root_start:end]
    declarations = []
    for prefix, uri in namespaces.items():
        name = f"xmlns:{prefix}" if prefix else "xmlns"
        encoded_name = name.encode("utf-8")
        if re.search(rb"(?:^|\s)" + re.escape(encoded_name) + rb"\s*=", opening):
            continue
        escaped_uri = uri.replace("&", "&amp;").replace('"', "&quot;")
        declarations.append(f' {name}="{escaped_uri}"'.encode("utf-8"))
    return data[:end] + b"".join(declarations) + data[end:]


def apply_rich_pdf_styles(
    docx_path: Path, pages: list[dict], *, html_truncated: bool = False
) -> dict[str, str]:
    """Накладывает стили извлечённого PDF на редактируемые текстовые фрагменты DOCX."""
    source, incomplete, truncated = _source_tokens(pages)
    if not source:
        return {"warnings": "PdfCraft не вернул форматированный текст; сохранён базовый экспорт DOCX."}

    temporary: Path | None = None
    matched_runs = 0
    mixed_runs = 0
    target_runs = 0
    try:
        with ZipFile(docx_path, "r") as original:
            try:
                document_xml = original.read("word/document.xml")
            except KeyError as error:
                raise ValueError("В DOCX отсутствует word/document.xml") from error
            namespaces = _register_xml_namespaces(document_xml)
            root = ET.fromstring(document_xml)
            cursor = 0
            for run in root.iter(_W + "r"):
                text_nodes = run.findall(_W + "t")
                run_text = "".join(node.text or "" for node in text_nodes)
                tokens = _TOKEN.findall(run_text)
                if not tokens:
                    continue
                target_runs += 1
                styles: list[TextStyle] = []
                for token in tokens:
                    style, next_cursor = _match_style(token, source, cursor)
                    if style is not None:
                        cursor = next_cursor
                        if style.has_style:
                            styles.append(style)
                if not styles:
                    continue
                if any(style != styles[0] for style in styles[1:]):
                    mixed_runs += 1
                    continue
                _apply_style(run, styles[0])
                matched_runs += 1
            updated_xml = _restore_unused_namespaces(
                ET.tostring(root, encoding="utf-8", xml_declaration=True), namespaces
            )

            with tempfile.NamedTemporaryFile(
                prefix=f".{docx_path.stem}-styles-",
                suffix=".docx",
                dir=docx_path.parent,
                delete=False,
            ) as stream:
                temporary = Path(stream.name)
            with ZipFile(temporary, "w") as result:
                for info in original.infolist():
                    data = updated_xml if info.filename == "word/document.xml" else original.read(info.filename)
                    result.writestr(info, data)
        temporary.replace(docx_path)
        temporary = None
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)

    warnings = []
    if matched_runs == 0:
        warnings.append("Не удалось сопоставить стили PDF с текстовыми фрагментами DOCX.")
    if mixed_runs:
        warnings.append(f"В {mixed_runs} фрагментах обнаружено несколько стилей; они оставлены без изменений.")
    if incomplete:
        warnings.append(f"PdfCraft сообщил о неполном извлечении оформления на {incomplete} стр.")
    if html_truncated:
        warnings.append("PdfCraft ограничил объём HTML с форматированием; часть стилей могла не попасть в результат.")
    if truncated:
        warnings.append(f"PdfCraft сообщил о неполном извлечении текста на {truncated} стр.")
    if target_runs and matched_runs / target_runs < 0.5:
        warnings.append("Часть текста не удалось сопоставить с исходным PDF; проверьте результат.")
    return {"warnings": "\n".join(warnings)} if warnings else {}

"""Reconstruct editable Word paragraphs from PdfCraft's source PDF geometry."""

from __future__ import annotations

import itertools
import re
import tempfile
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from app.integrations.craft.pdf_docx import TextStyle, _match_style, _source_tokens

_W_NS = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
_W = f"{{{_W_NS}}}"
_XML_SPACE = "{http://www.w3.org/XML/1998/namespace}space"
_TOKEN = re.compile(r"\w+|[^\w\s]+", re.UNICODE)
_BULLETS = {"•", "◦", "▪", "‣", "⁃", "●", "○", "■", "□"}


def _twips(points: float) -> str:
    return str(min(31680, max(0, round(points * 20)))) if points > 0 else "0"


def _rect(value: object) -> tuple[float, float, float, float] | None:
    if not isinstance(value, (list, tuple)) or len(value) != 4:
        return None
    try:
        x0, y0, x1, y1 = (float(part) for part in value)
    except (TypeError, ValueError):
        return None
    if not all(abs(part) < 1e7 for part in (x0, y0, x1, y1)) or x1 < x0 or y1 < y0:
        return None
    return x0, y0, x1, y1


def _paragraph_text(paragraph: dict) -> str:
    text = paragraph.get("editor_text")
    if not isinstance(text, str) or not text:
        text = paragraph.get("text")
    return str(text or "").replace("\r\n", "\n").replace("\r", "\n")


def _page_lines(layout: dict) -> tuple[list[dict], dict[int, tuple[float, float, float, float]]]:
    lines = layout.get("lines")
    if isinstance(lines, dict):
        lines = lines.get("lines")
    if not isinstance(lines, list):
        return [], {}
    clean: list[dict] = []
    line_map: dict[int, tuple[float, float, float, float]] = {}
    for item in lines:
        if not isinstance(item, dict):
            continue
        box = _rect(item.get("box") or item.get("rect"))
        try:
            number = int(item.get("number", item.get("line")))
        except (TypeError, ValueError):
            continue
        if box is not None and number > 0:
            line_map[number] = box
            clean.append(item)
    return clean, line_map


def _paragraph_rows(
    paragraph: dict, line_map: dict[int, tuple[float, float, float, float]]
) -> list[tuple[float, float, float, float]]:
    text_lines = _paragraph_text(paragraph).split("\n")
    raw_rows = paragraph.get("rows")
    if isinstance(raw_rows, list):
        resolved: list[tuple[float, float, float, float] | None] = []
        for raw in raw_rows:
            ids = raw if isinstance(raw, list) else [raw]
            boxes = []
            for line_id in ids:
                try:
                    box = line_map.get(int(line_id))
                except (TypeError, ValueError):
                    box = None
                if box is not None:
                    boxes.append(box)
            if boxes:
                resolved.append((
                    min(box[0] for box in boxes),
                    min(box[1] for box in boxes),
                    max(box[2] for box in boxes),
                    max(box[3] for box in boxes),
                ))
            else:
                resolved.append(None)
        if len(resolved) == len(text_lines) and any(row is not None for row in resolved):
            paragraph_box = _rect(paragraph.get("box") or paragraph.get("rect"))
            try:
                font_size = float(paragraph.get("size") or 12.0)
            except (TypeError, ValueError):
                font_size = 12.0
            line_height = (
                (paragraph_box[3] - paragraph_box[1]) / len(text_lines)
                if paragraph_box and paragraph_box[3] > paragraph_box[1]
                else font_size * 1.15
            )
            completed = []
            for index, row in enumerate(resolved):
                if row is not None:
                    completed.append(row)
                    continue
                previous = next((item for item in reversed(completed) if item is not None), None)
                following = next(
                    (item for item in resolved[index + 1:] if item is not None),
                    None,
                )
                if previous is not None:
                    y0 = previous[1] + line_height
                    x0, x1 = previous[0], previous[2]
                elif following is not None:
                    y0 = following[1] - line_height
                    x0, x1 = following[0], following[0]
                elif paragraph_box is not None:
                    y0 = paragraph_box[1] + index * line_height
                    x0 = paragraph_box[0]
                    x1 = x0
                else:
                    y0 = index * line_height
                    x0 = x1 = 0.0
                completed.append((x0, y0, x1, y0 + line_height))
            return completed

    box = _rect(paragraph.get("box") or paragraph.get("rect"))
    if box is None:
        return []
    try:
        line_height = max(8.0, min(100.0, float(paragraph.get("size") or 12.0) * 1.15))
    except (TypeError, ValueError):
        line_height = 13.8
    return [
        (
            box[0],
            box[1] + index * line_height,
            box[2],
            min(box[3], box[1] + (index + 1) * line_height),
        )
        for index, _ in enumerate(text_lines)
    ]


def _layout_tokens(layout_pages: list[dict]) -> list[str]:
    tokens: list[str] = []
    for page in layout_pages:
        paragraphs = page.get("paragraphs")
        if isinstance(paragraphs, dict):
            paragraphs = paragraphs.get("paragraphs")
        if isinstance(paragraphs, list):
            for paragraph in paragraphs:
                if isinstance(paragraph, dict):
                    tokens.extend(
                        token.casefold()
                        for token in _TOKEN.findall(_paragraph_text(paragraph))
                    )
    return tokens


def _plain_tokens(rich_pages: list[dict]) -> list[str]:
    tokens: list[str] = []
    for page in rich_pages:
        tokens.extend(token.casefold() for token in _TOKEN.findall(str(page.get("text") or "")))
    return tokens


def _font_family(name: str | None) -> str | None:
    if not name:
        return None
    name = re.sub(r"^[A-Z]{6}\+", "", name.strip())
    lower = name.casefold()
    if "timesnewroman" in lower or "times new roman" in lower:
        return "Times New Roman"
    if "arial" in lower or "helvetica" in lower:
        return "Arial"
    if "courier" in lower:
        return "Courier New"
    if "symbol" in lower:
        return "Symbol"
    name = re.sub(
        r"-(?:bold|italic|oblique|regular|roman|medium|light|black|semibold).*?$",
        "",
        name,
        flags=re.IGNORECASE,
    )
    return re.sub(r"(?:PSMT|MT|PS)$", "", name, flags=re.IGNORECASE)[:255] or None


def _base_style(paragraph: dict) -> TextStyle:
    font = str(paragraph.get("font") or "")
    lower = font.casefold()
    try:
        size = float(paragraph.get("size") or 12.0)
    except (TypeError, ValueError):
        size = 12.0
    if not 0 < size <= 1000:
        size = 12.0
    return TextStyle(
        family=_font_family(font),
        size_pt=size,
        bold=any(word in lower for word in ("bold", "black", "semibold")),
        italic="italic" in lower or "oblique" in lower,
        color="000000",
        has_style=True,
        bold_specified=True,
        italic_specified=True,
        color_specified=True,
    )


def _merge_style(style: TextStyle | None, fallback: TextStyle) -> TextStyle:
    if style is None:
        return fallback
    return TextStyle(
        family=style.family or fallback.family,
        size_pt=style.size_pt or fallback.size_pt,
        bold=style.bold if style.bold_specified else (False if style.has_style else fallback.bold),
        italic=(
            style.italic
            if style.italic_specified
            else (False if style.has_style else fallback.italic)
        ),
        color=style.color if style.color_specified else fallback.color,
        has_style=True,
        bold_specified=True,
        italic_specified=True,
        color_specified=True,
    )


def _set_run_style(run: ET.Element, style: TextStyle) -> None:
    props = run.find(_W + "rPr")
    if props is None:
        props = ET.Element(_W + "rPr")
        run.insert(0, props)
    if style.family:
        fonts = props.find(_W + "rFonts")
        if fonts is None:
            fonts = ET.SubElement(props, _W + "rFonts")
        for script in ("ascii", "hAnsi", "eastAsia", "cs"):
            fonts.set(_W + script, style.family)
    if style.size_pt:
        half_points = str(max(2, min(2000, round(style.size_pt * 2))))
        for name in ("sz", "szCs"):
            node = props.find(_W + name)
            if node is None:
                node = ET.SubElement(props, _W + name)
            node.set(_W + "val", half_points)
    emphasis = (
        ("b", style.bold),
        ("bCs", style.bold),
        ("i", style.italic),
        ("iCs", style.italic),
    )
    for name, value in emphasis:
        node = props.find(_W + name)
        if value:
            if node is None:
                node = ET.SubElement(props, _W + name)
            node.set(_W + "val", "1")
        elif node is not None:
            props.remove(node)
    colour = props.find(_W + "color")
    if colour is None:
        colour = ET.SubElement(props, _W + "color")
    colour.set(_W + "val", style.color or "000000")


def _append_text(
    paragraph: ET.Element,
    text: str,
    source: list[tuple[str, TextStyle]],
    cursor: int,
    fallback: TextStyle,
) -> tuple[int, int, int]:
    buffer = ""
    buffer_style = fallback
    current_style = fallback
    missed = 0

    def flush() -> None:
        nonlocal buffer
        if not buffer:
            return
        run = ET.SubElement(paragraph, _W + "r")
        _set_run_style(run, buffer_style)
        node = ET.SubElement(run, _W + "t")
        node.text = buffer
        if buffer[:1].isspace() or buffer[-1:].isspace() or "  " in buffer:
            node.set(_XML_SPACE, "preserve")
        buffer = ""

    pieces = re.findall(r"\r\n|\n|\r|\t|[ \f\v]+|\w+|[^\w\s]+", text, re.UNICODE)
    for piece in pieces:
        if piece in {"\n", "\r", "\r\n"}:
            flush()
            run = ET.SubElement(paragraph, _W + "r")
            _set_run_style(run, current_style)
            ET.SubElement(run, _W + "br")
            current_style = fallback
            continue
        if piece == "\t":
            flush()
            run = ET.SubElement(paragraph, _W + "r")
            _set_run_style(run, current_style)
            ET.SubElement(run, _W + "tab")
            continue
        if piece.isspace():
            style = current_style
        else:
            found, next_cursor = _match_style(piece, source, cursor)
            if found is None:
                style = fallback
                if source:
                    missed += 1
            else:
                cursor = next_cursor
                style = _merge_style(found, fallback)
                matched += 1
            current_style = style
        if buffer and style != buffer_style:
            flush()
        if not buffer:
            buffer_style = style
        buffer += piece
    flush()
    return cursor, matched, missed


def _alignment(rows: list[tuple[float, float, float, float]], left: float, right: float) -> str:
    if not rows:
        return "left"
    width = max(1.0, right - left)
    center = (left + right) / 2
    if all(
        abs((row[0] + row[2]) / 2 - center) <= 3.5
        and row[2] - row[0] < width * 0.9
        for row in rows
    ):
        return "center"
    if len(rows) > 1 and all(abs(row[2] - right) <= 4.5 for row in rows[:-1]):
        return "both"
    if all(abs(row[2] - right) <= 4.5 for row in rows):
        return "right"
    return "left"


def _paragraph_properties(
    paragraph: ET.Element,
    rows: list[tuple[float, float, float, float]],
    page_left: float,
    page_right: float,
    before: float,
    line_spacing: float,
    tab_positions: list[float],
) -> None:
    props = ET.SubElement(paragraph, _W + "pPr")
    style = ET.SubElement(props, _W + "pStyle")
    style.set(_W + "val", "Normal")
    ET.SubElement(props, _W + "keepLines")
    widow = ET.SubElement(props, _W + "widowControl")
    widow.set(_W + "val", "0")
    if tab_positions:
        tabs = ET.SubElement(props, _W + "tabs")
        for position in sorted({round(value * 20) for value in tab_positions if value > 0}):
            tab = ET.SubElement(tabs, _W + "tab")
            tab.set(_W + "val", "left")
            tab.set(_W + "pos", str(min(31680, position)))
    spacing = ET.SubElement(props, _W + "spacing")
    spacing.set(_W + "before", _twips(before))
    spacing.set(_W + "after", "0")
    spacing.set(_W + "line", _twips(line_spacing))
    spacing.set(_W + "lineRule", "exact")
    align = _alignment(rows, page_left, page_right)
    if rows and align not in {"center", "right"}:
        first = rows[0][0]
        rest = sorted(row[0] for row in rows[1:])
        continuation = rest[len(rest) // 2] if rest else first
        left_indent = continuation if len(rows) > 1 and abs(first - continuation) > 3 else first
        ind = ET.SubElement(props, _W + "ind")
        ind.set(_W + "left", _twips(max(0.0, left_indent - page_left)))
        if len(rows) > 1 and first > continuation + 3:
            ind.set(_W + "firstLine", _twips(first - continuation))
        elif len(rows) > 1 and continuation > first + 3:
            ind.set(_W + "hanging", _twips(continuation - first))
    jc = ET.SubElement(props, _W + "jc")
    jc.set(_W + "val", align)


def _set_section_geometry(
    section: ET.Element,
    rows: list[tuple[float, float, float, float]],
) -> None:
    if not rows:
        return
    page_size = section.find(_W + "pgSz")
    if page_size is None:
        return
    try:
        width = float(page_size.get(_W + "w", "11906")) / 20
        height = float(page_size.get(_W + "h", "16838")) / 20
    except ValueError:
        return
    left = max(0.0, min(width, min(row[0] for row in rows)))
    right = max(0.0, min(width, width - max(row[2] for row in rows)))
    top = max(0.0, min(height, min(row[1] for row in rows) - 2.0))
    bottom = max(0.0, min(height, height - max(row[3] for row in rows) - 2.0))
    margins = section.find(_W + "pgMar")
    if margins is None:
        margins = ET.SubElement(section, _W + "pgMar")
    for name, value in (("left", left), ("right", right), ("top", top), ("bottom", bottom)):
        margins.set(_W + name, _twips(value))
    margins.set(_W + "gutter", "0")


def _restore_namespaces(data: bytes, namespaces: dict[str, str]) -> bytes:
    for prefix, uri in namespaces.items():
        if not re.fullmatch(r"ns[0-9]+", prefix):
            ET.register_namespace(prefix, uri)
    declaration_end = data.find(b"?>") if data.startswith(b"<?xml") else -1
    root_start = data.find(b"<", declaration_end + 2 if declaration_end >= 0 else 0)
    end = data.find(b">", root_start)
    if root_start < 0 or end < 0:
        return data
    opening = data[root_start:end]
    missing = []
    for prefix, uri in namespaces.items():
        name = f"xmlns:{prefix}" if prefix else "xmlns"
        if re.search(rb"(?:^|\s)" + re.escape(name.encode()) + rb"\s*=", opening):
            continue
        escaped = uri.replace("&", "&amp;").replace('"', "&quot;")
        missing.append(f' {name}="{escaped}"'.encode())
    return data[:end] + b"".join(missing) + data[end:]


def apply_pdf_layout(
    docx_path: Path,
    rich_pages: list[dict],
    layout_pages: list[dict],
    *,
    html_truncated: bool = False,
) -> dict[str, object]:
    """Rebuild text-only DOCX pages from PdfCraft paragraph and line geometry."""
    if not layout_pages:
        return {"applied": False, "warnings": "PdfCraft не вернул геометрию абзацев и строк."}
    if len(layout_pages) != len(rich_pages):
        return {
            "applied": False,
            "warnings": "Число страниц с геометрией не совпало с извлечением текста.",
        }
    expected = _plain_tokens(rich_pages)
    actual = _layout_tokens(layout_pages)
    if not expected or actual != expected:
        return {
            "applied": False,
            "warnings": (
                "Текстовая структура PDF и геометрия абзацев не совпали; "
                "сохранён базовый экспорт."
            ),
        }

    source, incomplete, truncated = _source_tokens(rich_pages)
    style_tokens = [token for token, _ in source]
    style_order_mismatch = bool(source) and style_tokens != expected[:len(style_tokens)]
    if style_order_mismatch:
        source = []

    temporary: Path | None = None
    matched = 0
    missed = 0
    try:
        with ZipFile(docx_path, "r") as original:
            names = set(original.namelist())
            if any(name.startswith("word/media/") for name in names):
                return {
                    "applied": False,
                    "warnings": (
                        "В документе есть изображения; сохранён базовый экспорт "
                        "и применено только форматирование текста."
                    ),
                }
            if any(name.startswith(("word/header", "word/footer")) for name in names):
                return {
                    "applied": False,
                    "warnings": (
                        "В документе есть колонтитулы; сохранён базовый экспорт, "
                        "чтобы не потерять их содержимое."
                    ),
                }
            document_xml = original.read("word/document.xml")
            from io import BytesIO
            namespaces: dict[str, str] = {}
            for _, (prefix, uri) in ET.iterparse(BytesIO(document_xml), events=("start-ns",)):
                namespaces[prefix] = uri
                if not re.fullmatch(r"ns[0-9]+", prefix):
                    ET.register_namespace(prefix, uri)
            root = ET.fromstring(document_xml)
            body = root.find(_W + "body")
            if body is None:
                raise ValueError("В DOCX отсутствует w:body")
            complex_tags = (
                "tbl",
                "drawing",
                "pict",
                "hyperlink",
                "fldSimple",
                "bookmarkStart",
                "bookmarkEnd",
                "footnoteReference",
                "endnoteReference",
            )
            if any(root.find(".//" + _W + tag) is not None for tag in complex_tags):
                return {
                    "applied": False,
                    "warnings": (
                        "В документе есть таблицы, рисунки, ссылки или поля; "
                        "сохранён базовый экспорт и применено только форматирование текста."
                    ),
                }
            if any(child.tag not in {_W + "p", _W + "sectPr"} for child in list(body)):
                return {
                    "applied": False,
                    "warnings": (
                        "В DOCX есть дополнительные структурные элементы; "
                        "сохранён базовый экспорт."
                    ),
                }

            sections: list[ET.Element] = []
            for child in list(body):
                if child.tag == _W + "sectPr":
                    sections.append(child)
                elif child.tag == _W + "p":
                    ppr = child.find(_W + "pPr")
                    section = ppr.find(_W + "sectPr") if ppr is not None else None
                    if section is not None:
                        sections.append(section)
            if not sections:
                return {
                    "applied": False,
                    "warnings": "В базовом DOCX не найдены параметры страниц.",
                }
            while len(sections) < len(layout_pages):
                sections.append(sections[-1])
            sections = [
                ET.fromstring(ET.tostring(section))
                for section in sections[: len(layout_pages)]
            ]

            page_content = []
            for page in layout_pages:
                paragraphs = page.get("paragraphs")
                if isinstance(paragraphs, dict):
                    paragraphs = paragraphs.get("paragraphs")
                if not isinstance(paragraphs, list):
                    raise ValueError("PdfCraft вернул некорректный список абзацев")
                _, line_map = _page_lines(page)
                page_rows = []
                prepared = []
                for item in paragraphs:
                    if not isinstance(item, dict):
                        continue
                    text = _paragraph_text(item)
                    rows = _paragraph_rows(item, line_map)
                    if not text and not rows:
                        continue
                    if not rows or len(text.split("\n")) != len(rows):
                        raise ValueError("Число текстовых строк не совпало с геометрией PdfCraft")
                    page_rows.extend(rows)
                    prepared.append((item, text, rows))
                page_content.append((prepared, page_rows))

            new_children: list[ET.Element] = []
            cursor = 0
            for page_index, (prepared, page_rows) in enumerate(page_content):
                if page_rows:
                    page_left = min(row[0] for row in page_rows)
                    page_right = max(row[2] for row in page_rows)
                    _set_section_geometry(sections[page_index], page_rows)
                else:
                    page_left, page_right = 0.0, 595.0
                previous_y: float | None = None
                previous_spacing = 13.8
                line_items = layout_pages[page_index].get("lines", [])
                if isinstance(line_items, dict):
                    line_items = line_items.get("lines", [])
                line_by_number = {
                    int(line.get("number", line.get("line"))): line
                    for line in line_items
                    if isinstance(line, dict)
                    and str(line.get("number", line.get("line", ""))).isdigit()
                }
                for item, text, rows in prepared:
                    diffs = [
                        second[1] - first[1]
                        for first, second in itertools.pairwise(rows)
                        if second[1] - first[1] > 2
                    ]
                    if diffs:
                        line_spacing = sorted(diffs)[len(diffs) // 2]
                    else:
                        try:
                            line_spacing = float(item.get("size") or 12.0) * 1.15
                        except (TypeError, ValueError):
                            line_spacing = 13.8
                    line_spacing = max(8.0, min(100.0, line_spacing))
                    before = (
                        0.0
                        if previous_y is None
                        else max(0.0, rows[0][1] - (previous_y + previous_spacing))
                    )
                    text_lines = text.split("\n")
                    tab_positions = []
                    raw_rows = item.get("rows") if isinstance(item.get("rows"), list) else []
                    for row_index, raw in enumerate(raw_rows[:len(text_lines)]):
                        ids = raw if isinstance(raw, list) else [raw]
                        fragments = []
                        for line_id in ids:
                            try:
                                fragment = line_by_number.get(int(line_id))
                            except (TypeError, ValueError):
                                fragment = None
                            if fragment is not None:
                                fragments.append(fragment)
                        fragments.sort(
                            key=lambda fragment: (
                                _rect(fragment.get("box") or fragment.get("rect")) or (0, 0, 0, 0)
                            )[0]
                        )
                        if (
                            len(fragments) >= 2
                            and str(fragments[0].get("text", "")).strip() in _BULLETS
                        ):
                            first_box = _rect(fragments[0].get("box") or fragments[0].get("rect"))
                            second_box = _rect(fragments[1].get("box") or fragments[1].get("rect"))
                            if first_box and second_box and second_box[0] - first_box[0] > 6:
                                text_lines[row_index] = re.sub(
                                    r"^(\s*[•◦▪‣⁃●○■□])(?:\s+)?",
                                    r"\1\t",
                                    text_lines[row_index],
                                    count=1,
                                )
                                tab_positions.append(second_box[0] - page_left)

                    paragraph = ET.Element(_W + "p")
                    _paragraph_properties(
                        paragraph, rows, page_left, page_right, before, line_spacing, tab_positions
                    )
                    fallback = _base_style(item)
                    for row_index, line in enumerate(text_lines):
                        if row_index:
                            run = ET.SubElement(paragraph, _W + "r")
                            _set_run_style(run, fallback)
                            ET.SubElement(run, _W + "br")
                        cursor, _, missing = _append_text(paragraph, line, source, cursor, fallback)
                        missed += missing
                    new_children.append(paragraph)
                    previous_y = rows[-1][1]
                    previous_spacing = line_spacing

                if page_index < len(layout_pages) - 1:
                    section = sections[page_index]
                    section_type = section.find(_W + "type")
                    if section_type is None:
                        section_type = ET.Element(_W + "type")
                        section.insert(0, section_type)
                    section_type.set(_W + "val", "nextPage")
                    break_paragraph = ET.Element(_W + "p")
                    ppr = ET.SubElement(break_paragraph, _W + "pPr")
                    ppr.append(section)
                    new_children.append(break_paragraph)
            new_children.append(sections[-1])
            body[:] = new_children
            updated_xml = _restore_namespaces(
                ET.tostring(root, encoding="utf-8", xml_declaration=True), namespaces
            )

            with tempfile.NamedTemporaryFile(
                prefix=f".{docx_path.stem}-layout-",
                suffix=".docx",
                dir=docx_path.parent,
                delete=False,
            ) as stream:
                temporary = Path(stream.name)
            with ZipFile(temporary, "w") as result:
                for info in original.infolist():
                    data = (
                        updated_xml
                        if info.filename == "word/document.xml"
                        else original.read(info.filename)
                    )
                    result.writestr(info, data)
        temporary.replace(docx_path)
        temporary = None
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)

    warnings = []
    if incomplete:
        warnings.append(
            f"PdfCraft не смог определить часть стилей на {incomplete} стр.; "
            "для них использованы базовые шрифты абзацев."
        )
    if html_truncated or truncated:
        warnings.append(
            "Извлечение форматирования было ограничено; "
            "часть фрагментов использует базовый стиль абзаца."
        )
    if style_order_mismatch:
        warnings.append(
            "Порядок HTML-стилей не совпал с текстом; "
            "применены базовые стили исходных абзацев."
        )
    if missed:
        warnings.append(
            f"Для {missed} текстовых фрагментов не удалось сопоставить точный стиль; "
            "использован базовый стиль."
        )
    return {"applied": True, "warnings": "\n".join(warnings) if warnings else ""}

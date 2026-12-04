import os
import re
from dataclasses import dataclass
from datetime import date as calendar_date
from string import Formatter
from typing import NotRequired, TypedDict

CUSTOM_RENAME_RULE = "Пользовательский шаблон"
RENAME_RULES = (
    "Добавить текст",
    "Удалить символы",
    "Удалить определенный текст",
    "Заменить текст другим",
    "Изменить регистр",
    "Нумерация",
    "Дата в начале названия",
    CUSTOM_RENAME_RULE,
)
NUMBERING_MODES = ("Простая нумерация", "Нумерация с префиксом", "Нумерация с датой")
METADATA_FIELDS = frozenset({"created", "modified", "file_date", "exif_date", "width", "height", "parent", "size"})
IMAGE_FIELDS = frozenset({"exif_date", "width", "height"})
_TEXT_FIELDS = METADATA_FIELDS | {"name", "date", "ext"}
_DATE_FIELDS = frozenset({"date", "created", "modified", "file_date", "exif_date"})
_TEMPLATE_DATE_FORMATS = {"compact": "%Y%m%d", "dmy": "%d-%m-%Y"}
_TEMPLATE_NAME_FORMATS = frozenset({"lower", "upper", "title"})
_RULE_TEXT_KEYS = {
    "position",
    "text",
    "remove_text",
    "find",
    "replace",
    "case_mode",
    "numbering_mode",
    "separator",
    "prefix",
    "template",
}
_RULE_INT_KEYS = {"count", "start", "step", "digits", "date_format"}
_LEGACY_RULES = {
    "добавить текст в начало": ("Добавить текст", "start", "text", "prefix", "префикс_"),
    "добавить текст в конец": ("Добавить текст", "end", "text", "suffix", "_суффикс"),
    "удалить символы с начала": ("Удалить символы", "start", "count", "remove_start", 1),
    "удалить символы с конца": ("Удалить символы", "end", "count", "remove_end", 1),
}


class SavedRenameTemplate(TypedDict):
    type: str
    data: dict
    created: NotRequired[str]


def migrate_rename_rule(rule: str, data: dict) -> tuple[str, dict]:
    """Приводит правила из старых настроек к названиям и полям новой версии."""
    if legacy := _LEGACY_RULES.get(rule.casefold()):
        rule, position, field, old_field, default = legacy
        data = {"position": position, field: data.get(old_field, default)}
    for mode in NUMBERING_MODES:
        if rule.casefold() == mode.casefold():
            rule, data = "Нумерация", {**data, "numbering_mode": mode}
            break
    rule = next((name for name in RENAME_RULES if name.casefold() == rule.casefold()), rule)
    if rule in RENAME_RULES:
        data = {
            key: value
            for key, value in data.items()
            if (key not in _RULE_TEXT_KEYS or isinstance(value, str))
            and (key not in _RULE_INT_KEYS or (type(value) is int and -(2**31) <= value < 2**31))
        }
    return rule, data


def normalize_saved_templates(value: object) -> dict[str, SavedRenameTemplate]:
    if not isinstance(value, dict):
        return {}
    templates: dict[str, SavedRenameTemplate] = {}
    for name, payload in value.items():
        if not isinstance(name, str) or not name.strip() or not isinstance(payload, dict):
            continue
        data = payload.get("data")
        if not isinstance(data, dict):
            continue
        rule = payload.get("type")
        if rule is None and isinstance(data.get("template"), str):
            rule = CUSTOM_RENAME_RULE
        if not isinstance(rule, str) or not rule.strip():
            continue
        rule, data = migrate_rename_rule(rule.strip(), data)
        template: SavedRenameTemplate = {"type": rule, "data": data}
        if isinstance(created := payload.get("created"), str):
            template["created"] = created
        templates[name] = template
    return templates


@dataclass(frozen=True, slots=True)
class CustomRenameTemplate:
    parts: tuple[tuple[str, str | None, str], ...]
    start: int
    step: int
    metadata_fields: frozenset[str]

    def render(self, stem: str, extension: str, number: int, date: str, metadata: dict[str, str]) -> str:
        values = {**metadata, "name": stem, "date": date, "ext": extension.removeprefix(".")}
        fragments = []
        for literal, field, spec in self.parts:
            value = values.get(field, "")
            if field == "num":
                value = format(number, spec)
            elif field == "name" and spec:
                value = apply_case_mode(stem, spec)
            elif field in _DATE_FIELDS and spec and value:
                value = calendar_date.fromisoformat(value).strftime(_TEMPLATE_DATE_FORMATS[spec])
            fragments.append(literal + value)
        result = "".join(fragments)
        if not result.strip():
            raise ValueError("Шаблон создаёт пустое имя.")
        if (
            extension
            and any(field == "ext" for _, field, _ in self.parts)
            and result.casefold().endswith(extension.casefold())
        ):
            return result
        return result + extension


def _number_options(spec: str) -> dict[str, int]:
    options = {"start": 1, "step": 1, "digits": 3}
    for part in filter(None, map(str.strip, spec.split(","))):
        key, sep, value = part.partition("=")
        key = key.strip()
        if not sep or key == "fmt":
            width = re.fullmatch(r"0?([0-9]{1,2})d", (value if sep else key).strip())
            if width and 1 <= int(width[1]) <= 32:
                options["digits"] = int(width[1])
                continue
        else:
            key = "digits" if key == "width" else key
            value = value.strip()
            if key in options and re.fullmatch(r"[0-9]{1,9}", value):
                maximum = 32 if key == "digits" else 999_999_999
                if 1 <= int(value) <= maximum:
                    options[key] = int(value)
                    continue
        raise ValueError(f"Недопустимый параметр нумерации «{part}».")
    return options


def parse_custom_template(pattern: str) -> CustomRenameTemplate:
    """Разбирает маску один раз перед обработкой списка файлов."""
    if not pattern.strip():
        raise ValueError("Введите маску имени.")
    parts = []
    numbering = None
    metadata = set()
    try:
        fragments = tuple(Formatter().parse(pattern))
    except ValueError as error:
        raise ValueError("Проверьте фигурные скобки в маске имени.") from error
    for literal, field, spec, conversion in fragments:
        number_field = re.fullmatch(r"num(?:[, ]+(.*))?", field or "")
        if number_field and conversion is None:
            options = _number_options(",".join(filter(None, (number_field[1], spec))))
            if numbering is None:
                numbering = options
            width = options["digits"] if number_field[1] or spec else numbering["digits"]
            field = "num"
            spec = f"0{width}d"
        elif field is not None:
            if field not in _TEXT_FIELDS or conversion is not None:
                raise ValueError(f"Недопустимое поле «{{{field}}}» в маске имени.")
            if spec and not (
                (field == "name" and spec in _TEMPLATE_NAME_FORMATS)
                or (field in _DATE_FIELDS and spec in _TEMPLATE_DATE_FORMATS)
            ):
                raise ValueError(f"Недопустимый формат поля «{{{field}:{spec}}}» в маске имени.")
            if field in METADATA_FIELDS:
                metadata.add(field)
        parts.append((literal, field, spec or ""))
    return CustomRenameTemplate(
        tuple(parts),
        numbering["start"] if numbering else 1,
        numbering["step"] if numbering else 1,
        frozenset(metadata),
    )


_DATE_FORMAT_PATTERNS = (
    ("2024-01-15_", "%Y-%m-%d_"),
    ("15-01-2024_", "%d-%m-%Y_"),
    ("[2024-01-15]_", "[%Y-%m-%d]_"),
    ("20240115_", "%Y%m%d_"),
    ("20240115", "%Y%m%d"),
    ("15_01_2024", "%d_%m_%Y"),
    ("15-01-2024", "%d-%m-%Y"),
)


def apply_case_mode(value: str, mode: str) -> str:
    """Преобразует регистр имени без привязки к UI."""
    text = str(value or "")
    if mode == "lower":
        return text.lower()
    if mode == "upper":
        return text.upper()
    if mode == "title":
        return text.title()
    if mode == "sentence":
        for index, char in enumerate(text):
            if char.lower() != char.upper():
                return text[:index] + text[index:].capitalize()
    if mode == "swap":
        return text.swapcase()
    return text


def regex_replace(value: str, pattern: str, replacement: str, *, ignore_case: bool = False) -> str:
    """Заменяет текст по регулярному выражению. Ошибку в выражении обрабатывает вызывающий код."""
    flags = re.IGNORECASE if ignore_case else 0
    return re.sub(pattern, replacement, value, flags=flags)


def get_date_format(format_name: str) -> str:
    # Распознаём формат по числовому примеру в подписи.
    for example, date_format in _DATE_FORMAT_PATTERNS:
        if example in format_name:
            return date_format
    return "%Y-%m-%d"


def render_standard_name(rule: str, name: str, data: dict, offset: int, today: calendar_date) -> str:
    """Применяет правило к имени с параметрами сохранённого шаблона."""
    stem, suffix = os.path.splitext(name)
    if rule == "Добавить текст":
        text = data["text"]
        return f"{stem}{text}{suffix}" if data["position"] == "end" else f"{text}{name}"
    if rule == "Удалить символы":
        count = data["count"]
        if len(stem) <= count:
            return name
        shortened = stem[:-count] if data["position"] == "end" else stem[count:]
        return shortened + suffix
    if rule == "Удалить определенный текст":
        return name.replace(data["remove_text"], "") if data["remove_text"] else name
    if rule == "Заменить текст другим":
        return name.replace(data["find"], data["replace"]) if data["find"] else name
    if rule == "Изменить регистр":
        return apply_case_mode(stem, data["case_mode"]) + suffix
    if rule == "Дата в начале названия":
        return f"{_date_from_choice(today, data['date_format'])}_{name}"
    if rule not in (*NUMBERING_MODES, "Нумерация"):
        return name

    mode = data.get("numbering_mode", rule)
    number = data["start"] + offset * data["step"]
    number_text = f"{number:0{data['digits']}d}"
    if mode == "Простая нумерация":
        return f"{number_text}{data['separator']}{name}"
    if mode == "Нумерация с префиксом":
        return f"{data['prefix']}{number_text}{suffix}"
    return f"{_date_from_choice(today, data['date_format'])}_{number_text}{suffix}"


def _date_from_choice(today: calendar_date, index: int) -> str:
    example = "15-01-2024" if index == 1 else "2024-01-15"
    return today.strftime(get_date_format(example))

"""Форматирование значений для интерфейса."""


def format_file_size(size: int) -> str:
    """Показывает размер в подходящей единице с точностью до десятых."""
    if abs(size) < 1024:
        return f"{size} Б"

    value = size / 1024
    for unit in ("КБ", "МБ", "ГБ", "ТБ"):
        if abs(value) < 1024 or unit == "ТБ":
            break
        value /= 1024
    number = f"{value:.1f}".rstrip("0").rstrip(".").replace(".", ",")
    return f"{number} {unit}"

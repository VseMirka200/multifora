"""Старый путь импорта. Основной код находится в app.domain.conversion_formats."""

import sys

from app.domain import conversion_formats

sys.modules[__name__] = conversion_formats

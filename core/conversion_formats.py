"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.domain import conversion_formats

sys.modules[__name__] = conversion_formats

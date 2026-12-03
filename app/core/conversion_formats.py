"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.ui import conversion_formats

sys.modules[__name__] = conversion_formats

"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.ui.operations.conversion import formats as conversion_formats

sys.modules[__name__] = conversion_formats

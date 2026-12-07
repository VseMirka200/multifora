"""Старый путь импорта. Основной код находится в app.ui.operations.conversion.formats."""

import sys

from app.ui.operations.conversion import formats as conversion_formats

sys.modules[__name__] = conversion_formats

"""Старый путь импорта. Основной код находится в app.domain.file_types."""

import sys

from app.domain import file_types

sys.modules[__name__] = file_types

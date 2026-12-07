"""Старый путь импорта. Основной код находится в app.config.settings_values."""

import sys

from app.config import settings_values

sys.modules[__name__] = settings_values

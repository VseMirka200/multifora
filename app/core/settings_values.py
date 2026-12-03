"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.config import settings_values

sys.modules[__name__] = settings_values

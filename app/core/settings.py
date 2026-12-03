"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.ui import settings

sys.modules[__name__] = settings

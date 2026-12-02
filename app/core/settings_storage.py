"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.infrastructure import settings_storage

sys.modules[__name__] = settings_storage

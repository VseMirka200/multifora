"""Старый путь импорта. Основной код находится в app.infrastructure.settings_storage."""

import sys

from app.infrastructure import settings_storage

sys.modules[__name__] = settings_storage

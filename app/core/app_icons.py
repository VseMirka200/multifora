"""Старый путь импорта. Основной код находится в app.infrastructure.app_icons."""

import sys

from app.infrastructure import app_icons

sys.modules[__name__] = app_icons

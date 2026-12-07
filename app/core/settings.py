"""Старый путь импорта. Основной код находится в app.ui.settings.bindings."""

import sys

from app.ui.settings import bindings as settings

sys.modules[__name__] = settings

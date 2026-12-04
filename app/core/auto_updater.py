"""Старый путь импорта. Основной код находится в app.integrations.auto_updater."""

import sys

from app.integrations import auto_updater

sys.modules[__name__] = auto_updater

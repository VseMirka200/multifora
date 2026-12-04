"""Старый путь импорта. Основной код находится в app.integrations.updates.installer."""

import sys

from app.integrations.updates import installer as auto_updater

sys.modules[__name__] = auto_updater

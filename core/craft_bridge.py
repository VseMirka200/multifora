"""Старый путь импорта. Основной код находится в app.integrations.craft_bridge."""

import sys

from app.integrations import craft_bridge

sys.modules[__name__] = craft_bridge

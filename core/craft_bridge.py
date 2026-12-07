"""Старый путь импорта. Основной код находится в app.integrations.craft.bridge."""

import sys

from app.integrations.craft import bridge as craft_bridge

sys.modules[__name__] = craft_bridge

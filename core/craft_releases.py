"""Старый путь импорта. Основной код находится в app.integrations.craft_releases."""

import sys

from app.integrations import craft_releases

sys.modules[__name__] = craft_releases

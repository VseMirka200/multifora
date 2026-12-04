"""Старый путь импорта. Основной код находится в app.integrations.craft_install."""

import sys

from app.integrations import craft_install

sys.modules[__name__] = craft_install

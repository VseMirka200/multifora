"""Старый путь импорта. Основной код находится в app.integrations.craft.install."""

import sys

from app.integrations.craft import install as craft_install

sys.modules[__name__] = craft_install

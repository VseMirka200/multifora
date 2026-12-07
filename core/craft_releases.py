"""Старый путь импорта. Основной код находится в app.integrations.craft.releases."""

import sys

from app.integrations.craft import releases as craft_releases

sys.modules[__name__] = craft_releases

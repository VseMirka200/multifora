"""Старый путь импорта. Основной код находится в app.infrastructure.assets."""

import sys

from app.infrastructure import assets

sys.modules[__name__] = assets

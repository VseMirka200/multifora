"""Старый путь импорта. Основной код находится в app.infrastructure.filesystem."""

import sys

from app.infrastructure import filesystem

sys.modules[__name__] = filesystem

"""Старый путь импорта. Основной код находится в app.domain.craft_routes."""

import sys

from app.domain import craft_routes

sys.modules[__name__] = craft_routes

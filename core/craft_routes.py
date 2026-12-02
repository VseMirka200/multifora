"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.domain import craft_routes

sys.modules[__name__] = craft_routes

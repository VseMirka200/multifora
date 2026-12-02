"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.integrations import craft_releases

sys.modules[__name__] = craft_releases

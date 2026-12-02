"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.infrastructure import assets

sys.modules[__name__] = assets

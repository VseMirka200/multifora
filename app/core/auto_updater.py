"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.integrations import auto_updater

sys.modules[__name__] = auto_updater

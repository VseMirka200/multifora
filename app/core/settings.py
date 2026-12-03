"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.ui.settings import bindings as settings

sys.modules[__name__] = settings

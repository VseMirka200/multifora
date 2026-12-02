"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.integrations import craft_install

sys.modules[__name__] = craft_install

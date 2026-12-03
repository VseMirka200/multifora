"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.integrations import update_checker

sys.modules[__name__] = update_checker

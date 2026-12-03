"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.config import app_identity

sys.modules[__name__] = app_identity

"""Старый путь импорта. Основной код находится в app.config.app_identity."""

import sys

from app.config import app_identity

sys.modules[__name__] = app_identity

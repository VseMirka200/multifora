"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.infrastructure import app_ipc

sys.modules[__name__] = app_ipc

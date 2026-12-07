"""Старый путь импорта. Основной код находится в app.infrastructure.app_ipc."""

import sys

from app.infrastructure import app_ipc

sys.modules[__name__] = app_ipc

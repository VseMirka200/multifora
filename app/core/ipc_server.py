"""Старый путь импорта. Основной код находится в app.infrastructure.ipc_server."""

import sys

from app.infrastructure import ipc_server

sys.modules[__name__] = ipc_server

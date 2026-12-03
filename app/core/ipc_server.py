"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.infrastructure import ipc_server

sys.modules[__name__] = ipc_server

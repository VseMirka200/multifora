"""Старый путь импорта. Основной код находится в app.infrastructure.runtime_logging."""

import sys

from app.infrastructure import runtime_logging

sys.modules[__name__] = runtime_logging

"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.infrastructure import runtime_logging

sys.modules[__name__] = runtime_logging

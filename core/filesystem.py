"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.infrastructure import filesystem

sys.modules[__name__] = filesystem

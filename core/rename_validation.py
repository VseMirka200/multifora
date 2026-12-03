"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.services import rename_validation

sys.modules[__name__] = rename_validation

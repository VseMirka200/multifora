"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.services import rename_plan

sys.modules[__name__] = rename_plan

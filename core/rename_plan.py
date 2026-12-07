"""Старый путь импорта. Основной код находится в app.services.rename_plan."""

import sys

from app.services import rename_plan

sys.modules[__name__] = rename_plan

"""Старый путь импорта. Основной код находится в app.services.rename_validation."""

import sys

from app.services import rename_validation

sys.modules[__name__] = rename_validation

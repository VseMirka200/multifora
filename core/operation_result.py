"""Старый путь импорта. Основной код находится в app.domain.operation_result."""

import sys

from app.domain import operation_result

sys.modules[__name__] = operation_result

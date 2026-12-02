"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.domain import operation_result

sys.modules[__name__] = operation_result

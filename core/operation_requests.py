"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.domain import operation_requests

sys.modules[__name__] = operation_requests

"""Старый путь импорта. Основной код находится в app.domain.operation_requests."""

import sys

from app.domain import operation_requests

sys.modules[__name__] = operation_requests

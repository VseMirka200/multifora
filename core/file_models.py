"""Старый путь импорта. Основной код находится в app.domain.file_models."""

import sys

from app.domain import file_models

sys.modules[__name__] = file_models

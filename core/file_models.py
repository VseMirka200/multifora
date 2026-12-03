"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.domain import file_models

sys.modules[__name__] = file_models

"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.domain import rename_templates

sys.modules[__name__] = rename_templates

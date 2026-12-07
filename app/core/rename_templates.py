"""Старый путь импорта. Основной код находится в app.domain.rename_templates."""

import sys

from app.domain import rename_templates

sys.modules[__name__] = rename_templates

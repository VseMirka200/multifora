"""Старый путь импорта. Основной код находится в app.integrations.updates.checker."""

import sys

from app.integrations.updates import checker as update_checker

sys.modules[__name__] = update_checker

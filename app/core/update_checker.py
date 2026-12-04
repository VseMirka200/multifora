"""Старый путь импорта. Основной код находится в app.integrations.update_checker."""

import sys

from app.integrations import update_checker

sys.modules[__name__] = update_checker

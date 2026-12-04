"""Старый путь импорта. Основной код находится в app.services.rename_transaction."""

import sys

from app.services import rename_transaction

sys.modules[__name__] = rename_transaction

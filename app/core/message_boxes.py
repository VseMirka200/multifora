"""Старый путь импорта. Основной код находится в app.ui.message_boxes."""

import sys

from app.ui import message_boxes

sys.modules[__name__] = message_boxes

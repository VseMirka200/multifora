"""Старый путь импорта. Основной код находится в app.ui.widgets.message_boxes."""

import sys

from app.ui.widgets import message_boxes

sys.modules[__name__] = message_boxes

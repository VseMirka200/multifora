"""Сохраняет совместимость с прежним путём импорта."""

import sys

from app.ui import message_boxes

sys.modules[__name__] = message_boxes

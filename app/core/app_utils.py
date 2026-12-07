"""Совместимость с прежним расположением функций профиля и Qt."""

from app.infrastructure.app_data import _debug_log as _debug_log
from app.infrastructure.app_data import _get_app_data_dir as _get_app_data_dir
from app.infrastructure.app_data import _log_ignored_error as _log_ignored_error
from app.ui.qt_utils import signals_blocked as signals_blocked

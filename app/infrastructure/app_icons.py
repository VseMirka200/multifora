import ctypes
import os
import subprocess
import sys
from ctypes import wintypes
from hashlib import sha256
from pathlib import Path
from uuid import UUID

from PySide6.QtCore import QSaveFile, Qt
from PySide6.QtGui import QImage, QImageWriter

from app.config.app_identity import APP_DISPLAY_NAME
from app.infrastructure.app_data import _debug_log, _get_app_data_dir
from app.infrastructure.assets import application_entry_path, asset_path, gui_python_executable

_APP_USER_MODEL_ID = "Multifora.App"
_APP_USER_MODEL_PROPERTY_SET = UUID("9f4c2855-9f79-4b39-a8d0-e1d42de1d5f3")
_PROPERTY_STORE_IID = UUID("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99")
_GUID = ctypes.c_ubyte * 16


class _PropertyKey(ctypes.Structure):
    _fields_ = [("format_id", _GUID), ("property_id", wintypes.DWORD)]


class _PropVariantValue(ctypes.Union):
    _fields_ = [("string", ctypes.c_wchar_p), ("storage", ctypes.c_void_p * 2)]


class _PropVariant(ctypes.Structure):
    _fields_ = [
        ("type", wintypes.USHORT),
        ("reserved", wintypes.USHORT * 3),
        ("value", _PropVariantValue),
    ]


def _find_icon(relative_path: str) -> str | None:
    path = asset_path(relative_path)
    return str(path) if path.is_file() else None


def _get_app_icon_path():
    """Возвращает путь к PNG-иконке приложения (если есть)."""
    return _find_icon("branding/icon.png")


def _get_app_icon_ico_path():
    """Возвращает путь к ICO-иконке приложения (если есть)."""
    return _find_icon("icon.ico")


def _get_app_icon_qt_path():
    """Возвращает PNG для интерфейса с резервной ICO-иконкой."""
    return _get_app_icon_path() or _get_app_icon_ico_path()


def _set_app_user_model_id():
    """Устанавливает AppUserModelID для корректной иконки в панели задач Windows."""
    if os.name != "nt":
        return
    try:
        set_app_id = ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID
        set_app_id.argtypes = (wintypes.LPCWSTR,)
        set_app_id.restype = ctypes.HRESULT
        set_app_id(_APP_USER_MODEL_ID)
    except Exception as error:
        _debug_log(f"Ошибка установки AppUserModelID: {error}")


def set_windows_taskbar_icon(window_handle: int) -> None:
    """Задаёт значок и команду запуска для кнопки на панели задач Windows."""
    if os.name != "nt":
        return
    try:
        icon_path = _get_taskbar_icon_path()
        if not icon_path:
            return

        executable = gui_python_executable()
        arguments = [executable] if getattr(sys, "frozen", False) else [executable, str(application_entry_path())]
        properties = (
            (2, subprocess.list2cmdline(arguments)),  # Команда повторного запуска.
            (3, f"{icon_path},0"),  # Значок для закреплённой кнопки.
            (4, APP_DISPLAY_NAME),  # Название для закреплённой кнопки.
            (5, _APP_USER_MODEL_ID),  # Идентификатор для группировки окон.
        )

        get_store = ctypes.windll.shell32.SHGetPropertyStoreForWindow
        get_store.argtypes = (wintypes.HWND, ctypes.POINTER(_GUID), ctypes.POINTER(ctypes.c_void_p))
        get_store.restype = ctypes.HRESULT
        store = ctypes.c_void_p()
        get_store(
            window_handle, ctypes.byref(_GUID.from_buffer_copy(_PROPERTY_STORE_IID.bytes_le)), ctypes.byref(store)
        )

        release = ctypes.WINFUNCTYPE(wintypes.ULONG)(2, "Release")
        set_value = ctypes.WINFUNCTYPE(ctypes.HRESULT, ctypes.POINTER(_PropertyKey), ctypes.POINTER(_PropVariant))(
            6, "SetValue"
        )
        try:
            for property_id, value in properties:
                key = _PropertyKey(_GUID.from_buffer_copy(_APP_USER_MODEL_PROPERTY_SET.bytes_le), property_id)
                variant = _PropVariant(type=31, value=_PropVariantValue(string=value))  # VT_LPWSTR, строка UTF-16.
                set_value(store, ctypes.byref(key), ctypes.byref(variant))
        finally:
            release(store)
    except Exception as error:
        _debug_log(f"Ошибка установки иконки панели задач: {error}")


def _get_taskbar_icon_path() -> str | None:
    """Меняет путь при смене рисунка, чтобы Windows перечитала значок."""
    source_path = _get_shortcut_icon_path()
    if not source_path:
        return None

    try:
        data = Path(source_path).read_bytes()
        revision = sha256(data).hexdigest()[:16]
        path = Path(_get_app_data_dir()) / f"taskbar-icon-{revision}.ico"
        if path.is_file():
            return str(path)

        output = QSaveFile(str(path))
        if output.open(QSaveFile.OpenModeFlag.WriteOnly):
            if output.write(data) == len(data):
                if output.commit():
                    return str(path)
            else:
                output.cancelWriting()
            _debug_log(f"Ошибка записи иконки панели задач: {output.errorString()}")
        else:
            _debug_log(f"Ошибка открытия иконки панели задач: {output.errorString()}")
    except OSError as error:
        _debug_log(f"Ошибка подготовки иконки панели задач: {error}")
    return source_path


def _icon_needs_refresh(png_path: str, ico_path: str) -> bool:
    if not os.path.exists(ico_path):
        return True
    try:
        return os.path.getmtime(png_path) > os.path.getmtime(ico_path)
    except OSError as error:
        _debug_log(f"Ошибка сравнения дат изменения иконок: {error}")
        return False


def _get_shortcut_icon_path():
    """Гарантирует наличие ICO-иконки для ярлыков и возвращает ее путь."""
    try:
        bundled_ico_path = _get_app_icon_ico_path()
        if bundled_ico_path:
            return bundled_ico_path

        png_path = _get_app_icon_path()
        if not png_path:
            return None

        generated_ico_path = os.path.join(_get_app_data_dir(), "app_icon.ico")
        if not _icon_needs_refresh(png_path, generated_ico_path):
            return generated_ico_path
        image = QImage(png_path)
        if image.isNull():
            _debug_log(f"Ошибка чтения PNG-иконки: {png_path}")
            return None
        if max(image.width(), image.height()) > 256:
            image = image.scaled(
                256, 256, Qt.AspectRatioMode.KeepAspectRatio, Qt.TransformationMode.SmoothTransformation
            )

        output = QSaveFile(generated_ico_path)
        if not output.open(QSaveFile.OpenModeFlag.WriteOnly):
            _debug_log(f"Ошибка открытия ICO для записи: {output.errorString()}")
            return None
        writer = QImageWriter(output, b"ico")
        if not writer.write(image):
            output.cancelWriting()
            _debug_log(f"Ошибка записи ICO: {writer.errorString()}")
            return None
        if not output.commit():
            _debug_log(f"Ошибка сохранения ICO: {output.errorString()}")
            return None
        return generated_ico_path
    except Exception as error:
        _debug_log(f"Ошибка получения иконки для ярлыка: {error}")
        return None

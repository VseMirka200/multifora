import ctypes
import os

from PySide6.QtCore import QSaveFile, Qt
from PySide6.QtGui import QImage, QImageWriter

from app.core.app_utils import _debug_log, _get_app_data_dir
from app.core.assets import asset_path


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
    """Возвращает SVG для интерфейса, с резервными ICO и PNG."""
    return (
        _find_icon("branding/icon.svg")
        or _get_app_icon_ico_path()
        or _get_app_icon_path()
    )


def _set_app_user_model_id():
    """Устанавливает AppUserModelID для корректной иконки в панели задач Windows."""
    if os.name != "nt":
        return
    try:
        ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID(
            "Multifora.App"
        )
    except Exception as error:
        _debug_log(f"Ошибка установки AppUserModelID: {error}")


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

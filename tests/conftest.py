"""Обрабатывает отложенное удаление объектов Qt в тестах без цикла событий приложения."""

import pytest
from PySide6.QtCore import QCoreApplication, QEvent


@pytest.fixture(autouse=True)
def flush_deferred_qt_deletes():
    yield
    # Вне app.exec() вызов processEvents() не обрабатывает события DeferredDelete.
    # Оставшиеся окна замедляют каждое последующее применение глобальных стилей QSS.
    if QCoreApplication.instance() is not None:
        QCoreApplication.sendPostedEvents(None, QEvent.Type.DeferredDelete)

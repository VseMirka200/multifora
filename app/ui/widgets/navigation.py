"""Общая анимация подсветки для навигации по разделам."""

from PySide6.QtCore import QAbstractAnimation, QEasingCurve, QEvent, QPropertyAnimation, Qt
from PySide6.QtWidgets import QButtonGroup, QFrame, QWidget


class AnimatedNavigation(QWidget):
    """Перемещает подсветку под выбранную кнопку группы."""

    def __init__(self):
        super().__init__()
        self._indicator = QFrame(self)
        self._indicator.setObjectName("navigation_indicator")
        self._indicator.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
        self._indicator.hide()
        self._indicator.lower()
        self._indicator_animation = QPropertyAnimation(self._indicator, b"geometry", self)
        self._indicator_animation.setDuration(180)
        self._indicator_animation.setEasingCurve(QEasingCurve.Type.OutCubic)

        self.group = QButtonGroup(self)
        self.group.idToggled.connect(self._selection_toggled)

    def currentIndex(self) -> int:
        return self.group.checkedId()

    def setCurrentIndex(self, index: int) -> None:
        if button := self.group.button(index):
            button.setChecked(True)

    def _selection_toggled(self, _index: int, checked: bool) -> None:
        if checked:
            if layout := self.layout():
                layout.activate()
            self._sync_indicator(animate=True)

    def _sync_indicator(self, *, animate: bool) -> None:
        active = self.group.checkedButton()
        if active is None or not self.isVisible():
            return

        target = active.geometry()
        animation = self._indicator_animation
        if animate and animation.state() == QAbstractAnimation.State.Running and animation.endValue() == target:
            return

        current = self._indicator.geometry()
        animation.stop()
        if animate and self._indicator.isVisible() and current != target:
            animation.setStartValue(current)
            animation.setEndValue(target)
            animation.start()
        else:
            self._indicator.setGeometry(target)
            self._indicator.show()

    def event(self, event):
        result = super().event(event)
        if event.type() in (QEvent.Type.Show, QEvent.Type.Resize, QEvent.Type.LayoutRequest):
            running = self._indicator_animation.state() == QAbstractAnimation.State.Running
            self._sync_indicator(animate=running and event.type() != QEvent.Type.Show)
        return result

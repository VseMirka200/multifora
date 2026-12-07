"""Переключатель параметров в настройках."""

from PySide6.QtCore import QRectF, Qt
from PySide6.QtGui import QColor, QPainter, QPen
from PySide6.QtWidgets import QCheckBox

from app.ui.theme.palette import standard_palette
from app.ui.widgets.theme import resolve_widget_theme_mode


class SettingsSwitch(QCheckBox):
    def __init__(self):
        super().__init__()
        height = 24
        self.setFixedSize(44, height)
        # Общий стиль ограничивает высоту QCheckBox и обрезает обводку переключателя.
        self.setStyleSheet(f"SettingsSwitch {{ min-height: {height}px; max-height: {height}px; }}")
        self.setCursor(Qt.CursorShape.PointingHandCursor)

    def hitButton(self, pos):
        return self.rect().contains(pos)

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.setPen(Qt.PenStyle.NoPen)
        colors = standard_palette(resolve_widget_theme_mode(self))
        track = QRectF(0, 0, 38, 18)
        track.moveCenter(QRectF(self.rect()).center())
        track_color = "accent" if self.isChecked() and self.isEnabled() else "hover_border"
        painter.setBrush(QColor(colors[track_color]))
        painter.drawRoundedRect(track, 9, 9)
        painter.setBrush(QColor(colors["on_accent"]))
        thumb_x = track.right() - 16 if self.isChecked() else track.left() + 2
        painter.drawEllipse(QRectF(thumb_x, track.top() + 2, 14, 14))
        if self.hasFocus():
            painter.setPen(QPen(QColor(colors["accent"]), 1))
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.drawRoundedRect(track.adjusted(-1.5, -1.5, 1.5, 1.5), 10.5, 10.5)

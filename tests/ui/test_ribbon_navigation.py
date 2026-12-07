import pytest
from PySide6.QtCore import QAbstractAnimation, QPoint, Qt
from PySide6.QtTest import QSignalSpy, QTest
from PySide6.QtWidgets import QApplication, QFrame

from app.ui.theme.control_styles import TAB_BAR_HEIGHT, build_operations_tab_bar_style
from app.ui.theme.palette import standard_palette
from app.ui.window.ribbon import RibbonNavigation


@pytest.fixture
def navigation():
    app = QApplication.instance() or QApplication([])
    bar = RibbonNavigation()
    bar.setStyleSheet(build_operations_tab_bar_style("dark"))
    bar.setFixedHeight(TAB_BAR_HEIGHT)
    bar.resize(640, TAB_BAR_HEIGHT)
    bar.addTab("Переименование")
    bar.addTab("Сжатие")
    bar.layout().addStretch()
    bar.addTab("Справка")
    bar.show()
    app.processEvents()
    yield bar
    bar.close()
    bar.deleteLater()


def test_indicator_moves_and_resizes_under_clicked_tab(navigation):
    first, second = (navigation.group.button(index) for index in (0, 1))
    indicator = navigation.findChild(QFrame, "navigation_indicator")
    animation = navigation._indicator_animation
    start = first.geometry()
    assert indicator.geometry() == start
    assert navigation.childAt(first.geometry().center()) is first

    changes = QSignalSpy(navigation.currentChanged)
    QTest.mousePress(second, Qt.MouseButton.LeftButton)
    QApplication.processEvents()
    assert second.hasFocus()
    assert navigation.currentIndex() == 0
    assert animation.state() == QAbstractAnimation.State.Stopped
    assert indicator.geometry() == start
    image = navigation.grab().toImage()
    scale = image.devicePixelRatio()
    accent = standard_palette("dark")["accent"]
    x = round(second.geometry().center().x() * scale)
    y = round(second.y() * scale)
    assert accent not in {image.pixelColor(x, row).name() for row in range(y, y + 3)}

    QTest.mouseRelease(second, Qt.MouseButton.LeftButton)
    QApplication.processEvents()
    assert navigation.currentIndex() == 1
    assert changes.count() == 1
    assert animation.state() == QAbstractAnimation.State.Running

    target = second.geometry()
    animation.setCurrentTime(animation.duration() // 3)
    middle = indicator.geometry()
    assert start.x() < middle.x() < target.x()
    assert target.width() < middle.width() < start.width()

    image = navigation.grab().toImage()
    scale = image.devicePixelRatio()
    y = round(middle.top() * scale)
    moving_edge = image.pixelColor(round(middle.center().x() * scale), y)
    target_edge = image.pixelColor(round((target.right() - 10) * scale), y)
    assert moving_edge.name() == accent
    assert target_edge.name() != accent

    animation.setCurrentTime(animation.duration())
    assert indicator.geometry() == second.geometry()


def test_releasing_mouse_outside_tab_keeps_highlight_on_current_tab(navigation):
    first, second = (navigation.group.button(index) for index in (0, 1))
    changes = QSignalSpy(navigation.currentChanged)
    outside = QPoint(second.width() + 8, second.height() // 2)

    QTest.mousePress(second, Qt.MouseButton.LeftButton)
    QTest.mouseMove(second, outside)
    QTest.mouseRelease(second, Qt.MouseButton.LeftButton, pos=outside)
    QApplication.processEvents()

    assert changes.count() == 0
    assert navigation.currentIndex() == 0
    assert navigation.findChild(QFrame, "navigation_indicator").geometry() == first.geometry()


def test_keyboard_switch_continues_from_current_position_and_tracks_layout(navigation):
    indicator = navigation.findChild(QFrame, "navigation_indicator")
    animation = navigation._indicator_animation
    middle_tab = navigation.group.button(1)
    last_tab = navigation.group.button(2)
    navigation.group.button(0).setFocus()

    QTest.keyClick(navigation.group.button(0), Qt.Key.Key_Right)
    assert middle_tab.hasFocus()
    animation.setCurrentTime(animation.duration() // 3)
    partial = indicator.geometry()
    QTest.keyClick(middle_tab, Qt.Key.Key_Right)
    assert navigation.currentIndex() == 2
    assert last_tab.hasFocus()
    assert indicator.geometry() == partial

    navigation.resize(760, TAB_BAR_HEIGHT)
    QApplication.processEvents()
    animation.setCurrentTime(animation.duration())
    assert indicator.geometry() == last_tab.geometry()


@pytest.mark.parametrize("theme", ["dark", "light"])
def test_indicator_is_visible_behind_the_tab_in_both_themes(navigation, theme):
    navigation.setStyleSheet(build_operations_tab_bar_style(theme))
    QApplication.processEvents()
    button = navigation.group.checkedButton()
    sample = button.mapTo(navigation, QPoint(5, button.height() // 2))
    image = navigation.grab().toImage()
    scale = image.devicePixelRatio()
    color = image.pixelColor(round(sample.x() * scale), round(sample.y() * scale))
    assert color.name() == standard_palette(theme)["inactive_accent"]

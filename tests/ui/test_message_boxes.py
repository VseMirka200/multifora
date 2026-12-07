import os
import unittest
from types import SimpleNamespace
from unittest.mock import patch

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QEvent, QRect, Qt, QTimer
from PySide6.QtGui import QFontMetrics, QKeyEvent
from PySide6.QtTest import QTest
from PySide6.QtWidgets import (
    QApplication,
    QBoxLayout,
    QCheckBox,
    QDialog,
    QHBoxLayout,
    QLabel,
    QMessageBox,
    QPushButton,
    QScrollArea,
    QSizePolicy,
    QWidget,
)

from app.ui.theme.control_styles import FIELD_HEIGHT
from app.ui.widgets.message_boxes import (
    show_app_choice,
    show_app_confirmation,
    show_app_confirmation_with_checkbox,
)


class MessageBoxTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self):
        self.parent = QWidget()
        self.parent._effective_theme_mode = "dark"
        self.parent.setStyleSheet('QPushButton[buttonVariant="secondary"] { background: #333333; }')

    def tearDown(self):
        self.parent.deleteLater()

    def test_long_engine_message_uses_scrollable_content(self):
        captured = {}

        def close_dialog(dialog):
            captured["dialog"] = dialog
            return int(QDialog.DialogCode.Rejected)

        with patch.object(QDialog, "exec", new=close_dialog):
            show_app_choice(
                self.parent,
                "Ошибка конвертации",
                "Длинное описание ошибки\n" * 50,
                (("ok", "Понятно", "secondary"),),
                cancel_key="ok",
            )
        dialog = captured["dialog"]
        scroll = dialog.findChild(QScrollArea, "appMessageTextScroll")
        self.assertIsNotNone(scroll)
        self.assertLessEqual(scroll.maximumHeight(), dialog.screen().availableGeometry().height() // 2)
        self.assertTrue(scroll.widget().wordWrap())
        self.assertEqual(scroll.widget().textFormat(), Qt.TextFormat.PlainText)

    def test_buttons_stack_on_narrow_screens(self):
        captured = {}
        screen = SimpleNamespace(availableGeometry=lambda: QRect(0, 0, 300, 500))

        def close_dialog(dialog):
            captured["dialog"] = dialog
            return int(QDialog.DialogCode.Rejected)

        with patch.object(QDialog, "screen", return_value=screen), patch.object(QDialog, "exec", new=close_dialog):
            show_app_choice(
                self.parent,
                "Операция",
                "Выберите действие",
                (("first", "Добавить содержимое", "secondary"), ("second", "Выбрать другую папку", "secondary")),
            )
        dialog = captured["dialog"]
        button_layout = dialog.layout().itemAt(dialog.layout().count() - 1).layout()
        self.assertEqual(button_layout.direction(), QBoxLayout.Direction.TopToBottom)
        self.assertLessEqual(dialog.width(), 268)

    def test_choice_dialog_uses_shared_layout_and_button_style(self):
        captured = {}

        def click_second(dialog):
            captured["dialog"] = dialog
            dialog.findChild(QPushButton, "appMessageButton_second").click()
            return int(QDialog.DialogCode.Accepted)

        with patch.object(QDialog, "exec", new=click_second):
            result = show_app_choice(
                self.parent,
                "Проверка",
                "Единое оформление уведомления",
                (
                    ("first", "Первый", "secondary"),
                    ("second", "Второй", "secondary"),
                ),
                default_key="first",
                cancel_key="second",
            )

        self.assertEqual(result, "second")
        dialog = captured["dialog"]
        self.assertEqual(dialog.objectName(), "appMessageDialog")
        self.assertEqual(dialog.styleSheet(), self.parent.styleSheet())
        for button in dialog.findChildren(QPushButton):
            self.assertEqual(button.height(), FIELD_HEIGHT)
            self.assertEqual(
                button.sizePolicy().horizontalPolicy(),
                QSizePolicy.Policy.Expanding,
            )
        self.assertEqual(
            dialog.findChild(QPushButton, "appMessageButton_first").property("buttonVariant"),
            "secondary",
        )
        self.assertEqual(
            dialog.findChild(QPushButton, "appMessageButton_second").property("buttonVariant"),
            "secondary",
        )
        self.assertEqual(
            dialog.findChild(QPushButton, "appMessageButton_first").styleSheet(),
            dialog.findChild(QPushButton, "appMessageButton_second").styleSheet(),
        )

    def test_confirmation_treats_window_close_as_no(self):
        with patch.object(
            QDialog,
            "exec",
            new=lambda _dialog: int(QDialog.DialogCode.Rejected),
        ):
            accepted = show_app_confirmation(
                self.parent,
                "Подтверждение",
                "Продолжить?",
                icon=QMessageBox.Icon.Question,
            )

        self.assertFalse(accepted)

    def test_confirmation_buttons_use_consistent_labels_and_styles(self):
        def close_dialog(dialog):
            yes = dialog.findChild(QPushButton, "appMessageButton_yes")
            no = dialog.findChild(QPushButton, "appMessageButton_no")
            name = dialog.windowTitle()
            self.assertEqual(yes.text(), f"{name} (Enter)")
            self.assertEqual(no.text(), "Отмена (Esc)")
            self.assertEqual(yes.property("buttonVariant"), "primary")
            self.assertEqual(no.property("buttonVariant"), "secondary")
            return int(QDialog.DialogCode.Rejected)

        with patch.object(QDialog, "exec", new=close_dialog):
            for label, destructive in (("Конвертировать", False), ("Переименовать", False), ("Заменить", True)):
                with self.subTest(label=label):
                    show_app_confirmation(
                        self.parent, label, "Продолжить?", yes_text=label, no_text="Отмена", destructive=destructive
                    )
            show_app_confirmation_with_checkbox(self.parent, "Удалить", "Убрать из списка?", "Переместить в корзину")

    def test_confirmation_keyboard_shortcuts_choose_yes_and_no(self):
        self.parent.show()
        for key, accepted in (
            (Qt.Key.Key_Return, True),
            (Qt.Key.Key_Enter, True),
            (Qt.Key.Key_Y, True),
            ("Н", True),
            (Qt.Key.Key_Escape, False),
            (Qt.Key.Key_Delete, False),
            (Qt.Key.Key_N, False),
            ("Т", False),
        ):
            with self.subTest(key=key):
                activated = []

                def press_key(key=key, activated=activated):
                    dialog = self.app.activeModalWidget()
                    focus = dialog.focusWidget()
                    if isinstance(key, str):
                        event = QKeyEvent(QEvent.Type.KeyPress, ord(key), Qt.KeyboardModifier.NoModifier, key.lower())
                        self.app.sendEvent(focus, event)
                    else:
                        QTest.keyClick(focus, key)
                    activated.append(not dialog.isVisible())
                    if dialog.isVisible():
                        dialog.reject()

                QTimer.singleShot(30, press_key)
                result = show_app_confirmation(self.parent, "Подтверждение конвертации", "Начать конвертацию?")
                self.assertEqual(activated, [True])
                self.assertEqual(result, accepted)

    def test_destructive_confirmation_uses_enter_and_escape(self):
        self.parent.show()
        for key, focus_key, expected in (
            (Qt.Key.Key_Return, "no", True),
            (Qt.Key.Key_Enter, "no", True),
            (Qt.Key.Key_Escape, "yes", False),
        ):
            with self.subTest(key=key):
                closed = []

                def press_key(key=key, focus_key=focus_key, closed=closed):
                    dialog = self.app.activeModalWidget()
                    focus = dialog.findChild(QPushButton, f"appMessageButton_{focus_key}")
                    focus.setFocus()
                    QTest.keyClick(focus, key)
                    closed.append(not dialog.isVisible())
                    if dialog.isVisible():
                        dialog.reject()

                QTimer.singleShot(30, press_key)
                self.assertEqual(
                    show_app_confirmation(self.parent, "Замена", "Заменить исходники?", destructive=True),
                    expected,
                )
                self.assertEqual(closed, [True])

    def test_clear_confirmation_with_checkbox_uses_enter_and_escape(self):
        self.parent.show()
        for key, expected in (
            (Qt.Key.Key_Return, True),
            (Qt.Key.Key_Enter, True),
            (Qt.Key.Key_Escape, False),
        ):
            with self.subTest(key=key):
                closed = []

                def press_key(key=key, closed=closed):
                    dialog = self.app.activeModalWidget()
                    checkbox = dialog.findChild(QCheckBox, "appMessageCheckbox")
                    checkbox.setFocus()
                    QTest.keyClick(checkbox, key)
                    closed.append(not dialog.isVisible())
                    if dialog.isVisible():
                        dialog.reject()

                QTimer.singleShot(30, press_key)
                self.assertEqual(
                    show_app_confirmation_with_checkbox(
                        self.parent,
                        "Очистка списка",
                        "Убрать все элементы из списка?",
                        "Переместить файлы в корзину",
                        yes_text="Очистить",
                    ),
                    (expected, False),
                )
                self.assertEqual(closed, [True])

    def test_destructive_confirmation_accepts_letters_with_cancel_focused(self):
        self.parent.show()
        for text, key, modifiers, expected, handled in (
            ("y", Qt.Key.Key_Y, Qt.KeyboardModifier.NoModifier, True, True),
            ("н", Qt.Key.Key_unknown, Qt.KeyboardModifier.NoModifier, True, True),
            ("Н", Qt.Key.Key_unknown, Qt.KeyboardModifier.ShiftModifier, True, True),
            ("т", Qt.Key.Key_unknown, Qt.KeyboardModifier.NoModifier, False, True),
            ("y", Qt.Key.Key_Y, Qt.KeyboardModifier.ControlModifier, False, False),
        ):
            with self.subTest(text=text, key=key, modifiers=modifiers):
                closed = []

                def press_key(text=text, key=key, modifiers=modifiers, closed=closed):
                    dialog = self.app.activeModalWidget()
                    cancel = dialog.findChild(QPushButton, "appMessageButton_no")
                    cancel.setFocus()
                    event = QKeyEvent(QEvent.Type.KeyPress, key, modifiers, text)
                    self.app.sendEvent(cancel, event)
                    closed.append(not dialog.isVisible())
                    if dialog.isVisible():
                        dialog.reject()

                QTimer.singleShot(30, press_key)
                self.assertEqual(
                    show_app_confirmation(
                        self.parent,
                        "Замена исходников",
                        "Исходные файлы будут заменены.",
                        yes_text="Заменить",
                        no_text="Отмена",
                        destructive=True,
                    ),
                    expected,
                )
                self.assertEqual(closed, [handled])

    def test_choice_buttons_fit_long_labels(self):
        captured = {}
        screen = SimpleNamespace(availableGeometry=lambda: QRect(0, 0, 1920, 1080))

        def close_dialog(dialog):
            captured["dialog"] = dialog
            return int(QDialog.DialogCode.Rejected)

        with patch.object(QDialog, "screen", return_value=screen), patch.object(QDialog, "exec", new=close_dialog):
            show_app_choice(
                self.parent,
                "Добавление папки",
                "Выберите способ добавления",
                (
                    ("folder", "Добавить папку", "secondary"),
                    ("contents", "Добавить содержимое", "secondary"),
                    ("cancel", "Отмена", "secondary"),
                ),
                cancel_key="cancel",
            )

        dialog = captured["dialog"]
        buttons = dialog.findChildren(QPushButton)
        for button in buttons:
            text_width = QFontMetrics(button.font()).horizontalAdvance(button.text())
            self.assertGreaterEqual(button.minimumWidth(), text_width + 20)

        required_width = sum(button.minimumWidth() for button in buttons) + 8 * (len(buttons) - 1) + 24
        self.assertGreaterEqual(dialog.minimumWidth(), required_width)

    def test_confirmation_with_checkbox_returns_both_choices(self):
        captured = {}

        def check_and_accept(dialog):
            captured["dialog"] = dialog
            dialog.findChild(QCheckBox, "appMessageCheckbox").setChecked(True)
            dialog.findChild(QPushButton, "appMessageButton_yes").click()
            return int(QDialog.DialogCode.Accepted)

        with patch.object(QDialog, "exec", new=check_and_accept):
            accepted, checked = show_app_confirmation_with_checkbox(
                self.parent,
                "Удаление из списка",
                "Убрать выбранные элементы?",
                "Переместить выбранные файлы в корзину",
            )

        self.assertTrue(accepted)
        self.assertTrue(checked)
        self.assertLessEqual(captured["dialog"].maximumWidth(), 560)
        icon = captured["dialog"].findChild(QLabel, "appMessageIcon")
        self.assertEqual(icon.width(), 28)
        self.assertEqual(
            icon.sizePolicy().verticalPolicy(),
            QSizePolicy.Policy.Expanding,
        )
        extra_row = captured["dialog"].findChild(QHBoxLayout, "appMessageExtraRow")
        self.assertEqual(extra_row.itemAt(0).spacerItem().sizeHint().width(), 38)


if __name__ == "__main__":
    unittest.main()

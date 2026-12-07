"""Разметка карточек и подписей на страницах операций."""

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QBoxLayout, QFrame, QHBoxLayout, QLabel, QSizePolicy, QVBoxLayout, QWidget

from app.ui.theme.control_styles import MARGINS_NONE, SPACE_XS


def create_operation_label(text: str) -> QLabel:
    label = QLabel(text)
    label.setObjectName("tab_section_label")
    label.setWordWrap(True)
    label.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
    return label


def labeled_field_layout(label_text: str, field: QWidget, *, spacing: int = SPACE_XS) -> tuple[QVBoxLayout, QLabel]:
    field_layout = QVBoxLayout()
    field_layout.setContentsMargins(*MARGINS_NONE)
    field_layout.setSpacing(spacing)
    label = create_operation_label(label_text)
    label.setBuddy(field)
    if not field.accessibleName():
        field.setAccessibleName(label_text.rstrip(":"))
    field_layout.addWidget(label)
    field_layout.addWidget(field)
    return field_layout, label


def add_labeled_field(layout: QBoxLayout, label_text: str, field: QWidget, *, stretch: int = 0) -> QLabel:
    field_layout, label = labeled_field_layout(label_text, field)
    layout.addLayout(field_layout, stretch)
    return label


def add_vertical_divider(layout: QHBoxLayout) -> QFrame:
    divider = QFrame()
    divider.setObjectName("section_line")
    divider.setFixedWidth(1)
    divider.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Expanding)
    layout.addWidget(divider)
    return divider

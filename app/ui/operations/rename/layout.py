from PySide6.QtWidgets import QHBoxLayout, QSpinBox, QWidget

from app.ui.operations.layout import labeled_field_layout
from app.ui.theme.control_styles import MARGINS_NONE, SPACE_NONE, SPACE_XS


def configure_layout(layout, *, margins=MARGINS_NONE, spacing=SPACE_NONE):
    layout.setContentsMargins(*margins)
    layout.setSpacing(spacing)
    return layout


def create_param_block(label_text: str, field: QWidget, *, spacing: int = SPACE_XS) -> QWidget:
    container = QWidget()
    layout, _ = labeled_field_layout(label_text, field, spacing=spacing)
    container.setLayout(layout)
    return container


def create_spin_param_block(label_text: str, spinbox: QSpinBox, *, spacing: int = SPACE_NONE) -> QWidget:
    spinbox.setProperty("renameTemplateField", True)

    field_container = QWidget()
    field_layout = QHBoxLayout(field_container)
    configure_layout(field_layout, margins=MARGINS_NONE, spacing=spacing)
    field_layout.addWidget(spinbox, 1)
    return create_param_block(label_text, field_container)

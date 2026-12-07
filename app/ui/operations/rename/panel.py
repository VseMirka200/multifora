from PySide6.QtCore import Qt
from PySide6.QtWidgets import QVBoxLayout, QWidget

from app.ui.operations.layout import add_labeled_field, add_vertical_divider
from app.ui.theme.control_styles import MARGINS_NONE, SPACE_MD, SPACE_SM
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button
from app.ui.widgets.fields import MenuLikeComboBox, setup_standard_dropdown
from app.ui.window.ribbon import RibbonPage


class RenamePanelMixin:
    def _create_rename_operation_page(self) -> None:
        """Создаёт страницу переименования."""
        self.combo_templates = MenuLikeComboBox()
        self.combo_templates.currentTextChanged.connect(self.on_template_selected)
        setup_standard_dropdown(self.combo_templates)

        self.template_params_widget = QWidget()
        self.template_params_widget.setObjectName("template_params_widget")
        self.template_params_widget.setVisible(False)
        self.template_params_layout = QVBoxLayout(self.template_params_widget)
        self.template_params_layout.setContentsMargins(*MARGINS_NONE)
        self.template_params_layout.setSpacing(SPACE_SM)

        self.btn_apply_rename = IconButton("Переименовать")
        self.btn_apply_rename.setAccessibleName("Переименовать")
        self.btn_apply_rename.setToolTip("Переименовать")
        self.btn_apply_rename.clicked.connect(self.apply_rename)
        self.btn_apply_rename.setEnabled(False)

        setup_standard_primary_button(self.btn_apply_rename)
        page = RibbonPage("rename", with_card=True)

        row = page.row
        row.setSpacing(SPACE_MD)
        rule_column = QVBoxLayout()
        rule_column.setSpacing(SPACE_SM)
        add_labeled_field(rule_column, "Правило", self.combo_templates)
        self.template_numbering_mode_field = self.create_numbering_mode_field()
        rule_column.addWidget(self.template_numbering_mode_field)
        row.addLayout(rule_column)
        self.template_params_divider = add_vertical_divider(row)
        self.template_params_divider.hide()
        parameters = QVBoxLayout()
        parameters.setSpacing(SPACE_SM)
        parameters.addWidget(self.template_params_widget)
        row.addLayout(parameters, 3)
        row.setAlignment(rule_column, Qt.AlignmentFlag.AlignTop)
        self._add_operations_page(page, "Переименование")
        QWidget.setTabOrder(self.combo_templates, self.template_numbering_mode_field)

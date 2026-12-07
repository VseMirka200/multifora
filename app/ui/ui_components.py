"""Старые импорты виджетов. Основные компоненты находятся в app.ui.widgets и app.ui.queue."""

from app.ui.queue.selection import operation_file_items as operation_file_items
from app.ui.queue.table import FileListItemAdapter as FileListItemAdapter
from app.ui.queue.table import FileListItemDelegate as FileListItemDelegate
from app.ui.queue.table import FileListModel as FileListModel
from app.ui.queue.table import FileListWidget as FileListWidget
from app.ui.queue.table import FilePreview as FilePreview
from app.ui.queue.table import selected_file_items as selected_file_items
from app.ui.widgets.buttons import FilterToolButton as FilterToolButton
from app.ui.widgets.buttons import IconButton as IconButton
from app.ui.widgets.buttons import draw_dropdown_arrow as draw_dropdown_arrow
from app.ui.widgets.buttons import draw_icon_caption as draw_icon_caption
from app.ui.widgets.buttons import refresh_standard_button_styles as refresh_standard_button_styles
from app.ui.widgets.buttons import setup_standard_action_button as setup_standard_action_button
from app.ui.widgets.buttons import setup_standard_danger_button as setup_standard_danger_button
from app.ui.widgets.buttons import setup_standard_primary_button as setup_standard_primary_button
from app.ui.widgets.buttons import setup_standard_secondary_button as setup_standard_secondary_button
from app.ui.widgets.dialogs import get_russian_text_input as get_russian_text_input
from app.ui.widgets.dialogs import setup_standard_dialog as setup_standard_dialog
from app.ui.widgets.fields import ChoiceButtons as ChoiceButtons
from app.ui.widgets.fields import ComboPopupItemDelegate as ComboPopupItemDelegate
from app.ui.widgets.fields import MenuLikeComboBox as MenuLikeComboBox
from app.ui.widgets.fields import MenuWidthButton as MenuWidthButton
from app.ui.widgets.fields import apply_standard_field_style as apply_standard_field_style
from app.ui.widgets.fields import refresh_standard_field_styles as refresh_standard_field_styles
from app.ui.widgets.fields import setup_clickable_checkbox_label as setup_clickable_checkbox_label
from app.ui.widgets.fields import setup_standard_dropdown as setup_standard_dropdown
from app.ui.widgets.fields import setup_standard_form_label as setup_standard_form_label
from app.ui.widgets.fields import setup_standard_header_dropdown as setup_standard_header_dropdown
from app.ui.widgets.fields import setup_standard_line_input as setup_standard_line_input
from app.ui.widgets.fields import setup_standard_spin_input as setup_standard_spin_input
from app.ui.widgets.menus import ScrollableFilterMenu as ScrollableFilterMenu
from app.ui.widgets.menus import SmoothScrollListWidget as SmoothScrollListWidget
from app.ui.widgets.menus import StandardPopupMenu as StandardPopupMenu
from app.ui.widgets.menus import setup_standard_popup_menu as setup_standard_popup_menu
from app.ui.widgets.menus import sync_standard_menu_width as sync_standard_menu_width
from app.ui.widgets.theme import _refresh_widget_style as _refresh_widget_style
from app.ui.widgets.theme import resolve_widget_theme_mode as resolve_widget_theme_mode
from app.ui.widgets.workspace import DropActionTile as DropActionTile
from app.ui.widgets.workspace import DropZoneOverlay as DropZoneOverlay
from app.ui.widgets.workspace import LoggingStatusBar as LoggingStatusBar

__all__ = [
    "DropActionTile",
    "FileListItemAdapter",
    "FileListModel",
    "FileListWidget",
    "LoggingStatusBar",
]

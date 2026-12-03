from app.ui.theme.control_styles import FIELD_HEIGHT, STANDARD_RADIUS
from app.ui.theme.palette import standard_palette
from app.ui.theme.typography import BODY_PX


def build_standard_field_style(theme: str, kind: str) -> str:
    p = standard_palette(theme)
    if kind == "line":
        return f"""
            QLineEdit {{
                padding: 3px;
                background-color: {p["nav_bg"]};
                color: {p["fg"]};
                border: 1px solid {p["border"]};
                border-radius: {STANDARD_RADIUS}px;
            }}
            QLineEdit:hover:enabled {{
                background-color: {p["hover_bg"]};
                border-color: {p["hover_border"]};
            }}
            QLineEdit::placeholder {{
                color: {p["placeholder"]};
            }}
            QLineEdit:disabled {{
                background-color: {p["disabled_bg"]};
                color: {p["disabled_fg"]};
                border-color: {p["disabled_border"]};
            }}
        """
    if kind == "textedit":
        return f"""
            QTextEdit {{
                padding: 3px;
                min-height: {FIELD_HEIGHT}px;
                background-color: {p["bg"]};
                color: {p["fg"]};
                border: 1px solid {p["border"]};
                border-radius: {STANDARD_RADIUS}px;
            }}
            QTextEdit:hover:enabled {{
                background-color: {p["hover_bg"]};
                border-color: {p["hover_border"]};
            }}
            QTextEdit::placeholder {{
                color: {p["placeholder"]};
            }}
            QTextEdit:disabled {{
                background-color: {p["disabled_bg"]};
                color: {p["disabled_fg"]};
                border-color: {p["disabled_border"]};
            }}
        """
    if kind == "spin":
        return f"""
            QSpinBox,
            QDoubleSpinBox,
            QAbstractSpinBox,
            QDateEdit,
            QTimeEdit,
            QDateTimeEdit {{
                padding: 3px;
                background-color: {p["bg"]};
                color: {p["fg"]};
                border: 1px solid {p["border"]};
                border-radius: {STANDARD_RADIUS}px;
            }}
            QSpinBox:hover:enabled,
            QDoubleSpinBox:hover:enabled,
            QAbstractSpinBox:hover:enabled,
            QDateEdit:hover:enabled,
            QTimeEdit:hover:enabled,
            QDateTimeEdit:hover:enabled {{
                background-color: {p["hover_bg"]};
                border-color: {p["hover_border"]};
            }}
            QSpinBox QLineEdit,
            QDoubleSpinBox QLineEdit,
            QAbstractSpinBox QLineEdit,
            QDateEdit QLineEdit,
            QTimeEdit QLineEdit,
            QDateTimeEdit QLineEdit {{
                background-color: transparent;
                color: {p["fg"]};
                border: none;
                padding: 0px;
            }}
            QSpinBox::up-button,
            QSpinBox::down-button,
            QDoubleSpinBox::up-button,
            QDoubleSpinBox::down-button {{
                width: 18px;
                background-color: transparent;
                border: none;
            }}
            QSpinBox:disabled,
            QDoubleSpinBox:disabled,
            QAbstractSpinBox:disabled,
            QDateEdit:disabled,
            QTimeEdit:disabled,
            QDateTimeEdit:disabled {{
                background-color: {p["disabled_bg"]};
                color: {p["disabled_fg"]};
                border-color: {p["disabled_border"]};
            }}
        """
    if kind == "combo":
        return f"""
            QComboBox {{
                padding: 3px;
                background-color: {p["bg"]};
                color: {p["fg"]};
                border: 1px solid {p["border"]};
                border-radius: {STANDARD_RADIUS}px;
                text-align: left;
            }}
            QComboBox::drop-down {{
                background-color: {p["bg"]};
                border-left: 1px solid {p["border"]};
                border-top-right-radius: {STANDARD_RADIUS}px;
                border-bottom-right-radius: {STANDARD_RADIUS}px;
            }}
            QComboBox:on {{
                border-color: {p["accent"]};
            }}
            QComboBox:on::drop-down {{
                border-bottom-right-radius: 0px;
            }}
            QComboBox:hover:enabled {{
                background-color: {p["hover_bg"]};
                border: 1px solid {p["hover_border"]};
            }}
            QComboBox:hover:enabled::drop-down {{
                background-color: {p["hover_bg"]};
            }}
            QComboBox:disabled {{
                background-color: {p["disabled_bg"]};
                color: {p["disabled_fg"]};
                border-color: {p["disabled_border"]};
            }}
            QComboBox:disabled::drop-down {{
                background-color: {p["disabled_bg"]};
                border-left-color: {p["disabled_border"]};
            }}
        """
    if kind == "menu":
        return f"""
            QToolButton#menu_like_combo {{
                font-size: {BODY_PX}px;
                padding: 3px;
                background-color: {p["nav_bg"]};
                color: {p["fg"]};
                border: 1px solid {p["border"]};
                border-radius: {STANDARD_RADIUS}px;
                text-align: left;
                padding-left: 6px;
            }}
            QToolButton#menu_like_combo::menu-indicator {{
                image: none;
                width: 0px;
            }}
            QToolButton#menu_like_combo:hover:enabled {{
                border: 1px solid {p["hover_border"]};
                background-color: {p["hover_bg"]};
            }}
            QToolButton#menu_like_combo[menuOpen="true"]:enabled {{
                border-color: {p["accent"]};
            }}
            QToolButton#menu_like_combo:disabled {{
                color: {p["disabled_fg"]};
                background-color: {p["disabled_bg"]};
                border: 1px solid {p["disabled_border"]};
            }}
        """
    if kind == "header":
        return f"""
            QToolButton#header_cell_tl,
            QToolButton#header_cell_tr {{
                font-size: {BODY_PX}px;
                padding: 3px;
                padding-left: 8px;
                background-color: {p["raised"]};
                color: {p["fg"]};
                border: 1px solid {p["border"]};
                border-radius: {STANDARD_RADIUS}px;
                text-align: left;
            }}
            QToolButton#header_cell_tl:hover,
            QToolButton#header_cell_tr:hover {{
                background-color: {p["hover_bg"]};
                border-color: {p["hover_border"]};
            }}
            QToolButton#header_cell_tl[menuOpen="true"],
            QToolButton#header_cell_tr[menuOpen="true"] {{
                border-color: {p["accent"]};
            }}
            QLineEdit#header_cell_br {{
                font-size: {BODY_PX}px;
                padding: 3px;
                background-color: {p["nav_bg"]};
                color: {p["fg"]};
                border: 1px solid {p["border"]};
                border-radius: {STANDARD_RADIUS}px;
            }}
            QToolButton#header_cell_tl::menu-indicator,
            QToolButton#header_cell_tr::menu-indicator {{
                image: none;
                width: 0px;
            }}
            QToolButton#header_cell_tl:pressed,
            QToolButton#header_cell_tr:pressed {{
                background-color: {p["bg"]};
            }}
            QToolButton#header_cell_tl:disabled,
            QToolButton#header_cell_tr:disabled,
            QLineEdit#header_cell_br:disabled {{
                background-color: {p["disabled_bg"]};
                color: {p["disabled_fg"]};
                border-color: {p["disabled_border"]};
            }}
        """
    if kind == "surface":
        surface = p["bg"]
        alternate_bg = p["alternate"]
        hover_bg, selected_bg = p["hover_bg"], p["inactive_accent"]
        return f"""
            QAbstractItemView#files_list,
            QTableView#files_list,
            QListWidget#files_list,
            QListView#files_list {{
                background-color: {surface};
                alternate-background-color: {alternate_bg};
                color: {p["fg"]};
                border: none;
                border-radius: {STANDARD_RADIUS}px;
                outline: 0px;
                margin: 0px;
                padding: 0px;
                show-decoration-selected: 1;
            }}
            QAbstractItemView#files_list::item,
            QTableView#files_list::item,
            QListWidget#files_list::item,
            QListView#files_list::item {{
                background-color: {surface};
                border-bottom: 1px solid {p["border"]};
                padding: 0px 6px;
            }}
            QAbstractItemView#files_list::item:alternate,
            QTableView#files_list::item:alternate,
            QListWidget#files_list::item:alternate,
            QListView#files_list::item:alternate {{
                background-color: {alternate_bg};
            }}
            QAbstractItemView#files_list::item:hover,
            QTableView#files_list::item:hover,
            QListWidget#files_list::item:hover,
            QListView#files_list::item:hover {{
                background-color: {hover_bg};
            }}
            QAbstractItemView#files_list::item:selected,
            QTableView#files_list::item:selected,
            QListWidget#files_list::item:selected,
            QListView#files_list::item:selected,
            QAbstractItemView#files_list::item:selected:active,
            QTableView#files_list::item:selected:active,
            QListWidget#files_list::item:selected:active,
            QListView#files_list::item:selected:active,
            QAbstractItemView#files_list::item:selected:!active,
            QTableView#files_list::item:selected:!active,
            QListWidget#files_list::item:selected:!active,
            QListView#files_list::item:selected:!active {{
                background-color: {selected_bg};
                color: {p["fg"]};
                selection-color: {p["fg"]};
            }}
        """
    return ""

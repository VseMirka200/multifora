from app.ui.theme.palette import standard_palette
from app.ui.theme.typography import BODY_PX, CAPTION_PX, REGULAR_WEIGHT, SEMIBOLD_WEIGHT

SPACE_NONE = 0
SPACE_XXS = 1
SPACE_XS = 2
SPACE_SM = 4
SPACE_MD = 6
SPACE_LG = 8
SPACE_XL = 10

MARGINS_NONE = (0, 0, 0, 0)
APP_MARGINS = (16, 0, 16, 10)
DIALOG_MARGINS = (12, 12, 12, 12)
DROP_ZONE_MARGINS = (0, 8, 0, 8)
SETTINGS_PANEL_MARGINS = (0, SPACE_LG, 0, 0)
SETTINGS_PANEL_COLUMN_GAP = SPACE_SM
SETTINGS_ACTION_BUTTON_MIN_WIDTH = 128
PAGE_CONTENT_MARGINS = (10, 10, 10, 10)
PAGE_SECTION_SPACING = 8

CONTROL_HEIGHT = 28
FILE_PANEL_RADIUS = 7
FILE_LIST_HEADER_HEIGHT = 32
FILE_LIST_ROW_HEIGHT = 32
FIELD_HEIGHT = CONTROL_HEIGHT
COMPACT_BUTTON_HEIGHT = CONTROL_HEIGHT
MAIN_BUTTON_HEIGHT = 34
ACTION_BUTTON_HEIGHT = COMPACT_BUTTON_HEIGHT
TAB_BAR_HEIGHT = 30
CHECKBOX_SIZE = 16

STANDARD_RADIUS = 4

STANDARD_FORM_LABEL_STYLE = f"font-size: {BODY_PX}px; font-weight: {REGULAR_WEIGHT}; margin: 0px; padding: 0px;"
FILE_INFO_LABEL_STYLE = f"font-size: {CAPTION_PX}px; padding: 0px 2px;"
TRANSPARENT_CONTAINER_STYLE = "background-color: transparent;"
SPLITTER_GRIP_LABEL_STYLE = "background-color: transparent; border: none; padding: 0px;"
FILE_LIST_HEADER_STYLE = (
    "QHeaderView::section { background: palette(button); border: none; "
    f"padding: 4px 8px; font-weight: {SEMIBOLD_WEIGHT}; }}"
    "QHeaderView::section:last, QHeaderView::section:only-one { "
    "border-right: none; }"
    "QHeaderView::up-arrow, QHeaderView::down-arrow { "
    "image: none; width: 0px; height: 0px; }"
)
FILE_LIST_DRAG_ACTIVE_STYLE = "QTableView { border: 2px dashed palette(highlight); }"


def build_standard_button_style(theme: str, role: str) -> str:
    p = standard_palette(theme)
    bg, hover, pressed = p["raised"], p["hover_bg"], p["window_bg"]
    border, fg = p["border"], p["fg"]
    disabled_bg, disabled_border, disabled_fg = p["raised"], p["disabled_border"], p["disabled_fg"]
    if role == "primary":
        bg = border = p["accent"]
        fg, hover, pressed = p["on_accent"], p["accent_hover"], p["accent_pressed"]
    elif role == "command":
        bg, fg, border = "transparent", p["placeholder"], "transparent"
        hover, pressed = p["raised"], p["hover_bg"]
        disabled_bg = disabled_border = "transparent"
    elif role == "danger":
        bg = border = p["danger"]
        fg, hover, pressed = p["on_danger"], p["danger_hover"], p["danger_pressed"]
    focus = p["fg"] if role == "primary" else p["accent"]
    weight = SEMIBOLD_WEIGHT if role in ("primary", "danger") else REGULAR_WEIGHT
    return f"""
        QAbstractButton {{
            background-color: {bg}; color: {fg}; border: 1px solid {border};
            border-radius: 6px; padding: 1px 8px; text-align: center;
            font-weight: {weight}; font-size: {BODY_PX}px;
        }}
        QAbstractButton:hover {{ background-color: {hover}; border-color: {border}; }}
        QAbstractButton[menuOpen="true"] {{ border-color: {p["accent"]}; }}
        QPushButton::menu-indicator {{ image: none; width: 0px; }}
        QAbstractButton:checked {{ background-color: {p["progress"]}; color: {p["fg"]}; border-color: {p["accent"]}; }}
        QAbstractButton:checked:hover {{ background-color: {p["command_hover"]}; }}
        QAbstractButton:pressed {{ background-color: {pressed}; border-color: {border}; }}
        QAbstractButton:focus {{ border: 2px solid {focus}; padding: 0px 7px; }}
        QAbstractButton:disabled {{
            background-color: {disabled_bg}; color: {disabled_fg};
            border: 1px solid {disabled_border};
        }}
        QAbstractButton[footerAction="true"] {{ padding: 1px 4px; }}
        QAbstractButton[footerAction="true"]:focus {{ padding: 0px 3px; }}
    """


def build_operations_tab_bar_style(theme: str) -> str:
    p = standard_palette(theme)
    foreground, active_text = p["placeholder"], p["accent"]
    return f"""
        QToolButton#navigation_tab {{
            background: transparent; color: {foreground}; border: none;
            padding: 0px 8px; border-bottom: 2px solid transparent;
            border-radius: 5px;
            font-size: {BODY_PX}px; font-weight: {REGULAR_WEIGHT};
        }}
        QToolButton#navigation_tab:hover {{ color: {active_text}; }}
        QToolButton#navigation_tab:checked {{
            background: {p["inactive_accent"]}; color: {active_text};
            border-bottom: 2px solid {active_text}; font-weight: {SEMIBOLD_WEIGHT};
        }}
        QToolButton#navigation_tab:checked:focus {{
            border-top: 1px solid {active_text};
            border-left: 1px solid {active_text};
            border-right: 1px solid {active_text};
        }}
    """


def build_settings_navigation_style(theme: str) -> str:
    """Выделяет выбранный раздел, наведение и клавиатурный фокус."""
    palette = standard_palette(theme)
    return f"""
        QWidget#settings_nav {{
            background-color: {palette["bg"]};
            border: none;
            border-radius: 8px;
        }}
        QPushButton#settings_nav_item {{
            padding: 0px 8px;
            font-size: {BODY_PX}px;
            font-weight: {REGULAR_WEIGHT};
            color: {palette["fg"]};
            background-color: transparent;
            border: 1px solid transparent;
            border-radius: 6px;
            text-align: left;
        }}
        QPushButton#settings_nav_item:hover {{
            background-color: {palette["hover_bg"]};
        }}
        QPushButton#settings_nav_item:checked {{
            color: {palette["accent"]};
            background-color: {palette["inactive_accent"]};
            border-color: {palette["accent"]};
            font-weight: {SEMIBOLD_WEIGHT};
        }}
        QPushButton#settings_nav_item:focus {{
            border-color: {palette["accent"]};
        }}
        QLabel#settings_description {{
            color: {palette["placeholder"]};
        }}
        QLabel#settings_description[engineState="success"] {{ color: {palette["success_fg"]}; }}
        QLabel#settings_description[engineState="warning"] {{ color: {palette["warning_fg"]}; }}
        QLabel#settings_feedback {{
            background-color: {palette["inactive_accent"]};
            border: 1px solid {palette["border"]};
            border-radius: 6px;
            padding: 6px 8px;
            color: {palette["fg"]};
        }}
    """


def build_tab_content_style_block(theme: str) -> str:
    is_light = str(theme).lower() == "light"
    base_text = standard_palette(theme)["fg"]
    panel_border = standard_palette(theme)["border"]
    return f"""
            QFrame#operations_panel {{
                background-color: transparent;
                border: 1px solid {panel_border};
                border-radius: {STANDARD_RADIUS}px;
            }}
            QFrame#file_info_panel {{
                background-color: transparent;
                border: 1px solid {panel_border};
                border-radius: {STANDARD_RADIUS}px;
            }}
            QStackedWidget#operations_stack {{
                background: transparent;
                border: none;
                margin: 0px;
                padding: 0px;
            }}
            QScrollArea#operation_page_scroll,
            QScrollArea#settings_page_scroll {{
                border: none;
                background: transparent;
                margin: 0px;
                padding: 0px;
            }}
            QWidget#operation_page_content,
            QWidget#settings_page_content,
            QWidget#template_params_widget,
            QFrame#template_numbering_card {{
                background-color: transparent;
                margin: 0px;
                padding: 0px;
            }}
            QFrame#card,
            QFrame#settings_card {{
                background-color: transparent;
                border: none;
            }}
            QFrame#card QWidget,
            QFrame#settings_card QWidget {{
                background-color: transparent;
            }}
            QLabel#tab_section_label {{
                font-size: {BODY_PX}px;
                font-weight: {REGULAR_WEIGHT};
                color: {base_text};
            }}
            QFrame#settings_section_separator {{
                background-color: {standard_palette(theme)["separator"]};
                border: none;
                margin: 0px;
                padding: 0px;
                min-height: {1 if is_light else 3}px;
                max-height: {1 if is_light else 3}px;
            }}
            QLabel#tab_hint_label {{
                font-size: {CAPTION_PX}px;
                color: {standard_palette(theme)["accent"]};
            }}
        """

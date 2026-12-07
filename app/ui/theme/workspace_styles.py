from app.ui.theme.control_styles import CONTROL_HEIGHT, FILE_PANEL_RADIUS
from app.ui.theme.palette import standard_palette
from app.ui.theme.typography import BODY_PX, CAPTION_PX, REGULAR_WEIGHT, SECTION_PX, SEMIBOLD_WEIGHT


def build_operations_help_button_style(theme: str) -> str:
    foreground = standard_palette(theme)["fg"]
    return f"""
        QPushButton {{
            color: {foreground};
            background: transparent;
            border: none;
            border-bottom: 1px solid transparent;
            border-radius: 0px;
            padding: 0px 3px;
            font-size: {CAPTION_PX}px;
            font-weight: {REGULAR_WEIGHT};
        }}
        QPushButton:checked {{
            border-bottom: 1px solid {foreground};
        }}
    """


def build_workspace_style(theme: str) -> str:
    p = standard_palette(theme)
    background, panel, border = p["window_bg"], p["bg"], p["border"]
    return f"""
        QWidget#workspace, QFrame#file_info_panel,
        QFrame#operation_result {{ background: {background}; }}
        QLabel#page_description {{ color: {p["placeholder"]}; }}
        QLabel#empty_queue_icon, QLabel#support_icon {{
            background: {p["raised"]}; border-radius: 7px;
        }}
        QFrame#operation_result {{ border-top: 1px solid {border}; }}
        QFrame#file_info_panel {{ border: none; }}
        QWidget#workspace QWidget#compress_page QStackedWidget,
        QWidget#workspace QWidget#compress_page QStackedWidget .QWidget,
        QWidget#workspace QWidget#compress_page QCheckBox {{ background: transparent; }}
        QFrame#operation_options .QWidget {{ background-color: transparent; }}
        QWidget#workspace QWidget#template_params_widget,
        QWidget#workspace QWidget#choice_buttons,
        QWidget#template_params_widget .QWidget,
        QWidget#template_params_widget QFrame#template_numbering_card {{ background: transparent; }}
        QWidget#workspace QLabel {{ background: transparent; }}
        QCheckBox#check_all_files {{ background-color: transparent; border: none; }}
        QPushButton#choice_button {{
            background: transparent;
            color: {p["fg"]};
            border: 1px solid transparent;
            border-radius: 5px;
            outline: none;
            padding: 0 6px;
            font-size: {BODY_PX}px;
        }}
        QPushButton#choice_button:hover:enabled, QPushButton#choice_button:checked {{ color: {p["accent"]}; }}
        QPushButton#choice_button:focus:enabled:!checked {{ border-color: {p["accent"]}; }}
        QPushButton#choice_button:disabled {{ color: {p["disabled_fg"]}; }}
        QToolButton#theme_preview {{
            background: {p["nav_bg"]};
            border: 1px solid {border};
            border-radius: 5px;
            padding: 4px;
            font-size: {BODY_PX}px;
            text-align: left;
        }}
        QToolButton#theme_preview:hover {{ background: {p["hover_bg"]}; }}
        QToolButton#theme_preview:checked, QToolButton#theme_preview:focus {{
            border-color: {p["accent"]}; color: {p["accent"]};
        }}
        QLabel#merge_pages_header {{
            padding: 2px 0;
        }}
        QFrame#merge_sources, QFrame#merge_preview {{
            border: 1px solid {border}; border-radius: 7px;
        }}
        QFrame#merge_sources {{ background: {panel}; }}
        QFrame#merge_preview, QListWidget#merge_page_grid {{ background: {p["nav_bg"]}; }}
        QWidget#merge_preview_area {{ background: transparent; }}
        QListWidget#merge_source_list, QListWidget#merge_page_grid {{ border: none; }}
        QListWidget#merge_source_list::item {{
            min-height: {CONTROL_HEIGHT}px; border-bottom: 1px solid {border}; padding: 2px;
        }}
        QListWidget#merge_source_list::item:selected {{
            background: {p["inactive_accent"]}; color: {p["accent"]};
        }}
        QWidget#workspace QWidget#operations_header_widget {{
            background: {p["nav_bg"]}; border-bottom: 1px solid {border};
        }}
        QFrame#settings_section, QFrame#support_card {{
            background: {panel}; border: 1px solid {border}; border-radius: 7px;
        }}
        QWidget#workspace QWidget#settings_row {{ background: transparent; }}
        QFrame#section_line, QFrame#operation_options QFrame#section_line {{
            border: none; background: {border};
        }}
        QPushButton#support_action {{
            background: transparent; border: 1px solid transparent; border-radius: 7px;
            margin: 0; padding: 0;
        }}
        QPushButton#support_action:hover {{
            background: {p["inactive_accent"]}; border-color: {p["hover_bg"]};
        }}
        QPushButton#support_action:pressed {{
            background: {p["hover_bg"]}; border-color: {p["command_hover"]};
        }}
        QPushButton#support_action:focus {{ border: 1px solid {p["accent"]}; }}
        QLabel[sectionHint="true"], QLabel[settingsHint="true"] {{
            color: {p["disabled_fg"]};
        }}
        QFrame#operation_options {{
            background: {panel}; border: 1px solid {border}; border-radius: 8px;
        }}
        QFrame#operation_options QLabel#tab_section_label {{
            color: {p["placeholder"]};
            font-size: {CAPTION_PX}px;
            font-weight: {SEMIBOLD_WEIGHT};
        }}
    """


def build_drop_zone_surface_style(theme: str, *, framed: bool = True) -> str:
    if not framed:
        return "QWidget#drop_zone_surface { background-color: transparent; border: none; }"
    background = standard_palette(theme)["bg"]
    border = standard_palette(theme)["border"]
    return f"""
        QWidget#drop_zone_surface {{
            background-color: {background};
            border: 1px solid {border};
            border-radius: {FILE_PANEL_RADIUS}px;
        }}
    """


def drop_zone_muted_color(theme: str) -> str:
    return standard_palette(theme)["disabled_fg"]


def build_drop_zone_overlay_style(theme: str) -> str:
    return f"""
        QWidget#drop_zone_overlay {{
            background-color: transparent;
            border: none;
            color: {drop_zone_muted_color(theme)};
        }}
        QWidget#drop_zone_overlay QLabel {{
            background-color: transparent;
            color: {drop_zone_muted_color(theme)};
        }}
        QWidget#drop_zone_overlay QLabel#empty_queue_icon {{
            background: {standard_palette(theme)["raised"]}; border-radius: 7px;
        }}
    """


def build_drop_zone_hint_style(theme: str) -> str:
    color = standard_palette(theme)["fg"]
    return f"color: {color}; font-size: {SECTION_PX}px; font-weight: {SEMIBOLD_WEIGHT};"


def build_drop_action_tile_style(theme: str) -> str:
    p = standard_palette(theme)
    border, hover_border, hover_background = p["border"], p["accent"], p["hover_bg"]
    return f"""
        QFrame#drop_action_tile {{
            background-color: transparent;
            border: 2px dashed {border};
            border-radius: 12px;
        }}
        QFrame#drop_action_tile:hover {{
            border-color: {hover_border};
            background-color: {hover_background};
        }}
    """


def build_drop_action_tile_text_style(theme: str) -> str:
    color = standard_palette(theme)["fg"]
    return f"font-size: {CAPTION_PX}px; font-weight: {SEMIBOLD_WEIGHT}; color: {color};"

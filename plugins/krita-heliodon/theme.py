"""Heliodon QSS theme builder locked 1:1 to `design/DESIGN_TOKENS.json` v2 (Plaster Cast Atelier)."""

from __future__ import annotations

from pathlib import Path

from .qt_compat import QFontDatabase

_FONTS_LOADED = False


def ensure_inter_fonts_loaded() -> str:
    """Loads bundled Inter TTF faces into Qt if present, returning resolved family."""
    global _FONTS_LOADED
    if not _FONTS_LOADED:
        fonts_dir = Path(__file__).resolve().parent / "fonts"
        for fname in ("Inter-Regular.ttf", "Inter-Medium.ttf", "Inter-SemiBold.ttf"):
            fpath = fonts_dir / fname
            if fpath.is_file():
                QFontDatabase.addApplicationFont(str(fpath))
        _FONTS_LOADED = True
    return "Inter"


DARK_STUDIO: dict[str, str] = {
    "bg_canvas": "#181A1D",
    "bg_surface": "#212428",
    "bg_elevated": "#2A2E34",
    "border_hairline": "#343942",
    "border_strong": "#454C58",
    "text_primary": "#ECEEF0",
    "text_secondary": "#A6ACB6",
    "text_muted": "#828995",
    "accent_primary": "#3A748A",
    "accent_button_bg": "#3A748A",
    "accent_on_button": "#F5F7F9",
    "accent_soft": "#22363F",
    "viewport_bg": "#1D1F24",
    "viewport_calibrated_gray": "#808080",
    "pill_key_bg": "#22363F",
    "pill_key_fg": "#78B7CE",
    "pill_rim_bg": "#1C2E2B",
    "pill_rim_fg": "#6DB5A8",
    "pill_warm_bg": "#30281E",
    "pill_warm_fg": "#D9A462",
    "pill_clip_bg": "#342023",
    "pill_clip_fg": "#E07A7A",
}

EDITORIAL_LIGHT: dict[str, str] = {
    "bg_canvas": "#C5C8CE",
    "bg_surface": "#D2D5DA",
    "bg_elevated": "#C2C6CC",
    "border_hairline": "#9CA2AC",
    "border_strong": "#7D8490",
    "text_primary": "#181A1D",
    "text_secondary": "#3D424B",
    "text_muted": "#545A65",
    "accent_primary": "#2B5B6C",
    "accent_button_bg": "#2B5B6C",
    "accent_on_button": "#FFFFFF",
    "accent_soft": "#B5C7CE",
    "viewport_bg": "#808080",
    "viewport_calibrated_gray": "#808080",
    "pill_key_bg": "#B5C7CE",
    "pill_key_fg": "#1F4957",
    "pill_rim_bg": "#B8C9C6",
    "pill_rim_fg": "#1E524B",
    "pill_warm_bg": "#CCC3B6",
    "pill_warm_fg": "#784D18",
    "pill_clip_bg": "#CEBABA",
    "pill_clip_fg": "#8A2424",
}


def get_palette(theme_name: str = "dark_studio") -> dict[str, str]:
    """Returns locked v2 token palette for `dark_studio` or `editorial_light`."""
    return EDITORIAL_LIGHT if theme_name == "editorial_light" else DARK_STUDIO


def rgba_css(hex_color: str, alpha: float) -> str:
    """Converts `#RRGGBB` + alpha (0..1) into Qt QSS `rgba(r, g, b, a)`."""
    clean = hex_color.lstrip("#").strip()
    if len(clean) != 6:
        clean = "212428"
    r = int(clean[0:2], 16)
    g = int(clean[2:4], 16)
    b = int(clean[4:6], 16)
    a = max(0, min(255, int(round(alpha * 255))))
    return f"rgba({r}, {g}, {b}, {a})"


def build_krita_stylesheet(theme_name: str = "dark_studio", mode: str = "simple") -> str:
    """Returns v2 Plaster Cast Atelier QSS matching `DESIGN_TOKENS.json` & `styles.css`."""
    c = get_palette(theme_name)
    is_simple = mode == "simple"
    ctrl_h = 32 if is_simple else 28
    font_px = 13 if is_simple else 12
    surface_94 = rgba_css(c["bg_surface"], 0.94)
    scrim_rgba = rgba_css(c["bg_canvas"], 0.52)

    return f"""
    QWidget#HeliodonRoot {{
        background-color: {c['bg_canvas']};
        color: {c['text_primary']};
        font-family: "Inter", system-ui, sans-serif;
        font-size: {font_px}px;
    }}
    QWidget#OverlayStage {{
        background-color: {c['viewport_bg']};
    }}
    QFrame#SectionDivider {{
        background-color: {c['border_hairline']};
        min-height: 1px;
        max-height: 1px;
        border: none;
    }}
    QFrame#VerticalDivider {{
        background-color: {c['border_hairline']};
        min-width: 1px;
        max-width: 1px;
        border: none;
    }}
    QLabel {{
        color: {c['text_primary']};
        background: transparent;
    }}
    QLabel#SectionTitle {{
        color: {c['text_muted']};
        font-size: 11px;
        font-weight: 600;
        letter-spacing: 0.6px;
    }}
    QLabel#ControlLabel {{
        color: {c['text_secondary']};
        font-size: {font_px}px;
        font-weight: 500;
    }}
    QLabel#NumericReadout {{
        color: {c['text_primary']};
        font-size: 12px;
        font-weight: 600;
        font-variant-numeric: tabular-nums;
    }}
    QLabel#MutedHint {{
        color: {c['text_muted']};
        font-size: 11px;
        font-weight: 500;
    }}
    QLabel#SheetTitle {{
        color: {c['text_primary']};
        font-size: 15px;
        font-weight: 600;
    }}

    /* Floating Overlays */
    QFrame#FloatingHud {{
        background-color: {surface_94};
        border: 1px solid {c['border_strong']};
        border-radius: 8px;
    }}
    QFrame#FloatingStrip {{
        background-color: {surface_94};
        border: 1px solid {c['border_strong']};
        border-radius: 4px;
    }}
    QPushButton#SwitcherButton {{
        background-color: {surface_94};
        color: {c['text_primary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: 30px;
        max-height: 30px;
        padding: 0 8px;
        font-size: 12px;
        font-weight: 600;
        text-align: left;
    }}
    QPushButton#SwitcherButton:hover {{
        background-color: {c['bg_elevated']};
        border-color: {c['border_strong']};
    }}
    QPushButton#IconButton {{
        background-color: {surface_94};
        color: {c['text_secondary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-width: 28px;
        max-width: 28px;
        min-height: 28px;
        max-height: 28px;
        padding: 0px;
    }}
    QPushButton#IconButton:hover {{
        background-color: {c['bg_elevated']};
        border-color: {c['border_strong']};
        color: {c['text_primary']};
    }}
    QPushButton#IconButton:checked {{
        background-color: {c['accent_soft']};
        border-color: {c['accent_primary']};
        color: {c['text_primary']};
    }}
    QPushButton#IconButton:disabled {{
        color: {c['text_muted']};
    }}
    QPushButton#HudChip {{
        background-color: transparent;
        color: {c['text_secondary']};
        border: 1px solid transparent;
        border-radius: 4px;
        min-height: 26px;
        max-height: 26px;
        padding: 0 6px;
        font-size: 11px;
        font-weight: 500;
    }}
    QPushButton#HudChip:hover {{
        background-color: {c['bg_elevated']};
        border-color: {c['border_strong']};
        color: {c['text_primary']};
    }}
    QPushButton#HudChip:checked {{
        background-color: {c['accent_soft']};
        border-color: {c['accent_primary']};
        color: {c['text_primary']};
        font-weight: 600;
    }}

    /* Bottom Sheet Shell */
    QFrame#InspectorSheet {{
        background-color: {c['bg_surface']};
        border-top: 1px solid {c['border_hairline']};
        border-top-left-radius: 8px;
        border-top-right-radius: 8px;
    }}
    QFrame#GrabberPill {{
        background-color: {c['border_strong']};
        border-radius: 2px;
    }}
    QWidget#SheetScrollHost {{
        background-color: {c['bg_surface']};
    }}

    /* Standard Controls (4px radius strictly) */
    QPushButton, QToolButton {{
        background-color: {c['bg_elevated']};
        color: {c['text_primary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: {ctrl_h}px;
        padding: 4px 8px;
        font-size: {font_px}px;
        font-weight: 500;
    }}
    QPushButton:hover, QToolButton:hover {{
        border-color: {c['border_strong']};
    }}
    QPushButton:disabled, QToolButton:disabled {{
        color: {c['text_muted']};
    }}
    QPushButton#PrimaryButton, QToolButton#PrimaryButton {{
        background-color: {c['accent_button_bg']};
        color: {c['accent_on_button']};
        border: 1px solid {c['accent_primary']};
        font-weight: 600;
    }}
    QPushButton#PrimaryButton:hover, QToolButton#PrimaryButton:hover {{
        border-color: {c['text_primary']};
    }}
    QToolButton#PrimaryButton::menu-button {{
        border-left: 1px solid {rgba_css(c['accent_on_button'], 0.25)};
        width: 16px;
    }}
    QPushButton#SecondaryButton {{
        background-color: {c['bg_elevated']};
        color: {c['text_primary']};
        border: 1px solid {c['border_hairline']};
        font-weight: 500;
    }}
    QPushButton#SecondaryButton:hover {{
        border-color: {c['border_strong']};
    }}
    QPushButton#HeaderCompactBtn {{
        background-color: {c['bg_elevated']};
        color: {c['text_primary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: 28px;
        max-height: 28px;
        padding: 0 7px;
        font-size: 11px;
        font-weight: 500;
    }}
    QPushButton#HeaderCompactBtn:hover {{
        border-color: {c['border_strong']};
    }}
    QPushButton#HeaderPrimaryBtn, QToolButton#HeaderPrimaryBtn {{
        background-color: {c['accent_button_bg']};
        color: {c['accent_on_button']};
        border: 1px solid {c['accent_primary']};
        border-radius: 4px;
        min-height: 28px;
        max-height: 28px;
        padding: 0 8px;
        font-size: 11px;
        font-weight: 600;
    }}
    QPushButton#HeaderPrimaryBtn:hover {{
        border-color: {c['text_primary']};
    }}
    QPushButton#HeaderPrimaryBtn:checked {{
        background-color: {c['accent_soft']};
        color: {c['text_primary']};
        border-color: {c['accent_primary']};
    }}
    QPushButton#StripPrimaryBtn {{
        background-color: {c['accent_button_bg']};
        color: {c['accent_on_button']};
        border: 1px solid {c['accent_primary']};
        border-radius: 4px;
        min-height: 22px;
        max-height: 22px;
        padding: 0 9px;
        font-size: 11px;
        font-weight: 600;
    }}
    QPushButton#StripPrimaryBtn:hover {{
        border-color: {c['text_primary']};
    }}
    QPushButton#StripSecondaryBtn {{
        background-color: {c['bg_elevated']};
        color: {c['text_primary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: 22px;
        max-height: 22px;
        padding: 0 9px;
        font-size: 11px;
        font-weight: 500;
    }}
    QPushButton#StripSecondaryBtn:hover {{
        border-color: {c['border_strong']};
    }}
    QPushButton#OptionButton {{
        background-color: {c['bg_canvas']};
        color: {c['text_secondary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: {ctrl_h}px;
        padding: 4px 8px;
        font-size: 12px;
        font-weight: 500;
    }}
    QPushButton#OptionButton:hover {{
        background-color: {c['bg_elevated']};
        border-color: {c['border_strong']};
        color: {c['text_primary']};
    }}
    QPushButton#OptionButton:checked {{
        background-color: {c['accent_soft']};
        border-color: {c['accent_primary']};
        color: {c['text_primary']};
        font-weight: 600;
    }}
    QPushButton#MiniToggle {{
        background-color: {c['bg_canvas']};
        color: {c['text_secondary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: 24px;
        max-height: 24px;
        padding: 2px 7px;
        font-size: 11px;
        font-weight: 500;
    }}
    QPushButton#MiniToggle:hover {{
        background-color: {c['bg_elevated']};
        border-color: {c['border_strong']};
        color: {c['text_primary']};
    }}
    QPushButton#MiniToggle:checked {{
        background-color: {c['accent_soft']};
        border-color: {c['accent_primary']};
        color: {c['text_primary']};
        font-weight: 600;
    }}
    QPushButton#TinyIconBtn {{
        background-color: {c['bg_canvas']};
        color: {c['text_secondary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-width: 22px;
        min-height: 22px;
        padding: 0px;
    }}
    QPushButton#TinyIconBtn:hover {{
        background-color: {c['bg_elevated']};
        border-color: {c['border_strong']};
        color: {c['text_primary']};
    }}
    QPushButton#TinyIconBtn:checked {{
        background-color: {c['accent_soft']};
        border-color: {c['accent_primary']};
        color: {c['text_primary']};
    }}
    QPushButton#ColorSwatchBtn {{
        background: transparent;
        border: none;
        min-height: 28px;
        max-height: 28px;
        padding: 0px;
    }}

    /* Recessed Segmented Control */
    QFrame#SegmentedWell {{
        background-color: {c['bg_canvas']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
    }}
    QPushButton#SegmentBtn {{
        background-color: transparent;
        color: {c['text_secondary']};
        border: none;
        border-radius: 3px;
        min-height: 22px;
        padding: 2px 6px;
        font-size: 11px;
        font-weight: 500;
    }}
    QPushButton#SegmentBtn:hover {{
        color: {c['text_primary']};
    }}
    QPushButton#SegmentBtn:checked {{
        background-color: {c['accent_button_bg']};
        color: {c['accent_on_button']};
        font-weight: 600;
    }}

    /* Light Rows & Slot Cards */
    QFrame#LightRow {{
        background-color: {c['bg_canvas']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
    }}
    QFrame#LightRow[selected="true"] {{
        background-color: {c['accent_soft']};
        border-color: {c['accent_primary']};
    }}
    QFrame#LightRow[muted="true"] {{
        border-color: {c['border_hairline']};
    }}

    /* Inputs, Combobox, Checkboxes */
    QLineEdit#TextInput {{
        background-color: {c['bg_canvas']};
        color: {c['text_primary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: {ctrl_h}px;
        padding: 2px 8px;
        font-size: 12px;
    }}
    QLineEdit#TextInput:focus {{
        border-color: {c['accent_primary']};
    }}
    QComboBox#StudioCombo {{
        background-color: {c['bg_canvas']};
        color: {c['text_primary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: {ctrl_h}px;
        padding: 2px 8px;
        font-size: 12px;
        font-weight: 500;
    }}
    QComboBox#StudioCombo:hover {{
        border-color: {c['border_strong']};
    }}
    QComboBox#StudioCombo QAbstractItemView {{
        background-color: {c['bg_surface']};
        color: {c['text_primary']};
        border: 1px solid {c['border_strong']};
        selection-background-color: {c['accent_soft']};
        selection-color: {c['text_primary']};
    }}
    QCheckBox {{
        color: {c['text_secondary']};
        spacing: 6px;
        font-size: 12px;
        font-weight: 500;
    }}
    QCheckBox::indicator {{
        width: 14px;
        height: 14px;
        border-radius: 3px;
        border: 1px solid {c['border_strong']};
        background-color: {c['bg_canvas']};
    }}
    QCheckBox::indicator:checked {{
        background-color: {c['accent_button_bg']};
        border-color: {c['accent_primary']};
    }}

    /* Accordion */
    QPushButton#AccordionTrigger {{
        background-color: transparent;
        color: {c['text_secondary']};
        border: none;
        border-top: 1px solid {c['border_hairline']};
        border-radius: 0px;
        min-height: 28px;
        padding: 4px 2px;
        text-align: left;
        font-size: 12px;
        font-weight: 600;
    }}
    QPushButton#AccordionTrigger:hover {{
        color: {c['text_primary']};
    }}

    /* Overlay Popovers */
    QFrame#PopoverScrim {{
        background-color: {scrim_rgba};
    }}
    QFrame#PopoverSurface {{
        background-color: {c['bg_surface']};
        border: 1px solid {c['border_strong']};
        border-radius: 8px;
    }}
    QPushButton#PopoverRowBtn {{
        background-color: {c['bg_canvas']};
        color: {c['text_secondary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: 30px;
        padding: 4px 10px;
        font-size: 12px;
        font-weight: 500;
        text-align: left;
    }}
    QPushButton#PopoverRowBtn:hover {{
        background-color: {c['bg_elevated']};
        border-color: {c['border_strong']};
        color: {c['text_primary']};
    }}
    QPushButton#PopoverRowBtn:checked {{
        background-color: {c['accent_soft']};
        border-color: {c['accent_primary']};
        color: {c['text_primary']};
        font-weight: 600;
    }}
    QPushButton#PopoverMenuRowBtn {{
        background-color: {c['bg_canvas']};
        color: {c['text_secondary']};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-height: 36px;
        max-height: 36px;
        padding: 0px;
    }}
    QPushButton#PopoverMenuRowBtn:hover {{
        background-color: {c['bg_elevated']};
        border-color: {c['border_strong']};
    }}
    QPushButton#PopoverMenuRowBtn:checked {{
        background-color: {c['accent_soft']};
        border-color: {c['accent_primary']};
    }}

    /* Menus */
    QMenu {{
        background-color: {c['bg_surface']};
        color: {c['text_primary']};
        border: 1px solid {c['border_strong']};
        border-radius: 6px;
        padding: 4px;
    }}
    QMenu::item {{
        padding: 5px 10px;
        border-radius: 4px;
        font-size: 12px;
    }}
    QMenu::item:selected {{
        background-color: {c['accent_soft']};
        color: {c['text_primary']};
    }}
    QMenu::separator {{
        height: 1px;
        background: {c['border_hairline']};
        margin: 3px 4px;
    }}

    /* Slim Flat Scrollbar */
    QScrollArea {{
        background-color: transparent;
        border: none;
    }}
    QScrollBar:vertical {{
        background-color: transparent;
        width: 6px;
        margin: 2px 0;
    }}
    QScrollBar::handle:vertical {{
        background-color: {c['border_strong']};
        border-radius: 3px;
        min-height: 20px;
    }}
    QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {{
        height: 0px;
    }}
    QScrollBar::add-page:vertical, QScrollBar::sub-page:vertical {{
        background: none;
    }}

    /* Canvas Overlay Floating Controls */
    QWidget#CanvasOverlayWindow {{
        background: transparent;
    }}
    QPushButton#OverlayPillBtn {{
        background-color: {surface_94};
        color: {c['text_secondary']};
        border: 1px solid {c['border_strong']};
        border-radius: 4px;
        min-height: 22px;
        max-height: 24px;
        min-width: 28px;
        padding: 0px;
    }}
    QPushButton#OverlayPillBtn:hover {{
        background-color: {c['bg_elevated']};
        color: {c['text_primary']};
        border-color: {c['accent_primary']};
    }}
    QPushButton#OverlayPillBtn:checked {{
        background-color: {c['accent_soft']};
        color: {c['text_primary']};
        border-color: {c['accent_primary']};
    }}
    QPushButton#OverlayResizeGrip {{
        background-color: {surface_94};
        border: 1px solid {c['border_hairline']};
        border-radius: 4px;
        min-width: 18px;
        max-width: 18px;
        min-height: 18px;
        max-height: 18px;
        padding: 0px;
    }}
    QPushButton#OverlayResizeGrip:hover {{
        border-color: {c['accent_primary']};
    }}
    QFrame#OverlayDrawer {{
        background-color: {c['bg_surface']};
        border: 1px solid {c['border_strong']};
        border-radius: 8px;
    }}
    QWidget#OverlayDockPlaceholder {{
        background-color: {c['bg_canvas']};
    }}
    QFrame#OverlayDockCard {{
        background-color: {c['bg_surface']};
        border: 1px solid {c['border_hairline']};
        border-radius: 8px;
    }}
    """

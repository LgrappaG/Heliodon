"""Floating Atelier overlays for Heliodon Krita Docker (TopBar, ValueHUD, Strips, Popovers)."""

from __future__ import annotations

from typing import Any, Callable

from .atelier_icons import render_brand_pixmap, render_icon
from .atelier_widgets import (
    AtelierSegmented,
    OverlayPopover,
    ScrubSlider,
    SemanticTag,
    clear_layout,
    make_hairline,
    make_section_title,
)
from .ffi_bridge import FcParamId
from .qt_compat import (
    ALIGN_CENTER,
    ALIGN_VCENTER,
    CURSOR_POINTING,
    FONT_WEIGHT_MEDIUM,
    FONT_WEIGHT_SEMIBOLD,
    NO_PEN,
    POLICY_EXPANDING,
    POLICY_FIXED,
    WA_STYLED_BG,
    WA_TRANSPARENT_MOUSE,
    QBrush,
    QCheckBox,
    QColor,
    QFrame,
    QGridLayout,
    QHBoxLayout,
    QLabel,
    QMenu,
    QPainter,
    QPoint,
    QPushButton,
    QRectF,
    QSize,
    QVBoxLayout,
    QWidget,
    exec_menu,
    make_inter_font,
    pyqtSignal,
)
from .state_sync import (
    BUILTIN_HAND_MODELS,
    BUILTIN_HEAD_MODELS,
    PERSPECTIVE_GRID_MODES,
    PRIMITIVE_MODELS,
    UserModelInfo,
    middle_truncate,
    short_asset_label,
    short_material_label,
    supports_loomis_guides,
)
from .theme import get_palette


class GrayCalibrationFrame(QWidget):
    """12px #808080 neutral middle-gray frame overlay (pointer-transparent)."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setAttribute(WA_TRANSPARENT_MOUSE, True)
        self._active = False
        self.setVisible(False)

    def set_active(self, active: bool) -> None:
        self._active = active
        self.setVisible(active)
        self.update()

    def paintEvent(self, _ev: object) -> None:
        if not self._active:
            return
        p = QPainter(self)
        border = 12.0
        w = float(self.width())
        h = float(self.height())
        p.setPen(NO_PEN)
        p.setBrush(QBrush(QColor("#808080")))
        p.drawRect(QRectF(0.0, 0.0, w, border))
        p.drawRect(QRectF(0.0, h - border, w, border))
        p.drawRect(QRectF(0.0, border, border, max(0.0, h - border * 2.0)))
        p.drawRect(QRectF(w - border, border, border, max(0.0, h - border * 2.0)))
        p.end()


class AtelierTopBar(QWidget):
    """Android-style floating top bar: [H Model / Clay v] + [Undo Redo Gizmo Pick More]."""

    open_model_switcher = pyqtSignal()
    undo_clicked = pyqtSignal()
    redo_clicked = pyqtSignal()
    gizmos_toggled = pyqtSignal()
    eyedropper_toggled = pyqtSignal()
    open_studio_menu = pyqtSignal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self._theme = "dark_studio"
        self.setFixedHeight(38)

        row = QHBoxLayout(self)
        row.setContentsMargins(6, 4, 6, 4)
        row.setSpacing(4)

        self._switcher_btn = QPushButton()
        self._switcher_btn.setObjectName("SwitcherButton")
        self._switcher_btn.setCursor(CURSOR_POINTING)
        self._switcher_btn.setSizePolicy(POLICY_EXPANDING, POLICY_FIXED)
        self._switcher_btn.setMinimumWidth(84)
        self._switcher_btn.clicked.connect(self.open_model_switcher.emit)

        sw_layout = QHBoxLayout(self._switcher_btn)
        sw_layout.setContentsMargins(6, 0, 6, 0)
        sw_layout.setSpacing(5)
        self._brand_lbl = QLabel()
        self._brand_lbl.setFixedSize(20, 20)
        self._asset_lbl = QLabel("Sphere")
        self._asset_lbl.setFont(make_inter_font(12, FONT_WEIGHT_SEMIBOLD))
        self._sep_lbl = QLabel("/")
        self._sep_lbl.setObjectName("MutedHint")
        self._mat_lbl = QLabel("Clay")
        self._mat_lbl.setObjectName("ControlLabel")
        self._chev_lbl = QLabel()
        self._chev_lbl.setFixedSize(12, 12)
        sw_layout.addWidget(self._brand_lbl)
        sw_layout.addWidget(self._asset_lbl)
        sw_layout.addWidget(self._sep_lbl)
        sw_layout.addWidget(self._mat_lbl)
        sw_layout.addStretch(1)
        sw_layout.addWidget(self._chev_lbl)

        self._btn_undo = self._make_icon_btn("Undo (Ctrl+Z)", self.undo_clicked.emit)
        self._btn_redo = self._make_icon_btn("Redo (Ctrl+Y)", self.redo_clicked.emit)
        self._btn_gizmo = self._make_icon_btn("Toggle Light Gizmos (G)", self.gizmos_toggled.emit, checkable=True)
        self._btn_pick = self._make_icon_btn("Live Pixel Eyedropper (I)", self.eyedropper_toggled.emit, checkable=True)
        self._btn_more = self._make_icon_btn("Studio Menu", self.open_studio_menu.emit)

        row.addWidget(self._switcher_btn, 1)
        for btn in (
            self._btn_undo,
            self._btn_redo,
            self._btn_gizmo,
            self._btn_pick,
            self._btn_more,
        ):
            row.addWidget(btn)

        self._apply_icons()

    @staticmethod
    def _make_icon_btn(tip: str, cb: Callable[[], None], checkable: bool = False) -> QPushButton:
        btn = QPushButton()
        btn.setObjectName("IconButton")
        btn.setCheckable(checkable)
        btn.setCursor(CURSOR_POINTING)
        btn.setToolTip(tip)
        btn.clicked.connect(cb)
        return btn

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        self._apply_icons()

    def _apply_icons(self) -> None:
        c = get_palette(self._theme)
        self._brand_lbl.setPixmap(render_brand_pixmap(20, self._theme, dpr=2.0))
        self._chev_lbl.setPixmap(render_icon("chevron_down", c["text_secondary"], 12).pixmap(QSize(12, 12)))

        pairs = (
            (self._btn_undo, "undo"),
            (self._btn_redo, "redo"),
            (self._btn_gizmo, "gizmo"),
            (self._btn_pick, "eyedropper"),
            (self._btn_more, "more"),
        )
        for btn, name in pairs:
            fg = c["text_primary"] if btn.isChecked() else c["text_secondary"]
            btn.setIcon(render_icon(name, fg, 15))
            btn.setIconSize(QSize(15, 15))

    def sync_state(self, state: dict[str, Any], eyedropper_active: bool) -> None:
        asset_id = str(state.get("asset", {}).get("asset_id", "proc_sphere"))
        mat_preset = str(state.get("material", {}).get("preset", "matte_clay"))
        is_matcap = mat_preset == "matcap"
        gizmos_visible = bool(state.get("ui", {}).get("gizmos_visible", True))
        self._asset_lbl.setText(middle_truncate(short_asset_label(asset_id), 16))
        self._mat_lbl.setText(short_material_label(mat_preset))
        self._btn_gizmo.setEnabled(not is_matcap)
        self._btn_gizmo.setChecked(gizmos_visible and not is_matcap)
        self._btn_gizmo.setToolTip(
            "Light Gizmos disabled in MatCap (baked lighting)"
            if is_matcap
            else "Toggle Light Gizmos (G)"
        )
        self._btn_pick.setChecked(eyedropper_active)
        self._apply_icons()


class SamplePreviewStrip(QFrame):
    """Floating 2-swatch Key/Fill Krita canvas sample preview strip (Apply / Undo / Close)."""

    apply_clicked = pyqtSignal()
    undo_clicked = pyqtSignal()
    dismiss_clicked = pyqtSignal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("FloatingStrip")
        self.setAttribute(WA_STYLED_BG, True)
        self.setFixedHeight(34)
        self.setVisible(False)
        self._theme = "dark_studio"

        row = QHBoxLayout(self)
        row.setContentsMargins(6, 4, 6, 4)
        row.setSpacing(4)
        row.setAlignment(ALIGN_VCENTER)

        self._key_box = QLabel("Key")
        self._key_box.setFixedSize(36, 24)
        self._key_box.setAlignment(ALIGN_CENTER)
        self._fill_box = QLabel("Fill")
        self._fill_box.setFixedSize(36, 24)
        self._fill_box.setAlignment(ALIGN_CENTER)

        self._kelvin_lbl = QLabel("5500K")
        self._kelvin_lbl.setObjectName("NumericReadout")
        self._kelvin_lbl.setFont(make_inter_font(11, FONT_WEIGHT_SEMIBOLD, tabular=True))

        self._btn_apply = QPushButton("Apply")
        self._btn_apply.setObjectName("StripPrimaryBtn")
        self._btn_apply.setFixedHeight(24)
        self._btn_apply.setCursor(CURSOR_POINTING)
        self._btn_apply.clicked.connect(self.apply_clicked.emit)

        self._btn_undo = QPushButton("Undo")
        self._btn_undo.setObjectName("StripSecondaryBtn")
        self._btn_undo.setFixedHeight(24)
        self._btn_undo.setCursor(CURSOR_POINTING)
        self._btn_undo.clicked.connect(self.undo_clicked.emit)

        self._btn_close = QPushButton()
        self._btn_close.setObjectName("TinyIconBtn")
        self._btn_close.setFixedSize(24, 24)
        self._btn_close.setCursor(CURSOR_POINTING)
        self._btn_close.clicked.connect(self.dismiss_clicked.emit)

        row.addWidget(self._key_box)
        row.addWidget(self._fill_box)
        row.addWidget(self._kelvin_lbl)
        row.addStretch(1)
        row.addWidget(self._btn_apply)
        row.addWidget(self._btn_undo)
        row.addWidget(self._btn_close)
        self.set_theme("dark_studio")

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        c = get_palette(theme_name)
        self._btn_close.setIcon(render_icon("close", c["text_secondary"], 12))
        self._btn_close.setIconSize(QSize(12, 12))

    def set_swatches(
        self,
        key_rgba: tuple[int, int, int, int],
        shadow_rgba: tuple[int, int, int, int],
        kelvin: int,
    ) -> None:
        c = get_palette(self._theme)
        for lbl, rgba, tag in ((self._key_box, key_rgba, "Key"), (self._fill_box, shadow_rgba, "Fill")):
            hx = f"#{rgba[0]:02X}{rgba[1]:02X}{rgba[2]:02X}"
            luma = 0.2126 * rgba[0] + 0.7152 * rgba[1] + 0.0722 * rgba[2]
            fg = "#181A1D" if luma > 135 else "#ECEEF0"
            lbl.setText(tag)
            lbl.setStyleSheet(
                f"background-color: {hx}; color: {fg}; border: 1px solid {c['border_strong']}; "
                "border-radius: 4px; font-size: 10px; font-weight: 600;"
            )
        self._kelvin_lbl.setText(f"{int(kelvin)}K")
        self.setVisible(True)


class PasteRefStrip(QFrame):
    """Floating Paste Reference strip with opacity slider (10-100%) + Paste/Stamp/Copy/Save."""

    opacity_changed = pyqtSignal(int)
    paste_requested = pyqtSignal()
    stamp_requested = pyqtSignal()
    copy_requested = pyqtSignal()
    save_requested = pyqtSignal()
    copy_contact_sheet_requested = pyqtSignal()
    save_contact_sheet_requested = pyqtSignal()
    paste_contact_sheet_requested = pyqtSignal()
    load_png_card_requested = pyqtSignal()
    dismiss_clicked = pyqtSignal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("FloatingStrip")
        self.setAttribute(WA_STYLED_BG, True)
        self.setFixedHeight(36)
        self.setVisible(False)
        self._theme = "dark_studio"

        row = QHBoxLayout(self)
        row.setContentsMargins(6, 4, 6, 4)
        row.setSpacing(4)
        row.setAlignment(ALIGN_VCENTER)

        self._opacity_slider = ScrubSlider(
            "Opacity",
            10.0,
            100.0,
            1.0,
            100.0,
            default_value=100.0,
            unit="%",
            decimals=0,
            parent=self,
        )
        self._opacity_slider.setFixedHeight(26)
        self._opacity_slider.setMinimumWidth(92)
        self._opacity_slider.value_changed.connect(
            lambda v: self.opacity_changed.emit(max(10, min(100, int(round(v)))))
        )

        self._btn_paste = QPushButton("Paste")
        self._btn_paste.setObjectName("StripPrimaryBtn")
        self._btn_paste.setFixedHeight(24)
        self._btn_paste.setCursor(CURSOR_POINTING)
        self._btn_paste.setToolTip("Paste transparent render as Krita Reference Image at chosen opacity")
        self._btn_paste.clicked.connect(self.paste_requested.emit)

        self._btn_stamp = QPushButton("Stamp")
        self._btn_stamp.setObjectName("StripSecondaryBtn")
        self._btn_stamp.setFixedHeight(24)
        self._btn_stamp.setCursor(CURSOR_POINTING)
        self._btn_stamp.setToolTip("Stamp opaque 3D reference onto a new Paint Layer")
        self._btn_stamp.clicked.connect(self.stamp_requested.emit)

        self._btn_more = QPushButton()
        self._btn_more.setObjectName("TinyIconBtn")
        self._btn_more.setFixedSize(24, 24)
        self._btn_more.setCursor(CURSOR_POINTING)
        self._btn_more.setToolTip("Copy / Save Transparent PNG")
        self._btn_more.clicked.connect(self._open_more_menu)

        self._btn_close = QPushButton()
        self._btn_close.setObjectName("TinyIconBtn")
        self._btn_close.setFixedSize(24, 24)
        self._btn_close.setCursor(CURSOR_POINTING)
        self._btn_close.clicked.connect(self.dismiss_clicked.emit)

        row.addWidget(self._opacity_slider, 1)
        row.addWidget(self._btn_paste)
        row.addWidget(self._btn_stamp)
        row.addWidget(self._btn_more)
        row.addWidget(self._btn_close)
        self.set_theme("dark_studio")

    def _open_more_menu(self) -> None:
        menu = QMenu(self)
        act_copy = menu.addAction("Copy Transparent PNG")
        act_copy_sheet = menu.addAction("Copy 3-Slot Contact Sheet")
        act_paste_sheet = menu.addAction("Paste 3-Slot Contact Sheet")
        menu.addSeparator()
        act_save = menu.addAction("Save PNG (Scene Card)…")
        act_save_sheet = menu.addAction("Save 3-Slot Contact Sheet…")
        menu.addSeparator()
        act_load_card = menu.addAction("Load PNG Preset Card…")
        gpos = self._btn_more.mapToGlobal(QPoint(0, self._btn_more.height()))
        chosen = exec_menu(menu, gpos)
        if chosen == act_copy:
            self.copy_requested.emit()
        elif chosen == act_copy_sheet:
            self.copy_contact_sheet_requested.emit()
        elif chosen == act_paste_sheet:
            self.paste_contact_sheet_requested.emit()
        elif chosen == act_save:
            self.save_requested.emit()
        elif chosen == act_save_sheet:
            self.save_contact_sheet_requested.emit()
        elif chosen == act_load_card:
            self.load_png_card_requested.emit()

    def set_opacity(self, pct: int) -> None:
        self._opacity_slider.set_value(float(max(10, min(100, int(pct)))), emit=False)

    def opacity_pct(self) -> int:
        return max(10, min(100, int(round(self._opacity_slider.value()))))

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        c = get_palette(theme_name)
        self._opacity_slider.set_theme(theme_name, False)
        self._btn_more.setIcon(render_icon("more", c["text_secondary"], 12))
        self._btn_more.setIconSize(QSize(12, 12))
        self._btn_close.setIcon(render_icon("close", c["text_secondary"], 12))
        self._btn_close.setIconSize(QSize(12, 12))


class EyedropperStrip(QFrame):
    """Floating live pixel readout strip (#HEX · L% · H° S%) with 1-click Copy."""

    copy_clicked = pyqtSignal(str)
    clear_clicked = pyqtSignal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("FloatingStrip")
        self.setAttribute(WA_STYLED_BG, True)
        self.setFixedHeight(34)
        self.setVisible(False)
        self._hex = ""
        self._theme = "dark_studio"

        row = QHBoxLayout(self)
        row.setContentsMargins(6, 4, 6, 4)
        row.setSpacing(6)
        row.setAlignment(ALIGN_VCENTER)

        self._swatch = QFrame()
        self._swatch.setFixedSize(14, 14)

        self._readout = QLabel("")
        self._readout.setObjectName("NumericReadout")
        self._readout.setFont(make_inter_font(11, FONT_WEIGHT_MEDIUM, tabular=True))

        self._btn_copy = QPushButton("Copy")
        self._btn_copy.setObjectName("StripSecondaryBtn")
        self._btn_copy.setFixedHeight(24)
        self._btn_copy.setCursor(CURSOR_POINTING)
        self._btn_copy.clicked.connect(self._on_copy)

        self._btn_close = QPushButton()
        self._btn_close.setObjectName("TinyIconBtn")
        self._btn_close.setFixedSize(24, 24)
        self._btn_close.setCursor(CURSOR_POINTING)
        self._btn_close.clicked.connect(self._on_clear)

        row.addWidget(self._swatch)
        row.addWidget(self._readout, 1)
        row.addWidget(self._btn_copy)
        row.addWidget(self._btn_close)
        self.set_theme("dark_studio")

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        c = get_palette(theme_name)
        self._btn_close.setIcon(render_icon("close", c["text_secondary"], 12))
        self._btn_close.setIconSize(QSize(12, 12))
        if self._hex:
            self._swatch.setStyleSheet(
                f"background-color: {self._hex}; border: 1px solid {c['border_strong']}; border-radius: 2px;"
            )

    def set_pixel(
        self,
        hex_str: str,
        oklab_l: float,
        h_deg: float,
        s_pct: float,
        *,
        auto_copied: bool = False,
    ) -> None:
        self._hex = hex_str
        c = get_palette(self._theme)
        self._swatch.setStyleSheet(
            f"background-color: {hex_str}; border: 1px solid {c['border_strong']}; border-radius: 2px;"
        )
        self._readout.setText(f"{hex_str} · L {oklab_l:.0f}% · H {h_deg:.0f}° S {s_pct:.0f}%")
        self._btn_copy.setText("Copied" if auto_copied else "Copy")
        self.setVisible(True)

    def _on_copy(self) -> None:
        if self._hex:
            self.copy_clicked.emit(self._hex)
            self._btn_copy.setText("Copied")

    def _on_clear(self) -> None:
        self._hex = ""
        self.setVisible(False)
        self.clear_clicked.emit()


class AtelierValueHud(QFrame):
    """Floating Value HUD centered above the collapsed sheet (1 row Simple / 2 rows Adv)."""

    value_mode_selected = pyqtSignal(str)
    squint_toggled = pyqtSignal()
    terminator_toggled = pyqtSignal()
    gray_backdrop_toggled = pyqtSignal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("FloatingHud")
        self.setAttribute(WA_STYLED_BG, True)
        self._theme = "dark_studio"
        self._mode = "simple"

        self._root = QVBoxLayout(self)
        self._root.setContentsMargins(6, 4, 6, 4)
        self._root.setSpacing(3)

        # Row 1: Value analysis chips (+ inline Squint + N5 in Simple mode)
        self._row1 = QHBoxLayout()
        self._row1.setContentsMargins(0, 0, 0, 0)
        self._row1.setSpacing(2)

        self._mode_btns: dict[str, QPushButton] = {}
        for vm_id, label in (
            ("off", "Color"),
            ("rec709", "Rec709"),
            ("oklab", "OKLab"),
            ("notan_2t", "2T"),
            ("notan_3t", "3T"),
            ("notan_5t", "5T"),
            ("silhouette", "Silh"),
        ):
            btn = QPushButton(label)
            btn.setObjectName("HudChip")
            btn.setCheckable(True)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, m=vm_id: self.value_mode_selected.emit(m))
            self._mode_btns[vm_id] = btn
            self._row1.addWidget(btn)

        self._simple_div1 = self._vdiv()
        self._simple_squint = self._make_mod_btn("Squint", self.squint_toggled.emit)
        self._simple_div2 = self._vdiv()
        self._simple_n5 = self._make_n5_btn(self.gray_backdrop_toggled.emit)
        for w in (self._simple_div1, self._simple_squint, self._simple_div2, self._simple_n5):
            self._row1.addWidget(w)

        self._root.addLayout(self._row1)

        # Adv Row 2: Squint | Term | N5
        self._adv_divider = make_hairline()
        self._root.addWidget(self._adv_divider)

        self._row2_host = QWidget()
        row2 = QHBoxLayout(self._row2_host)
        row2.setContentsMargins(0, 0, 0, 0)
        row2.setSpacing(4)
        row2.addStretch(1)
        self._adv_squint = self._make_mod_btn("Squint", self.squint_toggled.emit)
        self._adv_term = self._make_mod_btn("Term", self.terminator_toggled.emit)
        self._adv_n5 = self._make_n5_btn(self.gray_backdrop_toggled.emit)
        row2.addWidget(self._adv_squint)
        row2.addWidget(self._vdiv())
        row2.addWidget(self._adv_term)
        row2.addWidget(self._vdiv())
        row2.addWidget(self._adv_n5)
        row2.addStretch(1)
        self._root.addWidget(self._row2_host)

        self._apply_mode_visibility()
        self._refresh_icons()

    @staticmethod
    def _vdiv() -> QFrame:
        d = QFrame()
        d.setObjectName("VerticalDivider")
        d.setFixedSize(1, 16)
        return d

    @staticmethod
    def _make_mod_btn(label: str, cb: Callable[[], None]) -> QPushButton:
        b = QPushButton(label)
        b.setObjectName("HudChip")
        b.setCheckable(True)
        b.setCursor(CURSOR_POINTING)
        b.clicked.connect(cb)
        return b

    @staticmethod
    def _make_n5_btn(cb: Callable[[], None]) -> QPushButton:
        b = QPushButton("N5")
        b.setObjectName("HudChip")
        b.setCheckable(True)
        b.setCursor(CURSOR_POINTING)
        b.setToolTip("50% Calibrated Gray Backdrop (#808080)")
        b.clicked.connect(cb)
        return b

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        self._refresh_icons()

    def _refresh_icons(self) -> None:
        c = get_palette(self._theme)
        for btn, icon_name in (
            (self._simple_squint, "squint"),
            (self._adv_squint, "squint"),
            (self._adv_term, "terminator"),
        ):
            fg = c["text_primary"] if btn.isChecked() else c["text_secondary"]
            btn.setIcon(render_icon(icon_name, fg, 13))
            btn.setIconSize(QSize(13, 13))

        # Swatch icon for N5
        for n5_btn in (self._simple_n5, self._adv_n5):
            n5_btn.setIcon(render_icon("frame", "#808080", 12))
            n5_btn.setIconSize(QSize(12, 12))

    def _apply_mode_visibility(self) -> None:
        is_simple = self._mode == "simple"
        self._mode_btns["off"].setText("Color" if is_simple else "Off")
        for vm in ("rec709", "notan_5t", "silhouette"):
            self._mode_btns[vm].setVisible(not is_simple)
        self._mode_btns["notan_2t"].setVisible(True)
        for w in (self._simple_div1, self._simple_squint, self._simple_div2, self._simple_n5):
            w.setVisible(is_simple)
        self._adv_divider.setVisible(not is_simple)
        self._row2_host.setVisible(not is_simple)
        self.adjustSize()

    def sync_state(self, state: dict[str, Any]) -> None:
        mode = str(state.get("ui", {}).get("mode", "simple"))
        if mode != self._mode:
            self._mode = mode
            self._apply_mode_visibility()

        vs = state.get("value_study", {})
        ui = state.get("ui", {})
        is_matcap = str(state.get("material", {}).get("preset", "matte_clay")) == "matcap"
        vm = str(vs.get("value_mode", "off"))
        for k, btn in self._mode_btns.items():
            btn.setChecked(k == vm)

        squint_on = bool(vs.get("squint_enabled", False))
        term_on = bool(vs.get("terminator_enabled", False))
        gray_on = bool(ui.get("calibrated_gray_backdrop", False)) or ui.get("theme") == "editorial_light"

        self._simple_squint.setChecked(squint_on)
        self._adv_squint.setChecked(squint_on)
        self._adv_term.setEnabled(not is_matcap)
        self._adv_term.setChecked(term_on and not is_matcap)
        self._adv_term.setToolTip(
            "Terminator disabled in MatCap (baked lighting)" if is_matcap else "Toggle Shadow Terminator (T)"
        )
        self._simple_n5.setChecked(gray_on)
        self._adv_n5.setChecked(gray_on)
        self._refresh_icons()
        self.adjustSize()


class ModelSwitcherPopover(OverlayPopover):
    """Android-style Study Model & Primitive switcher popover with user models + import."""

    asset_selected = pyqtSignal(str)
    delete_user_model_requested = pyqtSignal(str)
    import_requested = pyqtSignal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__("Study Model", parent)
        self._theme = "dark_studio"
        self._asset_id = "proc_sphere"
        self._user_models: list[UserModelInfo] = []
        self._rebuild()

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        super().set_theme(theme_name)
        self._rebuild()

    def update_data(self, asset_id: str, user_models: list[UserModelInfo]) -> None:
        self._asset_id = asset_id
        self._user_models = user_models
        self._rebuild()

    def _rebuild(self) -> None:
        c = get_palette(self._theme)
        layout = self.content_layout()
        clear_layout(layout)

        layout.addWidget(make_section_title("Study Heads & Busts"))
        for aid, label in BUILTIN_HEAD_MODELS:
            btn = QPushButton(label)
            btn.setObjectName("PopoverRowBtn")
            btn.setCheckable(True)
            btn.setChecked(self._asset_id == aid)
            btn.setCursor(CURSOR_POINTING)
            if self._asset_id == aid:
                btn.setIcon(render_icon("check", c["accent_primary"], 14))
                btn.setIconSize(QSize(14, 14))
            btn.clicked.connect(lambda _c=False, a=aid: self._pick(a))
            layout.addWidget(btn)

        layout.addWidget(make_hairline())
        layout.addWidget(make_section_title("Hands & Anatomy"))
        for aid, label in BUILTIN_HAND_MODELS:
            btn = QPushButton(label)
            btn.setObjectName("PopoverRowBtn")
            btn.setCheckable(True)
            btn.setChecked(self._asset_id == aid)
            btn.setCursor(CURSOR_POINTING)
            if self._asset_id == aid:
                btn.setIcon(render_icon("check", c["accent_primary"], 14))
                btn.setIconSize(QSize(14, 14))
            btn.clicked.connect(lambda _c=False, a=aid: self._pick(a))
            layout.addWidget(btn)

        layout.addWidget(make_hairline())
        layout.addWidget(make_section_title("Geometric Primitives"))
        grid_host = QWidget()
        grid = QGridLayout(grid_host)
        grid.setContentsMargins(0, 0, 0, 0)
        grid.setSpacing(4)
        for idx, (aid, label) in enumerate(PRIMITIVE_MODELS):
            btn = QPushButton(label)
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setChecked(self._asset_id == aid)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, a=aid: self._pick(a))
            grid.addWidget(btn, idx // 2, idx % 2)
        layout.addWidget(grid_host)

        if self._user_models:
            layout.addWidget(make_hairline())
            layout.addWidget(make_section_title("Imported Models"))
            for um in self._user_models:
                row = QHBoxLayout()
                row.setContentsMargins(0, 0, 0, 0)
                row.setSpacing(4)
                btn = QPushButton(middle_truncate(um.filename, 24))
                btn.setObjectName("PopoverRowBtn")
                btn.setToolTip(um.filename)
                btn.setCheckable(True)
                btn.setChecked(self._asset_id == um.asset_id)
                btn.setCursor(CURSOR_POINTING)
                btn.clicked.connect(lambda _c=False, a=um.asset_id: self._pick(a))

                b_del = QPushButton()
                b_del.setObjectName("TinyIconBtn")
                b_del.setFixedSize(28, 28)
                b_del.setCursor(CURSOR_POINTING)
                b_del.setToolTip(f"Delete {um.filename}")
                b_del.setIcon(render_icon("trash", c["text_secondary"], 13))
                b_del.setIconSize(QSize(13, 13))
                b_del.clicked.connect(lambda _c=False, a=um.asset_id: self.delete_user_model_requested.emit(a))

                row.addWidget(btn, 1)
                row.addWidget(b_del)
                layout.addLayout(row)

        layout.addWidget(make_hairline())
        imp = QPushButton("Import .glb / .obj / .fbx")
        imp.setObjectName("SecondaryButton")
        imp.setCursor(CURSOR_POINTING)
        imp.setIcon(render_icon("upload", c["text_primary"], 14))
        imp.setIconSize(QSize(14, 14))
        imp.clicked.connect(self._on_import)
        layout.addWidget(imp)
        layout.addStretch(1)

    def _pick(self, asset_id: str) -> None:
        self.hide_popover()
        self.asset_selected.emit(asset_id)

    def _on_import(self) -> None:
        self.hide_popover()
        self.import_requested.emit()


class StudioMenuPopover(OverlayPopover):
    """Android-style Studio Menu (⋯) popover with Guides, Flip H, Lock, N5, Frame, Theme, Mode, Reset."""

    open_guides = pyqtSignal()
    toggle_flip_h = pyqtSignal()
    toggle_cam_lock = pyqtSignal()
    toggle_invert_orbit_x = pyqtSignal()
    toggle_gray_backdrop = pyqtSignal()
    toggle_gray_frame = pyqtSignal()
    toggle_value_hud = pyqtSignal()
    toggle_theme = pyqtSignal()
    toggle_ui_mode = pyqtSignal()
    reset_camera = pyqtSignal()
    reset_scene = pyqtSignal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__("Studio Menu", parent)
        self._theme = "dark_studio"
        self._state: dict[str, Any] = {}
        self._value_hud_visible = True
        self._invert_orbit_x = False
        self._rebuild()

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        super().set_theme(theme_name)
        self._rebuild()

    def sync_state(
        self,
        state: dict[str, Any],
        value_hud_visible: bool = True,
        invert_orbit_x: bool = False,
    ) -> None:
        self._state = state
        self._value_hud_visible = bool(value_hud_visible)
        self._invert_orbit_x = bool(invert_orbit_x)
        if self.isVisible():
            self._rebuild()

    def show_popover(self) -> None:
        self._rebuild()
        super().show_popover()

    def _add_menu_row(
        self,
        label: str,
        icon_name: str,
        tag_text: str,
        active: bool,
        tone: str,
        cb: Callable[[], None],
        close_on_click: bool = False,
    ) -> None:
        c = get_palette(self._theme)
        btn = QPushButton()
        btn.setObjectName("PopoverMenuRowBtn")
        btn.setCheckable(True)
        btn.setChecked(active)
        btn.setCursor(CURSOR_POINTING)
        btn.setFixedHeight(36)

        row = QHBoxLayout(btn)
        row.setContentsMargins(10, 0, 10, 0)
        row.setSpacing(8)
        row.setAlignment(ALIGN_VCENTER)
        ic = QLabel()
        ic.setFixedSize(16, 16)
        fg = c["text_primary"] if active else c["text_secondary"]
        ic.setPixmap(render_icon(icon_name, fg, 15).pixmap(QSize(15, 15)))
        lbl = QLabel(label)
        lbl.setObjectName("ControlLabel")
        lbl.setStyleSheet(f"color: {fg}; font-weight: {'600' if active else '500'};")
        row.addWidget(ic)
        row.addWidget(lbl, 1)
        if tag_text:
            tag = SemanticTag(tag_text, tone)
            tag.set_theme(self._theme)
            tag.setFixedSize(56, 20)
            row.addWidget(tag)

        def _clicked() -> None:
            if close_on_click:
                self.hide_popover()
            cb()

        btn.clicked.connect(_clicked)
        self.content_layout().addWidget(btn)

    def _rebuild(self) -> None:
        layout = self.content_layout()
        clear_layout(layout)

        ui = self._state.get("ui", {})
        cam = self._state.get("camera", {})
        guides = self._state.get("guides", {})
        asset_id = str(self._state.get("asset", {}).get("asset_id", "proc_sphere"))
        guides_active = (
            bool(guides.get("loomis_guides_enabled", False)) and supports_loomis_guides(asset_id)
        ) or str(guides.get("perspective_grid_mode", "off")) != "off"
        flip_h = bool(cam.get("flip_h", False))
        cam_lock = bool(cam.get("locked", False))
        gray_bg = bool(ui.get("calibrated_gray_backdrop", False)) or ui.get("theme") == "editorial_light"
        gray_frame = bool(ui.get("calibrated_gray_frame", False))
        is_light = ui.get("theme") == "editorial_light"
        is_adv = ui.get("mode") == "advanced"

        self._add_menu_row(
            "Guides (Loomis / Grid)",
            "guides",
            "ON" if guides_active else "OFF",
            guides_active,
            "key" if guides_active else "neutral",
            self.open_guides.emit,
            close_on_click=True,
        )

        self._add_menu_row(
            "Flip Horizontal (M)",
            "flip_h",
            "ON" if flip_h else "OFF",
            flip_h,
            "key" if flip_h else "neutral",
            self.toggle_flip_h.emit,
        )
        self._add_menu_row(
            "Lock Camera",
            "lock" if cam_lock else "unlock",
            "LOCKED" if cam_lock else "FREE",
            cam_lock,
            "key" if cam_lock else "neutral",
            self.toggle_cam_lock.emit,
        )
        self._add_menu_row(
            "Invert Mouse Orbit",
            "swap_h",
            "ON" if self._invert_orbit_x else "OFF",
            self._invert_orbit_x,
            "key" if self._invert_orbit_x else "neutral",
            self.toggle_invert_orbit_x.emit,
        )
        self._add_menu_row(
            "50% Gray Backdrop (#808080)",
            "frame",
            "N5" if gray_bg else "OFF",
            gray_bg,
            "key" if gray_bg else "neutral",
            self.toggle_gray_backdrop.emit,
        )
        self._add_menu_row(
            "50% Gray Calibration Frame",
            "frame",
            "ON" if gray_frame else "OFF",
            gray_frame,
            "key" if gray_frame else "neutral",
            self.toggle_gray_frame.emit,
        )
        self._add_menu_row(
            "Value HUD",
            "eye" if self._value_hud_visible else "eye_off",
            "ON" if self._value_hud_visible else "OFF",
            self._value_hud_visible,
            "key" if self._value_hud_visible else "neutral",
            self.toggle_value_hud.emit,
        )
        self._add_menu_row(
            "Theme: Editorial Light" if is_light else "Theme: Dark Studio",
            "sun" if is_light else "moon",
            "LIGHT" if is_light else "DARK",
            is_light,
            "key" if is_light else "neutral",
            self.toggle_theme.emit,
        )
        self._add_menu_row(
            "UI Mode: Advanced" if is_adv else "UI Mode: Simple",
            "layers",
            "ADV" if is_adv else "SIMPLE",
            is_adv,
            "key" if is_adv else "neutral",
            self.toggle_ui_mode.emit,
        )

        layout.addWidget(make_hairline())
        self._add_menu_row(
            "Reset Camera",
            "camera",
            "",
            False,
            "neutral",
            self.reset_camera.emit,
            close_on_click=True,
        )
        self._add_menu_row(
            "Reset Scene",
            "reset",
            "",
            False,
            "neutral",
            self.reset_scene.emit,
            close_on_click=True,
        )
        layout.addStretch(1)


class GuidesPopover(OverlayPopover):
    """Lightweight Krita 320px Guides popover: 3D Loomis + Perspective Grid ONLY (no Ref Photo)."""

    state_patch_requested = pyqtSignal(object, bool)
    fast_param_f32_requested = pyqtSignal(int, float)
    gesture_started = pyqtSignal()
    gesture_finished = pyqtSignal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__("Guides", parent)
        self._theme = "dark_studio"
        self._syncing = False

        layout = self.content_layout()

        layout.addWidget(make_section_title("3D Loomis Cranial Ball"))
        self._loomis_chk = QCheckBox("3D Loomis Guides")
        self._loomis_chk.toggled.connect(self._on_loomis_toggled)
        layout.addWidget(self._loomis_chk)

        self._loomis_hint = QLabel("Heads, Sphere & custom models")
        self._loomis_hint.setObjectName("MutedHint")
        self._loomis_hint.setWordWrap(True)
        self._loomis_hint.setVisible(False)
        layout.addWidget(self._loomis_hint)

        self._loomis_sliders_box = QWidget()
        l_lay = QVBoxLayout(self._loomis_sliders_box)
        l_lay.setContentsMargins(0, 0, 0, 0)
        l_lay.setSpacing(6)
        self._loomis_off_y = ScrubSlider("Offset Y", -0.5, 0.5, 0.01, 0.0, decimals=2)
        self._loomis_scale = ScrubSlider("Scale", 0.5, 1.6, 0.02, 1.0, decimals=2)
        for sl, pid in (
            (self._loomis_off_y, FcParamId.LOOMIS_OFFSET_Y),
            (self._loomis_scale, FcParamId.LOOMIS_SCALE),
        ):
            sl.setMinimumWidth(0)
            sl.gesture_started.connect(self.gesture_started.emit)
            sl.gesture_finished.connect(self.gesture_finished.emit)
            sl.value_changed.connect(
                lambda v, p=pid: None if self._syncing else self.fast_param_f32_requested.emit(p, float(v))
            )
            l_lay.addWidget(sl)
        self._loomis_sliders_box.setVisible(False)
        layout.addWidget(self._loomis_sliders_box)

        layout.addWidget(make_hairline())
        layout.addWidget(make_section_title("Perspective Grid"))
        self._persp_seg = AtelierSegmented(PERSPECTIVE_GRID_MODES, "off", compact=True)
        self._persp_seg.selection_changed.connect(self._on_persp_changed)
        layout.addWidget(self._persp_seg)

        self._grid_opacity = ScrubSlider("Opacity", 0.0, 100.0, 1.0, 28.0, unit="%", decimals=0)
        self._grid_opacity.setMinimumWidth(0)
        self._grid_opacity.gesture_started.connect(self.gesture_started.emit)
        self._grid_opacity.gesture_finished.connect(self.gesture_finished.emit)
        self._grid_opacity.value_changed.connect(
            lambda v: None
            if self._syncing
            else self.fast_param_f32_requested.emit(FcParamId.GRID_OPACITY, float(v) / 100.0)
        )
        self._grid_opacity.setVisible(False)
        layout.addWidget(self._grid_opacity)
        layout.addStretch(1)

    def _on_loomis_toggled(self, checked: bool) -> None:
        if self._syncing:
            return
        self.state_patch_requested.emit(
            lambda s: {**s, "guides": {**s.get("guides", {}), "loomis_guides_enabled": bool(checked)}},
            True,
        )

    def _on_persp_changed(self, mode: str) -> None:
        if self._syncing:
            return
        self.state_patch_requested.emit(
            lambda s: {**s, "guides": {**s.get("guides", {}), "perspective_grid_mode": mode}},
            True,
        )

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        super().set_theme(theme_name)
        for sl in (self._loomis_off_y, self._loomis_scale, self._grid_opacity):
            sl.set_theme(theme_name, False)

    def sync_state(self, state: dict[str, Any]) -> None:
        self._syncing = True
        try:
            guides = state.get("guides", {})
            asset_id = str(state.get("asset", {}).get("asset_id", "proc_sphere"))
            supported = supports_loomis_guides(asset_id)
            loomis_on = bool(guides.get("loomis_guides_enabled", False))
            self._loomis_chk.setEnabled(supported)
            self._loomis_chk.setChecked(loomis_on and supported)
            self._loomis_hint.setVisible(not supported)
            self._loomis_sliders_box.setVisible(loomis_on and supported)
            self._loomis_off_y.set_value(float(guides.get("loomis_offset_y", 0.0)))
            self._loomis_scale.set_value(float(guides.get("loomis_scale", 1.0)))

            pmode = str(guides.get("perspective_grid_mode", "off"))
            self._persp_seg.set_selected(pmode)
            self._grid_opacity.setVisible(pmode != "off")
            self._grid_opacity.set_value(round(float(guides.get("grid_opacity", 0.28)) * 100.0))
        finally:
            self._syncing = False

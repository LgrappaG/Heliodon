"""3-detent animated bottom sheet (`Collapsed / Half / Expanded`) with Simple & 5-tab PC parity."""

from __future__ import annotations

from typing import Any, Callable

from .atelier_icons import render_icon
from .ffi_bridge import FcParamId
from .atelier_widgets import (
    AtelierAccordion,
    AtelierSegmented,
    ColorSwatchButton,
    FolderTabStrip,
    ScrubSlider,
    SemanticTag,
    clear_layout,
    make_hairline,
    make_label,
    make_section_title,
)
from .qt_compat import (
    ALIGN_VCENTER,
    ANTIALIASING,
    CURSOR_POINTING,
    EASING_OUT_CUBIC,
    FONT_WEIGHT_SEMIBOLD,
    LEFT_BUTTON,
    NO_FRAME,
    NO_PEN,
    NO_SCROLLBAR,
    POLICY_EXPANDING,
    SCROLLBAR_AS_NEEDED,
    WA_STYLED_BG,
    QBrush,
    QCheckBox,
    QColor,
    QComboBox,
    QFrame,
    QGridLayout,
    QHBoxLayout,
    QIcon,
    QLabel,
    QLineEdit,
    QPainter,
    QPixmap,
    QPushButton,
    QRadialGradient,
    QRectF,
    QScrollArea,
    QSize,
    QStackedWidget,
    QVariantAnimation,
    QVBoxLayout,
    QWidget,
    event_pos_f,
    make_inter_font,
    pyqtSignal,
    refresh_widget_style,
)
from .state_sync import (
    BUILTIN_HAND_MODELS,
    BUILTIN_HEAD_MODELS,
    CLASSIC_PRESETS,
    CLAY_SWATCHES,
    GOBO_MODES,
    HAND_PRESETS,
    HDRIS,
    LENSES,
    LIGHT_KINDS,
    MATCAP_PRESETS,
    MATERIALS,
    PERSPECTIVE_GRID_MODES,
    PRIMITIVE_MODELS,
    PROP_MODELS,
    SIMPLE_MATERIALS,
    VALUE_MODES_SIMPLE,
    UserModelInfo,
    complementary_bounce_kelvin,
    friendly_light_name,
    hex_to_linear_rgb,
    is_hand_asset,
    is_prop_asset,
    kelvin_to_srgb_hex,
    middle_truncate,
    resolve_light_display_hex,
    supports_loomis_guides,
    sync_warm_key_cool_bounce,
)
from .theme import get_palette

DETENT_ORDER = ("collapsed", "half", "expanded")
FOLDER_TABS: tuple[tuple[str, str], ...] = (
    ("lighting", "Light"),
    ("assets", "Models"),
    ("material", "Clay"),
    ("rig", "Rig"),
    ("presets", "Presets"),
)


def _swatch_icon(hex_color: str, border_hex: str, size: int = 10) -> QIcon:
    pm = QPixmap(size, size)
    pm.fill(QColor(0, 0, 0, 0))
    p = QPainter(pm)
    p.setPen(QColor(border_hex))
    p.setBrush(QColor(hex_color))
    p.drawRoundedRect(0, 0, size - 1, size - 1, 2, 2)
    p.end()
    return QIcon(pm)


def _gobo_tile_icon(mode: str, size: int = 20) -> QIcon:
    pix = QPixmap(size, size)
    pix.fill(QColor("#181A1D"))
    p = QPainter(pix)
    p.setRenderHint(ANTIALIASING, True)
    p.setPen(NO_PEN)
    light = QColor("#ECEEF0")
    dark = QColor("#212428")
    if mode == "window":
        p.setBrush(light)
        half = (size - 6) * 0.5
        p.drawRect(QRectF(2, 2, half, half))
        p.drawRect(QRectF(4 + half, 2, half, half))
        p.drawRect(QRectF(2, 4 + half, half, half))
        p.drawRect(QRectF(4 + half, 4 + half, half, half))
    elif mode == "blinds":
        p.setBrush(light)
        step = size / 4.0
        for row in range(4):
            p.drawRect(QRectF(1.5, 1.5 + row * step, size - 3.0, step * 0.52))
    elif mode == "foliage":
        p.fillRect(0, 0, size, size, light)
        p.setBrush(dark)
        p.drawEllipse(QRectF(size * 0.10, size * 0.14, size * 0.38, size * 0.28))
        p.drawEllipse(QRectF(size * 0.48, size * 0.18, size * 0.40, size * 0.30))
        p.drawEllipse(QRectF(size * 0.22, size * 0.52, size * 0.42, size * 0.30))
        p.drawEllipse(QRectF(size * 0.56, size * 0.58, size * 0.32, size * 0.26))
    else:  # arch
        p.setBrush(light)
        p.drawEllipse(QRectF(size * 0.22, size * 0.12, size * 0.56, size * 0.56))
        p.drawRect(QRectF(size * 0.22, size * 0.40, size * 0.56, size * 0.48))
    p.end()
    return QIcon(pix)


def _matcap_sphere_icon(preset_id: int, size: int = 20) -> QIcon:
    pix = QPixmap(size, size)
    pix.fill(QColor(0, 0, 0, 0))
    p = QPainter(pix)
    p.setRenderHint(ANTIALIASING, True)
    p.setPen(NO_PEN)
    grad = QRadialGradient(size * 0.35, size * 0.32, size * 0.62)
    if preset_id == 1:  # Warm Terracotta
        grad.setColorAt(0.0, QColor("#E79B74"))
        grad.setColorAt(0.55, QColor("#BA6444"))
        grad.setColorAt(1.0, QColor("#52291E"))
    elif preset_id == 2:  # Satin Ceramic
        grad.setColorAt(0.0, QColor("#FFFFFF"))
        grad.setColorAt(0.32, QColor("#A9BDC5"))
        grad.setColorAt(0.75, QColor("#546A75"))
        grad.setColorAt(1.0, QColor("#2B3942"))
    elif preset_id == 3:  # Brushed Bronze
        grad.setColorAt(0.0, QColor("#F4C892"))
        grad.setColorAt(0.45, QColor("#B17946"))
        grad.setColorAt(1.0, QColor("#472B17"))
    else:  # 0: Plaster Clay
        grad.setColorAt(0.0, QColor("#ECECE8"))
        grad.setColorAt(0.5, QColor("#B8B5AF"))
        grad.setColorAt(1.0, QColor("#555350"))
    p.setBrush(QBrush(grad))
    p.drawEllipse(QRectF(1.0, 1.0, size - 2.0, size - 2.0))
    p.end()
    return QIcon(pix)


def _light_tone(kind: str) -> str:
    k = kind.lower()
    if k == "key":
        return "key"
    if k == "rim":
        return "rim"
    if k == "area":
        return "warm"
    if k == "point":
        return "clip"
    return "neutral"


def _make_scroll_page() -> tuple[QScrollArea, QVBoxLayout]:
    area = QScrollArea()
    area.setFrameShape(NO_FRAME)
    area.setWidgetResizable(True)
    area.setHorizontalScrollBarPolicy(NO_SCROLLBAR)
    area.setVerticalScrollBarPolicy(SCROLLBAR_AS_NEEDED)
    area.setSizePolicy(POLICY_EXPANDING, POLICY_EXPANDING)

    host = QWidget()
    host.setObjectName("SheetScrollHost")
    layout = QVBoxLayout(host)
    layout.setContentsMargins(12, 10, 12, 14)
    layout.setSpacing(10)
    area.setWidget(host)
    return area, layout


class _SheetGrabber(QWidget):
    """Grabber bar supporting vertical drag-to-detent and tap-to-cycle."""

    cycle_requested = pyqtSignal()
    step_requested = pyqtSignal(int)  # -1 = expand upward, +1 = collapse downward

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setFixedHeight(14)
        self.setCursor(CURSOR_POINTING)
        self._start_y = 0.0
        self._dragging = False

        layout = QHBoxLayout(self)
        layout.setContentsMargins(0, 5, 0, 4)
        layout.addStretch(1)
        pill = QFrame()
        pill.setObjectName("GrabberPill")
        pill.setFixedSize(36, 4)
        layout.addWidget(pill)
        layout.addStretch(1)

    def mousePressEvent(self, ev: object) -> None:
        btn = ev.button() if hasattr(ev, "button") else LEFT_BUTTON
        if btn != LEFT_BUTTON:
            return
        _x, y = event_pos_f(ev)
        self._start_y = y
        self._dragging = True

    def mouseReleaseEvent(self, ev: object) -> None:
        if not self._dragging:
            return
        self._dragging = False
        _x, y = event_pos_f(ev)
        dy = y - self._start_y
        if dy <= -20.0:
            self.step_requested.emit(1)  # drag up -> taller detent
        elif dy >= 20.0:
            self.step_requested.emit(-1)  # drag down -> shorter detent
        else:
            self.cycle_requested.emit()


class AtelierInspectorSheet(QFrame):
    """3-detent bottom sheet (`Collapsed / Half / Expanded`) with pinned Krita bridge + 5 PC tabs."""

    detent_changed = pyqtSignal(str)
    geometry_tick = pyqtSignal()
    ui_mode_changed = pyqtSignal(str)
    active_tab_changed = pyqtSignal(str)

    sample_canvas_requested = pyqtSignal()
    paste_ref_requested = pyqtSignal()
    paste_strip_toggled = pyqtSignal()
    canvas_overlay_toggled = pyqtSignal()
    snapshot_requested = pyqtSignal(str)  # paste | stamp | copy | save

    state_patch_requested = pyqtSignal(object, bool)  # (updater_fn, record_undo)
    fast_param_f32_requested = pyqtSignal(int, float)
    light_solo_toggled = pyqtSignal(int)
    gesture_started = pyqtSignal()
    gesture_finished = pyqtSignal()

    asset_selected = pyqtSignal(str)
    import_mesh_requested = pyqtSignal()
    import_hdri_requested = pyqtSignal()
    gobo_png_import_requested = pyqtSignal()
    gobo_png_clear_requested = pyqtSignal()
    matcap_png_import_requested = pyqtSignal()
    matcap_png_clear_requested = pyqtSignal()
    png_card_load_requested = pyqtSignal()
    delete_user_model_requested = pyqtSignal(str)

    camera_slot_save_requested = pyqtSignal(int)
    camera_slot_recall_requested = pyqtSignal(int)

    preset_save_requested = pyqtSignal(str)
    preset_load_requested = pyqtSignal(str)
    preset_delete_requested = pyqtSignal(str)
    preset_export_json_requested = pyqtSignal()
    preset_import_json_requested = pyqtSignal()

    hand_preset_requested = pyqtSignal(str)
    hand_reset_requested = pyqtSignal()
    holding_prop_requested = pyqtSignal(str)
    custom_hand_pose_save_requested = pyqtSignal(str)
    custom_hand_pose_apply_requested = pyqtSignal(str)
    custom_hand_pose_delete_requested = pyqtSignal(str)

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("InspectorSheet")
        self.setAttribute(WA_STYLED_BG, True)

        self._theme = "dark_studio"
        self._mode = "simple"
        self._detent = "collapsed"
        self._active_tab = "lighting"
        self._selected_light_id = "key_1"
        self._selected_hand_part: str | int = 0
        self._user_search_text = ""
        self._preset_search_text = ""
        self._pose_search_text = ""
        self._syncing = False
        self._state: dict[str, Any] = {}
        self._presets: list[dict[str, Any]] = []
        self._custom_hand_poses: list[dict[str, Any]] = []
        self._user_models: list[UserModelInfo] = []
        self._stage_h = 680
        self._current_height = self.collapsed_height()

        self._anim = QVariantAnimation(self)
        self._anim.setDuration(160)
        self._anim.setEasingCurve(EASING_OUT_CUBIC)
        self._anim.valueChanged.connect(self._on_anim_tick)

        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(0)

        # Grabber + Pinned Krita Action Header (50px total when collapsed)
        self._grabber = _SheetGrabber(self)
        self._grabber.cycle_requested.connect(self.cycle_detent)
        self._grabber.step_requested.connect(self._step_detent)
        root.addWidget(self._grabber)

        header = QWidget()
        header.setFixedHeight(36)
        h_row = QHBoxLayout(header)
        h_row.setContentsMargins(4, 2, 4, 4)
        h_row.setSpacing(2)

        self._btn_sample = QPushButton("Sample")
        self._btn_sample.setObjectName("HeaderCompactBtn")
        self._btn_sample.setStyleSheet("padding: 2px 6px;")
        self._btn_sample.setCursor(CURSOR_POINTING)
        self._btn_sample.setToolTip("Sample active Krita canvas colors (Apply/Undo preview)")
        self._btn_sample.clicked.connect(self.sample_canvas_requested.emit)

        self._btn_paste = QPushButton("Paste Ref")
        self._btn_paste.setObjectName("HeaderPrimaryBtn")
        self._btn_paste.setStyleSheet("padding: 2px 6px;")
        self._btn_paste.setCursor(CURSOR_POINTING)
        self._btn_paste.setToolTip("1-click Paste transparent 3D render as Krita Reference Image")
        self._btn_paste.clicked.connect(self.paste_ref_requested.emit)

        self._btn_paste_opts = QPushButton()
        self._btn_paste_opts.setObjectName("IconButton")
        self._btn_paste_opts.setCheckable(True)
        self._btn_paste_opts.setFixedSize(18, 24)
        self._btn_paste_opts.setCursor(CURSOR_POINTING)
        self._btn_paste_opts.setToolTip("Open Paste Ref Opacity / Stamp / Copy / Save Strip")
        self._btn_paste_opts.clicked.connect(self.paste_strip_toggled.emit)

        self._btn_overlay = QPushButton()
        self._btn_overlay.setObjectName("IconButton")
        self._btn_overlay.setCheckable(True)
        self._btn_overlay.setCursor(CURSOR_POINTING)
        self._btn_overlay.setToolTip("Canvas Overlay Mode (Float Transparent 3D Model)")
        self._btn_overlay.clicked.connect(self.canvas_overlay_toggled.emit)

        self._mode_seg = AtelierSegmented(
            (("simple", "Simple"), ("advanced", "Adv")),
            selected="simple",
            compact=True,
        )
        self._mode_seg.setFixedWidth(74)
        self._mode_seg.selection_changed.connect(self._on_mode_seg)

        self._btn_detent = QPushButton()
        self._btn_detent.setObjectName("IconButton")
        self._btn_detent.setCursor(CURSOR_POINTING)
        self._btn_detent.setToolTip("Expand / Collapse Studio Sheet")
        self._btn_detent.clicked.connect(self.cycle_detent)

        h_row.addWidget(self._btn_sample)
        h_row.addWidget(self._btn_paste)
        h_row.addWidget(self._btn_paste_opts)
        h_row.addStretch(1)
        h_row.addWidget(self._btn_overlay)
        h_row.addWidget(self._mode_seg)
        h_row.addWidget(self._btn_detent)
        root.addWidget(header)

        # Collapsible Body Container
        self._body_host = QWidget()
        self._body_host.setVisible(False)
        body_layout = QVBoxLayout(self._body_host)
        body_layout.setContentsMargins(0, 0, 0, 0)
        body_layout.setSpacing(0)
        body_layout.addWidget(make_hairline())

        self._mode_stack = QStackedWidget()
        self._simple_scroll, self._simple_layout = _make_scroll_page()
        self._adv_host = QWidget()
        adv_layout = QVBoxLayout(self._adv_host)
        adv_layout.setContentsMargins(0, 0, 0, 0)
        adv_layout.setSpacing(0)

        self._tab_strip = FolderTabStrip(FOLDER_TABS, self._active_tab)
        self._tab_strip.tab_changed.connect(self._on_tab_selected)
        adv_layout.addWidget(self._tab_strip)

        self._adv_stack = QStackedWidget()
        self._tab_pages: dict[str, QVBoxLayout] = {}
        for tab_key, _label in FOLDER_TABS:
            sc, lay = _make_scroll_page()
            self._adv_stack.addWidget(sc)
            self._tab_pages[tab_key] = lay
        adv_layout.addWidget(self._adv_stack, 1)

        self._mode_stack.addWidget(self._simple_scroll)
        self._mode_stack.addWidget(self._adv_host)
        body_layout.addWidget(self._mode_stack, 1)
        root.addWidget(self._body_host, 1)

        self._build_simple_tab()
        self._build_light_tab()
        self._build_models_tab()
        self._build_clay_tab()
        self._build_rig_tab()
        self._build_presets_tab()
        self._refresh_header_icons()

    def collapsed_height(self) -> int:
        return 50

    def target_height_for(self, detent: str, stage_height: int) -> int:
        self._stage_h = max(240, int(stage_height))
        if detent == "collapsed":
            return self.collapsed_height()
        if detent == "half":
            return min(self._stage_h - 46, max(248, int(round(self._stage_h * 0.44))))
        return min(self._stage_h - 42, max(320, int(round(self._stage_h * 0.78))))

    def current_height(self) -> int:
        return int(self._current_height)

    def detent(self) -> str:
        return self._detent

    def set_detent(self, detent: str, stage_height: int, animate: bool = True) -> None:
        if detent not in DETENT_ORDER:
            detent = "collapsed"
        self._stage_h = max(240, int(stage_height))
        changed = detent != self._detent
        self._detent = detent
        self._body_host.setVisible(detent != "collapsed")
        target = self.target_height_for(detent, self._stage_h)
        self._refresh_header_icons()

        if animate and abs(target - self._current_height) > 2:
            self._anim.stop()
            self._anim.setStartValue(self._current_height)
            self._anim.setEndValue(target)
            self._anim.start()
        else:
            self._anim.stop()
            self._current_height = target
            self.geometry_tick.emit()

        if changed:
            self.detent_changed.emit(detent)

    def sync_stage_height(self, stage_height: int) -> None:
        self._stage_h = max(240, int(stage_height))
        if not self._anim.state():
            self._current_height = self.target_height_for(self._detent, self._stage_h)

    def _on_anim_tick(self, val: object) -> None:
        self._current_height = int(val)  # type: ignore[arg-type]
        self.geometry_tick.emit()

    def cycle_detent(self) -> None:
        nxt = {"collapsed": "half", "half": "expanded", "expanded": "collapsed"}[self._detent]
        self.set_detent(nxt, self._stage_h, animate=True)

    def _step_detent(self, delta: int) -> None:
        idx = DETENT_ORDER.index(self._detent)
        nxt = DETENT_ORDER[max(0, min(len(DETENT_ORDER) - 1, idx + delta))]
        if nxt != self._detent:
            self.set_detent(nxt, self._stage_h, animate=True)

    def _on_mode_seg(self, mode: str) -> None:
        if self._syncing:
            return
        self._mode = mode
        self._mode_stack.setCurrentIndex(0 if mode == "simple" else 1)
        if self._detent == "collapsed":
            self.set_detent("half", self._stage_h, animate=True)
        self.ui_mode_changed.emit(mode)

    def _on_tab_selected(self, key: str) -> None:
        self._active_tab = key
        idx = [k for k, _ in FOLDER_TABS].index(key)
        self._adv_stack.setCurrentIndex(idx)
        self.active_tab_changed.emit(key)

    def set_active_tab(self, key: str) -> None:
        if any(k == key for k, _ in FOLDER_TABS):
            self._active_tab = key
            self._tab_strip.set_active_tab(key)
            self._adv_stack.setCurrentIndex([k for k, _ in FOLDER_TABS].index(key))

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        self._tab_strip.set_theme(theme_name)
        self._refresh_header_icons()
        for sl in self.findChildren(ScrubSlider):
            sl.set_theme(theme_name, self._mode == "simple")
        for sw in self.findChildren(ColorSwatchButton):
            sw.set_theme(theme_name)
        for tag in self.findChildren(SemanticTag):
            tag.set_theme(theme_name)
        for acc in self.findChildren(AtelierAccordion):
            acc.set_theme(theme_name)
        self._rebuild_material_icons()

    def set_paste_strip_open(self, open_: bool) -> None:
        self._btn_paste_opts.setChecked(bool(open_))

    def set_overlay_active(self, active: bool) -> None:
        self._btn_overlay.setChecked(bool(active))

    def _refresh_header_icons(self) -> None:
        c = get_palette(self._theme)
        self._btn_sample.setIcon(render_icon("sample", c["text_primary"], 13))
        self._btn_sample.setIconSize(QSize(13, 13))
        self._btn_paste_opts.setIcon(render_icon("chevron_down", c["text_secondary"], 11))
        self._btn_paste_opts.setIconSize(QSize(11, 11))
        self._btn_overlay.setIcon(render_icon("overlay", c["text_primary"], 14))
        self._btn_overlay.setIconSize(QSize(14, 14))
        chev = "chevron_down" if self._detent == "expanded" else "chevron_up"
        self._btn_detent.setIcon(render_icon(chev, c["text_secondary"], 14))
        self._btn_detent.setIconSize(QSize(14, 14))

    def _emit_patch(self, fn: Callable[[dict[str, Any]], dict[str, Any]], undo: bool = True) -> None:
        if self._syncing:
            return
        self.state_patch_requested.emit(fn, undo)

    def _wire_slider(
        self,
        slider: ScrubSlider,
        fn_builder: Callable[[float], Callable[[dict[str, Any]], dict[str, Any]]],
    ) -> None:
        slider.gesture_started.connect(self.gesture_started.emit)
        slider.gesture_finished.connect(self.gesture_finished.emit)
        slider.value_changed.connect(lambda v: self._emit_patch(fn_builder(v), False))

    def _wire_scalar_slider(
        self,
        slider: ScrubSlider,
        param_id: int,
        scale: float = 1.0,
    ) -> None:
        slider.gesture_started.connect(self.gesture_started.emit)
        slider.gesture_finished.connect(self.gesture_finished.emit)
        slider.value_changed.connect(
            lambda v, pid=param_id, sc=scale: None
            if self._syncing
            else self.fast_param_f32_requested.emit(pid, float(v) * sc)
        )

    def _selected_light_index(self) -> int:
        lights = self._state.get("lighting", {}).get("lights", [])
        for i, light in enumerate(lights):
            if light.get("id") == self._selected_light_id:
                return i
        return 0

    # ------------------------------------------------------------------
    # Simple Mode Builder
    # ------------------------------------------------------------------
    def _build_simple_tab(self) -> None:
        lay = self._simple_layout

        # Subject
        subj_head = QHBoxLayout()
        subj_head.setSpacing(6)
        subj_head.addWidget(make_section_title("Subject"), 1)
        self._s_btn_import = QPushButton("Import")
        self._s_btn_import.setObjectName("MiniToggle")
        self._s_btn_import.setCursor(CURSOR_POINTING)
        self._s_btn_import.clicked.connect(self.import_mesh_requested.emit)
        subj_head.addWidget(self._s_btn_import)
        lay.addLayout(subj_head)

        self._s_asset_combo = QComboBox()
        self._s_asset_combo.setObjectName("StudioCombo")
        self._s_asset_combo.currentIndexChanged.connect(self._on_simple_asset_combo)
        self._s_btn_del_model = QPushButton()
        self._s_btn_del_model.setObjectName("TinyIconBtn")
        self._s_btn_del_model.setFixedSize(28, 28)
        self._s_btn_del_model.setCursor(CURSOR_POINTING)
        self._s_btn_del_model.setToolTip("Delete selected imported model")
        self._s_btn_del_model.setVisible(False)
        self._s_btn_del_model.clicked.connect(self._on_delete_simple_asset)
        subj_row = QHBoxLayout()
        subj_row.setContentsMargins(0, 0, 0, 0)
        subj_row.setSpacing(4)
        subj_row.addWidget(self._s_asset_combo, 1)
        subj_row.addWidget(self._s_btn_del_model)
        lay.addLayout(subj_row)

        # Conditional Simple Hand Pose section (only when hand asset active)
        self._s_hand_box = QWidget()
        sh_lay = QVBoxLayout(self._s_hand_box)
        sh_lay.setContentsMargins(0, 4, 0, 0)
        sh_lay.setSpacing(6)
        sh_lay.addWidget(make_hairline())
        sh_head = QHBoxLayout()
        sh_head.setSpacing(4)
        sh_head.addWidget(make_section_title("Hand Pose"), 1)
        self._s_hand_l_btn = QPushButton("L")
        self._s_hand_l_btn.setObjectName("MiniToggle")
        self._s_hand_l_btn.setCheckable(True)
        self._s_hand_l_btn.setFixedWidth(26)
        self._s_hand_l_btn.setCursor(CURSOR_POINTING)
        self._s_hand_l_btn.clicked.connect(
            lambda: self._emit_patch(self._patch_hand_pose({"mirror_left": True}), True)
        )
        self._s_hand_r_btn = QPushButton("R")
        self._s_hand_r_btn.setObjectName("MiniToggle")
        self._s_hand_r_btn.setCheckable(True)
        self._s_hand_r_btn.setFixedWidth(26)
        self._s_hand_r_btn.setCursor(CURSOR_POINTING)
        self._s_hand_r_btn.clicked.connect(
            lambda: self._emit_patch(self._patch_hand_pose({"mirror_left": False}), True)
        )
        self._s_hand_reset_btn = QPushButton("Reset")
        self._s_hand_reset_btn.setObjectName("MiniToggle")
        self._s_hand_reset_btn.setMinimumWidth(0)
        self._s_hand_reset_btn.setCursor(CURSOR_POINTING)
        self._s_hand_reset_btn.clicked.connect(self.hand_reset_requested.emit)
        sh_head.addWidget(self._s_hand_l_btn)
        sh_head.addWidget(self._s_hand_r_btn)
        sh_head.addWidget(self._s_hand_reset_btn)
        sh_lay.addLayout(sh_head)

        sh_pgrid = QGridLayout()
        sh_pgrid.setSpacing(4)
        self._s_hand_preset_btns: dict[str, QPushButton] = {}
        for idx, (pid, lbl) in enumerate(HAND_PRESETS):
            btn = QPushButton(lbl)
            btn.setObjectName("OptionButton")
            btn.setMinimumWidth(0)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, p=pid: self.hand_preset_requested.emit(p))
            self._s_hand_preset_btns[pid] = btn
            sh_pgrid.addWidget(btn, idx // 4, idx % 4)
        sh_lay.addLayout(sh_pgrid)

        self._s_h_curl = ScrubSlider("Curl", 0.0, 100.0, 1.0, 0.0, unit="%", decimals=0, highlight=True, simple_mode=True)
        self._s_h_spread = ScrubSlider("Spread", -100.0, 100.0, 1.0, 0.0, unit="%", decimals=0, simple_mode=True)
        self._s_h_opp = ScrubSlider("Thumb Opp.", 0.0, 100.0, 1.0, 0.0, unit="%", decimals=0, simple_mode=True)
        self._s_h_cup = ScrubSlider("Palm Cup", 0.0, 100.0, 1.0, 0.0, unit="%", decimals=0, simple_mode=True)
        self._s_h_wtilt = ScrubSlider("Wrist Tilt", -75.0, 75.0, 1.0, 0.0, unit="°", decimals=0, simple_mode=True)
        self._s_h_wturn = ScrubSlider("Wrist Turn", -30.0, 30.0, 1.0, 0.0, unit="°", decimals=0, simple_mode=True)
        self._wire_slider(self._s_h_curl, lambda v: self._patch_hand_pose({"curl": v * 0.01}))
        self._wire_slider(self._s_h_spread, lambda v: self._patch_hand_pose({"spread": v * 0.01}))
        self._wire_slider(self._s_h_opp, lambda v: self._patch_hand_pose({"thumb_opposition": v * 0.01}))
        self._wire_slider(self._s_h_cup, lambda v: self._patch_hand_pose({"palm_cup": v * 0.01}))
        self._wire_slider(self._s_h_wtilt, lambda v: self._patch_hand_pose({"wrist_tilt": v}))
        self._wire_slider(self._s_h_wturn, lambda v: self._patch_hand_pose({"wrist_turn": v}))
        for sl in (
            self._s_h_curl,
            self._s_h_spread,
            self._s_h_opp,
            self._s_h_cup,
            self._s_h_wtilt,
            self._s_h_wturn,
        ):
            sl.setMinimumWidth(0)
            sh_lay.addWidget(sl)
        self._s_hand_box.setVisible(False)
        lay.addWidget(self._s_hand_box)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Lighting Presets"))
        p_grid = QGridLayout()
        p_grid.setSpacing(4)
        self._s_preset_btns: dict[str, QPushButton] = {}
        for idx, p in enumerate(CLASSIC_PRESETS):
            btn = QPushButton(p["label"])
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, pid=p["id"]: self._apply_classic(pid))
            self._s_preset_btns[p["id"]] = btn
            p_grid.addWidget(btn, idx // 3, idx % 3)
        lay.addLayout(p_grid)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Key Light"))
        col_row = QHBoxLayout()
        col_row.setContentsMargins(0, 0, 0, 0)
        col_row.setSpacing(6)
        col_row.setAlignment(ALIGN_VCENTER)
        self._s_color_mode = AtelierSegmented((("kelvin", "Kelvin"), ("rgb", "RGB")), "kelvin", compact=True)
        self._s_color_mode.selection_changed.connect(lambda m: self._switch_light_color_mode(0, m))
        self._s_key_swatch = ColorSwatchButton("#FFF1E0", "Key Light Color")
        self._s_key_swatch.color_changed.connect(lambda hx: self._set_light_rgb_hex(0, hx))
        col_row.addWidget(self._s_color_mode, 1)
        col_row.addWidget(self._s_key_swatch)
        lay.addLayout(col_row)

        self._s_kelvin = ScrubSlider("Temperature", 1800, 12000, 50, 5500, unit="K", highlight=True, simple_mode=True)
        self._s_intensity = ScrubSlider("Intensity", 0, 300, 5, 140, unit="%", simple_mode=True)
        self._s_azimuth = ScrubSlider("Azimuth", -180, 180, 1, 45, unit="°", highlight=True, simple_mode=True)
        self._s_elevation = ScrubSlider("Elevation", -90, 90, 1, 42, unit="°", simple_mode=True)

        self._wire_scalar_slider(self._s_kelvin, FcParamId.KEY_KELVIN)
        self._wire_scalar_slider(self._s_intensity, FcParamId.KEY_INTENSITY, 1.0 / 50.0)
        self._wire_scalar_slider(self._s_azimuth, FcParamId.KEY_AZIMUTH_DEG)
        self._wire_scalar_slider(self._s_elevation, FcParamId.KEY_ELEVATION_DEG)

        for w in (self._s_kelvin, self._s_intensity, self._s_azimuth, self._s_elevation):
            lay.addWidget(w)

        self._s_warm_bounce = QCheckBox("Warm Key ↔ Cool Bounce")
        self._s_warm_bounce.toggled.connect(self._on_warm_bounce_toggled)
        self._s_gizmo_always = QCheckBox("Keep Gizmos Always Visible")
        self._s_gizmo_always.toggled.connect(lambda chk: self._emit_patch(self._patch_ui({"gizmos_auto_hide": not chk})))
        lay.addWidget(self._s_warm_bounce)
        lay.addWidget(self._s_gizmo_always)

        lay.addWidget(make_hairline())
        clay_head = QHBoxLayout()
        clay_head.addWidget(make_section_title("Clay & Value"), 1)
        self._s_planar = QPushButton("Planar")
        self._s_planar.setObjectName("MiniToggle")
        self._s_planar.setCheckable(True)
        self._s_planar.clicked.connect(lambda chk: self._emit_patch(self._patch_mat({"planar_shading": chk})))
        clay_head.addWidget(self._s_planar)
        lay.addLayout(clay_head)

        m_grid = QGridLayout()
        m_grid.setSpacing(4)
        self._s_mat_btns: dict[str, QPushButton] = {}
        for idx, mat in enumerate(SIMPLE_MATERIALS):
            btn = QPushButton(mat["short"] if len(SIMPLE_MATERIALS) > 4 else mat["label"])
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setMinimumWidth(0)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(
                lambda _c=False, mid=mat["id"]: self._select_material(mid, open_custom_picker=(mid == "custom"))
            )
            self._s_mat_btns[mat["id"]] = btn
            m_grid.addWidget(btn, idx // 3, idx % 3)
        lay.addLayout(m_grid)

        sw_row = QHBoxLayout()
        sw_row.setSpacing(5)
        self._s_albedo = ColorSwatchButton("#C4B9AD", "Material Albedo")
        self._s_albedo.color_changed.connect(lambda hx: self._emit_patch(self._patch_mat({"preset": "custom", "albedo_srgb": hx})))
        sw_row.addWidget(self._s_albedo, 1)
        self._s_clay_swatches: dict[str, QPushButton] = {}
        for hx in CLAY_SWATCHES:
            b = QPushButton()
            b.setFixedSize(24, 24)
            b.setCursor(CURSOR_POINTING)
            b.setToolTip(f"Use swatch {hx}")
            b.clicked.connect(lambda _c=False, col=hx: self._emit_patch(self._patch_mat({"albedo_srgb": col})))
            self._s_clay_swatches[hx] = b
            sw_row.addWidget(b)
        lay.addLayout(sw_row)

        self._s_custom_box = QWidget()
        c_lay = QVBoxLayout(self._s_custom_box)
        c_lay.setContentsMargins(0, 0, 0, 0)
        c_lay.setSpacing(6)
        self._s_rough = ScrubSlider("Roughness", 0.04, 1.0, 0.02, 0.55, decimals=2, simple_mode=True)
        self._s_metal = ScrubSlider("Metallic", 0.0, 1.0, 0.02, 0.0, decimals=2, simple_mode=True)
        self._wire_slider(self._s_rough, lambda v: self._patch_mat({"preset": "custom", "roughness": v}))
        self._wire_slider(self._s_metal, lambda v: self._patch_mat({"preset": "custom", "metallic": v}))
        c_lay.addWidget(self._s_rough)
        c_lay.addWidget(self._s_metal)
        self._s_custom_box.setVisible(False)
        lay.addWidget(self._s_custom_box)

        self._s_value_seg = AtelierSegmented(VALUE_MODES_SIMPLE, "off", compact=True)
        self._s_value_seg.selection_changed.connect(lambda vm: self._emit_patch(self._patch_vs({"value_mode": vm})))
        lay.addWidget(self._s_value_seg)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Guides"))
        self._s_loomis_chk = QCheckBox("3D Loomis")
        self._s_loomis_chk.toggled.connect(lambda chk: self._emit_patch(self._patch_guides({"loomis_guides_enabled": chk})))
        lay.addWidget(self._s_loomis_chk)

        self._s_loomis_hint = QLabel("Heads, Sphere & custom models")
        self._s_loomis_hint.setObjectName("MutedHint")
        self._s_loomis_hint.setWordWrap(True)
        self._s_loomis_hint.setVisible(False)
        lay.addWidget(self._s_loomis_hint)

        self._s_loomis_box = QWidget()
        sl_lay = QVBoxLayout(self._s_loomis_box)
        sl_lay.setContentsMargins(0, 0, 0, 0)
        sl_lay.setSpacing(5)
        self._s_loomis_off_y = ScrubSlider("Offset Y", -0.5, 0.5, 0.01, 0.0, decimals=2, simple_mode=True)
        self._s_loomis_scale = ScrubSlider("Scale", 0.5, 1.6, 0.02, 1.0, decimals=2, simple_mode=True)
        self._s_loomis_off_y.setMinimumWidth(0)
        self._s_loomis_scale.setMinimumWidth(0)
        self._wire_scalar_slider(self._s_loomis_off_y, FcParamId.LOOMIS_OFFSET_Y)
        self._wire_scalar_slider(self._s_loomis_scale, FcParamId.LOOMIS_SCALE)
        sl_lay.addWidget(self._s_loomis_off_y)
        sl_lay.addWidget(self._s_loomis_scale)
        self._s_loomis_box.setVisible(False)
        lay.addWidget(self._s_loomis_box)

        self._s_persp_seg = AtelierSegmented(PERSPECTIVE_GRID_MODES, "off", compact=True)
        self._s_persp_seg.selection_changed.connect(lambda m: self._emit_patch(self._patch_guides({"perspective_grid_mode": m})))
        lay.addWidget(self._s_persp_seg)

        self._s_grid_opacity = ScrubSlider("Grid Opacity", 0.0, 100.0, 1.0, 28.0, unit="%", decimals=0, simple_mode=True)
        self._s_grid_opacity.setMinimumWidth(0)
        self._wire_scalar_slider(self._s_grid_opacity, FcParamId.GRID_OPACITY, 0.01)
        self._s_grid_opacity.setVisible(False)
        lay.addWidget(self._s_grid_opacity)

        hint = QLabel("Switch to Adv for 4-Light Rig, Blocker, Rig Pose & Presets")
        hint.setObjectName("MutedHint")
        hint.setWordWrap(True)
        lay.addWidget(hint)
        lay.addStretch(1)

    # ------------------------------------------------------------------
    # Adv Tab 1: Light
    # ------------------------------------------------------------------
    def _build_light_tab(self) -> None:
        lay = self._tab_pages["lighting"]

        self._a_matcap_banner = QLabel("MatCap active — lights & terminator paused.")
        self._a_matcap_banner.setObjectName("MutedHint")
        self._a_matcap_banner.setWordWrap(True)
        self._a_matcap_banner.setVisible(False)
        lay.addWidget(self._a_matcap_banner)

        lay.addWidget(make_section_title("Classic Presets"))
        p_grid = QGridLayout()
        p_grid.setSpacing(4)
        self._a_preset_btns: dict[str, QPushButton] = {}
        for idx, p in enumerate(CLASSIC_PRESETS):
            btn = QPushButton(p["label"])
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setMinimumWidth(0)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, pid=p["id"]: self._apply_classic(pid))
            self._a_preset_btns[p["id"]] = btn
            p_grid.addWidget(btn, idx // 3, idx % 3)
        lay.addLayout(p_grid)

        self._a_warm_bounce = QCheckBox("Warm Key ↔ Cool Bounce")
        self._a_warm_bounce.toggled.connect(self._on_warm_bounce_toggled)
        lay.addWidget(self._a_warm_bounce)

        lay.addWidget(make_hairline())
        rig_head = QHBoxLayout()
        rig_head.addWidget(make_section_title("Multi-Light Rig"), 1)
        self._a_cap_tag = SemanticTag("1/4", "neutral")
        rig_head.addWidget(self._a_cap_tag)
        lay.addLayout(rig_head)

        self._a_light_list_host = QWidget()
        self._a_light_list_layout = QVBoxLayout(self._a_light_list_host)
        self._a_light_list_layout.setContentsMargins(0, 0, 0, 0)
        self._a_light_list_layout.setSpacing(4)
        lay.addWidget(self._a_light_list_host)

        self._a_btn_add_light = QPushButton("Add Light (1/4)")
        self._a_btn_add_light.setObjectName("SecondaryButton")
        self._a_btn_add_light.setCursor(CURSOR_POINTING)
        self._a_btn_add_light.clicked.connect(self._add_light)
        lay.addWidget(self._a_btn_add_light)

        lay.addWidget(make_hairline())
        sel_head = QHBoxLayout()
        sel_head.addWidget(make_section_title("Selected Light"), 1)
        self._a_kind_combo = QComboBox()
        self._a_kind_combo.setObjectName("StudioCombo")
        self._a_kind_combo.setFixedWidth(92)
        for k in LIGHT_KINDS:
            self._a_kind_combo.addItem(k.upper(), k)
        self._a_kind_combo.currentIndexChanged.connect(self._on_selected_kind_changed)
        sel_head.addWidget(self._a_kind_combo)
        lay.addLayout(sel_head)

        lcol_row = QHBoxLayout()
        lcol_row.setContentsMargins(0, 0, 0, 0)
        lcol_row.setSpacing(6)
        lcol_row.setAlignment(ALIGN_VCENTER)
        self._a_l_color_mode = AtelierSegmented((("kelvin", "Kelvin"), ("rgb", "RGB")), "kelvin", compact=True)
        self._a_l_color_mode.selection_changed.connect(lambda m: self._switch_selected_light_color_mode(m))
        self._a_l_swatch = ColorSwatchButton("#FFF1E0", "Selected Light Color")
        self._a_l_swatch.color_changed.connect(lambda hx: self._set_selected_light_rgb_hex(hx))
        lcol_row.addWidget(self._a_l_color_mode, 1)
        lcol_row.addWidget(self._a_l_swatch)
        lay.addLayout(lcol_row)

        self._a_l_kelvin = ScrubSlider("Temperature", 1800, 12000, 50, 5500, unit="K", highlight=True)
        self._a_l_intensity = ScrubSlider("Intensity", 0, 300, 5, 140, unit="%")
        self._a_l_softness = ScrubSlider("Softness", 5, 100, 1, 40, unit="%")
        self._a_l_azimuth = ScrubSlider("Azimuth", -180, 180, 1, 45, unit="°")
        self._a_l_elevation = ScrubSlider("Elevation", -90, 90, 1, 42, unit="°")

        self._wire_slider(self._a_l_kelvin, lambda v: self._patch_selected_light({"color_mode": "kelvin", "kelvin": int(round(v)), "tint_rgb": [1.0, 1.0, 1.0]}))
        self._wire_slider(self._a_l_intensity, lambda v: self._patch_selected_light({"intensity": v / 50.0}))
        self._wire_slider(self._a_l_softness, lambda v: self._patch_selected_light({"area_size": [(v / 100.0) * 3.0, (v / 100.0) * 3.0]}))
        self._wire_slider(self._a_l_azimuth, lambda v: self._patch_selected_light({"azimuth_deg": v}))
        self._wire_slider(self._a_l_elevation, lambda v: self._patch_selected_light({"elevation_deg": v}))

        for w in (self._a_l_kelvin, self._a_l_intensity, self._a_l_softness, self._a_l_azimuth, self._a_l_elevation):
            lay.addWidget(w)

        self._a_gizmo_always = QCheckBox("Keep Light Gizmos Always Visible")
        self._a_gizmo_always.toggled.connect(lambda chk: self._emit_patch(self._patch_ui({"gizmos_auto_hide": not chk})))
        self._a_gizmo_show = QCheckBox("Show Light Gizmos on Viewport")
        self._a_gizmo_show.toggled.connect(lambda chk: self._emit_patch(self._patch_ui({"gizmos_visible": chk})))
        lay.addWidget(self._a_gizmo_always)
        lay.addWidget(self._a_gizmo_show)

        # Gobo Projection (4-tile grid + custom PNG + conditional sliders)
        lay.addWidget(make_hairline())
        gobo_head = QHBoxLayout()
        gobo_head.setSpacing(4)
        gobo_head.addWidget(make_section_title("Gobo Projection"), 1)
        self._a_gobo_off_btn = QPushButton("Off")
        self._a_gobo_off_btn.setObjectName("MiniToggle")
        self._a_gobo_off_btn.setCheckable(True)
        self._a_gobo_off_btn.setCursor(CURSOR_POINTING)
        self._a_gobo_off_btn.clicked.connect(lambda: self._emit_patch(self._patch_lighting({"gobo_mode": "off"}), True))
        self._a_gobo_png_btn = QPushButton("PNG…")
        self._a_gobo_png_btn.setObjectName("MiniToggle")
        self._a_gobo_png_btn.setCursor(CURSOR_POINTING)
        self._a_gobo_png_btn.clicked.connect(self.gobo_png_import_requested.emit)
        self._a_gobo_clear_btn = QPushButton("×")
        self._a_gobo_clear_btn.setObjectName("MiniToggle")
        self._a_gobo_clear_btn.setFixedWidth(22)
        self._a_gobo_clear_btn.setCursor(CURSOR_POINTING)
        self._a_gobo_clear_btn.setVisible(False)
        self._a_gobo_clear_btn.clicked.connect(self.gobo_png_clear_requested.emit)
        gobo_head.addWidget(self._a_gobo_off_btn)
        gobo_head.addWidget(self._a_gobo_png_btn)
        gobo_head.addWidget(self._a_gobo_clear_btn)
        lay.addLayout(gobo_head)

        gobo_grid = QGridLayout()
        gobo_grid.setSpacing(4)
        self._a_gobo_btns: dict[str, QPushButton] = {}
        for idx, (gid, glabel) in enumerate(GOBO_MODES):
            btn = QPushButton(glabel[:5] if glabel == "Foliage" else glabel)
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setMinimumWidth(0)
            btn.setStyleSheet("padding: 3px 2px; font-size: 10.5px;")
            btn.setIcon(_gobo_tile_icon(gid, 16))
            btn.setIconSize(QSize(16, 16))
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(
                lambda _c=False, mode=gid: self._emit_patch(
                    self._patch_lighting({"gobo_mode": "off" if self._state.get("lighting", {}).get("gobo_mode") == mode else mode}),
                    True,
                )
            )
            self._a_gobo_btns[gid] = btn
            gobo_grid.addWidget(btn, 0, idx)
        lay.addLayout(gobo_grid)

        self._a_gobo_custom_lbl = QLabel("")
        self._a_gobo_custom_lbl.setObjectName("MutedHint")
        self._a_gobo_custom_lbl.setVisible(False)
        lay.addWidget(self._a_gobo_custom_lbl)

        self._a_gobo_sliders_box = QWidget()
        gobo_sl_lay = QVBoxLayout(self._a_gobo_sliders_box)
        gobo_sl_lay.setContentsMargins(0, 0, 0, 0)
        gobo_sl_lay.setSpacing(6)
        self._a_gobo_scale = ScrubSlider("Gobo Scale", 0.25, 4.0, 0.05, 1.0, decimals=2, unit="×")
        self._a_gobo_rot = ScrubSlider("Gobo Rotation", 0.0, 360.0, 1.0, 0.0, unit="°")
        self._a_gobo_soft = ScrubSlider("Gobo Softness", 0.0, 100.0, 1.0, 25.0, unit="%")
        self._wire_scalar_slider(self._a_gobo_scale, FcParamId.GOBO_SCALE)
        self._wire_scalar_slider(self._a_gobo_rot, FcParamId.GOBO_ROTATION_DEG)
        self._wire_scalar_slider(self._a_gobo_soft, FcParamId.GOBO_SOFTNESS, 0.01)
        for w in (self._a_gobo_scale, self._a_gobo_rot, self._a_gobo_soft):
            gobo_sl_lay.addWidget(w)
        self._a_gobo_sliders_box.setVisible(False)
        lay.addWidget(self._a_gobo_sliders_box)

        # Hemisphere Bounce
        lay.addWidget(make_hairline())
        hemi_head = QHBoxLayout()
        hemi_head.addWidget(make_section_title("Hemisphere Bounce"), 1)
        self._a_hemi_toggle = QPushButton("Off")
        self._a_hemi_toggle.setObjectName("MiniToggle")
        self._a_hemi_toggle.setCheckable(True)
        self._a_hemi_toggle.clicked.connect(lambda chk: self._emit_patch(self._patch_hemi({"enabled": chk})))
        hemi_head.addWidget(self._a_hemi_toggle)
        lay.addLayout(hemi_head)

        hemi_cols = QHBoxLayout()
        hemi_cols.setSpacing(6)
        self._a_hemi_sky = ColorSwatchButton("#BFD7FF", "Sky Bounce Color")
        self._a_hemi_sky.color_changed.connect(lambda hx: self._emit_patch(self._patch_hemi({"sky_hex": hx})))
        self._a_hemi_gnd = ColorSwatchButton("#4A3F35", "Ground Bounce Color")
        self._a_hemi_gnd.color_changed.connect(lambda hx: self._emit_patch(self._patch_hemi({"ground_hex": hx})))
        hemi_cols.addWidget(make_label("Sky"))
        hemi_cols.addWidget(self._a_hemi_sky, 1)
        hemi_cols.addWidget(make_label("Gnd"))
        hemi_cols.addWidget(self._a_hemi_gnd, 1)
        lay.addLayout(hemi_cols)

        self._a_hemi_int = ScrubSlider("Bounce Intensity", 0.0, 3.0, 0.05, 0.35, decimals=2)
        self._wire_scalar_slider(self._a_hemi_int, FcParamId.HEMI_INTENSITY)
        lay.addWidget(self._a_hemi_int)

        # Shadow Blocker & Study
        lay.addWidget(make_hairline())
        blk_head = QHBoxLayout()
        blk_head.addWidget(make_section_title("Shadow Blocker & Study"), 1)
        self._a_blk_toggle = QPushButton("Off")
        self._a_blk_toggle.setObjectName("MiniToggle")
        self._a_blk_toggle.setCheckable(True)
        self._a_blk_toggle.clicked.connect(lambda chk: self._emit_patch(self._patch_blocker({"enabled": chk})))
        blk_head.addWidget(self._a_blk_toggle)
        lay.addLayout(blk_head)

        self._a_blk_az = ScrubSlider("Blocker Azimuth", -180, 180, 1, -35, unit="°")
        self._a_blk_el = ScrubSlider("Blocker Elevation", -90, 90, 1, 25, unit="°")
        self._a_blk_sz = ScrubSlider("Blocker Size", 0.1, 3.0, 0.05, 0.55, decimals=2)
        self._wire_scalar_slider(self._a_blk_az, FcParamId.BLOCKER_AZIMUTH_DEG)
        self._wire_scalar_slider(self._a_blk_el, FcParamId.BLOCKER_ELEVATION_DEG)
        self._wire_scalar_slider(self._a_blk_sz, FcParamId.BLOCKER_SIZE)
        for w in (self._a_blk_az, self._a_blk_el, self._a_blk_sz):
            lay.addWidget(w)

        self._a_hdri_rot = ScrubSlider("HDRI Rotation", 0, 360, 1, 0, unit="°")
        self._a_hdri_int = ScrubSlider("HDRI Intensity", 0.0, 3.0, 0.05, 0.45, decimals=2)
        self._a_notan_bias = ScrubSlider("Notan Threshold Bias", -0.5, 0.5, 0.01, 0.0, decimals=2)
        self._a_squint_amt = ScrubSlider("Squint Amount", 0.0, 1.0, 0.02, 0.65, decimals=2)
        self._wire_scalar_slider(self._a_hdri_rot, FcParamId.HDRI_ROTATION_DEG)
        self._wire_scalar_slider(self._a_hdri_int, FcParamId.HDRI_INTENSITY)
        self._wire_scalar_slider(self._a_notan_bias, FcParamId.NOTAN_THRESHOLD_BIAS)
        self._wire_scalar_slider(self._a_squint_amt, FcParamId.SQUINT_AMOUNT)
        for w in (self._a_hdri_rot, self._a_hdri_int, self._a_notan_bias, self._a_squint_amt):
            lay.addWidget(w)

        term_row = QHBoxLayout()
        term_row.addWidget(make_label("Terminator Line"), 1)
        self._a_term_col = ColorSwatchButton("#3A748A", "Terminator Overlay Color")
        self._a_term_col.color_changed.connect(lambda hx: self._emit_patch(self._patch_vs({"terminator_color_hex": hx})))
        term_row.addWidget(self._a_term_col)
        lay.addLayout(term_row)

        # Studio HDRIs
        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Studio HDRIs"))
        h_grid = QGridLayout()
        h_grid.setSpacing(4)
        self._a_hdri_btns: dict[str, QPushButton] = {}
        for idx, (hid, label) in enumerate(HDRIS):
            btn = QPushButton(label)
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, h=hid: self._emit_patch(self._patch_hdri({"source": h})))
            self._a_hdri_btns[hid] = btn
            h_grid.addWidget(btn, idx // 2, idx % 2)
        lay.addLayout(h_grid)

        self._a_btn_import_hdr = QPushButton("Import .hdr")
        self._a_btn_import_hdr.setObjectName("OptionButton")
        self._a_btn_import_hdr.setCheckable(True)
        self._a_btn_import_hdr.setCursor(CURSOR_POINTING)
        self._a_btn_import_hdr.clicked.connect(self.import_hdri_requested.emit)
        lay.addWidget(self._a_btn_import_hdr)

        # Quick Accordions
        self._acc_clay = AtelierAccordion("Quick Clay & Planar", "Matte Clay")
        self._acc_planar = QCheckBox("Instant Planar Shading")
        self._acc_planar.toggled.connect(lambda chk: self._emit_patch(self._patch_mat({"planar_shading": chk})))
        self._acc_rough = ScrubSlider("Roughness", 0.04, 1.0, 0.02, 0.88, decimals=2)
        self._wire_slider(self._acc_rough, lambda v: self._patch_mat({"roughness": v}))
        self._acc_clay.body_layout().addWidget(self._acc_planar)
        self._acc_clay.body_layout().addWidget(self._acc_rough)
        lay.addWidget(self._acc_clay)

        self._acc_rig = AtelierAccordion("Head Rig Quick Trim", "85mm")
        self._acc_hyaw = ScrubSlider("Head Yaw", -65, 65, 1, 0, unit="°")
        self._acc_hpitch = ScrubSlider("Head Pitch", -45, 45, 1, 0, unit="°")
        self._wire_slider(self._acc_hyaw, lambda v: self._patch_head_pose({"yaw": v}))
        self._wire_slider(self._acc_hpitch, lambda v: self._patch_head_pose({"pitch": v}))
        self._acc_rig.body_layout().addWidget(self._acc_hyaw)
        self._acc_rig.body_layout().addWidget(self._acc_hpitch)
        lay.addWidget(self._acc_rig)
        lay.addStretch(1)

    # ------------------------------------------------------------------
    # Adv Tab 2: Models
    # ------------------------------------------------------------------
    def _build_models_tab(self) -> None:
        lay = self._tab_pages["assets"]

        head_row = QHBoxLayout()
        head_row.addWidget(make_section_title("Heads & Busts (5)"), 1)
        self._m_ground_toggle = QPushButton("Ground")
        self._m_ground_toggle.setObjectName("MiniToggle")
        self._m_ground_toggle.setCheckable(True)
        self._m_ground_toggle.clicked.connect(lambda chk: self._emit_patch(self._patch_asset({"ground_plane_enabled": chk})))
        head_row.addWidget(self._m_ground_toggle)
        lay.addLayout(head_row)

        self._m_head_btns: dict[str, QPushButton] = {}
        for aid, label in BUILTIN_HEAD_MODELS:
            btn = QPushButton(label)
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setMinimumWidth(0)
            btn.setCursor(CURSOR_POINTING)
            btn.setStyleSheet("text-align: left; padding-left: 10px;")
            btn.clicked.connect(lambda _c=False, a=aid: self.asset_selected.emit(a))
            self._m_head_btns[aid] = btn
            lay.addWidget(btn)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Hands & Anatomy (1)"))
        self._m_hand_btns: dict[str, QPushButton] = {}
        for aid, label in BUILTIN_HAND_MODELS:
            btn = QPushButton(label)
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setMinimumWidth(0)
            btn.setCursor(CURSOR_POINTING)
            btn.setStyleSheet("text-align: left; padding-left: 10px;")
            btn.clicked.connect(lambda _c=False, a=aid: self.asset_selected.emit(a))
            self._m_hand_btns[aid] = btn
            lay.addWidget(btn)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Primitives (6)"))
        prim_grid = QGridLayout()
        prim_grid.setSpacing(4)
        self._m_prim_btns: dict[str, QPushButton] = {}
        for idx, (aid, label) in enumerate(PRIMITIVE_MODELS):
            btn = QPushButton(label)
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, a=aid: self.asset_selected.emit(a))
            self._m_prim_btns[aid] = btn
            prim_grid.addWidget(btn, idx // 2, idx % 2)
        lay.addLayout(prim_grid)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Import & Auto-Optimize"))
        self._m_btn_import = QPushButton("Import .glb / .obj / .fbx")
        self._m_btn_import.setObjectName("PrimaryButton")
        self._m_btn_import.setCursor(CURSOR_POINTING)
        self._m_btn_import.clicked.connect(self.import_mesh_requested.emit)
        lay.addWidget(self._m_btn_import)

        hint = QLabel("Drag & drop .glb, .obj, .fbx, or .hdr onto the 3D viewport.")
        hint.setObjectName("MutedHint")
        hint.setWordWrap(True)
        lay.addWidget(hint)

        self._m_user_search = QLineEdit()
        self._m_user_search.setObjectName("TextInput")
        self._m_user_search.setPlaceholderText("Filter imported models…")
        self._m_user_search.setVisible(False)
        self._m_user_search.textChanged.connect(self._on_user_search_changed)
        lay.addWidget(self._m_user_search)

        self._m_user_host = QWidget()
        self._m_user_layout = QVBoxLayout(self._m_user_host)
        self._m_user_layout.setContentsMargins(0, 0, 0, 0)
        self._m_user_layout.setSpacing(4)
        lay.addWidget(self._m_user_host)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Model Turntable"))
        self._m_tt_yaw = ScrubSlider("Turntable Yaw", -180, 180, 1, 0, unit="°")
        self._m_tt_pitch = ScrubSlider("Turntable Pitch", -90, 90, 1, 0, unit="°")
        self._m_tt_roll = ScrubSlider("Turntable Roll", -180, 180, 1, 0, unit="°")
        self._wire_scalar_slider(self._m_tt_yaw, FcParamId.TURNTABLE_YAW_DEG)
        self._wire_scalar_slider(self._m_tt_pitch, FcParamId.TURNTABLE_PITCH_DEG)
        self._wire_scalar_slider(self._m_tt_roll, FcParamId.TURNTABLE_ROLL_DEG)
        for w in (self._m_tt_yaw, self._m_tt_pitch, self._m_tt_roll):
            lay.addWidget(w)

        btn_reset_tt = QPushButton("Reset Turntable")
        btn_reset_tt.setObjectName("SecondaryButton")
        btn_reset_tt.setCursor(CURSOR_POINTING)
        btn_reset_tt.clicked.connect(lambda: self._emit_patch(self._patch_turntable({"yaw": 0.0, "pitch": 0.0, "roll": 0.0})))
        lay.addWidget(btn_reset_tt)
        lay.addStretch(1)

    # ------------------------------------------------------------------
    # Adv Tab 3: Clay
    # ------------------------------------------------------------------
    def _build_clay_tab(self) -> None:
        lay = self._tab_pages["material"]

        head = QHBoxLayout()
        head.addWidget(make_section_title("Surface Shader"), 1)
        self._c_planar = QPushButton("Planar")
        self._c_planar.setObjectName("MiniToggle")
        self._c_planar.setCheckable(True)
        self._c_planar.clicked.connect(lambda chk: self._emit_patch(self._patch_mat({"planar_shading": chk})))
        head.addWidget(self._c_planar)
        lay.addLayout(head)

        m_grid = QGridLayout()
        m_grid.setSpacing(4)
        self._c_mat_btns: dict[str, QPushButton] = {}
        for idx, mat in enumerate(MATERIALS):
            btn = QPushButton(mat["label"])
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setMinimumWidth(0)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, mid=mat["id"]: self._select_material(mid))
            self._c_mat_btns[mat["id"]] = btn
            m_grid.addWidget(btn, idx // 2, idx % 2)
        lay.addLayout(m_grid)

        # Conditional Material Controls (Toon / Hair / Cloth / Ceramic / MatCap)
        self._c_toon_box = QWidget()
        toon_lay = QVBoxLayout(self._c_toon_box)
        toon_lay.setContentsMargins(0, 4, 0, 0)
        toon_lay.setSpacing(5)
        toon_steps_row = QHBoxLayout()
        toon_steps_row.setSpacing(3)
        toon_steps_row.addWidget(make_label("Steps"), 1)
        self._c_toon_step_btns: dict[int, QPushButton] = {}
        for step_n in (2, 3, 4, 5, 6):
            sb = QPushButton(str(step_n))
            sb.setObjectName("MiniToggle")
            sb.setCheckable(True)
            sb.setMinimumWidth(0)
            sb.setFixedWidth(26)
            sb.setCursor(CURSOR_POINTING)
            sb.clicked.connect(lambda _c=False, n=step_n: self._emit_patch(self._patch_mat({"toon_steps": n}), True))
            self._c_toon_step_btns[step_n] = sb
            toon_steps_row.addWidget(sb)
        toon_lay.addLayout(toon_steps_row)
        self._c_toon_hardness = ScrubSlider("Step Hardness", 0.0, 100.0, 1.0, 85.0, unit="%")
        self._wire_scalar_slider(self._c_toon_hardness, FcParamId.TOON_HARDNESS, 0.01)
        toon_lay.addWidget(self._c_toon_hardness)
        self._c_toon_box.setVisible(False)
        lay.addWidget(self._c_toon_box)

        self._c_hair_box = QWidget()
        hair_lay = QVBoxLayout(self._c_hair_box)
        hair_lay.setContentsMargins(0, 4, 0, 0)
        hair_lay.setSpacing(5)
        self._c_hair_aniso = ScrubSlider("Hair Anisotropy", 0.0, 100.0, 1.0, 72.0, unit="%")
        self._wire_scalar_slider(self._c_hair_aniso, FcParamId.HAIR_ANISOTROPY, 0.01)
        hair_lay.addWidget(self._c_hair_aniso)
        self._c_hair_box.setVisible(False)
        lay.addWidget(self._c_hair_box)

        self._c_cloth_box = QWidget()
        cloth_lay = QVBoxLayout(self._c_cloth_box)
        cloth_lay.setContentsMargins(0, 4, 0, 0)
        cloth_lay.setSpacing(5)
        self._c_cloth_sheen = ScrubSlider("Cloth Sheen", 0.0, 100.0, 1.0, 65.0, unit="%")
        self._wire_scalar_slider(self._c_cloth_sheen, FcParamId.CLOTH_SHEEN, 0.01)
        cloth_lay.addWidget(self._c_cloth_sheen)
        self._c_cloth_box.setVisible(False)
        lay.addWidget(self._c_cloth_box)

        self._c_ceramic_box = QWidget()
        cer_lay = QVBoxLayout(self._c_ceramic_box)
        cer_lay.setContentsMargins(0, 4, 0, 0)
        cer_lay.setSpacing(5)
        self._c_ceramic_coat = ScrubSlider("Ceramic Clearcoat", 0.0, 100.0, 1.0, 85.0, unit="%")
        self._wire_scalar_slider(self._c_ceramic_coat, FcParamId.CERAMIC_CLEARCOAT, 0.01)
        cer_lay.addWidget(self._c_ceramic_coat)
        self._c_ceramic_box.setVisible(False)
        lay.addWidget(self._c_ceramic_box)

        self._c_matcap_box = QWidget()
        mc_lay = QVBoxLayout(self._c_matcap_box)
        mc_lay.setContentsMargins(0, 4, 0, 0)
        mc_lay.setSpacing(5)
        mc_head = QHBoxLayout()
        mc_head.setSpacing(4)
        mc_head.addWidget(make_section_title("MatCap Sphere"), 1)
        self._c_matcap_png_btn = QPushButton("PNG…")
        self._c_matcap_png_btn.setObjectName("MiniToggle")
        self._c_matcap_png_btn.setCursor(CURSOR_POINTING)
        self._c_matcap_png_btn.clicked.connect(self.matcap_png_import_requested.emit)
        self._c_matcap_clear_btn = QPushButton("×")
        self._c_matcap_clear_btn.setObjectName("MiniToggle")
        self._c_matcap_clear_btn.setFixedWidth(22)
        self._c_matcap_clear_btn.setCursor(CURSOR_POINTING)
        self._c_matcap_clear_btn.setVisible(False)
        self._c_matcap_clear_btn.clicked.connect(self.matcap_png_clear_requested.emit)
        mc_head.addWidget(self._c_matcap_png_btn)
        mc_head.addWidget(self._c_matcap_clear_btn)
        mc_lay.addLayout(mc_head)

        mc_grid = QGridLayout()
        mc_grid.setSpacing(4)
        self._c_matcap_btns: dict[int, QPushButton] = {}
        for idx, (pid, plabel) in enumerate(MATCAP_PRESETS):
            btn = QPushButton(plabel[:6])
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setMinimumWidth(0)
            btn.setStyleSheet("padding: 3px 2px; font-size: 10px;")
            btn.setIcon(_matcap_sphere_icon(pid, 16))
            btn.setIconSize(QSize(16, 16))
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(
                lambda _c=False, mpid=pid: self._emit_patch(
                    self._patch_mat({"preset": "matcap", "matcap_preset_id": mpid, "matcap_asset_id": None}),
                    True,
                )
            )
            self._c_matcap_btns[pid] = btn
            mc_grid.addWidget(btn, 0, idx)
        mc_lay.addLayout(mc_grid)

        self._c_matcap_custom_lbl = QLabel("")
        self._c_matcap_custom_lbl.setObjectName("MutedHint")
        self._c_matcap_custom_lbl.setVisible(False)
        mc_lay.addWidget(self._c_matcap_custom_lbl)
        mc_note = QLabel("Baked lighting active — scene lights & terminator paused.")
        mc_note.setObjectName("MutedHint")
        mc_note.setWordWrap(True)
        mc_lay.addWidget(mc_note)
        self._c_matcap_box.setVisible(False)
        lay.addWidget(self._c_matcap_box)

        lay.addWidget(make_hairline())
        sh_row = QHBoxLayout()
        sh_row.setSpacing(6)
        sh_row.addWidget(make_section_title("Shadow Analysis"), 1)
        self._c_form_cast_btn = QPushButton("Form vs Cast")
        self._c_form_cast_btn.setObjectName("MiniToggle")
        self._c_form_cast_btn.setCheckable(True)
        self._c_form_cast_btn.setCursor(CURSOR_POINTING)
        self._c_form_cast_btn.clicked.connect(
            lambda chk: self._emit_patch(self._patch_vs({"form_vs_cast_shadow_mode": chk}), True)
        )
        sh_row.addWidget(self._c_form_cast_btn)
        lay.addLayout(sh_row)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Albedo & Subsurface"))
        sw_row = QHBoxLayout()
        sw_row.setSpacing(5)
        self._c_albedo = ColorSwatchButton("#C4B9AD", "Material Albedo Color")
        self._c_albedo.color_changed.connect(lambda hx: self._emit_patch(self._patch_mat({"albedo_srgb": hx})))
        sw_row.addWidget(self._c_albedo, 1)
        self._c_clay_swatches: dict[str, QPushButton] = {}
        for hx in CLAY_SWATCHES:
            b = QPushButton()
            b.setFixedSize(24, 24)
            b.setCursor(CURSOR_POINTING)
            b.setToolTip(f"Use swatch {hx}")
            b.clicked.connect(lambda _c=False, col=hx: self._emit_patch(self._patch_mat({"albedo_srgb": col})))
            self._c_clay_swatches[hx] = b
            sw_row.addWidget(b)
        lay.addLayout(sw_row)

        sss_row = QHBoxLayout()
        sss_row.addWidget(make_label("SSS Scatter Tint"), 1)
        self._c_sss_hex = ColorSwatchButton("#E03D24", "Skin SSS Scatter Tint")
        self._c_sss_hex.color_changed.connect(lambda hx: self._emit_patch(self._patch_mat({"sss_scatter_hex": hx})))
        sss_row.addWidget(self._c_sss_hex)
        lay.addLayout(sss_row)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("PBR & Skin Parameters"))
        self._c_rough = ScrubSlider("Roughness", 0.04, 1.0, 0.02, 0.88, decimals=2)
        self._c_metal = ScrubSlider("Metallic", 0.0, 1.0, 0.02, 0.0, decimals=2)
        self._c_sss = ScrubSlider("Skin SSS Weight", 0.0, 1.0, 0.02, 0.0, decimals=2)
        self._c_fresnel = ScrubSlider("Fresnel Rim", 0.0, 1.0, 0.02, 0.0, decimals=2)
        self._wire_scalar_slider(self._c_rough, FcParamId.MATERIAL_ROUGHNESS)
        self._wire_slider(self._c_metal, lambda v: self._patch_mat({"metallic": v}))
        self._wire_scalar_slider(self._c_sss, FcParamId.MATERIAL_SSS_WEIGHT)
        self._wire_scalar_slider(self._c_fresnel, FcParamId.MATERIAL_FRESNEL_RIM)
        for w in (self._c_rough, self._c_metal, self._c_sss, self._c_fresnel):
            lay.addWidget(w)
        lay.addStretch(1)

    # ------------------------------------------------------------------
    # Adv Tab 4: Rig
    # ------------------------------------------------------------------
    def _build_rig_tab(self) -> None:
        lay = self._tab_pages["rig"]

        cam_head = QHBoxLayout()
        cam_head.addWidget(make_section_title("Camera Slots (1–3)"), 1)
        self._r_flip_h = QPushButton("Flip H")
        self._r_flip_h.setObjectName("MiniToggle")
        self._r_flip_h.setCheckable(True)
        self._r_flip_h.clicked.connect(lambda chk: self._emit_patch(self._patch_cam({"flip_h": chk})))
        self._r_lock = QPushButton("Lock")
        self._r_lock.setObjectName("MiniToggle")
        self._r_lock.setCheckable(True)
        self._r_lock.clicked.connect(lambda chk: self._emit_patch(self._patch_cam({"locked": chk})))
        cam_head.addWidget(self._r_flip_h)
        cam_head.addWidget(self._r_lock)
        lay.addLayout(cam_head)

        slot_grid = QGridLayout()
        slot_grid.setSpacing(4)
        self._r_slot_loads: list[QPushButton] = []
        for idx in range(3):
            b_load = QPushButton(f"Cam {idx + 1}")
            b_load.setObjectName("OptionButton")
            b_load.setCursor(CURSOR_POINTING)
            b_load.clicked.connect(lambda _c=False, s=idx: self.camera_slot_recall_requested.emit(s))
            b_save = QPushButton("Save")
            b_save.setObjectName("SecondaryButton")
            b_save.setCursor(CURSOR_POINTING)
            b_save.setFixedHeight(22)
            b_save.setStyleSheet("min-height: 22px; font-size: 11px; padding: 1px 4px;")
            b_save.clicked.connect(lambda _c=False, s=idx: self.camera_slot_save_requested.emit(s))
            self._r_slot_loads.append(b_load)
            slot_grid.addWidget(b_load, 0, idx)
            slot_grid.addWidget(b_save, 1, idx)
        lay.addLayout(slot_grid)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Portrait Lens & Projection"))
        self._r_proj = AtelierSegmented((("perspective", "Perspective"), ("ortho", "Orthographic")), "perspective", compact=True)
        self._r_proj.selection_changed.connect(lambda p: self._emit_patch(self._patch_cam({"projection": p})))
        lay.addWidget(self._r_proj)

        lens_row = QHBoxLayout()
        lens_row.setSpacing(4)
        self._r_lens_btns: dict[int, QPushButton] = {}
        for mm in LENSES:
            btn = QPushButton(f"{mm}mm")
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setCursor(CURSOR_POINTING)
            btn.setStyleSheet("padding: 2px 3px; font-size: 11px;")
            btn.clicked.connect(lambda _c=False, m=mm: self._emit_patch(self._patch_cam({"focal_length_mm": m})))
            self._r_lens_btns[mm] = btn
            lens_row.addWidget(btn, 1)
        lay.addLayout(lens_row)

        self._r_ev = ScrubSlider("Exposure EV", -3.0, 3.0, 0.1, 0.0, unit=" EV", decimals=1)
        self._r_dist = ScrubSlider("Camera Distance", 1.5, 18.0, 0.1, 3.2, unit="m", decimals=1)
        self._wire_scalar_slider(self._r_ev, FcParamId.EXPOSURE_EV)
        self._wire_slider(self._r_dist, lambda v: self._patch_cam({"distance": v}))
        lay.addWidget(self._r_ev)
        lay.addWidget(self._r_dist)

        lay.addWidget(make_hairline())
        self._r_head_box = QWidget()
        rh_lay = QVBoxLayout(self._r_head_box)
        rh_lay.setContentsMargins(0, 0, 0, 0)
        rh_lay.setSpacing(6)
        rh_lay.addWidget(make_section_title("Head Rig Pose"))
        self._r_hyaw = ScrubSlider("Head Yaw", -75, 75, 1, 0, unit="°")
        self._r_hpitch = ScrubSlider("Head Pitch", -50, 50, 1, 0, unit="°")
        self._r_hroll = ScrubSlider("Head Roll", -45, 45, 1, 0, unit="°")
        self._wire_slider(self._r_hyaw, lambda v: self._patch_head_pose({"yaw": v}))
        self._wire_slider(self._r_hpitch, lambda v: self._patch_head_pose({"pitch": v}))
        self._wire_slider(self._r_hroll, lambda v: self._patch_head_pose({"roll": v}))
        for w in (self._r_hyaw, self._r_hpitch, self._r_hroll):
            w.setMinimumWidth(0)
            rh_lay.addWidget(w)

        btn_reset_pose = QPushButton("Reset Head Pose")
        btn_reset_pose.setObjectName("SecondaryButton")
        btn_reset_pose.setMinimumWidth(0)
        btn_reset_pose.setCursor(CURSOR_POINTING)
        btn_reset_pose.clicked.connect(lambda: self._emit_patch(self._patch_head_pose({"yaw": 0.0, "pitch": 0.0, "roll": 0.0})))
        rh_lay.addWidget(btn_reset_pose)
        lay.addWidget(self._r_head_box)

        # Conditional Hand Rig Section (320px Krita parity)
        self._r_hand_box = QWidget()
        hr_lay = QVBoxLayout(self._r_hand_box)
        hr_lay.setContentsMargins(0, 0, 0, 0)
        hr_lay.setSpacing(6)

        hr_head = QHBoxLayout()
        hr_head.setSpacing(4)
        hr_head.addWidget(make_section_title("Hand Rig"), 1)
        self._r_hand_l_btn = QPushButton("L")
        self._r_hand_l_btn.setObjectName("MiniToggle")
        self._r_hand_l_btn.setCheckable(True)
        self._r_hand_l_btn.setFixedWidth(26)
        self._r_hand_l_btn.setCursor(CURSOR_POINTING)
        self._r_hand_l_btn.clicked.connect(
            lambda: self._emit_patch(self._patch_hand_pose({"mirror_left": True}), True)
        )
        self._r_hand_r_btn = QPushButton("R")
        self._r_hand_r_btn.setObjectName("MiniToggle")
        self._r_hand_r_btn.setCheckable(True)
        self._r_hand_r_btn.setFixedWidth(26)
        self._r_hand_r_btn.setCursor(CURSOR_POINTING)
        self._r_hand_r_btn.clicked.connect(
            lambda: self._emit_patch(self._patch_hand_pose({"mirror_left": False}), True)
        )
        self._r_hand_reset_btn = QPushButton("Reset Pose")
        self._r_hand_reset_btn.setObjectName("MiniToggle")
        self._r_hand_reset_btn.setMinimumWidth(0)
        self._r_hand_reset_btn.setCursor(CURSOR_POINTING)
        self._r_hand_reset_btn.clicked.connect(self.hand_reset_requested.emit)
        hr_head.addWidget(self._r_hand_l_btn)
        hr_head.addWidget(self._r_hand_r_btn)
        hr_head.addWidget(self._r_hand_reset_btn)
        hr_lay.addLayout(hr_head)

        hr_pgrid = QGridLayout()
        hr_pgrid.setSpacing(4)
        self._r_hand_preset_btns: dict[str, QPushButton] = {}
        for idx, (pid, lbl) in enumerate(HAND_PRESETS):
            btn = QPushButton(lbl)
            btn.setObjectName("OptionButton")
            btn.setMinimumWidth(0)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, p=pid: self.hand_preset_requested.emit(p))
            self._r_hand_preset_btns[pid] = btn
            hr_pgrid.addWidget(btn, idx // 4, idx % 4)
        hr_lay.addLayout(hr_pgrid)

        self._r_h_curl = ScrubSlider("Curl", 0.0, 100.0, 1.0, 0.0, unit="%", decimals=0, highlight=True)
        self._r_h_spread = ScrubSlider("Spread", -100.0, 100.0, 1.0, 0.0, unit="%", decimals=0)
        self._r_h_opp = ScrubSlider("Thumb Opp.", 0.0, 100.0, 1.0, 0.0, unit="%", decimals=0)
        self._r_h_cup = ScrubSlider("Palm Cup", 0.0, 100.0, 1.0, 0.0, unit="%", decimals=0)
        self._r_h_wtilt = ScrubSlider("Wrist Tilt", -75.0, 75.0, 1.0, 0.0, unit="°", decimals=0)
        self._r_h_wturn = ScrubSlider("Wrist Turn", -30.0, 30.0, 1.0, 0.0, unit="°", decimals=0)
        self._wire_slider(self._r_h_curl, lambda v: self._patch_hand_pose({"curl": v * 0.01}))
        self._wire_slider(self._r_h_spread, lambda v: self._patch_hand_pose({"spread": v * 0.01}))
        self._wire_slider(self._r_h_opp, lambda v: self._patch_hand_pose({"thumb_opposition": v * 0.01}))
        self._wire_slider(self._r_h_cup, lambda v: self._patch_hand_pose({"palm_cup": v * 0.01}))
        self._wire_slider(self._r_h_wtilt, lambda v: self._patch_hand_pose({"wrist_tilt": v}))
        self._wire_slider(self._r_h_wturn, lambda v: self._patch_hand_pose({"wrist_turn": v}))
        for sl in (
            self._r_h_curl,
            self._r_h_spread,
            self._r_h_opp,
            self._r_h_cup,
            self._r_h_wtilt,
            self._r_h_wturn,
        ):
            sl.setMinimumWidth(0)
            hr_lay.addWidget(sl)

        hr_lay.addWidget(make_hairline())
        hr_lay.addWidget(make_section_title("Finger & Wrist"))
        part_grid = QGridLayout()
        part_grid.setSpacing(4)
        self._r_part_btns: dict[str | int, QPushButton] = {}
        part_specs: tuple[tuple[str | int, str], ...] = (
            (0, "Thumb"),
            (1, "Index"),
            (2, "Middle"),
            (3, "Ring"),
            (4, "Pinky"),
            ("wrist", "Wrist"),
        )
        for idx, (pkey, plbl) in enumerate(part_specs):
            btn = QPushButton(plbl)
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setMinimumWidth(0)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, k=pkey: self._select_hand_part(k))
            self._r_part_btns[pkey] = btn
            part_grid.addWidget(btn, idx // 3, idx % 3)
        hr_lay.addLayout(part_grid)

        self._r_finger_sliders_box = QWidget()
        fsl_lay = QVBoxLayout(self._r_finger_sliders_box)
        fsl_lay.setContentsMargins(0, 0, 0, 0)
        fsl_lay.setSpacing(5)
        self._r_f_curl = ScrubSlider("Finger Curl", 0.0, 100.0, 1.0, 0.0, unit="%", decimals=0, highlight=True)
        self._r_f_splay = ScrubSlider("Splay", -20.0, 20.0, 1.0, 0.0, unit="°", decimals=0)
        self._r_f_twist = ScrubSlider("Twist", -20.0, 20.0, 1.0, 0.0, unit="°", decimals=0)
        self._wire_slider(self._r_f_curl, lambda v: self._patch_active_finger({"curl": v * 0.01}))
        self._wire_slider(self._r_f_splay, lambda v: self._patch_active_finger({"splay": v}))
        self._wire_slider(self._r_f_twist, lambda v: self._patch_active_finger({"twist": v}))
        for sl in (self._r_f_curl, self._r_f_splay, self._r_f_twist):
            sl.setMinimumWidth(0)
            fsl_lay.addWidget(sl)
        hr_lay.addWidget(self._r_finger_sliders_box)

        self._r_wrist_roll = ScrubSlider("Wrist Roll", -90.0, 90.0, 1.0, 0.0, unit="°", decimals=0)
        self._r_wrist_roll.setMinimumWidth(0)
        self._wire_slider(self._r_wrist_roll, lambda v: self._patch_hand_pose({"wrist_roll": v}))
        self._r_wrist_roll.setVisible(False)
        hr_lay.addWidget(self._r_wrist_roll)

        hr_lay.addWidget(make_hairline())
        hr_lay.addWidget(make_section_title("Holding Prop"))
        prop_row = QHBoxLayout()
        prop_row.setSpacing(4)
        self._r_prop_btns: dict[str, QPushButton] = {}
        prop_items = [("none", "None")] + [(p["id"], p["label"]) for p in PROP_MODELS]
        for pid, plbl in prop_items:
            btn = QPushButton(plbl)
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setMinimumWidth(0)
            btn.setCursor(CURSOR_POINTING)
            btn.clicked.connect(lambda _c=False, p=pid: self.holding_prop_requested.emit(p))
            self._r_prop_btns[pid] = btn
            prop_row.addWidget(btn, 1)
        hr_lay.addLayout(prop_row)

        hr_lay.addWidget(make_hairline())
        hr_lay.addWidget(make_section_title("Custom Poses"))
        psave_row = QHBoxLayout()
        psave_row.setSpacing(4)
        self._r_pose_name_edit = QLineEdit()
        self._r_pose_name_edit.setObjectName("TextInput")
        self._r_pose_name_edit.setPlaceholderText("Pose name")
        self._r_btn_save_pose = QPushButton("Save")
        self._r_btn_save_pose.setObjectName("PrimaryButton")
        self._r_btn_save_pose.setMinimumWidth(0)
        self._r_btn_save_pose.setCursor(CURSOR_POINTING)
        self._r_btn_save_pose.clicked.connect(self._on_save_custom_hand_pose)
        psave_row.addWidget(self._r_pose_name_edit, 1)
        psave_row.addWidget(self._r_btn_save_pose)
        hr_lay.addLayout(psave_row)

        self._r_pose_search = QLineEdit()
        self._r_pose_search.setObjectName("TextInput")
        self._r_pose_search.setPlaceholderText("Filter custom poses…")
        self._r_pose_search.setVisible(False)
        self._r_pose_search.textChanged.connect(self._on_pose_search_changed)
        hr_lay.addWidget(self._r_pose_search)

        self._r_pose_list_host = QWidget()
        self._r_pose_list_layout = QVBoxLayout(self._r_pose_list_host)
        self._r_pose_list_layout.setContentsMargins(0, 0, 0, 0)
        self._r_pose_list_layout.setSpacing(4)
        hr_lay.addWidget(self._r_pose_list_host)

        self._r_hand_box.setVisible(False)
        lay.addWidget(self._r_hand_box)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Guides (Loomis / Grid)"))
        self._r_loomis_chk = QCheckBox("3D Loomis")
        self._r_loomis_chk.toggled.connect(lambda chk: self._emit_patch(self._patch_guides({"loomis_guides_enabled": chk})))
        lay.addWidget(self._r_loomis_chk)

        self._r_loomis_hint = QLabel("Heads, Sphere & custom models")
        self._r_loomis_hint.setObjectName("MutedHint")
        self._r_loomis_hint.setWordWrap(True)
        self._r_loomis_hint.setVisible(False)
        lay.addWidget(self._r_loomis_hint)

        self._r_loomis_box = QWidget()
        rl_lay = QVBoxLayout(self._r_loomis_box)
        rl_lay.setContentsMargins(0, 0, 0, 0)
        rl_lay.setSpacing(5)
        self._r_loomis_off_y = ScrubSlider("Offset Y", -0.5, 0.5, 0.01, 0.0, decimals=2)
        self._r_loomis_scale = ScrubSlider("Scale", 0.5, 1.6, 0.02, 1.0, decimals=2)
        self._r_loomis_off_y.setMinimumWidth(0)
        self._r_loomis_scale.setMinimumWidth(0)
        self._wire_scalar_slider(self._r_loomis_off_y, FcParamId.LOOMIS_OFFSET_Y)
        self._wire_scalar_slider(self._r_loomis_scale, FcParamId.LOOMIS_SCALE)
        rl_lay.addWidget(self._r_loomis_off_y)
        rl_lay.addWidget(self._r_loomis_scale)
        self._r_loomis_box.setVisible(False)
        lay.addWidget(self._r_loomis_box)

        self._r_persp_seg = AtelierSegmented(PERSPECTIVE_GRID_MODES, "off", compact=True)
        self._r_persp_seg.selection_changed.connect(lambda m: self._emit_patch(self._patch_guides({"perspective_grid_mode": m})))
        lay.addWidget(self._r_persp_seg)

        self._r_grid_opacity = ScrubSlider("Grid Opacity", 0.0, 100.0, 1.0, 28.0, unit="%", decimals=0)
        self._r_grid_opacity.setMinimumWidth(0)
        self._wire_scalar_slider(self._r_grid_opacity, FcParamId.GRID_OPACITY, 0.01)
        self._r_grid_opacity.setVisible(False)
        lay.addWidget(self._r_grid_opacity)

        lay.addStretch(1)

    # ------------------------------------------------------------------
    # Adv Tab 5: Presets
    # ------------------------------------------------------------------
    def _build_presets_tab(self) -> None:
        lay = self._tab_pages["presets"]

        lay.addWidget(make_section_title("Krita & PNG Reference Bridge"))
        png_grid = QGridLayout()
        png_grid.setSpacing(4)
        self._p_btn_paste = QPushButton("Paste Ref")
        self._p_btn_paste.setObjectName("PrimaryButton")
        self._p_btn_paste.clicked.connect(lambda: self.snapshot_requested.emit("paste"))
        self._p_btn_stamp = QPushButton("Stamp Layer")
        self._p_btn_stamp.setObjectName("SecondaryButton")
        self._p_btn_stamp.clicked.connect(lambda: self.snapshot_requested.emit("stamp"))
        self._p_btn_copy = QPushButton("Copy PNG")
        self._p_btn_copy.setObjectName("SecondaryButton")
        self._p_btn_copy.clicked.connect(lambda: self.snapshot_requested.emit("copy"))
        self._p_btn_save_png = QPushButton("Save PNG")
        self._p_btn_save_png.setObjectName("SecondaryButton")
        self._p_btn_save_png.clicked.connect(lambda: self.snapshot_requested.emit("save"))
        for idx, btn in enumerate((self._p_btn_paste, self._p_btn_stamp, self._p_btn_copy, self._p_btn_save_png)):
            btn.setCursor(CURSOR_POINTING)
            btn.setMinimumWidth(0)
            png_grid.addWidget(btn, idx // 2, idx % 2)
        lay.addLayout(png_grid)

        sheet_row = QHBoxLayout()
        sheet_row.setSpacing(4)
        self._p_btn_copy_sheet = QPushButton("Copy Sheet")
        self._p_btn_copy_sheet.setObjectName("SecondaryButton")
        self._p_btn_copy_sheet.setMinimumWidth(0)
        self._p_btn_copy_sheet.clicked.connect(lambda: self.snapshot_requested.emit("contact_copy"))
        self._p_btn_save_sheet = QPushButton("Save Sheet")
        self._p_btn_save_sheet.setObjectName("SecondaryButton")
        self._p_btn_save_sheet.setMinimumWidth(0)
        self._p_btn_save_sheet.clicked.connect(lambda: self.snapshot_requested.emit("contact_save"))
        for btn in (self._p_btn_copy_sheet, self._p_btn_save_sheet):
            btn.setCursor(CURSOR_POINTING)
            sheet_row.addWidget(btn, 1)
        lay.addLayout(sheet_row)

        self._p_btn_load_card = QPushButton("Load PNG Card")
        self._p_btn_load_card.setObjectName("SecondaryButton")
        self._p_btn_load_card.setMinimumWidth(0)
        self._p_btn_load_card.setCursor(CURSOR_POINTING)
        self._p_btn_load_card.clicked.connect(self.png_card_load_requested.emit)
        lay.addWidget(self._p_btn_load_card)

        lay.addWidget(make_hairline())
        lay.addWidget(make_section_title("Shared Preset Library"))
        save_row = QHBoxLayout()
        save_row.setSpacing(4)
        self._p_name_edit = QLineEdit("Portrait Study")
        self._p_name_edit.setObjectName("TextInput")
        self._p_name_edit.setPlaceholderText("Preset name")
        self._p_btn_save = QPushButton("Save")
        self._p_btn_save.setObjectName("PrimaryButton")
        self._p_btn_save.setCursor(CURSOR_POINTING)
        self._p_btn_save.clicked.connect(self._on_save_preset)
        save_row.addWidget(self._p_name_edit, 1)
        save_row.addWidget(self._p_btn_save)
        lay.addLayout(save_row)

        io_row = QHBoxLayout()
        io_row.setSpacing(4)
        self._p_btn_imp = QPushButton("Import .json")
        self._p_btn_imp.setObjectName("SecondaryButton")
        self._p_btn_imp.setCursor(CURSOR_POINTING)
        self._p_btn_imp.clicked.connect(self.preset_import_json_requested.emit)
        self._p_btn_exp = QPushButton("Export .json")
        self._p_btn_exp.setObjectName("SecondaryButton")
        self._p_btn_exp.setCursor(CURSOR_POINTING)
        self._p_btn_exp.clicked.connect(self.preset_export_json_requested.emit)
        io_row.addWidget(self._p_btn_imp, 1)
        io_row.addWidget(self._p_btn_exp, 1)
        lay.addLayout(io_row)

        sync_row = QHBoxLayout()
        self._p_live_sync = QCheckBox("Atelier Bridge (PC Sync)")
        self._p_live_sync.toggled.connect(lambda chk: self._emit_patch(self._patch_sync_meta({"live_sync_enabled": chk}), False))
        self._p_sync_tag = SemanticTag("OFF", "neutral")
        sync_row.addWidget(self._p_live_sync, 1)
        sync_row.addWidget(self._p_sync_tag)
        lay.addLayout(sync_row)

        lay.addWidget(make_hairline())
        self._p_list_title = make_section_title("Saved Presets (0)")
        lay.addWidget(self._p_list_title)
        self._p_search = QLineEdit()
        self._p_search.setObjectName("TextInput")
        self._p_search.setPlaceholderText("Filter saved presets…")
        self._p_search.setVisible(False)
        self._p_search.textChanged.connect(self._on_preset_search_changed)
        lay.addWidget(self._p_search)
        self._p_list_host = QWidget()
        self._p_list_layout = QVBoxLayout(self._p_list_host)
        self._p_list_layout.setContentsMargins(0, 0, 0, 0)
        self._p_list_layout.setSpacing(4)
        lay.addWidget(self._p_list_host)
        lay.addStretch(1)

    # ------------------------------------------------------------------
    # State Patch Helpers
    # ------------------------------------------------------------------
    @staticmethod
    def _patch_ui(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("ui", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_asset(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("asset", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_turntable(patch: dict[str, float]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("asset", {}).setdefault("turntable_deg", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_head_pose(patch: dict[str, float]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("asset", {}).setdefault("rig_pose_deg", {}).setdefault("head", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_hand_pose(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            hp = s.setdefault("asset", {}).setdefault("hand_pose", {})
            hp.update(patch)
            return s
        return _fn

    def _patch_active_finger(self, patch: dict[str, float]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        part = self._selected_hand_part

        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            if isinstance(part, int) and 0 <= part < 5:
                fingers = s.setdefault("asset", {}).setdefault("hand_pose", {}).setdefault("fingers", [{}, {}, {}, {}, {}])
                while len(fingers) < 5:
                    fingers.append({"curl": 0.0, "splay": 0.0, "twist": 0.0, "mcp_deg": 0.0, "pip_deg": 0.0, "dip_deg": 0.0, "pinned": False})
                fingers[part].update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_cam(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("camera", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_lighting(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("lighting", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_hemi(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("lighting", {}).setdefault("hemisphere", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_blocker(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("lighting", {}).setdefault("shadow_blocker", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_hdri(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("lighting", {}).setdefault("hdri", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_mat(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("material", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_vs(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("value_study", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_guides(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("guides", {}).update(patch)
            return s
        return _fn

    @staticmethod
    def _patch_sync_meta(patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("sync_meta", {}).update(patch)
            return s
        return _fn

    def _patch_light(self, index: int, patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            lights = s.setdefault("lighting", {}).setdefault("lights", [])
            if 0 <= index < len(lights):
                lights[index].update(patch)
                s["lighting"]["active_preset_id"] = None
                sync_warm_key_cool_bounce(s)
            return s
        return _fn

    def _patch_selected_light(self, patch: dict[str, Any]) -> Callable[[dict[str, Any]], dict[str, Any]]:
        target_id = self._selected_light_id

        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            lights = s.setdefault("lighting", {}).setdefault("lights", [])
            for light in lights:
                if light.get("id") == target_id:
                    light.update(patch)
                    s["lighting"]["active_preset_id"] = None
                    sync_warm_key_cool_bounce(s)
                    return s
            if lights:
                lights[0].update(patch)
                s["lighting"]["active_preset_id"] = None
                sync_warm_key_cool_bounce(s)
            return s
        return _fn

    def _on_warm_bounce_toggled(self, checked: bool) -> None:
        if self._syncing:
            return

        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("lighting", {})["warm_key_cool_bounce_lock"] = bool(checked)
            sync_warm_key_cool_bounce(s)
            return s

        self._emit_patch(_fn, True)

    def _on_user_search_changed(self, text: str) -> None:
        self._user_search_text = text
        self._rebuild_user_models(self._user_models, str(self._state.get("asset", {}).get("asset_id", "proc_sphere")))

    def _on_preset_search_changed(self, text: str) -> None:
        self._preset_search_text = text
        self._rebuild_presets_list(self._presets)

    def _apply_classic(self, preset_id: str) -> None:
        spec = next((p for p in CLASSIC_PRESETS if p["id"] == preset_id), None)
        if spec is None:
            return

        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            s.setdefault("lighting", {})["active_preset_id"] = preset_id
            lights = s["lighting"].setdefault("lights", [])
            if lights:
                lights[0].update({
                    "azimuth_deg": spec["azimuth_deg"],
                    "elevation_deg": spec["elevation_deg"],
                    "intensity": spec["intensity"],
                    "kelvin": spec["kelvin"],
                    "color_mode": "kelvin",
                    "tint_rgb": [1.0, 1.0, 1.0],
                })
            sync_warm_key_cool_bounce(s)
            return s

        self._emit_patch(_fn, True)

    def _select_material(self, preset_id: str, *, open_custom_picker: bool = False) -> None:
        spec = next((m for m in MATERIALS if m["id"] == preset_id), None)
        if spec is None:
            return
        self._emit_patch(
            self._patch_mat({
                "preset": preset_id,
                "roughness": spec["roughness"],
                "metallic": spec["metallic"],
                "sss_weight": spec["sss_weight"],
                "fresnel_rim_weight": spec["fresnel_rim_weight"],
            }),
            True,
        )
        if open_custom_picker and preset_id == "custom":
            self._s_albedo._open_picker()

    def _on_delete_simple_asset(self) -> None:
        aid = str(self._s_asset_combo.currentData() or "")
        if aid and any(um.asset_id == aid for um in self._user_models):
            self.delete_user_model_requested.emit(aid)

    def _switch_light_color_mode(self, idx: int, mode: str) -> None:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            lights = s.get("lighting", {}).get("lights", [])
            if 0 <= idx < len(lights):
                light = lights[idx]
                if mode == "rgb":
                    tint = light.get("tint_rgb") or [1.0, 1.0, 1.0]
                    is_neutral = all(abs(float(x) - 1.0) < 1e-3 for x in tint)
                    seeded = hex_to_linear_rgb(kelvin_to_srgb_hex(float(light.get("kelvin", 5500)))) if is_neutral else tint
                    light["color_mode"] = "rgb"
                    light["tint_rgb"] = seeded
                else:
                    light["color_mode"] = "kelvin"
                    light["tint_rgb"] = [1.0, 1.0, 1.0]
            return s
        self._emit_patch(_fn, True)

    def _switch_selected_light_color_mode(self, mode: str) -> None:
        lights = self._state.get("lighting", {}).get("lights", [])
        idx = next((i for i, light in enumerate(lights) if light.get("id") == self._selected_light_id), 0)
        self._switch_light_color_mode(idx, mode)

    def _set_light_rgb_hex(self, idx: int, hex_str: str) -> None:
        self._emit_patch(self._patch_light(idx, {"color_mode": "rgb", "tint_rgb": hex_to_linear_rgb(hex_str)}), True)

    def _set_selected_light_rgb_hex(self, hex_str: str) -> None:
        self._emit_patch(self._patch_selected_light({"color_mode": "rgb", "tint_rgb": hex_to_linear_rgb(hex_str)}), True)

    def _add_light(self) -> None:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            lights = s.setdefault("lighting", {}).setdefault("lights", [])
            if len(lights) >= 4:
                return s
            n = len(lights)
            kind = "fill" if n == 1 else ("rim" if n == 2 else "area")
            lid = f"{kind}_{n + 1}_{int(s.get('sync_meta', {}).get('revision', 0))}"
            lights.append({
                "id": lid,
                "kind": kind,
                "azimuth_deg": -140.0 if kind == "rim" else (-55.0 if kind == "fill" else 110.0),
                "elevation_deg": 28.0 if kind == "rim" else 18.0,
                "distance": 2.5,
                "intensity": 1.7 if kind == "rim" else 0.7,
                "kelvin": 6500 if kind == "rim" else 5600,
                "color_mode": "kelvin",
                "tint_rgb": [1.0, 1.0, 1.0],
                "area_size": [1.2, 1.2],
                "enabled": True,
                "muted": False,
                "solo": False,
                "casts_shadow": False,
            })
            self._selected_light_id = lid
            return s
        self._emit_patch(_fn, True)

    def _on_simple_asset_combo(self, _idx: int) -> None:
        if self._syncing:
            return
        aid = str(self._s_asset_combo.currentData() or "")
        if aid:
            self.asset_selected.emit(aid)

    def _on_selected_kind_changed(self, _idx: int) -> None:
        if self._syncing:
            return
        kind = str(self._a_kind_combo.currentData() or "key")
        self._emit_patch(self._patch_selected_light({"kind": kind}), True)

    def _on_save_preset(self) -> None:
        name = self._p_name_edit.text().strip()
        if name:
            self.preset_save_requested.emit(name)

    def _select_hand_part(self, part: str | int) -> None:
        self._selected_hand_part = part
        self.sync_from_state(self._state, self._presets, self._user_models, self._custom_hand_poses)

    def _on_save_custom_hand_pose(self) -> None:
        name = self._r_pose_name_edit.text().strip()
        if name:
            self.custom_hand_pose_save_requested.emit(name)
            self._r_pose_name_edit.clear()

    def _on_pose_search_changed(self, text: str) -> None:
        self._pose_search_text = text
        self._rebuild_custom_hand_poses(self._custom_hand_poses)

    # ------------------------------------------------------------------
    # Full State Synchronization
    # ------------------------------------------------------------------
    def _rebuild_material_icons(self, custom_hex: str | None = None) -> None:
        c = get_palette(self._theme)
        for mat in MATERIALS:
            swatch_hex = custom_hex if (mat["id"] == "custom" and custom_hex) else str(mat["swatch"])
            ic = _swatch_icon(swatch_hex, c["border_strong"], 10)
            for mdict in (self._s_mat_btns, self._c_mat_btns):
                btn = mdict.get(mat["id"])
                if btn is not None:
                    btn.setIcon(ic)
                    btn.setIconSize(QSize(10, 10))

    def sync_from_state(
        self,
        state: dict[str, Any],
        presets: list[dict[str, Any]],
        user_models: list[UserModelInfo],
        custom_hand_poses: list[dict[str, Any]] | None = None,
    ) -> None:
        self._syncing = True
        try:
            self._state = state
            self._presets = presets
            self._user_models = user_models
            if custom_hand_poses is not None:
                self._custom_hand_poses = list(custom_hand_poses)
            c = get_palette(self._theme)

            ui = state.get("ui", {})
            mode = str(ui.get("mode", "simple"))
            self._mode = mode
            self._mode_seg.set_selected(mode)
            self._mode_stack.setCurrentIndex(0 if mode == "simple" else 1)

            asset = state.get("asset", {})
            asset_id = str(asset.get("asset_id", "proc_sphere"))
            lighting = state.get("lighting", {})
            lights = lighting.get("lights") or []
            key_light = lights[0] if lights else {"id": "key_1", "kind": "key", "intensity": 2.4, "azimuth_deg": 45.0, "elevation_deg": 42.0, "kelvin": 5500}
            sel_light = next((light for light in lights if light.get("id") == self._selected_light_id), key_light)
            self._selected_light_id = str(sel_light.get("id", "key_1"))

            mat = state.get("material", {})
            vs = state.get("value_study", {})
            cam = state.get("camera", {})
            hemi = lighting.get("hemisphere", {})
            blk = lighting.get("shadow_blocker", {})
            hdri = lighting.get("hdri", {})
            active_preset = lighting.get("active_preset_id")

            # Simple Asset Combo
            self._s_asset_combo.blockSignals(True)
            self._s_asset_combo.clear()
            for aid, lbl in BUILTIN_HEAD_MODELS:
                self._s_asset_combo.addItem(lbl, aid)
            for aid, lbl in BUILTIN_HAND_MODELS:
                self._s_asset_combo.addItem(lbl, aid)
            for aid, lbl in PRIMITIVE_MODELS:
                self._s_asset_combo.addItem(lbl, aid)
            for um in user_models:
                self._s_asset_combo.addItem(f"User · {um.filename}", um.asset_id)
            cidx = self._s_asset_combo.findData(asset_id)
            if cidx >= 0:
                self._s_asset_combo.setCurrentIndex(cidx)
            self._s_asset_combo.blockSignals(False)
            is_user_asset = any(um.asset_id == asset_id for um in user_models)
            self._s_btn_del_model.setVisible(is_user_asset)
            self._s_btn_del_model.setIcon(render_icon("trash", c["text_secondary"], 13))
            self._s_btn_del_model.setIconSize(QSize(13, 13))

            # Classic Preset Buttons (update Simple & Advanced separately — never merge keys!)
            for preset_map in (self._s_preset_btns, self._a_preset_btns):
                for pid, btn in preset_map.items():
                    btn.setChecked(active_preset == pid)

            # Simple Key Light
            k_cm = str(key_light.get("color_mode") or "kelvin")
            self._s_color_mode.set_selected(k_cm)
            self._s_key_swatch.set_hex_color(resolve_light_display_hex(key_light))
            self._s_kelvin.setVisible(k_cm == "kelvin")
            self._s_kelvin.set_value(float(key_light.get("kelvin", 5500)))
            self._s_intensity.set_value(round(float(key_light.get("intensity", 2.4)) * 50.0))
            self._s_azimuth.set_value(float(key_light.get("azimuth_deg", 45.0)))
            self._s_elevation.set_value(float(key_light.get("elevation_deg", 42.0)))
            warm_locked = bool(lighting.get("warm_key_cool_bounce_lock", False))
            key_k = int(round(float(key_light.get("kelvin", 5200))))
            bounce_k = complementary_bounce_kelvin(key_k)
            self._s_warm_bounce.blockSignals(True)
            self._s_warm_bounce.setChecked(warm_locked)
            self._s_warm_bounce.setText(f"Warm Key ↔ Cool ({key_k}K→{bounce_k}K)")
            self._s_warm_bounce.blockSignals(False)
            self._s_gizmo_always.setChecked(not bool(ui.get("gizmos_auto_hide", False)))

            # Simple + Adv Material & Clay Swatches (update Simple & Advanced separately!)
            mat_preset = str(mat.get("preset", "matte_clay"))
            is_matcap = mat_preset == "matcap"
            albedo = str(mat.get("albedo_srgb", "#C4B9AD")).upper()
            planar = bool(mat.get("planar_shading", False))
            self._s_planar.setChecked(planar)
            self._c_planar.setChecked(planar)
            for mat_map in (self._s_mat_btns, self._c_mat_btns):
                for mid, btn in mat_map.items():
                    btn.setChecked(mid == mat_preset)
            self._rebuild_material_icons(albedo if mat_preset == "custom" else None)
            self._s_albedo.set_hex_color(albedo)
            self._c_albedo.set_hex_color(albedo)
            self._s_custom_box.setVisible(mat_preset == "custom")
            self._s_rough.set_value(float(mat.get("roughness", 0.55)))
            self._s_metal.set_value(float(mat.get("metallic", 0.0)))
            for sw_dict in (self._s_clay_swatches, self._c_clay_swatches):
                for hx, b in sw_dict.items():
                    active_sw = albedo == hx
                    b_col = c["accent_primary"] if active_sw else c["border_strong"]
                    b.setStyleSheet(
                        f"background-color: {hx}; border: {'2px' if active_sw else '1px'} solid {b_col}; "
                        "border-radius: 4px; min-height: 24px; max-height: 24px; padding: 0px;"
                    )
            self._s_value_seg.set_selected(str(vs.get("value_mode", "off")))

            # Adv Light Tab
            self._a_matcap_banner.setVisible(is_matcap)
            self._a_warm_bounce.blockSignals(True)
            self._a_warm_bounce.setChecked(warm_locked)
            self._a_warm_bounce.setText(f"Warm Key ↔ Cool ({key_k}K→{bounce_k}K)")
            self._a_warm_bounce.setEnabled(not is_matcap)
            self._a_warm_bounce.blockSignals(False)
            for pid, btn in self._a_preset_btns.items():
                btn.setEnabled(not is_matcap)

            n_lights = len(lights)
            self._a_cap_tag.set_tone("clip" if n_lights >= 4 else "neutral", f"{n_lights}/4 CAP" if n_lights >= 4 else f"{n_lights}/4")
            self._a_btn_add_light.setVisible(n_lights < 4)
            self._a_btn_add_light.setEnabled(not is_matcap)
            self._a_btn_add_light.setText(f"+ Add Light ({n_lights}/4)")
            self._rebuild_light_rows(lights)

            gobo_mode = str(lighting.get("gobo_mode", "off"))
            gobo_aid = lighting.get("gobo_asset_id")
            self._a_gobo_off_btn.setChecked(gobo_mode == "off")
            self._a_gobo_off_btn.setEnabled(not is_matcap)
            self._a_gobo_png_btn.setEnabled(not is_matcap)
            self._a_gobo_clear_btn.setVisible(bool(gobo_aid))
            self._a_gobo_clear_btn.setEnabled(not is_matcap)
            for gid, btn in self._a_gobo_btns.items():
                btn.setChecked(gobo_mode == gid)
                btn.setEnabled(not is_matcap)
            if gobo_aid:
                self._a_gobo_custom_lbl.setText(f"Custom: {middle_truncate(str(gobo_aid), 26)}")
                self._a_gobo_custom_lbl.setVisible(True)
            else:
                self._a_gobo_custom_lbl.setVisible(False)
            self._a_gobo_sliders_box.setVisible(gobo_mode != "off")
            self._a_gobo_sliders_box.setEnabled(not is_matcap)
            self._a_gobo_scale.set_value(float(lighting.get("gobo_scale", 1.0)))
            self._a_gobo_rot.set_value(float(lighting.get("gobo_rotation_deg", 0.0)))
            self._a_gobo_soft.set_value(round(float(lighting.get("gobo_softness", 0.25)) * 100.0))

            k_idx = self._a_kind_combo.findData(str(sel_light.get("kind", "key")))
            if k_idx >= 0:
                self._a_kind_combo.setCurrentIndex(k_idx)
            s_cm = str(sel_light.get("color_mode") or "kelvin")
            self._a_l_color_mode.set_selected(s_cm)
            self._a_l_swatch.set_hex_color(resolve_light_display_hex(sel_light))
            self._a_l_kelvin.setVisible(s_cm == "kelvin")
            self._a_l_kelvin.set_value(float(sel_light.get("kelvin", 5500)))
            self._a_l_intensity.set_value(round(float(sel_light.get("intensity", 2.4)) * 50.0))
            area = sel_light.get("area_size") or [1.2, 1.2]
            self._a_l_softness.set_value(round((float(area[0]) / 3.0) * 100.0))
            self._a_l_azimuth.set_value(float(sel_light.get("azimuth_deg", 45.0)))
            self._a_l_elevation.set_value(float(sel_light.get("elevation_deg", 42.0)))
            self._a_gizmo_always.setChecked(not bool(ui.get("gizmos_auto_hide", False)))
            self._a_gizmo_show.setChecked(bool(ui.get("gizmos_visible", True)))

            hemi_on = bool(hemi.get("enabled", False))
            self._a_hemi_toggle.setChecked(hemi_on)
            self._a_hemi_toggle.setText("On" if hemi_on else "Off")
            self._a_hemi_sky.set_hex_color(str(hemi.get("sky_hex", "#BFD7FF")))
            self._a_hemi_gnd.set_hex_color(str(hemi.get("ground_hex", "#4A3F35")))
            self._a_hemi_int.set_value(float(hemi.get("intensity", 0.35)))

            blk_on = bool(blk.get("enabled", False))
            self._a_blk_toggle.setChecked(blk_on)
            self._a_blk_toggle.setText("On" if blk_on else "Off")
            for w in (self._a_blk_az, self._a_blk_el, self._a_blk_sz):
                w.setVisible(blk_on)
            self._a_blk_az.set_value(float(blk.get("azimuth_deg", -35.0)))
            self._a_blk_el.set_value(float(blk.get("elevation_deg", 25.0)))
            self._a_blk_sz.set_value(float(blk.get("size", 0.55)))

            self._a_hdri_rot.set_value(float(hdri.get("rotation_deg", 0.0)))
            self._a_hdri_int.set_value(float(hdri.get("intensity", 0.45)))
            self._a_notan_bias.set_value(float(vs.get("notan_threshold_bias", 0.0)))
            self._a_squint_amt.set_value(float(vs.get("squint_amount", 0.65)))
            self._a_term_col.set_hex_color(str(vs.get("terminator_color_hex", "#3A748A")))
            self._a_term_col.setEnabled(not is_matcap)

            hdri_src = str(hdri.get("source", "softbox_dome"))
            for hid, b in self._a_hdri_btns.items():
                b.setChecked(hid == hdri_src)
            self._a_btn_import_hdr.setChecked(hdri_src == "custom")

            mat_label = next((m["label"] for m in MATERIALS if m["id"] == mat_preset), "Matte Clay")
            self._acc_clay.set_meta(str(mat_label))
            self._acc_planar.setChecked(planar)
            self._acc_rough.set_value(float(mat.get("roughness", 0.88)))

            head_pose = asset.get("rig_pose_deg", {}).get("head", {})
            hy, hp, hr = float(head_pose.get("yaw", 0.0)), float(head_pose.get("pitch", 0.0)), float(head_pose.get("roll", 0.0))
            focal = int(cam.get("focal_length_mm", 85))
            self._acc_rig.set_meta(f"{focal}mm")
            self._acc_hyaw.set_value(hy)
            self._acc_hpitch.set_value(hp)

            # Adv Models Tab
            self._m_ground_toggle.setChecked(bool(asset.get("ground_plane_enabled", False)))
            for aid, b in {**self._m_head_btns, **self._m_hand_btns, **self._m_prim_btns}.items():
                b.setChecked(aid == asset_id)
            self._rebuild_user_models(user_models, asset_id)
            tt = asset.get("turntable_deg", {})
            self._m_tt_yaw.set_value(float(tt.get("yaw", 0.0)))
            self._m_tt_pitch.set_value(float(tt.get("pitch", 0.0)))
            self._m_tt_roll.set_value(float(tt.get("roll", 0.0)))

            # Adv Clay Tab
            self._c_toon_box.setVisible(mat_preset == "toon")
            toon_steps = int(round(float(mat.get("toon_steps", 3))))
            for sn, btn in self._c_toon_step_btns.items():
                btn.setChecked(sn == toon_steps)
            self._c_toon_hardness.set_value(round(float(mat.get("toon_hardness", 0.85)) * 100.0))

            self._c_hair_box.setVisible(mat_preset == "hair")
            self._c_hair_aniso.set_value(round(float(mat.get("hair_anisotropy", 0.72)) * 100.0))

            self._c_cloth_box.setVisible(mat_preset == "cloth")
            self._c_cloth_sheen.set_value(round(float(mat.get("cloth_sheen", 0.65)) * 100.0))

            self._c_ceramic_box.setVisible(mat_preset == "ceramic")
            self._c_ceramic_coat.set_value(round(float(mat.get("ceramic_clearcoat", 0.85)) * 100.0))

            self._c_matcap_box.setVisible(is_matcap)
            mc_id = int(round(float(mat.get("matcap_preset_id", 0))))
            mc_aid = mat.get("matcap_asset_id")
            for pid, btn in self._c_matcap_btns.items():
                btn.setChecked((not mc_aid) and pid == mc_id)
            self._c_matcap_clear_btn.setVisible(bool(mc_aid))
            if mc_aid:
                self._c_matcap_custom_lbl.setText(f"Custom: {middle_truncate(str(mc_aid), 26)}")
                self._c_matcap_custom_lbl.setVisible(True)
            else:
                self._c_matcap_custom_lbl.setVisible(False)

            form_cast_on = bool(vs.get("form_vs_cast_shadow_mode", False))
            self._c_form_cast_btn.setEnabled(not is_matcap)
            self._c_form_cast_btn.setChecked(form_cast_on and not is_matcap)
            self._c_form_cast_btn.setText("On" if form_cast_on else "Off")

            self._c_sss_hex.set_hex_color(str(mat.get("sss_scatter_hex", "#E03D24")))
            self._c_rough.set_value(float(mat.get("roughness", 0.88)))
            self._c_metal.set_value(float(mat.get("metallic", 0.0)))
            self._c_sss.set_value(float(mat.get("sss_weight", 0.0)))
            self._c_fresnel.set_value(float(mat.get("fresnel_rim_weight", 0.0)))

            # Adv Rig Tab
            self._r_flip_h.setChecked(bool(cam.get("flip_h", False)))
            cam_locked = bool(cam.get("locked", False))
            self._r_lock.setChecked(cam_locked)
            self._r_lock.setText("Locked" if cam_locked else "Lock")
            slots = cam.get("slots") or [None, None, None]
            for i, b in enumerate(self._r_slot_loads):
                saved = i < len(slots) and slots[i] is not None
                b.setEnabled(saved)
                b.setText(f"Cam {i + 1} ·" if saved else f"Cam {i + 1}")
            self._r_proj.set_selected(str(cam.get("projection", "perspective")))
            for mm, b in self._r_lens_btns.items():
                b.setChecked(mm == focal)
            self._r_ev.set_value(float(lighting.get("exposure_ev", 0.0)))
            self._r_dist.set_value(float(cam.get("distance", 3.2)))
            self._r_hyaw.set_value(hy)
            self._r_hpitch.set_value(hp)
            self._r_hroll.set_value(hr)

            # Simple + Adv Hand Rig Parity
            scene_slots = state.get("scene_slots") or []
            hand_active = is_hand_asset(asset_id) or any(
                bool(sl.get("enabled")) and is_hand_asset(str(sl.get("asset_id", "")))
                for sl in scene_slots
                if isinstance(sl, dict)
            )
            self._s_hand_box.setVisible(hand_active)
            self._r_head_box.setVisible(not hand_active)
            self._r_hand_box.setVisible(hand_active)

            hp = asset.get("hand_pose") or {}
            mirror_left = bool(hp.get("mirror_left", False))
            self._s_hand_l_btn.setChecked(mirror_left)
            self._s_hand_r_btn.setChecked(not mirror_left)
            self._r_hand_l_btn.setChecked(mirror_left)
            self._r_hand_r_btn.setChecked(not mirror_left)

            curl_pct = round(float(hp.get("curl", 0.0)) * 100.0)
            spread_pct = round(float(hp.get("spread", 0.0)) * 100.0)
            opp_pct = round(float(hp.get("thumb_opposition", 0.0)) * 100.0)
            cup_pct = round(float(hp.get("palm_cup", 0.0)) * 100.0)
            wtilt = float(hp.get("wrist_tilt", 0.0))
            wturn = float(hp.get("wrist_turn", 0.0))
            wroll = float(hp.get("wrist_roll", 0.0))

            for sl_c, sl_s, sl_o, sl_u, sl_t, sl_n in (
                (self._s_h_curl, self._s_h_spread, self._s_h_opp, self._s_h_cup, self._s_h_wtilt, self._s_h_wturn),
                (self._r_h_curl, self._r_h_spread, self._r_h_opp, self._r_h_cup, self._r_h_wtilt, self._r_h_wturn),
            ):
                sl_c.set_value(curl_pct)
                sl_s.set_value(spread_pct)
                sl_o.set_value(opp_pct)
                sl_u.set_value(cup_pct)
                sl_t.set_value(wtilt)
                sl_n.set_value(wturn)

            for pkey, btn in self._r_part_btns.items():
                btn.setChecked(pkey == self._selected_hand_part)

            is_wrist = self._selected_hand_part == "wrist"
            self._r_finger_sliders_box.setVisible(not is_wrist)
            self._r_wrist_roll.setVisible(is_wrist)
            self._r_wrist_roll.set_value(wroll)
            fingers = hp.get("fingers") or []
            if isinstance(self._selected_hand_part, int) and 0 <= self._selected_hand_part < len(fingers):
                f_ov = fingers[self._selected_hand_part] or {}
                self._r_f_curl.set_value(round(float(f_ov.get("curl", 0.0)) * 100.0))
                self._r_f_splay.set_value(float(f_ov.get("splay", 0.0)))
                self._r_f_twist.set_value(float(f_ov.get("twist", 0.0)))
            else:
                self._r_f_curl.set_value(0.0)
                self._r_f_splay.set_value(0.0)
                self._r_f_twist.set_value(0.0)

            active_prop = next(
                (
                    str(sl.get("asset_id", "none"))
                    for sl in scene_slots
                    if isinstance(sl, dict) and sl.get("enabled") and is_prop_asset(str(sl.get("asset_id", "")))
                ),
                "none",
            )
            for pid, btn in self._r_prop_btns.items():
                btn.setChecked(pid == active_prop)
            self._rebuild_custom_hand_poses(self._custom_hand_poses)

            # Simple + Adv Rig Guides Sync
            guides = state.get("guides", {})
            loomis_ok = supports_loomis_guides(asset_id)
            loomis_on = bool(guides.get("loomis_guides_enabled", False))
            l_off_y = float(guides.get("loomis_offset_y", 0.0))
            l_scale = float(guides.get("loomis_scale", 1.0))
            p_mode = str(guides.get("perspective_grid_mode", "off"))
            g_op_pct = round(float(guides.get("grid_opacity", 0.28)) * 100.0)

            for chk, hint_lbl, box, off_sl, sc_sl, p_seg, op_sl in (
                (
                    self._s_loomis_chk,
                    self._s_loomis_hint,
                    self._s_loomis_box,
                    self._s_loomis_off_y,
                    self._s_loomis_scale,
                    self._s_persp_seg,
                    self._s_grid_opacity,
                ),
                (
                    self._r_loomis_chk,
                    self._r_loomis_hint,
                    self._r_loomis_box,
                    self._r_loomis_off_y,
                    self._r_loomis_scale,
                    self._r_persp_seg,
                    self._r_grid_opacity,
                ),
            ):
                chk.setEnabled(loomis_ok)
                chk.setChecked(loomis_on and loomis_ok)
                hint_lbl.setVisible(not loomis_ok)
                box.setVisible(loomis_on and loomis_ok)
                off_sl.set_value(l_off_y)
                sc_sl.set_value(l_scale)
                p_seg.set_selected(p_mode)
                op_sl.setVisible(p_mode != "off")
                op_sl.set_value(g_op_pct)

            # Adv Presets Tab
            live_sync = bool(state.get("sync_meta", {}).get("live_sync_enabled", False))
            self._p_live_sync.setChecked(live_sync)
            self._p_sync_tag.set_tone("rim" if live_sync else "neutral", "SYNC" if live_sync else "OFF")
            self._rebuild_presets_list(presets)
        finally:
            self._syncing = False

    def _rebuild_light_rows(self, lights: list[dict[str, Any]]) -> None:
        c = get_palette(self._theme)
        clear_layout(self._a_light_list_layout)
        for idx, light in enumerate(lights):
            lid = str(light.get("id", f"l_{idx}"))
            kind = str(light.get("kind", "key"))
            selected = lid == self._selected_light_id
            muted = bool(light.get("muted", False))
            solo = bool(light.get("solo", False))
            pct = int(round(float(light.get("intensity", 1.0)) * 50.0))

            row_frame = QFrame()
            row_frame.setObjectName("LightRow")
            row_frame.setProperty("selected", "true" if selected else "false")
            row_frame.setProperty("muted", "true" if muted else "false")
            refresh_widget_style(row_frame)

            h = QHBoxLayout(row_frame)
            h.setContentsMargins(6, 4, 6, 4)
            h.setSpacing(5)

            sw = QFrame()
            sw.setFixedSize(10, 10)
            sw.setStyleSheet(
                f"background-color: {resolve_light_display_hex(light)}; "
                f"border: 1px solid {c['border_strong']}; border-radius: 2px;"
            )
            tag = SemanticTag(kind.upper(), _light_tone(kind))
            tag.set_theme(self._theme)

            name_btn = QPushButton(friendly_light_name(light, idx))
            name_btn.setStyleSheet(
                f"background: transparent; border: none; min-height: 20px; padding: 0px; text-align: left; "
                f"color: {c['text_muted'] if muted else c['text_primary']}; font-size: 12px;"
            )
            name_btn.setCursor(CURSOR_POINTING)
            name_btn.clicked.connect(lambda _c=False, target=lid: self._select_light_row(target))

            pct_lbl = QLabel(f"{pct}%")
            pct_lbl.setObjectName("NumericReadout")
            pct_lbl.setFont(make_inter_font(11, FONT_WEIGHT_SEMIBOLD, tabular=True))

            b_solo = QPushButton("S")
            b_solo.setObjectName("MiniToggle")
            b_solo.setCheckable(True)
            b_solo.setChecked(solo)
            b_solo.setFixedWidth(24)
            b_solo.setCursor(CURSOR_POINTING)
            b_solo.clicked.connect(lambda _c=False, i=idx: self.light_solo_toggled.emit(i))

            b_mute = QPushButton()
            b_mute.setObjectName("TinyIconBtn")
            b_mute.setCheckable(True)
            b_mute.setChecked(muted)
            b_mute.setCursor(CURSOR_POINTING)
            b_mute.setIcon(render_icon("eye_off" if muted else "eye", c["text_primary"] if muted else c["text_secondary"], 12))
            b_mute.setIconSize(QSize(12, 12))
            b_mute.clicked.connect(lambda chk, i=idx: self._emit_patch(self._patch_light(i, {"muted": chk}), True))

            h.addWidget(sw)
            h.addWidget(tag)
            h.addWidget(name_btn, 1)
            h.addWidget(pct_lbl)
            h.addWidget(b_solo)
            h.addWidget(b_mute)

            if idx > 0:
                b_del = QPushButton()
                b_del.setObjectName("TinyIconBtn")
                b_del.setCursor(CURSOR_POINTING)
                b_del.setIcon(render_icon("trash", c["text_secondary"], 12))
                b_del.setIconSize(QSize(12, 12))
                b_del.clicked.connect(lambda _c=False, target=lid: self._remove_light(target))
                h.addWidget(b_del)

            self._a_light_list_layout.addWidget(row_frame)

    def _select_light_row(self, lid: str) -> None:
        self._selected_light_id = lid
        self.sync_from_state(self._state, self._presets, self._user_models)

    def _remove_light(self, lid: str) -> None:
        def _fn(s: dict[str, Any]) -> dict[str, Any]:
            lights = s.setdefault("lighting", {}).setdefault("lights", [])
            if len(lights) <= 1:
                return s
            s["lighting"]["lights"] = [light for light in lights if light.get("id") != lid]
            if self._selected_light_id == lid and s["lighting"]["lights"]:
                self._selected_light_id = str(s["lighting"]["lights"][0].get("id", "key_1"))
            return s
        self._emit_patch(_fn, True)

    def _rebuild_user_models(self, models: list[UserModelInfo], active_id: str) -> None:
        c = get_palette(self._theme)
        clear_layout(self._m_user_layout)
        self._m_user_search.setVisible(len(models) >= 10)
        self._m_user_host.setVisible(bool(models))
        needle = self._user_search_text.strip().lower()
        for um in models:
            if needle and needle not in um.filename.lower():
                continue
            row = QHBoxLayout()
            row.setSpacing(4)
            btn = QPushButton(middle_truncate(um.filename, 24))
            btn.setObjectName("OptionButton")
            btn.setCheckable(True)
            btn.setChecked(um.asset_id == active_id)
            btn.setToolTip(um.filename)
            btn.setCursor(CURSOR_POINTING)
            btn.setStyleSheet("text-align: left; padding-left: 8px;")
            btn.clicked.connect(lambda _c=False, aid=um.asset_id: self.asset_selected.emit(aid))

            b_del = QPushButton()
            b_del.setObjectName("TinyIconBtn")
            b_del.setCursor(CURSOR_POINTING)
            b_del.setIcon(render_icon("trash", c["text_secondary"], 12))
            b_del.setIconSize(QSize(12, 12))
            b_del.clicked.connect(lambda _c=False, aid=um.asset_id: self.delete_user_model_requested.emit(aid))
            row.addWidget(btn, 1)
            row.addWidget(b_del)
            self._m_user_layout.addLayout(row)

    def _rebuild_presets_list(self, presets: list[dict[str, Any]]) -> None:
        c = get_palette(self._theme)
        self._p_list_title.setText(f"SAVED PRESETS ({len(presets)})")
        self._p_search.setVisible(len(presets) >= 10)
        clear_layout(self._p_list_layout)
        if not presets:
            lbl = QLabel("No saved presets yet. Save a rig to share across PC & Krita.")
            lbl.setObjectName("MutedHint")
            lbl.setWordWrap(True)
            self._p_list_layout.addWidget(lbl)
            return

        needle = self._preset_search_text.strip().lower()
        for p in presets:
            pid = str(p.get("id", ""))
            name = str(p.get("name", "Preset"))
            if needle and needle not in name.lower():
                continue
            row = QHBoxLayout()
            row.setSpacing(4)
            btn = QPushButton(middle_truncate(name, 24))
            btn.setObjectName("OptionButton")
            btn.setToolTip(name)
            btn.setCursor(CURSOR_POINTING)
            btn.setStyleSheet("text-align: left; padding-left: 8px;")
            btn.clicked.connect(lambda _c=False, x=pid: self.preset_load_requested.emit(x))

            b_del = QPushButton()
            b_del.setObjectName("TinyIconBtn")
            b_del.setCursor(CURSOR_POINTING)
            b_del.setIcon(render_icon("trash", c["text_secondary"], 12))
            b_del.setIconSize(QSize(12, 12))
            b_del.clicked.connect(lambda _c=False, x=pid: self.preset_delete_requested.emit(x))

            row.addWidget(btn, 1)
            row.addWidget(b_del)
            self._p_list_layout.addLayout(row)

    def _rebuild_custom_hand_poses(self, poses: list[dict[str, Any]]) -> None:
        c = get_palette(self._theme)
        self._r_pose_search.setVisible(len(poses) >= 10)
        clear_layout(self._r_pose_list_layout)
        if not poses:
            lbl = QLabel("No saved custom poses yet.")
            lbl.setObjectName("MutedHint")
            lbl.setWordWrap(True)
            self._r_pose_list_layout.addWidget(lbl)
            return

        needle = self._pose_search_text.strip().lower()
        for entry in poses:
            pid = str(entry.get("id", ""))
            name = str(entry.get("name", "Pose"))
            if needle and needle not in name.lower():
                continue
            row = QHBoxLayout()
            row.setSpacing(4)
            btn = QPushButton(middle_truncate(name, 22))
            btn.setObjectName("OptionButton")
            btn.setMinimumWidth(0)
            btn.setToolTip(name)
            btn.setCursor(CURSOR_POINTING)
            btn.setStyleSheet("text-align: left; padding-left: 8px;")
            btn.clicked.connect(lambda _c=False, x=pid: self.custom_hand_pose_apply_requested.emit(x))

            b_del = QPushButton()
            b_del.setObjectName("TinyIconBtn")
            b_del.setCursor(CURSOR_POINTING)
            b_del.setIcon(render_icon("trash", c["text_secondary"], 12))
            b_del.setIconSize(QSize(12, 12))
            b_del.clicked.connect(lambda _c=False, x=pid: self.custom_hand_pose_delete_requested.emit(x))

            row.addWidget(btn, 1)
            row.addWidget(b_del)
            self._r_pose_list_layout.addLayout(row)

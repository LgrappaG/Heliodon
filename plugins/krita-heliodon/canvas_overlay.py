"""Transparent floating Canvas Overlay window for Krita (model floats directly over canvas)."""

from __future__ import annotations

from typing import Callable

from .atelier_icons import render_icon
from .atelier_widgets import ScrubSlider
from .qt_compat import (
    CURSOR_CLOSED_HAND,
    CURSOR_OPEN_HAND,
    CURSOR_POINTING,
    CURSOR_SIZE_FDIAG,
    LEFT_BUTTON,
    WA_STYLED_BG,
    WA_TRANSLUCENT_BG,
    WIN_FRAMELESS,
    WIN_TOOL,
    WIN_TRANSPARENT_INPUT,
    QFrame,
    QGraphicsOpacityEffect,
    QGuiApplication,
    QPushButton,
    QSize,
    QWidget,
    event_global_pos,
    pyqtSignal,
)
from .theme import build_krita_stylesheet, get_palette


class _DragHandleBtn(QPushButton):
    """Compact drag pill that moves the parent overlay window and reports final position."""

    def __init__(self, on_drag_end: Callable[[], None], parent: QWidget) -> None:
        super().__init__(parent)
        self._on_drag_end = on_drag_end
        self._dragging = False
        self._start_global = None
        self._start_win_pos = None
        self.setCursor(CURSOR_OPEN_HAND)

    def mousePressEvent(self, ev: object) -> None:
        btn = ev.button() if hasattr(ev, "button") else LEFT_BUTTON
        if btn == LEFT_BUTTON:
            win = self.window()
            if win is not None:
                self._dragging = True
                self._start_global = event_global_pos(ev)
                self._start_win_pos = win.pos()
                self.setCursor(CURSOR_CLOSED_HAND)
                if hasattr(ev, "accept"):
                    ev.accept()  # type: ignore[attr-defined]
                return
        super().mousePressEvent(ev)  # type: ignore[arg-type]

    def mouseMoveEvent(self, ev: object) -> None:
        if self._dragging and self._start_global is not None and self._start_win_pos is not None:
            win = self.window()
            if win is not None:
                delta = event_global_pos(ev) - self._start_global
                win.move(self._start_win_pos + delta)
                if hasattr(ev, "accept"):
                    ev.accept()  # type: ignore[attr-defined]
                return
        super().mouseMoveEvent(ev)  # type: ignore[arg-type]

    def mouseReleaseEvent(self, ev: object) -> None:
        if self._dragging:
            self._dragging = False
            self.setCursor(CURSOR_OPEN_HAND)
            self._on_drag_end()
            if hasattr(ev, "accept"):
                ev.accept()  # type: ignore[attr-defined]
            return
        super().mouseReleaseEvent(ev)  # type: ignore[arg-type]


class _ResizeGripBtn(QPushButton):
    """Bottom-right viewport resize grip for Canvas Overlay."""

    def __init__(
        self,
        on_resize_delta: Callable[[int, int], None],
        on_resize_end: Callable[[], None],
        parent: QWidget,
    ) -> None:
        super().__init__(parent)
        self._on_resize_delta = on_resize_delta
        self._on_resize_end = on_resize_end
        self._dragging = False
        self._last_global = None
        self.setCursor(CURSOR_SIZE_FDIAG)

    def mousePressEvent(self, ev: object) -> None:
        btn = ev.button() if hasattr(ev, "button") else LEFT_BUTTON
        if btn == LEFT_BUTTON:
            self._dragging = True
            self._last_global = event_global_pos(ev)
            if hasattr(ev, "accept"):
                ev.accept()  # type: ignore[attr-defined]
            return
        super().mousePressEvent(ev)  # type: ignore[arg-type]

    def mouseMoveEvent(self, ev: object) -> None:
        if self._dragging and self._last_global is not None:
            cur = event_global_pos(ev)
            delta = cur - self._last_global
            if delta.x() != 0 or delta.y() != 0:
                self._last_global = cur
                self._on_resize_delta(int(delta.x()), int(delta.y()))
            if hasattr(ev, "accept"):
                ev.accept()  # type: ignore[attr-defined]
            return
        super().mouseMoveEvent(ev)  # type: ignore[arg-type]

    def mouseReleaseEvent(self, ev: object) -> None:
        if self._dragging:
            self._dragging = False
            self._on_resize_end()
            if hasattr(ev, "accept"):
                ev.accept()  # type: ignore[attr-defined]
            return
        super().mouseReleaseEvent(ev)  # type: ignore[arg-type]


class CanvasOverlayWindow(QWidget):
    """Frameless translucent floating 3D reference window over Krita's canvas."""

    gizmos_toggled = pyqtSignal()
    exit_requested = pyqtSignal()
    geometry_persisted = pyqtSignal(int, int, int, int)
    opacity_changed = pyqtSignal(int)
    click_through_toggled = pyqtSignal(bool)

    MIN_W = 220
    MAX_W = 760
    MIN_H = 240
    MAX_H = 840

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("CanvasOverlayWindow")
        self.setWindowFlags(WIN_FRAMELESS | WIN_TOOL)
        self.setAttribute(WA_TRANSLUCENT_BG, True)

        self._theme = "dark_studio"
        self._mode = "simple"
        self._gizmos_on = True
        self._drawer_open = False
        self._click_through = False
        self._opacity_pct = 100
        self._hovered = False
        self._ov_w = 340
        self._ov_h = 380

        self._viewport: QWidget | None = None
        self._sample_strip: QWidget | None = None
        self._paste_strip: QWidget | None = None
        self._sheet: QWidget | None = None

        # Expandable drawer container shown below the viewport when toggled
        self._drawer_frame = QFrame(self)
        self._drawer_frame.setObjectName("OverlayDrawer")
        self._drawer_frame.setAttribute(WA_STYLED_BG, True)
        self._drawer_frame.setVisible(False)

        self._opacity_slider = ScrubSlider(
            "Overlay Opacity",
            25,
            100,
            1,
            100,
            default_value=100,
            unit="%",
            parent=self._drawer_frame,
        )
        self._opacity_slider.value_changed.connect(self._on_opacity_slider_changed)

        # Top center stack: Move handle + Light gizmo toggle + Click-through toggle
        self._btn_move = _DragHandleBtn(self._on_move_finished, self)
        self._btn_move.setObjectName("OverlayPillBtn")
        self._btn_move.setToolTip("Drag to move floating 3D overlay")

        self._btn_gizmo = QPushButton(self)
        self._btn_gizmo.setObjectName("OverlayPillBtn")
        self._btn_gizmo.setCheckable(True)
        self._btn_gizmo.setChecked(True)
        self._btn_gizmo.setCursor(CURSOR_POINTING)
        self._btn_gizmo.setToolTip("Show/hide light gizmo (G)")
        self._btn_gizmo.clicked.connect(self.gizmos_toggled.emit)

        self._btn_click_through = QPushButton(self)
        self._btn_click_through.setObjectName("OverlayPillBtn")
        self._btn_click_through.setCheckable(True)
        self._btn_click_through.setChecked(False)
        self._btn_click_through.setCursor(CURSOR_POINTING)
        self._btn_click_through.setToolTip("Click-through to Krita canvas underneath (use dock to restore)")
        self._btn_click_through.clicked.connect(self._toggle_click_through)

        # Bottom center pair: Toggle bottom menu drawer + Exit back to dock
        self._btn_drawer = QPushButton(self)
        self._btn_drawer.setObjectName("OverlayPillBtn")
        self._btn_drawer.setCheckable(True)
        self._btn_drawer.setChecked(False)
        self._btn_drawer.setCursor(CURSOR_POINTING)
        self._btn_drawer.setToolTip("Open / close Sample, Paste Ref & studio controls")
        self._btn_drawer.clicked.connect(self._toggle_drawer)

        self._btn_exit = QPushButton(self)
        self._btn_exit.setObjectName("OverlayPillBtn")
        self._btn_exit.setCursor(CURSOR_POINTING)
        self._btn_exit.setToolTip("Exit Canvas Overlay mode and return to dock")
        self._btn_exit.clicked.connect(self.exit_requested.emit)

        # Subtle bottom-right viewport resize grip
        self._resize_grip = _ResizeGripBtn(
            self._on_resize_delta, self._on_move_finished, self
        )
        self._resize_grip.setObjectName("OverlayResizeGrip")
        self._resize_grip.setToolTip("Drag to resize floating viewport")

        self._pill_effects: list[QGraphicsOpacityEffect] = []
        for pill in (
            self._btn_move,
            self._btn_gizmo,
            self._btn_click_through,
            self._btn_drawer,
            self._btn_exit,
            self._resize_grip,
        ):
            eff = QGraphicsOpacityEffect(pill)
            pill.setGraphicsEffect(eff)
            self._pill_effects.append(eff)
        self._update_pill_fade()

        self._apply_theme_styles()

    def viewport_size(self) -> tuple[int, int]:
        return self._ov_w, self._ov_h

    def is_drawer_open(self) -> bool:
        return self._drawer_open

    def set_viewport_size(self, w: int, h: int) -> None:
        self._ov_w = max(self.MIN_W, min(self.MAX_W, int(w)))
        self._ov_h = max(self.MIN_H, min(self.MAX_H, int(h)))
        self.relayout()

    def set_theme_and_mode(self, theme_name: str, mode: str) -> None:
        self._theme = theme_name
        self._mode = mode
        self._opacity_slider.set_theme(theme_name)
        self._apply_theme_styles()

    def set_gizmos_visible(self, visible: bool) -> None:
        self._gizmos_on = bool(visible)
        self._btn_gizmo.setChecked(self._gizmos_on)

    def set_overlay_opacity_pct(self, pct: int, emit: bool = False) -> None:
        clamped = max(25, min(100, int(pct)))
        self._opacity_pct = clamped
        self._opacity_slider.set_value(float(clamped), emit=False)
        self.setWindowOpacity(float(clamped) / 100.0)
        if emit:
            self.opacity_changed.emit(clamped)

    def _on_opacity_slider_changed(self, val: float) -> None:
        self.set_overlay_opacity_pct(int(round(val)), emit=True)

    def set_click_through(self, enabled: bool) -> None:
        flag = bool(enabled)
        if self._click_through == flag:
            return
        self._click_through = flag
        self._btn_click_through.setChecked(flag)
        was_vis = self.isVisible()
        self.setWindowFlag(WIN_TRANSPARENT_INPUT, flag)
        if was_vis:
            self.show()

    def _toggle_click_through(self) -> None:
        nxt = not self._click_through
        self.set_click_through(nxt)
        self.click_through_toggled.emit(nxt)

    def set_drawer_open(self, open_: bool) -> None:
        self._drawer_open = bool(open_)
        self._btn_drawer.setChecked(self._drawer_open)
        self._drawer_frame.setVisible(self._drawer_open)
        self._refresh_icons()
        self._update_pill_fade()
        self.relayout()

    def _update_pill_fade(self) -> None:
        alpha = 0.96 if (self._hovered or self._drawer_open) else 0.24
        for eff in self._pill_effects:
            eff.setOpacity(alpha)

    def enterEvent(self, ev: object) -> None:
        self._hovered = True
        self._update_pill_fade()
        super().enterEvent(ev)  # type: ignore[arg-type]

    def leaveEvent(self, ev: object) -> None:
        self._hovered = False
        self._update_pill_fade()
        super().leaveEvent(ev)  # type: ignore[arg-type]

    def clamp_to_screen(self) -> None:
        screen = QGuiApplication.screenAt(self.pos()) or QGuiApplication.primaryScreen()
        if screen is None:
            return
        avail = screen.availableGeometry()
        w = self.width() or self._ov_w
        h = self.height() or self._ov_h
        max_x = max(avail.left(), avail.right() - w + 1)
        max_y = max(avail.top(), avail.bottom() - h + 1)
        cx = max(avail.left(), min(max_x, int(self.x())))
        cy = max(avail.top(), min(max_y, int(self.y())))
        if cx != self.x() or cy != self.y():
            self.move(cx, cy)

    def _on_move_finished(self) -> None:
        self.clamp_to_screen()
        self._emit_geometry_persisted()

    def _toggle_drawer(self) -> None:
        self.set_drawer_open(not self._drawer_open)

    def adopt_widgets(
        self,
        viewport: QWidget,
        sample_strip: QWidget,
        paste_strip: QWidget,
        sheet: QWidget,
    ) -> None:
        self._viewport = viewport
        self._sample_strip = sample_strip
        self._paste_strip = paste_strip
        self._sheet = sheet

        viewport.setParent(self)
        viewport.show()
        viewport.lower()

        sample_strip.setParent(self._drawer_frame)
        paste_strip.setParent(self._drawer_frame)
        sheet.setParent(self._drawer_frame)
        sheet.show()

        for pill in (
            self._btn_move,
            self._btn_gizmo,
            self._btn_click_through,
            self._btn_drawer,
            self._btn_exit,
            self._resize_grip,
            self._drawer_frame,
        ):
            pill.raise_()

        self.relayout()

    def release_widgets(self, target_stage: QWidget) -> None:
        for w in (self._viewport, self._sample_strip, self._paste_strip, self._sheet):
            if w is not None:
                w.setParent(target_stage)
        self._viewport = None
        self._sample_strip = None
        self._paste_strip = None
        self._sheet = None

    def _on_resize_delta(self, dx: int, dy: int) -> None:
        self.set_viewport_size(self._ov_w + dx, self._ov_h + dy)

    def _emit_geometry_persisted(self) -> None:
        pos = self.pos()
        self.geometry_persisted.emit(int(pos.x()), int(pos.y()), self._ov_w, self._ov_h)

    def _apply_theme_styles(self) -> None:
        self.setStyleSheet(build_krita_stylesheet(self._theme, self._mode))
        self._refresh_icons()

    def _refresh_icons(self) -> None:
        c = get_palette(self._theme)
        self._btn_move.setIcon(render_icon("move", c["text_primary"], 13))
        self._btn_move.setIconSize(QSize(13, 13))
        self._btn_gizmo.setIcon(render_icon("gizmo", c["text_primary"], 13))
        self._btn_gizmo.setIconSize(QSize(13, 13))
        self._btn_click_through.setIcon(render_icon("lock", c["text_primary"], 13))
        self._btn_click_through.setIconSize(QSize(13, 13))
        chev = "chevron_down" if self._drawer_open else "chevron_up"
        self._btn_drawer.setIcon(render_icon(chev, c["text_primary"], 13))
        self._btn_drawer.setIconSize(QSize(13, 13))
        self._btn_exit.setIcon(render_icon("dock_return", c["text_primary"], 13))
        self._btn_exit.setIconSize(QSize(13, 13))
        self._resize_grip.setIcon(render_icon("resize_grip", c["text_secondary"], 12))
        self._resize_grip.setIconSize(QSize(12, 12))

    def relayout(self) -> None:
        win_w = max(self._ov_w, 320) if self._drawer_open else self._ov_w
        vp_x = (win_w - self._ov_w) // 2

        if self._viewport is not None:
            self._viewport.setGeometry(vp_x, 0, self._ov_w, self._ov_h)

        # Top center row: Move arrow (top) + Light gizmo & Click-through toggles underneath
        center_x = vp_x + self._ov_w // 2
        self._btn_move.setGeometry(center_x - 16, 6, 32, 22)
        self._btn_gizmo.setGeometry(center_x - 34, 32, 32, 22)
        self._btn_click_through.setGeometry(center_x + 2, 32, 32, 22)

        # Bottom center pair inside viewport bottom edge: Drawer toggle + Exit overlay
        bot_y = self._ov_h - 30
        self._btn_drawer.setGeometry(center_x - 34, bot_y, 32, 24)
        self._btn_exit.setGeometry(center_x + 2, bot_y, 32, 24)

        # Bottom-right resize grip on the viewport
        self._resize_grip.setGeometry(vp_x + self._ov_w - 22, self._ov_h - 22, 18, 18)

        total_h = self._ov_h
        if self._drawer_open and self._sheet is not None:
            drawer_y = self._ov_h + 4
            cur_y = 6
            inner_w = win_w - 12
            self._opacity_slider.setGeometry(6, cur_y, inner_w, 26)
            self._opacity_slider.setVisible(True)
            cur_y += 30
            if self._sample_strip is not None and self._sample_strip.isVisible():
                self._sample_strip.setGeometry(6, cur_y, inner_w, 34)
                cur_y += 38
            if self._paste_strip is not None and self._paste_strip.isVisible():
                self._paste_strip.setGeometry(6, cur_y, inner_w, 36)
                cur_y += 40

            if hasattr(self._sheet, "sync_stage_height"):
                self._sheet.sync_stage_height(460)  # type: ignore[attr-defined]
            sheet_h = (
                int(self._sheet.current_height())  # type: ignore[attr-defined]
                if hasattr(self._sheet, "current_height")
                else 50
            )
            self._sheet.setGeometry(0, cur_y, win_w, sheet_h)
            drawer_h = cur_y + sheet_h
            self._drawer_frame.setGeometry(0, drawer_y, win_w, drawer_h)
            self._drawer_frame.setVisible(True)
            total_h = drawer_y + drawer_h
        else:
            self._drawer_frame.setVisible(False)

        self.setFixedSize(win_w, total_h)

        for pill in (
            self._btn_move,
            self._btn_gizmo,
            self._btn_click_through,
            self._btn_drawer,
            self._btn_exit,
            self._resize_grip,
        ):
            pill.raise_()
        self.clamp_to_screen()

    def closeEvent(self, ev: object) -> None:
        self.exit_requested.emit()
        if hasattr(ev, "ignore"):
            ev.ignore()  # type: ignore[attr-defined]

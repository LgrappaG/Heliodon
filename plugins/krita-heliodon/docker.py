"""Embedded Krita 5/6 Heliodon Docker (v2 Plaster Cast Atelier Mobile-Style Overlay + PC Parity)."""

from __future__ import annotations

import threading
import time
from pathlib import Path
from typing import Any, Callable

from .atelier_overlays import (
    AtelierTopBar,
    AtelierValueHud,
    EyedropperStrip,
    GrayCalibrationFrame,
    GuidesPopover,
    ModelSwitcherPopover,
    PasteRefStrip,
    SamplePreviewStrip,
    StudioMenuPopover,
)
from .atelier_sheet import AtelierInspectorSheet
from .canvas_overlay import CanvasOverlayWindow
from .ffi_bridge import (
    FormCoreBridge,
    FormCoreError,
    GizmoHoverInfo,
    PickedPixel,
)
from .qt_compat import (
    ALIGN_CENTER,
    ANTIALIASING,
    CLICK_FOCUS,
    CURSOR_ARROW,
    CURSOR_CROSS,
    CURSOR_POINTING,
    EVENT_KEY_PRESS,
    EVENT_KEY_RELEASE,
    EVENT_SHORTCUT_OVERRIDE,
    FONT_WEIGHT_SEMIBOLD,
    IMAGE_FORMAT_ARGB32,
    IMAGE_FORMAT_RGBA8888,
    IODEVICE_WRITE_ONLY,
    KEY_1,
    KEY_2,
    KEY_3,
    KEY_ALT,
    KEY_ESCAPE,
    KEY_G,
    KEY_I,
    KEY_M,
    KEY_R,
    KEY_S,
    KEY_SPACE,
    KEY_Y,
    KEY_Z,
    LEFT_BUTTON,
    MIDDLE_BUTTON,
    NO_BRUSH,
    RIGHT_BUTTON,
    WA_STYLED_BG,
    WA_TRANSLUCENT_BG,
    QApplication,
    QBuffer,
    QByteArray,
    QColor,
    QFileDialog,
    QFileSystemWatcher,
    QFrame,
    QImage,
    QLabel,
    QMenu,
    QMimeData,
    QPainter,
    QPen,
    QPixmap,
    QPoint,
    QPushButton,
    QRectF,
    QTimer,
    QVBoxLayout,
    QWidget,
    event_modifiers,
    event_pos_f,
    exec_menu,
    make_inter_font,
    mime_urls_to_paths,
    pyqtSignal,
    qimage_byte_count,
    text_width,
    wheel_delta_y,
)
from .state_sync import (
    HDRI_EXTS,
    MESH_EXTS,
    PNG_EXTS,
    PROP_MODELS,
    KritaSessionBridge,
    KritaUiPrefs,
    StateMutator,
    default_data_dir,
    delete_user_model,
    export_presets_bundle_json,
    hand_poses_dir,
    import_presets_bundle_json,
    is_hand_asset,
    is_prop_asset,
    list_user_models,
    sanitize_asset_id,
    stage_imported_model,
    user_models_dir,
)
from .theme import build_krita_stylesheet, ensure_inter_fonts_loaded, get_palette

try:
    from krita import DockWidget as KritaDockBase
    from krita import Krita, ManagedColor
except ImportError:  # Headless / standalone test import
    KritaDockBase = QDockWidget = QWidget  # type: ignore[assignment,misc]
    from .qt_compat import QDockWidget as KritaDockBase  # type: ignore[assignment,misc]

    Krita = None  # type: ignore[assignment]
    ManagedColor = None  # type: ignore[assignment]

KIND_LABELS = {0: "Key", 1: "Fill", 2: "Rim", 3: "Area", 4: "Point"}


def compute_orbit_delta_rad(
    dx: float,
    dy: float,
    *,
    flip_h: bool = False,
    invert_orbit_x: bool = False,
) -> tuple[float, float]:
    """Converts drag pixel deltas into camera orbit `(delta_yaw_rad, delta_pitch_rad)`."""
    yaw_sign = 1.0 if (flip_h != invert_orbit_x) else -1.0
    return (yaw_sign * dx * 0.01, dy * 0.01)


def apply_png_opacity(png_bytes: bytes, opacity_pct: int) -> bytes:
    """Scales PNG alpha uniformly by `opacity_pct` (10..100%) using Qt C++ QPainter."""
    pct = max(10, min(100, int(opacity_pct)))
    if pct >= 100:
        return png_bytes
    src_img = QImage.fromData(QByteArray(png_bytes), "PNG").convertToFormat(
        IMAGE_FORMAT_ARGB32
    )
    if src_img.isNull():
        return png_bytes
    out_img = QImage(src_img.width(), src_img.height(), IMAGE_FORMAT_ARGB32)
    out_img.fill(QColor(0, 0, 0, 0))
    painter = QPainter(out_img)
    painter.setOpacity(float(pct) / 100.0)
    painter.drawImage(0, 0, src_img)
    painter.end()
    buf = QBuffer()
    buf.open(IODEVICE_WRITE_ONLY)
    out_img.save(buf, "PNG")
    buf.close()
    return bytes(buf.data())


class ViewportWidget(QWidget):
    """HiDPI 3D canvas backed by `FormCoreBridge` mailbox, 100x Diegetic Gizmos, D&D & 12ms coalescer."""

    def __init__(
        self,
        bridge: FormCoreBridge,
        on_pixel_picked: Callable[[PickedPixel, bool, bool], None],
        on_hotkey: Callable[[str, bool], None],
        on_native_changed: Callable[[], None],
        on_files_dropped: Callable[[list[Path]], None],
        parent: QWidget | None = None,
    ) -> None:
        super().__init__(parent)
        self._bridge = bridge
        self._on_pixel_picked = on_pixel_picked
        self._on_hotkey = on_hotkey
        self._on_native_changed = on_native_changed
        self._on_files_dropped = on_files_dropped

        self._pixmap: QPixmap | None = None
        self._last_pos: tuple[float, float] | None = None
        self._drag_mode = "none"
        self._space_held = False
        self._pending_dx = 0.0
        self._pending_dy = 0.0
        self._pending_resize: tuple[int, int, float] | None = None
        self._pending_hover: tuple[float, float, float, float, bool, bool, bool] | None = None
        self._pending_probe: tuple[int, int] | None = None
        self._camera_locked = False
        self._flip_h = False
        self._invert_orbit_x = False
        self._eyedropper_active = False
        self._gizmos_enabled = True
        self._hand_rig_drag_ready = False
        self._active_finger_idx = 0
        self._finger_shift = False
        self._transparent_bg = False
        self._hover_info: GizmoHoverInfo | None = None
        self._theme = "dark_studio"
        self._bg_color = "#1D1F24"
        self._drop_hover = False
        self._toast_text = ""
        self._idle_polls = 0

        self.setMinimumSize(180, 180)
        self.setMouseTracking(True)
        self.setFocusPolicy(CLICK_FOCUS)
        self.setAcceptDrops(True)

        self._coalesce_timer = QTimer(self)
        self._coalesce_timer.setSingleShot(True)
        self._coalesce_timer.setInterval(12)
        self._coalesce_timer.timeout.connect(self._flush_drag)

        self._resize_timer = QTimer(self)
        self._resize_timer.setSingleShot(True)
        self._resize_timer.setInterval(40)
        self._resize_timer.timeout.connect(self._flush_resize)

        self._hover_timer = QTimer(self)
        self._hover_timer.setSingleShot(True)
        self._hover_timer.setInterval(16)
        self._hover_timer.timeout.connect(self._flush_hover_move)

        self._probe_timer = QTimer(self)
        self._probe_timer.setSingleShot(True)
        self._probe_timer.setInterval(16)
        self._probe_timer.timeout.connect(self._flush_eyedropper_probe)

        self._toast_timer = QTimer(self)
        self._toast_timer.setSingleShot(True)
        self._toast_timer.timeout.connect(self._clear_toast)

        self._fade_timer = QTimer(self)
        self._fade_timer.setInterval(16)
        self._fade_timer.timeout.connect(self._tick_fade)

        self._poll_timer = QTimer(self)
        self._poll_timer.setInterval(16)
        self._poll_timer.timeout.connect(self._poll_frame)
        self._poll_timer.start()

    def wake_poll(self) -> None:
        self._idle_polls = 0
        if self._poll_timer.interval() != 16:
            self._poll_timer.setInterval(16)
        if not self._poll_timer.isActive():
            self._poll_timer.start()

    def show_toast(self, msg: str, duration_ms: int = 1800) -> None:
        self._toast_text = str(msg)
        self._toast_timer.start(max(400, int(duration_ms)))
        self.update()

    def _clear_toast(self) -> None:
        self._toast_text = ""
        self.update()

    def start_timers(self) -> None:
        self.wake_poll()

    def stop_timers(self) -> None:
        self._poll_timer.stop()
        self._coalesce_timer.stop()
        self._resize_timer.stop()
        self._hover_timer.stop()
        self._probe_timer.stop()
        self._toast_timer.stop()
        self._fade_timer.stop()

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        self.update()

    def set_camera_locked(self, locked: bool) -> None:
        self._camera_locked = locked

    def set_flip_h(self, flip_h: bool) -> None:
        self._flip_h = bool(flip_h)

    def set_invert_orbit_x(self, invert: bool) -> None:
        self._invert_orbit_x = bool(invert)

    def set_hand_rig_drag_state(self, ready: bool, finger_idx: int) -> None:
        self._hand_rig_drag_ready = bool(ready)
        self._active_finger_idx = max(0, min(4, int(finger_idx)))

    def set_gizmos_enabled(self, enabled: bool) -> None:
        self._gizmos_enabled = bool(enabled)
        if not self._gizmos_enabled:
            self._hover_info = None
            if self._drag_mode == "gizmo":
                self._drag_mode = "none"
            try:
                self._bridge.gizmo_pointer_leave()
            except FormCoreError:
                pass
            self.update()

    def set_transparent_bg(self, enabled: bool) -> None:
        self._transparent_bg = bool(enabled)
        self.setAttribute(WA_TRANSLUCENT_BG, self._transparent_bg)
        self.setAutoFillBackground(not self._transparent_bg)
        self.update()

    def set_eyedropper_active(self, active: bool) -> None:
        self._eyedropper_active = active
        self.setCursor(CURSOR_CROSS if active else CURSOR_ARROW)

    def set_bg_hex(self, hex_str: str) -> None:
        self._bg_color = hex_str
        self.update()

    def _dpr(self) -> float:
        try:
            return max(1.0, float(self.devicePixelRatioF()))
        except Exception:
            return 1.0

    def dragEnterEvent(self, ev: object) -> None:
        paths = mime_urls_to_paths(ev.mimeData() if hasattr(ev, "mimeData") else None)
        if any(p.suffix.lower() in (MESH_EXTS | HDRI_EXTS | PNG_EXTS) for p in paths):
            self._drop_hover = True
            self.update()
            if hasattr(ev, "acceptProposedAction"):
                ev.acceptProposedAction()  # type: ignore[attr-defined]

    def dragLeaveEvent(self, _ev: object) -> None:
        self._drop_hover = False
        self.update()

    def dropEvent(self, ev: object) -> None:
        self._drop_hover = False
        self.update()
        paths = [
            p
            for p in mime_urls_to_paths(ev.mimeData() if hasattr(ev, "mimeData") else None)
            if p.suffix.lower() in (MESH_EXTS | HDRI_EXTS | PNG_EXTS)
        ]
        if paths:
            if hasattr(ev, "acceptProposedAction"):
                ev.acceptProposedAction()  # type: ignore[attr-defined]
            self._on_files_dropped(paths)

    def event(self, ev: object) -> bool:
        etype = ev.type() if hasattr(ev, "type") else None
        if etype in (EVENT_SHORTCUT_OVERRIDE, EVENT_KEY_PRESS, EVENT_KEY_RELEASE):
            if hasattr(ev, "key") and ev.key() == KEY_ALT:
                # Suppress Windows/Qt Alt-menu focus steal during Alt+Drag Key orbit.
                ev.accept()  # type: ignore[attr-defined]
                return True
        return super().event(ev)  # type: ignore[arg-type]

    def keyPressEvent(self, ev: object) -> None:
        key = ev.key() if hasattr(ev, "key") else None
        shift, _alt, ctrl = event_modifiers(ev)
        self.wake_poll()
        if key == KEY_SPACE:
            self._space_held = True
        elif key == KEY_G:
            self._on_hotkey("g", shift)
        elif key == KEY_M:
            self._on_hotkey("m", shift)
        elif key == KEY_I:
            self._on_hotkey("i", shift)
        elif key == KEY_R:
            self._on_hotkey("reset_cam", shift)
        elif key == KEY_ESCAPE:
            self._on_hotkey("esc", shift)
        elif key == KEY_S:
            self._on_hotkey("s", shift)
        elif ctrl and key == KEY_Z:
            self._on_hotkey("undo", shift)
        elif ctrl and key == KEY_Y:
            self._on_hotkey("redo", shift)
        elif key == KEY_1:
            self._on_hotkey("slot0", shift)
        elif key == KEY_2:
            self._on_hotkey("slot1", shift)
        elif key == KEY_3:
            self._on_hotkey("slot2", shift)
        else:
            super().keyPressEvent(ev)  # type: ignore[arg-type]

    def keyReleaseEvent(self, ev: object) -> None:
        key = ev.key() if hasattr(ev, "key") else None
        if key == KEY_SPACE:
            self._space_held = False
        super().keyReleaseEvent(ev)  # type: ignore[arg-type]

    def resizeEvent(self, ev: object) -> None:
        super().resizeEvent(ev)  # type: ignore[arg-type]
        dpr = self._dpr()
        w = max(64, int(round(self.width() * dpr)))
        h = max(64, int(round(self.height() * dpr)))
        self._pending_resize = (w, h, dpr)
        self.wake_poll()
        if not self._resize_timer.isActive():
            self._resize_timer.start()

    def _flush_resize(self) -> None:
        if self._pending_resize is None:
            return
        w, h, dpr = self._pending_resize
        self._pending_resize = None
        try:
            self._bridge.resize(w, h, dpr)
        except FormCoreError:
            pass

    def enterEvent(self, _ev: object) -> None:
        if not self._gizmos_enabled:
            return
        try:
            self._bridge.gizmo_pointer_move(
                self.width() * 0.5,
                self.height() * 0.5,
                max(1.0, float(self.width())),
                max(1.0, float(self.height())),
            )
            self._start_fade_if_needed()
        except FormCoreError:
            pass

    def leaveEvent(self, _ev: object) -> None:
        self._hover_info = None
        try:
            self._bridge.gizmo_pointer_leave()
            self._start_fade_if_needed()
        except FormCoreError:
            pass
        self.update()

    def _start_fade_if_needed(self) -> None:
        if not self._fade_timer.isActive():
            self._fade_timer.start()

    def _tick_fade(self) -> None:
        try:
            animating = self._bridge.gizmo_tick_fade(16.0)
            if not animating:
                self._fade_timer.stop()
        except FormCoreError:
            self._fade_timer.stop()

    def _refresh_hover_info(self) -> None:
        try:
            self._hover_info = self._bridge.gizmo_get_hover_info(
                max(1.0, float(self.width())), max(1.0, float(self.height()))
            )
        except FormCoreError:
            self._hover_info = None
        self.update()

    def mousePressEvent(self, ev: object) -> None:
        x, y = event_pos_f(ev)
        self._last_pos = (x, y)
        w = max(1.0, float(self.width()))
        h = max(1.0, float(self.height()))
        btn = ev.button() if hasattr(ev, "button") else LEFT_BUTTON
        shift, alt, ctrl = event_modifiers(ev)
        self.wake_poll()

        if self._eyedropper_active and btn == LEFT_BUTTON:
            dpr = self._dpr()
            try:
                px = self._bridge.pick_pixel(int(x * dpr), int(y * dpr))
                if px.valid:
                    self._on_pixel_picked(px, True, shift)
            except FormCoreError:
                pass
            return

        if btn == RIGHT_BUTTON:
            if not self._gizmos_enabled:
                return
            try:
                hit = self._bridge.gizmo_pointer_down(x, y, w, h, 2, shift, alt, ctrl)
                if hit >= 0:
                    self._open_gizmo_context_menu(ev, hit)
            except FormCoreError:
                pass
            return

        if btn == LEFT_BUTTON and ctrl and alt:
            try:
                self._bridge.begin_gesture()
                self._bridge.gizmo_place_highlight(x, y, w, h)
                self._drag_mode = "highlight"
                self._start_fade_if_needed()
                self._on_native_changed()
            except FormCoreError:
                pass
            return

        if self._gizmos_enabled and not self._space_held:
            try:
                hit = self._bridge.gizmo_pointer_down(x, y, w, h, 0, shift, alt, ctrl)
                if hit >= 0:
                    self._drag_mode = "gizmo"
                    self._refresh_hover_info()
                    self._start_fade_if_needed()
                    return
            except FormCoreError:
                pass

        if btn == LEFT_BUTTON and self._hand_rig_drag_ready and not alt and not ctrl and not self._space_held:
            self._drag_mode = "finger"
            self._finger_shift = bool(shift)
            try:
                self._bridge.begin_gesture()
            except FormCoreError:
                self._drag_mode = "none"
            return

        if btn == MIDDLE_BUTTON or (btn == LEFT_BUTTON and (self._space_held or shift)):
            if self._camera_locked:
                self._drag_mode = "none"
                self.show_toast("Camera is locked")
                return
            self._drag_mode = "pan"
            try:
                self._bridge.begin_gesture()
            except FormCoreError:
                self._drag_mode = "none"
            return

        if btn == LEFT_BUTTON and ctrl and not alt:
            if self._camera_locked:
                self._drag_mode = "none"
                self.show_toast("Camera is locked")
                return
            self._drag_mode = "zoom"
            try:
                self._bridge.begin_gesture()
            except FormCoreError:
                self._drag_mode = "none"
            return

        if self._camera_locked:
            self._drag_mode = "none"
            self.show_toast("Camera is locked")
            return
        self._drag_mode = "orbit"
        try:
            self._bridge.begin_gesture()
        except FormCoreError:
            pass

    def _open_gizmo_context_menu(self, ev: object, light_idx: int) -> None:
        menu = QMenu(self)
        act_solo = menu.addAction("Toggle Solo (S)")
        act_mute = menu.addAction("Toggle Mute")
        menu.addSeparator()
        kind_actions = {
            menu.addAction(f"Type: {label}"): code for code, label in KIND_LABELS.items()
        }
        if hasattr(ev, "globalPosition"):
            gpos = ev.globalPosition().toPoint()  # type: ignore[attr-defined]
        elif hasattr(ev, "globalPos"):
            gpos = ev.globalPos()  # type: ignore[attr-defined]
        else:
            gx, gy = event_pos_f(ev)
            gpos = self.mapToGlobal(QPoint(int(round(gx)), int(round(gy))))
        chosen = exec_menu(menu, gpos)
        try:
            if chosen == act_solo:
                self._bridge.gizmo_toggle_solo(light_idx)
                self._on_native_changed()
            elif chosen == act_mute:
                self._bridge.gizmo_toggle_mute(light_idx)
                self._on_native_changed()
            elif chosen in kind_actions:
                self._bridge.gizmo_set_kind(light_idx, kind_actions[chosen])
                self._on_native_changed()
        except FormCoreError:
            pass

    def mouseMoveEvent(self, ev: object) -> None:
        x, y = event_pos_f(ev)
        w = max(1.0, float(self.width()))
        h = max(1.0, float(self.height()))
        shift, alt, ctrl = event_modifiers(ev)
        self.wake_poll()

        if self._eyedropper_active and self._drag_mode == "none":
            dpr = self._dpr()
            self._pending_probe = (int(x * dpr), int(y * dpr))
            if not self._probe_timer.isActive():
                self._probe_timer.start()
            return

        if self._drag_mode in ("orbit", "pan", "zoom", "finger") and self._last_pos is not None:
            dx = x - self._last_pos[0]
            dy = y - self._last_pos[1]
            self._last_pos = (x, y)
            if self._drag_mode == "finger":
                self._finger_shift = bool(shift)
            self._pending_dx += dx
            self._pending_dy += dy
            if not self._coalesce_timer.isActive():
                self._coalesce_timer.start()
            return

        self._last_pos = (x, y)
        if self._drag_mode == "highlight":
            try:
                self._bridge.gizmo_place_highlight(x, y, w, h)
                self._start_fade_if_needed()
            except FormCoreError:
                pass
            return

        if not self._gizmos_enabled:
            return
        if self._drag_mode == "gizmo":
            try:
                changed = self._bridge.gizmo_pointer_move(x, y, w, h, shift, alt, ctrl)
                if changed:
                    self._refresh_hover_info()
                    self._start_fade_if_needed()
            except FormCoreError:
                pass
            return
        self._pending_hover = (x, y, w, h, shift, alt, ctrl)
        if not self._hover_timer.isActive():
            self._hover_timer.start()

    def _flush_hover_move(self) -> None:
        if self._pending_hover is None or not self._gizmos_enabled:
            return
        x, y, w, h, shift, alt, ctrl = self._pending_hover
        self._pending_hover = None
        try:
            changed = self._bridge.gizmo_pointer_move(x, y, w, h, shift, alt, ctrl)
            if changed:
                self._refresh_hover_info()
                self._start_fade_if_needed()
        except FormCoreError:
            pass

    def _flush_eyedropper_probe(self) -> None:
        if self._pending_probe is None or not self._eyedropper_active:
            return
        px_x, px_y = self._pending_probe
        self._pending_probe = None
        try:
            px = self._bridge.pick_pixel(px_x, px_y)
            if px.valid:
                self._on_pixel_picked(px, False, False)
        except FormCoreError:
            pass

    def mouseReleaseEvent(self, _ev: object) -> None:
        self._flush_drag()
        prev_mode = self._drag_mode
        try:
            if prev_mode == "gizmo":
                self._bridge.gizmo_pointer_up()
                self._refresh_hover_info()
                self._start_fade_if_needed()
                self._on_native_changed()
            elif prev_mode in ("orbit", "pan", "zoom", "highlight", "finger"):
                self._bridge.commit_gesture()
                self._on_native_changed()
        except FormCoreError:
            pass
        self._drag_mode = "none"
        self._finger_shift = False
        self._last_pos = None
        self.wake_poll()

    def mouseDoubleClickEvent(self, ev: object) -> None:
        x, y = event_pos_f(ev)
        w = max(1.0, float(self.width()))
        h = max(1.0, float(self.height()))
        try:
            if self._gizmos_enabled:
                hit = self._bridge.gizmo_pointer_down(x, y, w, h, 0, False, False, False)
                self._bridge.gizmo_pointer_up()
                if hit >= 0:
                    self._bridge.gizmo_toggle_solo(hit)
                    self._on_native_changed()
                    return
            if not self._camera_locked:
                self._bridge.camera_reset()
                self._on_native_changed()
        except FormCoreError:
            pass

    def wheelEvent(self, ev: object) -> None:
        delta = wheel_delta_y(ev)
        self.wake_poll()
        try:
            if (
                self._gizmos_enabled
                and self._hover_info is not None
                and (
                    self._hover_info.dragging_light_idx >= 0
                    or self._hover_info.hovered_light_idx >= 0
                )
            ):
                self._bridge.gizmo_scroll_intensity(delta)
                self._refresh_hover_info()
                self._on_native_changed()
                return
            if not self._camera_locked:
                self._bridge.camera_zoom(delta * 0.35)
                self._on_native_changed()
            else:
                self.show_toast("Camera is locked")
        except FormCoreError:
            pass

    def _flush_drag(self) -> None:
        if abs(self._pending_dx) < 1e-4 and abs(self._pending_dy) < 1e-4:
            return
        dx = self._pending_dx
        dy = self._pending_dy
        self._pending_dx = 0.0
        self._pending_dy = 0.0
        try:
            if self._drag_mode == "pan":
                self._bridge.camera_pan(-dx * 0.004, dy * 0.004)
            elif self._drag_mode == "zoom":
                self._bridge.camera_zoom(-dy * 0.025)
            elif self._drag_mode == "finger":
                delta = (dx if self._finger_shift else dy) * 0.008
                self._bridge.hand_finger_drag(
                    self._active_finger_idx,
                    delta,
                    self._finger_shift,
                )
            elif self._drag_mode == "orbit":
                d_yaw, d_pitch = compute_orbit_delta_rad(
                    dx,
                    dy,
                    flip_h=self._flip_h,
                    invert_orbit_x=self._invert_orbit_x,
                )
                self._bridge.camera_orbit(d_yaw, d_pitch)
        except FormCoreError:
            pass

    def _poll_frame(self) -> None:
        try:
            res = self._bridge.poll_frame_zero_copy()
        except FormCoreError:
            return
        if res is None:
            self._idle_polls += 1
            if self._idle_polls > 30 and self._poll_timer.interval() < 120:
                self._poll_timer.setInterval(120)
            return
        self._idle_polls = 0
        if self._poll_timer.interval() != 16:
            self._poll_timer.setInterval(16)
        _seq, w, h, stride, mv = res
        try:
            img = QImage(mv, w, h, stride, IMAGE_FORMAT_RGBA8888)
        except TypeError:
            img = QImage(bytes(mv), w, h, stride, IMAGE_FORMAT_RGBA8888)
        img.setDevicePixelRatio(self._dpr())
        self._pixmap = QPixmap.fromImage(img)
        self.update()

    def paintEvent(self, _ev: object) -> None:
        c = get_palette(self._theme)
        painter = QPainter(self)
        if not self._transparent_bg:
            painter.fillRect(self.rect(), QColor(self._bg_color))
        if self._pixmap is not None:
            painter.drawPixmap(self.rect(), self._pixmap)

        if self._drop_hover:
            painter.setPen(QPen(QColor(c["accent_primary"]), 2.0))
            painter.setBrush(NO_BRUSH)
            painter.drawRoundedRect(QRectF(2.0, 2.0, max(4.0, self.width() - 4.0), max(4.0, self.height() - 4.0)), 6.0, 6.0)

        info = self._hover_info
        if info is not None and info.visible:
            txt = ""
            if info.dragging_light_idx >= 0:
                txt = f"{info.intensity_pct}%"
            elif info.hovered_light_idx >= 0:
                kind_name = KIND_LABELS.get(info.kind, "Light")
                occ = " · Back" if info.occluded else ""
                txt = f"{kind_name} · {info.kelvin}K · {info.intensity_pct}%{occ}"
            if txt:
                painter.setRenderHint(ANTIALIASING, True)
                painter.setFont(make_inter_font(11, FONT_WEIGHT_SEMIBOLD, tabular=True))
                fm = painter.fontMetrics()
                tw = text_width(fm, txt) + 14
                th = 22
                rx = max(4, min(self.width() - tw - 4, int(info.screen_x - tw * 0.5)))
                ry = max(42, int(info.screen_y - 28))
                painter.setPen(QColor(c["border_strong"]))
                painter.setBrush(QColor(c["bg_surface"]))
                painter.drawRoundedRect(rx, ry, tw, th, 4, 4)
                painter.setPen(QColor(c["text_primary"]))
                painter.drawText(rx, ry, tw, th, ALIGN_CENTER, txt)

        if self._toast_text:
            painter.setRenderHint(ANTIALIASING, True)
            painter.setFont(make_inter_font(11, FONT_WEIGHT_SEMIBOLD))
            fm_t = painter.fontMetrics()
            tw = min(self.width() - 16, text_width(fm_t, self._toast_text) + 18)
            th = 24
            tx = max(8, (self.width() - tw) // 2)
            ty = 48
            painter.setPen(QColor(c["accent_primary"]))
            painter.setBrush(QColor(c["bg_surface"]))
            painter.drawRoundedRect(tx, ty, tw, th, 4, 4)
            painter.setPen(QColor(c["text_primary"]))
            painter.drawText(tx, ty, tw, th, ALIGN_CENTER, self._toast_text)


class _OverlayStage(QWidget):
    """Resize-aware overlay container keeping ViewportWidget full-bleed underneath floating UI."""

    def __init__(self, on_layout: Callable[[], None], parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("OverlayStage")
        self.setAttribute(WA_STYLED_BG, True)
        self._on_layout = on_layout

    def resizeEvent(self, ev: object) -> None:
        super().resizeEvent(ev)  # type: ignore[arg-type]
        self._on_layout()


class HeliodonDocker(KritaDockBase):
    """Embedded Krita docker (`320px` min, mobile overlay + full 5-tab PC parity)."""

    _png_job_ready = pyqtSignal(str, object, str)

    def __init__(self) -> None:
        super().__init__()
        self.setWindowTitle("Heliodon")
        self.setMinimumWidth(320)
        ensure_inter_fonts_loaded()

        self._data_dir = default_data_dir()
        self._data_dir.mkdir(parents=True, exist_ok=True)
        self._presets_dir = self._data_dir / "presets"
        self._presets_dir.mkdir(parents=True, exist_ok=True)
        self._hand_poses_dir = hand_poses_dir(self._data_dir)
        self._hand_poses_dir.mkdir(parents=True, exist_ok=True)

        self._prefs = KritaUiPrefs.load(self._data_dir)
        self._theme = self._prefs.theme
        self._mode = self._prefs.mode
        self._eyedropper_on = False
        self._overlay_active = False
        self._canvas_overlay: CanvasOverlayWindow | None = None
        self._pending_snap_job: tuple[int, str, float] | None = None
        self._png_job_in_flight = False
        self._png_worker_thread: threading.Thread | None = None
        self._shutting_down = False
        self._presets_dirty = True
        self._models_dirty = True
        self._hand_poses_dirty = True
        self._cached_presets: list[dict[str, Any]] = []
        self._cached_user_models = []
        self._cached_custom_hand_poses: list[dict[str, Any]] = []
        self._pending_scalars: dict[int, float] = {}
        self._pending_patch: Any = None
        self._gesture_active = False
        self.destroyed.connect(self._shutdown_bridge)

        self._scalar_timer = QTimer(self)
        self._scalar_timer.setSingleShot(True)
        self._scalar_timer.setInterval(12)
        self._scalar_timer.timeout.connect(self._flush_pending_scalars)

        self._patch_timer = QTimer(self)
        self._patch_timer.setSingleShot(True)
        self._patch_timer.setInterval(12)
        self._patch_timer.timeout.connect(self._flush_pending_patch)

        self._prefs_save_timer = QTimer(self)
        self._prefs_save_timer.setSingleShot(True)
        self._prefs_save_timer.setInterval(200)
        self._prefs_save_timer.timeout.connect(self._save_prefs)

        self._sync_write_timer = QTimer(self)
        self._sync_write_timer.setSingleShot(True)
        self._sync_write_timer.setInterval(150)
        self._sync_write_timer.timeout.connect(self._flush_live_sync_write)

        self._watch_debounce = QTimer(self)
        self._watch_debounce.setSingleShot(True)
        self._watch_debounce.setInterval(150)
        self._watch_debounce.timeout.connect(self._on_fs_watch_debounced)

        self._session_watch_debounce = QTimer(self)
        self._session_watch_debounce.setSingleShot(True)
        self._session_watch_debounce.setInterval(120)
        self._session_watch_debounce.timeout.connect(self._on_session_watch_debounced)

        self._bridge = FormCoreBridge(
            width_px=320, height_px=480, dpr=1.0, data_dir=self._data_dir
        )
        self._session_bridge = KritaSessionBridge(self._bridge, self._data_dir)
        self._mutator = StateMutator(
            self._bridge,
            on_local_write=lambda rev: self._session_bridge.record_local_write(rev),
        )

        # Seed persisted mode/theme/live_sync into FormCore initial state
        try:
            init_st = self._bridge.export_state()
            init_st.setdefault("ui", {})["mode"] = self._mode
            init_st["ui"]["theme"] = self._theme
            init_st.setdefault("sync_meta", {})["live_sync_enabled"] = self._prefs.live_sync_enabled
            self._bridge.apply_state(init_st)
            if self._prefs.live_sync_enabled:
                self._bridge.session_sync_read()
        except FormCoreError:
            pass

        self._root = QWidget()
        self._root.setObjectName("HeliodonRoot")
        self._root.setAttribute(WA_STYLED_BG, True)
        self.setWidget(self._root)

        root_layout = QVBoxLayout(self._root)
        root_layout.setContentsMargins(0, 0, 0, 0)
        root_layout.setSpacing(0)

        self._stage = _OverlayStage(self._layout_overlays, self._root)
        root_layout.addWidget(self._stage, 1)

        # 0. Dock placeholder card shown only while Canvas Overlay Mode is active
        self._overlay_placeholder = QWidget(self._root)
        self._overlay_placeholder.setObjectName("OverlayDockPlaceholder")
        self._overlay_placeholder.setAttribute(WA_STYLED_BG, True)
        self._overlay_placeholder.setVisible(False)
        ph_lay = QVBoxLayout(self._overlay_placeholder)
        ph_lay.setContentsMargins(16, 16, 16, 16)
        ph_lay.addStretch(1)
        ph_card = QFrame(self._overlay_placeholder)
        ph_card.setObjectName("OverlayDockCard")
        ph_card.setAttribute(WA_STYLED_BG, True)
        card_lay = QVBoxLayout(ph_card)
        card_lay.setContentsMargins(14, 14, 14, 14)
        card_lay.setSpacing(8)
        ph_title = QLabel("Canvas Overlay Active")
        ph_title.setAlignment(ALIGN_CENTER)
        ph_title.setFont(make_inter_font(13, FONT_WEIGHT_SEMIBOLD))
        ph_sub = QLabel("3D model is floating over the Krita canvas.")
        ph_sub.setObjectName("MutedHint")
        ph_sub.setAlignment(ALIGN_CENTER)
        ph_sub.setWordWrap(True)
        self._btn_return_dock = QPushButton("Return to Dock")
        self._btn_return_dock.setObjectName("PrimaryButton")
        self._btn_return_dock.setCursor(CURSOR_POINTING)
        self._btn_return_dock.clicked.connect(self._exit_canvas_overlay)
        self._btn_toggle_click_through = QPushButton("Enable Click-Through")
        self._btn_toggle_click_through.setObjectName("SecondaryButton")
        self._btn_toggle_click_through.setCursor(CURSOR_POINTING)
        self._btn_toggle_click_through.clicked.connect(self._toggle_overlay_click_through_from_dock)
        card_lay.addWidget(ph_title)
        card_lay.addWidget(ph_sub)
        card_lay.addWidget(self._btn_toggle_click_through)
        card_lay.addWidget(self._btn_return_dock)
        ph_lay.addWidget(ph_card)
        ph_lay.addStretch(1)
        root_layout.addWidget(self._overlay_placeholder, 1)

        # 1. Full-bleed 3D Viewport
        self._viewport = ViewportWidget(
            self._bridge,
            self._on_pixel_picked,
            self._on_viewport_hotkey,
            self._on_viewport_native_changed,
            self._on_files_dropped,
            parent=self._stage,
        )
        self._viewport.set_invert_orbit_x(self._prefs.invert_orbit_x)

        # 2. Optional 12px #808080 Calibration Frame
        self._gray_frame = GrayCalibrationFrame(self._stage)

        # 3. Floating Top Bar & Strips
        self._top_bar = AtelierTopBar(self._stage)
        self._top_bar.open_model_switcher.connect(self._open_model_popover)
        self._top_bar.undo_clicked.connect(self._on_undo)
        self._top_bar.redo_clicked.connect(self._on_redo)
        self._top_bar.gizmos_toggled.connect(self._toggle_gizmos)
        self._top_bar.eyedropper_toggled.connect(self._toggle_eyedropper)
        self._top_bar.open_studio_menu.connect(self._open_studio_menu)

        self._sample_strip = SamplePreviewStrip(self._stage)
        self._sample_strip.apply_clicked.connect(self._on_sample_apply)
        self._sample_strip.undo_clicked.connect(self._on_sample_undo)
        self._sample_strip.dismiss_clicked.connect(self._dismiss_sample_strip)

        self._eyedropper_strip = EyedropperStrip(self._stage)
        self._eyedropper_strip.copy_clicked.connect(self._copy_text_to_clipboard)
        self._eyedropper_strip.clear_clicked.connect(self._on_eyedropper_closed)

        self._paste_ref_strip = PasteRefStrip(self._stage)
        self._paste_ref_strip.set_opacity(self._prefs.ref_opacity_pct)
        self._paste_ref_strip.opacity_changed.connect(self._on_ref_opacity_changed)
        self._paste_ref_strip.paste_requested.connect(lambda: self._begin_async_snapshot("paste"))
        self._paste_ref_strip.stamp_requested.connect(lambda: self._begin_async_snapshot("stamp"))
        self._paste_ref_strip.copy_requested.connect(lambda: self._begin_async_snapshot("copy"))
        self._paste_ref_strip.save_requested.connect(lambda: self._begin_async_snapshot("save"))
        self._paste_ref_strip.copy_contact_sheet_requested.connect(lambda: self._begin_async_snapshot("contact_copy"))
        self._paste_ref_strip.save_contact_sheet_requested.connect(lambda: self._begin_async_snapshot("contact_save"))
        self._paste_ref_strip.paste_contact_sheet_requested.connect(lambda: self._begin_async_snapshot("contact_paste"))
        self._paste_ref_strip.load_png_card_requested.connect(self._on_load_png_card_dialog)
        self._paste_ref_strip.dismiss_clicked.connect(self._dismiss_paste_strip)

        # 4. Floating Value HUD (visible when sheet collapsed and enabled)
        self._value_hud = AtelierValueHud(self._stage)
        self._value_hud.value_mode_selected.connect(self._on_hud_value_mode)
        self._value_hud.squint_toggled.connect(self._toggle_squint)
        self._value_hud.terminator_toggled.connect(self._toggle_terminator)
        self._value_hud.gray_backdrop_toggled.connect(self._toggle_gray_backdrop)

        # 5. 3-Detent Bottom Sheet
        self._sheet = AtelierInspectorSheet(self._stage)
        self._sheet.set_active_tab(self._prefs.active_tab)
        self._sheet.geometry_tick.connect(self._relayout_active_host)
        self._sheet.detent_changed.connect(self._on_detent_changed)
        self._sheet.ui_mode_changed.connect(self._on_sheet_mode_changed)
        self._sheet.active_tab_changed.connect(self._on_sheet_tab_changed)
        self._sheet.sample_canvas_requested.connect(self._on_sample_canvas)
        self._sheet.paste_ref_requested.connect(lambda: self._begin_async_snapshot("paste"))
        self._sheet.paste_strip_toggled.connect(self._toggle_paste_strip)
        self._sheet.canvas_overlay_toggled.connect(self._toggle_canvas_overlay)
        self._sheet.snapshot_requested.connect(self._begin_async_snapshot)
        self._sheet.state_patch_requested.connect(self._on_state_patch)
        self._sheet.fast_param_f32_requested.connect(self._on_fast_param_f32)
        self._sheet.light_solo_toggled.connect(self._on_light_solo_toggled)
        self._sheet.gesture_started.connect(self._on_gesture_started)
        self._sheet.gesture_finished.connect(self._on_gesture_finished)
        self._sheet.asset_selected.connect(self._on_select_asset)
        self._sheet.import_mesh_requested.connect(self._on_import_mesh_dialog)
        self._sheet.import_hdri_requested.connect(self._on_import_hdri_dialog)
        self._sheet.gobo_png_import_requested.connect(self._on_import_gobo_png_dialog)
        self._sheet.gobo_png_clear_requested.connect(self._on_clear_gobo_png)
        self._sheet.matcap_png_import_requested.connect(self._on_import_matcap_png_dialog)
        self._sheet.matcap_png_clear_requested.connect(self._on_clear_matcap_png)
        self._sheet.png_card_load_requested.connect(self._on_load_png_card_dialog)
        self._sheet.delete_user_model_requested.connect(self._on_delete_user_model)
        self._sheet.camera_slot_save_requested.connect(self._on_save_camera_slot)
        self._sheet.camera_slot_recall_requested.connect(self._on_recall_camera_slot)
        self._sheet.preset_save_requested.connect(self._on_save_preset)
        self._sheet.preset_load_requested.connect(self._on_load_preset)
        self._sheet.preset_delete_requested.connect(self._on_delete_preset)
        self._sheet.preset_export_json_requested.connect(self._on_export_presets_json)
        self._sheet.preset_import_json_requested.connect(self._on_import_presets_json)
        self._sheet.hand_preset_requested.connect(self._on_apply_hand_preset)
        self._sheet.hand_reset_requested.connect(self._on_reset_hand_pose)
        self._sheet.holding_prop_requested.connect(self._on_holding_prop_requested)
        self._sheet.custom_hand_pose_save_requested.connect(self._on_save_custom_hand_pose)
        self._sheet.custom_hand_pose_apply_requested.connect(self._on_apply_custom_hand_pose)
        self._sheet.custom_hand_pose_delete_requested.connect(self._on_delete_custom_hand_pose)

        # 6. In-Docker Popovers
        self._model_popover = ModelSwitcherPopover(self._stage)
        self._model_popover.asset_selected.connect(self._on_select_asset)
        self._model_popover.delete_user_model_requested.connect(self._on_delete_user_model)
        self._model_popover.import_requested.connect(self._on_import_mesh_dialog)

        self._studio_menu = StudioMenuPopover(self._stage)
        self._studio_menu.open_guides.connect(self._open_guides_popover)
        self._studio_menu.toggle_flip_h.connect(self._toggle_flip_h)
        self._studio_menu.toggle_cam_lock.connect(self._toggle_cam_lock)
        self._studio_menu.toggle_invert_orbit_x.connect(self._toggle_invert_orbit_x)
        self._studio_menu.toggle_gray_backdrop.connect(self._toggle_gray_backdrop)
        self._studio_menu.toggle_gray_frame.connect(self._toggle_gray_frame)
        self._studio_menu.toggle_value_hud.connect(self._toggle_value_hud)
        self._studio_menu.toggle_theme.connect(self._toggle_theme)
        self._studio_menu.toggle_ui_mode.connect(self._toggle_ui_mode)
        self._studio_menu.reset_camera.connect(self._on_reset_camera)
        self._studio_menu.reset_scene.connect(self._on_reset_scene)

        self._guides_popover = GuidesPopover(self._stage)
        self._guides_popover.state_patch_requested.connect(self._on_state_patch)
        self._guides_popover.fast_param_f32_requested.connect(self._on_fast_param_f32)
        self._guides_popover.gesture_started.connect(self._on_gesture_started)
        self._guides_popover.gesture_finished.connect(self._on_gesture_finished)

        self._snap_timer = QTimer(self)
        self._snap_timer.setInterval(15)
        self._snap_timer.timeout.connect(self._poll_async_snapshot)
        self._png_job_ready.connect(self._on_png_job_ready)

        self._setup_watchers()
        self._apply_theme_and_mode()
        self._sheet.set_detent(self._prefs.detent, max(480, self.height()), animate=False)
        self._sync_ui_from_bridge()
        self._layout_overlays()

    # ------------------------------------------------------------------
    # Overlay Geometry Management
    # ------------------------------------------------------------------
    def _relayout_active_host(self) -> None:
        if self._overlay_active and self._canvas_overlay is not None:
            self._canvas_overlay.relayout()
        else:
            self._layout_overlays()

    def _layout_overlays(self) -> None:
        if self._overlay_active:
            self._value_hud.setVisible(False)
            if self._canvas_overlay is not None:
                self._canvas_overlay.relayout()
            return
        w = max(320, self._stage.width())
        h = max(240, self._stage.height())

        self._viewport.setGeometry(0, 0, w, h)
        self._gray_frame.setGeometry(0, 0, w, h)
        self._top_bar.setGeometry(0, 4, w, 38)

        top_y = 44
        if self._sample_strip.isVisible():
            self._sample_strip.setGeometry(8, top_y, w - 16, 34)
            top_y += 38
        if self._eyedropper_strip.isVisible():
            self._eyedropper_strip.setGeometry(8, top_y, w - 16, 34)
            top_y += 38
        if self._paste_ref_strip.isVisible():
            self._paste_ref_strip.setGeometry(8, top_y, w - 16, 36)

        self._sheet.sync_stage_height(h)
        sheet_h = self._sheet.current_height()
        sheet_y = max(42, h - sheet_h)
        self._sheet.setGeometry(0, sheet_y, w, h - sheet_y)

        show_hud = (
            self._prefs.value_hud_visible
            and self._sheet.detent() == "collapsed"
            and sheet_h <= self._sheet.collapsed_height() + 4
        )
        self._value_hud.setVisible(show_hud)
        if show_hud:
            self._value_hud.adjustSize()
            hint = self._value_hud.sizeHint()
            hud_w = min(w - 12, max(180, hint.width()))
            hud_h = max(34, hint.height())
            hud_x = max(6, (w - hud_w) // 2)
            hud_y = max(46, sheet_y - hud_h - 8)
            self._value_hud.setGeometry(hud_x, hud_y, hud_w, hud_h)

        self._model_popover.setGeometry(0, 0, w, h)
        self._studio_menu.setGeometry(0, 0, w, h)
        self._guides_popover.setGeometry(0, 0, w, h)

    def _open_model_popover(self) -> None:
        self._studio_menu.hide_popover()
        self._guides_popover.hide_popover()
        try:
            st = self._bridge.export_state()
            asset_id = str(st.get("asset", {}).get("asset_id", "proc_sphere"))
        except FormCoreError:
            asset_id = "proc_sphere"
        self._model_popover.update_data(asset_id, list_user_models(self._data_dir))
        self._model_popover.show_popover()

    def _open_studio_menu(self) -> None:
        self._model_popover.hide_popover()
        self._guides_popover.hide_popover()
        try:
            st = self._bridge.export_state()
        except FormCoreError:
            st = {}
        self._studio_menu.sync_state(
            st, self._prefs.value_hud_visible, self._prefs.invert_orbit_x
        )
        self._studio_menu.show_popover()

    def _open_guides_popover(self) -> None:
        self._model_popover.hide_popover()
        self._studio_menu.hide_popover()
        try:
            st = self._bridge.export_state()
        except FormCoreError:
            st = {}
        self._guides_popover.sync_state(st)
        self._guides_popover.show_popover()

    # ------------------------------------------------------------------
    # State Sync & Persistence
    # ------------------------------------------------------------------
    def _save_prefs(self) -> None:
        try:
            self._prefs.save(self._data_dir)
        except OSError:
            pass

    def _schedule_save_prefs(self) -> None:
        self._prefs_save_timer.start()

    def _schedule_live_sync_write(self) -> None:
        if self._prefs.live_sync_enabled:
            self._sync_write_timer.start()

    def _flush_live_sync_write(self) -> None:
        if not self._prefs.live_sync_enabled:
            return
        try:
            st = self._bridge.export_state()
            rev = int(st.get("sync_meta", {}).get("revision", 0))
            self._bridge.session_sync_write()
            self._session_bridge.record_local_write(rev)
        except FormCoreError:
            pass

    def _on_viewport_native_changed(self) -> None:
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _on_fs_watch_debounced(self) -> None:
        self._presets_dirty = True
        self._models_dirty = True
        self._hand_poses_dirty = True
        self._sync_ui_from_bridge()

    def _on_fs_directory_changed(self, path: str) -> None:
        if self._shutting_down:
            return
        try:
            is_data_root = Path(path).resolve() == self._data_dir.resolve()
        except OSError:
            is_data_root = path == str(self._data_dir)
        if is_data_root:
            if self._prefs.live_sync_enabled:
                self._session_watch_debounce.start()
        else:
            self._watch_debounce.start()

    def _on_session_watch_debounced(self) -> None:
        if self._shutting_down or not self._prefs.live_sync_enabled:
            return
        src = self._session_bridge.check_and_apply_remote()
        if src:
            self._sync_ui_from_bridge()
            self._viewport.wake_poll()
            self._viewport.show_toast("Synced from PC" if src == "desktop_pc" else f"Synced from {src}")

    def _on_fast_param_f32(self, param_id: int, val: float) -> None:
        self._pending_scalars[int(param_id)] = float(val)
        self._viewport.wake_poll()
        if not self._scalar_timer.isActive():
            self._scalar_timer.start()

    def _flush_pending_scalars(self) -> None:
        if not self._pending_scalars:
            return
        items = list(self._pending_scalars.items())
        self._pending_scalars.clear()
        for pid, val in items:
            try:
                self._bridge.set_param_f32(pid, val)
            except FormCoreError:
                pass
        self._viewport.wake_poll()

    def _flush_pending_patch(self) -> None:
        if self._pending_patch is None:
            return
        fn = self._pending_patch
        self._pending_patch = None
        try:
            self._mutator.mutate(fn, record_undo=False)
        except FormCoreError:
            pass
        self._viewport.wake_poll()

    def _on_light_solo_toggled(self, light_idx: int) -> None:
        try:
            self._bridge.gizmo_toggle_solo(int(light_idx))
        except FormCoreError:
            return
        self._viewport.wake_poll()
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _apply_theme_and_mode(self) -> None:
        self._root.setStyleSheet(build_krita_stylesheet(self._theme, self._mode))
        self._viewport.set_theme(self._theme)
        self._top_bar.set_theme(self._theme)
        self._sample_strip.set_theme(self._theme)
        self._eyedropper_strip.set_theme(self._theme)
        self._paste_ref_strip.set_theme(self._theme)
        self._value_hud.set_theme(self._theme)
        self._sheet.set_theme(self._theme)
        self._model_popover.set_theme(self._theme)
        self._studio_menu.set_theme(self._theme)
        self._guides_popover.set_theme(self._theme)
        if self._canvas_overlay is not None:
            self._canvas_overlay.set_theme_and_mode(self._theme, self._mode)

    def _sync_ui_from_bridge(self) -> None:
        try:
            state = self._bridge.export_state()
        except FormCoreError:
            return
        if self._presets_dirty or not self._cached_presets:
            try:
                self._cached_presets = self._bridge.list_presets()
            except FormCoreError:
                self._cached_presets = []
            self._presets_dirty = False
        presets = self._cached_presets

        cur_asset = str(state.get("asset", {}).get("asset_id", ""))
        if (
            cur_asset
            and cur_asset not in ("model1", "model2", "model3", "model4", "model5", "hand_right", "asaro_head")
            and not cur_asset.startswith("proc_")
            and not any(m.asset_id == cur_asset for m in self._cached_user_models)
        ):
            self._models_dirty = True

        if self._models_dirty:
            self._cached_user_models = list_user_models(self._data_dir)
            self._models_dirty = False
        models = self._cached_user_models

        if self._hand_poses_dirty:
            try:
                self._cached_custom_hand_poses = self._bridge.list_custom_hand_poses()
            except FormCoreError:
                self._cached_custom_hand_poses = []
            self._hand_poses_dirty = False

        ui = state.get("ui", {})
        cam = state.get("camera", {})
        live_sync = bool(state.get("sync_meta", {}).get("live_sync_enabled", False))
        if live_sync != self._prefs.live_sync_enabled:
            self._prefs.live_sync_enabled = live_sync
            self._save_prefs()

        new_theme = str(ui.get("theme", self._theme))
        new_mode = str(ui.get("mode", self._mode))
        if new_theme != self._theme or new_mode != self._mode:
            self._theme = new_theme
            self._mode = new_mode
            self._prefs.theme = new_theme
            self._prefs.mode = new_mode
            self._save_prefs()
            self._apply_theme_and_mode()

        gizmos_vis = bool(ui.get("gizmos_visible", True))
        is_matcap = str(state.get("material", {}).get("preset", "matte_clay")) == "matcap"
        eff_gizmos = gizmos_vis and not is_matcap
        gray_bg = bool(ui.get("calibrated_gray_backdrop", False)) or self._theme == "editorial_light"
        self._viewport.set_bg_hex("#808080" if gray_bg else "#1D1F24")
        self._viewport.set_camera_locked(bool(cam.get("locked", False)))
        self._viewport.set_flip_h(bool(cam.get("flip_h", False)))
        self._viewport.set_invert_orbit_x(self._prefs.invert_orbit_x)
        self._viewport.set_gizmos_enabled(eff_gizmos)
        self._gray_frame.set_active(bool(ui.get("calibrated_gray_frame", False)))

        self._top_bar.sync_state(state, self._eyedropper_on)
        self._value_hud.sync_state(state)
        self._studio_menu.sync_state(
            state, self._prefs.value_hud_visible, self._prefs.invert_orbit_x
        )
        self._guides_popover.sync_state(state)
        self._sheet.sync_from_state(
            state, presets, models, custom_hand_poses=self._cached_custom_hand_poses
        )
        self._sheet.set_overlay_active(self._overlay_active)
        if self._canvas_overlay is not None:
            self._canvas_overlay.set_gizmos_visible(eff_gizmos)

        scene_slots = state.get("scene_slots") or []
        hand_active = is_hand_asset(cur_asset) or any(
            bool(sl.get("enabled")) and is_hand_asset(str(sl.get("asset_id", "")))
            for sl in scene_slots
            if isinstance(sl, dict)
        )
        part = self._sheet._selected_hand_part
        finger_idx = part if isinstance(part, int) and 0 <= part <= 4 else 0
        rig_drag_ready = bool(
            hand_active and self._mode == "advanced" and self._sheet._active_tab == "rig"
        )
        self._viewport.set_hand_rig_drag_state(rig_drag_ready, finger_idx)

        self._layout_overlays()

    def _on_state_patch(self, updater: object, record_undo: bool) -> None:
        was_live = self._prefs.live_sync_enabled
        if not record_undo and self._gesture_active:
            self._pending_patch = updater
            self._viewport.wake_poll()
            if not self._patch_timer.isActive():
                self._patch_timer.start()
            return
        self._flush_pending_patch()
        self._flush_pending_scalars()
        try:
            st_after = self._mutator.mutate(updater, record_undo=bool(record_undo))  # type: ignore[arg-type]
        except FormCoreError:
            return
        now_live = bool(st_after.get("sync_meta", {}).get("live_sync_enabled", False))
        if not was_live and now_live:
            self._prefs.live_sync_enabled = True
            self._save_prefs()
            try:
                self._bridge.session_sync_read()
            except FormCoreError:
                pass
        elif was_live and not now_live:
            self._prefs.live_sync_enabled = False
            self._save_prefs()
        self._viewport.wake_poll()
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _on_gesture_started(self) -> None:
        self._gesture_active = True
        try:
            self._bridge.begin_gesture()
        except FormCoreError:
            pass

    def _on_gesture_finished(self) -> None:
        self._gesture_active = False
        self._scalar_timer.stop()
        self._patch_timer.stop()
        self._flush_pending_scalars()
        self._flush_pending_patch()
        try:
            self._bridge.commit_gesture()
        except FormCoreError:
            pass
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _on_detent_changed(self, detent: str) -> None:
        self._prefs.detent = detent
        self._save_prefs()
        self._relayout_active_host()

    def _on_sheet_mode_changed(self, mode: str) -> None:
        self._on_state_patch(lambda s: {**s, "ui": {**s.get("ui", {}), "mode": mode}}, False)

    def _on_sheet_tab_changed(self, tab_key: str) -> None:
        self._prefs.active_tab = tab_key
        self._save_prefs()
        self._sync_ui_from_bridge()

    def _on_apply_hand_preset(self, preset_id: str) -> None:
        try:
            self._bridge.begin_gesture()
            self._bridge.apply_hand_preset(preset_id)
            self._bridge.commit_gesture()
        except FormCoreError:
            pass
        self._viewport.wake_poll()
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _on_reset_hand_pose(self) -> None:
        self._on_apply_hand_preset("relaxed")
        self._viewport.show_toast("Reset hand pose")

    def _on_holding_prop_requested(self, prop_id: str) -> None:
        try:
            st = self._bridge.export_state()
        except FormCoreError:
            return
        raw_slots = list(st.get("scene_slots") or [])
        while len(raw_slots) < 4:
            idx = len(raw_slots)
            raw_slots.append({
                "slot_index": idx,
                "enabled": idx == 0,
                "asset_id": str(st.get("asset", {}).get("asset_id", "proc_sphere")) if idx == 0 else "",
                "label": "",
                "position": [0.0, 0.0, 0.0],
                "rotation_deg": [0.0, 0.0, 0.0],
                "scale": 1.0,
                "attach_socket": "none",
                "socket_host_slot": None,
            })
        hand_idx = next(
            (i for i, sl in enumerate(raw_slots) if sl.get("enabled") and is_hand_asset(str(sl.get("asset_id", "")))),
            None,
        )
        prop_slot_idx = next(
            (i for i, sl in enumerate(raw_slots) if sl.get("enabled") and is_prop_asset(str(sl.get("asset_id", "")))),
            None,
        )
        try:
            self._bridge.begin_gesture()
            if prop_id == "none":
                if prop_slot_idx is not None:
                    self._bridge.clear_slot(prop_slot_idx)
                    raw_slots[prop_slot_idx].update({
                        "enabled": False,
                        "asset_id": "",
                        "attach_socket": "none",
                        "socket_host_slot": None,
                    })
                    self._mutator.mutate(
                        lambda s: {**s, "scene_slots": raw_slots},
                        record_undo=False,
                    )
            else:
                meta = next((p for p in PROP_MODELS if p["id"] == prop_id), None)
                target_idx = prop_slot_idx if prop_slot_idx is not None else next(
                    (i for i, sl in enumerate(raw_slots) if not sl.get("enabled") and i != hand_idx),
                    1 if hand_idx != 1 else 2,
                )
                self._bridge.load_slot_builtin_asset(target_idx, prop_id)
                socket_str = meta["default_socket"] if meta else "palm"
                socket_code = 2 if socket_str == "pinch" else 1
                self._bridge.set_slot_socket(
                    target_idx,
                    socket_code if hand_idx is not None else 0,
                    hand_idx if hand_idx is not None else -1,
                )
                if meta:
                    self._bridge.apply_hand_preset(meta["recommended_preset"])
            self._bridge.commit_gesture()
        except FormCoreError:
            pass
        self._viewport.wake_poll()
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _on_save_custom_hand_pose(self, name: str) -> None:
        try:
            self._bridge.save_custom_hand_pose(name)
            self._hand_poses_dirty = True
        except FormCoreError:
            return
        self._sync_ui_from_bridge()
        self._viewport.show_toast(f"Saved pose '{name}'")

    def _on_apply_custom_hand_pose(self, pose_id: str) -> None:
        target = next((p for p in self._cached_custom_hand_poses if str(p.get("id", "")) == pose_id), None)
        if not target or not isinstance(target.get("pose"), dict):
            return
        try:
            self._bridge.begin_gesture()
            self._bridge.set_hand_pose(target["pose"])
            self._bridge.commit_gesture()
        except FormCoreError:
            return
        self._viewport.wake_poll()
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()
        self._viewport.show_toast(f"Applied '{target.get('name', 'Pose')}'")

    def _on_delete_custom_hand_pose(self, pose_id: str) -> None:
        try:
            self._bridge.delete_custom_hand_pose(pose_id)
            self._hand_poses_dirty = True
        except FormCoreError:
            return
        self._sync_ui_from_bridge()

    # ------------------------------------------------------------------
    # Quick Toggle & Action Handlers
    # ------------------------------------------------------------------
    def _on_undo(self) -> None:
        try:
            if self._bridge.undo():
                self._sync_ui_from_bridge()
        except FormCoreError:
            pass

    def _on_redo(self) -> None:
        try:
            if self._bridge.redo():
                self._sync_ui_from_bridge()
        except FormCoreError:
            pass

    def _toggle_gizmos(self) -> None:
        self._on_state_patch(
            lambda s: {**s, "ui": {**s.get("ui", {}), "gizmos_visible": not bool(s.get("ui", {}).get("gizmos_visible", True))}},
            True,
        )

    def _toggle_eyedropper(self) -> None:
        self._eyedropper_on = not self._eyedropper_on
        self._viewport.set_eyedropper_active(self._eyedropper_on)
        if not self._eyedropper_on:
            self._eyedropper_strip.setVisible(False)
        self._sync_ui_from_bridge()

    def _on_pixel_picked(
        self, px: PickedPixel, committed: bool = False, shift_held: bool = False
    ) -> None:
        copied = False
        if committed:
            if shift_held or Krita is None:
                self._copy_text_to_clipboard(px.hex)
                copied = True
            if Krita is not None and ManagedColor is not None:
                try:
                    win = Krita.instance().activeWindow()
                    view = win.activeView() if win is not None else None
                    if view is not None:
                        mc = ManagedColor("RGBA", "U8", "")
                        mc.setComponents([px.b / 255.0, px.g / 255.0, px.r / 255.0, 1.0])
                        view.setForeGroundColor(mc)
                except Exception:
                    pass
            toast_msg = f"Copied {px.hex}" if copied else f"Brush {px.hex}"
            self._viewport.show_toast(toast_msg)
        self._eyedropper_strip.set_pixel(
            px.hex,
            px.oklab_l_pct,
            px.h_deg,
            px.s_pct,
            auto_copied=copied,
        )
        self._layout_overlays()

    def _on_eyedropper_closed(self) -> None:
        self._eyedropper_on = False
        self._viewport.set_eyedropper_active(False)
        self._eyedropper_strip.setVisible(False)
        self._sync_ui_from_bridge()

    @staticmethod
    def _copy_text_to_clipboard(text: str) -> None:
        app = QApplication.instance()
        if app is not None and text:
            app.clipboard().setText(text)  # type: ignore[union-attr]

    def _on_hud_value_mode(self, mode_id: str) -> None:
        self._on_state_patch(
            lambda s: {**s, "value_study": {**s.get("value_study", {}), "value_mode": mode_id}},
            True,
        )

    def _toggle_squint(self) -> None:
        self._on_state_patch(
            lambda s: {**s, "value_study": {**s.get("value_study", {}), "squint_enabled": not bool(s.get("value_study", {}).get("squint_enabled", False))}},
            True,
        )

    def _toggle_terminator(self) -> None:
        self._on_state_patch(
            lambda s: {**s, "value_study": {**s.get("value_study", {}), "terminator_enabled": not bool(s.get("value_study", {}).get("terminator_enabled", False))}},
            True,
        )

    def _toggle_flip_h(self) -> None:
        self._on_state_patch(
            lambda s: {**s, "camera": {**s.get("camera", {}), "flip_h": not bool(s.get("camera", {}).get("flip_h", False))}},
            True,
        )

    def _toggle_cam_lock(self) -> None:
        self._on_state_patch(
            lambda s: {**s, "camera": {**s.get("camera", {}), "locked": not bool(s.get("camera", {}).get("locked", False))}},
            True,
        )

    def _toggle_gray_backdrop(self) -> None:
        self._on_state_patch(
            lambda s: {**s, "ui": {**s.get("ui", {}), "calibrated_gray_backdrop": not bool(s.get("ui", {}).get("calibrated_gray_backdrop", False))}},
            True,
        )

    def _toggle_gray_frame(self) -> None:
        self._on_state_patch(
            lambda s: {**s, "ui": {**s.get("ui", {}), "calibrated_gray_frame": not bool(s.get("ui", {}).get("calibrated_gray_frame", False))}},
            True,
        )

    def _toggle_value_hud(self) -> None:
        self._prefs.value_hud_visible = not self._prefs.value_hud_visible
        self._save_prefs()
        try:
            st = self._bridge.export_state()
        except FormCoreError:
            st = {}
        self._studio_menu.sync_state(
            st, self._prefs.value_hud_visible, self._prefs.invert_orbit_x
        )
        self._relayout_active_host()

    def _toggle_invert_orbit_x(self) -> None:
        self._prefs.invert_orbit_x = not self._prefs.invert_orbit_x
        self._save_prefs()
        self._viewport.set_invert_orbit_x(self._prefs.invert_orbit_x)
        try:
            st = self._bridge.export_state()
        except FormCoreError:
            st = {}
        self._studio_menu.sync_state(
            st, self._prefs.value_hud_visible, self._prefs.invert_orbit_x
        )

    def _toggle_paste_strip(self) -> None:
        nxt = not self._paste_ref_strip.isVisible()
        self._paste_ref_strip.setVisible(nxt)
        self._sheet.set_paste_strip_open(nxt)
        self._relayout_active_host()

    def _dismiss_paste_strip(self) -> None:
        self._paste_ref_strip.setVisible(False)
        self._sheet.set_paste_strip_open(False)
        self._relayout_active_host()

    def _on_ref_opacity_changed(self, pct: int) -> None:
        self._prefs.ref_opacity_pct = max(10, min(100, int(pct)))
        self._schedule_save_prefs()

    def _on_overlay_opacity_changed(self, pct: int) -> None:
        self._prefs.overlay_opacity_pct = max(25, min(100, int(pct)))
        self._schedule_save_prefs()

    def _on_overlay_click_through_toggled(self, enabled: bool) -> None:
        self._prefs.overlay_click_through = bool(enabled)
        self._btn_toggle_click_through.setText(
            "Disable Click-Through" if enabled else "Enable Click-Through"
        )
        self._save_prefs()

    def _toggle_overlay_click_through_from_dock(self) -> None:
        if self._canvas_overlay is None:
            return
        nxt = not self._canvas_overlay._click_through
        self._canvas_overlay.set_click_through(nxt)
        self._on_overlay_click_through_toggled(nxt)

    @staticmethod
    def _current_krita_qwindow() -> QWidget | None:
        if Krita is None:
            return None
        try:
            qwin = Krita.instance().activeWindow()
            return qwin.qwindow() if qwin is not None else None
        except Exception:
            return None

    # ------------------------------------------------------------------
    # Canvas Overlay Mode (Transparent Floating Window)
    # ------------------------------------------------------------------
    def _toggle_canvas_overlay(self) -> None:
        if self._overlay_active:
            self._exit_canvas_overlay()
        else:
            self._enter_canvas_overlay()

    def _on_overlay_geometry_persisted(self, x: int, y: int, w: int, h: int) -> None:
        self._prefs.overlay_x = int(x)
        self._prefs.overlay_y = int(y)
        self._prefs.overlay_w = max(220, min(760, int(w)))
        self._prefs.overlay_h = max(240, min(840, int(h)))
        self._save_prefs()

    def _enter_canvas_overlay(self) -> None:
        if self._overlay_active:
            return
        self._overlay_active = True
        self._model_popover.hide_popover()
        self._studio_menu.hide_popover()
        self._guides_popover.hide_popover()
        if self._eyedropper_on:
            self._on_eyedropper_closed()

        krita_parent = self._current_krita_qwindow()
        if self._canvas_overlay is not None and self._canvas_overlay.parentWidget() is not krita_parent:
            self._canvas_overlay.deleteLater()
            self._canvas_overlay = None

        if self._canvas_overlay is None:
            ov = CanvasOverlayWindow(parent=krita_parent)
            ov.gizmos_toggled.connect(self._toggle_gizmos)
            ov.exit_requested.connect(self._exit_canvas_overlay)
            ov.geometry_persisted.connect(self._on_overlay_geometry_persisted)
            ov.opacity_changed.connect(self._on_overlay_opacity_changed)
            ov.click_through_toggled.connect(self._on_overlay_click_through_toggled)
            self._canvas_overlay = ov

        ov = self._canvas_overlay
        ov.set_theme_and_mode(self._theme, self._mode)
        ov.set_viewport_size(self._prefs.overlay_w, self._prefs.overlay_h)
        ov.set_overlay_opacity_pct(self._prefs.overlay_opacity_pct, emit=False)
        ov.set_click_through(False)
        self._btn_toggle_click_through.setText("Enable Click-Through")
        ov.set_drawer_open(False)

        self._value_hud.setVisible(False)
        self._stage.setVisible(False)
        self._overlay_placeholder.setVisible(True)

        self._viewport.set_transparent_bg(True)
        try:
            self._bridge.set_viewport_transparent(True)
        except FormCoreError:
            pass

        ov.adopt_widgets(
            self._viewport,
            self._sample_strip,
            self._paste_ref_strip,
            self._sheet,
        )
        if self._prefs.overlay_x is not None and self._prefs.overlay_y is not None:
            ov.move(self._prefs.overlay_x, self._prefs.overlay_y)
        else:
            anchor = self.mapToGlobal(QPoint(-self._prefs.overlay_w - 24, 48))
            ov.move(max(24, anchor.x()), max(48, anchor.y()))
        ov.clamp_to_screen()

        self._sheet.set_overlay_active(True)
        try:
            st = self._bridge.export_state()
            is_matcap = str(st.get("material", {}).get("preset", "matte_clay")) == "matcap"
            ov.set_gizmos_visible(bool(st.get("ui", {}).get("gizmos_visible", True)) and not is_matcap)
        except FormCoreError:
            pass
        ov.show()
        ov.raise_()
        ov.relayout()

    def _exit_canvas_overlay(self) -> None:
        if not self._overlay_active:
            return
        self._overlay_active = False
        if self._canvas_overlay is not None:
            pos = self._canvas_overlay.pos()
            ov_w, ov_h = self._canvas_overlay.viewport_size()
            self._prefs.overlay_x = int(pos.x())
            self._prefs.overlay_y = int(pos.y())
            self._prefs.overlay_w = ov_w
            self._prefs.overlay_h = ov_h
            self._save_prefs()
            self._canvas_overlay.hide()
            self._canvas_overlay.release_widgets(self._stage)

        self._viewport.set_transparent_bg(False)
        try:
            self._bridge.set_viewport_transparent(False)
        except FormCoreError:
            pass

        # Restore original z-order inside _stage
        self._viewport.show()
        self._sheet.show()
        for w in (
            self._viewport,
            self._gray_frame,
            self._top_bar,
            self._sample_strip,
            self._eyedropper_strip,
            self._paste_ref_strip,
            self._value_hud,
            self._sheet,
            self._model_popover,
            self._studio_menu,
            self._guides_popover,
        ):
            w.raise_()

        self._overlay_placeholder.setVisible(False)
        self._stage.setVisible(True)
        self._sheet.set_overlay_active(False)
        self._layout_overlays()

    def _toggle_theme(self) -> None:
        self._on_state_patch(
            lambda s: {
                **s,
                "ui": {
                    **s.get("ui", {}),
                    "theme": "editorial_light" if s.get("ui", {}).get("theme") == "dark_studio" else "dark_studio",
                },
            },
            False,
        )

    def _toggle_ui_mode(self) -> None:
        self._on_state_patch(
            lambda s: {
                **s,
                "ui": {
                    **s.get("ui", {}),
                    "mode": "advanced" if s.get("ui", {}).get("mode", "simple") == "simple" else "simple",
                },
            },
            False,
        )

    def _on_reset_camera(self) -> None:
        try:
            self._bridge.begin_gesture()
            self._bridge.camera_reset()
            self._bridge.commit_gesture()
        except FormCoreError:
            pass
        self._sync_ui_from_bridge()

    def _on_reset_scene(self) -> None:
        def _reset(s: dict[str, Any]) -> dict[str, Any]:
            theme = s.get("ui", {}).get("theme", self._theme)
            mode = s.get("ui", {}).get("mode", self._mode)
            return {
                "schema_version": 1,
                "sync_meta": {**s.get("sync_meta", {}), "source_app": "krita_docker"},
                "ui": {
                    "mode": mode,
                    "theme": theme,
                    "calibrated_gray_backdrop": False,
                    "calibrated_gray_frame": False,
                    "gizmos_visible": True,
                    "gizmos_auto_hide": False,
                },
                "asset": {
                    "asset_id": "proc_sphere",
                    "turntable_deg": {"yaw": 0.0, "pitch": 0.0, "roll": 0.0},
                    "rig_pose_deg": {
                        "head": {"yaw": 0.0, "pitch": 0.0, "roll": 0.0},
                        "neck": {"yaw": 0.0, "pitch": 0.0, "roll": 0.0},
                        "eye_l": {"yaw": 0.0, "pitch": 0.0, "roll": 0.0},
                        "eye_r": {"yaw": 0.0, "pitch": 0.0, "roll": 0.0},
                        "shoulder_l": {"yaw": 0.0, "pitch": 0.0, "roll": 0.0},
                        "shoulder_r": {"yaw": 0.0, "pitch": 0.0, "roll": 0.0},
                    },
                    "ground_plane_enabled": False,
                },
                "camera": {
                    "yaw_deg": 24.0,
                    "pitch_deg": 12.0,
                    "distance": 3.2,
                    "target": [0.0, 0.0, 0.0],
                    "projection": "perspective",
                    "focal_length_mm": 85,
                    "locked": False,
                    "flip_h": False,
                    "slots": [None, None, None],
                },
                "lighting": {
                    "exposure_ev": 0.0,
                    "active_preset_id": "classic_rembrandt",
                    "hdri": {"source": "softbox_dome", "custom_path": None, "rotation_deg": 0.0, "intensity": 0.45},
                    "lights": [
                        {
                            "id": "key_1",
                            "kind": "key",
                            "azimuth_deg": 45.0,
                            "elevation_deg": 42.0,
                            "distance": 2.5,
                            "intensity": 2.8,
                            "kelvin": 5200,
                            "color_mode": "kelvin",
                            "tint_rgb": [1.0, 1.0, 1.0],
                            "area_size": [1.2, 1.2],
                            "enabled": True,
                            "muted": False,
                            "solo": False,
                            "casts_shadow": True,
                        }
                    ],
                    "hemisphere": {"enabled": False, "sky_hex": "#BFD7FF", "ground_hex": "#4A3F35", "intensity": 0.35},
                    "shadow_blocker": {"enabled": False, "azimuth_deg": -35.0, "elevation_deg": 25.0, "size": 0.55},
                    "gobo_mode": "off",
                    "gobo_scale": 1.0,
                    "gobo_rotation_deg": 0.0,
                    "gobo_softness": 0.25,
                    "gobo_asset_id": None,
                    "warm_key_cool_bounce_lock": False,
                },
                "material": {
                    "preset": "matte_clay",
                    "albedo_srgb": "#C4B9AD",
                    "roughness": 0.88,
                    "metallic": 0.0,
                    "sss_weight": 0.0,
                    "fresnel_rim_weight": 0.0,
                    "planar_shading": False,
                    "sss_scatter_hex": "#E03D24",
                    "toon_steps": 3,
                    "toon_hardness": 0.85,
                    "matcap_preset_id": 0,
                    "matcap_asset_id": None,
                    "hair_anisotropy": 0.72,
                    "cloth_sheen": 0.65,
                    "ceramic_clearcoat": 0.85,
                },
                "value_study": {
                    "tonemap": "agx",
                    "value_mode": "off",
                    "notan_threshold_bias": 0.0,
                    "terminator_enabled": False,
                    "terminator_color_hex": "#3A748A",
                    "squint_enabled": False,
                    "squint_amount": 0.65,
                    "form_vs_cast_shadow_mode": False,
                },
                "canvas_sample": {
                    "active": False,
                    "auto_apply": True,
                    "key_hex": "#FFF4E8",
                    "mid_hex": "#A89E94",
                    "shadow_hex": "#2B3242",
                    "estimated_kelvin": 5500,
                },
                "guides": {
                    "loomis_guides_enabled": False,
                    "loomis_offset_y": 0.0,
                    "loomis_scale": 1.0,
                    "perspective_grid_mode": "off",
                    "grid_opacity": 0.28,
                },
            }

        self._on_state_patch(_reset, True)

    def _on_viewport_hotkey(self, cmd: str, shift: bool) -> None:
        if cmd == "g":
            self._toggle_gizmos()
        elif cmd == "m":
            self._toggle_flip_h()
        elif cmd == "i":
            self._toggle_eyedropper()
        elif cmd == "reset_cam":
            self._on_reset_camera()
            self._viewport.show_toast("Reset camera view")
        elif cmd == "esc":
            if self._guides_popover.isVisible():
                self._guides_popover.hide_popover()
            elif self._model_popover.isVisible():
                self._model_popover.hide_popover()
            elif self._studio_menu.isVisible():
                self._studio_menu.hide_popover()
            elif self._eyedropper_on:
                self._on_eyedropper_closed()
            elif self._paste_ref_strip.isVisible():
                self._dismiss_paste_strip()
            elif self._sample_strip.isVisible():
                self._dismiss_sample_strip()
        elif cmd == "s":
            self._on_light_solo_toggled(self._sheet._selected_light_index())
        elif cmd == "undo":
            self._on_undo()
        elif cmd == "redo":
            self._on_redo()
        elif cmd.startswith("slot"):
            idx = int(cmd[-1])
            if shift:
                self._on_save_camera_slot(idx)
            else:
                self._on_recall_camera_slot(idx)

    # ------------------------------------------------------------------
    # Assets, Drag & Drop, Camera Slots & Presets
    # ------------------------------------------------------------------
    def _on_select_asset(self, asset_id: str) -> None:
        try:
            self._bridge.begin_gesture()
            self._bridge.load_asset_by_id(asset_id)
            self._bridge.commit_gesture()
        except FormCoreError:
            pass
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _import_path(self, path: Path) -> None:
        ext = path.suffix.lower()
        if ext in PNG_EXTS:
            self._import_png_card_path(path)
            return
        try:
            self._bridge.begin_gesture()
            if ext in MESH_EXTS:
                staged = stage_imported_model(path, self._data_dir)
                self._bridge.import_asset_file(staged)
                self._models_dirty = True
            elif ext in HDRI_EXTS:
                self._bridge.import_asset_file(path)
            self._bridge.commit_gesture()
        except (FormCoreError, OSError):
            pass
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _import_png_card_path(self, path: Path) -> None:
        try:
            if not path.is_file() or path.stat().st_size > 32 * 1024 * 1024:
                self._viewport.show_toast("PNG file invalid or exceeds 32 MiB")
                return
            png_bytes = path.read_bytes()
            restored = self._bridge.parse_png_state(png_bytes)
        except (FormCoreError, OSError):
            self._viewport.show_toast("Failed to read PNG Preset Card")
            return
        if restored is None:
            self._viewport.show_toast("PNG contains no Heliodon scene card")
            return

        def _apply_card(s: dict[str, Any]) -> dict[str, Any]:
            cur_ui = s.get("ui", {})
            next_ui = restored.get("ui", {})
            restored["ui"] = {
                **next_ui,
                "theme": cur_ui.get("theme", next_ui.get("theme", self._theme)),
                "mode": cur_ui.get("mode", next_ui.get("mode", self._mode)),
            }
            return restored

        self._on_state_patch(_apply_card, True)
        self._viewport.show_toast(f"Restored PNG Card ({path.name})")

    def _on_load_png_card_dialog(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, "Load PNG Preset Card", "", "PNG Image (*.png)"
        )
        if path:
            self._import_png_card_path(Path(path))

    def _on_import_gobo_png_dialog(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, "Import Monochrome Gobo PNG", "", "PNG Image (*.png)"
        )
        if not path:
            return
        p = Path(path)
        try:
            if not p.is_file() or p.stat().st_size > 32 * 1024 * 1024:
                self._viewport.show_toast("Gobo PNG exceeds 32 MiB limit")
                return
            aid = f"custom_gobo_{sanitize_asset_id(p.stem)}"[:64]
            self._bridge.load_gobo_png(p.read_bytes(), aid)
        except (FormCoreError, OSError):
            self._viewport.show_toast("Failed to load Gobo PNG")
            return
        self._on_state_patch(
            lambda s: {
                **s,
                "lighting": {**s.get("lighting", {}), "gobo_mode": "custom", "gobo_asset_id": aid},
            },
            True,
        )
        self._viewport.show_toast(f"Loaded Gobo PNG ({p.name})")

    def _on_clear_gobo_png(self) -> None:
        try:
            self._bridge.clear_gobo_png()
        except FormCoreError:
            pass
        self._on_state_patch(
            lambda s: {
                **s,
                "lighting": {
                    **s.get("lighting", {}),
                    "gobo_mode": "off" if s.get("lighting", {}).get("gobo_mode") == "custom" else s.get("lighting", {}).get("gobo_mode", "off"),
                    "gobo_asset_id": None,
                },
            },
            True,
        )

    def _on_import_matcap_png_dialog(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, "Import MatCap Sphere PNG", "", "PNG Image (*.png)"
        )
        if not path:
            return
        p = Path(path)
        try:
            if not p.is_file() or p.stat().st_size > 32 * 1024 * 1024:
                self._viewport.show_toast("MatCap PNG exceeds 32 MiB limit")
                return
            aid = f"custom_matcap_{sanitize_asset_id(p.stem)}"[:64]
            self._bridge.load_matcap_png(p.read_bytes(), aid)
        except (FormCoreError, OSError):
            self._viewport.show_toast("Failed to load MatCap PNG")
            return
        self._on_state_patch(
            lambda s: {
                **s,
                "material": {**s.get("material", {}), "preset": "matcap", "matcap_asset_id": aid},
            },
            True,
        )
        self._viewport.show_toast(f"Loaded MatCap PNG ({p.name})")

    def _on_clear_matcap_png(self) -> None:
        try:
            self._bridge.clear_matcap_png()
        except FormCoreError:
            pass
        self._on_state_patch(
            lambda s: {
                **s,
                "material": {**s.get("material", {}), "matcap_asset_id": None},
            },
            True,
        )

    def _on_files_dropped(self, paths: list[Path]) -> None:
        for p in paths:
            self._import_path(p)

    def _on_import_mesh_dialog(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, "Import 3D Model", "", "3D Models (*.glb *.gltf *.obj *.fbx)"
        )
        if path:
            self._import_path(Path(path))

    def _on_import_hdri_dialog(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, "Import Studio HDRI", "", "Radiance HDRI (*.hdr)"
        )
        if path:
            self._import_path(Path(path))

    def _on_delete_user_model(self, asset_id: str) -> None:
        if delete_user_model(asset_id, self._data_dir):
            self._models_dirty = True
            next_asset_id = "proc_sphere"
            try:
                st = self._bridge.export_state()
                cur_id = str(st.get("asset", {}).get("asset_id", "proc_sphere"))
                if cur_id == asset_id:
                    self._bridge.load_asset_by_id("proc_sphere")
                else:
                    next_asset_id = cur_id
            except FormCoreError:
                pass
            if self._model_popover.isVisible():
                self._model_popover.update_data(next_asset_id, list_user_models(self._data_dir))
            self._sync_ui_from_bridge()
            self._schedule_live_sync_write()

    def _on_save_camera_slot(self, idx: int) -> None:
        try:
            self._bridge.camera_slot_save(idx)
        except FormCoreError:
            pass
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _on_recall_camera_slot(self, idx: int) -> None:
        try:
            self._bridge.begin_gesture()
            self._bridge.camera_slot_recall(idx)
            self._bridge.commit_gesture()
        except FormCoreError:
            pass
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _on_save_preset(self, name: str) -> None:
        try:
            self._bridge.save_preset_atomic(name, "custom")
            self._presets_dirty = True
        except FormCoreError:
            pass
        self._sync_ui_from_bridge()

    def _on_load_preset(self, pid: str) -> None:
        try:
            self._bridge.begin_gesture()
            self._bridge.load_preset(pid)
            self._bridge.commit_gesture()
        except FormCoreError:
            pass
        self._sync_ui_from_bridge()
        self._schedule_live_sync_write()

    def _on_delete_preset(self, pid: str) -> None:
        try:
            self._bridge.delete_preset(pid)
            self._presets_dirty = True
        except FormCoreError:
            pass
        self._sync_ui_from_bridge()

    def _on_export_presets_json(self) -> None:
        try:
            presets = self._bridge.list_presets()
        except FormCoreError:
            return
        if not presets:
            return
        path, _ = QFileDialog.getSaveFileName(
            self, "Export Presets Bundle", "heliodon_presets.json", "JSON (*.json)"
        )
        if path:
            try:
                export_presets_bundle_json(presets, Path(path))
            except OSError:
                pass

    def _on_import_presets_json(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, "Import Presets JSON", "", "JSON (*.json)"
        )
        if path:
            try:
                import_presets_bundle_json(Path(path), self._presets_dir)
                self._presets_dirty = True
            except (OSError, ValueError):
                pass
            self._sync_ui_from_bridge()

    # ------------------------------------------------------------------
    # Krita Native Bridges (Sample Canvas & Paste Ref / Stamp / Copy / Save)
    # ------------------------------------------------------------------
    def _on_sample_canvas(self) -> None:
        if Krita is None:
            return
        doc = Krita.instance().activeDocument()
        if doc is None:
            return
        thumb = doc.thumbnail(64, 64)
        if thumb is None or thumb.isNull():
            return
        rgba_img = thumb.convertToFormat(IMAGE_FORMAT_RGBA8888)
        byte_len = qimage_byte_count(rgba_img)
        if byte_len <= 0:
            return
        ptr = rgba_img.constBits()
        ptr.setsize(byte_len)
        raw = bytes(ptr)
        try:
            sw = self._bridge.sample_canvas_preview(raw, rgba_img.width(), rgba_img.height())
        except FormCoreError:
            return
        self._sample_strip.set_swatches(sw.key_rgba, sw.shadow_rgba, sw.estimated_kelvin)
        self._relayout_active_host()

    def _on_sample_apply(self) -> None:
        try:
            self._bridge.sample_canvas_apply()
        except FormCoreError:
            pass
        self._sync_ui_from_bridge()

    def _on_sample_undo(self) -> None:
        try:
            self._bridge.sample_canvas_undo()
        except FormCoreError:
            pass
        self._dismiss_sample_strip()
        self._sync_ui_from_bridge()

    def _dismiss_sample_strip(self) -> None:
        self._sample_strip.setVisible(False)
        self._relayout_active_host()

    def _begin_async_snapshot(self, mode: str) -> None:
        if self._shutting_down:
            return
        if mode in ("paste", "stamp", "copy", "save", "contact_copy", "contact_save", "contact_paste"):
            if self._png_job_in_flight:
                return
            self._png_job_in_flight = True

            def _worker() -> None:
                try:
                    if mode.startswith("contact_"):
                        data = self._bridge.render_contact_sheet_png(512, 512, transparent_bg=True)
                    else:
                        data = self._bridge.export_png_with_state(768, 768, transparent_bg=True)
                    if not self._shutting_down:
                        self._png_job_ready.emit(mode, data, "")
                except Exception as exc:
                    if not self._shutting_down:
                        self._png_job_ready.emit(mode, None, str(exc))

            t = threading.Thread(target=_worker, daemon=True)
            self._png_worker_thread = t
            t.start()
            return
        if self._pending_snap_job is not None:
            _jid, _pmode, started_at = self._pending_snap_job
            if (time.monotonic() - started_at) < 15.0:
                return
            self._pending_snap_job = None
        try:
            job_id = self._bridge.snapshot_png_begin(768, 768, transparent_bg=True)
            self._pending_snap_job = (job_id, mode, time.monotonic())
            if not self._snap_timer.isActive():
                self._snap_timer.start()
        except FormCoreError:
            pass

    def _on_png_job_ready(self, mode: str, png_bytes: object, err_msg: str) -> None:
        self._png_job_in_flight = False
        self._png_worker_thread = None
        if self._shutting_down:
            return
        if not isinstance(png_bytes, (bytes, bytearray)) or err_msg:
            if err_msg:
                self._viewport.show_toast("PNG export failed")
            return
        raw = bytes(png_bytes)
        if mode in ("paste", "contact_paste"):
            self._finish_paste_as_ref(raw)
        elif mode == "stamp":
            self._finish_stamp_paint_layer(raw)
        elif mode == "copy":
            self._finish_copy_png(raw)
            self._viewport.show_toast("Copied PNG (with Scene Card)")
        elif mode == "contact_copy":
            self._finish_copy_png(raw)
            self._viewport.show_toast("Copied 3-Slot Contact Sheet")
        elif mode == "save":
            self._finish_save_png(raw, default_name="heliodon_ref.png", title="Save PNG (Scene Card)")
        elif mode == "contact_save":
            self._finish_save_png(raw, default_name="heliodon_contact_sheet.png", title="Save 3-Slot Contact Sheet")

    def _poll_async_snapshot(self) -> None:
        if self._pending_snap_job is None:
            self._snap_timer.stop()
            return
        job_id, mode, started_at = self._pending_snap_job
        if (time.monotonic() - started_at) > 15.0:
            self._pending_snap_job = None
            self._snap_timer.stop()
            return
        try:
            png_bytes = self._bridge.snapshot_png_poll(job_id)
        except FormCoreError:
            self._pending_snap_job = None
            self._snap_timer.stop()
            return
        if png_bytes is None:
            return
        self._pending_snap_job = None
        self._snap_timer.stop()
        if mode == "paste":
            self._finish_paste_as_ref(png_bytes)
        elif mode == "stamp":
            self._finish_stamp_paint_layer(png_bytes)
        elif mode == "copy":
            self._finish_copy_png(png_bytes)
        elif mode == "save":
            self._finish_save_png(png_bytes)

    def _finish_paste_as_ref(self, png_bytes: bytes) -> None:
        out_bytes = apply_png_opacity(png_bytes, self._prefs.ref_opacity_pct)
        mime = QMimeData()
        mime.setData("image/png", QByteArray(out_bytes))
        app = QApplication.instance()
        if app is not None:
            app.clipboard().setMimeData(mime)  # type: ignore[union-attr]
        if Krita is not None:
            action = Krita.instance().action("paste_as_reference")
            if action is not None:
                action.trigger()
        self._viewport.show_toast("Pasted Reference Image")

    def _finish_copy_png(self, png_bytes: bytes) -> None:
        mime = QMimeData()
        mime.setData("image/png", QByteArray(png_bytes))
        app = QApplication.instance()
        if app is not None:
            app.clipboard().setMimeData(mime)  # type: ignore[union-attr]

    def _finish_save_png(
        self,
        png_bytes: bytes,
        *,
        default_name: str = "heliodon_ref.png",
        title: str = "Save Transparent PNG",
    ) -> None:
        path, _ = QFileDialog.getSaveFileName(
            self, title, default_name, "PNG Image (*.png)"
        )
        if path:
            try:
                Path(path).write_bytes(png_bytes)
            except OSError:
                pass

    def _finish_stamp_paint_layer(self, png_bytes: bytes) -> None:
        if Krita is None:
            return
        doc = Krita.instance().activeDocument()
        if doc is None:
            return
        img = QImage.fromData(QByteArray(png_bytes), "PNG").convertToFormat(
            IMAGE_FORMAT_ARGB32
        )
        if img.isNull():
            return
        byte_len = qimage_byte_count(img)
        if byte_len <= 0:
            return
        ptr = img.constBits()
        ptr.setsize(byte_len)
        node = doc.createNode("Heliodon Ref", "paintlayer")
        if self._prefs.ref_opacity_pct < 100 and hasattr(node, "setOpacity"):
            node.setOpacity(max(0, min(255, int(round(self._prefs.ref_opacity_pct * 2.55)))))
        w_i, h_i = img.width(), img.height()
        cx = max(0, (int(doc.width()) - w_i) // 2)
        cy = max(0, (int(doc.height()) - h_i) // 2)
        node.setPixelData(QByteArray(bytes(ptr)), cx, cy, w_i, h_i)
        active = doc.activeNode() if hasattr(doc, "activeNode") else None
        parent = (
            active.parentNode()
            if active is not None and hasattr(active, "parentNode") and active.parentNode() is not None
            else doc.rootNode()
        )
        parent.addChildNode(node, active)
        doc.refreshProjection()
        self._viewport.show_toast("Stamped Heliodon Ref Layer")

    # ------------------------------------------------------------------
    # Watchers & Lifecycle
    # ------------------------------------------------------------------
    def _setup_watchers(self) -> None:
        models_dir = user_models_dir(self._data_dir)
        models_dir.mkdir(parents=True, exist_ok=True)
        self._hand_poses_dir.mkdir(parents=True, exist_ok=True)
        self._watched_dirs = [
            str(self._data_dir),
            str(self._presets_dir),
            str(models_dir),
            str(self._hand_poses_dir),
        ]
        self._watcher = QFileSystemWatcher(self._watched_dirs, self)
        self._watcher.directoryChanged.connect(self._on_fs_directory_changed)

    def _arm_watchers(self) -> None:
        existing = set(self._watcher.directories())
        missing = [d for d in self._watched_dirs if d not in existing and Path(d).is_dir()]
        if missing:
            self._watcher.addPaths(missing)

    def _disarm_watchers(self) -> None:
        dirs = list(self._watcher.directories())
        if dirs:
            self._watcher.removePaths(dirs)
        self._session_watch_debounce.stop()
        self._watch_debounce.stop()

    def _poll_session_sync(self) -> None:
        self._on_session_watch_debounced()

    def canvasChanged(self, _canvas: object) -> None:
        pass

    def showEvent(self, ev: object) -> None:
        super().showEvent(ev)  # type: ignore[arg-type]
        self._arm_watchers()
        self._viewport.start_timers()
        self._sync_ui_from_bridge()

    def hideEvent(self, ev: object) -> None:
        if not self._overlay_active:
            self._disarm_watchers()
            self._snap_timer.stop()
            self._viewport.stop_timers()
        super().hideEvent(ev)  # type: ignore[arg-type]

    def closeEvent(self, ev: object) -> None:
        if self._overlay_active:
            self._exit_canvas_overlay()
        self._disarm_watchers()
        self._snap_timer.stop()
        self._viewport.stop_timers()
        super().closeEvent(ev)  # type: ignore[arg-type]

    def _shutdown_bridge(self) -> None:
        self._shutting_down = True
        if self._overlay_active:
            self._exit_canvas_overlay()
        if self._prefs_save_timer.isActive():
            self._prefs_save_timer.stop()
            self._save_prefs()
        self._disarm_watchers()
        self._sync_write_timer.stop()
        self._scalar_timer.stop()
        self._patch_timer.stop()
        self._snap_timer.stop()
        self._viewport.stop_timers()
        worker = self._png_worker_thread
        if worker is not None and worker.is_alive():
            worker.join(timeout=2.0)
        self._png_worker_thread = None
        self._png_job_in_flight = False
        self._bridge.close()

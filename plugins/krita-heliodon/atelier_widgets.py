"""Custom Plaster Cast Atelier PyQt5/PyQt6 widgets matching `apps/desktop` & `apps/android`."""

from __future__ import annotations

from typing import Iterable

from .atelier_icons import render_icon
from .qt_compat import (
    ALIGN_CENTER,
    ALIGN_LEFT,
    ALIGN_RIGHT,
    ALIGN_VCENTER,
    ANTIALIASING,
    CURSOR_POINTING,
    CURSOR_SIZE_HOR,
    FONT_WEIGHT_MEDIUM,
    FONT_WEIGHT_SEMIBOLD,
    KEY_DOWN,
    KEY_ENTER,
    KEY_ESCAPE,
    KEY_F2,
    KEY_LEFT,
    KEY_RETURN,
    KEY_RIGHT,
    KEY_UP,
    LEFT_BUTTON,
    MOD_ALT,
    MOD_SHIFT,
    NO_FRAME,
    NO_PEN,
    POLICY_EXPANDING,
    POLICY_FIXED,
    STRONG_FOCUS,
    WA_STYLED_BG,
    QBrush,
    QColor,
    QColorDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPainter,
    QPainterPath,
    QPen,
    QPointF,
    QPushButton,
    QRectF,
    QScrollArea,
    QSize,
    QVBoxLayout,
    QWidget,
    event_pos_f,
    make_inter_font,
    pyqtSignal,
    refresh_widget_style,
    text_width,
)
from .theme import get_palette, rgba_css


def make_hairline() -> QFrame:
    line = QFrame()
    line.setObjectName("SectionDivider")
    line.setFixedHeight(1)
    return line


def _quantize(val: float, minimum: float, maximum: float, step: float) -> float:
    clamped = max(minimum, min(maximum, float(val)))
    if step > 0.0:
        snapped = round((clamped - minimum) / step) * step + minimum
        clamped = max(minimum, min(maximum, snapped))
    return round(clamped, 6)


class _ScrubLineEdit(QLineEdit):
    """Inline numeric editor that cleanly emits `escape_pressed` on Esc."""

    escape_pressed = pyqtSignal()

    def keyPressEvent(self, ev: object) -> None:
        if hasattr(ev, "key") and ev.key() == KEY_ESCAPE:
            self.escape_pressed.emit()
            return
        super().keyPressEvent(ev)  # type: ignore[arg-type]


class ScrubSlider(QWidget):
    """Machined 4px hairline scrub bar (.pro-scrub): filled track + 2px needle, ZERO circle thumbs."""

    value_changed = pyqtSignal(float)
    gesture_started = pyqtSignal()
    gesture_finished = pyqtSignal()

    def __init__(
        self,
        label: str,
        minimum: float,
        maximum: float,
        step: float,
        value: float,
        *,
        default_value: float | None = None,
        unit: str = "",
        decimals: int = 0,
        highlight: bool = False,
        simple_mode: bool = False,
        parent: QWidget | None = None,
    ) -> None:
        super().__init__(parent)
        self._label = label
        self._min = float(minimum)
        self._max = float(maximum)
        self._step = float(step)
        self._default = float(value if default_value is None else default_value)
        self._value = _quantize(value, self._min, self._max, self._step)
        self._unit = unit
        self._decimals = int(decimals)
        self._highlight = highlight
        self._simple_mode = simple_mode
        self._theme = "dark_studio"

        self._hovered = False
        self._dragging = False
        self._drag_moved = False
        self._drag_start_x = 0.0
        self._drag_last_x = 0.0
        self._drag_start_val = self._value
        self._drag_accum_val = self._value
        self._cancel_edit = False
        self._val_rect = QRectF()

        self.setMouseTracking(True)
        self.setFocusPolicy(STRONG_FOCUS)
        self.setCursor(CURSOR_SIZE_HOR)
        self.setSizePolicy(POLICY_EXPANDING, POLICY_FIXED)
        self.setFixedHeight(32 if simple_mode else 28)

        self._editor = _ScrubLineEdit(self)
        self._editor.setVisible(False)
        self._editor.setAlignment(ALIGN_RIGHT)
        self._editor.setObjectName("TextInput")
        self._editor.returnPressed.connect(self._commit_inline_edit)
        self._editor.editingFinished.connect(self._cancel_or_commit_edit)
        self._editor.escape_pressed.connect(self._cancel_inline_edit)

    def set_theme(self, theme_name: str, simple_mode: bool | None = None) -> None:
        self._theme = theme_name
        if simple_mode is not None:
            self._simple_mode = simple_mode
            self.setFixedHeight(32 if simple_mode else 28)
        self.update()

    def value(self) -> float:
        return self._value

    def set_value(self, val: float, emit: bool = False) -> None:
        q = _quantize(val, self._min, self._max, self._step)
        if abs(q - self._value) < 1e-7 and not emit:
            return
        self._value = q
        self.update()
        if emit:
            self.value_changed.emit(self._value)

    def _formatted_text(self) -> str:
        return f"{self._value:.{self._decimals}f}{self._unit}"

    def _value_from_x(self, x: float) -> float:
        w = max(1.0, float(self.width()) - 2.0)
        ratio = max(0.0, min(1.0, (x - 1.0) / w))
        return _quantize(self._min + ratio * (self._max - self._min), self._min, self._max, self._step)

    def resizeEvent(self, ev: object) -> None:
        super().resizeEvent(ev)  # type: ignore[arg-type]
        ew = min(72, max(48, self.width() // 3))
        self._editor.setGeometry(self.width() - ew - 4, 3, ew, self.height() - 6)

    def enterEvent(self, _ev: object) -> None:
        self._hovered = True
        self.update()

    def leaveEvent(self, _ev: object) -> None:
        self._hovered = False
        self.update()

    def mousePressEvent(self, ev: object) -> None:
        if self._editor.isVisible():
            return
        btn = ev.button() if hasattr(ev, "button") else LEFT_BUTTON
        if btn != LEFT_BUTTON:
            return
        x, y = event_pos_f(ev)
        if self._val_rect.contains(x, y):
            self._open_inline_edit()
            return
        mods = ev.modifiers() if hasattr(ev, "modifiers") else 0
        shift_held = bool(mods & MOD_SHIFT)
        self._dragging = True
        self._drag_moved = False
        self._drag_start_x = x
        self._drag_last_x = x
        self._drag_start_val = self._value
        self._drag_accum_val = self._value
        if mods & MOD_ALT:
            self.gesture_started.emit()
            self.set_value(self._default, emit=True)
            self.gesture_finished.emit()
            self._dragging = False
            self.update()
            return
        self.gesture_started.emit()
        self.update()

    def mouseMoveEvent(self, ev: object) -> None:
        x, y = event_pos_f(ev)
        if not self._dragging:
            self.setCursor(CURSOR_POINTING if self._val_rect.contains(x, y) else CURSOR_SIZE_HOR)
            return
        step_dx = x - self._drag_last_x
        self._drag_last_x = x
        if abs(x - self._drag_start_x) > 2.0:
            self._drag_moved = True
        if step_dx == 0.0:
            return
        mods = ev.modifiers() if hasattr(ev, "modifiers") else 0
        mult = 0.2 if (mods & MOD_SHIFT) else 1.0
        span = (self._max - self._min) or 1.0
        width = max(80.0, float(self.width()) - 2.0)
        self._drag_accum_val = max(
            self._min,
            min(self._max, self._drag_accum_val + (step_dx / width) * span * mult),
        )
        self.set_value(self._drag_accum_val, emit=True)

    def mouseReleaseEvent(self, _ev: object) -> None:
        if not self._dragging:
            return
        self._dragging = False
        self.gesture_finished.emit()
        self.update()

    def mouseDoubleClickEvent(self, ev: object) -> None:
        x, y = event_pos_f(ev)
        if self._val_rect.contains(x, y):
            self._open_inline_edit()
            return
        self.gesture_started.emit()
        self.set_value(self._default, emit=True)
        self.gesture_finished.emit()

    def keyPressEvent(self, ev: object) -> None:
        key = ev.key() if hasattr(ev, "key") else None
        if self._dragging and key == KEY_ESCAPE:
            self._dragging = False
            self.set_value(self._drag_start_val, emit=True)
            self.gesture_finished.emit()
            self.update()
            return
        mods = ev.modifiers() if hasattr(ev, "modifiers") else 0
        mult = 10.0 if (mods & MOD_SHIFT) else 1.0
        if key in (KEY_RIGHT, KEY_UP):
            self.gesture_started.emit()
            self.set_value(self._value + self._step * mult, emit=True)
            self.gesture_finished.emit()
        elif key in (KEY_LEFT, KEY_DOWN):
            self.gesture_started.emit()
            self.set_value(self._value - self._step * mult, emit=True)
            self.gesture_finished.emit()
        elif key in (KEY_RETURN, KEY_ENTER, KEY_F2):
            self._open_inline_edit()
        else:
            super().keyPressEvent(ev)  # type: ignore[arg-type]

    def _cancel_inline_edit(self) -> None:
        self._cancel_edit = True
        self._editor.setVisible(False)
        self.setFocus()

    def _open_inline_edit(self) -> None:
        self._cancel_edit = False
        self._editor.setText(f"{self._value:.{self._decimals}f}")
        self._editor.setVisible(True)
        self._editor.setFocus()
        self._editor.selectAll()

    def _commit_inline_edit(self) -> None:
        if not self._editor.isVisible():
            return
        if self._cancel_edit:
            self._cancel_edit = False
            self._editor.setVisible(False)
            return
        raw = self._editor.text().strip().replace(",", ".")
        self._editor.setVisible(False)
        try:
            num = float(raw)
        except ValueError:
            return
        self.gesture_started.emit()
        self.set_value(num, emit=True)
        self.gesture_finished.emit()

    def _cancel_or_commit_edit(self) -> None:
        if self._editor.isVisible():
            self._commit_inline_edit()

    def paintEvent(self, _ev: object) -> None:
        c = get_palette(self._theme)
        p = QPainter(self)
        p.setRenderHint(ANTIALIASING, True)

        w = float(self.width())
        h = float(self.height())
        rect = QRectF(0.5, 0.5, max(1.0, w - 1.0), max(1.0, h - 1.0))

        # Container fill + 1px hairline border (4px radius)
        border_hex = c["border_strong"] if (self._hovered or self._dragging or self.hasFocus()) else c["border_hairline"]
        p.setPen(QPen(QColor(border_hex), 1.0))
        p.setBrush(QBrush(QColor(c["bg_canvas"])))
        p.drawRoundedRect(rect, 4.0, 4.0)

        span = (self._max - self._min) or 1.0
        frac = max(0.0, min(1.0, (self._value - self._min) / span))
        fill_w = max(0.0, (w - 2.0) * frac)

        # Clipped fill + 2px vertical needle (ZERO circular range thumb)
        clip_path = QPainterPath()
        clip_path.addRoundedRect(QRectF(1.0, 1.0, max(1.0, w - 2.0), max(1.0, h - 2.0)), 3.2, 3.2)
        p.save()
        p.setClipPath(clip_path)

        accent = QColor(c["accent_primary"])
        accent.setAlphaF(0.34 if self._highlight else 0.26)
        p.setPen(NO_PEN)
        p.setBrush(QBrush(accent))
        if fill_w > 0.5:
            p.drawRect(QRectF(1.0, 1.0, fill_w, h - 2.0))

        needle_x = max(2.0, min(w - 4.0, 1.0 + fill_w - 1.0))
        p.setBrush(QBrush(QColor(c["accent_primary"])))
        p.drawRoundedRect(QRectF(needle_x, 3.0, 2.0, max(4.0, h - 6.0)), 1.0, 1.0)
        p.restore()

        # Typography: Inter label left, tabular-nums readout right
        font_px = 12 if self._simple_mode else 11
        lbl_font = make_inter_font(font_px, FONT_WEIGHT_MEDIUM, tabular=False)
        val_font = make_inter_font(font_px, FONT_WEIGHT_SEMIBOLD, tabular=True)

        p.setFont(val_font)
        val_txt = self._formatted_text()
        fm_val = p.fontMetrics()
        vw = text_width(fm_val, val_txt) + 10
        val_rect = QRectF(max(8.0, w - vw - 6.0), 2.0, float(vw), h - 4.0)
        self._val_rect = val_rect

        if not self._editor.isVisible():
            p.setPen(QColor(c["accent_primary"] if self._dragging else c["text_primary"]))
            p.drawText(val_rect.adjusted(0, 0, -4, 0), ALIGN_RIGHT | ALIGN_VCENTER, val_txt)

        p.setFont(lbl_font)
        p.setPen(QColor(c["text_primary"] if self._dragging else c["text_secondary"]))
        lbl_rect = QRectF(9.0, 0.0, max(20.0, val_rect.left() - 12.0), h)
        p.drawText(lbl_rect, ALIGN_LEFT | ALIGN_VCENTER, self._label)
        p.end()


class ColorSwatchButton(QPushButton):
    """26px hairline color trigger showing 14x14 swatch + uppercase #HEX readout."""

    color_changed = pyqtSignal(str)

    def __init__(
        self,
        hex_color: str = "#FFFFFF",
        title: str = "Pick Color",
        parent: QWidget | None = None,
    ) -> None:
        super().__init__(parent)
        self.setObjectName("ColorSwatchBtn")
        self._hex = hex_color.upper()
        self._title = title
        self._theme = "dark_studio"
        self.setFixedHeight(28)
        self.setMinimumWidth(86)
        self.setCursor(CURSOR_POINTING)
        self.setFont(make_inter_font(11, FONT_WEIGHT_SEMIBOLD, tabular=True))
        self.clicked.connect(self._open_picker)

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        self.update()

    def hex_color(self) -> str:
        return self._hex

    def set_hex_color(self, hex_str: str) -> None:
        clean = hex_str.strip().upper()
        if not clean.startswith("#"):
            clean = f"#{clean}"
        if len(clean) == 7:
            self._hex = clean
            self.update()

    def _open_picker(self) -> None:
        col = QColorDialog.getColor(QColor(self._hex), self, self._title)
        if col.isValid():
            self._hex = col.name().upper()
            self.update()
            self.color_changed.emit(self._hex)

    def paintEvent(self, _ev: object) -> None:
        c = get_palette(self._theme)
        p = QPainter(self)
        p.setRenderHint(ANTIALIASING, True)
        w = float(self.width())
        h = float(self.height())
        border_hex = c["border_strong"] if self.underMouse() else c["border_hairline"]
        p.setPen(QPen(QColor(border_hex), 1.0))
        p.setBrush(QBrush(QColor(c["bg_canvas"])))
        p.drawRoundedRect(QRectF(0.5, 0.5, max(1.0, w - 1.0), max(1.0, h - 1.0)), 4.0, 4.0)

        sw_y = (h - 14.0) * 0.5
        p.setPen(QPen(QColor(c["border_strong"]), 1.0))
        p.setBrush(QBrush(QColor(self._hex)))
        p.drawRoundedRect(QRectF(7.0, sw_y, 14.0, 14.0), 2.0, 2.0)

        p.setFont(make_inter_font(11, FONT_WEIGHT_SEMIBOLD, tabular=True))
        p.setPen(QColor(c["text_primary"]))
        p.drawText(QRectF(27.0, 0.0, max(20.0, w - 33.0), h), ALIGN_LEFT | ALIGN_VCENTER, self._hex)
        p.end()


class SemanticTag(QLabel):
    """Non-color-only semantic badge using DESIGN_TOKENS.json pill tones + 4px radius."""

    def __init__(self, text: str = "", tone: str = "neutral", parent: QWidget | None = None) -> None:
        super().__init__(text, parent)
        self._tone = tone
        self._theme = "dark_studio"
        self.setAlignment(ALIGN_CENTER)
        self.setFont(make_inter_font(10, FONT_WEIGHT_SEMIBOLD, tabular=True))
        self._refresh_style()

    def set_tone(self, tone: str, text: str | None = None) -> None:
        self._tone = tone
        if text is not None:
            self.setText(text)
        self._refresh_style()

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        self._refresh_style()

    def _refresh_style(self) -> None:
        c = get_palette(self._theme)
        tone_map = {
            "key": (c["pill_key_bg"], c["pill_key_fg"]),
            "rim": (c["pill_rim_bg"], c["pill_rim_fg"]),
            "warm": (c["pill_warm_bg"], c["pill_warm_fg"]),
            "clip": (c["pill_clip_bg"], c["pill_clip_fg"]),
            "neutral": (c["bg_elevated"], c["text_secondary"]),
        }
        bg, fg = tone_map.get(self._tone, (c["bg_elevated"], c["text_secondary"]))
        border = rgba_css(fg, 0.35)
        self.setStyleSheet(
            f"background-color: {bg}; color: {fg}; border: 1px solid {border}; "
            "border-radius: 4px; padding: 1px 5px; font-size: 10px; font-weight: 600;"
        )


class AtelierSegmented(QFrame):
    """Recessed bg_canvas segmented control with 1px hairline and 4px radius."""

    selection_changed = pyqtSignal(str)

    def __init__(
        self,
        items: Iterable[tuple[str, str]],
        selected: str,
        *,
        compact: bool = False,
        parent: QWidget | None = None,
    ) -> None:
        super().__init__(parent)
        self.setObjectName("SegmentedWell")
        self._buttons: dict[str, QPushButton] = {}
        self._selected = selected
        if compact:
            self.setFixedHeight(28)

        layout = QHBoxLayout(self)
        layout.setContentsMargins(2, 2, 2, 2)
        layout.setSpacing(2)

        for key, label in items:
            btn = QPushButton(label)
            btn.setObjectName("SegmentBtn")
            btn.setCheckable(True)
            btn.setChecked(key == selected)
            btn.setCursor(CURSOR_POINTING)
            if compact:
                btn.setStyleSheet("min-height: 20px; max-height: 22px; padding: 0 6px; font-size: 11px;")
            btn.clicked.connect(lambda _c=False, k=key: self._on_click(k))
            self._buttons[key] = btn
            layout.addWidget(btn, 1)

    def _on_click(self, key: str) -> None:
        if key == self._selected:
            self._buttons[key].setChecked(True)
            return
        self.set_selected(key)
        self.selection_changed.emit(key)

    def selected(self) -> str:
        return self._selected

    def set_selected(self, key: str) -> None:
        self._selected = key
        for k, btn in self._buttons.items():
            btn.setChecked(k == key)


class FolderTabStrip(QWidget):
    """7px top-corner folder-tab strip sitting on bg_canvas, merging cleanly into bg_surface."""

    tab_changed = pyqtSignal(str)

    def __init__(
        self,
        tabs: Iterable[tuple[str, str]],
        active_key: str,
        parent: QWidget | None = None,
    ) -> None:
        super().__init__(parent)
        self._tabs = list(tabs)
        self._active = active_key
        self._hover_idx = -1
        self._theme = "dark_studio"
        self.setMouseTracking(True)
        self.setCursor(CURSOR_POINTING)
        self.setFixedHeight(30)
        self.setSizePolicy(POLICY_EXPANDING, POLICY_FIXED)

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        self.update()

    def active_tab(self) -> str:
        return self._active

    def set_active_tab(self, key: str) -> None:
        if key != self._active and any(k == key for k, _ in self._tabs):
            self._active = key
            self.update()

    def _tab_rect(self, idx: int) -> QRectF:
        n = max(1, len(self._tabs))
        pad_x = 6.0
        usable_w = max(60.0, float(self.width()) - pad_x * 2.0)
        tab_w = usable_w / n
        return QRectF(pad_x + idx * tab_w, 4.0, tab_w, float(self.height()) - 4.0)

    def _idx_at(self, x: float) -> int:
        for i in range(len(self._tabs)):
            r = self._tab_rect(i)
            if r.left() <= x <= r.right():
                return i
        return -1

    def mouseMoveEvent(self, ev: object) -> None:
        x, _y = event_pos_f(ev)
        idx = self._idx_at(x)
        if idx != self._hover_idx:
            self._hover_idx = idx
            self.update()

    def leaveEvent(self, _ev: object) -> None:
        self._hover_idx = -1
        self.update()

    def mousePressEvent(self, ev: object) -> None:
        x, _y = event_pos_f(ev)
        idx = self._idx_at(x)
        if 0 <= idx < len(self._tabs):
            key = self._tabs[idx][0]
            if key != self._active:
                self._active = key
                self.update()
                self.tab_changed.emit(key)

    def paintEvent(self, _ev: object) -> None:
        c = get_palette(self._theme)
        p = QPainter(self)
        p.setRenderHint(ANTIALIASING, True)

        w = float(self.width())
        h = float(self.height())
        p.fillRect(QRectF(0.0, 0.0, w, h), QColor(c["bg_canvas"]))

        # Continuous 1px bottom hairline under inactive tabs
        p.setPen(QPen(QColor(c["border_hairline"]), 1.0))
        p.drawLine(QPointF(0.0, h - 0.5), QPointF(w, h - 0.5))

        r_top = 7.0
        for idx, (key, label) in enumerate(self._tabs):
            tr = self._tab_rect(idx)
            is_active = key == self._active
            is_hover = idx == self._hover_idx
            if is_active:
                # 7px top-corner folder tab merged into bg_surface below
                x0, y0, x1, y1 = tr.left() + 0.5, tr.top() + 0.5, tr.right() - 0.5, h
                path = QPainterPath()
                path.moveTo(x0, y1)
                path.lineTo(x0, y0 + r_top)
                path.quadTo(x0, y0, x0 + r_top, y0)
                path.lineTo(x1 - r_top, y0)
                path.quadTo(x1, y0, x1, y0 + r_top)
                path.lineTo(x1, y1)

                fill_path = QPainterPath(path)
                fill_path.closeSubpath()
                p.setPen(NO_PEN)
                p.setBrush(QBrush(QColor(c["bg_surface"])))
                p.drawPath(fill_path)

                p.setPen(QPen(QColor(c["border_hairline"]), 1.0))
                p.setBrush(QBrush(QColor(0, 0, 0, 0)))
                p.drawPath(path)

            p.setFont(
                make_inter_font(
                    11,
                    FONT_WEIGHT_SEMIBOLD if is_active else FONT_WEIGHT_MEDIUM,
                    tabular=False,
                )
            )
            txt_col = c["text_primary"] if (is_active or is_hover) else c["text_muted"]
            p.setPen(QColor(txt_col))
            p.drawText(tr, ALIGN_CENTER, label)

        p.end()


class AtelierAccordion(QWidget):
    """Flat hairline collapsible section (zero card-inside-card nesting)."""

    def __init__(self, title: str, meta: str = "", parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self._open = False
        self._title = title
        self._meta = meta
        self._theme = "dark_studio"

        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(0)

        self._trigger = QPushButton()
        self._trigger.setObjectName("AccordionTrigger")
        self._trigger.setCursor(CURSOR_POINTING)
        self._trigger.clicked.connect(self.toggle)

        trig_row = QHBoxLayout(self._trigger)
        trig_row.setContentsMargins(2, 0, 2, 0)
        trig_row.setSpacing(6)
        self._icon_lbl = QLabel()
        self._icon_lbl.setFixedSize(14, 14)
        self._title_lbl = QLabel(title)
        self._title_lbl.setObjectName("ControlLabel")
        self._meta_lbl = QLabel(meta)
        self._meta_lbl.setObjectName("NumericReadout")
        trig_row.addWidget(self._icon_lbl)
        trig_row.addWidget(self._title_lbl, 1)
        trig_row.addWidget(self._meta_lbl)

        self._body = QWidget()
        self._body_layout = QVBoxLayout(self._body)
        self._body_layout.setContentsMargins(0, 4, 0, 8)
        self._body_layout.setSpacing(8)
        self._body.setVisible(False)

        root.addWidget(self._trigger)
        root.addWidget(self._body)
        self._refresh_icon()

    def body_layout(self) -> QVBoxLayout:
        return self._body_layout

    def set_meta(self, text: str) -> None:
        self._meta = text
        self._meta_lbl.setText(text)

    def set_theme(self, theme_name: str) -> None:
        self._theme = theme_name
        self._refresh_icon()

    def toggle(self) -> None:
        self._open = not self._open
        self._body.setVisible(self._open)
        self._refresh_icon()

    def _refresh_icon(self) -> None:
        c = get_palette(self._theme)
        icon = render_icon("chevron_down" if self._open else "chevron_right", c["text_secondary"], 13)
        self._icon_lbl.setPixmap(icon.pixmap(QSize(13, 13)))


class OverlayPopover(QFrame):
    """In-docker overlay scrim + 8px-radius border_strong panel (no OS window focus steal)."""

    closed = pyqtSignal()

    def __init__(self, title: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("PopoverScrim")
        self.setAttribute(WA_STYLED_BG, True)
        self.setFocusPolicy(STRONG_FOCUS)
        self.setVisible(False)

        outer = QVBoxLayout(self)
        outer.setContentsMargins(10, 44, 10, 14)
        outer.setSpacing(0)

        self._card = QFrame()
        self._card.setObjectName("PopoverSurface")
        self._card.setAttribute(WA_STYLED_BG, True)
        card_layout = QVBoxLayout(self._card)
        card_layout.setContentsMargins(10, 10, 10, 10)
        card_layout.setSpacing(8)

        head = QHBoxLayout()
        head.setContentsMargins(0, 0, 0, 0)
        head.setSpacing(6)
        self._title_lbl = QLabel(title)
        self._title_lbl.setObjectName("SheetTitle")
        self._close_btn = QPushButton()
        self._close_btn.setObjectName("IconButton")
        self._close_btn.setCursor(CURSOR_POINTING)
        self._close_btn.setToolTip("Close (Esc)")
        self._close_btn.clicked.connect(self.hide_popover)
        head.addWidget(self._title_lbl, 1)
        head.addWidget(self._close_btn)
        card_layout.addLayout(head)
        card_layout.addWidget(make_hairline())

        scroll = QScrollArea()
        scroll.setFrameShape(NO_FRAME)
        scroll.setWidgetResizable(True)
        scroll.setHorizontalScrollBarPolicy(1)  # ScrollBarAlwaysOff
        scroll.setSizePolicy(POLICY_EXPANDING, POLICY_EXPANDING)

        host = QWidget()
        host.setObjectName("SheetScrollHost")
        self._content_layout = QVBoxLayout(host)
        self._content_layout.setContentsMargins(0, 2, 2, 2)
        self._content_layout.setSpacing(6)
        scroll.setWidget(host)
        card_layout.addWidget(scroll, 1)

        outer.addWidget(self._card, 1)

    def content_layout(self) -> QVBoxLayout:
        return self._content_layout

    def set_theme(self, theme_name: str) -> None:
        c = get_palette(theme_name)
        self._close_btn.setIcon(render_icon("close", c["text_secondary"], 14))
        self._close_btn.setIconSize(QSize(14, 14))
        refresh_widget_style(self)

    def show_popover(self) -> None:
        self.raise_()
        self.setVisible(True)
        self.setFocus()

    def hide_popover(self) -> None:
        if self.isVisible():
            self.setVisible(False)
            self.closed.emit()

    def mousePressEvent(self, ev: object) -> None:
        x, y = event_pos_f(ev)
        if not self._card.geometry().contains(int(x), int(y)):
            self.hide_popover()

    def keyPressEvent(self, ev: object) -> None:
        key = ev.key() if hasattr(ev, "key") else None
        if key == KEY_ESCAPE:
            self.hide_popover()
            return
        super().keyPressEvent(ev)  # type: ignore[arg-type]


def clear_layout(layout: QVBoxLayout | QHBoxLayout) -> None:
    """Safely removes and deletes all child widgets/sub-layouts from a layout."""
    while layout.count():
        item = layout.takeAt(0)
        if item is None:
            continue
        w = item.widget()
        if w is not None:
            w.deleteLater()
        sub = item.layout()
        if sub is not None:
            clear_layout(sub)  # type: ignore[arg-type]


def apply_icon_btn(btn: QPushButton, icon_name: str, color_hex: str, size: int = 15) -> None:
    btn.setIcon(render_icon(icon_name, color_hex, size))
    btn.setIconSize(QSize(size, size))


def make_section_title(text: str) -> QLabel:
    lbl = QLabel(text.upper())
    lbl.setObjectName("SectionTitle")
    return lbl


def make_label(text: str, object_name: str = "ControlLabel") -> QLabel:
    lbl = QLabel(text)
    lbl.setObjectName(object_name)
    return lbl

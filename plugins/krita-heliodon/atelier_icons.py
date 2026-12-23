"""Pure QPainter 1.6px vector icon library + Logo A (Gnomon Monolith 'H') for Heliodon Krita."""

from __future__ import annotations

from functools import lru_cache

from .qt_compat import (
    ANTIALIASING,
    NO_BRUSH,
    NO_PEN,
    PEN_CAP_ROUND,
    PEN_JOIN_ROUND,
    QBrush,
    QColor,
    QIcon,
    QPainter,
    QPainterPath,
    QPen,
    QPixmap,
    QPointF,
    QRectF,
)


@lru_cache(maxsize=32)
def render_brand_pixmap(size: int = 18, theme_name: str = "dark_studio", dpr: float = 1.0) -> QPixmap:
    """Renders Logo A (Gnomon Monolith 'H') matching desktop IconBrand 1:1."""
    del theme_name  # signature kept for caller compatibility
    pixel_size = max(1, int(round(size * dpr)))
    pm = QPixmap(pixel_size, pixel_size)
    pm.fill(QColor(0, 0, 0, 0))
    if dpr != 1.0:
        pm.setDevicePixelRatio(float(dpr))

    p = QPainter(pm)
    p.setRenderHint(ANTIALIASING, True)
    scale = float(size) / 256.0
    p.scale(scale, scale)

    # Outer frame
    p.setPen(QPen(QColor("#343942"), 4.0))
    p.setBrush(QBrush(QColor("#181A1D")))
    p.drawRoundedRect(QRectF(4.0, 4.0, 248.0, 248.0), 52.0, 52.0)

    # Inner frame
    p.setPen(NO_PEN)
    p.setBrush(QBrush(QColor("#212428")))
    p.drawRoundedRect(QRectF(24.0, 24.0, 208.0, 208.0), 32.0, 32.0)

    # Left & right pillars
    p.setBrush(QBrush(QColor("#ECEEF0")))
    p.drawRect(QRectF(62.0, 56.0, 36.0, 144.0))
    p.setBrush(QBrush(QColor("#9DA3AC")))
    p.drawRect(QRectF(158.0, 56.0, 36.0, 144.0))

    # Angled Prussian Slate crossbar
    crossbar = QPainterPath()
    crossbar.moveTo(98.0, 142.0)
    crossbar.lineTo(158.0, 98.0)
    crossbar.lineTo(158.0, 122.0)
    crossbar.lineTo(98.0, 166.0)
    crossbar.closeSubpath()
    p.setBrush(QBrush(QColor("#3A748A")))
    p.drawPath(crossbar)

    # Cast shadow under-bridge
    shadow = QPainterPath()
    shadow.moveTo(98.0, 166.0)
    shadow.lineTo(158.0, 122.0)
    shadow.lineTo(158.0, 146.0)
    shadow.lineTo(98.0, 188.0)
    shadow.closeSubpath()
    p.setBrush(QBrush(QColor("#2B3038")))
    p.drawPath(shadow)

    # Top-right notch
    p.setBrush(QBrush(QColor("#3A748A")))
    p.drawRect(QRectF(198.0, 56.0, 6.0, 28.0))

    p.end()
    return pm


def _pen(color_hex: str, stroke: float) -> QPen:
    pen = QPen(QColor(color_hex), stroke)
    pen.setCapStyle(PEN_CAP_ROUND)
    pen.setJoinStyle(PEN_JOIN_ROUND)
    return pen


@lru_cache(maxsize=256)
def render_icon_pixmap(name: str, color_hex: str, size: int = 16) -> QPixmap:
    """Renders a crisp 1.6px vector icon onto a transparent QPixmap."""
    pm = QPixmap(size, size)
    pm.fill(QColor(0, 0, 0, 0))
    p = QPainter(pm)
    p.setRenderHint(ANTIALIASING, True)

    sc = float(size) / 24.0
    stroke = max(1.3, 1.6 * (float(size) / 16.0))
    p.setPen(_pen(color_hex, stroke))
    p.setBrush(NO_BRUSH)

    def pt(x: float, y: float) -> QPointF:
        return QPointF(x * sc, y * sc)

    if name == "undo":
        p.drawLine(pt(9, 14), pt(4, 9))
        p.drawLine(pt(4, 9), pt(9, 4))
        path = QPainterPath(pt(4, 9))
        path.lineTo(pt(14.5, 9))
        path.cubicTo(pt(19, 9), pt(20, 12), pt(20, 14.5))
        path.cubicTo(pt(20, 17), pt(18.5, 19), pt(15, 19))
        path.lineTo(pt(11, 19))
        p.drawPath(path)
    elif name == "redo":
        p.drawLine(pt(15, 14), pt(20, 9))
        p.drawLine(pt(20, 9), pt(15, 4))
        path = QPainterPath(pt(20, 9))
        path.lineTo(pt(9.5, 9))
        path.cubicTo(pt(5, 9), pt(4, 12), pt(4, 14.5))
        path.cubicTo(pt(4, 17), pt(5.5, 19), pt(9, 19))
        path.lineTo(pt(13, 19))
        p.drawPath(path)
    elif name == "gizmo":
        p.drawEllipse(QRectF(7.5 * sc, 7.5 * sc, 9 * sc, 9 * sc))
        for x1, y1, x2, y2 in (
            (12, 2.5, 12, 5.2),
            (12, 18.8, 12, 21.5),
            (2.5, 12, 5.2, 12),
            (18.8, 12, 21.5, 12),
            (5.3, 5.3, 7.2, 7.2),
            (16.8, 16.8, 18.7, 18.7),
        ):
            p.drawLine(pt(x1, y1), pt(x2, y2))
    elif name == "eyedropper":
        p.drawLine(pt(14.5, 5.5), pt(18.5, 9.5))
        path = QPainterPath(pt(16.5, 3.5))
        path.lineTo(pt(20.5, 7.5))
        path.lineTo(pt(10.5, 17.5))
        path.lineTo(pt(5.0, 19.0))
        path.lineTo(pt(6.5, 13.5))
        path.closeSubpath()
        p.drawPath(path)
    elif name == "more":
        p.setPen(NO_PEN)
        p.setBrush(QBrush(QColor(color_hex)))
        for cx in (6.0, 12.0, 18.0):
            p.drawEllipse(pt(cx, 12.0), 1.6 * sc, 1.6 * sc)
    elif name == "chevron_down":
        p.drawLine(pt(6, 9), pt(12, 15))
        p.drawLine(pt(12, 15), pt(18, 9))
    elif name == "chevron_up":
        p.drawLine(pt(6, 15), pt(12, 9))
        p.drawLine(pt(12, 9), pt(18, 15))
    elif name == "chevron_right":
        p.drawLine(pt(9, 6), pt(15, 12))
        p.drawLine(pt(15, 12), pt(9, 18))
    elif name == "close":
        p.drawLine(pt(6, 6), pt(18, 18))
        p.drawLine(pt(18, 6), pt(6, 18))
    elif name == "check":
        p.drawLine(pt(5, 12.5), pt(10, 17.5))
        p.drawLine(pt(10, 17.5), pt(19, 7))
    elif name == "flip_h":
        p.drawLine(pt(12, 3), pt(12, 21))
        tri_l = QPainterPath(pt(4, 17))
        tri_l.lineTo(pt(9, 17))
        tri_l.lineTo(pt(9, 7))
        tri_l.closeSubpath()
        p.drawPath(tri_l)
        tri_r = QPainterPath(pt(20, 17))
        tri_r.lineTo(pt(15, 17))
        tri_r.lineTo(pt(15, 7))
        tri_r.closeSubpath()
        p.drawPath(tri_r)
    elif name == "lock":
        p.drawRoundedRect(QRectF(5 * sc, 11 * sc, 14 * sc, 9 * sc), 2 * sc, 2 * sc)
        arc = QPainterPath(pt(8, 11))
        arc.lineTo(pt(8, 7.5))
        arc.cubicTo(pt(8, 4.5), pt(16, 4.5), pt(16, 7.5))
        arc.lineTo(pt(16, 11))
        p.drawPath(arc)
    elif name == "unlock":
        p.drawRoundedRect(QRectF(5 * sc, 11 * sc, 14 * sc, 9 * sc), 2 * sc, 2 * sc)
        arc = QPainterPath(pt(8, 11))
        arc.lineTo(pt(8, 7.5))
        arc.cubicTo(pt(8, 4.5), pt(15.5, 4.5), pt(15.5, 7.0))
        p.drawPath(arc)
    elif name == "frame":
        p.drawRoundedRect(QRectF(4 * sc, 4 * sc, 16 * sc, 16 * sc), 2 * sc, 2 * sc)
        p.drawRoundedRect(QRectF(8 * sc, 8 * sc, 8 * sc, 8 * sc), 1 * sc, 1 * sc)
    elif name == "sun":
        p.drawEllipse(QRectF(8 * sc, 8 * sc, 8 * sc, 8 * sc))
        for x1, y1, x2, y2 in (
            (12, 2.5, 12, 5),
            (12, 19, 12, 21.5),
            (2.5, 12, 5, 12),
            (19, 12, 21.5, 12),
            (5.3, 5.3, 7, 7),
            (17, 17, 18.7, 18.7),
            (17, 7, 18.7, 5.3),
            (5.3, 18.7, 7, 17),
        ):
            p.drawLine(pt(x1, y1), pt(x2, y2))
    elif name == "moon":
        path = QPainterPath(pt(19.5, 14.5))
        path.arcTo(QRectF(5 * sc, 4 * sc, 15 * sc, 15 * sc), -20, -250)
        path.cubicTo(pt(10, 14), pt(13.5, 16.5), pt(19.5, 14.5))
        p.drawPath(path)
    elif name == "squint":
        arc = QPainterPath(pt(3, 12))
        arc.quadTo(pt(12, 5), pt(21, 12))
        arc.quadTo(pt(12, 19), pt(3, 12))
        p.drawPath(arc)
        p.drawEllipse(QRectF(9.5 * sc, 9.5 * sc, 5 * sc, 5 * sc))
    elif name == "terminator":
        p.drawEllipse(QRectF(4 * sc, 4 * sc, 16 * sc, 16 * sc))
        curve = QPainterPath(pt(12, 4))
        curve.cubicTo(pt(16, 8), pt(16, 16), pt(12, 20))
        p.drawPath(curve)
    elif name == "eye":
        arc = QPainterPath(pt(2.5, 12))
        arc.quadTo(pt(12, 5.5), pt(21.5, 12))
        arc.quadTo(pt(12, 18.5), pt(2.5, 12))
        p.drawPath(arc)
        p.drawEllipse(QRectF(9.5 * sc, 9.5 * sc, 5 * sc, 5 * sc))
    elif name == "eye_off":
        arc = QPainterPath(pt(3, 12))
        arc.quadTo(pt(12, 6), pt(21, 12))
        p.drawPath(arc)
        p.drawLine(pt(4, 4), pt(20, 20))
    elif name == "plus":
        p.drawLine(pt(12, 5), pt(12, 19))
        p.drawLine(pt(5, 12), pt(19, 12))
    elif name == "trash":
        p.drawLine(pt(4, 7), pt(20, 7))
        p.drawLine(pt(9, 4), pt(15, 4))
        p.drawRoundedRect(QRectF(6.5 * sc, 7 * sc, 11 * sc, 13 * sc), 1.5 * sc, 1.5 * sc)
        p.drawLine(pt(10, 10.5), pt(10, 16.5))
        p.drawLine(pt(14, 10.5), pt(14, 16.5))
    elif name == "upload":
        p.drawLine(pt(12, 15), pt(12, 4))
        p.drawLine(pt(7.5, 8.5), pt(12, 4))
        p.drawLine(pt(16.5, 8.5), pt(12, 4))
        tray = QPainterPath(pt(4, 15))
        tray.lineTo(pt(4, 19.5))
        tray.lineTo(pt(20, 19.5))
        tray.lineTo(pt(20, 15))
        p.drawPath(tray)
    elif name == "download":
        p.drawLine(pt(12, 4), pt(12, 15))
        p.drawLine(pt(7.5, 10.5), pt(12, 15))
        p.drawLine(pt(16.5, 10.5), pt(12, 15))
        tray = QPainterPath(pt(4, 15))
        tray.lineTo(pt(4, 19.5))
        tray.lineTo(pt(20, 19.5))
        tray.lineTo(pt(20, 15))
        p.drawPath(tray)
    elif name == "copy":
        p.drawRoundedRect(QRectF(9 * sc, 9 * sc, 11 * sc, 11 * sc), 2 * sc, 2 * sc)
        back = QPainterPath(pt(15, 9))
        back.lineTo(pt(15, 5))
        back.lineTo(pt(5, 5))
        back.lineTo(pt(5, 15))
        back.lineTo(pt(9, 15))
        p.drawPath(back)
    elif name == "camera":
        p.drawRoundedRect(QRectF(3.5 * sc, 7 * sc, 17 * sc, 12 * sc), 2 * sc, 2 * sc)
        p.drawLine(pt(8.5, 7), pt(10, 4.5))
        p.drawLine(pt(10, 4.5), pt(14, 4.5))
        p.drawLine(pt(14, 4.5), pt(15.5, 7))
        p.drawEllipse(QRectF(9 * sc, 10 * sc, 6 * sc, 6 * sc))
    elif name == "reset":
        arc = QPainterPath(pt(18.5, 9.5))
        arc.arcTo(QRectF(5 * sc, 5 * sc, 14 * sc, 14 * sc), 25, 290)
        p.drawPath(arc)
        p.drawLine(pt(19, 4.5), pt(19, 9.5))
        p.drawLine(pt(14.5, 9.5), pt(19, 9.5))
    elif name == "hdri":
        p.drawEllipse(QRectF(4 * sc, 4 * sc, 16 * sc, 16 * sc))
        p.drawLine(pt(4, 12), pt(20, 12))
        p.drawEllipse(QRectF(8.5 * sc, 4 * sc, 7 * sc, 16 * sc))
    elif name == "sample":
        p.drawRoundedRect(QRectF(4 * sc, 4 * sc, 16 * sc, 16 * sc), 2 * sc, 2 * sc)
        p.drawEllipse(QRectF(7.5 * sc, 7.5 * sc, 4 * sc, 4 * sc))
        p.drawLine(pt(5, 18), pt(11, 13))
        p.drawLine(pt(11, 13), pt(14.5, 16))
        p.drawLine(pt(14.5, 16), pt(18.5, 11.5))
    elif name == "layers":
        top = QPainterPath(pt(12, 4))
        top.lineTo(pt(20.5, 8.5))
        top.lineTo(pt(12, 13))
        top.lineTo(pt(3.5, 8.5))
        top.closeSubpath()
        p.drawPath(top)
        p.drawLine(pt(3.5, 13), pt(12, 17.5))
        p.drawLine(pt(12, 17.5), pt(20.5, 13))
        p.drawLine(pt(3.5, 17), pt(12, 21.5))
        p.drawLine(pt(12, 21.5), pt(20.5, 17))
    elif name == "paste":
        p.drawRoundedRect(QRectF(6 * sc, 5 * sc, 12 * sc, 15 * sc), 2 * sc, 2 * sc)
        p.drawRoundedRect(QRectF(9 * sc, 3 * sc, 6 * sc, 3.5 * sc), 1 * sc, 1 * sc)
        p.drawLine(pt(9, 11), pt(15, 11))
        p.drawLine(pt(9, 15), pt(13.5, 15))
    elif name == "overlay":
        # Floating transparent canvas overlay window icon
        p.drawRoundedRect(QRectF(4 * sc, 5 * sc, 11.5 * sc, 11.5 * sc), 2 * sc, 2 * sc)
        p.drawRoundedRect(QRectF(9.5 * sc, 8.5 * sc, 10.5 * sc, 10.5 * sc), 2 * sc, 2 * sc)
    elif name == "move":
        # 4-way drag arrows for floating overlay handle
        p.drawLine(pt(12, 3.5), pt(12, 20.5))
        p.drawLine(pt(3.5, 12), pt(20.5, 12))
        p.drawLine(pt(9.5, 6), pt(12, 3.5))
        p.drawLine(pt(14.5, 6), pt(12, 3.5))
        p.drawLine(pt(9.5, 18), pt(12, 20.5))
        p.drawLine(pt(14.5, 18), pt(12, 20.5))
        p.drawLine(pt(6, 9.5), pt(3.5, 12))
        p.drawLine(pt(6, 14.5), pt(3.5, 12))
        p.drawLine(pt(18, 9.5), pt(20.5, 12))
        p.drawLine(pt(18, 14.5), pt(20.5, 12))
    elif name == "dock_return":
        # Return floating window back into side docker panel
        p.drawRoundedRect(QRectF(3.5 * sc, 4.5 * sc, 17 * sc, 15 * sc), 2 * sc, 2 * sc)
        p.drawLine(pt(14.5, 4.5), pt(14.5, 19.5))
        p.drawLine(pt(7, 12), pt(12, 12))
        p.drawLine(pt(9.5, 9.5), pt(12, 12))
        p.drawLine(pt(9.5, 14.5), pt(12, 12))
    elif name == "resize_grip":
        # Subtle bottom-right diagonal resize corner lines
        p.drawLine(pt(10, 20), pt(20, 10))
        p.drawLine(pt(15, 20), pt(20, 15))
    elif name == "swap_h":
        # Horizontal bidirectional arrow for inverted mouse orbit
        p.drawLine(pt(4, 12), pt(20, 12))
        p.drawLine(pt(8, 8), pt(4, 12))
        p.drawLine(pt(8, 16), pt(4, 12))
        p.drawLine(pt(16, 8), pt(20, 12))
        p.drawLine(pt(16, 16), pt(20, 12))
    elif name == "guides":
        p.drawEllipse(QRectF(5.0 * sc, 4.0 * sc, 14.0 * sc, 14.0 * sc))
        brow = QPainterPath(pt(5.0, 11.0))
        brow.quadTo(pt(12.0, 13.5), pt(19.0, 11.0))
        p.drawPath(brow)
        meridian = QPainterPath(pt(12.0, 4.0))
        meridian.quadTo(pt(14.5, 11.0), pt(12.0, 18.0))
        p.drawPath(meridian)
        p.drawLine(pt(3.0, 20.0), pt(21.0, 20.0))

    p.end()
    return pm


@lru_cache(maxsize=256)
def render_icon(name: str, color_hex: str, size: int = 16) -> QIcon:
    """Builds a QIcon from `render_icon_pixmap`."""
    return QIcon(render_icon_pixmap(name, color_hex, size))

"""PyQt5 (Krita 5.x) / PyQt6 (Krita 6.x) compatibility layer for Heliodon."""

from __future__ import annotations

from functools import lru_cache
from pathlib import Path

try:
    from PyQt6 import QtCore, QtGui, QtWidgets
    from PyQt6.QtCore import QEvent, Qt

    IS_PYQT6 = True
except ImportError:
    from PyQt5 import QtCore, QtGui, QtWidgets
    from PyQt5.QtCore import QEvent, Qt

    IS_PYQT6 = False

QByteArray = QtCore.QByteArray
QBuffer = QtCore.QBuffer
QEasingCurve = QtCore.QEasingCurve
QFileSystemWatcher = QtCore.QFileSystemWatcher
QMimeData = QtCore.QMimeData
QPoint = QtCore.QPoint
QPointF = QtCore.QPointF
QPropertyAnimation = QtCore.QPropertyAnimation
QRect = QtCore.QRect
QRectF = QtCore.QRectF
QSize = QtCore.QSize
QTimer = QtCore.QTimer
QVariantAnimation = QtCore.QVariantAnimation
pyqtSignal = QtCore.pyqtSignal

QBrush = QtGui.QBrush
QColor = QtGui.QColor
QFont = QtGui.QFont
QFontDatabase = QtGui.QFontDatabase
QGuiApplication = QtGui.QGuiApplication
QIcon = QtGui.QIcon
QImage = QtGui.QImage
QPainter = QtGui.QPainter
QPainterPath = QtGui.QPainterPath
QPen = QtGui.QPen
QPixmap = QtGui.QPixmap
QPolygonF = QtGui.QPolygonF
QRadialGradient = QtGui.QRadialGradient

QApplication = QtWidgets.QApplication
QCheckBox = QtWidgets.QCheckBox
QColorDialog = QtWidgets.QColorDialog
QComboBox = QtWidgets.QComboBox
QDockWidget = QtWidgets.QDockWidget
QFileDialog = QtWidgets.QFileDialog
QFrame = QtWidgets.QFrame
QGraphicsOpacityEffect = QtWidgets.QGraphicsOpacityEffect
QGridLayout = QtWidgets.QGridLayout
QHBoxLayout = QtWidgets.QHBoxLayout
QLabel = QtWidgets.QLabel
QLineEdit = QtWidgets.QLineEdit
QMenu = QtWidgets.QMenu
QPushButton = QtWidgets.QPushButton
QScrollArea = QtWidgets.QScrollArea
QSizePolicy = QtWidgets.QSizePolicy
QSlider = QtWidgets.QSlider
QStackedWidget = QtWidgets.QStackedWidget
QToolButton = QtWidgets.QToolButton
QVBoxLayout = QtWidgets.QVBoxLayout
QWidget = QtWidgets.QWidget


if IS_PYQT6:
    IMAGE_FORMAT_RGBA8888 = QImage.Format.Format_RGBA8888
    IMAGE_FORMAT_ARGB32 = QImage.Format.Format_ARGB32
    COMP_DEST_IN = QPainter.CompositionMode.CompositionMode_DestinationIn
    ALIGN_CENTER = Qt.AlignmentFlag.AlignCenter
    ALIGN_LEFT = Qt.AlignmentFlag.AlignLeft
    ALIGN_RIGHT = Qt.AlignmentFlag.AlignRight
    ALIGN_TOP = Qt.AlignmentFlag.AlignTop
    ALIGN_BOTTOM = Qt.AlignmentFlag.AlignBottom
    ALIGN_HCENTER = Qt.AlignmentFlag.AlignHCenter
    ALIGN_VCENTER = Qt.AlignmentFlag.AlignVCenter
    HORIZONTAL = Qt.Orientation.Horizontal
    LEFT_BUTTON = Qt.MouseButton.LeftButton
    RIGHT_BUTTON = Qt.MouseButton.RightButton
    MIDDLE_BUTTON = Qt.MouseButton.MiddleButton
    NO_SCROLLBAR = Qt.ScrollBarPolicy.ScrollBarAlwaysOff
    SCROLLBAR_AS_NEEDED = Qt.ScrollBarPolicy.ScrollBarAsNeeded
    POLICY_EXPANDING = QSizePolicy.Policy.Expanding
    POLICY_PREFERRED = QSizePolicy.Policy.Preferred
    POLICY_FIXED = QSizePolicy.Policy.Fixed
    POLICY_IGNORED = QSizePolicy.Policy.Ignored
    TOOLBUTTON_MENU_INSTANT = QToolButton.ToolButtonPopupMode.MenuButtonPopup
    NO_FRAME = QFrame.Shape.NoFrame
    HLINE_FRAME = QFrame.Shape.HLine
    WA_STYLED_BG = Qt.WidgetAttribute.WA_StyledBackground
    WA_TRANSPARENT_MOUSE = Qt.WidgetAttribute.WA_TransparentForMouseEvents
    WA_TRANSLUCENT_BG = Qt.WidgetAttribute.WA_TranslucentBackground
    WIN_FRAMELESS = Qt.WindowType.FramelessWindowHint
    WIN_TOOL = Qt.WindowType.Tool
    WIN_TRANSPARENT_INPUT = Qt.WindowType.WindowTransparentForInput
    IODEVICE_WRITE_ONLY = QtCore.QIODevice.OpenModeFlag.WriteOnly
    CLICK_FOCUS = Qt.FocusPolicy.ClickFocus
    STRONG_FOCUS = Qt.FocusPolicy.StrongFocus
    EVENT_SHORTCUT_OVERRIDE = QEvent.Type.ShortcutOverride
    EVENT_KEY_PRESS = QEvent.Type.KeyPress
    EVENT_KEY_RELEASE = QEvent.Type.KeyRelease
    MOD_SHIFT = Qt.KeyboardModifier.ShiftModifier
    MOD_ALT = Qt.KeyboardModifier.AltModifier
    MOD_CTRL = Qt.KeyboardModifier.ControlModifier
    KEY_ALT = Qt.Key.Key_Alt
    KEY_ESCAPE = Qt.Key.Key_Escape
    KEY_RETURN = Qt.Key.Key_Return
    KEY_ENTER = Qt.Key.Key_Enter
    KEY_LEFT = Qt.Key.Key_Left
    KEY_RIGHT = Qt.Key.Key_Right
    KEY_UP = Qt.Key.Key_Up
    KEY_DOWN = Qt.Key.Key_Down
    KEY_F2 = Qt.Key.Key_F2
    KEY_SPACE = Qt.Key.Key_Space
    KEY_G = Qt.Key.Key_G
    KEY_M = Qt.Key.Key_M
    KEY_I = Qt.Key.Key_I
    KEY_R = Qt.Key.Key_R
    KEY_S = Qt.Key.Key_S
    KEY_Z = Qt.Key.Key_Z
    KEY_Y = Qt.Key.Key_Y
    KEY_1 = Qt.Key.Key_1
    KEY_2 = Qt.Key.Key_2
    KEY_3 = Qt.Key.Key_3
    CURSOR_CROSS = Qt.CursorShape.CrossCursor
    CURSOR_ARROW = Qt.CursorShape.ArrowCursor
    CURSOR_SIZE_HOR = Qt.CursorShape.SizeHorCursor
    CURSOR_POINTING = Qt.CursorShape.PointingHandCursor
    CURSOR_OPEN_HAND = Qt.CursorShape.OpenHandCursor
    CURSOR_CLOSED_HAND = Qt.CursorShape.ClosedHandCursor
    CURSOR_SIZE_FDIAG = Qt.CursorShape.SizeFDiagCursor
    ANTIALIASING = QPainter.RenderHint.Antialiasing
    PEN_CAP_ROUND = Qt.PenCapStyle.RoundCap
    PEN_JOIN_ROUND = Qt.PenJoinStyle.RoundJoin
    NO_PEN = Qt.PenStyle.NoPen
    NO_BRUSH = Qt.BrushStyle.NoBrush
    EASING_OUT_CUBIC = QEasingCurve.Type.OutCubic
    FONT_WEIGHT_REGULAR = QFont.Weight.Normal
    FONT_WEIGHT_MEDIUM = QFont.Weight.Medium
    FONT_WEIGHT_SEMIBOLD = QFont.Weight.DemiBold
else:
    IMAGE_FORMAT_RGBA8888 = QImage.Format_RGBA8888
    IMAGE_FORMAT_ARGB32 = QImage.Format_ARGB32
    COMP_DEST_IN = QPainter.CompositionMode_DestinationIn
    ALIGN_CENTER = Qt.AlignCenter
    ALIGN_LEFT = Qt.AlignLeft
    ALIGN_RIGHT = Qt.AlignRight
    ALIGN_TOP = Qt.AlignTop
    ALIGN_BOTTOM = Qt.AlignBottom
    ALIGN_HCENTER = Qt.AlignHCenter
    ALIGN_VCENTER = Qt.AlignVCenter
    HORIZONTAL = Qt.Horizontal
    LEFT_BUTTON = Qt.LeftButton
    RIGHT_BUTTON = Qt.RightButton
    MIDDLE_BUTTON = Qt.MidButton
    NO_SCROLLBAR = Qt.ScrollBarAlwaysOff
    SCROLLBAR_AS_NEEDED = Qt.ScrollBarAsNeeded
    POLICY_EXPANDING = QSizePolicy.Expanding
    POLICY_PREFERRED = QSizePolicy.Preferred
    POLICY_FIXED = QSizePolicy.Fixed
    POLICY_IGNORED = QSizePolicy.Ignored
    TOOLBUTTON_MENU_INSTANT = QToolButton.MenuButtonPopup
    NO_FRAME = QFrame.NoFrame
    HLINE_FRAME = QFrame.HLine
    WA_STYLED_BG = Qt.WA_StyledBackground
    WA_TRANSPARENT_MOUSE = Qt.WA_TransparentForMouseEvents
    WA_TRANSLUCENT_BG = Qt.WA_TranslucentBackground
    WIN_FRAMELESS = Qt.FramelessWindowHint
    WIN_TOOL = Qt.Tool
    WIN_TRANSPARENT_INPUT = Qt.WindowTransparentForInput
    IODEVICE_WRITE_ONLY = QtCore.QIODevice.WriteOnly
    CLICK_FOCUS = Qt.ClickFocus
    STRONG_FOCUS = Qt.StrongFocus
    EVENT_SHORTCUT_OVERRIDE = QEvent.ShortcutOverride
    EVENT_KEY_PRESS = QEvent.KeyPress
    EVENT_KEY_RELEASE = QEvent.KeyRelease
    MOD_SHIFT = Qt.ShiftModifier
    MOD_ALT = Qt.AltModifier
    MOD_CTRL = Qt.ControlModifier
    KEY_ALT = Qt.Key_Alt
    KEY_ESCAPE = Qt.Key_Escape
    KEY_RETURN = Qt.Key_Return
    KEY_ENTER = Qt.Key_Enter
    KEY_LEFT = Qt.Key_Left
    KEY_RIGHT = Qt.Key_Right
    KEY_UP = Qt.Key_Up
    KEY_DOWN = Qt.Key_Down
    KEY_F2 = Qt.Key_F2
    KEY_SPACE = Qt.Key_Space
    KEY_G = Qt.Key_G
    KEY_M = Qt.Key_M
    KEY_I = Qt.Key_I
    KEY_R = Qt.Key_R
    KEY_S = Qt.Key_S
    KEY_Z = Qt.Key_Z
    KEY_Y = Qt.Key_Y
    KEY_1 = Qt.Key_1
    KEY_2 = Qt.Key_2
    KEY_3 = Qt.Key_3
    CURSOR_CROSS = Qt.CrossCursor
    CURSOR_ARROW = Qt.ArrowCursor
    CURSOR_SIZE_HOR = Qt.SizeHorCursor
    CURSOR_POINTING = Qt.PointingHandCursor
    CURSOR_OPEN_HAND = Qt.OpenHandCursor
    CURSOR_CLOSED_HAND = Qt.ClosedHandCursor
    CURSOR_SIZE_FDIAG = Qt.SizeFDiagCursor
    ANTIALIASING = QPainter.Antialiasing
    PEN_CAP_ROUND = Qt.RoundCap
    PEN_JOIN_ROUND = Qt.RoundJoin
    NO_PEN = Qt.NoPen
    NO_BRUSH = Qt.NoBrush
    EASING_OUT_CUBIC = QEasingCurve.OutCubic
    FONT_WEIGHT_REGULAR = QFont.Normal
    FONT_WEIGHT_MEDIUM = QFont.Medium
    FONT_WEIGHT_SEMIBOLD = QFont.DemiBold


def qimage_byte_count(img: QImage) -> int:
    """Returns byte count safely across PyQt5 (`byteCount`) and PyQt6 (`sizeInBytes`)."""
    if hasattr(img, "sizeInBytes"):
        return int(img.sizeInBytes())
    return int(img.byteCount())


def event_modifiers(event: object) -> tuple[bool, bool, bool]:
    """Returns `(shift_held, alt_held, ctrl_held)` across PyQt5 and PyQt6."""
    mods = event.modifiers() if hasattr(event, "modifiers") else 0
    return (
        bool(mods & MOD_SHIFT),
        bool(mods & MOD_ALT),
        bool(mods & MOD_CTRL),
    )


def event_pos_f(event: object) -> tuple[float, float]:
    """Returns `(x, y)` in widget-local logical pixels across PyQt5 and PyQt6."""
    if hasattr(event, "position"):
        p = event.position()
        return float(p.x()), float(p.y())
    if hasattr(event, "localPos"):
        p = event.localPos()
        return float(p.x()), float(p.y())
    p = event.pos()
    return float(p.x()), float(p.y())


def event_global_pos(event: object) -> QPoint:
    """Returns screen-global `QPoint` safely across PyQt5 and PyQt6."""
    if hasattr(event, "globalPosition"):
        return event.globalPosition().toPoint()  # type: ignore[attr-defined]
    if hasattr(event, "globalPos"):
        return event.globalPos()  # type: ignore[attr-defined]
    return QPoint(0, 0)


def exec_menu(menu: QMenu, global_pos: QPoint) -> object:
    """Executes a QMenu synchronously on PyQt5 (`exec_`) and PyQt6 (`exec`)."""
    if hasattr(menu, "exec"):
        return menu.exec(global_pos)
    return menu.exec_(global_pos)


def wheel_delta_y(event: object) -> float:
    """Returns vertical wheel delta in degrees-equivalent steps across PyQt5/PyQt6."""
    return float(event.angleDelta().y()) / 120.0


def text_width(fm: object, txt: str) -> int:
    """Returns horizontal pixel width across PyQt5 (`width`) and PyQt6 (`horizontalAdvance`)."""
    if hasattr(fm, "horizontalAdvance"):
        return int(fm.horizontalAdvance(txt))
    return int(fm.width(txt))


@lru_cache(maxsize=64)
def make_inter_font(pixel_size: int, weight: int = FONT_WEIGHT_MEDIUM, tabular: bool = False) -> QFont:
    """Builds an Inter QFont with crisp pixel sizing and best-effort tabular-nums."""
    font = QFont("Inter")
    font.setPixelSize(max(9, int(pixel_size)))
    font.setWeight(weight)  # type: ignore[arg-type]
    if tabular and hasattr(font, "setFeature") and hasattr(QFont, "Tag"):
        try:
            font.setFeature(QFont.Tag(b"tnum"), 1)
        except Exception:
            pass
    return font


def refresh_widget_style(widget: QWidget) -> None:
    """Re-polishes a widget after changing a dynamic QSS property."""
    style = widget.style()
    if style is not None:
        style.unpolish(widget)
        style.polish(widget)
    widget.update()


def mime_urls_to_paths(mime: object) -> list[Path]:
    """Extracts local file Paths from QMimeData across PyQt5/PyQt6."""
    if mime is None or not hasattr(mime, "hasUrls") or not mime.hasUrls():
        return []
    out: list[Path] = []
    for url in mime.urls():
        if hasattr(url, "isLocalFile") and url.isLocalFile():
            local = url.toLocalFile()
            if local:
                out.append(Path(local))
    return out

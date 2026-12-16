package com.heliodon.app.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.heliodon.app.ui.theme.LocalHeliodonColors

/**
 * Gnomon Monolith 'H' brand mark — exact geometry from desktop Icons.tsx IconBrand (256x256).
 */
@Composable
fun AtelierBrandIcon(
    modifier: Modifier = Modifier,
    size: Dp = 24.dp,
) {
    Canvas(modifier = modifier.size(size)) {
        val s = this.size.minDimension / 256f
        // Outer plinth
        drawRoundRect(
            color = Color(0xFF181A1D),
            topLeft = Offset(4f * s, 4f * s),
            size = Size(248f * s, 248f * s),
            cornerRadius = CornerRadius(52f * s, 52f * s),
        )
        drawRoundRect(
            color = Color(0xFF343942),
            topLeft = Offset(4f * s, 4f * s),
            size = Size(248f * s, 248f * s),
            cornerRadius = CornerRadius(52f * s, 52f * s),
            style = Stroke(width = 4f * s),
        )
        // Inner face
        drawRoundRect(
            color = Color(0xFF212428),
            topLeft = Offset(24f * s, 24f * s),
            size = Size(208f * s, 208f * s),
            cornerRadius = CornerRadius(32f * s, 32f * s),
        )
        // Left monolith pillar
        drawRect(
            color = Color(0xFFECEEF0),
            topLeft = Offset(62f * s, 56f * s),
            size = Size(36f * s, 144f * s),
        )
        // Right monolith pillar
        drawRect(
            color = Color(0xFF9DA3AC),
            topLeft = Offset(158f * s, 56f * s),
            size = Size(36f * s, 144f * s),
        )
        // Gnomon Prussian Slate beam
        val beam = Path().apply {
            moveTo(98f * s, 142f * s)
            lineTo(158f * s, 98f * s)
            lineTo(158f * s, 122f * s)
            lineTo(98f * s, 166f * s)
            close()
        }
        drawPath(beam, color = Color(0xFF3A748A))
        // Gnomon cast shadow
        val shadow = Path().apply {
            moveTo(98f * s, 166f * s)
            lineTo(158f * s, 122f * s)
            lineTo(158f * s, 146f * s)
            lineTo(98f * s, 188f * s)
            close()
        }
        drawPath(shadow, color = Color(0xFF2B3038))
        // Accent notch
        drawRect(
            color = Color(0xFF3A748A),
            topLeft = Offset(198f * s, 56f * s),
            size = Size(6f * s, 28f * s),
        )
    }
}

@Composable
private fun Vector24Icon(
    modifier: Modifier = Modifier,
    size: Dp = 16.dp,
    tint: Color = LocalHeliodonColors.current.textSecondary,
    strokeDp: Float = 1.6f,
    drawBlock: DrawScope.(u: Float, stroke: Stroke, tint: Color) -> Unit,
) {
    Canvas(modifier = modifier.size(size)) {
        val u = this.size.minDimension / 24f
        val stroke = Stroke(
            width = (strokeDp * density).coerceAtLeast(1.6f),
            cap = StrokeCap.Round,
            join = StrokeJoin.Round,
        )
        drawBlock(u, stroke, tint)
    }
}

@Composable
fun IconUndo(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val p1 = Path().apply {
            moveTo(9f * u, 14f * u)
            lineTo(4f * u, 9f * u)
            lineTo(9f * u, 4f * u)
        }
        drawPath(p1, c, style = stroke)
        val p2 = Path().apply {
            moveTo(4f * u, 9f * u)
            lineTo(14.5f * u, 9f * u)
            cubicTo(17.5376f * u, 9f * u, 20f * u, 11.4624f * u, 20f * u, 14.5f * u)
            cubicTo(20f * u, 17.5376f * u, 17.5376f * u, 20f * u, 14.5f * u, 20f * u)
            lineTo(11f * u, 20f * u)
        }
        drawPath(p2, c, style = stroke)
    }
}

@Composable
fun IconRedo(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val p1 = Path().apply {
            moveTo(15f * u, 14f * u)
            lineTo(20f * u, 9f * u)
            lineTo(15f * u, 4f * u)
        }
        drawPath(p1, c, style = stroke)
        val p2 = Path().apply {
            moveTo(20f * u, 9f * u)
            lineTo(9.5f * u, 9f * u)
            cubicTo(6.4624f * u, 9f * u, 4f * u, 11.4624f * u, 4f * u, 14.5f * u)
            cubicTo(4f * u, 17.5376f * u, 6.4624f * u, 20f * u, 9.5f * u, 20f * u)
            lineTo(13f * u, 20f * u)
        }
        drawPath(p2, c, style = stroke)
    }
}

@Composable
fun IconGizmo(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawCircle(c, radius = 4f * u, center = Offset(12f * u, 12f * u), style = stroke)
        drawLine(c, Offset(12f * u, 3f * u), Offset(12f * u, 6f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(12f * u, 18f * u), Offset(12f * u, 21f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(3f * u, 12f * u), Offset(6f * u, 12f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(18f * u, 12f * u), Offset(21f * u, 12f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
    }
}

@Composable
fun IconEyedropper(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val p = Path().apply {
            moveTo(2f * u, 22f * u)
            lineTo(3f * u, 21f * u)
            lineTo(6f * u, 21f * u)
            lineTo(15f * u, 12f * u)
            moveTo(3f * u, 21f * u)
            lineTo(3f * u, 18f * u)
            lineTo(12f * u, 9f * u)
            moveTo(15f * u, 6f * u)
            lineTo(18.4f * u, 2.6f * u)
            cubicTo(19.2f * u, 1.8f * u, 20.6f * u, 1.8f * u, 21.4f * u, 2.6f * u)
            cubicTo(22.2f * u, 3.4f * u, 22.2f * u, 4.8f * u, 21.4f * u, 5.6f * u)
            lineTo(18f * u, 9f * u)
            moveTo(14f * u, 5f * u)
            lineTo(19f * u, 10f * u)
        }
        drawPath(p, c, style = stroke)
    }
}

@Composable
fun IconShare(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawCircle(c, radius = 2.6f * u, center = Offset(18f * u, 5.5f * u), style = stroke)
        drawCircle(c, radius = 2.6f * u, center = Offset(6f * u, 12f * u), style = stroke)
        drawCircle(c, radius = 2.6f * u, center = Offset(18f * u, 18.5f * u), style = stroke)
        drawLine(c, Offset(8.3f * u, 10.7f * u), Offset(15.7f * u, 6.8f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(8.3f * u, 13.3f * u), Offset(15.7f * u, 17.2f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
    }
}

@Composable
fun IconFlipH(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawLine(c, Offset(12f * u, 3f * u), Offset(12f * u, 21f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        val left = Path().apply {
            moveTo(8f * u, 7f * u)
            lineTo(3f * u, 12f * u)
            lineTo(8f * u, 17f * u)
            close()
        }
        val right = Path().apply {
            moveTo(16f * u, 7f * u)
            lineTo(21f * u, 12f * u)
            lineTo(16f * u, 17f * u)
            close()
        }
        drawPath(left, c, style = stroke)
        drawPath(right, c, style = stroke)
    }
}

@Composable
fun IconLock(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawRoundRect(
            color = c,
            topLeft = Offset(4f * u, 11f * u),
            size = Size(16f * u, 10f * u),
            cornerRadius = CornerRadius(2f * u, 2f * u),
            style = stroke,
        )
        val shackle = Path().apply {
            moveTo(8f * u, 11f * u)
            lineTo(8f * u, 7f * u)
            cubicTo(8f * u, 4.79f * u, 9.79f * u, 3f * u, 12f * u, 3f * u)
            cubicTo(14.21f * u, 3f * u, 16f * u, 4.79f * u, 16f * u, 7f * u)
            lineTo(16f * u, 11f * u)
        }
        drawPath(shackle, c, style = stroke)
    }
}

@Composable
fun IconUnlock(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawRoundRect(
            color = c,
            topLeft = Offset(4f * u, 11f * u),
            size = Size(16f * u, 10f * u),
            cornerRadius = CornerRadius(2f * u, 2f * u),
            style = stroke,
        )
        val shackle = Path().apply {
            moveTo(8f * u, 11f * u)
            lineTo(8f * u, 7f * u)
            cubicTo(8f * u, 4.79f * u, 9.79f * u, 3f * u, 12f * u, 3f * u)
            cubicTo(13.65f * u, 3f * u, 15.05f * u, 3.95f * u, 15.65f * u, 5.3f * u)
        }
        drawPath(shackle, c, style = stroke)
    }
}

@Composable
fun IconSun(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawCircle(c, radius = 4f * u, center = Offset(12f * u, 12f * u), style = stroke)
        val rays = listOf(
            Offset(12f, 2f) to Offset(12f, 4f),
            Offset(12f, 20f) to Offset(12f, 22f),
            Offset(4.93f, 4.93f) to Offset(6.34f, 6.34f),
            Offset(17.66f, 17.66f) to Offset(19.07f, 19.07f),
            Offset(2f, 12f) to Offset(4f, 12f),
            Offset(20f, 12f) to Offset(22f, 12f),
            Offset(4.93f, 19.07f) to Offset(6.34f, 17.66f),
            Offset(17.66f, 6.34f) to Offset(19.07f, 4.93f),
        )
        rays.forEach { (a, b) ->
            drawLine(c, Offset(a.x * u, a.y * u), Offset(b.x * u, b.y * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        }
    }
}

@Composable
fun IconMoon(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val p = Path().apply {
            moveTo(21f * u, 12.79f * u)
            cubicTo(20.62f * u, 17.44f * u, 16.73f * u, 21f * u, 12f * u, 21f * u)
            cubicTo(7.03f * u, 21f * u, 3f * u, 16.97f * u, 3f * u, 12f * u)
            cubicTo(3f * u, 7.27f * u, 6.56f * u, 3.38f * u, 11.21f * u, 3f * u)
            cubicTo(9.84f * u, 4.89f * u, 9.52f * u, 7.42f * u, 10.67f * u, 9.65f * u)
            cubicTo(11.96f * u, 12.16f * u, 14.84f * u, 13.45f * u, 17.61f * u, 12.82f * u)
            cubicTo(18.78f * u, 12.56f * u, 19.95f * u, 12.55f * u, 21f * u, 12.79f * u)
            close()
        }
        drawPath(p, c, style = stroke)
    }
}

@Composable
fun IconSquint(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawLine(c, Offset(4f * u, 8f * u), Offset(20f * u, 8f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(7f * u, 12f * u), Offset(17f * u, 12f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(9f * u, 16f * u), Offset(15f * u, 16f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
    }
}

@Composable
fun IconTerminator(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val p = Path().apply {
            moveTo(4f * u, 18f * u)
            cubicTo(7f * u, 10f * u, 17f * u, 14f * u, 20f * u, 6f * u)
        }
        drawPath(p, c, style = stroke)
        drawCircle(c, radius = 2f * u, center = Offset(12f * u, 12f * u))
    }
}

@Composable
fun IconPlus(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawLine(c, Offset(12f * u, 5f * u), Offset(12f * u, 19f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(5f * u, 12f * u), Offset(19f * u, 12f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
    }
}

@Composable
fun IconEye(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val p = Path().apply {
            moveTo(1.5f * u, 12f * u)
            cubicTo(4f * u, 6.8f * u, 8f * u, 5f * u, 12f * u, 5f * u)
            cubicTo(16f * u, 5f * u, 20f * u, 6.8f * u, 22.5f * u, 12f * u)
            cubicTo(20f * u, 17.2f * u, 16f * u, 19f * u, 12f * u, 19f * u)
            cubicTo(8f * u, 19f * u, 4f * u, 17.2f * u, 1.5f * u, 12f * u)
            close()
        }
        drawPath(p, c, style = stroke)
        drawCircle(c, radius = 3f * u, center = Offset(12f * u, 12f * u), style = stroke)
    }
}

@Composable
fun IconEyeOff(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val p = Path().apply {
            moveTo(3f * u, 9f * u)
            cubicTo(5.5f * u, 6.2f * u, 8.6f * u, 5f * u, 12f * u, 5f * u)
            cubicTo(16f * u, 5f * u, 19.5f * u, 7f * u, 22f * u, 12f * u)
            moveTo(19f * u, 16.5f * u)
            cubicTo(17f * u, 18.2f * u, 14.6f * u, 19f * u, 12f * u, 19f * u)
            cubicTo(7.5f * u, 19f * u, 4f * u, 16.5f * u, 2f * u, 12f * u)
        }
        drawPath(p, c, style = stroke)
        drawLine(c, Offset(2f * u, 2f * u), Offset(22f * u, 22f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
    }
}

@Composable
fun IconTrash(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawLine(c, Offset(3f * u, 6f * u), Offset(21f * u, 6f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        val p = Path().apply {
            moveTo(8f * u, 6f * u)
            lineTo(8f * u, 4f * u)
            lineTo(16f * u, 4f * u)
            lineTo(16f * u, 6f * u)
            moveTo(19f * u, 6f * u)
            lineTo(18f * u, 20f * u)
            lineTo(6f * u, 20f * u)
            lineTo(5f * u, 6f * u)
        }
        drawPath(p, c, style = stroke)
    }
}

@Composable
fun IconReset(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val arc = Path().apply {
            moveTo(3f * u, 12f * u)
            cubicTo(3f * u, 16.97f * u, 7.03f * u, 21f * u, 12f * u, 21f * u)
            cubicTo(16.97f * u, 21f * u, 21f * u, 16.97f * u, 21f * u, 12f * u)
            cubicTo(21f * u, 7.03f * u, 16.97f * u, 3f * u, 12f * u, 3f * u)
            cubicTo(9.39f * u, 3f * u, 7.05f * u, 4.11f * u, 5.4f * u, 5.9f * u)
            lineTo(3f * u, 8f * u)
        }
        drawPath(arc, c, style = stroke)
        val arrow = Path().apply {
            moveTo(3f * u, 3f * u)
            lineTo(3f * u, 8f * u)
            lineTo(8f * u, 8f * u)
        }
        drawPath(arrow, c, style = stroke)
    }
}

@Composable
fun IconChevronDown(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val p = Path().apply {
            moveTo(6f * u, 9f * u)
            lineTo(12f * u, 15f * u)
            lineTo(18f * u, 9f * u)
        }
        drawPath(p, c, style = stroke)
    }
}

@Composable
fun IconMore(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, _, c ->
        drawCircle(c, radius = 1.6f * u, center = Offset(5.5f * u, 12f * u))
        drawCircle(c, radius = 1.6f * u, center = Offset(12f * u, 12f * u))
        drawCircle(c, radius = 1.6f * u, center = Offset(18.5f * u, 12f * u))
    }
}

@Composable
fun IconCamera(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawCircle(c, radius = 8f * u, center = Offset(12f * u, 12f * u), style = stroke)
        drawCircle(c, radius = 3f * u, center = Offset(12f * u, 12f * u), style = stroke)
        drawLine(c, Offset(12f * u, 2f * u), Offset(12f * u, 4f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(12f * u, 20f * u), Offset(12f * u, 22f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(2f * u, 12f * u), Offset(4f * u, 12f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(20f * u, 12f * u), Offset(22f * u, 12f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
    }
}

@Composable
fun IconUpload(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val tray = Path().apply {
            moveTo(21f * u, 15f * u)
            lineTo(21f * u, 19f * u)
            cubicTo(21f * u, 20.1f * u, 20.1f * u, 21f * u, 19f * u, 21f * u)
            lineTo(5f * u, 21f * u)
            cubicTo(3.9f * u, 21f * u, 3f * u, 20.1f * u, 3f * u, 19f * u)
            lineTo(3f * u, 15f * u)
        }
        drawPath(tray, c, style = stroke)
        val arrow = Path().apply {
            moveTo(17f * u, 8f * u)
            lineTo(12f * u, 3f * u)
            lineTo(7f * u, 8f * u)
            moveTo(12f * u, 3f * u)
            lineTo(12f * u, 15f * u)
        }
        drawPath(arrow, c, style = stroke)
    }
}

@Composable
fun IconDownload(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val tray = Path().apply {
            moveTo(21f * u, 15f * u)
            lineTo(21f * u, 19f * u)
            cubicTo(21f * u, 20.1f * u, 20.1f * u, 21f * u, 19f * u, 21f * u)
            lineTo(5f * u, 21f * u)
            cubicTo(3.9f * u, 21f * u, 3f * u, 20.1f * u, 3f * u, 19f * u)
            lineTo(3f * u, 15f * u)
        }
        drawPath(tray, c, style = stroke)
        val arrow = Path().apply {
            moveTo(7f * u, 10f * u)
            lineTo(12f * u, 15f * u)
            lineTo(17f * u, 10f * u)
            moveTo(12f * u, 15f * u)
            lineTo(12f * u, 3f * u)
        }
        drawPath(arrow, c, style = stroke)
    }
}

@Composable
fun IconNotan(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawRoundRect(
            color = c,
            topLeft = Offset(4f * u, 4f * u),
            size = Size(16f * u, 16f * u),
            cornerRadius = CornerRadius(2f * u, 2f * u),
            style = stroke,
        )
        drawLine(c, Offset(12f * u, 4f * u), Offset(12f * u, 20f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
    }
}

@Composable
fun IconCircle(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawCircle(c, radius = 8f * u, center = Offset(12f * u, 12f * u), style = stroke)
    }
}

@Composable
fun IconFrame(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawRoundRect(
            color = c,
            topLeft = Offset(3.5f * u, 4.5f * u),
            size = Size(17f * u, 15f * u),
            cornerRadius = CornerRadius(2f * u, 2f * u),
            style = stroke,
        )
        drawRoundRect(
            color = c,
            topLeft = Offset(7.5f * u, 8.5f * u),
            size = Size(9f * u, 7f * u),
            cornerRadius = CornerRadius(1f * u, 1f * u),
            style = stroke,
        )
    }
}

@Composable
fun IconClose(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        drawLine(c, Offset(18f * u, 6f * u), Offset(6f * u, 18f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
        drawLine(c, Offset(6f * u, 6f * u), Offset(18f * u, 18f * u), strokeWidth = stroke.width, cap = StrokeCap.Round)
    }
}

@Composable
fun IconCheck(modifier: Modifier = Modifier, size: Dp = 16.dp, tint: Color = LocalHeliodonColors.current.textSecondary) {
    Vector24Icon(modifier, size, tint) { u, stroke, c ->
        val p = Path().apply {
            moveTo(20f * u, 6f * u)
            lineTo(9f * u, 17f * u)
            lineTo(4f * u, 12f * u)
        }
        drawPath(p, c, style = stroke)
    }
}

package com.heliodon.app.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.heliodon.app.R

val InterFontFamily = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
)

object HeliodonRadii {
    val control = 4.dp
    val panel = 8.dp
    val folderTab = 7.dp
}

object HeliodonType {
    val Title = TextStyle(
        fontFamily = InterFontFamily,
        fontSize = 18.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = (-0.3).sp,
    )
    val Section = TextStyle(
        fontFamily = InterFontFamily,
        fontSize = 13.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 0.4.sp,
    )
    val Control = TextStyle(
        fontFamily = InterFontFamily,
        fontSize = 12.sp,
        fontWeight = FontWeight.Medium,
    )
    val ControlSimple = TextStyle(
        fontFamily = InterFontFamily,
        fontSize = 13.sp,
        fontWeight = FontWeight.Medium,
    )
    val Micro = TextStyle(
        fontFamily = InterFontFamily,
        fontSize = 11.sp,
        fontWeight = FontWeight.Medium,
    )
}

@Immutable
data class HeliodonColors(
    val bgCanvas: Color,
    val bgSurface: Color,
    val bgElevated: Color,
    val borderHairline: Color,
    val borderStrong: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val textMuted: Color,
    val accentPrimary: Color,
    val accentButtonBg: Color,
    val accentOnButton: Color,
    val accentSoft: Color,
    val viewportBg: Color,
    val viewportCalibratedGray: Color,
    val pillKeyBg: Color,
    val pillKeyFg: Color,
    val pillRimBg: Color,
    val pillRimFg: Color,
    val pillWarmBg: Color,
    val pillWarmFg: Color,
    val pillClipBg: Color,
    val pillClipFg: Color,
)

// Exact 1:1 with design/DESIGN_TOKENS.json v2 Plaster Cast Atelier (zero #000000 anywhere)
val DarkStudioPalette = HeliodonColors(
    bgCanvas = Color(0xFF181A1D),
    bgSurface = Color(0xFF212428),
    bgElevated = Color(0xFF2A2E34),
    borderHairline = Color(0xFF343942),
    borderStrong = Color(0xFF454C58),
    textPrimary = Color(0xFFECEEF0),
    textSecondary = Color(0xFFA6ACB6),
    textMuted = Color(0xFF828995),
    accentPrimary = Color(0xFF3A748A),
    accentButtonBg = Color(0xFF3A748A),
    accentOnButton = Color(0xFFF5F7F9),
    accentSoft = Color(0xFF22363F),
    viewportBg = Color(0xFF1D1F24),
    viewportCalibratedGray = Color(0xFF808080),
    pillKeyBg = Color(0xFF22363F),
    pillKeyFg = Color(0xFF78B7CE),
    pillRimBg = Color(0xFF1C2E2B),
    pillRimFg = Color(0xFF6DB5A8),
    pillWarmBg = Color(0xFF30281E),
    pillWarmFg = Color(0xFFD9A462),
    pillClipBg = Color(0xFF342023),
    pillClipFg = Color(0xFFE07A7A),
)

// Cool neutral stone/metal Editorial Light (zero #FFFFFF panels, zero cream)
val EditorialLightPalette = HeliodonColors(
    bgCanvas = Color(0xFFC5C8CE),
    bgSurface = Color(0xFFD2D5DA),
    bgElevated = Color(0xFFC2C6CC),
    borderHairline = Color(0xFF9CA2AC),
    borderStrong = Color(0xFF7D8490),
    textPrimary = Color(0xFF181A1D),
    textSecondary = Color(0xFF3D424B),
    textMuted = Color(0xFF545A65),
    accentPrimary = Color(0xFF2B5B6C),
    accentButtonBg = Color(0xFF2B5B6C),
    accentOnButton = Color(0xFFFFFFFF),
    accentSoft = Color(0xFFB5C7CE),
    viewportBg = Color(0xFF808080),
    viewportCalibratedGray = Color(0xFF808080),
    pillKeyBg = Color(0xFFB5C7CE),
    pillKeyFg = Color(0xFF1F4957),
    pillRimBg = Color(0xFFB8C9C6),
    pillRimFg = Color(0xFF1E524B),
    pillWarmBg = Color(0xFFCCC3B6),
    pillWarmFg = Color(0xFF784D18),
    pillClipBg = Color(0xFFCEBABA),
    pillClipFg = Color(0xFF8A2424),
)

val LocalHeliodonColors = staticCompositionLocalOf { DarkStudioPalette }

val TabularReadoutStyle = TextStyle(
    fontFamily = InterFontFamily,
    fontFeatureSettings = "tnum",
)

private val HeliodonTypography = Typography(
    titleLarge = HeliodonType.Title,
    titleMedium = HeliodonType.Section,
    bodyLarge = HeliodonType.ControlSimple,
    bodyMedium = HeliodonType.Control,
    bodySmall = HeliodonType.Micro,
    labelLarge = HeliodonType.ControlSimple,
    labelMedium = HeliodonType.Control,
    labelSmall = HeliodonType.Micro,
)

@Composable
fun HeliodonTheme(
    darkStudio: Boolean = true,
    content: @Composable () -> Unit,
) {
    val palette = if (darkStudio) DarkStudioPalette else EditorialLightPalette
    CompositionLocalProvider(LocalHeliodonColors provides palette) {
        MaterialTheme(typography = HeliodonTypography, content = content)
    }
}

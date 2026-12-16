package com.heliodon.app.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.heliodon.app.model.HeliodonState
import com.heliodon.app.model.ValueModeId
import com.heliodon.app.ui.theme.HeliodonRadii
import com.heliodon.app.ui.theme.HeliodonType
import com.heliodon.app.ui.theme.LocalHeliodonColors

@Composable
fun AtelierValueHud(
    state: HeliodonState,
    onSelectValueMode: (ValueModeId) -> Unit,
    onToggleSquint: () -> Unit,
    onToggleTerminator: () -> Unit,
    onToggleGrayBackdrop: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalHeliodonColors.current
    val isSimple = state.uiMode == "simple"
    val grayActive = state.calibratedGrayBackdrop || state.theme == "editorial_light"

    Surface(
        modifier = modifier
            .padding(horizontal = 10.dp)
            .blockViewportTouch(),
        shape = RoundedCornerShape(HeliodonRadii.panel),
        color = colors.bgSurface.copy(alpha = 0.94f),
        border = BorderStroke(1.dp, colors.borderStrong),
    ) {
        if (isSimple) {
            val simpleModes = listOf(
                ValueModeId.OFF to "Color",
                ValueModeId.OKLAB to "OKLab",
                ValueModeId.NOTAN_3T to "3T",
            )
            Row(
                modifier = Modifier
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                simpleModes.forEach { (vm, label) ->
                    HudChipButton(
                        label = label,
                        active = state.valueMode == vm,
                        onClick = { onSelectValueMode(vm) },
                    )
                }

                HudVerticalHairline()

                HudChipButton(
                    label = "Squint",
                    active = state.squintEnabled,
                    leadingIcon = { tint -> IconSquint(size = 13.dp, tint = tint) },
                    onClick = onToggleSquint,
                )

                HudVerticalHairline()

                HudGraySwatchButton(
                    active = grayActive,
                    onClick = onToggleGrayBackdrop,
                )
            }
        } else {
            val advModes = listOf(
                ValueModeId.OFF to "Off",
                ValueModeId.REC709 to "Rec709",
                ValueModeId.OKLAB to "OKLab",
                ValueModeId.NOTAN_2T to "2T",
                ValueModeId.NOTAN_3T to "3T",
                ValueModeId.NOTAN_5T to "5T",
                ValueModeId.SILHOUETTE to "Silh",
            )
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                // Row 1: Value analysis modes (fits cleanly without clipping on 390dp width)
                Row(
                    modifier = Modifier
                        .horizontalScroll(rememberScrollState())
                        .padding(horizontal = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    advModes.forEach { (vm, label) ->
                        HudChipButton(
                            label = label,
                            active = state.valueMode == vm,
                            horizontalPad = 7.dp,
                            onClick = { onSelectValueMode(vm) },
                        )
                    }
                }

                HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

                // Row 2: Study modifiers (Squint + Term) & Calibrated Gray (#808080)
                Row(
                    modifier = Modifier
                        .horizontalScroll(rememberScrollState())
                        .padding(horizontal = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    HudChipButton(
                        label = "Squint",
                        active = state.squintEnabled,
                        leadingIcon = { tint -> IconSquint(size = 13.dp, tint = tint) },
                        onClick = onToggleSquint,
                    )

                    HudVerticalHairline()

                    HudChipButton(
                        label = "Term",
                        active = state.terminatorEnabled,
                        leadingIcon = { tint -> IconTerminator(size = 13.dp, tint = tint) },
                        onClick = onToggleTerminator,
                    )

                    HudVerticalHairline()

                    HudGraySwatchButton(
                        active = grayActive,
                        onClick = onToggleGrayBackdrop,
                    )
                }
            }
        }
    }
}

@Composable
private fun HudGraySwatchButton(
    active: Boolean,
    onClick: () -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    // #808080 calibrated gray swatch button (>= 48dp touch target)
    Box(
        modifier = Modifier
            .heightIn(min = 48.dp)
            .clickable(
                role = Role.Switch,
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick,
            )
            .padding(horizontal = 4.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            modifier = Modifier
                .height(34.dp)
                .clip(RoundedCornerShape(HeliodonRadii.control))
                .background(
                    when {
                        active -> colors.accentSoft
                        pressed -> colors.bgElevated
                        else -> Color.Transparent
                    },
                )
                .border(
                    width = 1.dp,
                    color = when {
                        active -> colors.accentPrimary
                        pressed -> colors.borderStrong
                        else -> colors.borderHairline
                    },
                    shape = RoundedCornerShape(HeliodonRadii.control),
                )
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(12.dp)
                    .clip(RoundedCornerShape(2.dp))
                    .background(colors.viewportCalibratedGray)
                    .border(1.dp, colors.borderStrong, RoundedCornerShape(2.dp)),
            )
            Text(
                text = "N5",
                color = if (active) colors.textPrimary else colors.textSecondary,
                style = HeliodonType.Micro.copy(
                    fontSize = 11.sp,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                ),
                maxLines = 1,
                softWrap = false,
            )
        }
    }
}

@Composable
private fun HudVerticalHairline() {
    val colors = LocalHeliodonColors.current
    Box(
        modifier = Modifier
            .padding(horizontal = 3.dp)
            .width(1.dp)
            .height(20.dp)
            .background(colors.borderHairline),
    )
}

@Composable
private fun HudChipButton(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
    horizontalPad: Dp = 9.dp,
    leadingIcon: (@Composable (Color) -> Unit)? = null,
) {
    val colors = LocalHeliodonColors.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val fg = if (active || pressed) colors.textPrimary else colors.textSecondary
    Box(
        modifier = Modifier
            .heightIn(min = 48.dp)
            .clickable(
                role = Role.Button,
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick,
            )
            .padding(horizontal = 2.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            modifier = Modifier
                .height(34.dp)
                .clip(RoundedCornerShape(HeliodonRadii.control))
                .background(
                    when {
                        active -> colors.accentSoft
                        pressed -> colors.bgElevated
                        else -> Color.Transparent
                    },
                )
                .border(
                    width = 1.dp,
                    color = when {
                        active -> colors.accentPrimary
                        pressed -> colors.borderStrong
                        else -> Color.Transparent
                    },
                    shape = RoundedCornerShape(HeliodonRadii.control),
                )
                .padding(horizontal = horizontalPad),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            if (leadingIcon != null) {
                leadingIcon(fg)
            }
            Text(
                text = label,
                color = fg,
                style = HeliodonType.Micro.copy(
                    fontSize = 11.sp,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                ),
                maxLines = 1,
                softWrap = false,
            )
        }
    }
}

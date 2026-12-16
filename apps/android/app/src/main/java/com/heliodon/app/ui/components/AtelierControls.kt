package com.heliodon.app.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDown
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import com.heliodon.app.ui.theme.HeliodonRadii
import com.heliodon.app.ui.theme.HeliodonType
import com.heliodon.app.ui.theme.LocalHeliodonColors
import com.heliodon.app.ui.theme.TabularReadoutStyle
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToInt

/**
 * Blocks pointer events from leaking through Compose overlays to the underlying SurfaceView
 * without interfering with child clickable/scroll gesture recognizers.
 */
fun Modifier.blockViewportTouch(): Modifier = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) {
            val event = awaitPointerEvent(PointerEventPass.Main)
            // Main pass runs child-to-parent: if no child claimed a fresh DOWN (e.g. empty sheet padding),
            // consume only that unconsumed DOWN so the underlying SurfaceView never receives it.
            // NEVER consume MOVE or UP here, or child clickable/waitForUpOrCancellation in Final pass will cancel!
            event.changes.forEach { change ->
                if (change.changedToDown() && !change.isConsumed) {
                    change.consume()
                }
            }
        }
    }
}

internal enum class SliderGestureDecision {
    UNDECIDED,
    HORIZONTAL_SCRUB,
    YIELD_VERTICAL_SCROLL,
}

internal fun classifySliderGesture(dx: Float, dy: Float, touchSlop: Float): SliderGestureDecision {
    val absDx = abs(dx)
    val absDy = abs(dy)
    return when {
        absDy >= touchSlop * 0.5f && absDy >= absDx -> SliderGestureDecision.YIELD_VERTICAL_SCROLL
        absDx >= touchSlop && absDx > absDy * 1.5f -> SliderGestureDecision.HORIZONTAL_SCRUB
        else -> SliderGestureDecision.UNDECIDED
    }
}

internal fun isTapInSliderTrack(downY: Float, totalHeight: Float, trackZoneHeightPx: Float): Boolean =
    totalHeight > 0f && downY >= (totalHeight - trackZoneHeightPx).coerceAtLeast(0f)

fun parseHexColorOr(hex: String, fallback: Color): Color {
    val clean = hex.trim().removePrefix("#")
    if (clean.length != 6) return fallback
    val rgb = clean.toIntOrNull(16) ?: return fallback
    return Color((0xFF shl 24) or rgb)
}

fun colorToHex(color: Color): String {
    val r = (color.red.coerceIn(0f, 1f) * 255f).roundToInt().coerceIn(0, 255)
    val g = (color.green.coerceIn(0f, 1f) * 255f).roundToInt().coerceIn(0, 255)
    val b = (color.blue.coerceIn(0f, 1f) * 255f).roundToInt().coerceIn(0, 255)
    return String.format("#%02X%02X%02X", r, g, b)
}

enum class AtelierTagTone {
    KEY,
    RIM,
    WARM,
    CLIP,
    NEUTRAL,
}

/**
 * Non-color-only semantic badge using pillKey/Rim/Warm/Clip tokens with explicit text.
 */
@Composable
fun AtelierLightTag(
    text: String,
    tone: AtelierTagTone = AtelierTagTone.KEY,
    modifier: Modifier = Modifier,
) {
    val colors = LocalHeliodonColors.current
    val (bg, fg) = when (tone) {
        AtelierTagTone.KEY -> colors.pillKeyBg to colors.pillKeyFg
        AtelierTagTone.RIM -> colors.pillRimBg to colors.pillRimFg
        AtelierTagTone.WARM -> colors.pillWarmBg to colors.pillWarmFg
        AtelierTagTone.CLIP -> colors.pillClipBg to colors.pillClipFg
        AtelierTagTone.NEUTRAL -> colors.bgElevated to colors.textSecondary
    }
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(HeliodonRadii.control))
            .background(bg)
            .border(1.dp, fg.copy(alpha = 0.35f), RoundedCornerShape(HeliodonRadii.control))
            .padding(horizontal = 6.dp, vertical = 2.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            color = fg,
            style = TabularReadoutStyle.copy(
                fontSize = 10.sp,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = 0.4.sp,
            ),
            maxLines = 1,
            softWrap = false,
        )
    }
}

/**
 * 48dp clickable hit box framing a crisp 34dp, 4dp-radius, 1dp-hairline button.
 */
@Composable
fun AtelierIconButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = false,
    enabled: Boolean = true,
    innerSize: Dp = 34.dp,
    content: @Composable (tint: Color) -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val bg = when {
        pressed && active -> colors.accentButtonBg.copy(alpha = 0.28f)
        pressed -> colors.bgElevated
        active -> colors.accentSoft
        else -> colors.bgSurface.copy(alpha = 0.94f)
    }
    val borderColor = when {
        pressed -> colors.borderStrong
        active -> colors.accentPrimary
        else -> colors.borderHairline
    }
    val tint = when {
        !enabled -> colors.textMuted
        active || pressed -> colors.textPrimary
        else -> colors.textSecondary
    }

    Box(
        modifier = modifier
            .size(48.dp)
            .alpha(if (enabled) 1f else 0.40f)
            .clickable(
                enabled = enabled,
                role = Role.Button,
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .size(innerSize)
                .clip(RoundedCornerShape(HeliodonRadii.control))
                .background(bg)
                .border(1.dp, borderColor, RoundedCornerShape(HeliodonRadii.control)),
            contentAlignment = Alignment.Center,
        ) {
            content(tint)
        }
    }
}

/**
 * Machined 4dp hairline scrub slider with bgCanvas track, accentPrimary fill,
 * crisp rectangular vertical thumb, tabular numeric readout ("tnum"), and >= 48dp touch height.
 */
@Composable
fun AtelierScrubSlider(
    label: String,
    value: Float,
    valueRange: ClosedFloatingPointRange<Float>,
    readout: String,
    onValueChange: (Float) -> Unit,
    modifier: Modifier = Modifier,
    step: Float = 0f,
    simpleMode: Boolean = false,
) {
    val colors = LocalHeliodonColors.current
    val density = LocalDensity.current
    val span = (valueRange.endInclusive - valueRange.start).takeIf { it > 0f } ?: 1f
    val clamped = value.coerceIn(valueRange.start, valueRange.endInclusive)
    val fraction = ((clamped - valueRange.start) / span).coerceIn(0f, 1f)

    val latestOnChange by rememberUpdatedState(onValueChange)
    var isDragging by remember { mutableStateOf(false) }

    fun quantizeAndEmit(norm: Float) {
        val raw = valueRange.start + norm.coerceIn(0f, 1f) * span
        val quantized = if (step > 0f) {
            val steps = ((raw - valueRange.start) / step).roundToInt()
            (valueRange.start + steps * step).coerceIn(valueRange.start, valueRange.endInclusive)
        } else {
            raw.coerceIn(valueRange.start, valueRange.endInclusive)
        }
        latestOnChange(quantized)
    }

    // Unified 52dp+ touch surface: yields early to vertical/diagonal parent scroll,
    // locks horizontal scrub only on clear horizontal intent, and restricts tap-to-jump to the track zone.
    BoxWithConstraints(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .pointerInput(valueRange, step) {
                val slop = viewConfiguration.touchSlop
                val trackZonePx = 28.dp.toPx()
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = true)
                    val downPos = down.position
                    val trackW = size.width.toFloat().coerceAtLeast(1f)
                    var scrubbing = false

                    while (true) {
                        val event = awaitPointerEvent()
                        val change = event.changes.firstOrNull { it.id == down.id }
                            ?: event.changes.firstOrNull()
                            ?: break

                        val dx = change.position.x - downPos.x
                        val dy = change.position.y - downPos.y

                        if (!change.pressed) {
                            if (!scrubbing) {
                                // Only jump on a clean tap inside the bottom track zone (never on label/readout)
                                if (
                                    !change.isConsumed &&
                                    hypot(dx, dy) < slop * 0.5f &&
                                    isTapInSliderTrack(downPos.y, size.height.toFloat(), trackZonePx)
                                ) {
                                    change.consume()
                                    quantizeAndEmit(downPos.x / trackW)
                                }
                            } else {
                                change.consume()
                            }
                            isDragging = false
                            break
                        }

                        if (!scrubbing) {
                            if (change.isConsumed) {
                                isDragging = false
                                break
                            }
                            when (classifySliderGesture(dx, dy, slop)) {
                                SliderGestureDecision.YIELD_VERTICAL_SCROLL -> {
                                    // Vertical/diagonal scroll intent: yield cleanly to parent verticalScroll
                                    isDragging = false
                                    break
                                }
                                SliderGestureDecision.HORIZONTAL_SCRUB -> {
                                    scrubbing = true
                                    isDragging = true
                                    change.consume()
                                    quantizeAndEmit(change.position.x / trackW)
                                }
                                SliderGestureDecision.UNDECIDED -> Unit
                            }
                        } else {
                            if (change.positionChange() != Offset.Zero) {
                                change.consume()
                                quantizeAndEmit(change.position.x / trackW)
                            }
                        }
                    }
                    isDragging = false
                }
            }
            .padding(vertical = 4.dp),
        contentAlignment = Alignment.Center,
    ) {
        val trackWidthPx = with(density) { maxWidth.toPx() }
        val thumbWidthDp = if (isDragging) 7.dp else 5.dp
        val thumbWidthPx = with(density) { thumbWidthDp.toPx() }
        val thumbOffsetPx = ((trackWidthPx - thumbWidthPx) * fraction)
            .roundToInt()
            .coerceIn(0, (trackWidthPx - thumbWidthPx).roundToInt().coerceAtLeast(0))

        Column(
            modifier = Modifier.fillMaxWidth(),
            verticalArrangement = Arrangement.Center,
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = label,
                    color = if (isDragging) colors.textPrimary else colors.textSecondary,
                    style = if (simpleMode) HeliodonType.ControlSimple else HeliodonType.Control,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = readout,
                    color = if (isDragging) colors.accentPrimary else colors.textPrimary,
                    style = TabularReadoutStyle.copy(
                        fontSize = if (simpleMode) 13.sp else 12.sp,
                        fontWeight = FontWeight.SemiBold,
                    ),
                    maxLines = 1,
                )
            }

            Spacer(modifier = Modifier.height(6.dp))

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(20.dp),
                contentAlignment = Alignment.CenterStart,
            ) {
                // 4dp machined hairline track in bgCanvas
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(if (isDragging) 5.dp else 4.dp)
                        .clip(RoundedCornerShape(2.dp))
                        .background(colors.bgCanvas)
                        .border(
                            width = 1.dp,
                            color = if (isDragging) colors.borderStrong else colors.borderHairline,
                            shape = RoundedCornerShape(2.dp),
                        ),
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth(fraction)
                            .fillMaxHeight()
                            .background(colors.accentPrimary),
                    )
                }

                // Crisp rectangular vertical thumb
                Box(
                    modifier = Modifier
                        .offset { IntOffset(thumbOffsetPx, 0) }
                        .width(thumbWidthDp)
                        .height(if (isDragging) 16.dp else 14.dp)
                        .clip(RoundedCornerShape(1.5.dp))
                        .background(colors.textPrimary)
                        .border(1.dp, colors.accentPrimary, RoundedCornerShape(1.5.dp)),
                )
            }
        }
    }
}

/**
 * Recessed bgCanvas segmented control with 1dp borderHairline, 4dp radius,
 * accentButtonBg active segment, and >= 48dp touch height.
 */
@Composable
fun <T> AtelierSegmentedControl(
    items: List<Pair<T, String>>,
    selected: T,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
    compactText: Boolean = false,
) {
    val colors = LocalHeliodonColors.current
    Row(
        modifier = modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(HeliodonRadii.control))
            .background(colors.bgCanvas)
            .border(1.dp, colors.borderHairline, RoundedCornerShape(HeliodonRadii.control))
            .padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        items.forEach { (item, label) ->
            val isActive = item == selected
            val segInteraction = remember { MutableInteractionSource() }
            val segPressed by segInteraction.collectIsPressedAsState()
            Box(
                modifier = Modifier
                    .weight(1f)
                    .heightIn(min = 48.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(
                        when {
                            isActive -> colors.accentButtonBg
                            segPressed -> colors.bgElevated
                            else -> Color.Transparent
                        },
                    )
                    .clickable(
                        role = Role.RadioButton,
                        interactionSource = segInteraction,
                        indication = null,
                    ) { onSelect(item) }
                    .padding(horizontal = 6.dp, vertical = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    color = if (isActive) colors.accentOnButton else colors.textSecondary,
                    style = if (compactText) {
                        HeliodonType.Micro.copy(fontWeight = if (isActive) FontWeight.SemiBold else FontWeight.Medium)
                    } else {
                        HeliodonType.Control.copy(fontWeight = if (isActive) FontWeight.SemiBold else FontWeight.Medium)
                    },
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * 4dp radius, 1dp hairline option button: bgElevated idle, accentSoft + accentPrimary border active,
 * optional swatch dot, >= 48dp touch target.
 */
@Composable
fun AtelierOptionButton(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    swatchColor: Color? = null,
    leadingIcon: (@Composable (Color) -> Unit)? = null,
    enabled: Boolean = true,
) {
    val colors = LocalHeliodonColors.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val bg = when {
        active -> colors.accentSoft
        pressed -> colors.bgSurface
        else -> colors.bgElevated
    }
    val borderColor = when {
        active -> colors.accentPrimary
        pressed -> colors.borderStrong
        else -> colors.borderHairline
    }
    val fg = if (active || pressed) colors.textPrimary else colors.textSecondary

    Box(
        modifier = modifier
            .heightIn(min = 48.dp)
            .alpha(if (enabled) 1f else 0.42f)
            .clip(RoundedCornerShape(HeliodonRadii.control))
            .background(bg)
            .border(1.dp, borderColor, RoundedCornerShape(HeliodonRadii.control))
            .clickable(
                enabled = enabled,
                role = Role.Button,
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick,
            )
            .padding(horizontal = 12.dp, vertical = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(7.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (swatchColor != null) {
                Box(
                    modifier = Modifier
                        .size(10.dp)
                        .clip(RoundedCornerShape(2.dp))
                        .background(swatchColor)
                        .border(1.dp, colors.borderStrong, RoundedCornerShape(2.dp)),
                )
            }
            if (leadingIcon != null) {
                leadingIcon(fg)
            }
            Text(
                text = label,
                color = fg,
                style = HeliodonType.Control.copy(
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                ),
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/**
 * Full-width or inline studio action button (4dp radius, >= 48dp height).
 */
@Composable
fun AtelierActionButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    primary: Boolean = false,
    danger: Boolean = false,
    enabled: Boolean = true,
    leadingIcon: (@Composable (Color) -> Unit)? = null,
) {
    val colors = LocalHeliodonColors.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val (bg, border, fg) = when {
        danger -> Triple(colors.pillClipBg, colors.pillClipFg, colors.pillClipFg)
        primary -> Triple(
            if (pressed) colors.accentPrimary.copy(alpha = 0.85f) else colors.accentButtonBg,
            colors.accentPrimary,
            colors.accentOnButton,
        )
        else -> Triple(
            if (pressed) colors.bgSurface else colors.bgElevated,
            if (pressed) colors.borderStrong else colors.borderHairline,
            colors.textPrimary,
        )
    }

    Box(
        modifier = modifier
            .heightIn(min = 48.dp)
            .alpha(if (enabled) 1f else 0.42f)
            .clip(RoundedCornerShape(HeliodonRadii.control))
            .background(bg)
            .border(1.dp, border, RoundedCornerShape(HeliodonRadii.control))
            .clickable(
                enabled = enabled,
                role = Role.Button,
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick,
            )
            .padding(horizontal = 12.dp, vertical = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(7.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (leadingIcon != null) {
                leadingIcon(fg)
            }
            Text(
                text = label,
                color = fg,
                style = HeliodonType.Control.copy(fontWeight = FontWeight.SemiBold),
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
fun AtelierCheckboxRow(
    label: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalHeliodonColors.current
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(HeliodonRadii.control))
            .clickable(role = Role.Checkbox) { onCheckedChange(!checked) }
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            modifier = Modifier
                .size(20.dp)
                .clip(RoundedCornerShape(HeliodonRadii.control))
                .background(if (checked) colors.accentButtonBg else colors.bgCanvas)
                .border(
                    width = 1.dp,
                    color = if (checked) colors.accentPrimary else colors.borderStrong,
                    shape = RoundedCornerShape(HeliodonRadii.control),
                ),
            contentAlignment = Alignment.Center,
        ) {
            if (checked) {
                IconCheck(size = 13.dp, tint = colors.accentOnButton)
            }
        }
        Text(
            text = label,
            color = colors.textSecondary,
            style = HeliodonType.Control,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun AtelierSectionLabel(
    text: String,
    modifier: Modifier = Modifier,
) {
    val colors = LocalHeliodonColors.current
    Text(
        text = text.uppercase(),
        color = colors.textMuted,
        style = HeliodonType.Micro.copy(
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 0.7.sp,
        ),
        modifier = modifier,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

/**
 * Flat accordion section (zero card nesting, >= 48dp clickable header, tabular summary readout).
 */
@Composable
fun AtelierCollapsibleSection(
    title: String,
    expanded: Boolean,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
    summary: String? = null,
    trailingAction: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val chevronRotation by animateFloatAsState(
        targetValue = if (expanded) 0f else -90f,
        label = "atelierSectionChevron",
    )

    Column(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                modifier = Modifier
                    .weight(1f)
                    .heightIn(min = 48.dp)
                    .clip(RoundedCornerShape(HeliodonRadii.control))
                    .background(if (pressed) colors.bgElevated else Color.Transparent)
                    .clickable(
                        role = Role.Button,
                        interactionSource = interactionSource,
                        indication = null,
                        onClick = onToggle,
                    )
                    .padding(horizontal = 4.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                IconChevronDown(
                    size = 13.dp,
                    tint = if (expanded || pressed) colors.textPrimary else colors.textSecondary,
                    modifier = Modifier.rotate(chevronRotation),
                )
                AtelierSectionLabel(text = title)
                if (!summary.isNullOrBlank()) {
                    Text(
                        text = summary,
                        color = colors.textMuted,
                        style = TabularReadoutStyle.copy(
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Medium,
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        textAlign = TextAlign.End,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
            if (trailingAction != null) {
                Spacer(modifier = Modifier.width(4.dp))
                trailingAction()
            }
        }

        AnimatedVisibility(visible = expanded) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 6.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                content = content,
            )
        }
    }
}

/**
 * Draws a sleek 3dp vertical scrollbar thumb along the right edge of a scrollable container.
 */
@Composable
fun Modifier.atelierVerticalScrollbar(
    scrollState: ScrollState,
    thumbColor: Color = LocalHeliodonColors.current.borderStrong,
    activeThumbColor: Color = LocalHeliodonColors.current.accentPrimary,
): Modifier {
    val canScroll = scrollState.maxValue > 0 && scrollState.maxValue < Int.MAX_VALUE
    val targetAlpha = when {
        !canScroll -> 0f
        scrollState.isScrollInProgress -> 0.9f
        else -> 0.38f
    }
    val alpha by animateFloatAsState(
        targetValue = targetAlpha,
        label = "atelierVerticalScrollbarAlpha",
    )
    val thumbTint = if (scrollState.isScrollInProgress) activeThumbColor else thumbColor

    return this.drawWithContent {
        drawContent()
        val maxScroll = scrollState.maxValue
        if (maxScroll <= 0 || maxScroll == Int.MAX_VALUE || alpha <= 0.01f) return@drawWithContent

        val vpInt = scrollState.viewportSize
        val isInsideScroll = vpInt > 0 && size.height > vpInt + 1f
        val viewportHeight = if (isInsideScroll) vpInt.toFloat() else size.height
        val viewportTop = if (isInsideScroll) scrollState.value.toFloat() else 0f
        if (viewportHeight <= 0f) return@drawWithContent

        val thumbWidthPx = 3.dp.toPx()
        val endInsetPx = 2.dp.toPx()
        val minThumbHeightPx = 28.dp.toPx().coerceAtMost(viewportHeight)
        val cornerRadiusPx = 1.5.dp.toPx()

        val totalContentHeight = viewportHeight + maxScroll.toFloat()
        val thumbHeight = ((viewportHeight / totalContentHeight) * viewportHeight)
            .coerceIn(minThumbHeightPx, viewportHeight)
        val scrollableTrack = (viewportHeight - thumbHeight).coerceAtLeast(0f)
        val scrollFraction = (scrollState.value.toFloat() / maxScroll.toFloat()).coerceIn(0f, 1f)
        val thumbTop = viewportTop + scrollFraction * scrollableTrack
        val thumbLeft = (size.width - thumbWidthPx - endInsetPx).coerceAtLeast(0f)

        drawRoundRect(
            color = thumbTint.copy(alpha = thumbTint.alpha * alpha),
            topLeft = Offset(thumbLeft, thumbTop),
            size = Size(thumbWidthPx, thumbHeight),
            cornerRadius = CornerRadius(cornerRadiusPx, cornerRadiusPx),
        )
    }
}

private val STUDIO_GEL_SWATCHES = listOf(
    "#FFB46B",
    "#FFF1E0",
    "#B8D4F5",
    "#3A748A",
    "#C97A5C",
    "#C4B9AD",
)

/**
 * Color swatch trigger matching desktop ColorSwatchInput, opening an Atelier 2D SV + Hue picker dialog.
 */
@Composable
fun AtelierColorSwatchButton(
    hex: String,
    label: String? = null,
    onHexChange: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalHeliodonColors.current
    val normalized = remember(hex) {
        val clean = hex.trim().removePrefix("#")
        if (clean.length == 6 && clean.all { it.isDigit() || it.lowercaseChar() in 'a'..'f' }) {
            "#${clean.uppercase()}"
        } else {
            "#C4B9AD"
        }
    }
    var pickerOpen by remember { mutableStateOf(false) }

    Row(
        modifier = modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(HeliodonRadii.control))
            .background(colors.bgCanvas)
            .border(1.dp, colors.borderHairline, RoundedCornerShape(HeliodonRadii.control))
            .clickable(role = Role.Button) { pickerOpen = true }
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(
            modifier = Modifier
                .size(20.dp)
                .clip(RoundedCornerShape(2.dp))
                .background(parseHexColorOr(normalized, colors.bgElevated))
                .border(1.dp, colors.borderStrong, RoundedCornerShape(2.dp)),
        )
        if (label != null) {
            Text(
                text = label,
                color = colors.textSecondary,
                style = HeliodonType.Micro,
                maxLines = 1,
            )
        }
        Text(
            text = normalized,
            color = colors.textPrimary,
            style = TabularReadoutStyle.copy(fontSize = 12.sp, fontWeight = FontWeight.Medium),
            maxLines = 1,
        )
    }

    if (pickerOpen) {
        AtelierColorPickerDialog(
            initialHex = normalized,
            onDismiss = { pickerOpen = false },
            onSelectHex = onHexChange,
        )
    }
}

@Composable
private fun AtelierColorPickerDialog(
    initialHex: String,
    onDismiss: () -> Unit,
    onSelectHex: (String) -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val initialColor = remember(initialHex) { parseHexColorOr(initialHex, Color(0xFFC4B9AD)) }
    val initialHsv = remember(initialColor) {
        val out = FloatArray(3)
        android.graphics.Color.RGBToHSV(
            (initialColor.red * 255f).roundToInt(),
            (initialColor.green * 255f).roundToInt(),
            (initialColor.blue * 255f).roundToInt(),
            out,
        )
        out
    }

    var hue by remember { mutableFloatStateOf(initialHsv[0]) }
    var sat by remember { mutableFloatStateOf(initialHsv[1]) }
    var value by remember { mutableFloatStateOf(initialHsv[2]) }

    fun currentHex(): String {
        val argb = android.graphics.Color.HSVToColor(floatArrayOf(hue, sat, value))
        return String.format("#%06X", argb and 0xFFFFFF)
    }

    Dialog(onDismissRequest = onDismiss) {
        Surface(
            shape = RoundedCornerShape(HeliodonRadii.panel),
            color = colors.bgSurface,
            border = BorderStroke(1.dp, colors.borderStrong),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "Studio Color",
                        color = colors.textPrimary,
                        style = HeliodonType.Section,
                    )
                    Text(
                        text = currentHex(),
                        color = colors.textSecondary,
                        style = TabularReadoutStyle.copy(fontSize = 12.sp, fontWeight = FontWeight.SemiBold),
                    )
                }

                // 2D Saturation x Value area (unified gesture supporting both X and Y drag + tap)
                val huePureColor = Color(android.graphics.Color.HSVToColor(floatArrayOf(hue, 1f, 1f)))
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(150.dp)
                        .clip(RoundedCornerShape(HeliodonRadii.control))
                        .border(1.dp, colors.borderHairline, RoundedCornerShape(HeliodonRadii.control))
                        .pointerInput(Unit) {
                            awaitEachGesture {
                                val down = awaitFirstDown(requireUnconsumed = false)
                                down.consume()
                                sat = (down.position.x / size.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                                value = (1f - down.position.y / size.height.coerceAtLeast(1)).coerceIn(0f, 1f)
                                onSelectHex(currentHex())
                                while (true) {
                                    val ev = awaitPointerEvent()
                                    val ch = ev.changes.firstOrNull { it.id == down.id }
                                        ?: ev.changes.firstOrNull()
                                        ?: break
                                    if (!ch.pressed) break
                                    ch.consume()
                                    sat = (ch.position.x / size.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                                    value = (1f - ch.position.y / size.height.coerceAtLeast(1)).coerceIn(0f, 1f)
                                    onSelectHex(currentHex())
                                }
                            }
                        },
                ) {
                    Canvas(modifier = Modifier.fillMaxSize()) {
                        drawRect(color = huePureColor)
                        drawRect(
                            brush = Brush.horizontalGradient(
                                listOf(Color(0xFFF5F7F9), Color.Transparent),
                            ),
                        )
                        drawRect(
                            brush = Brush.verticalGradient(
                                listOf(Color.Transparent, Color(0xFF101214)),
                            ),
                        )
                        val rx = sat * size.width
                        val ry = (1f - value) * size.height
                        drawCircle(
                            color = Color(0xFF181A1D),
                            radius = 7.dp.toPx(),
                            center = Offset(rx, ry),
                            style = androidx.compose.ui.graphics.drawscope.Stroke(width = 2.dp.toPx()),
                        )
                        drawCircle(
                            color = Color(0xFFF5F7F9),
                            radius = 5.5.dp.toPx(),
                            center = Offset(rx, ry),
                            style = androidx.compose.ui.graphics.drawscope.Stroke(width = 1.5.dp.toPx()),
                        )
                    }
                }

                // Hue spectrum bar (unified tap + horizontal drag)
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(36.dp)
                        .clip(RoundedCornerShape(HeliodonRadii.control))
                        .border(1.dp, colors.borderHairline, RoundedCornerShape(HeliodonRadii.control))
                        .pointerInput(Unit) {
                            awaitEachGesture {
                                val down = awaitFirstDown(requireUnconsumed = false)
                                down.consume()
                                hue = ((down.position.x / size.width.coerceAtLeast(1)).coerceIn(0f, 1f)) * 360f
                                onSelectHex(currentHex())
                                while (true) {
                                    val ev = awaitPointerEvent()
                                    val ch = ev.changes.firstOrNull { it.id == down.id }
                                        ?: ev.changes.firstOrNull()
                                        ?: break
                                    if (!ch.pressed) break
                                    ch.consume()
                                    hue = ((ch.position.x / size.width.coerceAtLeast(1)).coerceIn(0f, 1f)) * 360f
                                    onSelectHex(currentHex())
                                }
                            }
                        },
                ) {
                    Canvas(modifier = Modifier.fillMaxSize()) {
                        drawRect(
                            brush = Brush.horizontalGradient(
                                listOf(
                                    Color(0xFFFF2020),
                                    Color(0xFFFFFF20),
                                    Color(0xFF20FF20),
                                    Color(0xFF20FFFF),
                                    Color(0xFF2020FF),
                                    Color(0xFFFF20FF),
                                    Color(0xFFFF2020),
                                ),
                            ),
                        )
                        val nx = (hue / 360f).coerceIn(0f, 1f) * size.width
                        drawRect(
                            color = Color(0xFFF5F7F9),
                            topLeft = Offset(nx - 2.dp.toPx(), 0f),
                            size = androidx.compose.ui.geometry.Size(4.dp.toPx(), size.height),
                        )
                    }
                }

                // Studio Gel & Clay Swatches
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    STUDIO_GEL_SWATCHES.forEach { swHex ->
                        val swColor = parseHexColorOr(swHex, colors.bgElevated)
                        val selected = currentHex().equals(swHex, ignoreCase = true)
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .heightIn(min = 48.dp)
                                .clip(RoundedCornerShape(HeliodonRadii.control))
                                .background(swColor)
                                .border(
                                    width = if (selected) 2.dp else 1.dp,
                                    color = if (selected) colors.accentPrimary else colors.borderStrong,
                                    shape = RoundedCornerShape(HeliodonRadii.control),
                                )
                                .clickable {
                                    val arr = FloatArray(3)
                                    android.graphics.Color.RGBToHSV(
                                        (swColor.red * 255f).roundToInt(),
                                        (swColor.green * 255f).roundToInt(),
                                        (swColor.blue * 255f).roundToInt(),
                                        arr,
                                    )
                                    hue = arr[0]
                                    sat = arr[1]
                                    value = arr[2]
                                    onSelectHex(swHex)
                                },
                        )
                    }
                }

                AtelierActionButton(
                    label = "Done",
                    primary = true,
                    onClick = onDismiss,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

package com.heliodon.app.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import com.heliodon.app.model.BUILTIN_HEAD_MODELS
import com.heliodon.app.model.HeliodonState
import com.heliodon.app.model.PRIMITIVE_MODELS
import com.heliodon.app.model.resolveAssetLabel
import com.heliodon.app.ui.theme.HeliodonRadii
import com.heliodon.app.ui.theme.HeliodonType
import com.heliodon.app.ui.theme.LocalHeliodonColors

private fun shortAssetSwitcherLabel(assetId: String): String = when (assetId) {
    "model1" -> "Model 01"
    "model2" -> "Model 02"
    "model3" -> "Model 03"
    "model4" -> "Model 04"
    "model5" -> "Model 05"
    else -> resolveAssetLabel(assetId)
}

private fun shortMaterialLabel(label: String): String = when (label) {
    "Matte Clay" -> "Clay"
    "Skin SSS" -> "Skin"
    else -> label
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AtelierTopBar(
    state: HeliodonState,
    backendStatus: String,
    eyedropperActive: Boolean,
    canUndo: Boolean = true,
    canRedo: Boolean = true,
    onSelectAsset: (String) -> Unit,
    onUndo: () -> Unit,
    onRedo: () -> Unit,
    onToggleGizmos: () -> Unit,
    onToggleEyedropper: () -> Unit,
    onToggleFlipH: () -> Unit,
    onToggleCameraLock: () -> Unit,
    onToggleGrayBackdrop: () -> Unit,
    onToggleGrayFrame: () -> Unit,
    onToggleTheme: () -> Unit,
    onToggleUiMode: () -> Unit,
    onSharePng: () -> Unit,
    onResetCamera: () -> Unit,
    onResetScene: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalHeliodonColors.current
    var modelSwitcherOpen by remember { mutableStateOf(false) }
    var studioMenuOpen by remember { mutableStateOf(false) }

    val grayActive = state.calibratedGrayBackdrop || state.theme == "editorial_light"
    val isSimple = state.uiMode == "simple"
    val assetShort = shortAssetSwitcherLabel(state.assetId)
    val matShort = shortMaterialLabel(state.materialPreset.label)

    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 6.dp, vertical = 4.dp)
            .blockViewportTouch(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // Left: Gnomon Monolith 'H' mark + Model / Clay hairline switcher (>= 48dp touch height)
        val switcherInteraction = remember { MutableInteractionSource() }
        val switcherPressed by switcherInteraction.collectIsPressedAsState()
        Box(
            modifier = Modifier
                .weight(1f, fill = false)
                .heightIn(min = 48.dp)
                .clickable(
                    role = Role.Button,
                    interactionSource = switcherInteraction,
                    indication = null,
                    onClick = { modelSwitcherOpen = true },
                ),
            contentAlignment = Alignment.CenterStart,
        ) {
            Row(
                modifier = Modifier
                    .height(34.dp)
                    .clip(RoundedCornerShape(HeliodonRadii.control))
                    .background(if (switcherPressed) colors.bgElevated else colors.bgSurface.copy(alpha = 0.94f))
                    .border(
                        width = 1.dp,
                        color = if (switcherPressed) colors.borderStrong else colors.borderHairline,
                        shape = RoundedCornerShape(HeliodonRadii.control),
                    )
                    .padding(start = 6.dp, end = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                AtelierBrandIcon(size = 20.dp)
                Text(
                    text = assetShort,
                    color = colors.textPrimary,
                    style = HeliodonType.Control.copy(fontWeight = FontWeight.SemiBold),
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.widthIn(max = 86.dp),
                )
                Text(
                    text = "/",
                    color = colors.textMuted,
                    style = HeliodonType.Control,
                    maxLines = 1,
                )
                Text(
                    text = matShort,
                    color = colors.textSecondary,
                    style = HeliodonType.Control,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
                IconChevronDown(size = 13.dp, tint = colors.textSecondary)
            }
        }

        // Right: Compact hairline icon buttons (48dp touch boxes framing 34dp buttons)
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.Start,
        ) {
            AtelierIconButton(enabled = canUndo, onClick = onUndo) { tint ->
                IconUndo(size = 15.dp, tint = tint)
            }
            AtelierIconButton(enabled = canRedo, onClick = onRedo) { tint ->
                IconRedo(size = 15.dp, tint = tint)
            }
            AtelierIconButton(active = state.gizmosVisible, onClick = onToggleGizmos) { tint ->
                IconGizmo(size = 15.dp, tint = tint)
            }
            AtelierIconButton(active = eyedropperActive, onClick = onToggleEyedropper) { tint ->
                IconEyedropper(size = 15.dp, tint = tint)
            }
            AtelierIconButton(active = studioMenuOpen, onClick = { studioMenuOpen = true }) { tint ->
                IconMore(size = 16.dp, tint = tint)
            }
        }
    }

    // Model & Primitive Switcher Popover (8dp radius, hairline)
    if (modelSwitcherOpen) {
        Dialog(onDismissRequest = { modelSwitcherOpen = false }) {
            Surface(
                shape = RoundedCornerShape(HeliodonRadii.panel),
                color = colors.bgSurface,
                border = BorderStroke(1.dp, colors.borderStrong),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .verticalScroll(rememberScrollState())
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "Study Model",
                            color = colors.textPrimary,
                            style = HeliodonType.Section,
                        )
                        AtelierIconButton(onClick = { modelSwitcherOpen = false }) { tint ->
                            IconClose(size = 15.dp, tint = tint)
                        }
                    }

                    AtelierSectionLabel(text = "Study Heads & Busts")
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        BUILTIN_HEAD_MODELS.forEach { model ->
                            val selected = state.assetId == model.id
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .heightIn(min = 48.dp)
                                    .clip(RoundedCornerShape(HeliodonRadii.control))
                                    .background(if (selected) colors.accentSoft else colors.bgCanvas)
                                    .border(
                                        width = 1.dp,
                                        color = if (selected) colors.accentPrimary else colors.borderHairline,
                                        shape = RoundedCornerShape(HeliodonRadii.control),
                                    )
                                    .clickable(role = Role.RadioButton) {
                                        onSelectAsset(model.id)
                                        modelSwitcherOpen = false
                                    }
                                    .padding(horizontal = 12.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Text(
                                    text = model.label,
                                    color = if (selected) colors.textPrimary else colors.textSecondary,
                                    style = HeliodonType.Control.copy(
                                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                    ),
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                if (selected) {
                                    IconCheck(size = 14.dp, tint = colors.accentPrimary)
                                }
                            }
                        }
                    }

                    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)
                    AtelierSectionLabel(text = "Geometric Primitives")

                    FlowRow(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                        maxItemsInEachRow = 2,
                    ) {
                        PRIMITIVE_MODELS.forEach { prim ->
                            AtelierOptionButton(
                                label = prim.label,
                                active = state.assetId == prim.id,
                                onClick = {
                                    onSelectAsset(prim.id)
                                    modelSwitcherOpen = false
                                },
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }
            }
        }
    }

    // Studio Menu (⋯) Popover — houses Flip H, Lock, #808080, Dark/Light, Simple/Adv, Share PNG, Reset Cam/Scene + Backend status
    if (studioMenuOpen) {
        Dialog(onDismissRequest = { studioMenuOpen = false }) {
            Surface(
                shape = RoundedCornerShape(HeliodonRadii.panel),
                color = colors.bgSurface,
                border = BorderStroke(1.dp, colors.borderStrong),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .verticalScroll(rememberScrollState())
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "Studio Menu",
                            color = colors.textPrimary,
                            style = HeliodonType.Section,
                        )
                        AtelierIconButton(onClick = { studioMenuOpen = false }) { tint ->
                            IconClose(size = 15.dp, tint = tint)
                        }
                    }

                    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

                    StudioMenuRow(
                        label = "Flip Horizontal",
                        trailing = if (state.flipH) "ON" else "OFF",
                        active = state.flipH,
                        icon = { tint -> IconFlipH(size = 16.dp, tint = tint) },
                        onClick = onToggleFlipH,
                    )
                    StudioMenuRow(
                        label = "Lock Camera",
                        trailing = if (state.cameraLocked) "LOCKED" else "FREE",
                        active = state.cameraLocked,
                        icon = { tint ->
                            if (state.cameraLocked) IconLock(size = 16.dp, tint = tint) else IconUnlock(size = 16.dp, tint = tint)
                        },
                        onClick = onToggleCameraLock,
                    )
                    StudioMenuRow(
                        label = "50% Gray Backdrop (#808080)",
                        trailing = if (grayActive) "N5" else "OFF",
                        active = grayActive,
                        icon = {
                            Box(
                                modifier = Modifier
                                    .size(14.dp)
                                    .clip(RoundedCornerShape(2.dp))
                                    .background(colors.viewportCalibratedGray)
                                    .border(1.dp, colors.borderStrong, RoundedCornerShape(2.dp)),
                            )
                        },
                        onClick = onToggleGrayBackdrop,
                    )
                    StudioMenuRow(
                        label = "50% Gray Calibration Frame",
                        trailing = if (state.calibratedGrayFrame) "ON" else "OFF",
                        active = state.calibratedGrayFrame,
                        icon = { tint -> IconFrame(size = 16.dp, tint = tint) },
                        onClick = onToggleGrayFrame,
                    )
                    StudioMenuRow(
                        label = if (state.theme == "dark_studio") "Theme: Dark Studio" else "Theme: Editorial Light",
                        trailing = if (state.theme == "dark_studio") "DARK" else "LIGHT",
                        active = state.theme == "editorial_light",
                        icon = { tint ->
                            if (state.theme == "dark_studio") IconMoon(size = 16.dp, tint = tint) else IconSun(size = 16.dp, tint = tint)
                        },
                        onClick = onToggleTheme,
                    )
                    StudioMenuRow(
                        label = if (isSimple) "UI Mode: Simple" else "UI Mode: Advanced",
                        trailing = if (isSimple) "SIMPLE" else "ADV",
                        active = !isSimple,
                        icon = { tint -> IconMore(size = 16.dp, tint = tint) },
                        onClick = onToggleUiMode,
                    )

                    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

                    StudioMenuRow(
                        label = "Share Transparent PNG",
                        trailing = "PNG",
                        active = false,
                        icon = { tint -> IconShare(size = 16.dp, tint = tint) },
                        onClick = {
                            studioMenuOpen = false
                            onSharePng()
                        },
                    )
                    StudioMenuRow(
                        label = "Reset Camera",
                        trailing = "",
                        active = false,
                        icon = { tint -> IconCamera(size = 16.dp, tint = tint) },
                        onClick = {
                            studioMenuOpen = false
                            onResetCamera()
                        },
                    )
                    StudioMenuRow(
                        label = "Reset Scene",
                        trailing = "",
                        active = false,
                        icon = { tint -> IconReset(size = 16.dp, tint = tint) },
                        onClick = {
                            studioMenuOpen = false
                            onResetScene()
                        },
                    )

                    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

                    // Subtle backend status line only inside menu (zero filler telemetry on viewport)
                    Text(
                        text = "Backend · ${backendStatus.ifBlank { "Standby" }}",
                        color = colors.textMuted,
                        style = HeliodonType.Micro.copy(fontSize = 11.sp),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

@Composable
private fun StudioMenuRow(
    label: String,
    trailing: String,
    active: Boolean,
    icon: @Composable (androidx.compose.ui.graphics.Color) -> Unit,
    onClick: () -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val fg = if (active) colors.textPrimary else colors.textSecondary
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(HeliodonRadii.control))
            .background(if (active) colors.accentSoft else colors.bgCanvas)
            .border(
                width = 1.dp,
                color = if (active) colors.accentPrimary else colors.borderHairline,
                shape = RoundedCornerShape(HeliodonRadii.control),
            )
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Row(
            modifier = Modifier.weight(1f),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            icon(fg)
            Text(
                text = label,
                color = fg,
                style = HeliodonType.Control.copy(
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                ),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (trailing.isNotEmpty()) {
            Spacer(modifier = Modifier.size(8.dp))
            AtelierLightTag(
                text = trailing,
                tone = if (active) AtelierTagTone.KEY else AtelierTagTone.NEUTRAL,
            )
        }
    }
}

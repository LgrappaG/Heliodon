package com.heliodon.app.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.heliodon.app.model.BUILTIN_HEAD_MODELS
import com.heliodon.app.model.CLASSIC_LIGHTING_PRESETS
import com.heliodon.app.model.CLAY_ALBEDO_SWATCHES
import com.heliodon.app.model.Euler3
import com.heliodon.app.model.FOCAL_LENGTH_OPTIONS
import com.heliodon.app.model.HdriSourceId
import com.heliodon.app.model.HeliodonState
import com.heliodon.app.model.LightColorModeId
import com.heliodon.app.model.LightEntry
import com.heliodon.app.model.LightKindId
import com.heliodon.app.model.MaterialPresetId
import com.heliodon.app.model.PRIMITIVE_MODELS
import com.heliodon.app.model.ValueModeId
import com.heliodon.app.model.friendlyLightName
import com.heliodon.app.model.hexToLinearRgb
import com.heliodon.app.model.kelvinToSrgbHex
import com.heliodon.app.model.resolveLightDisplayHex
import com.heliodon.app.ui.theme.HeliodonRadii
import com.heliodon.app.ui.theme.HeliodonType
import com.heliodon.app.ui.theme.LocalHeliodonColors
import com.heliodon.app.ui.theme.TabularReadoutStyle
import java.util.Locale
import kotlin.math.roundToInt

enum class SheetDetent {
    COLLAPSED,
    HALF,
    EXPANDED,
}

enum class AtelierInspectorTab(val label: String) {
    LIGHT("Light"),
    MODELS("Models"),
    CLAY("Clay"),
    RIG("Rig"),
    PRESETS("Presets"),
}

private fun toneForLightKind(kind: LightKindId): AtelierTagTone = when (kind) {
    LightKindId.KEY -> AtelierTagTone.KEY
    LightKindId.RIM -> AtelierTagTone.RIM
    LightKindId.AREA -> AtelierTagTone.WARM
    LightKindId.POINT -> AtelierTagTone.CLIP
    LightKindId.FILL -> AtelierTagTone.NEUTRAL
}

private fun SheetDetent.nextCycleDetent(): SheetDetent = when (this) {
    SheetDetent.COLLAPSED -> SheetDetent.HALF
    SheetDetent.HALF -> SheetDetent.EXPANDED
    SheetDetent.EXPANDED -> SheetDetent.COLLAPSED
}

@Composable
private fun Modifier.sheetHeaderDragHandle(
    detent: SheetDetent,
    onDetentChange: (SheetDetent) -> Unit,
): Modifier {
    val density = LocalDensity.current
    val thresholdPx = with(density) { 36.dp.toPx() }
    val currentDetent by rememberUpdatedState(detent)
    val currentOnDetentChange by rememberUpdatedState(onDetentChange)

    return this.pointerInput(thresholdPx) {
        var accumulatedPx = 0f
        detectVerticalDragGestures(
            onDragStart = { accumulatedPx = 0f },
            onDragCancel = { accumulatedPx = 0f },
            onVerticalDrag = { change, dragAmount ->
                change.consume()
                accumulatedPx += dragAmount
            },
            onDragEnd = {
                if (accumulatedPx < -thresholdPx) {
                    val next = when (currentDetent) {
                        SheetDetent.COLLAPSED -> SheetDetent.HALF
                        SheetDetent.HALF -> SheetDetent.EXPANDED
                        SheetDetent.EXPANDED -> SheetDetent.EXPANDED
                    }
                    currentOnDetentChange(next)
                } else if (accumulatedPx > thresholdPx) {
                    val next = when (currentDetent) {
                        SheetDetent.EXPANDED -> SheetDetent.HALF
                        SheetDetent.HALF -> SheetDetent.COLLAPSED
                        SheetDetent.COLLAPSED -> SheetDetent.COLLAPSED
                    }
                    currentOnDetentChange(next)
                }
                accumulatedPx = 0f
            },
        )
    }
}

@Composable
private fun rememberSheetNestedScrollConnection(
    detent: SheetDetent,
    scrollState: ScrollState,
    onDetentChange: (SheetDetent) -> Unit,
): NestedScrollConnection {
    val density = LocalDensity.current
    val expandThresholdPx = with(density) { 20.dp.toPx() }
    val collapseThresholdPx = with(density) { 44.dp.toPx() }
    val currentDetent by rememberUpdatedState(detent)
    val currentOnDetentChange by rememberUpdatedState(onDetentChange)
    val currentScrollState by rememberUpdatedState(scrollState)

    return remember(expandThresholdPx, collapseThresholdPx, scrollState) {
        object : NestedScrollConnection {
            private var upwardDragPx = 0f
            private var downwardOverscrollPx = 0f

            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                if (source != NestedScrollSource.UserInput) return Offset.Zero

                if (available.y < 0f) {
                    downwardOverscrollPx = 0f
                    if (currentDetent == SheetDetent.HALF && currentScrollState.maxValue > 0) {
                        upwardDragPx += -available.y
                        if (upwardDragPx >= expandThresholdPx) {
                            upwardDragPx = 0f
                            currentOnDetentChange(SheetDetent.EXPANDED)
                        }
                    }
                } else if (available.y > 0f) {
                    upwardDragPx = 0f
                }
                return Offset.Zero
            }

            override fun onPostScroll(
                consumed: Offset,
                available: Offset,
                source: NestedScrollSource,
            ): Offset {
                if (source != NestedScrollSource.UserInput) return Offset.Zero

                if (available.y > 0f && currentScrollState.value == 0) {
                    upwardDragPx = 0f
                    downwardOverscrollPx += available.y
                    if (downwardOverscrollPx >= collapseThresholdPx) {
                        downwardOverscrollPx = 0f
                        val next = when (currentDetent) {
                            SheetDetent.EXPANDED -> SheetDetent.HALF
                            SheetDetent.HALF -> SheetDetent.COLLAPSED
                            SheetDetent.COLLAPSED -> SheetDetent.COLLAPSED
                        }
                        if (next != currentDetent) {
                            currentOnDetentChange(next)
                        }
                    }
                } else if (available.y < 0f || currentScrollState.value > 0) {
                    downwardOverscrollPx = 0f
                }
                return Offset.Zero
            }

            override suspend fun onPreFling(available: Velocity): Velocity {
                upwardDragPx = 0f
                downwardOverscrollPx = 0f
                return Velocity.Zero
            }

            override suspend fun onPostFling(consumed: Velocity, available: Velocity): Velocity {
                upwardDragPx = 0f
                downwardOverscrollPx = 0f
                return Velocity.Zero
            }
        }
    }
}

@Composable
fun AtelierInspectorSheet(
    state: HeliodonState,
    selectedLightId: String,
    detent: SheetDetent,
    onDetentChange: (SheetDetent) -> Unit,
    onSelectLight: (String) -> Unit,
    onStateChange: (HeliodonState) -> Unit,
    onSaveCameraSlot: (Int) -> Unit,
    onRecallCameraSlot: (Int) -> Unit,
    onResetCamera: () -> Unit,
    onResetScene: () -> Unit,
    onSharePng: () -> Unit,
    onExportPreset: () -> Unit,
    onImportPreset: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalHeliodonColors.current
    var activeTab by rememberSaveable { mutableStateOf(AtelierInspectorTab.LIGHT) }

    val targetFraction = when (detent) {
        SheetDetent.COLLAPSED -> 0f
        SheetDetent.HALF -> 0.42f
        SheetDetent.EXPANDED -> 0.76f
    }
    val animatedFraction by animateFloatAsState(
        targetValue = targetFraction,
        animationSpec = tween(durationMillis = 180),
        label = "sheetDetent",
    )
    val chevronRotation by animateFloatAsState(
        targetValue = if (detent == SheetDetent.EXPANDED) 0f else 180f,
        animationSpec = tween(durationMillis = 160),
        label = "sheetChevronRotation",
    )

    val isSimple = state.uiMode == "simple"
    val sheetShape = RoundedCornerShape(topStart = HeliodonRadii.panel, topEnd = HeliodonRadii.panel)

    val sheetModifier = modifier
        .fillMaxWidth()
        .blockViewportTouch()
        .then(
            if (detent == SheetDetent.COLLAPSED) {
                Modifier
            } else {
                Modifier.fillMaxHeight(animatedFraction.coerceAtLeast(0.18f))
            },
        )
        .clip(sheetShape)
        .background(colors.bgSurface)
        .drawBehind {
            // 1dp top hairline only (avoid bottom/side seams on edge-to-edge sheet)
            drawLine(
                color = colors.borderHairline,
                start = Offset(0f, 0.5.dp.toPx()),
                end = Offset(size.width, 0.5.dp.toPx()),
                strokeWidth = 1.dp.toPx(),
            )
        }

    Column(modifier = sheetModifier) {
        // Drag Handle + Studio Header: vertical drag isolated to grabber & Studio title, never wrapping Simple|Adv or chevron
        Column(modifier = Modifier.fillMaxWidth()) {
            // Grabber bar (drag or tap to cycle detent)
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .sheetHeaderDragHandle(detent = detent, onDetentChange = onDetentChange)
                    .clickable(
                        role = Role.Button,
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                    ) {
                        onDetentChange(detent.nextCycleDetent())
                    }
                    .padding(top = 10.dp, bottom = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .width(36.dp)
                        .height(4.dp)
                        .clip(RoundedCornerShape(2.dp))
                        .background(colors.borderStrong),
                )
            }

            // Sheet Header Row: Studio (drag/tap to cycle) + Simple | Adv + Detent Toggle
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 16.dp, end = 6.dp, bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp)
                        .sheetHeaderDragHandle(detent = detent, onDetentChange = onDetentChange)
                        .clickable(
                            role = Role.Button,
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                        ) {
                            onDetentChange(detent.nextCycleDetent())
                        },
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Text(
                        text = "Studio",
                        color = colors.textPrimary,
                        style = HeliodonType.Title.copy(fontSize = 16.sp),
                        maxLines = 1,
                    )
                }

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    AtelierSegmentedControl(
                        items = listOf("simple" to "Simple", "advanced" to "Adv"),
                        selected = if (isSimple) "simple" else "advanced",
                        onSelect = { mode ->
                            onStateChange(state.copy(uiMode = mode))
                        },
                        compactText = true,
                        modifier = Modifier.width(126.dp),
                    )
                    AtelierIconButton(
                        onClick = { onDetentChange(detent.nextCycleDetent()) },
                    ) { tint ->
                        IconChevronDown(
                            size = 16.dp,
                            tint = tint,
                            modifier = Modifier.rotate(chevronRotation),
                        )
                    }
                }
            }
        }

        if (detent != SheetDetent.COLLAPSED) {
            HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

            if (isSimple) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .background(colors.bgSurface),
                ) {
                    SimpleInspectorBody(
                        state = state,
                        detent = detent,
                        onDetentChange = onDetentChange,
                        onStateChange = onStateChange,
                    )
                }
            } else {
                // Advanced Mode: 5 Folder Tabs (Light | Models | Clay | Rig | Presets)
                AtelierFolderTabStrip(
                    activeTab = activeTab,
                    onSelectTab = { activeTab = it },
                )
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .background(colors.bgSurface),
                ) {
                    AdvancedInspectorBody(
                        activeTab = activeTab,
                        detent = detent,
                        onDetentChange = onDetentChange,
                        state = state,
                        selectedLightId = selectedLightId,
                        onSelectLight = onSelectLight,
                        onStateChange = onStateChange,
                        onSaveCameraSlot = onSaveCameraSlot,
                        onRecallCameraSlot = onRecallCameraSlot,
                        onResetCamera = onResetCamera,
                        onResetScene = onResetScene,
                        onSharePng = onSharePng,
                        onExportPreset = onExportPreset,
                        onImportPreset = onImportPreset,
                    )
                }
            }
        }
    }
}

/**
 * 7dp top-corner folder-tab strip merged seamlessly into the 1dp-bordered folder body.
 */
@Composable
private fun AtelierFolderTabStrip(
    activeTab: AtelierInspectorTab,
    onSelectTab: (AtelierInspectorTab) -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val tabShape = RoundedCornerShape(
        topStart = HeliodonRadii.folderTab,
        topEnd = HeliodonRadii.folderTab,
    )

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(colors.bgCanvas)
            .drawBehind {
                // Bottom 1dp hairline under the tab strip; active tab paints over its own bottom edge
                val strokePx = 1.dp.toPx()
                drawLine(
                    color = colors.borderHairline,
                    start = Offset(0f, size.height - strokePx / 2f),
                    end = Offset(size.width, size.height - strokePx / 2f),
                    strokeWidth = strokePx,
                )
            }
            .padding(start = 8.dp, end = 8.dp, top = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        AtelierInspectorTab.entries.forEach { tab ->
            val selected = tab == activeTab
            val tabInteraction = remember { MutableInteractionSource() }
            val pressed by tabInteraction.collectIsPressedAsState()
            val tabBg = when {
                selected -> colors.bgSurface
                pressed -> colors.bgElevated
                else -> Color.Transparent
            }
            Box(
                modifier = Modifier
                    .weight(1f)
                    .heightIn(min = 48.dp)
                    .zIndex(if (selected) 2f else 0f)
                    .clip(tabShape)
                    .background(tabBg)
                    .drawBehind {
                        if (selected) {
                            val sw = 1.dp.toPx()
                            val r = HeliodonRadii.folderTab.toPx()
                            // Left vertical + top border + right vertical (open bottom merges with folder body)
                            drawLine(colors.borderHairline, Offset(sw / 2f, r), Offset(sw / 2f, size.height), strokeWidth = sw)
                            drawLine(colors.borderHairline, Offset(r, sw / 2f), Offset(size.width - r, sw / 2f), strokeWidth = sw)
                            drawLine(colors.borderHairline, Offset(size.width - sw / 2f, r), Offset(size.width - sw / 2f, size.height), strokeWidth = sw)
                        }
                    }
                    .clickable(
                        role = Role.Tab,
                        interactionSource = tabInteraction,
                        indication = null,
                    ) { onSelectTab(tab) }
                    .padding(horizontal = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = tab.label,
                    color = if (selected || pressed) colors.textPrimary else colors.textMuted,
                    style = HeliodonType.Control.copy(
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                    ),
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SimpleInspectorBody(
    state: HeliodonState,
    detent: SheetDetent,
    onDetentChange: (SheetDetent) -> Unit,
    onStateChange: (HeliodonState) -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val keyLight = state.keyLight()
    val scrollState = rememberScrollState()
    val nestedScrollConnection = rememberSheetNestedScrollConnection(
        detent = detent,
        scrollState = scrollState,
        onDetentChange = onDetentChange,
    )

    Box(
        modifier = Modifier
            .fillMaxSize()
            .atelierVerticalScrollbar(scrollState)
            .nestedScroll(nestedScrollConnection),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(scrollState)
                .padding(start = 16.dp, top = 14.dp, end = 16.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            // Section 1: Lighting Presets
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                AtelierSectionLabel("Lighting Presets")
                FlowRow(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    CLASSIC_LIGHTING_PRESETS.forEach { preset ->
                        AtelierOptionButton(
                            label = preset.label,
                            active = state.activePresetId == preset.id,
                            onClick = { onStateChange(state.applyClassicPreset(preset.id)) },
                        )
                    }
                }
            }

            HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

            // Section 2: Key Light
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                AtelierSectionLabel("Key Light")
                LightColorEditor(
                    light = keyLight,
                    simpleMode = true,
                    onUpdate = { transform ->
                        onStateChange(state.updateLight(keyLight.id, transform))
                    },
                )
                AtelierScrubSlider(
                    label = "Intensity",
                    value = keyLight.intensity * 50f,
                    valueRange = 0f..300f,
                    readout = "${(keyLight.intensity * 50f).roundToInt()}%",
                    step = 5f,
                    simpleMode = true,
                    onValueChange = { pct ->
                        onStateChange(state.updateLight(keyLight.id) { it.copy(intensity = pct / 50f) })
                    },
                )
                AtelierScrubSlider(
                    label = "Azimuth",
                    value = keyLight.azimuthDeg,
                    valueRange = -180f..180f,
                    readout = "${keyLight.azimuthDeg.roundToInt()}°",
                    step = 1f,
                    simpleMode = true,
                    onValueChange = { deg ->
                        onStateChange(state.updateLight(keyLight.id) { it.copy(azimuthDeg = deg) })
                    },
                )
                AtelierScrubSlider(
                    label = "Elevation",
                    value = keyLight.elevationDeg,
                    valueRange = -90f..90f,
                    readout = "${keyLight.elevationDeg.roundToInt()}°",
                    step = 1f,
                    simpleMode = true,
                    onValueChange = { deg ->
                        onStateChange(state.updateLight(keyLight.id) { it.copy(elevationDeg = deg) })
                    },
                )
                AtelierCheckboxRow(
                    label = "Keep Gizmos Always Visible",
                    checked = !state.gizmosAutoHide,
                    onCheckedChange = { keepVisible ->
                        onStateChange(state.copy(gizmosAutoHide = !keepVisible))
                    },
                )
            }

            HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

            // Section 3: Clay & Value
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    AtelierSectionLabel("Clay & Value")
                    AtelierOptionButton(
                        label = "Planar",
                        active = state.planarShading,
                        onClick = { onStateChange(state.copy(planarShading = !state.planarShading)) },
                    )
                }

                FlowRow(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    MaterialPresetId.entries.forEach { mat ->
                        AtelierOptionButton(
                            label = mat.label,
                            active = state.materialPreset == mat,
                            swatchColor = parseHexColorOr(mat.swatchHex, colors.accentPrimary),
                            onClick = { onStateChange(state.selectMaterialPreset(mat)) },
                        )
                    }
                }

                AlbedoSwatchStrip(
                    albedoHex = state.albedoHex,
                    onSelectAlbedo = { hex ->
                        onStateChange(state.copy(materialPreset = MaterialPresetId.CUSTOM, albedoHex = hex))
                    },
                )

                val simpleValueOptions = listOf(
                    ValueModeId.OFF to "Color",
                    ValueModeId.OKLAB to "OKLab",
                    ValueModeId.NOTAN_2T to "2-Tone",
                    ValueModeId.NOTAN_3T to "3-Tone",
                )
                AtelierSegmentedControl(
                    items = simpleValueOptions,
                    selected = if (simpleValueOptions.any { it.first == state.valueMode }) state.valueMode else ValueModeId.OFF,
                    onSelect = { vm -> onStateChange(state.copy(valueMode = vm)) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun AdvancedInspectorBody(
    activeTab: AtelierInspectorTab,
    detent: SheetDetent,
    onDetentChange: (SheetDetent) -> Unit,
    state: HeliodonState,
    selectedLightId: String,
    onSelectLight: (String) -> Unit,
    onStateChange: (HeliodonState) -> Unit,
    onSaveCameraSlot: (Int) -> Unit,
    onRecallCameraSlot: (Int) -> Unit,
    onResetCamera: () -> Unit,
    onResetScene: () -> Unit,
    onSharePng: () -> Unit,
    onExportPreset: () -> Unit,
    onImportPreset: () -> Unit,
) {
    val scrollStates = AtelierInspectorTab.entries.associateWith { rememberScrollState() }
    val scrollState = scrollStates.getValue(activeTab)
    val nestedScrollConnection = rememberSheetNestedScrollConnection(
        detent = detent,
        scrollState = scrollState,
        onDetentChange = onDetentChange,
    )

    var exposureExpanded by rememberSaveable { mutableStateOf(false) }
    var hemisphereExpanded by rememberSaveable { mutableStateOf(false) }
    var blockerExpanded by rememberSaveable { mutableStateOf(false) }
    var turntableExpanded by rememberSaveable { mutableStateOf(false) }
    var headPoseExpanded by rememberSaveable { mutableStateOf(false) }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .atelierVerticalScrollbar(scrollState)
            .nestedScroll(nestedScrollConnection),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(scrollState)
                .padding(start = 14.dp, top = 12.dp, end = 14.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            when (activeTab) {
                AtelierInspectorTab.LIGHT -> AdvancedLightTab(
                    state = state,
                    selectedLightId = selectedLightId,
                    exposureExpanded = exposureExpanded,
                    onToggleExposure = { exposureExpanded = !exposureExpanded },
                    hemisphereExpanded = hemisphereExpanded,
                    onToggleHemisphere = { hemisphereExpanded = !hemisphereExpanded },
                    blockerExpanded = blockerExpanded,
                    onToggleBlocker = { blockerExpanded = !blockerExpanded },
                    onSelectLight = onSelectLight,
                    onStateChange = onStateChange,
                )
                AtelierInspectorTab.MODELS -> AdvancedModelsTab(
                    state = state,
                    turntableExpanded = turntableExpanded,
                    onToggleTurntable = { turntableExpanded = !turntableExpanded },
                    onStateChange = onStateChange,
                )
                AtelierInspectorTab.CLAY -> AdvancedClayTab(
                    state = state,
                    onStateChange = onStateChange,
                )
                AtelierInspectorTab.RIG -> AdvancedRigTab(
                    state = state,
                    headPoseExpanded = headPoseExpanded,
                    onToggleHeadPose = { headPoseExpanded = !headPoseExpanded },
                    onStateChange = onStateChange,
                    onSaveCameraSlot = onSaveCameraSlot,
                    onRecallCameraSlot = onRecallCameraSlot,
                )
                AtelierInspectorTab.PRESETS -> AdvancedPresetsTab(
                    onSharePng = onSharePng,
                    onImportPreset = onImportPreset,
                    onExportPreset = onExportPreset,
                    onResetCamera = onResetCamera,
                    onResetScene = onResetScene,
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AdvancedLightTab(
    state: HeliodonState,
    selectedLightId: String,
    exposureExpanded: Boolean,
    onToggleExposure: () -> Unit,
    hemisphereExpanded: Boolean,
    onToggleHemisphere: () -> Unit,
    blockerExpanded: Boolean,
    onToggleBlocker: () -> Unit,
    onSelectLight: (String) -> Unit,
    onStateChange: (HeliodonState) -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val selectedLight = state.lights.firstOrNull { it.id == selectedLightId } ?: state.keyLight()
    val atCap = state.lights.size >= 4

    // Presets & Multi-Light Rig
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        FlowRow(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            CLASSIC_LIGHTING_PRESETS.forEach { preset ->
                AtelierOptionButton(
                    label = preset.label,
                    active = state.activePresetId == preset.id,
                    onClick = { onStateChange(state.applyClassicPreset(preset.id)) },
                )
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AtelierSectionLabel("Multi-Light Rig")
            AtelierLightTag(
                text = if (atCap) "4/4 CAP" else "${state.lights.size}/4 RIG",
                tone = if (atCap) AtelierTagTone.WARM else AtelierTagTone.NEUTRAL,
            )
        }

        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            state.lights.forEachIndexed { idx, light ->
                val isSelected = light.id == selectedLight.id
                val pct = (light.intensity * 50f).roundToInt()
                val orbColor = parseHexColorOr(resolveLightDisplayHex(light), colors.accentPrimary)

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .clip(RoundedCornerShape(HeliodonRadii.control))
                        .background(if (isSelected) colors.accentSoft else colors.bgCanvas)
                        .border(
                            width = 1.dp,
                            color = if (isSelected) colors.accentPrimary else colors.borderHairline,
                            shape = RoundedCornerShape(HeliodonRadii.control),
                        )
                        .clickable { onSelectLight(light.id) }
                        .padding(start = 10.dp, end = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(10.dp)
                            .clip(RoundedCornerShape(2.dp))
                            .background(orbColor)
                            .border(1.dp, colors.borderStrong, RoundedCornerShape(2.dp)),
                    )
                    AtelierLightTag(
                        text = light.kind.label,
                        tone = toneForLightKind(light.kind),
                    )
                    Text(
                        text = friendlyLightName(light, idx),
                        color = if (light.muted) colors.textMuted else colors.textPrimary,
                        style = HeliodonType.Control.copy(
                            fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        text = "$pct%",
                        color = colors.textSecondary,
                        style = TabularReadoutStyle.copy(fontSize = 11.sp),
                        maxLines = 1,
                    )
                    // Solo button (48dp touch)
                    Box(
                        modifier = Modifier
                            .size(48.dp)
                            .clickable(role = Role.Button) {
                                onStateChange(state.toggleLightSolo(light.id))
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(30.dp)
                                .clip(RoundedCornerShape(HeliodonRadii.control))
                                .background(if (light.solo) colors.accentButtonBg else colors.bgElevated)
                                .border(
                                    1.dp,
                                    if (light.solo) colors.accentPrimary else colors.borderHairline,
                                    RoundedCornerShape(HeliodonRadii.control),
                                ),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = "S",
                                color = if (light.solo) colors.accentOnButton else colors.textSecondary,
                                style = HeliodonType.Micro.copy(fontWeight = FontWeight.SemiBold),
                            )
                        }
                    }
                    // Mute button (48dp touch)
                    AtelierIconButton(
                        active = light.muted,
                        innerSize = 30.dp,
                        onClick = {
                            onStateChange(state.updateLight(light.id) { it.copy(muted = !it.muted) })
                        },
                    ) { tint ->
                        if (light.muted) {
                            IconEyeOff(size = 14.dp, tint = colors.pillClipFg)
                        } else {
                            IconEye(size = 14.dp, tint = tint)
                        }
                    }
                    // Remove button for non-key lights (48dp touch)
                    if (idx > 0) {
                        AtelierIconButton(
                            innerSize = 30.dp,
                            onClick = {
                                val nextState = state.removeLight(light.id)
                                onStateChange(nextState)
                                if (selectedLightId == light.id) {
                                    onSelectLight(nextState.keyLight().id)
                                }
                            },
                        ) { tint ->
                            IconTrash(size = 14.dp, tint = tint)
                        }
                    }
                }
            }
        }

        if (!atCap) {
            AtelierActionButton(
                label = "Add Light (${state.lights.size}/4)",
                leadingIcon = { tint -> IconPlus(size = 14.dp, tint = tint) },
                onClick = {
                    val (nextState, newId) = state.addLight()
                    onStateChange(nextState)
                    if (newId != null) {
                        onSelectLight(newId)
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    // Selected Light Details
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AtelierSectionLabel("Selected Light · ${selectedLight.kind.label}")

        FlowRow(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            LightKindId.entries.forEach { kind ->
                AtelierOptionButton(
                    label = kind.label,
                    active = selectedLight.kind == kind,
                    onClick = {
                        onStateChange(state.updateLight(selectedLight.id) { it.copy(kind = kind) })
                    },
                )
            }
        }

        LightColorEditor(
            light = selectedLight,
            simpleMode = false,
            onUpdate = { transform ->
                onStateChange(state.updateLight(selectedLight.id, transform))
            },
        )

        AtelierScrubSlider(
            label = "Intensity",
            value = selectedLight.intensity * 50f,
            valueRange = 0f..300f,
            readout = "${(selectedLight.intensity * 50f).roundToInt()}%",
            step = 5f,
            onValueChange = { pct ->
                onStateChange(state.updateLight(selectedLight.id) { it.copy(intensity = pct / 50f) })
            },
        )
        val softnessPct = ((selectedLight.areaSize.first / 3f) * 100f).coerceIn(5f, 100f)
        AtelierScrubSlider(
            label = "Softness",
            value = softnessPct,
            valueRange = 5f..100f,
            readout = "${softnessPct.roundToInt()}%",
            step = 1f,
            onValueChange = { pct ->
                val sz = (pct / 100f) * 3f
                onStateChange(state.updateLight(selectedLight.id) { it.copy(areaSize = Pair(sz, sz)) })
            },
        )
        AtelierScrubSlider(
            label = "Azimuth",
            value = selectedLight.azimuthDeg,
            valueRange = -180f..180f,
            readout = "${selectedLight.azimuthDeg.roundToInt()}°",
            step = 1f,
            onValueChange = { deg ->
                onStateChange(state.updateLight(selectedLight.id) { it.copy(azimuthDeg = deg) })
            },
        )
        AtelierScrubSlider(
            label = "Elevation",
            value = selectedLight.elevationDeg,
            valueRange = -90f..90f,
            readout = "${selectedLight.elevationDeg.roundToInt()}°",
            step = 1f,
            onValueChange = { deg ->
                onStateChange(state.updateLight(selectedLight.id) { it.copy(elevationDeg = deg) })
            },
        )
        AtelierCheckboxRow(
            label = "Keep Light Gizmos Always Visible",
            checked = !state.gizmosAutoHide,
            onCheckedChange = { keepVisible ->
                onStateChange(state.copy(gizmosAutoHide = !keepVisible))
            },
        )
        AtelierCheckboxRow(
            label = "Show Light Gizmos on Viewport",
            checked = state.gizmosVisible,
            onCheckedChange = { visible ->
                onStateChange(state.copy(gizmosVisible = visible))
            },
        )
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    // Exposure & Studio HDRIs (collapsible)
    AtelierCollapsibleSection(
        title = "Exposure & Studio HDRIs",
        expanded = exposureExpanded,
        onToggle = onToggleExposure,
        summary = String.format(Locale.US, "%+.1f EV · %s", state.exposureEv, state.hdriSource.label),
    ) {
        AtelierScrubSlider(
            label = "Exposure EV",
            value = state.exposureEv,
            valueRange = -3f..3f,
            readout = String.format(Locale.US, "%+.1f EV", state.exposureEv),
            step = 0.1f,
            onValueChange = { ev -> onStateChange(state.copy(exposureEv = ev)) },
        )
        FlowRow(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            HdriSourceId.BUILTIN_HDRIS.forEach { hdri ->
                AtelierOptionButton(
                    label = hdri.label,
                    active = state.hdriSource == hdri,
                    onClick = { onStateChange(state.copy(hdriSource = hdri)) },
                )
            }
        }
        AtelierScrubSlider(
            label = "HDRI Rotation",
            value = state.hdriRotationDeg,
            valueRange = 0f..360f,
            readout = "${state.hdriRotationDeg.roundToInt()}°",
            step = 1f,
            onValueChange = { deg -> onStateChange(state.copy(hdriRotationDeg = deg)) },
        )
        AtelierScrubSlider(
            label = "HDRI Intensity",
            value = state.hdriIntensity,
            valueRange = 0f..3f,
            readout = String.format(Locale.US, "%.2f", state.hdriIntensity),
            step = 0.05f,
            onValueChange = { v -> onStateChange(state.copy(hdriIntensity = v)) },
        )
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    // Hemisphere Bounce (collapsible)
    AtelierCollapsibleSection(
        title = "Hemisphere Bounce",
        expanded = hemisphereExpanded,
        onToggle = onToggleHemisphere,
        summary = if (state.hemisphereEnabled) {
            String.format(Locale.US, "On · %.2f", state.hemiIntensity)
        } else {
            "Off"
        },
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "Bounce Lighting",
                color = colors.textSecondary,
                style = HeliodonType.Control,
            )
            AtelierOptionButton(
                label = if (state.hemisphereEnabled) "On" else "Off",
                active = state.hemisphereEnabled,
                onClick = { onStateChange(state.copy(hemisphereEnabled = !state.hemisphereEnabled)) },
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            AtelierColorSwatchButton(
                hex = state.hemiSkyHex,
                label = "Sky",
                onHexChange = { hex -> onStateChange(state.copy(hemiSkyHex = hex)) },
                modifier = Modifier.weight(1f),
            )
            AtelierColorSwatchButton(
                hex = state.hemiGroundHex,
                label = "Ground",
                onHexChange = { hex -> onStateChange(state.copy(hemiGroundHex = hex)) },
                modifier = Modifier.weight(1f),
            )
        }
        AtelierScrubSlider(
            label = "Bounce Intensity",
            value = state.hemiIntensity,
            valueRange = 0f..3f,
            readout = String.format(Locale.US, "%.2f", state.hemiIntensity),
            step = 0.05f,
            onValueChange = { v -> onStateChange(state.copy(hemiIntensity = v)) },
        )
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    // Shadow Blocker & Study (collapsible)
    AtelierCollapsibleSection(
        title = "Shadow Blocker & Study",
        expanded = blockerExpanded,
        onToggle = onToggleBlocker,
        summary = if (state.shadowBlockerEnabled) "Blocker On" else "Blocker Off",
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "Shadow Blocker",
                color = colors.textSecondary,
                style = HeliodonType.Control,
            )
            AtelierOptionButton(
                label = if (state.shadowBlockerEnabled) "On" else "Off",
                active = state.shadowBlockerEnabled,
                onClick = { onStateChange(state.copy(shadowBlockerEnabled = !state.shadowBlockerEnabled)) },
            )
        }
        if (state.shadowBlockerEnabled) {
            AtelierScrubSlider(
                label = "Blocker Azimuth",
                value = state.blockerAzimuthDeg,
                valueRange = -180f..180f,
                readout = "${state.blockerAzimuthDeg.roundToInt()}°",
                step = 1f,
                onValueChange = { v -> onStateChange(state.copy(blockerAzimuthDeg = v)) },
            )
            AtelierScrubSlider(
                label = "Blocker Elevation",
                value = state.blockerElevationDeg,
                valueRange = -90f..90f,
                readout = "${state.blockerElevationDeg.roundToInt()}°",
                step = 1f,
                onValueChange = { v -> onStateChange(state.copy(blockerElevationDeg = v)) },
            )
            AtelierScrubSlider(
                label = "Blocker Size",
                value = state.blockerSize,
                valueRange = 0.1f..3f,
                readout = String.format(Locale.US, "%.2f", state.blockerSize),
                step = 0.05f,
                onValueChange = { v -> onStateChange(state.copy(blockerSize = v)) },
            )
        }
        AtelierScrubSlider(
            label = "Notan Threshold Bias",
            value = state.notanThresholdBias,
            valueRange = -0.5f..0.5f,
            readout = String.format(Locale.US, "%+.2f", state.notanThresholdBias),
            step = 0.01f,
            onValueChange = { v -> onStateChange(state.copy(notanThresholdBias = v)) },
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "Terminator Line",
                color = colors.textSecondary,
                style = HeliodonType.Control,
            )
            AtelierColorSwatchButton(
                hex = state.terminatorColorHex,
                onHexChange = { hex -> onStateChange(state.copy(terminatorColorHex = hex)) },
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AdvancedModelsTab(
    state: HeliodonState,
    turntableExpanded: Boolean,
    onToggleTurntable: () -> Unit,
    onStateChange: (HeliodonState) -> Unit,
) {
    val colors = LocalHeliodonColors.current

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AtelierSectionLabel("Heads & Busts (5)")
            AtelierOptionButton(
                label = "Ground Plane",
                active = state.groundPlaneEnabled,
                onClick = { onStateChange(state.copy(groundPlaneEnabled = !state.groundPlaneEnabled)) },
            )
        }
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
                            1.dp,
                            if (selected) colors.accentPrimary else colors.borderHairline,
                            RoundedCornerShape(HeliodonRadii.control),
                        )
                        .clickable { onStateChange(state.copy(assetId = model.id)) }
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
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AtelierSectionLabel("Geometric Primitives (6)")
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
                    onClick = { onStateChange(state.copy(assetId = prim.id)) },
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    AtelierCollapsibleSection(
        title = "Model Turntable",
        expanded = turntableExpanded,
        onToggle = onToggleTurntable,
        summary = "${state.turntableDeg.yaw.roundToInt()}° / ${state.turntableDeg.pitch.roundToInt()}° / ${state.turntableDeg.roll.roundToInt()}°",
    ) {
        AtelierScrubSlider(
            label = "Turntable Yaw",
            value = state.turntableDeg.yaw,
            valueRange = -180f..180f,
            readout = "${state.turntableDeg.yaw.roundToInt()}°",
            step = 1f,
            onValueChange = { v -> onStateChange(state.copy(turntableDeg = state.turntableDeg.copy(yaw = v))) },
        )
        AtelierScrubSlider(
            label = "Turntable Pitch",
            value = state.turntableDeg.pitch,
            valueRange = -90f..90f,
            readout = "${state.turntableDeg.pitch.roundToInt()}°",
            step = 1f,
            onValueChange = { v -> onStateChange(state.copy(turntableDeg = state.turntableDeg.copy(pitch = v))) },
        )
        AtelierScrubSlider(
            label = "Turntable Roll",
            value = state.turntableDeg.roll,
            valueRange = -180f..180f,
            readout = "${state.turntableDeg.roll.roundToInt()}°",
            step = 1f,
            onValueChange = { v -> onStateChange(state.copy(turntableDeg = state.turntableDeg.copy(roll = v))) },
        )
        AtelierActionButton(
            label = "Reset Turntable",
            onClick = { onStateChange(state.copy(turntableDeg = Euler3())) },
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AdvancedClayTab(
    state: HeliodonState,
    onStateChange: (HeliodonState) -> Unit,
) {
    val colors = LocalHeliodonColors.current

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AtelierSectionLabel("Surface Shader")
            AtelierOptionButton(
                label = "Planar",
                active = state.planarShading,
                onClick = { onStateChange(state.copy(planarShading = !state.planarShading)) },
            )
        }
        FlowRow(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            MaterialPresetId.entries.forEach { mat ->
                AtelierOptionButton(
                    label = mat.label,
                    active = state.materialPreset == mat,
                    swatchColor = parseHexColorOr(mat.swatchHex, colors.accentPrimary),
                    onClick = { onStateChange(state.selectMaterialPreset(mat)) },
                )
            }
        }
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AtelierSectionLabel("Albedo & Subsurface")
        AlbedoSwatchStrip(
            albedoHex = state.albedoHex,
            onSelectAlbedo = { hex ->
                onStateChange(state.copy(materialPreset = MaterialPresetId.CUSTOM, albedoHex = hex))
            },
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "SSS Scatter Tint",
                color = colors.textSecondary,
                style = HeliodonType.Control,
            )
            AtelierColorSwatchButton(
                hex = state.sssScatterHex,
                onHexChange = { hex -> onStateChange(state.copy(sssScatterHex = hex)) },
            )
        }
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AtelierSectionLabel("PBR & Skin Parameters")
        AtelierScrubSlider(
            label = "Roughness",
            value = state.roughness,
            valueRange = 0.04f..1f,
            readout = String.format(Locale.US, "%.2f", state.roughness),
            step = 0.02f,
            onValueChange = { v -> onStateChange(state.copy(roughness = v)) },
        )
        AtelierScrubSlider(
            label = "Metallic",
            value = state.metallic,
            valueRange = 0f..1f,
            readout = String.format(Locale.US, "%.2f", state.metallic),
            step = 0.02f,
            onValueChange = { v -> onStateChange(state.copy(metallic = v)) },
        )
        AtelierScrubSlider(
            label = "Skin SSS Weight",
            value = state.sssWeight,
            valueRange = 0f..1f,
            readout = String.format(Locale.US, "%.2f", state.sssWeight),
            step = 0.02f,
            onValueChange = { v -> onStateChange(state.copy(sssWeight = v)) },
        )
        AtelierScrubSlider(
            label = "Fresnel Rim",
            value = state.fresnelRimWeight,
            valueRange = 0f..1f,
            readout = String.format(Locale.US, "%.2f", state.fresnelRimWeight),
            step = 0.02f,
            onValueChange = { v -> onStateChange(state.copy(fresnelRimWeight = v)) },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AdvancedRigTab(
    state: HeliodonState,
    headPoseExpanded: Boolean,
    onToggleHeadPose: () -> Unit,
    onStateChange: (HeliodonState) -> Unit,
    onSaveCameraSlot: (Int) -> Unit,
    onRecallCameraSlot: (Int) -> Unit,
) {
    val colors = LocalHeliodonColors.current

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AtelierSectionLabel("Camera Slots (C1–C3)")
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                AtelierOptionButton(
                    label = "Flip H",
                    active = state.flipH,
                    onClick = { onStateChange(state.copy(flipH = !state.flipH)) },
                )
                AtelierOptionButton(
                    label = if (state.cameraLocked) "Locked" else "Lock",
                    active = state.cameraLocked,
                    onClick = { onStateChange(state.copy(cameraLocked = !state.cameraLocked)) },
                )
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            listOf(0, 1, 2).forEach { slotIdx ->
                val hasSaved = state.savedSlots.getOrNull(slotIdx) == true
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    AtelierOptionButton(
                        label = "C${slotIdx + 1}",
                        active = hasSaved,
                        enabled = hasSaved,
                        onClick = { onRecallCameraSlot(slotIdx) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    AtelierActionButton(
                        label = "Save",
                        onClick = { onSaveCameraSlot(slotIdx) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AtelierSectionLabel("Portrait Lens & Projection")
        AtelierSegmentedControl(
            items = listOf("perspective" to "Perspective", "ortho" to "Orthographic"),
            selected = if (state.projection == "ortho") "ortho" else "perspective",
            onSelect = { proj -> onStateChange(state.copy(projection = proj)) },
            modifier = Modifier.fillMaxWidth(),
        )
        FlowRow(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            FOCAL_LENGTH_OPTIONS.forEach { mm ->
                AtelierOptionButton(
                    label = "${mm}mm",
                    active = state.focalLengthMm == mm,
                    onClick = { onStateChange(state.copy(focalLengthMm = mm)) },
                )
            }
        }
        AtelierScrubSlider(
            label = "Exposure EV",
            value = state.exposureEv,
            valueRange = -3f..3f,
            readout = String.format(Locale.US, "%+.1f EV", state.exposureEv),
            step = 0.1f,
            onValueChange = { ev -> onStateChange(state.copy(exposureEv = ev)) },
        )
        AtelierScrubSlider(
            label = "Camera Distance",
            value = state.cameraDistance,
            valueRange = 1.5f..14f,
            readout = String.format(Locale.US, "%.1fm", state.cameraDistance),
            step = 0.1f,
            onValueChange = { dist -> onStateChange(state.copy(cameraDistance = dist)) },
        )
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    AtelierCollapsibleSection(
        title = "Head Rig Pose",
        expanded = headPoseExpanded,
        onToggle = onToggleHeadPose,
        summary = "${state.headPoseDeg.yaw.roundToInt()}° / ${state.headPoseDeg.pitch.roundToInt()}° / ${state.headPoseDeg.roll.roundToInt()}°",
    ) {
        AtelierScrubSlider(
            label = "Head Yaw",
            value = state.headPoseDeg.yaw,
            valueRange = -75f..75f,
            readout = "${state.headPoseDeg.yaw.roundToInt()}°",
            step = 1f,
            onValueChange = { v -> onStateChange(state.copy(headPoseDeg = state.headPoseDeg.copy(yaw = v))) },
        )
        AtelierScrubSlider(
            label = "Head Pitch",
            value = state.headPoseDeg.pitch,
            valueRange = -50f..50f,
            readout = "${state.headPoseDeg.pitch.roundToInt()}°",
            step = 1f,
            onValueChange = { v -> onStateChange(state.copy(headPoseDeg = state.headPoseDeg.copy(pitch = v))) },
        )
        AtelierScrubSlider(
            label = "Head Roll",
            value = state.headPoseDeg.roll,
            valueRange = -45f..45f,
            readout = "${state.headPoseDeg.roll.roundToInt()}°",
            step = 1f,
            onValueChange = { v -> onStateChange(state.copy(headPoseDeg = state.headPoseDeg.copy(roll = v))) },
        )
        AtelierActionButton(
            label = "Reset Head Pose",
            onClick = { onStateChange(state.copy(headPoseDeg = Euler3())) },
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
private fun AdvancedPresetsTab(
    onSharePng: () -> Unit,
    onImportPreset: () -> Unit,
    onExportPreset: () -> Unit,
    onResetCamera: () -> Unit,
    onResetScene: () -> Unit,
) {
    val colors = LocalHeliodonColors.current

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AtelierSectionLabel("PNG Reference Bridge")
        AtelierActionButton(
            label = "Share Transparent PNG",
            primary = true,
            leadingIcon = { tint -> IconShare(size = 15.dp, tint = tint) },
            onClick = onSharePng,
            modifier = Modifier.fillMaxWidth(),
        )
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AtelierSectionLabel("Preset Library (.json)")
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            AtelierActionButton(
                label = "Import .json",
                leadingIcon = { tint -> IconUpload(size = 15.dp, tint = tint) },
                onClick = onImportPreset,
                modifier = Modifier.weight(1f),
            )
            AtelierActionButton(
                label = "Export .json",
                leadingIcon = { tint -> IconDownload(size = 15.dp, tint = tint) },
                onClick = onExportPreset,
                modifier = Modifier.weight(1f),
            )
        }
    }

    HorizontalDivider(thickness = 1.dp, color = colors.borderHairline)

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AtelierSectionLabel("Studio Reset")
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            AtelierActionButton(
                label = "Reset Camera",
                leadingIcon = { tint -> IconCamera(size = 15.dp, tint = tint) },
                onClick = onResetCamera,
                modifier = Modifier.weight(1f),
            )
            AtelierActionButton(
                label = "Reset Scene",
                danger = true,
                leadingIcon = { tint -> IconReset(size = 15.dp, tint = tint) },
                onClick = onResetScene,
                modifier = Modifier.weight(1f),
            )
        }
    }
}

@Composable
private fun LightColorEditor(
    light: LightEntry,
    simpleMode: Boolean,
    onUpdate: ((LightEntry) -> LightEntry) -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val swatchHex = resolveLightDisplayHex(light)

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "Light Color",
                color = colors.textSecondary,
                style = if (simpleMode) HeliodonType.ControlSimple else HeliodonType.Control,
            )
            AtelierSegmentedControl(
                items = listOf(
                    LightColorModeId.KELVIN to "Kelvin",
                    LightColorModeId.RGB to "RGB",
                ),
                selected = light.colorMode,
                onSelect = { nextMode ->
                    onUpdate { cur ->
                        if (nextMode == LightColorModeId.RGB) {
                            val isNeutral = kotlin.math.abs(cur.tintRgb.first - 1f) < 1e-3f &&
                                kotlin.math.abs(cur.tintRgb.second - 1f) < 1e-3f &&
                                kotlin.math.abs(cur.tintRgb.third - 1f) < 1e-3f
                            val seeded = if (isNeutral) {
                                hexToLinearRgb(kelvinToSrgbHex(cur.kelvin))
                            } else {
                                cur.tintRgb
                            }
                            cur.copy(colorMode = LightColorModeId.RGB, tintRgb = seeded)
                        } else {
                            cur.copy(colorMode = LightColorModeId.KELVIN, tintRgb = Triple(1f, 1f, 1f))
                        }
                    }
                },
                compactText = true,
                modifier = Modifier.width(136.dp),
            )
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AtelierColorSwatchButton(
                hex = swatchHex,
                onHexChange = { hex ->
                    onUpdate { cur ->
                        cur.copy(
                            colorMode = LightColorModeId.RGB,
                            tintRgb = hexToLinearRgb(hex),
                        )
                    }
                },
            )
            if (light.colorMode == LightColorModeId.KELVIN) {
                AtelierLightTag(
                    text = "${light.kelvin}K",
                    tone = AtelierTagTone.WARM,
                )
            } else {
                AtelierOptionButton(
                    label = "Use Kelvin",
                    active = false,
                    onClick = {
                        onUpdate { cur ->
                            cur.copy(colorMode = LightColorModeId.KELVIN, tintRgb = Triple(1f, 1f, 1f))
                        }
                    },
                )
            }
        }

        if (light.colorMode == LightColorModeId.KELVIN) {
            AtelierScrubSlider(
                label = "Temperature",
                value = light.kelvin.toFloat(),
                valueRange = 1800f..12000f,
                readout = "${light.kelvin}K",
                step = 50f,
                simpleMode = simpleMode,
                onValueChange = { k ->
                    onUpdate { cur ->
                        cur.copy(
                            colorMode = LightColorModeId.KELVIN,
                            kelvin = k.roundToInt(),
                            tintRgb = Triple(1f, 1f, 1f),
                        )
                    }
                },
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AlbedoSwatchStrip(
    albedoHex: String,
    onSelectAlbedo: (String) -> Unit,
) {
    val colors = LocalHeliodonColors.current
    FlowRow(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        AtelierColorSwatchButton(
            hex = albedoHex,
            onHexChange = onSelectAlbedo,
            modifier = Modifier.align(Alignment.CenterVertically),
        )
        CLAY_ALBEDO_SWATCHES.forEach { hex ->
            val selected = albedoHex.equals(hex, ignoreCase = true)
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .align(Alignment.CenterVertically)
                    .clickable(role = Role.RadioButton) { onSelectAlbedo(hex) },
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .size(28.dp)
                        .clip(RoundedCornerShape(HeliodonRadii.control))
                        .background(parseHexColorOr(hex, colors.bgElevated))
                        .border(
                            width = if (selected) 2.dp else 1.dp,
                            color = if (selected) colors.accentPrimary else colors.borderStrong,
                            shape = RoundedCornerShape(HeliodonRadii.control),
                        ),
                )
            }
        }
    }
}

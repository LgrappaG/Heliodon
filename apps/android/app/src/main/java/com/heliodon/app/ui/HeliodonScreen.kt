package com.heliodon.app.ui

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.heliodon.app.model.HeliodonState
import com.heliodon.app.model.PickedPixelInfo
import com.heliodon.app.ui.components.AtelierIconButton
import com.heliodon.app.ui.components.AtelierInspectorSheet
import com.heliodon.app.ui.components.AtelierTopBar
import com.heliodon.app.ui.components.AtelierValueHud
import com.heliodon.app.ui.components.IconClose
import com.heliodon.app.ui.components.SheetDetent
import com.heliodon.app.ui.components.blockViewportTouch
import com.heliodon.app.ui.components.parseHexColorOr
import com.heliodon.app.ui.theme.HeliodonRadii
import com.heliodon.app.ui.theme.LocalHeliodonColors
import com.heliodon.app.ui.theme.TabularReadoutStyle
import java.util.Locale

@Composable
fun HeliodonScreen(
    state: HeliodonState,
    stateRevision: Long,
    engineHandle: Long,
    selectedLightId: String,
    backendStatus: String,
    eyedropperActive: Boolean,
    pickedPixel: PickedPixelInfo?,
    canUndo: Boolean = true,
    canRedo: Boolean = true,
    onSelectLight: (String) -> Unit,
    onBackendStatusChanged: (String) -> Unit,
    onToggleEyedropper: () -> Unit,
    onPixelPicked: (PickedPixelInfo?) -> Unit,
    onStateChange: (HeliodonState) -> Unit,
    onSyncNativeState: () -> Unit,
    onUndo: () -> Unit,
    onRedo: () -> Unit,
    onResetCamera: () -> Unit,
    onResetScene: () -> Unit,
    onSaveCameraSlot: (Int) -> Unit,
    onRecallCameraSlot: (Int) -> Unit,
    onSharePng: () -> Unit,
    onExportPreset: () -> Unit,
    onImportPreset: () -> Unit,
) {
    val colors = LocalHeliodonColors.current
    val context = LocalContext.current
    // Default launch detent: Half (42%)
    var sheetDetent by rememberSaveable { mutableStateOf(SheetDetent.HALF) }
    var copiedHexNotice by remember { mutableStateOf<String?>(null) }

    // CRITICAL SurfaceView transparency rule: keep root container Color.Transparent (no opaque .background)
    // so Android's punched SurfaceView hole shows the 3D render edge-to-edge behind floating overlays.
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Transparent),
    ) {
        HeliodonViewportSurface(
            engineHandle = engineHandle,
            stateRevision = stateRevision,
            eyedropperActive = eyedropperActive,
            cameraLocked = state.cameraLocked,
            flipH = state.flipH,
            modifier = Modifier.fillMaxSize(),
            onSyncNativeState = onSyncNativeState,
            onPixelPicked = { px ->
                copiedHexNotice = null
                onPixelPicked(px)
            },
            onBackendStatusChanged = onBackendStatusChanged,
        )

        if (state.calibratedGrayFrame) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .border(12.dp, colors.viewportCalibratedGray),
            )
        }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .safeDrawingPadding(),
        ) {
            // Top bar + Eyedropper readout
            Column(
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                AtelierTopBar(
                    state = state,
                    backendStatus = backendStatus,
                    eyedropperActive = eyedropperActive,
                    canUndo = canUndo,
                    canRedo = canRedo,
                    onSelectAsset = { assetId -> onStateChange(state.copy(assetId = assetId)) },
                    onUndo = onUndo,
                    onRedo = onRedo,
                    onToggleGizmos = { onStateChange(state.copy(gizmosVisible = !state.gizmosVisible)) },
                    onToggleEyedropper = onToggleEyedropper,
                    onToggleFlipH = { onStateChange(state.copy(flipH = !state.flipH)) },
                    onToggleCameraLock = { onStateChange(state.copy(cameraLocked = !state.cameraLocked)) },
                    onToggleGrayBackdrop = {
                        onStateChange(state.copy(calibratedGrayBackdrop = !state.calibratedGrayBackdrop))
                    },
                    onToggleGrayFrame = {
                        onStateChange(state.copy(calibratedGrayFrame = !state.calibratedGrayFrame))
                    },
                    onToggleTheme = {
                        val nextTheme = if (state.theme == "dark_studio") "editorial_light" else "dark_studio"
                        onStateChange(state.copy(theme = nextTheme))
                    },
                    onToggleUiMode = {
                        val nextMode = if (state.uiMode == "simple") "advanced" else "simple"
                        onStateChange(state.copy(uiMode = nextMode))
                    },
                    onSharePng = onSharePng,
                    onResetCamera = onResetCamera,
                    onResetScene = onResetScene,
                )

                if (pickedPixel != null && pickedPixel.valid) {
                    Surface(
                        modifier = Modifier
                            .padding(horizontal = 10.dp)
                            .blockViewportTouch()
                            .heightIn(min = 48.dp)
                            .clickable {
                                val cm = context.getSystemService(ClipboardManager::class.java)
                                cm?.setPrimaryClip(ClipData.newPlainText("Color", pickedPixel.hex))
                                copiedHexNotice = pickedPixel.hex
                            },
                        shape = RoundedCornerShape(HeliodonRadii.control),
                        color = colors.bgSurface.copy(alpha = 0.94f),
                        border = BorderStroke(1.dp, colors.borderStrong),
                    ) {
                        Row(
                            modifier = Modifier.padding(start = 10.dp, end = 2.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(16.dp)
                                    .clip(RoundedCornerShape(2.dp))
                                    .background(parseHexColorOr(pickedPixel.hex, colors.accentPrimary))
                                    .border(1.dp, colors.borderStrong, RoundedCornerShape(2.dp)),
                            )
                            Text(
                                text = String.format(
                                    Locale.US,
                                    "%s · L %.0f%% · H %.0f° S %.0f%%",
                                    pickedPixel.hex,
                                    pickedPixel.oklabLPct,
                                    pickedPixel.hDeg,
                                    pickedPixel.sPct,
                                ),
                                color = colors.textPrimary,
                                style = TabularReadoutStyle.copy(fontSize = 12.sp, fontWeight = FontWeight.Medium),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = if (copiedHexNotice == pickedPixel.hex) "Copied" else "Copy",
                                color = colors.accentPrimary,
                                style = TabularReadoutStyle.copy(fontSize = 11.sp, fontWeight = FontWeight.SemiBold),
                                maxLines = 1,
                            )
                            AtelierIconButton(
                                innerSize = 30.dp,
                                onClick = { onPixelPicked(null) },
                            ) { tint ->
                                IconClose(size = 13.dp, tint = tint)
                            }
                        }
                    }
                }
            }

            // Bottom floating Value HUD (hidden when inspector sheet is raised) + 3-Detent Inspector Sheet
            Column(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth(),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                AnimatedVisibility(
                    visible = sheetDetent == SheetDetent.COLLAPSED,
                    enter = fadeIn(tween(150)) + expandVertically(tween(180)),
                    exit = fadeOut(tween(120)) + shrinkVertically(tween(160)),
                ) {
                    AtelierValueHud(
                        state = state,
                        onSelectValueMode = { vm -> onStateChange(state.copy(valueMode = vm)) },
                        onToggleSquint = { onStateChange(state.copy(squintEnabled = !state.squintEnabled)) },
                        onToggleTerminator = {
                            onStateChange(state.copy(terminatorEnabled = !state.terminatorEnabled))
                        },
                        onToggleGrayBackdrop = {
                            onStateChange(state.copy(calibratedGrayBackdrop = !state.calibratedGrayBackdrop))
                        },
                        modifier = Modifier.padding(bottom = 8.dp),
                    )
                }

                AtelierInspectorSheet(
                    state = state,
                    selectedLightId = selectedLightId,
                    detent = sheetDetent,
                    onDetentChange = { sheetDetent = it },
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

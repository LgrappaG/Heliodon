package com.heliodon.app

import android.content.ClipData
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import com.heliodon.app.jni.FormCoreBridge
import com.heliodon.app.model.HeliodonState
import com.heliodon.app.model.PickedPixelInfo
import com.heliodon.app.ui.HeliodonScreen
import com.heliodon.app.ui.theme.HeliodonTheme
import java.io.File
import java.util.concurrent.Executors

class MainActivity : ComponentActivity() {
    private var engineHandle: Long = 0L
    private var uiState by mutableStateOf(HeliodonState())
    private var stateRevision by mutableLongStateOf(0L)
    private var selectedLightId by mutableStateOf("key_1")
    private var backendStatus by mutableStateOf(
        if (FormCoreBridge.isNativeLoaded) "Init" else "Preview Mode",
    )
    private var eyedropperActive by mutableStateOf(false)
    private var pickedPixel by mutableStateOf<PickedPixelInfo?>(null)
    private val ioExecutor = Executors.newSingleThreadExecutor()
    private val mainHandler = Handler(Looper.getMainLooper())
    private var pendingNativeStateSync = false
    private var nativeSyncScheduled = false
    private val uiUndoStack = ArrayDeque<HeliodonState>()
    private val uiRedoStack = ArrayDeque<HeliodonState>()
    private var lastUndoPushMs = 0L
    private val flushNativeRunnable = Runnable { flushNativeStateIfPending() }

    private val exportLauncher = registerForActivityResult(
        ActivityResultContracts.CreateDocument("application/json"),
    ) { uri ->
        if (uri == null) return@registerForActivityResult
        flushNativeStateIfPending()
        val json = FormCoreBridge.safeExportPresetJson(engineHandle, "Mobile Study")
            ?: uiState.toPresetJson("Mobile Study")
        contentResolver.openOutputStream(uri)?.use { stream ->
            stream.write(json.toByteArray(Charsets.UTF_8))
        }
    }

    private val importLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument(),
    ) { uri ->
        if (uri == null) return@registerForActivityResult
        val text = contentResolver.openInputStream(uri)?.bufferedReader(Charsets.UTF_8)?.use {
            it.readText()
        } ?: return@registerForActivityResult
        flushNativeStateIfPending()
        val updatedState = runCatching {
            val nativeJson = FormCoreBridge.safeImportPresetJson(engineHandle, text)
            if (nativeJson != null) {
                HeliodonState.fromStateJson(nativeJson)
            } else {
                uiState.applyPresetJson(text)
            }
        }.getOrNull() ?: return@registerForActivityResult
        updateState(updatedState)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        engineHandle = FormCoreBridge.safeCreate()
        FormCoreBridge.safeSetStateJson(engineHandle, uiState.toStateJson())
        backendStatus = FormCoreBridge.safeGetBackendInfo(engineHandle)

        setContent {
            HeliodonTheme(darkStudio = uiState.theme == "dark_studio") {
                HeliodonScreen(
                    state = uiState,
                    stateRevision = stateRevision,
                    engineHandle = engineHandle,
                    selectedLightId = selectedLightId,
                    backendStatus = backendStatus,
                    eyedropperActive = eyedropperActive,
                    pickedPixel = pickedPixel,
                    canUndo = uiUndoStack.isNotEmpty(),
                    canRedo = uiRedoStack.isNotEmpty(),
                    onSelectLight = { id -> selectedLightId = id },
                    onBackendStatusChanged = { status -> backendStatus = status },
                    onToggleEyedropper = { eyedropperActive = !eyedropperActive },
                    onPixelPicked = { px -> pickedPixel = px },
                    onStateChange = { next -> updateState(next) },
                    onSyncNativeState = { syncFromNative() },
                    onUndo = { performUndo() },
                    onRedo = { performRedo() },
                    onResetCamera = { resetCamera() },
                    onResetScene = { resetScene() },
                    onSaveCameraSlot = { slotIdx ->
                        flushNativeStateIfPending()
                        if (FormCoreBridge.safeCameraSlotSave(engineHandle, slotIdx)) {
                            syncFromNative(pushUndo = false)
                            Toast.makeText(
                                this,
                                "Saved Camera Slot C${slotIdx + 1}",
                                Toast.LENGTH_SHORT,
                            ).show()
                        }
                    },
                    onRecallCameraSlot = { slotIdx ->
                        flushNativeStateIfPending()
                        if (FormCoreBridge.safeCameraSlotRecall(engineHandle, slotIdx)) {
                            syncFromNative(pushUndo = true)
                        }
                    },
                    onSharePng = { shareTransparentPng() },
                    onExportPreset = { exportLauncher.launch("heliodon_preset.json") },
                    onImportPreset = { importLauncher.launch(arrayOf("application/json", "*/*")) },
                )
            }
        }
    }

    private fun ensureSelectedLightValid(state: HeliodonState) {
        if (state.lights.none { it.id == selectedLightId }) {
            selectedLightId = state.keyLight().id
        }
    }

    private fun pushUiUndoSnapshot(previous: HeliodonState) {
        val now = SystemClock.uptimeMillis()
        // Coalesce continuous slider scrubs (< 400ms apart) into a single undo entry
        if (now - lastUndoPushMs > 400L || uiUndoStack.isEmpty()) {
            if (uiUndoStack.lastOrNull() != previous) {
                if (uiUndoStack.size >= 32) {
                    uiUndoStack.removeFirst()
                }
                uiUndoStack.addLast(previous)
            }
        }
        lastUndoPushMs = now
        uiRedoStack.clear()
    }

    private fun scheduleNativeStateFlush() {
        pendingNativeStateSync = true
        if (!nativeSyncScheduled) {
            nativeSyncScheduled = true
            mainHandler.post(flushNativeRunnable)
        }
    }

    private fun flushNativeStateIfPending() {
        mainHandler.removeCallbacks(flushNativeRunnable)
        nativeSyncScheduled = false
        if (!pendingNativeStateSync) return
        pendingNativeStateSync = false
        FormCoreBridge.safeSetStateJson(engineHandle, uiState.toStateJson())
        stateRevision += 1L
    }

    private fun updateState(next: HeliodonState, recordUndo: Boolean = true) {
        if (next == uiState) return
        if (recordUndo) {
            pushUiUndoSnapshot(uiState)
        }
        ensureSelectedLightValid(next)
        uiState = next
        scheduleNativeStateFlush()
    }

    private fun performUndo() {
        flushNativeStateIfPending()
        val prev = uiUndoStack.removeLastOrNull() ?: return
        if (uiRedoStack.size >= 32) {
            uiRedoStack.removeFirst()
        }
        uiRedoStack.addLast(uiState)
        ensureSelectedLightValid(prev)
        uiState = prev
        pendingNativeStateSync = true
        flushNativeStateIfPending()
    }

    private fun performRedo() {
        flushNativeStateIfPending()
        val next = uiRedoStack.removeLastOrNull() ?: return
        if (uiUndoStack.size >= 32) {
            uiUndoStack.removeFirst()
        }
        uiUndoStack.addLast(uiState)
        ensureSelectedLightValid(next)
        uiState = next
        pendingNativeStateSync = true
        flushNativeStateIfPending()
    }

    private fun syncFromNative(pushUndo: Boolean = true) {
        val json = FormCoreBridge.safeExportStateJson(engineHandle) ?: return
        runCatching { HeliodonState.fromStateJson(json) }
            .getOrNull()
            ?.let { parsed ->
                if (pushUndo && parsed != uiState) {
                    pushUiUndoSnapshot(uiState)
                }
                ensureSelectedLightValid(parsed)
                uiState = parsed
                stateRevision += 1L
            }
    }

    private fun resetCamera() {
        val def = HeliodonState()
        updateState(
            uiState.copy(
                cameraYawDeg = def.cameraYawDeg,
                cameraPitchDeg = def.cameraPitchDeg,
                cameraDistance = def.cameraDistance,
                cameraTargetX = def.cameraTargetX,
                cameraTargetY = def.cameraTargetY,
                cameraTargetZ = def.cameraTargetZ,
                projection = def.projection,
                focalLengthMm = def.focalLengthMm,
                cameraLocked = false,
                flipH = false,
            ),
        )
    }

    private fun resetScene() {
        val fresh = HeliodonState(
            uiMode = uiState.uiMode,
            theme = uiState.theme,
        )
        selectedLightId = fresh.keyLight().id
        pickedPixel = null
        eyedropperActive = false
        updateState(fresh)
    }

    private fun shareTransparentPng() {
        flushNativeStateIfPending()
        if (!FormCoreBridge.isNativeLoaded || engineHandle == 0L) {
            Toast.makeText(this, "Native FormCore library not loaded", Toast.LENGTH_SHORT).show()
            return
        }
        if (ioExecutor.isShutdown) return
        val handle = engineHandle
        ioExecutor.execute {
            val bytes = FormCoreBridge.safeRenderPngBytes(handle, 1024, 1024, true)
            if (bytes == null || bytes.isEmpty()) {
                runOnUiThread {
                    if (!isFinishing && !isDestroyed) {
                        Toast.makeText(this, "Failed to render PNG", Toast.LENGTH_SHORT).show()
                    }
                }
                return@execute
            }
            val exportsDir = File(cacheDir, "exports").apply { mkdirs() }
            val outFile = File(exportsDir, "heliodon_study.png")
            outFile.writeBytes(bytes)
            val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", outFile)
            val shareIntent = Intent(Intent.ACTION_SEND).apply {
                type = "image/png"
                putExtra(Intent.EXTRA_STREAM, uri)
                clipData = ClipData.newRawUri("", uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            runOnUiThread {
                if (!isFinishing && !isDestroyed) {
                    startActivity(Intent.createChooser(shareIntent, "Share Transparent PNG"))
                }
            }
        }
    }

    override fun onDestroy() {
        mainHandler.removeCallbacks(flushNativeRunnable)
        ioExecutor.shutdownNow()
        FormCoreBridge.safeDestroy(engineHandle)
        engineHandle = 0L
        super.onDestroy()
    }
}

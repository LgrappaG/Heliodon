package com.heliodon.app.ui

import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.Rect
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.ViewConfiguration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import com.heliodon.app.jni.FormCoreBridge
import com.heliodon.app.model.PickedPixelInfo
import org.json.JSONObject
import java.nio.ByteBuffer
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToInt

private class ViewportRenderController {
    var surfaceAttached: Boolean = false
    var useOffscreenFallback: Boolean = false
    var consecutiveDirtyFailures: Int = 0
    var lastRenderedRevision: Long = -1L
    var lastReportedStatus: String = ""
    var offscreenBitmap: Bitmap? = null
    val blitPaint = Paint(Paint.FILTER_BITMAP_FLAG)
    var renderAction: ((Boolean) -> Unit)? = null
    var renderScheduled: Boolean = false
    var pendingExpectDirty: Boolean = false
    var scheduledRunnable: Runnable? = null

    fun scheduleRender(surfaceView: SurfaceView, expectDirty: Boolean) {
        pendingExpectDirty = pendingExpectDirty || expectDirty
        if (renderScheduled) return
        renderScheduled = true
        val runnable = scheduledRunnable ?: Runnable {
            renderScheduled = false
            val dirty = pendingExpectDirty
            pendingExpectDirty = false
            renderAction?.invoke(dirty)
        }.also { scheduledRunnable = it }
        surfaceView.postOnAnimation(runnable)
    }

    fun cancelScheduledRender(surfaceView: SurfaceView) {
        scheduledRunnable?.let { surfaceView.removeCallbacks(it) }
        renderScheduled = false
        pendingExpectDirty = false
    }
}

private const val ORBIT_DEG_PER_DP = 0.45f

/**
 * Converts pointer pixel deltas into camera orbit yaw/pitch degree deltas.
 * Increasing camera yaw moves the eye toward +X, visually turning the model's front left,
 * so non-mirrored horizontal drag negates dxPx; when flipH mirrors the viewport, the sign flips back.
 */
internal fun computeOrbitDeltaDeg(
    dxPx: Float,
    dyPx: Float,
    density: Float,
    flipH: Boolean,
): Pair<Float, Float> {
    val safeDensity = density.coerceAtLeast(1f)
    val yawSign = if (flipH) 1f else -1f
    val deltaYawDeg = yawSign * (dxPx / safeDensity) * ORBIT_DEG_PER_DP
    val deltaPitchDeg = (dyPx / safeDensity) * ORBIT_DEG_PER_DP
    return deltaYawDeg to deltaPitchDeg
}

@Composable
fun HeliodonViewportSurface(
    engineHandle: Long,
    stateRevision: Long,
    eyedropperActive: Boolean,
    cameraLocked: Boolean,
    flipH: Boolean = false,
    modifier: Modifier = Modifier,
    onSyncNativeState: () -> Unit,
    onPixelPicked: (PickedPixelInfo) -> Unit,
    onBackendStatusChanged: (String) -> Unit = {},
) {
    val currentEngineHandle by rememberUpdatedState(engineHandle)
    val currentEyedropper by rememberUpdatedState(eyedropperActive)
    val currentCameraLocked by rememberUpdatedState(cameraLocked)
    val currentFlipH by rememberUpdatedState(flipH)
    val currentSyncNativeState by rememberUpdatedState(onSyncNativeState)
    val currentOnPixelPicked by rememberUpdatedState(onPixelPicked)
    val currentOnBackendStatusChanged by rememberUpdatedState(onBackendStatusChanged)

    AndroidView(
        modifier = modifier,
        factory = { context ->
            val touchSlop = ViewConfiguration.get(context).scaledTouchSlop.toFloat()
            val longPressTimeoutMs = ViewConfiguration.getLongPressTimeout().toLong()
            val ctrl = ViewportRenderController()

            var downX = 0f
            var downY = 0f
            var lastX = 0f
            var lastY = 0f
            var lastCentroidX = 0f
            var lastCentroidY = 0f
            var lastSpan = 0f
            var pointerCount = 0
            var movedPastSlop = false
            var draggingGizmo = false
            var draggingCamera = false
            var placeHighlightMode = false

            lateinit var surfaceViewRef: SurfaceView

            fun reportBackendStatus(status: String) {
                if (status != ctrl.lastReportedStatus) {
                    ctrl.lastReportedStatus = status
                    currentOnBackendStatusChanged(status)
                }
            }

            fun blitOffscreenRgba8(holder: SurfaceHolder, wPx: Int, hPx: Int, density: Float): Boolean {
                if (!FormCoreBridge.isNativeLoaded || currentEngineHandle == 0L) return false
                if (!holder.surface.isValid || wPx <= 0 || hPx <= 0) return false
                val maxEdge = maxOf(wPx, hPx)
                val scale = if (maxEdge > 1024) 1024f / maxEdge.toFloat() else 1f
                val targetW = (wPx * scale).roundToInt().coerceIn(64, 1024)
                val targetH = (hPx * scale).roundToInt().coerceIn(64, 1024)
                val effectiveDpr = (density * scale).coerceIn(1f, 4f)

                val rgba = FormCoreBridge.safeRenderToRgba8(
                    currentEngineHandle,
                    targetW,
                    targetH,
                    effectiveDpr,
                ) ?: return false
                if (rgba.size != targetW * targetH * 4) return false

                val bmp = ctrl.offscreenBitmap?.takeIf {
                    !it.isRecycled && it.width == targetW && it.height == targetH
                } ?: Bitmap.createBitmap(targetW, targetH, Bitmap.Config.ARGB_8888).also {
                    ctrl.offscreenBitmap?.recycle()
                    ctrl.offscreenBitmap = it
                }
                bmp.copyPixelsFromBuffer(ByteBuffer.wrap(rgba))

                val canvas = runCatching { holder.lockCanvas() }.getOrNull() ?: return false
                try {
                    canvas.drawBitmap(bmp, null, Rect(0, 0, canvas.width, canvas.height), ctrl.blitPaint)
                } finally {
                    runCatching { holder.unlockCanvasAndPost(canvas) }
                }
                return true
            }

            fun activateOffscreenFallback(reason: String? = null) {
                if (ctrl.surfaceAttached) {
                    // Disconnect Vulkan/EGL producer so SurfaceHolder.lockCanvas() can own the BufferQueue.
                    FormCoreBridge.safeDetachSurface(currentEngineHandle)
                    ctrl.surfaceAttached = false
                }
                ctrl.useOffscreenFallback = true
                val label = if (!reason.isNullOrBlank() && reason.startsWith("AttachErr")) {
                    "Offscreen ($reason)"
                } else {
                    "Offscreen"
                }
                reportBackendStatus(label)
            }

            fun tryAttachOrFallback(holder: SurfaceHolder, width: Int, height: Int) {
                if (width <= 0 || height <= 0 || !holder.surface.isValid) return
                if (!FormCoreBridge.isNativeLoaded || currentEngineHandle == 0L) {
                    ctrl.surfaceAttached = false
                    ctrl.useOffscreenFallback = false
                    reportBackendStatus("Preview Mode")
                    return
                }
                val attached = FormCoreBridge.safeAttachSurface(
                    currentEngineHandle,
                    holder.surface,
                    width,
                    height,
                )
                val info = FormCoreBridge.safeGetBackendInfo(currentEngineHandle)
                if (attached) {
                    ctrl.surfaceAttached = true
                    ctrl.useOffscreenFallback = false
                    ctrl.consecutiveDirtyFailures = 0
                    reportBackendStatus(info)
                } else {
                    activateOffscreenFallback(info)
                }
            }

            fun renderFrame(expectDirty: Boolean) {
                if (!FormCoreBridge.isNativeLoaded || currentEngineHandle == 0L) return
                val holder = surfaceViewRef.holder
                val wPx = surfaceViewRef.width
                val hPx = surfaceViewRef.height
                if (!holder.surface.isValid || wPx <= 0 || hPx <= 0) return
                val density = surfaceViewRef.resources.displayMetrics.density.coerceAtLeast(1f)

                if (!ctrl.surfaceAttached && !ctrl.useOffscreenFallback) {
                    tryAttachOrFallback(holder, wPx, hPx)
                }

                if (ctrl.useOffscreenFallback) {
                    blitOffscreenRgba8(holder, wPx, hPx, density)
                    return
                }

                if (ctrl.surfaceAttached) {
                    val drew = FormCoreBridge.safeRenderIfDirty(currentEngineHandle, density)
                    if (drew) {
                        ctrl.consecutiveDirtyFailures = 0
                        return
                    }
                    if (expectDirty) {
                        ctrl.consecutiveDirtyFailures += 1
                        val info = FormCoreBridge.safeGetBackendInfo(currentEngineHandle)
                        val hardError = info.startsWith("AttachErr") || info == "Init" || info == "Offscreen"
                        if (hardError || ctrl.consecutiveDirtyFailures >= 2) {
                            activateOffscreenFallback(info)
                            blitOffscreenRgba8(holder, wPx, hPx, density)
                        }
                    }
                } else {
                    activateOffscreenFallback()
                    blitOffscreenRgba8(holder, wPx, hPx, density)
                }
            }

            ctrl.renderAction = { expectDirty -> renderFrame(expectDirty) }

            val fadeRunnable = object : Runnable {
                override fun run() {
                    val stillAnimating = FormCoreBridge.safeGizmoTickFade(currentEngineHandle, 16f)
                    renderFrame(false)
                    if (stillAnimating) {
                        surfaceViewRef.postDelayed(this, 16L)
                    }
                }
            }

            val longPressRunnable = Runnable {
                if (pointerCount == 1 && !currentEyedropper && !draggingGizmo && !movedPastSlop) {
                    val wPx = surfaceViewRef.width.coerceAtLeast(1)
                    val hPx = surfaceViewRef.height.coerceAtLeast(1)
                    val density = surfaceViewRef.resources.displayMetrics.density.coerceAtLeast(1f)
                    val hit = FormCoreBridge.safeGizmoPointerDown(
                        currentEngineHandle,
                        lastX / density,
                        lastY / density,
                        wPx / density,
                        hPx / density,
                        true,
                    )
                    if (hit >= 0) {
                        placeHighlightMode = true
                        draggingGizmo = true
                        surfaceViewRef.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                        renderFrame(true)
                    }
                }
            }

            fun cancelPendingTimers() {
                surfaceViewRef.removeCallbacks(longPressRunnable)
                surfaceViewRef.removeCallbacks(fadeRunnable)
                ctrl.cancelScheduledRender(surfaceViewRef)
            }

            fun startFadeLoopIfNeeded() {
                surfaceViewRef.removeCallbacks(fadeRunnable)
                surfaceViewRef.postDelayed(fadeRunnable, 16L)
            }

            fun pickAt(xPx: Float, yPx: Float) {
                val wPx = surfaceViewRef.width.coerceAtLeast(1)
                val hPx = surfaceViewRef.height.coerceAtLeast(1)
                val clampedX = xPx.toInt().coerceIn(0, wPx - 1)
                val clampedY = yPx.toInt().coerceIn(0, hPx - 1)
                val json = FormCoreBridge.safePickPixel(currentEngineHandle, clampedX, clampedY, wPx, hPx)
                    ?: return
                runCatching {
                    val obj = JSONObject(json)
                    if (obj.optBoolean("valid", false)) {
                        currentOnPixelPicked(
                            PickedPixelInfo(
                                hex = obj.optString("hex", "#808080"),
                                oklabLPct = obj.optDouble("oklabLPct", 0.0).toFloat(),
                                hDeg = obj.optDouble("hDeg", 0.0).toFloat(),
                                sPct = obj.optDouble("sPct", 0.0).toFloat(),
                                valid = true,
                            ),
                        )
                    }
                }
            }

            SurfaceView(context).also { surfaceViewRef = it }.apply {
                // Keep native Vulkan/GLES SurfaceView behind the transparent Compose overlay.
                setZOrderOnTop(false)
                tag = ctrl

                holder.addCallback(object : SurfaceHolder.Callback {
                    override fun surfaceCreated(holder: SurfaceHolder) {
                        val frame = holder.surfaceFrame
                        val w = frame.width()
                        val h = frame.height()
                        if (w > 0 && h > 0) {
                            tryAttachOrFallback(holder, w, h)
                            renderFrame(true)
                        }
                    }

                    override fun surfaceChanged(
                        holder: SurfaceHolder,
                        format: Int,
                        width: Int,
                        height: Int,
                    ) {
                        if (width <= 0 || height <= 0) return
                        if (!ctrl.surfaceAttached && !ctrl.useOffscreenFallback) {
                            tryAttachOrFallback(holder, width, height)
                        } else if (ctrl.surfaceAttached) {
                            FormCoreBridge.safeResizeSurface(currentEngineHandle, width, height)
                        }
                        renderFrame(true)
                    }

                    override fun surfaceDestroyed(holder: SurfaceHolder) {
                        cancelPendingTimers()
                        ctrl.surfaceAttached = false
                        ctrl.useOffscreenFallback = false
                        // Synchronous native wgpu::Surface drop before JNI returns to Android SurfaceFlinger.
                        FormCoreBridge.safeDetachSurface(currentEngineHandle)
                    }
                })

                setOnTouchListener { view, event ->
                    val density = view.resources.displayMetrics.density.coerceAtLeast(1f)
                    val wPx = view.width.coerceAtLeast(1)
                    val hPx = view.height.coerceAtLeast(1)

                    when (event.actionMasked) {
                        MotionEvent.ACTION_DOWN -> {
                            pointerCount = event.pointerCount
                            downX = event.x
                            downY = event.y
                            lastX = event.x
                            lastY = event.y
                            movedPastSlop = false
                            draggingGizmo = false
                            draggingCamera = false
                            placeHighlightMode = false
                            view.removeCallbacks(fadeRunnable)

                            if (currentEyedropper) {
                                view.removeCallbacks(longPressRunnable)
                                pickAt(event.x, event.y)
                            } else {
                                val hit = FormCoreBridge.safeGizmoPointerDown(
                                    currentEngineHandle,
                                    event.x / density,
                                    event.y / density,
                                    wPx / density,
                                    hPx / density,
                                    false,
                                )
                                if (hit >= 0) {
                                    draggingGizmo = true
                                    view.removeCallbacks(longPressRunnable)
                                    renderFrame(true)
                                } else {
                                    view.removeCallbacks(longPressRunnable)
                                    view.postDelayed(longPressRunnable, longPressTimeoutMs)
                                }
                            }
                        }

                        MotionEvent.ACTION_POINTER_DOWN -> {
                            pointerCount = event.pointerCount
                            view.removeCallbacks(longPressRunnable)
                            if (draggingGizmo) {
                                FormCoreBridge.safeGizmoPointerUp(currentEngineHandle)
                                draggingGizmo = false
                                placeHighlightMode = false
                                currentSyncNativeState()
                            }
                            if (event.pointerCount >= 2) {
                                val x0 = event.getX(0)
                                val y0 = event.getY(0)
                                val x1 = event.getX(1)
                                val y1 = event.getY(1)
                                lastCentroidX = (x0 + x1) * 0.5f
                                lastCentroidY = (y0 + y1) * 0.5f
                                lastSpan = hypot((x1 - x0).toDouble(), (y1 - y0).toDouble()).toFloat()
                            }
                            lastX = event.x
                            lastY = event.y
                        }

                        MotionEvent.ACTION_POINTER_UP -> {
                            val remaining = (event.pointerCount - 1).coerceAtLeast(0)
                            pointerCount = remaining
                            if (remaining >= 2) {
                                val indices = (0 until event.pointerCount).filter { it != event.actionIndex }
                                if (indices.size >= 2) {
                                    val x0 = event.getX(indices[0])
                                    val y0 = event.getY(indices[0])
                                    val x1 = event.getX(indices[1])
                                    val y1 = event.getY(indices[1])
                                    lastCentroidX = (x0 + x1) * 0.5f
                                    lastCentroidY = (y0 + y1) * 0.5f
                                    lastSpan = hypot((x1 - x0).toDouble(), (y1 - y0).toDouble()).toFloat()
                                }
                            } else if (remaining == 1) {
                                val nextIdx = if (event.actionIndex == 0) 1 else 0
                                if (nextIdx < event.pointerCount) {
                                    lastX = event.getX(nextIdx)
                                    lastY = event.getY(nextIdx)
                                    downX = lastX
                                    downY = lastY
                                }
                            }
                        }

                        MotionEvent.ACTION_MOVE -> {
                            if (currentEyedropper) {
                                pickAt(event.x, event.y)
                            } else if (draggingGizmo && event.pointerCount == 1) {
                                val moved = FormCoreBridge.safeGizmoPointerMove(
                                    currentEngineHandle,
                                    event.x / density,
                                    event.y / density,
                                    wPx / density,
                                    hPx / density,
                                    placeHighlightMode,
                                )
                                if (moved) {
                                    ctrl.scheduleRender(surfaceViewRef, true)
                                }
                            } else if (event.pointerCount >= 2) {
                                val x0 = event.getX(0)
                                val y0 = event.getY(0)
                                val x1 = event.getX(1)
                                val y1 = event.getY(1)
                                val cx = (x0 + x1) * 0.5f
                                val cy = (y0 + y1) * 0.5f
                                val span = hypot((x1 - x0).toDouble(), (y1 - y0).toDouble()).toFloat()
                                val spanDeltaDp = (span - lastSpan) / density
                                val dxDp = (cx - lastCentroidX) / density
                                val dyDp = (cy - lastCentroidY) / density
                                lastCentroidX = cx
                                lastCentroidY = cy
                                lastSpan = span

                                if (!currentCameraLocked) {
                                    var changed = false
                                    if (abs(spanDeltaDp) > 0.25f) {
                                        FormCoreBridge.safeZoomCamera(
                                            currentEngineHandle,
                                            -spanDeltaDp * 0.02f,
                                        )
                                        changed = true
                                    }
                                    if (abs(dxDp) > 0.1f || abs(dyDp) > 0.1f) {
                                        FormCoreBridge.safePanCamera(
                                            currentEngineHandle,
                                            -dxDp * 0.005f,
                                            dyDp * 0.005f,
                                        )
                                        changed = true
                                    }
                                    if (changed) {
                                        draggingCamera = true
                                        ctrl.scheduleRender(surfaceViewRef, true)
                                    }
                                }
                            } else {
                                val dxPx = event.x - lastX
                                val dyPx = event.y - lastY
                                lastX = event.x
                                lastY = event.y

                                if (!movedPastSlop &&
                                    hypot((event.x - downX).toDouble(), (event.y - downY).toDouble()) > touchSlop
                                ) {
                                    movedPastSlop = true
                                    view.removeCallbacks(longPressRunnable)
                                }

                                if (movedPastSlop && !currentCameraLocked) {
                                    val (deltaYawDeg, deltaPitchDeg) = computeOrbitDeltaDeg(
                                        dxPx = dxPx,
                                        dyPx = dyPx,
                                        density = density,
                                        flipH = currentFlipH,
                                    )
                                    FormCoreBridge.safeOrbitCamera(
                                        currentEngineHandle,
                                        deltaYawDeg,
                                        deltaPitchDeg,
                                    )
                                    draggingCamera = true
                                    ctrl.scheduleRender(surfaceViewRef, true)
                                }
                            }
                        }

                        MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                            view.removeCallbacks(longPressRunnable)
                            if (draggingGizmo) {
                                val changed = FormCoreBridge.safeGizmoPointerUp(currentEngineHandle)
                                draggingGizmo = false
                                placeHighlightMode = false
                                if (changed) {
                                    currentSyncNativeState()
                                }
                                renderFrame(true)
                                startFadeLoopIfNeeded()
                            } else if (draggingCamera) {
                                draggingCamera = false
                                currentSyncNativeState()
                            }
                            pointerCount = 0
                            if (event.actionMasked == MotionEvent.ACTION_UP) {
                                view.performClick()
                            }
                        }
                    }
                    true
                }
            }
        },
        update = { surfaceView ->
            val ctrl = surfaceView.tag as? ViewportRenderController ?: return@AndroidView
            if (stateRevision != ctrl.lastRenderedRevision) {
                ctrl.lastRenderedRevision = stateRevision
                ctrl.scheduleRender(surfaceView, true)
            }
        },
    )
}

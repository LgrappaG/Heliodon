package com.heliodon.app.jni

import android.view.Surface

object FormCoreBridge {
    val isNativeLoaded: Boolean = runCatching {
        System.loadLibrary("formcore_jni")
        true
    }.getOrElse { false }

    @JvmStatic
    external fun nativeCreate(): Long

    @JvmStatic
    external fun nativeDestroy(handle: Long)

    @JvmStatic
    external fun nativeAttachSurface(handle: Long, surface: Surface, width: Int, height: Int): Boolean

    @JvmStatic
    external fun nativeResizeSurface(handle: Long, width: Int, height: Int)

    @JvmStatic
    external fun nativeDetachSurface(handle: Long)

    @JvmStatic
    external fun nativeSetStateJson(handle: Long, stateJson: String): Boolean

    @JvmStatic
    external fun nativeExportStateJson(handle: Long): String?

    @JvmStatic
    external fun nativeOrbitCamera(handle: Long, deltaYawDeg: Float, deltaPitchDeg: Float)

    @JvmStatic
    external fun nativeZoomCamera(handle: Long, deltaDistance: Float)

    @JvmStatic
    external fun nativePanCamera(handle: Long, dx: Float, dy: Float)

    @JvmStatic
    external fun nativeOrbitKeyLight(handle: Long, deltaAzDeg: Float, deltaElDeg: Float)

    @JvmStatic
    external fun nativeGizmoPointerDown(
        handle: Long,
        xLogical: Float,
        yLogical: Float,
        viewW: Float,
        viewH: Float,
        placeHighlight: Boolean,
    ): Int

    @JvmStatic
    external fun nativeGizmoPointerMove(
        handle: Long,
        xLogical: Float,
        yLogical: Float,
        viewW: Float,
        viewH: Float,
        placeHighlight: Boolean,
    ): Boolean

    @JvmStatic
    external fun nativeGizmoPointerUp(handle: Long): Boolean

    @JvmStatic
    external fun nativeGizmoPlaceHighlight(
        handle: Long,
        xLogical: Float,
        yLogical: Float,
        viewW: Float,
        viewH: Float,
    ): Boolean

    @JvmStatic
    external fun nativeGizmoTickFade(handle: Long, dtMs: Float): Boolean

    @JvmStatic
    external fun nativeUndo(handle: Long): Boolean

    @JvmStatic
    external fun nativeRedo(handle: Long): Boolean

    @JvmStatic
    external fun nativeCameraSlotSave(handle: Long, slotIdx: Int): Boolean

    @JvmStatic
    external fun nativeCameraSlotRecall(handle: Long, slotIdx: Int): Boolean

    @JvmStatic
    external fun nativeRenderPngBytes(
        handle: Long,
        widthPx: Int,
        heightPx: Int,
        transparentBg: Boolean,
    ): ByteArray?

    @JvmStatic
    external fun nativeRenderToRgba8(
        handle: Long,
        width: Int,
        height: Int,
        dpr: Float,
    ): ByteArray?

    @JvmStatic
    external fun nativeGetBackendInfo(handle: Long): String?

    @JvmStatic
    external fun nativePickPixel(
        handle: Long,
        xPx: Int,
        yPx: Int,
        viewW: Int,
        viewH: Int,
    ): String?

    @JvmStatic
    external fun nativeRenderIfDirty(handle: Long, dpr: Float): Boolean

    @JvmStatic
    external fun nativeExportPresetJson(handle: Long, name: String): String?

    @JvmStatic
    external fun nativeImportPresetJson(handle: Long, presetJson: String): String?

    fun safeCreate(): Long = if (isNativeLoaded) nativeCreate() else 0L

    fun safeDestroy(handle: Long) {
        if (isNativeLoaded && handle != 0L) {
            nativeDestroy(handle)
        }
    }

    fun safeAttachSurface(handle: Long, surface: Surface, width: Int, height: Int): Boolean =
        if (isNativeLoaded && handle != 0L && width > 0 && height > 0) {
            nativeAttachSurface(handle, surface, width, height)
        } else {
            false
        }

    fun safeResizeSurface(handle: Long, width: Int, height: Int) {
        if (isNativeLoaded && handle != 0L && width > 0 && height > 0) {
            nativeResizeSurface(handle, width, height)
        }
    }

    fun safeDetachSurface(handle: Long) {
        if (isNativeLoaded && handle != 0L) {
            nativeDetachSurface(handle)
        }
    }

    fun safeSetStateJson(handle: Long, stateJson: String): Boolean =
        if (isNativeLoaded && handle != 0L) nativeSetStateJson(handle, stateJson) else false

    fun safeExportStateJson(handle: Long): String? =
        if (isNativeLoaded && handle != 0L) nativeExportStateJson(handle) else null

    fun safeOrbitCamera(handle: Long, deltaYawDeg: Float, deltaPitchDeg: Float) {
        if (isNativeLoaded && handle != 0L && deltaYawDeg.isFinite() && deltaPitchDeg.isFinite()) {
            nativeOrbitCamera(handle, deltaYawDeg, deltaPitchDeg)
        }
    }

    fun safeZoomCamera(handle: Long, deltaDistance: Float) {
        if (isNativeLoaded && handle != 0L && deltaDistance.isFinite()) {
            nativeZoomCamera(handle, deltaDistance)
        }
    }

    fun safePanCamera(handle: Long, dx: Float, dy: Float) {
        if (isNativeLoaded && handle != 0L && dx.isFinite() && dy.isFinite()) {
            nativePanCamera(handle, dx, dy)
        }
    }

    fun safeOrbitKeyLight(handle: Long, deltaAzDeg: Float, deltaElDeg: Float) {
        if (isNativeLoaded && handle != 0L && deltaAzDeg.isFinite() && deltaElDeg.isFinite()) {
            nativeOrbitKeyLight(handle, deltaAzDeg, deltaElDeg)
        }
    }

    fun safeRenderIfDirty(handle: Long, dpr: Float): Boolean =
        if (isNativeLoaded && handle != 0L) nativeRenderIfDirty(handle, dpr) else false

    fun safeRenderToRgba8(handle: Long, width: Int, height: Int, dpr: Float): ByteArray? =
        if (isNativeLoaded && handle != 0L && width > 0 && height > 0) {
            nativeRenderToRgba8(handle, width, height, dpr)
        } else {
            null
        }

    fun safeGetBackendInfo(handle: Long): String =
        if (isNativeLoaded && handle != 0L) {
            nativeGetBackendInfo(handle).orEmpty().ifBlank { "Init" }
        } else {
            "Preview Mode"
        }

    fun safeGizmoPointerDown(
        handle: Long,
        xLogical: Float,
        yLogical: Float,
        viewW: Float,
        viewH: Float,
        placeHighlight: Boolean,
    ): Int =
        if (isNativeLoaded && handle != 0L) {
            nativeGizmoPointerDown(handle, xLogical, yLogical, viewW, viewH, placeHighlight)
        } else {
            -1
        }

    fun safeGizmoPointerMove(
        handle: Long,
        xLogical: Float,
        yLogical: Float,
        viewW: Float,
        viewH: Float,
        placeHighlight: Boolean,
    ): Boolean =
        if (isNativeLoaded && handle != 0L) {
            nativeGizmoPointerMove(handle, xLogical, yLogical, viewW, viewH, placeHighlight)
        } else {
            false
        }

    fun safeGizmoPointerUp(handle: Long): Boolean =
        if (isNativeLoaded && handle != 0L) nativeGizmoPointerUp(handle) else false

    fun safeGizmoPlaceHighlight(
        handle: Long,
        xLogical: Float,
        yLogical: Float,
        viewW: Float,
        viewH: Float,
    ): Boolean =
        if (isNativeLoaded && handle != 0L) {
            nativeGizmoPlaceHighlight(handle, xLogical, yLogical, viewW, viewH)
        } else {
            false
        }

    fun safeGizmoTickFade(handle: Long, dtMs: Float): Boolean =
        if (isNativeLoaded && handle != 0L) nativeGizmoTickFade(handle, dtMs) else false

    fun safeUndo(handle: Long): Boolean =
        if (isNativeLoaded && handle != 0L) nativeUndo(handle) else false

    fun safeRedo(handle: Long): Boolean =
        if (isNativeLoaded && handle != 0L) nativeRedo(handle) else false

    fun safeCameraSlotSave(handle: Long, slotIdx: Int): Boolean =
        if (isNativeLoaded && handle != 0L) nativeCameraSlotSave(handle, slotIdx) else false

    fun safeCameraSlotRecall(handle: Long, slotIdx: Int): Boolean =
        if (isNativeLoaded && handle != 0L) nativeCameraSlotRecall(handle, slotIdx) else false

    fun safeRenderPngBytes(
        handle: Long,
        widthPx: Int,
        heightPx: Int,
        transparentBg: Boolean,
    ): ByteArray? =
        if (isNativeLoaded && handle != 0L) {
            nativeRenderPngBytes(handle, widthPx, heightPx, transparentBg)
        } else {
            null
        }

    fun safePickPixel(
        handle: Long,
        xPx: Int,
        yPx: Int,
        viewW: Int,
        viewH: Int,
    ): String? =
        if (isNativeLoaded && handle != 0L) nativePickPixel(handle, xPx, yPx, viewW, viewH) else null

    fun safeExportPresetJson(handle: Long, name: String): String? =
        if (isNativeLoaded && handle != 0L) nativeExportPresetJson(handle, name) else null

    fun safeImportPresetJson(handle: Long, presetJson: String): String? =
        if (isNativeLoaded && handle != 0L) nativeImportPresetJson(handle, presetJson) else null
}

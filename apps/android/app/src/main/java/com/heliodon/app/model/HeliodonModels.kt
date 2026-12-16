package com.heliodon.app.model

import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale
import java.util.UUID
import kotlin.math.ln
import kotlin.math.pow
import kotlin.math.roundToInt

data class ClassicLightingSpec(
    val id: String,
    val label: String,
    val azimuthDeg: Float,
    val elevationDeg: Float,
    val intensity: Float,
    val kelvin: Int,
)

data class BuiltinAssetSpec(
    val id: String,
    val label: String,
)

data class Euler3(
    val yaw: Float = 0f,
    val pitch: Float = 0f,
    val roll: Float = 0f,
) {
    fun toJson(): JSONObject = JSONObject()
        .put("yaw", yaw.toDouble())
        .put("pitch", pitch.toDouble())
        .put("roll", roll.toDouble())

    companion object {
        fun fromJson(obj: JSONObject?): Euler3 =
            if (obj == null) {
                Euler3()
            } else {
                Euler3(
                    yaw = obj.optDouble("yaw", 0.0).toFloat(),
                    pitch = obj.optDouble("pitch", 0.0).toFloat(),
                    roll = obj.optDouble("roll", 0.0).toFloat(),
                )
            }
    }
}

enum class LightKindId(val wireId: String, val label: String) {
    KEY("key", "KEY"),
    FILL("fill", "FILL"),
    RIM("rim", "RIM"),
    AREA("area", "AREA"),
    POINT("point", "POINT"),
    ;

    companion object {
        fun fromWireId(id: String): LightKindId =
            entries.firstOrNull { it.wireId.equals(id, ignoreCase = true) } ?: KEY
    }
}

enum class LightColorModeId(val wireId: String, val label: String) {
    KELVIN("kelvin", "Kelvin"),
    RGB("rgb", "RGB"),
    ;

    companion object {
        fun fromWireId(id: String): LightColorModeId =
            entries.firstOrNull { it.wireId.equals(id, ignoreCase = true) } ?: KELVIN
    }
}

enum class HdriSourceId(val wireId: String, val label: String) {
    SOFTBOX_DOME("softbox_dome", "Softbox Dome"),
    NORTH_LIGHT("north_light", "North Light"),
    WARM_RIM("warm_rim", "Warm Rim"),
    GOLDEN_SKY("golden_sky", "Golden Sky"),
    CUSTOM("custom", "Custom"),
    ;

    companion object {
        val BUILTIN_HDRIS: List<HdriSourceId> = listOf(
            SOFTBOX_DOME,
            NORTH_LIGHT,
            WARM_RIM,
            GOLDEN_SKY,
        )

        fun fromWireId(id: String): HdriSourceId =
            entries.firstOrNull { it.wireId.equals(id, ignoreCase = true) } ?: NORTH_LIGHT
    }
}

data class LightEntry(
    val id: String = "key_1",
    val kind: LightKindId = LightKindId.KEY,
    val azimuthDeg: Float = 45f,
    val elevationDeg: Float = 42f,
    val distance: Float = 2.5f,
    val intensity: Float = 2.8f,
    val kelvin: Int = 5200,
    val colorMode: LightColorModeId = LightColorModeId.KELVIN,
    val tintRgb: Triple<Float, Float, Float> = Triple(1f, 1f, 1f),
    val areaSize: Pair<Float, Float> = Pair(1.2f, 1.2f),
    val enabled: Boolean = true,
    val muted: Boolean = false,
    val solo: Boolean = false,
    val castsShadow: Boolean = true,
) {
    fun toJson(): JSONObject = JSONObject()
        .put("id", id.ifBlank { "light_1" })
        .put("kind", kind.wireId)
        .put("azimuth_deg", wrapAzimuthDeg(azimuthDeg).toDouble())
        .put("elevation_deg", elevationDeg.coerceIn(-90f, 90f).toDouble())
        .put("distance", distance.coerceIn(0.15f, 50f).toDouble())
        .put("intensity", intensity.coerceIn(0f, 20f).toDouble())
        .put("kelvin", kelvin.coerceIn(1800, 12000))
        .put("color_mode", colorMode.wireId)
        .put(
            "tint_rgb",
            JSONArray(
                listOf(
                    tintRgb.first.coerceIn(0f, 1f).toDouble(),
                    tintRgb.second.coerceIn(0f, 1f).toDouble(),
                    tintRgb.third.coerceIn(0f, 1f).toDouble(),
                ),
            ),
        )
        .put(
            "area_size",
            JSONArray(
                listOf(
                    areaSize.first.coerceIn(0.05f, 20f).toDouble(),
                    areaSize.second.coerceIn(0.05f, 20f).toDouble(),
                ),
            ),
        )
        .put("enabled", enabled)
        .put("muted", muted)
        .put("solo", solo)
        .put("casts_shadow", castsShadow)

    companion object {
        fun fromJson(obj: JSONObject, fallbackId: String = "key_1"): LightEntry {
            val tintArr = obj.optJSONArray("tint_rgb")
            val tint = if (tintArr != null && tintArr.length() >= 3) {
                Triple(
                    tintArr.optDouble(0, 1.0).toFloat().coerceIn(0f, 1f),
                    tintArr.optDouble(1, 1.0).toFloat().coerceIn(0f, 1f),
                    tintArr.optDouble(2, 1.0).toFloat().coerceIn(0f, 1f),
                )
            } else {
                Triple(1f, 1f, 1f)
            }
            val areaArr = obj.optJSONArray("area_size")
            val area = if (areaArr != null && areaArr.length() >= 2) {
                Pair(
                    areaArr.optDouble(0, 1.2).toFloat().coerceIn(0.05f, 20f),
                    areaArr.optDouble(1, 1.2).toFloat().coerceIn(0.05f, 20f),
                )
            } else {
                Pair(1.2f, 1.2f)
            }
            return LightEntry(
                id = obj.optString("id", fallbackId).ifBlank { fallbackId },
                kind = LightKindId.fromWireId(obj.optString("kind", "key")),
                azimuthDeg = obj.optDouble("azimuth_deg", 45.0).toFloat(),
                elevationDeg = obj.optDouble("elevation_deg", 42.0).toFloat().coerceIn(-90f, 90f),
                distance = obj.optDouble("distance", 2.5).toFloat().coerceIn(0.15f, 50f),
                intensity = obj.optDouble("intensity", 2.8).toFloat().coerceIn(0f, 20f),
                kelvin = obj.optInt("kelvin", 5200).coerceIn(1800, 12000),
                colorMode = LightColorModeId.fromWireId(obj.optString("color_mode", "kelvin")),
                tintRgb = tint,
                areaSize = area,
                enabled = obj.optBoolean("enabled", true),
                muted = obj.optBoolean("muted", false),
                solo = obj.optBoolean("solo", false),
                castsShadow = obj.optBoolean("casts_shadow", true),
            )
        }
    }
}

val BUILTIN_HEAD_MODELS: List<BuiltinAssetSpec> = listOf(
    BuiltinAssetSpec("model1", "Model 01 · Sculpted Head"),
    BuiltinAssetSpec("model2", "Model 02 · Planar Bust Detail"),
    BuiltinAssetSpec("model3", "Model 03 · Planar Bust Basic"),
    BuiltinAssetSpec("model4", "Model 04 · Portrait Bust"),
    BuiltinAssetSpec("model5", "Model 05 · Sculpted Head B"),
)

val PRIMITIVE_MODELS: List<BuiltinAssetSpec> = listOf(
    BuiltinAssetSpec("proc_sphere", "Sphere"),
    BuiltinAssetSpec("proc_box", "Cube"),
    BuiltinAssetSpec("proc_cylinder", "Cylinder"),
    BuiltinAssetSpec("proc_cone", "Cone"),
    BuiltinAssetSpec("proc_torus", "Torus"),
    BuiltinAssetSpec("proc_cluster", "Study Cluster"),
)

val LEGACY_ASSET_LABELS: Map<String, String> = mapOf(
    "proc_planar_head" to "Planar Head",
    "proc_bust_proxy" to "Bust",
    "asaro_head" to "Asaro Head",
)

val BUILTIN_ASSETS: List<BuiltinAssetSpec> = BUILTIN_HEAD_MODELS + PRIMITIVE_MODELS

fun resolveAssetLabel(assetId: String): String =
    BUILTIN_ASSETS.firstOrNull { it.id == assetId }?.label
        ?: LEGACY_ASSET_LABELS[assetId]
        ?: assetId

val CLASSIC_LIGHTING_PRESETS: List<ClassicLightingSpec> = listOf(
    ClassicLightingSpec("classic_rembrandt", "Rembrandt", 45f, 42f, 2.8f, 5200),
    ClassicLightingSpec("classic_loop", "Loop", 32f, 28f, 2.6f, 5500),
    ClassicLightingSpec("classic_split", "Split", 88f, 8f, 3.0f, 4800),
    ClassicLightingSpec("classic_butterfly", "Butterfly", 0f, 50f, 2.7f, 5500),
    ClassicLightingSpec("classic_rim_drama", "Rim Drama", -140f, 26f, 3.4f, 6400),
)

val CLAY_ALBEDO_SWATCHES: List<String> = listOf(
    "#C4B9AD",
    "#D8C5B4",
    "#9FA3AB",
    "#B88B72",
    "#DFDFDA",
)

val FOCAL_LENGTH_OPTIONS: List<Int> = listOf(24, 35, 50, 85, 135)

enum class MaterialPresetId(
    val wireId: String,
    val label: String,
    val swatchHex: String,
    val roughness: Float,
    val metallic: Float,
    val sss: Float,
    val fresnel: Float,
) {
    MATTE_CLAY("matte_clay", "Matte Clay", "#9CA3AF", 0.88f, 0f, 0f, 0f),
    SKIN_SSS("skin_sss", "Skin SSS", "#D69E7E", 0.44f, 0f, 0.85f, 0.18f),
    METALLIC("metallic", "Metallic", "#B8C2CE", 0.24f, 0.92f, 0f, 0.12f),
    FRESNEL("fresnel", "Fresnel", "#3A748A", 0.50f, 0f, 0f, 0.90f),
    CUSTOM("custom", "Custom", "#7C9885", 0.55f, 0f, 0f, 0.15f),
    ;

    companion object {
        fun fromWireId(id: String): MaterialPresetId =
            entries.firstOrNull { it.wireId == id } ?: MATTE_CLAY
    }
}

enum class ValueModeId(val wireId: String, val label: String) {
    OFF("off", "Color"),
    REC709("rec709", "Rec709"),
    OKLAB("oklab", "OKLab"),
    NOTAN_2T("notan_2t", "2T"),
    NOTAN_3T("notan_3t", "3T"),
    NOTAN_5T("notan_5t", "5T"),
    SILHOUETTE("silhouette", "Silh"),
    ;

    companion object {
        fun fromWireId(id: String): ValueModeId =
            entries.firstOrNull { it.wireId == id } ?: OFF
    }
}

data class PickedPixelInfo(
    val hex: String,
    val oklabLPct: Float,
    val hDeg: Float,
    val sPct: Float,
    val valid: Boolean,
)

fun wrapAzimuthDeg(deg: Float): Float {
    if (!deg.isFinite()) return 0f
    val shifted = (((deg + 180f) % 360f) + 360f) % 360f - 180f
    return (shifted * 100f).roundToInt() / 100f
}

fun srgbChannelToLinear(c: Float): Float {
    val clamped = c.coerceIn(0f, 1f)
    return if (clamped <= 0.04045f) {
        clamped / 12.92f
    } else {
        ((clamped + 0.055f) / 1.055f).toDouble().pow(2.4).toFloat()
    }
}

fun linearChannelToSrgb(c: Float): Float {
    val clamped = c.coerceIn(0f, 1f)
    return if (clamped <= 0.0031308f) {
        clamped * 12.92f
    } else {
        (1.055 * clamped.toDouble().pow(1.0 / 2.4) - 0.055).toFloat()
    }
}

fun hexToLinearRgb(hex: String): Triple<Float, Float, Float> {
    val clean = hex.removePrefix("#").trim()
    if (!Regex("^[0-9a-fA-F]{6}$").matches(clean)) {
        return Triple(1f, 1f, 1f)
    }
    val r = clean.substring(0, 2).toInt(16) / 255f
    val g = clean.substring(2, 4).toInt(16) / 255f
    val b = clean.substring(4, 6).toInt(16) / 255f
    return Triple(srgbChannelToLinear(r), srgbChannelToLinear(g), srgbChannelToLinear(b))
}

fun linearRgbToHex(rgb: Triple<Float, Float, Float>): String {
    val r = (linearChannelToSrgb(rgb.first) * 255f).roundToInt().coerceIn(0, 255)
    val g = (linearChannelToSrgb(rgb.second) * 255f).roundToInt().coerceIn(0, 255)
    val b = (linearChannelToSrgb(rgb.third) * 255f).roundToInt().coerceIn(0, 255)
    return String.format(Locale.US, "#%02X%02X%02X", r, g, b)
}

fun kelvinToSrgbHex(kelvin: Int): String {
    val k = kelvin.coerceIn(1800, 12000) / 100.0
    val r: Double
    val g: Double
    val b: Double
    if (k <= 66.0) {
        r = 255.0
        g = (99.4708 * ln(k) - 161.1195).coerceIn(0.0, 255.0)
        b = if (k <= 19.0) {
            0.0
        } else {
            (138.5177 * ln(k - 10.0) - 305.0448).coerceIn(0.0, 255.0)
        }
    } else {
        r = (329.6987 * (k - 60.0).pow(-0.1332)).coerceIn(0.0, 255.0)
        g = (288.1221 * (k - 60.0).pow(-0.0755)).coerceIn(0.0, 255.0)
        b = 255.0
    }
    return String.format(
        Locale.US,
        "#%02X%02X%02X",
        r.roundToInt().coerceIn(0, 255),
        g.roundToInt().coerceIn(0, 255),
        b.roundToInt().coerceIn(0, 255),
    )
}

fun resolveLightDisplayHex(light: LightEntry): String =
    if (light.colorMode == LightColorModeId.RGB) {
        linearRgbToHex(light.tintRgb)
    } else {
        kelvinToSrgbHex(light.kelvin)
    }

fun friendlyLightName(light: LightEntry, index: Int): String = when (light.kind) {
    LightKindId.KEY -> "Key Light"
    LightKindId.FILL -> "Fill Bounce"
    LightKindId.RIM -> "Rim Edge"
    LightKindId.AREA -> "Strip Area"
    LightKindId.POINT -> "Point ${index + 1}"
}

private fun sanitizeHex6(hex: String, fallback: String): String {
    val clean = hex.trim()
    return if (Regex("^#[0-9A-Fa-f]{6}$").matches(clean)) clean.uppercase(Locale.US) else fallback
}

private fun normalizeFocalLength(mm: Int): Int =
    if (mm in FOCAL_LENGTH_OPTIONS) mm else 85

data class HeliodonState(
    val schemaVersion: Int = 1,
    val uiMode: String = "simple",
    val theme: String = "dark_studio",
    val calibratedGrayBackdrop: Boolean = false,
    val calibratedGrayFrame: Boolean = false,
    val gizmosVisible: Boolean = true,
    val gizmosAutoHide: Boolean = false,
    val assetId: String = "proc_sphere",
    val turntableDeg: Euler3 = Euler3(),
    val headPoseDeg: Euler3 = Euler3(),
    val groundPlaneEnabled: Boolean = false,
    val cameraYawDeg: Float = 0f,
    val cameraPitchDeg: Float = 0f,
    val cameraDistance: Float = 5.2f,
    val cameraTargetX: Float = 0f,
    val cameraTargetY: Float = 0f,
    val cameraTargetZ: Float = 0f,
    val projection: String = "perspective",
    val focalLengthMm: Int = 85,
    val cameraLocked: Boolean = false,
    val flipH: Boolean = false,
    val savedSlots: List<Boolean> = listOf(false, false, false),
    val cameraSlotsJson: List<String?> = listOf(null, null, null),
    val exposureEv: Float = 0f,
    val activePresetId: String? = "classic_rembrandt",
    val hdriSource: HdriSourceId = HdriSourceId.NORTH_LIGHT,
    val hdriRotationDeg: Float = 0f,
    val hdriIntensity: Float = 0.35f,
    val lights: List<LightEntry> = listOf(LightEntry()),
    val hemisphereEnabled: Boolean = false,
    val hemiSkyHex: String = "#85ADFF",
    val hemiGroundHex: String = "#4A3A2E",
    val hemiIntensity: Float = 0.45f,
    val shadowBlockerEnabled: Boolean = false,
    val blockerAzimuthDeg: Float = 25f,
    val blockerElevationDeg: Float = 65f,
    val blockerSize: Float = 0.85f,
    val materialPreset: MaterialPresetId = MaterialPresetId.MATTE_CLAY,
    val albedoHex: String = "#C4B9AD",
    val roughness: Float = 0.88f,
    val metallic: Float = 0f,
    val sssWeight: Float = 0f,
    val fresnelRimWeight: Float = 0f,
    val planarShading: Boolean = false,
    val sssScatterHex: String = "#FF3B1F",
    val tonemap: String = "agx",
    val valueMode: ValueModeId = ValueModeId.OFF,
    val notanThresholdBias: Float = 0f,
    val terminatorEnabled: Boolean = false,
    val terminatorColorHex: String = "#3A748A",
    val squintEnabled: Boolean = false,
    val squintAmount: Float = 0.65f,
) {
    // Convenience aliases for key light access
    val keyAzimuthDeg: Float get() = keyLight().azimuthDeg
    val keyElevationDeg: Float get() = keyLight().elevationDeg
    val keyIntensity: Float get() = keyLight().intensity
    val keyKelvin: Int get() = keyLight().kelvin
    val keyColorMode: String get() = keyLight().colorMode.wireId
    val keyTintRgb: Triple<Float, Float, Float> get() = keyLight().tintRgb

    fun keyLight(): LightEntry = lights.firstOrNull() ?: LightEntry()

    fun updateLight(lightId: String, transform: (LightEntry) -> LightEntry): HeliodonState {
        val currentLights = lights.ifEmpty { listOf(LightEntry()) }
        var changed = false
        val nextLights = currentLights.map { l ->
            if (l.id == lightId) {
                changed = true
                transform(l)
            } else {
                l
            }
        }
        return if (changed) {
            copy(activePresetId = null, lights = nextLights)
        } else {
            this
        }
    }

    fun addLight(): Pair<HeliodonState, String?> {
        val currentLights = lights.ifEmpty { listOf(LightEntry()) }
        if (currentLights.size >= 4) return Pair(this, null)
        val nextIdx = currentLights.size
        val kind = when (nextIdx) {
            1 -> LightKindId.FILL
            2 -> LightKindId.RIM
            else -> LightKindId.AREA
        }
        val newId = "${kind.wireId}_${System.currentTimeMillis() % 10000}"
        val nextLight = LightEntry(
            id = newId,
            kind = kind,
            azimuthDeg = when (kind) {
                LightKindId.RIM -> -140f
                LightKindId.FILL -> -55f
                else -> 110f
            },
            elevationDeg = if (kind == LightKindId.RIM) 28f else 18f,
            distance = 2.5f,
            intensity = if (kind == LightKindId.RIM) 1.7f else 0.7f,
            kelvin = if (kind == LightKindId.RIM) 6500 else 5600,
            colorMode = LightColorModeId.KELVIN,
            tintRgb = Triple(1f, 1f, 1f),
            areaSize = Pair(1.2f, 1.2f),
            enabled = true,
            muted = false,
            solo = false,
            castsShadow = false,
        )
        return Pair(copy(lights = currentLights + nextLight), newId)
    }

    fun removeLight(lightId: String): HeliodonState {
        if (lights.size <= 1) return this
        val filtered = lights.filterNot { it.id == lightId }
        if (filtered.isEmpty() || filtered.size == lights.size) return this
        return copy(lights = filtered)
    }

    fun toggleLightSolo(lightId: String): HeliodonState {
        val target = lights.firstOrNull { it.id == lightId } ?: return this
        val nextSolo = !target.solo
        return copy(
            lights = lights.map { l -> l.copy(solo = nextSolo && l.id == lightId) },
        )
    }

    fun applyClassicPreset(presetId: String): HeliodonState {
        val spec = CLASSIC_LIGHTING_PRESETS.firstOrNull { it.id == presetId } ?: return this
        val currentLights = lights.ifEmpty { listOf(LightEntry()) }
        val nextLights = currentLights.mapIndexed { index, light ->
            if (index == 0) {
                light.copy(
                    kind = LightKindId.KEY,
                    azimuthDeg = spec.azimuthDeg,
                    elevationDeg = spec.elevationDeg,
                    intensity = spec.intensity,
                    kelvin = spec.kelvin,
                    colorMode = LightColorModeId.KELVIN,
                    tintRgb = Triple(1f, 1f, 1f),
                    enabled = true,
                    muted = false,
                )
            } else {
                light
            }
        }
        return copy(
            activePresetId = spec.id,
            lights = nextLights,
        )
    }

    fun selectMaterialPreset(preset: MaterialPresetId): HeliodonState =
        copy(
            materialPreset = preset,
            roughness = preset.roughness,
            metallic = preset.metallic,
            sssWeight = preset.sss,
            fresnelRimWeight = preset.fresnel,
        )

    fun toStateJson(): String {
        val eulerZero = Euler3().toJson()
        val rig = JSONObject()
            .put("head", headPoseDeg.toJson())
            .put("neck", eulerZero)
            .put("eye_l", eulerZero)
            .put("eye_r", eulerZero)
            .put("shoulder_l", eulerZero)
            .put("shoulder_r", eulerZero)

        val safeLights = lights.ifEmpty { listOf(LightEntry()) }.take(4)
        val lightsArr = JSONArray().apply {
            safeLights.forEach { put(it.toJson()) }
        }

        val slotsArr = JSONArray().apply {
            for (i in 0 until 3) {
                val raw = cameraSlotsJson.getOrNull(i)
                val parsed = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                if (parsed != null) {
                    put(parsed)
                } else {
                    put(JSONObject.NULL)
                }
            }
        }

        val safeProjection = if (projection == "ortho") "ortho" else "perspective"
        val safeFocal = normalizeFocalLength(focalLengthMm)
        val safeTonemap = if (tonemap == "neutral") "neutral" else "agx"

        val root = JSONObject()
            .put("schema_version", schemaVersion)
            .put(
                "sync_meta",
                JSONObject()
                    .put("session_id", "00000000-0000-4000-8000-000000000003")
                    .put("revision", 1)
                    .put("updated_at_ms", System.currentTimeMillis())
                    .put("source_app", "android")
                    .put("live_sync_enabled", false),
            )
            .put(
                "ui",
                JSONObject()
                    .put("mode", if (uiMode == "advanced") "advanced" else "simple")
                    .put("theme", if (theme == "editorial_light") "editorial_light" else "dark_studio")
                    .put("calibrated_gray_backdrop", calibratedGrayBackdrop)
                    .put("calibrated_gray_frame", calibratedGrayFrame)
                    .put("gizmos_visible", gizmosVisible)
                    .put("gizmos_auto_hide", gizmosAutoHide),
            )
            .put(
                "asset",
                JSONObject()
                    .put("asset_id", assetId.ifBlank { "proc_sphere" })
                    .put(
                        "turntable_deg",
                        Euler3(
                            yaw = turntableDeg.yaw.coerceIn(-180f, 180f),
                            pitch = turntableDeg.pitch.coerceIn(-90f, 90f),
                            roll = turntableDeg.roll.coerceIn(-180f, 180f),
                        ).toJson(),
                    )
                    .put("rig_pose_deg", rig)
                    .put("ground_plane_enabled", groundPlaneEnabled),
            )
            .put(
                "camera",
                JSONObject()
                    .put("yaw_deg", cameraYawDeg.toDouble())
                    .put("pitch_deg", cameraPitchDeg.coerceIn(-89f, 89f).toDouble())
                    .put("distance", cameraDistance.coerceIn(0.15f, 50f).toDouble())
                    .put(
                        "target",
                        JSONArray(
                            listOf(
                                cameraTargetX.toDouble(),
                                cameraTargetY.toDouble(),
                                cameraTargetZ.toDouble(),
                            ),
                        ),
                    )
                    .put("projection", safeProjection)
                    .put("focal_length_mm", safeFocal)
                    .put("locked", cameraLocked)
                    .put("flip_h", flipH)
                    .put("slots", slotsArr),
            )
            .put(
                "lighting",
                JSONObject()
                    .put("exposure_ev", exposureEv.coerceIn(-6f, 6f).toDouble())
                    .put("active_preset_id", activePresetId ?: JSONObject.NULL)
                    .put(
                        "hdri",
                        JSONObject()
                            .put("source", hdriSource.wireId)
                            .put("custom_path", JSONObject.NULL)
                            .put("rotation_deg", hdriRotationDeg.coerceIn(0f, 360f).toDouble())
                            .put("intensity", hdriIntensity.coerceIn(0f, 5f).toDouble()),
                    )
                    .put("lights", lightsArr)
                    .put(
                        "hemisphere",
                        JSONObject()
                            .put("enabled", hemisphereEnabled)
                            .put("sky_hex", sanitizeHex6(hemiSkyHex, "#85ADFF"))
                            .put("ground_hex", sanitizeHex6(hemiGroundHex, "#4A3A2E"))
                            .put("intensity", hemiIntensity.coerceIn(0f, 3f).toDouble()),
                    )
                    .put(
                        "shadow_blocker",
                        JSONObject()
                            .put("enabled", shadowBlockerEnabled)
                            .put("azimuth_deg", wrapAzimuthDeg(blockerAzimuthDeg).toDouble())
                            .put("elevation_deg", blockerElevationDeg.coerceIn(-90f, 90f).toDouble())
                            .put("size", blockerSize.coerceIn(0.1f, 3f).toDouble()),
                    ),
            )
            .put(
                "material",
                JSONObject()
                    .put("preset", materialPreset.wireId)
                    .put("albedo_srgb", sanitizeHex6(albedoHex, "#C4B9AD"))
                    .put("roughness", roughness.coerceIn(0.04f, 1f).toDouble())
                    .put("metallic", metallic.coerceIn(0f, 1f).toDouble())
                    .put("sss_weight", sssWeight.coerceIn(0f, 1f).toDouble())
                    .put("fresnel_rim_weight", fresnelRimWeight.coerceIn(0f, 1f).toDouble())
                    .put("planar_shading", planarShading)
                    .put("sss_scatter_hex", sanitizeHex6(sssScatterHex, "#FF3B1F")),
            )
            .put(
                "value_study",
                JSONObject()
                    .put("tonemap", safeTonemap)
                    .put("value_mode", valueMode.wireId)
                    .put("notan_threshold_bias", notanThresholdBias.coerceIn(-0.5f, 0.5f).toDouble())
                    .put("terminator_enabled", terminatorEnabled)
                    .put("terminator_color_hex", sanitizeHex6(terminatorColorHex, "#3A748A"))
                    .put("squint_enabled", squintEnabled)
                    .put("squint_amount", squintAmount.coerceIn(0f, 1f).toDouble()),
            )
            .put(
                "canvas_sample",
                JSONObject()
                    .put("active", false)
                    .put("auto_apply", true)
                    .put("key_hex", "#E6DFD5")
                    .put("mid_hex", "#8A8279")
                    .put("shadow_hex", "#2B2C33")
                    .put("estimated_kelvin", 5500),
            )
        return root.toString(2)
    }

    fun toPresetJson(name: String): String {
        val stateJson = JSONObject(toStateJson())
        val now = System.currentTimeMillis()
        val preset = JSONObject()
            .put("schema_version", 1)
            .put("id", UUID.randomUUID().toString())
            .put("name", name.ifBlank { "Mobile Study" }.take(64))
            .put("category", "custom")
            .put("builtin", false)
            .put("created_at_ms", now)
            .put("updated_at_ms", now)
            .put("source_app", "android")
            .put("asset_id", assetId)
            .put("lighting", stateJson.getJSONObject("lighting"))
            .put("material", stateJson.getJSONObject("material"))
            .put("camera", stateJson.getJSONObject("camera"))
            .put("value_study", stateJson.getJSONObject("value_study"))
        return preset.toString(2)
    }

    fun applyPresetJson(json: String): HeliodonState {
        val rawObj = JSONObject(json)
        val obj = if (rawObj.has("presets") && rawObj.optJSONArray("presets")?.length() ?: 0 > 0) {
            rawObj.getJSONArray("presets").getJSONObject(0)
        } else {
            rawObj
        }
        val lighting = obj.optJSONObject("lighting")
        val hdri = lighting?.optJSONObject("hdri")
        val lightsArr = lighting?.optJSONArray("lights")
        val parsedLights = parseLightsArray(lightsArr, lights)
        val hemi = lighting?.optJSONObject("hemisphere")
        val blocker = lighting?.optJSONObject("shadow_blocker")
        val material = obj.optJSONObject("material")
        val camera = obj.optJSONObject("camera")
        val targetArr = camera?.optJSONArray("target")
        val slotsPair = parseCameraSlots(camera?.optJSONArray("slots"), savedSlots, cameraSlotsJson)
        val vs = obj.optJSONObject("value_study")

        return copy(
            assetId = obj.optString("asset_id", assetId).ifBlank { assetId },
            exposureEv = lighting?.optDouble("exposure_ev", exposureEv.toDouble())?.toFloat()?.coerceIn(-6f, 6f) ?: exposureEv,
            activePresetId = lighting?.optString("active_preset_id")?.takeIf { it.isNotEmpty() && it != "null" },
            hdriSource = hdri?.optString("source")?.let { HdriSourceId.fromWireId(it) } ?: hdriSource,
            hdriRotationDeg = hdri?.optDouble("rotation_deg", hdriRotationDeg.toDouble())?.toFloat()?.coerceIn(0f, 360f) ?: hdriRotationDeg,
            hdriIntensity = hdri?.optDouble("intensity", hdriIntensity.toDouble())?.toFloat()?.coerceIn(0f, 5f) ?: hdriIntensity,
            lights = parsedLights,
            hemisphereEnabled = hemi?.optBoolean("enabled", hemisphereEnabled) ?: hemisphereEnabled,
            hemiSkyHex = hemi?.optString("sky_hex", hemiSkyHex)?.let { sanitizeHex6(it, hemiSkyHex) } ?: hemiSkyHex,
            hemiGroundHex = hemi?.optString("ground_hex", hemiGroundHex)?.let { sanitizeHex6(it, hemiGroundHex) } ?: hemiGroundHex,
            hemiIntensity = hemi?.optDouble("intensity", hemiIntensity.toDouble())?.toFloat()?.coerceIn(0f, 3f) ?: hemiIntensity,
            shadowBlockerEnabled = blocker?.optBoolean("enabled", shadowBlockerEnabled) ?: shadowBlockerEnabled,
            blockerAzimuthDeg = blocker?.optDouble("azimuth_deg", blockerAzimuthDeg.toDouble())?.toFloat() ?: blockerAzimuthDeg,
            blockerElevationDeg = blocker?.optDouble("elevation_deg", blockerElevationDeg.toDouble())?.toFloat()?.coerceIn(-90f, 90f) ?: blockerElevationDeg,
            blockerSize = blocker?.optDouble("size", blockerSize.toDouble())?.toFloat()?.coerceIn(0.1f, 3f) ?: blockerSize,
            materialPreset = material?.optString("preset")?.let { MaterialPresetId.fromWireId(it) } ?: materialPreset,
            albedoHex = material?.optString("albedo_srgb", albedoHex)?.let { sanitizeHex6(it, albedoHex) } ?: albedoHex,
            roughness = material?.optDouble("roughness", roughness.toDouble())?.toFloat()?.coerceIn(0.04f, 1f) ?: roughness,
            metallic = material?.optDouble("metallic", metallic.toDouble())?.toFloat()?.coerceIn(0f, 1f) ?: metallic,
            sssWeight = material?.optDouble("sss_weight", sssWeight.toDouble())?.toFloat()?.coerceIn(0f, 1f) ?: sssWeight,
            fresnelRimWeight = material?.optDouble("fresnel_rim_weight", fresnelRimWeight.toDouble())?.toFloat()?.coerceIn(0f, 1f) ?: fresnelRimWeight,
            planarShading = material?.optBoolean("planar_shading", planarShading) ?: planarShading,
            sssScatterHex = material?.optString("sss_scatter_hex", sssScatterHex)?.let { sanitizeHex6(it, sssScatterHex) } ?: sssScatterHex,
            cameraYawDeg = camera?.optDouble("yaw_deg", cameraYawDeg.toDouble())?.toFloat() ?: cameraYawDeg,
            cameraPitchDeg = camera?.optDouble("pitch_deg", cameraPitchDeg.toDouble())?.toFloat()?.coerceIn(-89f, 89f) ?: cameraPitchDeg,
            cameraDistance = camera?.optDouble("distance", cameraDistance.toDouble())?.toFloat()?.coerceIn(0.15f, 50f) ?: cameraDistance,
            cameraTargetX = targetArr?.optDouble(0, cameraTargetX.toDouble())?.toFloat() ?: cameraTargetX,
            cameraTargetY = targetArr?.optDouble(1, cameraTargetY.toDouble())?.toFloat() ?: cameraTargetY,
            cameraTargetZ = targetArr?.optDouble(2, cameraTargetZ.toDouble())?.toFloat() ?: cameraTargetZ,
            projection = camera?.optString("projection", projection)?.takeIf { it == "perspective" || it == "ortho" } ?: projection,
            focalLengthMm = camera?.optInt("focal_length_mm", focalLengthMm)?.let { normalizeFocalLength(it) } ?: focalLengthMm,
            cameraLocked = camera?.optBoolean("locked", cameraLocked) ?: cameraLocked,
            flipH = camera?.optBoolean("flip_h", flipH) ?: flipH,
            savedSlots = slotsPair.first,
            cameraSlotsJson = slotsPair.second,
            tonemap = vs?.optString("tonemap", tonemap)?.takeIf { it == "agx" || it == "neutral" } ?: tonemap,
            valueMode = vs?.optString("value_mode")?.let { ValueModeId.fromWireId(it) } ?: valueMode,
            notanThresholdBias = vs?.optDouble("notan_threshold_bias", notanThresholdBias.toDouble())?.toFloat()?.coerceIn(-0.5f, 0.5f) ?: notanThresholdBias,
            terminatorEnabled = vs?.optBoolean("terminator_enabled", terminatorEnabled) ?: terminatorEnabled,
            terminatorColorHex = vs?.optString("terminator_color_hex", terminatorColorHex)?.let { sanitizeHex6(it, terminatorColorHex) } ?: terminatorColorHex,
            squintEnabled = vs?.optBoolean("squint_enabled", squintEnabled) ?: squintEnabled,
            squintAmount = vs?.optDouble("squint_amount", squintAmount.toDouble())?.toFloat()?.coerceIn(0f, 1f) ?: squintAmount,
        )
    }

    companion object {
        private fun parseLightsArray(
            arr: JSONArray?,
            fallback: List<LightEntry> = listOf(LightEntry()),
        ): List<LightEntry> {
            if (arr == null || arr.length() == 0) return fallback
            val out = mutableListOf<LightEntry>()
            for (i in 0 until minOf(4, arr.length())) {
                val item = arr.optJSONObject(i) ?: continue
                out += LightEntry.fromJson(item, fallbackId = "light_${i + 1}")
            }
            return out.ifEmpty { fallback }
        }

        private fun parseCameraSlots(
            arr: JSONArray?,
            fallbackFlags: List<Boolean> = listOf(false, false, false),
            fallbackPayloads: List<String?> = listOf(null, null, null),
        ): Pair<List<Boolean>, List<String?>> {
            if (arr == null) return Pair(fallbackFlags, fallbackPayloads)
            val flags = MutableList(3) { false }
            val payloads = MutableList<String?>(3) { null }
            for (i in 0 until minOf(3, arr.length())) {
                val obj = arr.optJSONObject(i)
                if (obj != null) {
                    flags[i] = true
                    payloads[i] = obj.toString()
                }
            }
            return Pair(flags, payloads)
        }

        fun fromStateJson(json: String): HeliodonState {
            val obj = JSONObject(json)
            val ui = obj.optJSONObject("ui")
            val asset = obj.optJSONObject("asset")
            val rig = asset?.optJSONObject("rig_pose_deg")
            val camera = obj.optJSONObject("camera")
            val targetArr = camera?.optJSONArray("target")
            val slotsPair = parseCameraSlots(camera?.optJSONArray("slots"))
            val lighting = obj.optJSONObject("lighting")
            val hdri = lighting?.optJSONObject("hdri")
            val parsedLights = parseLightsArray(lighting?.optJSONArray("lights"))
            val hemi = lighting?.optJSONObject("hemisphere")
            val blocker = lighting?.optJSONObject("shadow_blocker")
            val material = obj.optJSONObject("material")
            val vs = obj.optJSONObject("value_study")

            val matPreset = material?.optString("preset")?.let { MaterialPresetId.fromWireId(it) }
                ?: MaterialPresetId.MATTE_CLAY

            return HeliodonState(
                schemaVersion = obj.optInt("schema_version", 1),
                uiMode = ui?.optString("mode", "simple")?.takeIf { it == "advanced" || it == "simple" } ?: "simple",
                theme = ui?.optString("theme", "dark_studio")?.takeIf { it == "editorial_light" || it == "dark_studio" } ?: "dark_studio",
                calibratedGrayBackdrop = ui?.optBoolean("calibrated_gray_backdrop", false) ?: false,
                calibratedGrayFrame = ui?.optBoolean("calibrated_gray_frame", false) ?: false,
                gizmosVisible = ui?.optBoolean("gizmos_visible", true) ?: true,
                gizmosAutoHide = ui?.optBoolean("gizmos_auto_hide", false) ?: false,
                assetId = asset?.optString("asset_id", "proc_sphere")?.ifBlank { "proc_sphere" } ?: "proc_sphere",
                turntableDeg = Euler3.fromJson(asset?.optJSONObject("turntable_deg")),
                headPoseDeg = Euler3.fromJson(rig?.optJSONObject("head")),
                groundPlaneEnabled = asset?.optBoolean("ground_plane_enabled", false) ?: false,
                cameraYawDeg = camera?.optDouble("yaw_deg", 0.0)?.toFloat() ?: 0f,
                cameraPitchDeg = camera?.optDouble("pitch_deg", 0.0)?.toFloat()?.coerceIn(-89f, 89f) ?: 0f,
                cameraDistance = camera?.optDouble("distance", 5.2)?.toFloat()?.coerceIn(0.15f, 50f) ?: 5.2f,
                cameraTargetX = targetArr?.optDouble(0, 0.0)?.toFloat() ?: 0f,
                cameraTargetY = targetArr?.optDouble(1, 0.0)?.toFloat() ?: 0f,
                cameraTargetZ = targetArr?.optDouble(2, 0.0)?.toFloat() ?: 0f,
                projection = camera?.optString("projection", "perspective")?.takeIf { it == "ortho" || it == "perspective" } ?: "perspective",
                focalLengthMm = normalizeFocalLength(camera?.optInt("focal_length_mm", 85) ?: 85),
                cameraLocked = camera?.optBoolean("locked", false) ?: false,
                flipH = camera?.optBoolean("flip_h", false) ?: false,
                savedSlots = slotsPair.first,
                cameraSlotsJson = slotsPair.second,
                exposureEv = lighting?.optDouble("exposure_ev", 0.0)?.toFloat()?.coerceIn(-6f, 6f) ?: 0f,
                activePresetId = lighting?.optString("active_preset_id")?.takeIf { it.isNotEmpty() && it != "null" },
                hdriSource = hdri?.optString("source")?.let { HdriSourceId.fromWireId(it) } ?: HdriSourceId.NORTH_LIGHT,
                hdriRotationDeg = hdri?.optDouble("rotation_deg", 0.0)?.toFloat()?.coerceIn(0f, 360f) ?: 0f,
                hdriIntensity = hdri?.optDouble("intensity", 0.35)?.toFloat()?.coerceIn(0f, 5f) ?: 0.35f,
                lights = parsedLights,
                hemisphereEnabled = hemi?.optBoolean("enabled", false) ?: false,
                hemiSkyHex = sanitizeHex6(hemi?.optString("sky_hex", "#85ADFF") ?: "#85ADFF", "#85ADFF"),
                hemiGroundHex = sanitizeHex6(hemi?.optString("ground_hex", "#4A3A2E") ?: "#4A3A2E", "#4A3A2E"),
                hemiIntensity = hemi?.optDouble("intensity", 0.45)?.toFloat()?.coerceIn(0f, 3f) ?: 0.45f,
                shadowBlockerEnabled = blocker?.optBoolean("enabled", false) ?: false,
                blockerAzimuthDeg = blocker?.optDouble("azimuth_deg", 25.0)?.toFloat() ?: 25f,
                blockerElevationDeg = blocker?.optDouble("elevation_deg", 65.0)?.toFloat()?.coerceIn(-90f, 90f) ?: 65f,
                blockerSize = blocker?.optDouble("size", 0.85)?.toFloat()?.coerceIn(0.1f, 3f) ?: 0.85f,
                materialPreset = matPreset,
                albedoHex = sanitizeHex6(material?.optString("albedo_srgb", "#C4B9AD") ?: "#C4B9AD", "#C4B9AD"),
                roughness = material?.optDouble("roughness", matPreset.roughness.toDouble())?.toFloat()?.coerceIn(0.04f, 1f) ?: matPreset.roughness,
                metallic = material?.optDouble("metallic", matPreset.metallic.toDouble())?.toFloat()?.coerceIn(0f, 1f) ?: matPreset.metallic,
                sssWeight = material?.optDouble("sss_weight", matPreset.sss.toDouble())?.toFloat()?.coerceIn(0f, 1f) ?: matPreset.sss,
                fresnelRimWeight = material?.optDouble("fresnel_rim_weight", matPreset.fresnel.toDouble())?.toFloat()?.coerceIn(0f, 1f) ?: matPreset.fresnel,
                planarShading = material?.optBoolean("planar_shading", false) ?: false,
                sssScatterHex = sanitizeHex6(material?.optString("sss_scatter_hex", "#FF3B1F") ?: "#FF3B1F", "#FF3B1F"),
                tonemap = vs?.optString("tonemap", "agx")?.takeIf { it == "neutral" || it == "agx" } ?: "agx",
                valueMode = vs?.optString("value_mode")?.let { ValueModeId.fromWireId(it) } ?: ValueModeId.OFF,
                notanThresholdBias = vs?.optDouble("notan_threshold_bias", 0.0)?.toFloat()?.coerceIn(-0.5f, 0.5f) ?: 0f,
                terminatorEnabled = vs?.optBoolean("terminator_enabled", false) ?: false,
                terminatorColorHex = sanitizeHex6(vs?.optString("terminator_color_hex", "#3A748A") ?: "#3A748A", "#3A748A"),
                squintEnabled = vs?.optBoolean("squint_enabled", false) ?: false,
                squintAmount = vs?.optDouble("squint_amount", 0.65)?.toFloat()?.coerceIn(0f, 1f) ?: 0.65f,
            )
        }
    }
}

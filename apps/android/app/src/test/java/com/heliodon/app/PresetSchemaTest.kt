package com.heliodon.app

import com.heliodon.app.model.BUILTIN_HEAD_MODELS
import com.heliodon.app.model.Euler3
import com.heliodon.app.model.HdriSourceId
import com.heliodon.app.model.HeliodonState
import com.heliodon.app.model.LightColorModeId
import com.heliodon.app.model.LightEntry
import com.heliodon.app.model.LightKindId
import com.heliodon.app.model.MaterialPresetId
import com.heliodon.app.model.PRIMITIVE_MODELS
import com.heliodon.app.model.ValueModeId
import com.heliodon.app.model.hexToLinearRgb
import com.heliodon.app.model.kelvinToSrgbHex
import com.heliodon.app.model.linearRgbToHex
import com.heliodon.app.model.resolveAssetLabel
import com.heliodon.app.ui.theme.DarkStudioPalette
import com.heliodon.app.ui.theme.EditorialLightPalette
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PresetSchemaTest {
    @Test
    fun defaultState_matchesLockedContracts() {
        val state = HeliodonState()
        assertEquals(1, state.schemaVersion)
        assertEquals("simple", state.uiMode)
        assertEquals("dark_studio", state.theme)
        assertEquals("#3A748A", state.terminatorColorHex)
        assertEquals(5, BUILTIN_HEAD_MODELS.size)
        assertEquals(6, PRIMITIVE_MODELS.size)
        assertEquals("Asaro Head", resolveAssetLabel("asaro_head"))

        val roundtrip = HeliodonState.fromStateJson(state.toStateJson())
        assertEquals(state.assetId, roundtrip.assetId)
        assertEquals(state.keyAzimuthDeg, roundtrip.keyAzimuthDeg, 0.001f)
        assertEquals(state.materialPreset, roundtrip.materialPreset)
        assertEquals(state.hdriSource, roundtrip.hdriSource)
        assertEquals(state.projection, roundtrip.projection)
        assertEquals(state.focalLengthMm, roundtrip.focalLengthMm)
    }

    @Test
    fun themePalettes_containZeroPureBlack() {
        val pureBlack = 0xFF000000L
        val darkColors = listOf(
            DarkStudioPalette.bgCanvas,
            DarkStudioPalette.bgSurface,
            DarkStudioPalette.bgElevated,
            DarkStudioPalette.borderHairline,
            DarkStudioPalette.viewportBg,
        )
        val lightColors = listOf(
            EditorialLightPalette.bgCanvas,
            EditorialLightPalette.bgSurface,
            EditorialLightPalette.bgElevated,
            EditorialLightPalette.borderHairline,
            EditorialLightPalette.viewportBg,
        )
        (darkColors + lightColors).forEach { color ->
            assertNotEquals("Pure black #000000 forbidden", pureBlack, color.value.toLong() and 0xFFFFFFFFL)
        }
    }

    @Test
    fun multiLightHdriTurntableCamera_roundtripsThroughStateJson() {
        val multiLights = listOf(
            LightEntry(
                id = "key_1",
                kind = LightKindId.KEY,
                azimuthDeg = 35f,
                elevationDeg = 40f,
                intensity = 3.2f,
                kelvin = 4800,
                colorMode = LightColorModeId.KELVIN,
            ),
            LightEntry(
                id = "fill_1",
                kind = LightKindId.FILL,
                azimuthDeg = -60f,
                elevationDeg = 15f,
                intensity = 0.9f,
                colorMode = LightColorModeId.RGB,
                tintRgb = Triple(0.25f, 0.5f, 0.85f),
                muted = false,
                solo = true,
                castsShadow = false,
            ),
            LightEntry(
                id = "rim_1",
                kind = LightKindId.RIM,
                azimuthDeg = -145f,
                elevationDeg = 30f,
                intensity = 2.1f,
                kelvin = 6800,
                areaSize = Pair(2.1f, 2.1f),
                muted = true,
                castsShadow = false,
            ),
        )
        val original = HeliodonState(
            uiMode = "advanced",
            assetId = "model2",
            turntableDeg = Euler3(yaw = 24f, pitch = -12f, roll = 8f),
            headPoseDeg = Euler3(yaw = 18f, pitch = -7f, roll = 5f),
            groundPlaneEnabled = true,
            cameraYawDeg = 14f,
            cameraPitchDeg = -8f,
            cameraDistance = 4.3f,
            cameraTargetX = 0.25f,
            cameraTargetY = -0.15f,
            cameraTargetZ = 0.05f,
            projection = "ortho",
            focalLengthMm = 135,
            cameraLocked = true,
            flipH = true,
            exposureEv = 1.2f,
            hdriSource = HdriSourceId.GOLDEN_SKY,
            hdriRotationDeg = 142f,
            hdriIntensity = 0.85f,
            lights = multiLights,
            materialPreset = MaterialPresetId.FRESNEL,
            roughness = 0.36f,
            metallic = 0.15f,
            sssWeight = 0.25f,
            fresnelRimWeight = 0.78f,
            sssScatterHex = "#E03D24",
            tonemap = "neutral",
            valueMode = ValueModeId.NOTAN_5T,
            notanThresholdBias = -0.18f,
            terminatorEnabled = true,
            terminatorColorHex = "#3A748A",
            squintEnabled = true,
            squintAmount = 0.72f,
        )

        val roundtrip = HeliodonState.fromStateJson(original.toStateJson())
        assertEquals("model2", roundtrip.assetId)
        assertEquals(24f, roundtrip.turntableDeg.yaw, 0.01f)
        assertEquals(-12f, roundtrip.turntableDeg.pitch, 0.01f)
        assertEquals(8f, roundtrip.turntableDeg.roll, 0.01f)
        assertEquals(18f, roundtrip.headPoseDeg.yaw, 0.01f)
        assertEquals(true, roundtrip.groundPlaneEnabled)
        assertEquals("ortho", roundtrip.projection)
        assertEquals(135, roundtrip.focalLengthMm)
        assertEquals(0.25f, roundtrip.cameraTargetX, 0.001f)
        assertEquals(-0.15f, roundtrip.cameraTargetY, 0.001f)
        assertEquals(HdriSourceId.GOLDEN_SKY, roundtrip.hdriSource)
        assertEquals(142f, roundtrip.hdriRotationDeg, 0.01f)
        assertEquals(0.85f, roundtrip.hdriIntensity, 0.01f)
        assertEquals(1.2f, roundtrip.exposureEv, 0.01f)
        assertEquals(3, roundtrip.lights.size)
        assertEquals(LightKindId.FILL, roundtrip.lights[1].kind)
        assertEquals(LightColorModeId.RGB, roundtrip.lights[1].colorMode)
        assertEquals(true, roundtrip.lights[1].solo)
        assertEquals(true, roundtrip.lights[2].muted)
        assertEquals(2.1f, roundtrip.lights[2].areaSize.first, 0.01f)
        assertEquals(MaterialPresetId.FRESNEL, roundtrip.materialPreset)
        assertEquals(0.78f, roundtrip.fresnelRimWeight, 0.01f)
        assertEquals("#E03D24", roundtrip.sssScatterHex)
        assertEquals("neutral", roundtrip.tonemap)
        assertEquals(ValueModeId.NOTAN_5T, roundtrip.valueMode)
        assertEquals(0.72f, roundtrip.squintAmount, 0.01f)
    }

    @Test
    fun presetJson_roundtripsCleanly() {
        val modified = HeliodonState(
            uiMode = "advanced",
            assetId = "model1",
            projection = "ortho",
            focalLengthMm = 50,
            hdriSource = HdriSourceId.WARM_RIM,
            hdriRotationDeg = 90f,
            hdriIntensity = 0.65f,
            exposureEv = -0.5f,
            lights = listOf(
                LightEntry(id = "key_1", kind = LightKindId.KEY, azimuthDeg = 22f, intensity = 3.1f),
                LightEntry(id = "rim_1", kind = LightKindId.RIM, azimuthDeg = -135f, intensity = 1.9f, castsShadow = false),
            ),
            materialPreset = MaterialPresetId.SKIN_SSS,
            roughness = 0.44f,
            sssWeight = 0.85f,
            valueMode = ValueModeId.NOTAN_3T,
            notanThresholdBias = 0.12f,
            terminatorEnabled = true,
            squintEnabled = true,
        )
        val presetJson = modified.toPresetJson("Portrait Study")
        val applied = HeliodonState().applyPresetJson(presetJson)
        assertEquals("model1", applied.assetId)
        assertEquals("ortho", applied.projection)
        assertEquals(50, applied.focalLengthMm)
        assertEquals(HdriSourceId.WARM_RIM, applied.hdriSource)
        assertEquals(90f, applied.hdriRotationDeg, 0.01f)
        assertEquals(0.65f, applied.hdriIntensity, 0.01f)
        assertEquals(-0.5f, applied.exposureEv, 0.01f)
        assertEquals(2, applied.lights.size)
        assertEquals(LightKindId.RIM, applied.lights[1].kind)
        assertEquals(MaterialPresetId.SKIN_SSS, applied.materialPreset)
        assertEquals(0.85f, applied.sssWeight, 0.001f)
        assertEquals(ValueModeId.NOTAN_3T, applied.valueMode)
        assertEquals(0.12f, applied.notanThresholdBias, 0.001f)
        assertEquals(true, applied.terminatorEnabled)
        assertEquals(true, applied.squintEnabled)
    }

    @Test
    fun colorHelpers_matchDesktopConversions() {
        val hex = linearRgbToHex(hexToLinearRgb("#3A748A"))
        assertEquals("#3A748A", hex)

        val warm = kelvinToSrgbHex(2400)
        assertTrue(warm.startsWith("#FF"))
        val cool = kelvinToSrgbHex(10000)
        assertTrue(cool.endsWith("FF"))
    }
}

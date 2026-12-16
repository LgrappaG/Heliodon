package com.heliodon.app

import com.heliodon.app.ui.computeOrbitDeltaDeg
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ViewportOrbitMathTest {
    @Test
    fun leftDrag_withoutFlipH_producesPositiveYaw() {
        val (deltaYaw, deltaPitch) = computeOrbitDeltaDeg(
            dxPx = -100f,
            dyPx = 0f,
            density = 2f,
            flipH = false,
        )
        assertTrue("Dragging left should increase yaw so model turns left", deltaYaw > 0f)
        assertEquals(22.5f, deltaYaw, 0.0001f)
        assertEquals(0f, deltaPitch, 0.0001f)
    }

    @Test
    fun rightDrag_withoutFlipH_producesNegativeYaw() {
        val (deltaYaw, deltaPitch) = computeOrbitDeltaDeg(
            dxPx = 100f,
            dyPx = 0f,
            density = 2f,
            flipH = false,
        )
        assertTrue("Dragging right should decrease yaw so model turns right", deltaYaw < 0f)
        assertEquals(-22.5f, deltaYaw, 0.0001f)
        assertEquals(0f, deltaPitch, 0.0001f)
    }

    @Test
    fun leftDrag_withFlipH_producesNegativeYaw() {
        val (deltaYaw, deltaPitch) = computeOrbitDeltaDeg(
            dxPx = -100f,
            dyPx = 0f,
            density = 2f,
            flipH = true,
        )
        assertTrue("Dragging left on mirrored viewport should invert yaw sign", deltaYaw < 0f)
        assertEquals(-22.5f, deltaYaw, 0.0001f)
        assertEquals(0f, deltaPitch, 0.0001f)

        val (rightYaw, _) = computeOrbitDeltaDeg(
            dxPx = 100f,
            dyPx = 0f,
            density = 2f,
            flipH = true,
        )
        assertEquals(22.5f, rightYaw, 0.0001f)
    }

    @Test
    fun verticalDrag_keepsSameSignRegardlessOfFlipH() {
        val (_, downNormal) = computeOrbitDeltaDeg(dxPx = 0f, dyPx = 80f, density = 2f, flipH = false)
        val (_, downFlipped) = computeOrbitDeltaDeg(dxPx = 0f, dyPx = 80f, density = 2f, flipH = true)
        assertEquals(18f, downNormal, 0.0001f)
        assertEquals(downNormal, downFlipped, 0.0001f)

        val (_, upNormal) = computeOrbitDeltaDeg(dxPx = 0f, dyPx = -80f, density = 2f, flipH = false)
        val (_, upFlipped) = computeOrbitDeltaDeg(dxPx = 0f, dyPx = -80f, density = 2f, flipH = true)
        assertEquals(-18f, upNormal, 0.0001f)
        assertEquals(upNormal, upFlipped, 0.0001f)
    }

    @Test
    fun densityScaling_andNonPositiveDensityClampToOne() {
        val (yawAt1x, pitchAt1x) = computeOrbitDeltaDeg(dxPx = -60f, dyPx = 40f, density = 1f, flipH = false)
        val (yawAt3x, pitchAt3x) = computeOrbitDeltaDeg(dxPx = -60f, dyPx = 40f, density = 3f, flipH = false)
        assertEquals(27f, yawAt1x, 0.0001f)
        assertEquals(18f, pitchAt1x, 0.0001f)
        assertEquals(9f, yawAt3x, 0.0001f)
        assertEquals(6f, pitchAt3x, 0.0001f)

        val (yawZero, pitchZero) = computeOrbitDeltaDeg(dxPx = -60f, dyPx = 40f, density = 0f, flipH = false)
        assertEquals(yawAt1x, yawZero, 0.0001f)
        assertEquals(pitchAt1x, pitchZero, 0.0001f)

        val (yawNeg, pitchNeg) = computeOrbitDeltaDeg(dxPx = -60f, dyPx = 40f, density = -2.5f, flipH = false)
        assertEquals(yawAt1x, yawNeg, 0.0001f)
        assertEquals(pitchAt1x, pitchNeg, 0.0001f)
    }
}

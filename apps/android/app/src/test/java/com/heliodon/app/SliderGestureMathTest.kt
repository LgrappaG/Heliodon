package com.heliodon.app

import com.heliodon.app.ui.components.SliderGestureDecision
import com.heliodon.app.ui.components.classifySliderGesture
import com.heliodon.app.ui.components.isTapInSliderTrack
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SliderGestureMathTest {

    @Test
    fun classifySliderGesture_verticalSwipeYieldsToScroll() {
        val slop = 16f
        assertEquals(
            SliderGestureDecision.YIELD_VERTICAL_SCROLL,
            classifySliderGesture(dx = 0f, dy = 10f, touchSlop = slop),
        )
        assertEquals(
            SliderGestureDecision.YIELD_VERTICAL_SCROLL,
            classifySliderGesture(dx = -2f, dy = -8f, touchSlop = slop),
        )
        assertEquals(
            SliderGestureDecision.YIELD_VERTICAL_SCROLL,
            classifySliderGesture(dx = 4f, dy = 18f, touchSlop = slop),
        )
    }

    @Test
    fun classifySliderGesture_diagonalSwipeNeverHijacksScroll() {
        val slop = 16f
        // Equal 45-degree diagonal yields to vertical scroll
        assertEquals(
            SliderGestureDecision.YIELD_VERTICAL_SCROLL,
            classifySliderGesture(dx = 12f, dy = 12f, touchSlop = slop),
        )
        assertEquals(
            SliderGestureDecision.YIELD_VERTICAL_SCROLL,
            classifySliderGesture(dx = -16f, dy = 16f, touchSlop = slop),
        )
        // Shallow diagonal where dx is NOT strictly > 1.5x dy stays UNDECIDED (does not lock scrub)
        assertEquals(
            SliderGestureDecision.UNDECIDED,
            classifySliderGesture(dx = 20f, dy = 15f, touchSlop = slop),
        )
        assertEquals(
            SliderGestureDecision.UNDECIDED,
            classifySliderGesture(dx = 18f, dy = 12f, touchSlop = slop), // 18 == 12 * 1.5 (not strictly >)
        )
    }

    @Test
    fun classifySliderGesture_pureHorizontalLocksScrub() {
        val slop = 16f
        assertEquals(
            SliderGestureDecision.HORIZONTAL_SCRUB,
            classifySliderGesture(dx = 16f, dy = 0f, touchSlop = slop),
        )
        assertEquals(
            SliderGestureDecision.HORIZONTAL_SCRUB,
            classifySliderGesture(dx = -24f, dy = 4f, touchSlop = slop),
        )
        assertEquals(
            SliderGestureDecision.HORIZONTAL_SCRUB,
            classifySliderGesture(dx = 22f, dy = 10f, touchSlop = slop), // 22 > 15
        )
    }

    @Test
    fun classifySliderGesture_smallJitterStaysUndecided() {
        val slop = 16f
        assertEquals(
            SliderGestureDecision.UNDECIDED,
            classifySliderGesture(dx = 0f, dy = 0f, touchSlop = slop),
        )
        assertEquals(
            SliderGestureDecision.UNDECIDED,
            classifySliderGesture(dx = 5f, dy = 4f, touchSlop = slop),
        )
        assertEquals(
            SliderGestureDecision.UNDECIDED,
            classifySliderGesture(dx = 12f, dy = 2f, touchSlop = slop),
        )
        assertEquals(
            SliderGestureDecision.UNDECIDED,
            classifySliderGesture(dx = 2f, dy = 7.9f, touchSlop = slop),
        )
    }

    @Test
    fun isTapInSliderTrack_rejectsTopLabelAndAcceptsBottomTrack() {
        val totalHeight = 140f
        val trackZoneHeight = 70f // bottom half [70f..140f]

        // Label / readout row taps at top are rejected
        assertFalse(isTapInSliderTrack(downY = 0f, totalHeight = totalHeight, trackZoneHeightPx = trackZoneHeight))
        assertFalse(isTapInSliderTrack(downY = 24f, totalHeight = totalHeight, trackZoneHeightPx = trackZoneHeight))
        assertFalse(isTapInSliderTrack(downY = 69.9f, totalHeight = totalHeight, trackZoneHeightPx = trackZoneHeight))

        // Track zone taps at bottom are accepted
        assertTrue(isTapInSliderTrack(downY = 70f, totalHeight = totalHeight, trackZoneHeightPx = trackZoneHeight))
        assertTrue(isTapInSliderTrack(downY = 105f, totalHeight = totalHeight, trackZoneHeightPx = trackZoneHeight))
        assertTrue(isTapInSliderTrack(downY = 139f, totalHeight = totalHeight, trackZoneHeightPx = trackZoneHeight))
    }

    @Test
    fun isTapInSliderTrack_handlesDegenerateHeightsSafely() {
        assertFalse(isTapInSliderTrack(downY = 10f, totalHeight = 0f, trackZoneHeightPx = 56f))
        assertFalse(isTapInSliderTrack(downY = 10f, totalHeight = -10f, trackZoneHeightPx = 56f))
        assertFalse(isTapInSliderTrack(downY = -1f, totalHeight = 40f, trackZoneHeightPx = 56f))
        assertTrue(isTapInSliderTrack(downY = 0f, totalHeight = 40f, trackZoneHeightPx = 56f))
    }
}

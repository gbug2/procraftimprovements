package io.github.artcraftandroid.procraft.ui

import java.nio.ByteBuffer
import org.junit.Assert.assertEquals
import org.junit.Test

/** A camera's frame made upright: what lies where on screen is what the swatches over it read. */
class CameraPaletteTest {
    /** A frame three across and two down, rows padded, each pixel's red its own number from 1. */
    private val frame = ByteBuffer.allocate(2 * 16).apply {
        for (i in 0 until 6) put((i / 3) * 16 + (i % 3) * 4, (i + 1).toByte())
    }

    private fun reds(degrees: Int, mirrored: Boolean = false, left: Int = 0, width: Int = 3): Pair<Int, List<Int>> {
        val small = smallPicture(frame, 16, 4, left, 0, width, 2, degrees, mirrored)
        return small.width to small.argb.toList().chunked(4).map { it[1].toInt() }
    }

    @Test
    fun aFrameIsTurnedAsTheScreenShowsIt() {
        assertEquals(3 to listOf(1, 2, 3, 4, 5, 6), reds(0))
        assertEquals(2 to listOf(4, 1, 5, 2, 6, 3), reds(90))
        assertEquals(3 to listOf(6, 5, 4, 3, 2, 1), reds(180))
        assertEquals(2 to listOf(3, 6, 2, 5, 1, 4), reds(270))
    }

    @Test
    fun aFrontCameraIsFlippedAndOnlyWhatShowsIsRead() {
        assertEquals(3 to listOf(3, 2, 1, 6, 5, 4), reds(0, mirrored = true))
        assertEquals(2 to listOf(2, 3, 5, 6), reds(0, left = 1, width = 2))
    }

    @Test
    fun aLargeFrameIsMadeSmall() {
        val large = ByteBuffer.allocate(640 * 480 * 4)
        val small = smallPicture(large, 640 * 4, 4, 0, 0, 640, 480, 90, false)
        assertEquals(120, small.width)
        assertEquals(120 * 160 * 4, small.argb.size)
    }
}

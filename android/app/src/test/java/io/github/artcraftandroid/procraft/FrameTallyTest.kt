package io.github.artcraftandroid.procraft

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The log's line of the interface's late frames: only once a while, only where some were late, the worst with its place. */
class FrameTallyTest {
    private val tally = FrameTally(refreshNs = 11_000_000)

    private fun frame(ms: Long, open: String = "the gallery", due: Long = 0) =
        tally.frame(FrameTally.Frame(ms * 1_000_000, 0, ms * 500_000, 0, ms * 500_000, 0), due * 1_000_000) { open }

    @Test
    fun lateFramesAreToldOnceAWhileWithTheWorst() {
        assertNull(tally.told(0))
        repeat(50) { frame(9) }
        frame(30)
        frame(80, "the canvas, panel LAYERS")
        frame(40)
        assertNull("not yet", tally.told(FrameWatch.TELL_MS - 1))
        assertEquals(
            "the interface drew 53 frames, 3 late; the worst took 80.0 ms in the canvas, panel LAYERS " +
                "(waited 0.0, its own work 40.0, layout 0.0, drawing 40.0, sending 0.0)",
            tally.told(FrameWatch.TELL_MS),
        )
        frame(30)
        assertNull("counted afresh, and one late frame isn't told", tally.told(FrameWatch.TELL_MS * 2))
    }

    @Test
    fun aFrameIsLateByWhenItSaysItWasDue() {
        tally.told(0)
        repeat(5) { frame(15, due = 20) }
        assertNull(tally.told(FrameWatch.TELL_MS))
        repeat(5) { frame(15, due = 11) }
        assertEquals(true, tally.told(FrameWatch.TELL_MS * 2)?.startsWith("the interface drew 5 frames, 5 late"))
    }
}

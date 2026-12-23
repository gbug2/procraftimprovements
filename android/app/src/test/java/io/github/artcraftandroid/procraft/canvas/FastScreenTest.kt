package io.github.artcraftandroid.procraft.canvas

import org.junit.Assert.assertEquals
import org.junit.Test

/** The screen is asked for its fastest refresh once as the canvas is touched, and let go once it rests. */
class FastScreenTest {
    private var now = 1_000L
    private val asked = mutableListOf<Float>()
    private val waits = mutableListOf<Pair<Long, () -> Unit>>()
    private var fastest = 90f
    private val screen = FastScreen({ fastest }, { asked += it }, { now }, { ms, act -> waits += (now + ms) to act })

    /** Time goes on by [ms], what waited for it done. */
    private fun pass(ms: Long) {
        val until = now + ms
        while (true) {
            val next = waits.filter { it.first <= until }.minByOrNull { it.first } ?: break
            waits.remove(next)
            now = maxOf(now, next.first)
            next.second()
        }
        now = until
    }

    @Test
    fun aStrokeAsksOnceHoweverManyEventsItHasAndTheRestLetsGo() {
        repeat(2_000) {
            screen.touched()
            pass(4)
        }
        assertEquals(listOf(90f), asked)
        assertEquals("one wait at a time, not one an event", 1, waits.size)
        pass(FastScreen.REST_MS)
        assertEquals(listOf(90f, 0f), asked)
        pass(60_000)
        assertEquals("nothing goes on while it rests", 0, waits.size)
    }

    @Test
    fun aPauseBetweenStrokesKeepsIt() {
        screen.touched()
        pass(FastScreen.REST_MS - 100)
        screen.touched()
        pass(FastScreen.REST_MS - 100)
        assertEquals(listOf(90f), asked)
        pass(200)
        assertEquals(listOf(90f, 0f), asked)
        screen.touched()
        assertEquals(listOf(90f, 0f, 90f), asked)
    }

    @Test
    fun aNewSurfaceIsAskedAgainAndOneGoneIsLeftAlone() {
        screen.touched()
        screen.forget()
        pass(60_000)
        assertEquals("the surface gone isn't told", listOf(90f), asked)
        screen.touched()
        assertEquals(listOf(90f, 90f), asked)
    }

    @Test
    fun aScreenThatSaysNothingIsAskedNothing() {
        fastest = 0f
        screen.touched()
        pass(60_000)
        assertEquals(emptyList<Float>(), asked)
    }

    @Test
    fun aWindowsAskOutlastsAPauseOfItsOwnLength() {
        val window = FastScreen({ fastest }, { asked += it }, { now }, { ms, act -> waits += (now + ms) to act }, FastScreen.WINDOW_REST_MS)
        window.touched()
        pass(FastScreen.WINDOW_REST_MS - 100)
        assertEquals(listOf(90f), asked)
        pass(200)
        assertEquals(listOf(90f, 0f), asked)
    }
}

package io.github.artcraftandroid.procraft.ui

import android.app.Application
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A menu's glass follows it as it opens and ends where the menu does, and what is on the menu is made once for it all. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class MenuGlassTest {
    private val compose = createAndroidComposeRule<ComponentActivity>()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ActivityKnown()).around(compose)

    /** The glass told at each change: what of it is on the canvas (x0, y0, x1, y1, corner, how much it shows), one after another. */
    private val told = mutableListOf<List<Float>>()
    private val backdrops = Backdrops { regions, _ -> told += regions }
    private var made = 0

    private fun frames(n: Int) = repeat(n) {
        compose.mainClock.advanceTimeByFrame()
        compose.waitForIdle()
    }

    @Test
    fun the_glass_follows_a_menu_opening_and_closing_and_its_rows_are_made_once() {
        var open by mutableStateOf(false)
        var still by mutableStateOf(false)
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalBackdrops provides backdrops) {
                val place = Modifier.offset(40.dp, 30.dp)
                if (still) Popover(200.dp, 60.dp, place) { Box(Modifier.size(200.dp, 120.dp)) }
                MenuPresence(open, TransformOrigin(0.3f, 0f)) { look ->
                    Popover(200.dp, 60.dp, place.then(look)) {
                        SideEffect { made++ }
                        Box(Modifier.height(120.dp))
                    }
                }
            }
        }
        // where the glass of one that never moved lies
        compose.runOnIdle { still = true }
        frames(4)
        val there = told.last()
        assertEquals(6, there.size)
        compose.runOnIdle { still = false }
        frames(4)
        assertEquals(emptyList<Float>(), told.last())
        told.clear()

        compose.runOnIdle { open = true }
        frames(40)
        val shows = told.filter { it.size == 6 }.map { it[5] }
        assertTrue("it comes up over several frames: $shows", shows.distinct().size > 4)
        assertArrayEquals("it ends where the menu does", there.toFloatArray(), told.last().toFloatArray(), 0.6f)
        assertTrue("made $made times over ${shows.size} changes of its look", made <= 2)

        compose.runOnIdle { open = false }
        frames(1)
        // (the test's frames are timed behind the system's clock, which the closing began by)
        compose.mainClock.advanceTimeBy(5_000)
        frames(2)
        assertEquals("gone with it", emptyList<Float>(), told.last())
        assertTrue("made $made times", made <= 3)
    }
}

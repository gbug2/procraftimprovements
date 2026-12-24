package io.github.artcraftandroid.procraft.ui

import android.app.Application
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A list's rows, each showing its own entry of a map filled as pictures arrive: a row is made again for its own alone. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class OwnEntryTest {
    private val compose = createAndroidComposeRule<ComponentActivity>()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ActivityKnown()).around(compose)

    private val pictures = mutableStateMapOf<Int, String>()
    private val made = IntArray(8)

    @Composable
    private fun Row(i: Int) {
        val picture = pictures.own(i)
        SideEffect { made[i]++ }
        BasicText(picture ?: "none $i")
    }

    @Test
    fun a_picture_arriving_makes_only_its_own_row_again() {
        compose.setContent { Column { for (i in made.indices) Row(i) } }
        compose.waitForIdle()
        assertEquals(List(8) { 1 }, made.toList())
        for (i in made.indices) {
            compose.runOnIdle { pictures[i] = "picture $i" }
            compose.onNodeWithText("picture $i").assertExists()
        }
        // (read straight from the map, each of the eight was made nine times)
        assertEquals(List(8) { 2 }, made.toList())
        compose.runOnIdle { pictures.remove(3) }
        compose.onNodeWithText("none 3").assertExists()
        assertEquals(List(8) { if (it == 3) 3 else 2 }, made.toList())
    }
}

package io.github.artcraftandroid.procraft.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.dp
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LiquidGlassTest {
    @After
    fun putBack() {
        Pc.liquid = false
        Pc.light = false
    }

    @Test
    fun theTopBarsPillsHoldTheirButtonsAndNeverTouch() {
        for (w in 300..1800) {
            val bar = w.dp
            val fit = Pc.barFit(bar)
            val pills = topBarPills(bar)
            assertTrue("$w: ${pills.size}", pills.size in 1..2)
            // Gallery at the left margin, the colour at the right one
            assertTrue("$w: $pills", pills.first().first <= fit.margin && pills.last().second >= bar - fit.margin)
            assertTrue("$w: $pills on the window", pills.first().first >= 0.dp && pills.last().second <= bar)
            if (pills.size == 2) {
                val (left, right) = pills
                assertTrue("$w: a gap", right.first - left.second >= Pc.LiquidGap)
                // the last action button and the first tool
                assertTrue("$w: actions", left.second >= Pc.actionCentre(if (Pc.poserFits(bar)) 4 else 3, bar) + fit.button / 2)
                assertTrue("$w: tools", right.first <= bar - Pc.toolCentreFromRight(4, bar) - fit.button / 2)
            }
        }
        // the Idea Tab Plus lying down has the canvas clear between its two pills; a phone one pill
        assertEquals(2, topBarPills(1280.dp).size)
        assertEquals(1, topBarPills(360.dp).size)
    }

    /** The contrast (WCAG) of [ink] on [back]. */
    private fun contrast(ink: Color, back: Color): Float {
        val (a, b) = ink.luminance() + 0.05f to back.luminance() + 0.05f
        return maxOf(a, b) / minOf(a, b)
    }

    @Test
    fun whatIsWrittenOnTheGlassReadsOverWhiteAndBlack() {
        Pc.liquid = true
        // the grey the engine holds the canvas to under the glass, over black and over white (backdrop.wgsl)
        for ((light, held) in listOf(false to listOf(0.09f, 0.35f), true to listOf(0.78f, 0.98f))) {
            Pc.light = light
            for (v in held) {
                val under = Color(v, v, v)
                val bar = Pc.Bar.compositeOver(under)
                val panel = Pc.PopoverFrost.compositeOver(under)
                val row = Pc.LayerRow.compositeOver(panel)
                for ((what, ink, back) in listOf(
                    Triple("Gallery", Pc.BarText, bar),
                    Triple("a tool", Pc.BarGlyph, bar),
                    Triple("a panel's title", Pc.PanelTitle, panel),
                    Triple("a layer's name", Pc.Text, row),
                    Triple("an action", Pc.ActionsRow, Pc.ActionsGroup.compositeOver(panel)),
                    Triple("a menu", Pc.MenuInk, Pc.GlassMenu.compositeOver(under)),
                )) {
                    val c = contrast(ink, back)
                    assertTrue("$what, light $light over $v: $c", c >= 4.5f)
                }
            }
        }
    }

    @Test
    fun withoutItTheInterfaceIsAsItWas() {
        assertEquals(Color(0xE61C1C1C), Pc.Bar)
        assertEquals(Color(0xDE1E1E1E), Pc.PopoverFrost)
        assertEquals(Pc.BarUnfrosted, Pc.Bar)
        assertEquals(Pc.PopoverUnfrosted, Pc.PopoverFrost)
    }
}

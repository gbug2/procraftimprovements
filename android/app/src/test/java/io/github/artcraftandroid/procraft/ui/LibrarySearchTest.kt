package io.github.artcraftandroid.procraft.ui

import io.github.artcraftandroid.procraft.core.BrushInfo
import io.github.artcraftandroid.procraft.core.BrushLibraryInfo
import io.github.artcraftandroid.procraft.core.BrushSetInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The brush library's search looks in every library, the one in use first. */
class LibrarySearchTest {
    private fun set(at: Int, name: String, vararg brushes: String) =
        BrushSetInfo(name, brushes.mapIndexed { i, b -> BrushInfo(at.toUInt(), i.toUInt(), b) }, 5u, null)

    private val own = listOf(set(0, "Inks", "Dry Ink", "Syrup"), set(1, "Chalk", "Block"))
    private val libraries = listOf(
        BrushLibraryInfo("Mine", false, listOf(set(0, "Wet inks", "Drip"), set(1, "Other", "Old ink"))),
        BrushLibraryInfo("In use", true, own),
    )

    @Test
    fun brushesAndSetsOfEveryLibraryAreFound() {
        val found = searchLibraries(" INK ", own, libraries)
        assertEquals(listOf("Dry Ink"), found.own.map { it.name })
        assertEquals(listOf(Triple(0, "Mine", "Old ink")), found.others.map { Triple(it.library, it.libraryName, it.brush.name) })
        // the one in use's sets first
        assertEquals(listOf(1 to 0, 0 to 0), found.sets.map { it.library to it.set })
    }

    @Test
    fun nothingAskedFindsNothing() {
        assertTrue(searchLibraries("  ", own, libraries).none)
        assertTrue(searchLibraries("zebra", own, libraries).none)
    }

    @Test
    fun aSetsEmojiIsItsMark() {
        assertEquals("🌿", leadingEmoji("🌿 Leaves"))
        assertEquals("👍🏽", leadingEmoji("👍🏽 Best"))
        assertEquals("✏️", leadingEmoji(" ✏️Pencils"))
        assertEquals(null, leadingEmoji("Leaves 🌿"))
        assertEquals(null, leadingEmoji("3 inks"))
        assertEquals(null, leadingEmoji("水彩"))
        assertEquals(null, leadingEmoji(""))
    }
}

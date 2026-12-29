package io.github.artcraftandroid.procraft.ui

import android.app.Application
import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import io.github.artcraftandroid.procraft.core.BodyBuild
import io.github.artcraftandroid.procraft.core.BodyBuildChoice
import io.github.artcraftandroid.procraft.core.BodySurface
import io.github.artcraftandroid.procraft.core.BodySurfaceChoice
import io.github.artcraftandroid.procraft.core.FigureChoice
import io.github.artcraftandroid.procraft.core.FigureDot
import io.github.artcraftandroid.procraft.core.FigurePreset
import io.github.artcraftandroid.procraft.core.FigureShown
import io.github.artcraftandroid.procraft.core.FigureLight
import io.github.artcraftandroid.procraft.core.FigureLightChoice
import io.github.artcraftandroid.procraft.core.FigureLightKind
import io.github.artcraftandroid.procraft.core.FigureSlider
import io.github.artcraftandroid.procraft.core.FigureSliderGroup
import io.github.artcraftandroid.procraft.core.FigureWeapon
import io.github.artcraftandroid.procraft.core.FigureWeaponGroup
import io.github.artcraftandroid.procraft.core.WeaponPlace
import io.github.artcraftandroid.procraft.forgetLanguage
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The user: "add a button called "Poser" ... with a t shaped human that lets you put a simple 3d human body with
 * movable skeleton bits ... it should also have a hand option or head option". The Poser's touches (a part dragged
 * poses it, beside it turns it, two fingers move it, taps with two and three undo and redo), its bar and panel, and
 * its button on the top bar.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class, qualifiers = "w1280dp-h800dp-land-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PoserTest {
    private val compose = createAndroidComposeRule<ComponentActivity>()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ActivityKnown()).around(compose)

    @Before
    fun english() = forgetLanguage()

    /** What the figure was told; a part is wherever x is under 500. */
    private class Told : FigureTouches {
        val all = mutableListOf<String>()
        var by = Offset.Zero
        var scale = 1f
        var radians = 0f
        override fun press(at: Offset): Boolean = (at.x < 500f).also { all += if (it) "press" else "miss" }
        override fun drag(to: Offset) { all += "drag" }
        override fun turn(by: Offset) { all += "turn"; this.by += by }
        override fun move(to: Offset, by: Offset, scale: Float, radians: Float) {
            all += "move"
            this.by += by
            this.scale *= scale
            this.radians += radians
        }
        override fun letGo() { all += "let go" }
        override fun tapBeside() { all += "beside" }
        override fun undo() { all += "undo" }
        override fun redo() { all += "redo" }
        /** In order, each once however often it was told in a row. */
        fun inTurn() = all.filterIndexed { i, a -> i == 0 || all[i - 1] != a }
    }

    private fun touching(): Told {
        val told = Told()
        compose.setContent { Box(Modifier.fillMaxSize().testTag("view").figureTouches(told)) }
        return told
    }

    @Test
    fun aPartDraggedIsPosedAndBesideItTheFigureTurns() {
        val told = touching()
        compose.onNodeWithTag("view").performTouchInput { down(Offset(200f, 400f)); repeat(8) { moveBy(Offset(20f, 0f)) }; up() }
        assertEquals(listOf("press", "drag", "let go"), told.inTurn())
        told.all.clear()
        compose.onNodeWithTag("view").performTouchInput { down(Offset(900f, 400f)); repeat(8) { moveBy(Offset(20f, 0f)) }; up() }
        assertEquals(listOf("miss", "turn", "let go"), told.inTurn())
        assertTrue(told.by.x > 80f && told.by.y == 0f)
    }

    @Test
    fun aTapChoosesAPartOrNone() {
        val told = touching()
        compose.onNodeWithTag("view").performTouchInput { down(Offset(200f, 400f)); up() }
        assertEquals(listOf("press", "let go"), told.all)
        told.all.clear()
        compose.onNodeWithTag("view").performTouchInput { down(Offset(900f, 400f)); up() }
        assertEquals(listOf("miss", "beside", "let go"), told.all)
    }

    @Test
    fun twoFingersMoveSizeAndRollIt() {
        val told = touching()
        compose.onNodeWithTag("view").performTouchInput {
            down(0, Offset(200f, 400f))
            down(1, Offset(400f, 400f))
            // apart to twice as far, and down
            repeat(10) {
                updatePointerBy(0, Offset(-10f, 10f))
                updatePointerBy(1, Offset(10f, 10f))
                move()
            }
            up(0)
            // the finger left does nothing more
            repeat(5) { moveBy(1, Offset(30f, 0f)) }
            up(1)
        }
        assertEquals(listOf("move", "let go"), told.inTurn())
        // all but the first steps, up to the slop
        val still = (100f - told.by.y) / 10f
        assertTrue("$still", still in 1f..4f)
        assertEquals(400f / (200f + 20f * still), told.scale, 0.02f)
        assertEquals(0f, told.radians, 0.01f)
        assertEquals(0f, told.by.x, 1f)
    }

    @Test
    fun tapsWithTwoAndThreeFingersUndoAndRedo() {
        val told = touching()
        fun tap(fingers: Int) = compose.onNodeWithTag("view").performTouchInput {
            repeat(fingers) { down(it, Offset(200f + 150f * it, 400f)) }
            repeat(fingers) { up(it) }
        }
        tap(2)
        assertEquals(listOf("undo"), told.all)
        told.all.clear()
        tap(3)
        assertEquals(listOf("redo"), told.all)
    }

    private val body = FigureShown(
        choice = FigureChoice.BODY,
        part = "Left: Upper arm",
        partSliders = listOf(FigureSlider(0u, "Bend", 0.3f, "-38°"), FigureSlider(1u, "Side", 0.5f, "42°"), FigureSlider(2u, "Twist", 0.5f, "0°")),
        viewSliders = listOf(FigureSlider(10u, "Perspective", 0.25f, "25%"), FigureSlider(66u, "Light all round", 0.4f, "40%"), FigureSlider(13u, "Opacity", 1f, "100%")),
        presets = listOf("Standing", "T-pose", "Contrapposto", "Walking", "Running", "Sitting", "Crouching", "Fighting", "Jumping").map { FigurePreset(it, it) },
        build = BodyBuild.REALISTIC_WOMAN,
        builds = listOf(BodyBuild.REALISTIC_MAN to "Man", BodyBuild.REALISTIC_WOMAN to "Woman", BodyBuild.MAN to "Simple man", BodyBuild.WOMAN to "Simple woman", BodyBuild.SIMPLE to "Simple").map { (b, l) -> BodyBuildChoice(b, l) },
        surface = BodySurface.PLANES,
        surfaces = listOf(BodySurface.PLANES to "Planes", BodySurface.PLANAR_HEAD to "Planes on the head", BodySurface.SMOOTH to "Smooth").map { (s, l) -> BodySurfaceChoice(s, l) },
        buildGroups = listOf(
            "Whole body" to listOf("Height", "Weight", "Muscle"),
            "Torso" to listOf("Shoulders", "Chest", "Breasts", "Back", "Waist", "Belly", "Hips", "Butt"),
            "Arms" to listOf("Upper arms", "Forearms", "Hands", "Arm length"),
            "Legs" to listOf("Thighs", "Calves", "Feet", "Leg length"),
        ).let { groups ->
            val all = groups.flatMap { it.second }
            groups.map { (name, of) -> FigureSliderGroup(name, of.map { FigureSlider(100u + all.indexOf(it).toUInt(), it, 0.5f, "0") }) }
        },
        lights = listOf(
            FigureLight(FigureLightKind.LAMP, true, "Light 1", 0xFF2EAAu, 500f, 700f, null, null),
            FigureLight(FigureLightKind.SPOT, true, "Spotlight 2", 0x20BEFFu, 1300f, 400f, 900f, 800f),
            FigureLight(FigureLightKind.SUN, false, "Sunlight 3", 0xFFFDFAu, 700f, 350f, null, null),
        ),
        light = 1u,
        lightSliders = listOf("Brightness", "Width of the cone", "Softness of its edge", "Left and right", "Height", "Behind and in front").mapIndexed { i, l -> FigureSlider(60u + i.toUInt(), l, 0.5f, "50%") },
        lightKinds = listOf(FigureLightKind.LAMP to "Light", FigureLightKind.SPOT to "Spotlight", FigureLightKind.SUN to "Sunlight").map { (k, l) -> FigureLightChoice(k, l) },
        lightRoom = true,
        lightPresets = listOf("Daylight", "Three lights", "From the side", "From behind", "Stage", "From below", "Sunset", "Neon").map { FigurePreset(it, it) },
        shadows = true,
        places = listOf(WeaponPlace.RIGHT_HAND, WeaponPlace.LEFT_HAND, WeaponPlace.LOOSE),
        weapon = null, weaponRoom = true,
        dots = listOf(FigureDot(1200f, 500f, false), FigureDot(1300f, 700f, true)),
        canUndo = true, canRedo = false, again = false, room = true,
    )

    private val weapons = listOf(
        FigureWeaponGroup("Pistols", listOf("Pistol", "Heavy pistol", "Compact pistol", "Silenced pistol", "Old pistol", "Revolver", "Snub revolver", "Flintlock").map { FigurePreset(it, it) }),
        FigureWeaponGroup("SMGs", listOf("SMG", "Compact SMG", "Drum SMG", "Machine pistol", "Bullpup SMG").map { FigurePreset(it, it) }),
        FigureWeaponGroup("Shotguns", listOf("Shotgun", "Striker", "Double barrel", "Sawn-off", "Auto shotgun", "Short pump").map { FigurePreset(it, it) }),
        FigureWeaponGroup("Rifles", listOf("Assault rifle", "Carbine", "Bullpup rifle", "Rifle", "Heavy sniper", "Lever rifle", "Machine gun", "Musket").map { FigurePreset(it, it) }),
        FigureWeaponGroup("Knives and swords", listOf("Knife", "Dagger", "Machete", "Cleaver", "Sword", "Greatsword", "Katana", "Scimitar", "Rapier").map { FigurePreset(it, it) }),
        FigureWeaponGroup("Axes and hammers", listOf("Axe", "Tomahawk", "Battle axe", "Pickaxe", "Hammer", "War hammer", "Mace", "Flail").map { FigurePreset(it, it) }),
        FigureWeaponGroup("Bats and clubs", listOf("Bat", "Metal bat", "Nail bat", "Club", "Baton", "Crowbar", "Nunchaku", "Brass knuckles").map { FigurePreset(it, it) }),
        FigureWeaponGroup("Staffs and spears", listOf("Staff", "Quarterstaff", "Crystal staff", "Ring staff", "Spear", "Trident", "Halberd", "Glaive", "Scythe").map { FigurePreset(it, it) }),
        FigureWeaponGroup("Bows and shields", listOf("Bow", "Crossbow", "Shield").map { FigurePreset(it, it) }),
    )

    private fun screen(figure: FigureShown, told: MutableList<String> = mutableListOf()): MutableList<String> {
        val outfit = object : FigureOutfit {
            override fun build(build: BodyBuild) { told += "$build" }
            override fun surface(surface: BodySurface) { told += "$surface" }
            override fun buildReset() { told += "build reset" }
            override fun addWeapon(key: String, place: WeaponPlace) { told += "$key $place" }
            override fun placeWeapon(place: WeaponPlace) { told += "to $place" }
            override fun flipWeapon() { told += "flip" }
            override fun copyWeapon() { told += "copy" }
            override fun removeWeapon() { told += "remove" }
        }
        val lighting = object : FigureLighting {
            override fun choose(light: UInt?) { told += "light $light" }
            override fun add(kind: FigureLightKind) { told += "add $kind" }
            override fun remove() { told += "light off the list" }
            override fun switch(light: UInt, on: Boolean) { told += "$light $on" }
            override fun color(color: UInt) { told += "color ${color.toString(16)}" }
            override fun move(to: Offset, aim: Boolean) { told += "to ${to.x.toInt()} ${to.y.toInt()} $aim" }
            override fun preset(key: String) { told += key }
            override fun shadows(on: Boolean) { told += "shadows $on" }
        }
        compose.setContent {
            Box(Modifier.fillMaxSize().background(Color(0xFFF4F4F4))) {
                PoserScreen(
                    figure, Told(), outfit, lighting, weapons, hint = true, busy = false,
                    onFigure = { told += "$it" }, onPreset = { told += it }, onSlide = { id, _ -> told += "slide $id" }, onLetGo = { told += "let go" },
                    onMirror = { told += "mirror" }, onReset = { told += "reset" }, onUndo = { told += "undo" }, onRedo = { told += "redo" }, onClose = { told += "close $it" },
                )
            }
        }
        look("${figure.choice}")
        return told
    }

    /** What shows now, to look at: PROCRAFT_SCREENS=<folder>. */
    private fun look(name: String) {
        System.getenv("PROCRAFT_SCREENS")?.let { dir ->
            val image = compose.onRoot().captureToImage().asAndroidBitmap()
            File(dir, "poser-${image.width}x${image.height}-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    @Test
    fun theBodysBuildIsChosenAndSlid() {
        val told = screen(body.copy(part = null, partSliders = emptyList()))
        compose.onNodeWithText("Shape").performClick()
        look("build")
        for (name in listOf("Man", "Woman", "Simple", "Smooth")) compose.onNodeWithText(name).performClick()
        compose.onNodeWithText("Muscle").performTouchInput { down(center); repeat(8) { moveBy(Offset(20f, 0f)) }; up() }
        compose.onNodeWithText("Calves").performScrollTo().assertIsDisplayed()
        look("legs")
        compose.onNodeWithText("Reset shape").performScrollTo().performClick()
        assertEquals(
            listOf("REALISTIC_MAN", "REALISTIC_WOMAN", "SIMPLE", "SMOOTH", "slide 102", "let go", "build reset"),
            told.filterIndexed { i, a -> i == 0 || told[i - 1] != a },
        )
    }

    @Test
    fun lightsAreAddedColouredAndDraggedByTheirHandles() {
        val told = screen(body)
        compose.onNodeWithText("Lights").performClick()
        look("lights")
        for (name in listOf("Neon", "Light 1", "+ Spotlight")) compose.onNodeWithText(name).performClick()
        compose.onNodeWithText("On").performScrollTo().performClick()
        compose.onNodeWithText("Remove").performScrollTo().performClick()
        compose.onNodeWithContentDescription("Orange").performScrollTo().performClick()
        look("light-colour")
        compose.onNodeWithContentDescription("Hue").performScrollTo().performTouchInput { down(Offset(width * 0.2f, centerY)); repeat(6) { moveBy(Offset(width * 0.05f, 0f)) }; up() }
        compose.onNodeWithText("Shadows").performScrollTo().performClick()
        assertEquals(listOf("Neon", "light 0", "add SPOT", "1 false", "light off the list", "color ff9e54", "let go"), told.take(7))
        assertEquals("shadows false", told.last())
        assertEquals(true, told.drop(7).dropLast(1).any { it.startsWith("color ") })
        told.clear()
        // a handle takes the drag, the aim's too; beside them the figure is touched as ever
        compose.onRoot().performTouchInput { down(Offset(505f, 702f)); moveTo(Offset(540f, 760f)); moveTo(Offset(600f, 800f)); up() }
        assertEquals(listOf("light 0", "to 540 760 false", "to 600 800 false"), told)
        told.clear()
        compose.onRoot().performTouchInput { down(Offset(900f, 805f)); moveTo(Offset(800f, 805f)); up() }
        assertEquals(listOf("to 800 805 true"), told)
        told.clear()
        compose.onRoot().performTouchInput { down(Offset(300f, 1100f)); moveTo(Offset(400f, 1100f)); up() }
        assertEquals(emptyList<String>(), told)
    }

    @Test
    fun aWeaponGoesInAHandOrOnItsOwn() {
        val told = screen(body.copy(part = null, partSliders = emptyList()))
        compose.onAllNodesWithText("Weapons")[1].performClick()
        look("weapons")
        // one kind at a time
        compose.onNodeWithText("Sword").assertDoesNotExist()
        compose.onNodeWithText("Knives and swords").performClick()
        compose.onNodeWithText("Pistol").assertDoesNotExist()
        look("blades")
        compose.onNodeWithText("Sword").performClick()
        compose.onNodeWithText("On its own").performClick()
        compose.onNodeWithText("Pistols").performClick()
        compose.onNodeWithText("Pistol").performClick()
        assertEquals(listOf("Sword RIGHT_HAND", "Pistol LOOSE"), told)
    }

    @Test
    fun theWeaponChosenIsMovedCopiedAndTakenAway() {
        val told = screen(
            body.copy(
                choice = FigureChoice.WEAPONS, build = null, builds = emptyList(), surface = null, surfaces = emptyList(), buildGroups = emptyList(), presets = emptyList(), dots = emptyList(),
                places = listOf(WeaponPlace.LOOSE), weapon = FigureWeapon(WeaponPlace.LOOSE), weaponRoom = false,
                part = "Katana", partSliders = listOf(FigureSlider(40u, "Size", 0.5f, "100%")),
            ),
        )
        for (name in listOf("Shape", "Poses", "Mirror", "On its own")) compose.onNodeWithText(name).assertDoesNotExist()
        for (name in listOf("Turn around", "Copy", "Remove")) compose.onNodeWithText(name).performClick()
        // (no room for another)
        compose.onNodeWithText("Axes and hammers").performScrollTo().performClick()
        compose.onNodeWithText("Axe").performScrollTo().performClick()
        assertEquals(listOf("flip", "remove"), told)
    }

    @Test
    fun onATabletTheFiguresPosesAndSlidersAreAllThere() {
        val told = screen(body)
        for (name in listOf("Body", "Left hand", "Right hand", "Head", "Poses", "Jumping", "Left: Upper arm", "Bend", "Perspective")) {
            compose.onAllNodesWithText(name)[0].assertIsDisplayed()
        }
        compose.onNodeWithText("Head").performClick()
        compose.onNodeWithText("Running").performClick()
        compose.onNodeWithContentDescription("Undo").performClick()
        compose.onNodeWithContentDescription("Redo").performClick()
        compose.onNodeWithContentDescription("Add to the drawing").performClick()
        compose.onNodeWithText("Cancel").performClick()
        // (nothing to redo: that one is off)
        assertEquals(listOf("HEAD", "Running", "undo", "close true", "close false"), told)
        compose.onNodeWithText("Adjust").performClick()
        compose.onNodeWithText("Poses").assertDoesNotExist()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp-xhdpi")
    fun onANarrowScreenThePanelWaitsAndTheFiguresHaveARowOfTheirOwn() {
        screen(body)
        compose.onNodeWithText("Left hand").assertIsDisplayed()
        compose.onNodeWithText("Head").assertIsDisplayed()
        compose.onNodeWithContentDescription("Add to the drawing").assertIsDisplayed()
        compose.onNodeWithText("Poses").assertDoesNotExist()
        compose.onNodeWithText("Adjust").performClick()
        compose.onNodeWithText("Poses").assertExists()
    }

    @Test
    fun aModelHasNoPosesOrFigures() {
        screen(body.copy(choice = null, part = null, partSliders = emptyList(), presets = emptyList(), dots = emptyList(), build = null, places = emptyList()))
        compose.onNodeWithText("3D model").assertIsDisplayed()
        for (name in listOf("Poses", "Body", "Mirror", "Weapons", "Shape")) compose.onNodeWithText(name).assertDoesNotExist()
        compose.onNodeWithText("Reset").assertExists()
    }

    @Test
    fun theButtonIsOnTheBarWhereItFits() {
        for (width in 300..2000) {
            val fit = Pc.barFit(width.dp)
            val five = fit.needs + fit.button + fit.actionGap
            assertEquals("$width", five <= width.dp, Pc.poserFits(width.dp))
            assertEquals("$width", fit.needs - fit.margin * 2 + TopBarHalfEnd * 4 + (if (Pc.poserFits(width.dp)) fit.button + fit.actionGap else 0.dp), topBarHalfLength(true, width.dp) + topBarHalfLength(false, width.dp))
        }
        // on the user's tablet, held either way
        assertTrue(Pc.poserFits(1280.dp) && Pc.poserFits(800.dp))
        assertFalse(Pc.poserFits(360.dp))
    }
}

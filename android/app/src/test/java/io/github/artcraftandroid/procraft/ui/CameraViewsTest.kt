package io.github.artcraftandroid.procraft.ui

import android.view.Surface
import androidx.compose.ui.unit.IntSize
import kotlin.math.PI
import org.junit.Assert.assertEquals
import org.junit.Test

/** Where a face and a model go over what the cameras see. */
class CameraViewsTest {
    @Test
    fun aFaceIsShownAsInAMirrorFillingTheWindow() {
        // a sensor lying on its side: upright, 720 across and 1280 down, in a window as wide as it is tall
        val place = facePlace(1280, 720, 270, 360, 360)
        assertEquals(0.5f, place.scale, 1e-4f)
        assertEquals("its left is on the right", 360f, place.x(0f), 1e-3f)
        assertEquals(0f, place.x(720f), 1e-3f)
        // cut off evenly above and below
        assertEquals(180f, place.y(640f), 1e-3f)
        assertEquals(-140f, place.y(0f), 1e-3f)
    }

    @Test
    fun aPhotoIsWhatTheWindowShowsAtTheCamerasSize() {
        assertEquals(2320 to 2320, photoSize(3088, 2320, 90, IntSize(350, 350)))
        assertEquals(2320 to 1160, photoSize(3088, 2320, 270, IntSize(700, 350)))
        assertEquals(3088 to 1544, photoSize(3088, 2320, 0, IntSize(700, 350)))
        assertEquals(2320 to 3088, photoSize(3088, 2320, 90, IntSize.Zero))
    }

    @Test
    fun theModelIsSeenAsTheDeviceIsHeld() {
        val pose = RoomPose()
        // stood upright, looking level; then laid on its back, looking straight down
        pose.held(0f, 9.8f, 0f)
        assertEquals(0f, pose.above, 1e-4f)
        assertEquals(0f, pose.tipped, 1e-4f)
        repeat(200) { pose.held(0f, 0f, 9.8f) }
        assertEquals(PI.toFloat() / 2f, pose.above, 1e-2f)
        // tipped to its left, the model leans to the right of the screen to stay upright
        val leaning = RoomPose()
        leaning.held(5f, 5f, 0f)
        assertEquals(PI.toFloat() / 4f, leaning.tipped, 1e-3f)
        assertEquals(PI.toFloat() / 4f, leaning.apply { held(0f, 0f, 9.8f) }.tipped, 1e-3f)
    }

    @Test
    fun theModelIsGoneRoundAsTheCameraTurns() {
        val pose = RoomPose()
        val yaw = pose.yaw
        pose.looking(0f, 1f)
        assertEquals("where it first looks is the front", yaw, pose.yaw, 1e-5f)
        pose.looking(1f, 0f)
        assertEquals(yaw - PI.toFloat() / 2f, pose.yaw, 1e-4f)
        // across the back, the short way
        assertEquals(0.2f, turnBetween(PI.toFloat() - 0.1f, -PI.toFloat() + 0.1f), 1e-4f)
    }

    @Test
    fun theScreensDirectionsTurnWithIt() {
        assertEquals(1f to 2f, onScreen(1f, 2f, Surface.ROTATION_0))
        assertEquals(-2f to 1f, onScreen(1f, 2f, Surface.ROTATION_90))
        assertEquals(-1f to -2f, onScreen(1f, 2f, Surface.ROTATION_180))
        assertEquals(2f to -1f, onScreen(1f, 2f, Surface.ROTATION_270))
    }
}

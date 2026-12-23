package io.github.artcraftandroid.procraft.canvas

import java.io.File
import java.nio.ByteBuffer
import java.nio.FloatBuffer
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ln
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A face followed through frames, by networks that say what a test has them say. */
class FaceTrackingTest {
    private val mesh = FaceMesh.read(File("src/main/assets/face/mesh.txt").readLines().asSequence())

    /** A frame [w] by [h] upright, its red how far across a point is and its green how far down, as a sensor turned [degrees] has it. */
    private fun frame(w: Int, h: Int, degrees: Int): CameraFrame {
        val (fw, fh) = if (degrees % 180 != 0) h to w else w to h
        val stride = fw * 4 + 12
        val pixels = ByteBuffer.allocate(stride * fh)
        for (y in 0 until h) for (x in 0 until w) {
            val (fx, fy) = when (degrees) {
                90 -> y to fh - 1 - x
                180 -> fw - 1 - x to fh - 1 - y
                270 -> fw - 1 - y to x
                else -> x to y
            }
            pixels.put(fy * stride + fx * 4, (x * 255 / (w - 1)).toByte())
            pixels.put(fy * stride + fx * 4 + 1, (y * 255 / (h - 1)).toByte())
        }
        return CameraFrame(pixels, stride, fw, fh, degrees)
    }

    @Test
    fun aSquareOfAFrameIsReadTheSameHoweverTheSensorLies() {
        for (degrees in listOf(0, 90, 180, 270)) {
            val out = FloatBuffer.allocate(16 * 16 * 3)
            FaceTracker.sample(frame(120, 80, degrees), FaceSquare(60f, 40f, 40f, 0f), 16, out, 1f, 0f)
            fun at(x: Int, y: Int, k: Int) = out.get((y * 16 + x) * 3 + k)
            // the square's from 40 to 80 across and 20 to 60 down
            assertEquals("$degrees", (40 + 1.25f) * 255f / 119f, at(0, 0, 0), 3f)
            assertEquals("$degrees", (80 - 1.25f) * 255f / 119f, at(15, 0, 0), 3f)
            assertEquals("$degrees", (20 + 1.25f) * 255f / 79f, at(0, 0, 1), 4f)
            assertEquals("$degrees", (60 - 1.25f) * 255f / 79f, at(0, 15, 1), 4f)
        }
    }

    @Test
    fun aTurnedSquareTurnsWithTheFaceAndOffTheFrameIsBlack() {
        val out = FloatBuffer.allocate(16 * 16 * 3)
        // a quarter turn clockwise: the picture's top runs down the frame
        FaceTracker.sample(frame(120, 80, 0), FaceSquare(60f, 40f, 40f, PI.toFloat() / 2f), 16, out, 1f, 0f)
        assertTrue(out.get(15 * 3 + 1) > out.get(1) + 80f)
        assertTrue(out.get(0) > out.get(15 * 16 * 3) + 60f)
        FaceTracker.sample(frame(120, 80, 0), FaceSquare(0f, 0f, 40f, 0f), 16, out, 2f / 255f, -1f)
        assertEquals(-1f, out.get(0), 0f)
    }

    /** Networks that see a face where [at] says (upright pixels), or none. */
    private inner class Seeing(var at: FaceSquare?, val w: Int, val h: Int) : FaceNetworks {
        var looked = 0

        override fun find(picture: FloatBuffer, boxes: FloatBuffer, scores: FloatBuffer) {
            looked++
            for (i in 0 until FaceTracker.ANCHORS) scores.put(i, -20f)
            val face = at ?: return
            val side = maxOf(w, h).toFloat()
            // the anchor in the middle of the coarse grid
            val best = 512 + (4 * 8 + 4) * 6
            val (ax, ay) = FaceTracker.anchor(best)
            fun put(k: Int, v: Float) = boxes.put(best * 16 + k, v * 128f)
            put(0, (face.x - w / 2f) / side + 0.5f - ax)
            put(1, (face.y - h / 2f) / side + 0.5f - ay)
            put(2, face.side / side)
            put(3, face.side / side)
            // level eyes
            put(4, -0.05f)
            put(5, 0f)
            put(6, 0.05f)
            put(7, 0f)
            scores.put(best, ln(0.9f / 0.1f))
        }

        override fun mark(picture: FloatBuffer, points: FloatBuffer): Float {
            // the mesh laid flat, filling the middle of the square it is looked for in
            for (i in 0 until FaceMesh.POINTS) {
                points.put(i * 3, (mesh.places[i * 2] - 0.5f) * 256f / 1.5f + 128f)
                points.put(i * 3 + 1, (mesh.places[i * 2 + 1] - 0.5f) * 256f / 1.5f + 128f)
                points.put(i * 3 + 2, 0f)
            }
            return if (at == null) -3f else 5f
        }
    }

    @Test
    fun aFaceIsFoundOnceThenFollowedUntilItGoes() {
        val networks = Seeing(FaceSquare(70f, 45f, 40f, 0f), 120, 80)
        val tracker = FaceTracker(networks)
        val first = tracker.follow(frame(120, 80, 90), 1_000_000_000L)
        assertNotNull(first)
        // the nose's tip near the middle of where the face is
        assertEquals(70f, first!!.points[1 * 2], 1.5f)
        assertEquals(45f, first.points[1 * 2 + 1], 4f)
        assertNotNull(tracker.follow(frame(120, 80, 90), 1_033_000_000L))
        assertEquals("looked for in the whole frame once", 1, networks.looked)
        networks.at = null
        assertNull(tracker.follow(frame(120, 80, 90), 1_066_000_000L))
        assertNull(tracker.follow(frame(120, 80, 90), 1_100_000_000L))
        assertEquals(3, networks.looked)
    }

    @Test
    fun aStillFaceIsSteadyAndAMovingOneIsNotLeftBehind() {
        val steady = SteadyPoints(2)
        var shook = 0f
        for (k in 0 until 60) {
            val p = floatArrayOf(100f + if (k % 2 == 0) 0.5f else -0.5f, 50f)
            steady.follow(p, 200f, 1L + k * 33_000_000L)
            if (k > 20) shook = maxOf(shook, abs(p[0] - 100f))
        }
        assertTrue("$shook", shook < 0.3f)
        var behind = 0f
        for (k in 0 until 30) {
            val x = 100f + k * 12f
            val p = floatArrayOf(x, 50f)
            steady.follow(p, 200f, 1L + (60 + k) * 33_000_000L)
            if (k > 5) behind = maxOf(behind, x - p[0])
        }
        assertTrue("$behind", behind < 6f)
    }

    @Test
    fun theMeshCoversTheCanvasOpenAtTheEyesAndMouthAndHidesWhatFacesAway() {
        assertEquals(FaceMesh.POINTS * 2, mesh.places.size)
        assertEquals((898 - 46) * 3, mesh.triangles.size)
        assertTrue(mesh.places.all { it in 0f..1f })
        assertTrue(mesh.triangles.all { it in 0 until FaceMesh.POINTS })
        val into = ShortArray(mesh.triangles.size)
        val flat = Face(mesh.places.copyOf(), FloatArray(FaceMesh.POINTS))
        assertTrue(mesh.facing(flat, into) > mesh.triangles.size * 0.98)
        // seen from behind, none of it
        val behind = Face(FloatArray(mesh.places.size) { if (it % 2 == 0) 1f - mesh.places[it] else mesh.places[it] }, FloatArray(FaceMesh.POINTS))
        assertEquals(0, mesh.facing(behind, into))
        // the farthest drawn first
        val tipped = Face(mesh.places.copyOf(), FloatArray(FaceMesh.POINTS) { mesh.places[it * 2] * 100f })
        val n = mesh.facing(tipped, into)
        fun across(t: Int) = (0..2).map { mesh.places[into[t * 3 + it] * 2] }.sum()
        assertTrue(across(0) > across(n / 3 - 1) + 1f)
        assertEquals(4, mesh.marks(2048f, 2048f).size)
    }
}

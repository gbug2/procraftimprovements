package io.github.artcraftandroid.procraft.canvas

import android.content.res.AssetManager
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.sin

/**
 * A camera's frame: [rgba] pixels, [rowStride] bytes a row, [width] by [height] as the sensor gave
 * them, upright once turned [degrees] clockwise. Points are given on the frame turned upright.
 */
class CameraFrame(val rgba: ByteBuffer, val rowStride: Int, val width: Int, val height: Int, val degrees: Int) {
    private val sideways = degrees % 180 != 0
    val uprightWidth = if (sideways) height else width
    val uprightHeight = if (sideways) width else height
}

/** A square on an upright frame: its middle, its side, and how far it is turned clockwise (radians). */
data class FaceSquare(val x: Float, val y: Float, val side: Float, val turn: Float)

/** A face on an upright frame: across and down for each of [FaceMesh.POINTS] points, and how far back each is (pixels). */
class Face(val points: FloatArray, val depths: FloatArray)

/** The two networks that find a face, their numbers in and out as the models keep them. */
interface FaceNetworks {
    /** The faces in a [FaceTracker.FINDER_SIDE] square picture: 16 numbers for each anchor, and how sure each is. */
    fun find(picture: FloatBuffer, boxes: FloatBuffer, scores: FloatBuffer)

    /** The points of the face in a [FaceTracker.MARKER_SIDE] square picture; how sure it is a face (over 0: it is). */
    fun mark(picture: FloatBuffer, points: FloatBuffer): Float
}

/**
 * Follows one face through a camera's frames: looked for in the whole frame, then, once found,
 * around where it was in the frame before (much quicker). The networks and the numbers here are
 * MediaPipe's Face Landmarker's (Apache License 2.0), run on the device alone.
 */
class FaceTracker(private val networks: FaceNetworks) {
    private val finderIn = floats(FINDER_SIDE * FINDER_SIDE * 3)
    private val markerIn = floats(MARKER_SIDE * MARKER_SIDE * 3)
    private val boxes = floats(ANCHORS * BOX_NUMBERS)
    private val scores = floats(ANCHORS)
    private val marks = floats(MARKED_POINTS * 3)
    private var at: FaceSquare? = null
    private val steady = SteadyPoints(FaceMesh.POINTS * 2)

    /** The face in [frame], taken [nanos] on the clock; none if no face is seen. */
    fun follow(frame: CameraFrame, nanos: Long): Face? {
        // one lost where it was is looked for once more in the whole frame
        val face = at?.let { mark(frame, it) } ?: find(frame)?.let { mark(frame, it) }
        if (face == null) {
            at = null
            steady.forget()
            return null
        }
        at = around(face.points)
        steady.follow(face.points, at?.side ?: 1f, nanos)
        return face
    }

    private fun find(frame: CameraFrame): FaceSquare? {
        val side = max(frame.uprightWidth, frame.uprightHeight).toFloat()
        val whole = FaceSquare(frame.uprightWidth / 2f, frame.uprightHeight / 2f, side, 0f)
        sample(frame, whole, FINDER_SIDE, finderIn, 2f / 255f, -1f)
        boxes.rewind()
        scores.rewind()
        networks.find(finderIn, boxes, scores)
        return likeliest(boxes, scores)?.let { onFrame(it, whole) }
    }

    private fun mark(frame: CameraFrame, square: FaceSquare): Face? {
        sample(frame, square, MARKER_SIDE, markerIn, 1f / 255f, 0f)
        marks.rewind()
        if (networks.mark(markerIn, marks) <= 0f) return null
        val scale = square.side / MARKER_SIDE
        val (c, s) = cos(square.turn) to sin(square.turn)
        val points = FloatArray(FaceMesh.POINTS * 2)
        val depths = FloatArray(FaceMesh.POINTS)
        for (i in 0 until FaceMesh.POINTS) {
            val x = (marks.get(i * 3) - MARKER_SIDE / 2f) * scale
            val y = (marks.get(i * 3 + 1) - MARKER_SIDE / 2f) * scale
            points[i * 2] = square.x + x * c - y * s
            points[i * 2 + 1] = square.y + x * s + y * c
            depths[i] = marks.get(i * 3 + 2) * scale
        }
        return Face(points, depths).takeIf { points.all { p -> p.isFinite() } }
    }

    companion object {
        const val FINDER_SIDE = 128
        const val MARKER_SIDE = 256
        const val ANCHORS = 896

        /** The numbers for each anchor: a box (its middle, width and height), then six points of the face. */
        const val BOX_NUMBERS = 16

        /** The network marks the irises too, after the mesh's points. */
        const val MARKED_POINTS = 478

        /** The room taken round a face: half as much again as it fills. */
        private const val ROOM = 1.5f
        private const val LEAST_SURE = 0.5f

        // the outer corners of the eyes, on the left and the right of an upright face
        private const val EYE_LEFT = 33
        private const val EYE_RIGHT = 263

        private fun floats(n: Int): FloatBuffer = ByteBuffer.allocateDirect(n * 4).order(ByteOrder.nativeOrder()).asFloatBuffer()

        /** Where anchor [i] is, 0..1: two in each cell of a 16 by 16 grid, then six in each of an 8 by 8 one. */
        internal fun anchor(i: Int): Pair<Float, Float> {
            val (cell, grid) = if (i < 512) i / 2 to 16 else (i - 512) / 6 to 8
            return (cell % grid + 0.5f) / grid to (cell / grid + 0.5f) / grid
        }

        /** The likeliest face's square on the finder's picture (0..1), turned as its eyes are level; none sure enough. */
        internal fun likeliest(boxes: FloatBuffer, scores: FloatBuffer): FaceSquare? {
            val best = (0 until ANCHORS).maxByOrNull { scores.get(it) } ?: return null
            if (1f / (1f + exp(-scores.get(best))) < LEAST_SURE) return null
            val (ax, ay) = anchor(best)
            fun number(k: Int) = boxes.get(best * BOX_NUMBERS + k) / FINDER_SIDE
            val turn = atan2(number(7) - number(5), number(6) - number(4))
            return FaceSquare(number(0) + ax, number(1) + ay, max(number(2), number(3)) * ROOM, turn)
        }

        private fun onFrame(square: FaceSquare, whole: FaceSquare) = FaceSquare(
            whole.x + (square.x - 0.5f) * whole.side, whole.y + (square.y - 0.5f) * whole.side, square.side * whole.side, square.turn,
        )

        /** The square to look for the face in next, from its [points] now. */
        internal fun around(points: FloatArray): FaceSquare {
            var (left, top) = Float.MAX_VALUE to Float.MAX_VALUE
            var (right, bottom) = -Float.MAX_VALUE to -Float.MAX_VALUE
            for (i in points.indices step 2) {
                left = minOf(left, points[i])
                right = maxOf(right, points[i])
                top = minOf(top, points[i + 1])
                bottom = maxOf(bottom, points[i + 1])
            }
            val turn = atan2(points[EYE_RIGHT * 2 + 1] - points[EYE_LEFT * 2 + 1], points[EYE_RIGHT * 2] - points[EYE_LEFT * 2])
            return FaceSquare((left + right) / 2f, (top + bottom) / 2f, max(right - left, bottom - top) * ROOM, turn)
        }

        /**
         * [square] of [frame] as a picture [n] pixels square, into [out]: red, green and blue each
         * times [scale] plus [add], black off the frame.
         */
        internal fun sample(frame: CameraFrame, square: FaceSquare, n: Int, out: FloatBuffer, scale: Float, add: Float) {
            val step = square.side / n
            val (c, s) = cos(square.turn) * step to sin(square.turn) * step
            // the picture's top left pixel's middle, and a step across and down it, on the upright frame
            val from = -n / 2f + 0.5f
            val x0 = square.x + from * c - from * s
            val y0 = square.y + from * s + from * c
            // then on the frame as the sensor gave it
            val (w, h) = frame.width.toFloat() to frame.height.toFloat()
            val at = FloatArray(6)
            when (frame.degrees) {
                90 -> floatArrayOf(y0, h - x0, s, -c, c, s)
                180 -> floatArrayOf(w - x0, h - y0, -c, -s, s, -c)
                270 -> floatArrayOf(w - y0, x0, -s, c, -c, -s)
                else -> floatArrayOf(x0, y0, c, s, -s, c)
            }.copyInto(at)
            out.rewind()
            val pixels = frame.rgba
            for (j in 0 until n) {
                for (i in 0 until n) {
                    val fx = at[0] + i * at[2] + j * at[4] - 0.5f
                    val fy = at[1] + i * at[3] + j * at[5] - 0.5f
                    if (fx < -0.5f || fy < -0.5f || fx > w - 0.5f || fy > h - 0.5f) {
                        repeat(3) { out.put(add) }
                        continue
                    }
                    val px = fx.coerceIn(0f, w - 1f)
                    val py = fy.coerceIn(0f, h - 1f)
                    val (ix, iy) = px.toInt() to py.toInt()
                    val (tx, ty) = px - ix to py - iy
                    val right = if (ix + 1 < frame.width) 4 else 0
                    val down = if (iy + 1 < frame.height) frame.rowStride else 0
                    val p = iy * frame.rowStride + ix * 4
                    for (k in 0 until 3) {
                        val a = (pixels.get(p + k).toInt() and 0xFF) * (1f - tx) + (pixels.get(p + right + k).toInt() and 0xFF) * tx
                        val b = (pixels.get(p + down + k).toInt() and 0xFF) * (1f - tx) + (pixels.get(p + down + right + k).toInt() and 0xFF) * tx
                        out.put((a * (1f - ty) + b * ty) * scale + add)
                    }
                }
            }
            out.rewind()
        }
    }
}

/**
 * Points followed steadily: still, they are smoothed hard, so paint doesn't tremble on a still
 * face; moving, hardly at all, so it doesn't trail behind (the "one euro" filter).
 */
internal class SteadyPoints(count: Int) {
    private val kept = FloatArray(count)
    private val speeds = FloatArray(count)
    private var last = 0L

    fun forget() {
        last = 0L
    }

    /** [points], of something [size] pixels large at [nanos], steadied in place. */
    fun follow(points: FloatArray, size: Float, nanos: Long) {
        val seconds = (nanos - last) / 1e9f
        if (last == 0L || seconds <= 0f || seconds > LONGEST_GAP) {
            points.copyInto(kept)
            speeds.fill(0f)
            last = nanos
            return
        }
        last = nanos
        val speedShare = share(SPEED_CUTOFF, seconds)
        for (i in points.indices) {
            // in sizes of the thing a second, so a face near or far is steadied alike
            val speed = (points[i] - kept[i]) / seconds / max(size, 1f)
            speeds[i] += speedShare * (speed - speeds[i])
            kept[i] += share(STILL_CUTOFF + FOLLOW * abs(speeds[i]), seconds) * (points[i] - kept[i])
            points[i] = kept[i]
        }
    }

    private fun share(cutoff: Float, seconds: Float): Float = 1f / (1f + 1f / (2f * PI.toFloat() * cutoff * seconds))

    private companion object {
        const val STILL_CUTOFF = 0.5f
        const val FOLLOW = 80f
        const val SPEED_CUTOFF = 1f
        const val LONGEST_GAP = 0.5f
    }
}

/** The face's surface: where each point lies on the canvas (0..1, across and down), and its triangles, open at the eyes and mouth. */
class FaceMesh(val places: FloatArray, val triangles: ShortArray) {
    /** The triangles facing the camera, the farthest first: what a face shows of its paint. Written to [into]; how many numbers. */
    fun facing(face: Face, into: ShortArray): Int {
        val order = LongArray(triangles.size / 3)
        var n = 0
        for (t in order.indices) {
            val (a, b, c) = Triple(triangles[t * 3].toInt(), triangles[t * 3 + 1].toInt(), triangles[t * 3 + 2].toInt())
            // seen from its back, a triangle goes round the other way than it does on the canvas
            if (turning(face.points, a, b, c) * turning(places, a, b, c) <= 0f) continue
            val depth = face.depths[a] + face.depths[b] + face.depths[c]
            order[n++] = ((-depth * DEPTH_STEPS).toLong() shl 16) or t.toLong()
        }
        order.sort(0, n)
        for (k in 0 until n) {
            val t = (order[k] and 0xFFFF).toInt()
            triangles.copyInto(into, k * 3, t * 3, t * 3 + 3)
        }
        return n * 3
    }

    /** The marks on the canvas for an artwork [width] by [height]: the eyes, the nose and the mouth, each a line of points. */
    fun marks(width: Float, height: Float): List<FloatArray> = MARKS.map { line ->
        FloatArray(line.size * 2) { k -> if (k % 2 == 0) places[line[k / 2] * 2] * width else places[line[k / 2] * 2 + 1] * height }
    }

    companion object {
        const val POINTS = 468
        private const val DEPTH_STEPS = 16f

        private fun turning(p: FloatArray, a: Int, b: Int, c: Int): Float =
            (p[b * 2] - p[a * 2]) * (p[c * 2 + 1] - p[a * 2 + 1]) - (p[b * 2 + 1] - p[a * 2 + 1]) * (p[c * 2] - p[a * 2])

        private val MARKS = listOf(
            intArrayOf(33, 246, 161, 160, 159, 158, 157, 173, 133, 155, 154, 153, 145, 144, 163, 7, 33),
            intArrayOf(263, 466, 388, 387, 386, 385, 384, 398, 362, 382, 381, 380, 374, 373, 390, 249, 263),
            intArrayOf(193, 122, 196, 236, 198, 129, 98, 97, 2, 326, 327, 358, 420, 456, 419, 351, 417),
            intArrayOf(61, 185, 40, 39, 37, 0, 267, 269, 270, 409, 291, 375, 321, 405, 314, 17, 84, 181, 91, 146, 61),
        )

        /** The mesh as its file has it: "v" and where a point lies, "f" and a triangle's three points. */
        fun read(lines: Sequence<String>): FaceMesh {
            val places = ArrayList<Float>(POINTS * 2)
            val triangles = ArrayList<Short>()
            for (line in lines) {
                val parts = line.split(' ')
                when (parts[0]) {
                    "v" -> parts.drop(1).mapTo(places) { it.toFloat() }
                    "f" -> parts.drop(1).mapTo(triangles) { it.toShort() }
                }
            }
            return FaceMesh(places.toFloatArray(), triangles.toShortArray())
        }

        fun read(assets: AssetManager): FaceMesh = assets.open("face/mesh.txt").bufferedReader().useLines(::read)
    }
}

/** [FaceNetworks] run by TensorFlow Lite on the processor's quick cores, from the app's own files. */
class LiteFaceNetworks(assets: AssetManager) : FaceNetworks, AutoCloseable {
    private val finder = open(assets, "face/face_detector.tflite")
    private val marker = runCatching { open(assets, "face/face_landmarks_detector.tflite") }.getOrElse {
        finder.close()
        throw it
    }
    private val sure = ByteBuffer.allocateDirect(4).order(ByteOrder.nativeOrder()).asFloatBuffer()

    override fun find(picture: FloatBuffer, boxes: FloatBuffer, scores: FloatBuffer) =
        finder.runForMultipleInputsOutputs(arrayOf(picture), mapOf(0 to boxes, 1 to scores))

    override fun mark(picture: FloatBuffer, points: FloatBuffer): Float {
        sure.rewind()
        marker.runForMultipleInputsOutputs(arrayOf(picture), mapOf(0 to points, 1 to sure))
        return sure.get(0)
    }

    override fun close() {
        finder.close()
        marker.close()
    }

    private companion object {
        const val THREADS = 2

        fun open(assets: AssetManager, name: String): org.tensorflow.lite.Interpreter {
            val bytes = assets.open(name).use { it.readBytes() }
            val model = ByteBuffer.allocateDirect(bytes.size).order(ByteOrder.nativeOrder()).put(bytes)
            model.rewind()
            return org.tensorflow.lite.Interpreter(model, org.tensorflow.lite.Interpreter.Options().setNumThreads(THREADS))
        }
    }
}

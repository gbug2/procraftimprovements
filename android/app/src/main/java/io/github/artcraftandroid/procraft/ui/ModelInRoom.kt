package io.github.artcraftandroid.procraft.ui

import android.graphics.Bitmap
import android.graphics.Matrix
import android.graphics.Paint
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.view.Surface
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCaptureException
import androidx.camera.core.ImageProxy
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import io.github.artcraftandroid.procraft.AppLog
import io.github.artcraftandroid.procraft.canvas.CanvasViewModel
import io.github.artcraftandroid.procraft.tr
import java.io.File
import kotlin.math.PI
import kotlin.math.asin
import kotlin.math.atan2
import kotlin.math.hypot
import kotlin.math.sqrt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val TAG = "ModelInRoom"

/** The model's picture, pixels a side: while it moves (made anew each time), and once it is still. */
private const val MOVING_SIDE = 640
private const val STILL_SIDE = 1600
private const val STILL_AFTER_MS = 180L

/** The model's picture across the view's shorter side as it opens, and how much smaller or larger it goes. */
private const val FIRST_SHARE = 0.9f
private val SHARES = 0.15f..4f

/** A finger dragged across the view's shorter side turns the model this far (radians). */
private const val TURN_ACROSS = PI.toFloat() * 1.2f

/** How much of each new reading of how the device is held is taken: the rest is trembling. */
private const val STEADY = 0.12f

/** How far from level the camera looks (0: level, 1: straight down) past which its bearing says nothing. */
private const val LEAST_BEARING = 0.2f

/**
 * Where the model stands over the camera's picture, and how it is turned: as the device is held (it
 * is seen from above as the camera looks down on it, stays upright as the device tips, and with a
 * gyroscope is gone round as the device turns), and as the fingers put it.
 */
@Stable
internal class RoomPose {
    var turned by mutableFloatStateOf(0.4f)
    var raised by mutableFloatStateOf(0f)
    var share by mutableFloatStateOf(FIRST_SHARE)
    var moved by mutableStateOf(Offset.Zero)

    /** As the device is held: how far above the model the camera is, how far round it, and tipped aside (radians). */
    var above by mutableFloatStateOf(0.3f)
        private set
    var round by mutableFloatStateOf(0f)
        private set
    var tipped by mutableFloatStateOf(0f)
        private set
    private var begun = false
    private var bearing: Float? = null

    val yaw get() = turned + round
    val pitch get() = (above + raised).coerceIn(-HALF_TURN / 2f, HALF_TURN / 2f)

    /** Held with ([x], [y], [z]) up, in the screen's own directions: right, up, and out of it. */
    fun held(x: Float, y: Float, z: Float) {
        val long = sqrt(x * x + y * y + z * z)
        if (long < 1e-3f) return
        val share = if (begun) STEADY else 1f
        begun = true
        above += (asin((z / long).coerceIn(-1f, 1f)) - above) * share
        // (lying flat, no side of it is up)
        if (hypot(x, y) / long > LEAST_BEARING) tipped += turnBetween(tipped, atan2(x, y)) * share
    }

    /** The camera looks [east] and [north], of a length of 1 with how far down: gone round the model as it turns. */
    fun looking(east: Float, north: Float) {
        if (hypot(east, north) < LEAST_BEARING) return
        val now = atan2(east, north)
        bearing?.let { round -= turnBetween(it, now) }
        bearing = now
    }

    /** As it opened, but for how the device is held. */
    fun reset() {
        turned = 0.4f
        raised = 0f
        share = FIRST_SHARE
        moved = Offset.Zero
        round = 0f
    }
}

private const val HALF_TURN = PI.toFloat()

/** The shorter way round from [a] to [b], radians. */
internal fun turnBetween(a: Float, b: Float): Float {
    var d = (b - a) % (2f * HALF_TURN)
    if (d > HALF_TURN) d -= 2f * HALF_TURN
    if (d < -HALF_TURN) d += 2f * HALF_TURN
    return d
}

/** ([x], [y]) in the device's own directions, in its screen's as it is turned ([rotation], a [Surface] rotation). */
internal fun onScreen(x: Float, y: Float, rotation: Int): Pair<Float, Float> = when (rotation) {
    Surface.ROTATION_90 -> -y to x
    Surface.ROTATION_180 -> -x to -y
    Surface.ROTATION_270 -> y to -x
    else -> x to y
}

/**
 * The model over what the back camera sees, as if it stood in the room. The device's own sensors
 * say how it is held, so it works with no gyroscope and without Google's AR services; the model isn't
 * fixed to a place in the room. A finger turns it, two move, size and tip it; the shutter takes a photo to share.
 */
@Composable
internal fun ModelInRoom(vm: CanvasViewModel, onClose: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val pose = remember { RoomPose() }
    val photo = remember { ImageCapture.Builder().build() }
    var seen by remember { mutableStateOf(IntSize.Zero) }
    var model by remember { mutableStateOf<Bitmap?>(null) }
    var taking by remember { mutableStateOf(false) }
    HeldAs(pose)
    // made anew as it turns, quickly; sharp once it is still
    LaunchedEffect(pose) {
        snapshotFlow { Triple(quarterDegrees(pose.yaw), quarterDegrees(pose.pitch), (pose.share * minOf(seen.width, seen.height)).toInt()) }.conflate().collectLatest { (_, _, side) ->
            if (side <= 0) return@collectLatest
            // (one begun is finished: cut short, a model turned without a stop would never show)
            withContext(kotlinx.coroutines.NonCancellable) { vm.modelOverCamera(pose.yaw, pose.pitch, side.coerceIn(1, MOVING_SIDE))?.let { model = it } }
            if (side <= MOVING_SIDE) return@collectLatest
            kotlinx.coroutines.delay(STILL_AFTER_MS)
            vm.modelOverCamera(pose.yaw, pose.pitch, side.coerceAtMost(STILL_SIDE))?.let { model = it }
        }
    }
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Box(Modifier.fillMaxSize().background(Color.Black).onSizeChanged { seen = it }.pointerInput(pose) { roomTouches(pose) }) {
            CameraView(
                seen, Modifier.fillMaxSize(), photo = photo,
                onNone = {
                    vm.message = tr("The camera can't be used now.")
                    onClose()
                },
            )
            Canvas(Modifier.fillMaxSize()) {
                model?.let { m -> drawIntoCanvas { it.nativeCanvas.drawBitmap(m, roomPlace(pose, m, size.width, size.height), RoomPaint) } }
            }
            Row(
                Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(bottom = 24.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(28.dp),
            ) {
                CameraButton(tr("Close"), onClose)
                Shutter(enabled = model != null && !taking) {
                    taking = true
                    photo.takePicture(ContextCompat.getMainExecutor(context), object : ImageCapture.OnImageCapturedCallback() {
                        override fun onCaptureSuccess(image: ImageProxy) {
                            scope.launch {
                                val made = model?.let { m -> withContext(Dispatchers.Default) { runCatching { roomPhoto(context.cacheDir, image, m, pose, seen) }.onFailure { AppLog.e(TAG, "a photo of the model", it) }.getOrNull() } }
                                image.close()
                                taking = false
                                if (made == null) vm.message = tr("The photo couldn't be taken.") else shareFile(context, made, "image/jpeg")
                            }
                        }

                        override fun onError(exception: ImageCaptureException) {
                            AppLog.e(TAG, "taking a photo of the model", exception)
                            taking = false
                            vm.message = tr("The photo couldn't be taken.")
                        }
                    })
                }
                CameraButton(tr("Reset"), pose::reset)
            }
        }
    }
}

private val RoomPaint by lazy { Paint(Paint.FILTER_BITMAP_FLAG) }

private fun quarterDegrees(radians: Float): Int = Math.round(radians * 4f * 180f / HALF_TURN)

/** Where the model's square picture goes on a view [width] by [height]. */
private fun roomPlace(pose: RoomPose, model: Bitmap, width: Float, height: Float) = Matrix().apply {
    val side = pose.share * minOf(width, height)
    postTranslate(-model.width / 2f, -model.height / 2f)
    postScale(side / model.width, side / model.height)
    postRotate(pose.tipped * 180f / HALF_TURN)
    postTranslate(width / 2f + pose.moved.x, height / 2f + pose.moved.y)
}

/** [image] of the camera with [model] over it as the view, [seen] large, shows them, as a file to share. */
private fun roomPhoto(cache: File, image: ImageProxy, model: Bitmap, pose: RoomPose, seen: IntSize): File {
    val taken = image.toBitmap()
    val degrees = image.imageInfo.rotationDegrees
    val (w, h) = photoSize(taken.width, taken.height, degrees, seen)
    val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    val canvas = android.graphics.Canvas(out)
    canvas.drawBitmap(
        taken,
        Matrix().apply {
            postTranslate(-taken.width / 2f, -taken.height / 2f)
            postRotate(degrees.toFloat())
            postTranslate(w / 2f, h / 2f)
        },
        RoomPaint,
    )
    // laid out as on the view, that many times larger
    canvas.scale(w / seen.width.toFloat(), h / seen.height.toFloat())
    canvas.drawBitmap(model, roomPlace(pose, model, seen.width.toFloat(), seen.height.toFloat()), RoomPaint)
    val name = java.text.SimpleDateFormat("yyyyMMdd-HHmmss", java.util.Locale.ROOT).format(java.util.Date())
    val file = File(File(cache, "exports").apply { mkdirs() }, "Model-$name.jpg")
    file.outputStream().use { out.compress(Bitmap.CompressFormat.JPEG, 95, it) }
    return file
}

/** One finger turns the model; two move it, size it by how far apart they are, and none of it reaches the canvas. */
private suspend fun PointerInputScope.roomTouches(pose: RoomPose) = awaitEachGesture {
    awaitFirstDown(requireUnconsumed = true)
    var shared = false
    while (true) {
        val e = awaitPointerEvent()
        val down = e.changes.filter { it.pressed && it.previousPressed }
        if (e.changes.none { it.pressed }) break
        if (down.size == 1 && !shared) {
            val by = down[0].position - down[0].previousPosition
            val across = TURN_ACROSS / minOf(size.width, size.height).coerceAtLeast(1)
            pose.turned -= by.x * across
            pose.raised = (pose.raised + by.y * across).coerceIn(-HALF_TURN / 2f, HALF_TURN / 2f)
        } else if (down.size >= 2) {
            shared = true
            val (a, b) = down
            val apartBefore = (a.previousPosition - b.previousPosition).getDistance()
            val apart = (a.position - b.position).getDistance()
            if (apartBefore > 1f) pose.share = (pose.share * apart / apartBefore).coerceIn(SHARES)
            pose.moved += (a.position + b.position - a.previousPosition - b.previousPosition) / 2f
        }
        e.changes.forEach { it.consume() }
    }
}

/** [pose] follows how the device is held while this shows. */
@Composable
private fun HeldAs(pose: RoomPose) {
    val context = LocalContext.current
    val view = LocalView.current
    DisposableEffect(pose) {
        val sensors = context.getSystemService(SensorManager::class.java)
        val turning = sensors?.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR)
        val weight = sensors?.getDefaultSensor(Sensor.TYPE_GRAVITY) ?: sensors?.getDefaultSensor(Sensor.TYPE_ACCELEROMETER)
        val matrix = FloatArray(9)
        val listener = object : SensorEventListener {
            override fun onSensorChanged(event: SensorEvent) {
                val v = event.values
                val rotation = view.display?.rotation ?: Surface.ROTATION_0
                if (event.sensor.type == Sensor.TYPE_GAME_ROTATION_VECTOR) {
                    SensorManager.getRotationMatrixFromVector(matrix, v)
                    // (its last row is which way is up; its last column, out of the screen, is away from what the camera sees)
                    val (x, y) = onScreen(matrix[6], matrix[7], rotation)
                    pose.held(x, y, matrix[8])
                    pose.looking(-matrix[2], -matrix[5])
                } else {
                    val (x, y) = onScreen(v[0], v[1], rotation)
                    pose.held(x, y, v[2])
                }
            }

            override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit
        }
        (turning ?: weight)?.let { sensors?.registerListener(listener, it, SensorManager.SENSOR_DELAY_GAME) }
        onDispose { sensors?.unregisterListener(listener) }
    }
}

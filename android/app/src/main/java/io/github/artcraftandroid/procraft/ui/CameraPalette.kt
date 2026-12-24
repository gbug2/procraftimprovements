package io.github.artcraftandroid.procraft.ui

import android.os.SystemClock
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.UseCaseGroup
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import io.github.artcraftandroid.procraft.AppLog
import io.github.artcraftandroid.procraft.core.PaletteArea
import io.github.artcraftandroid.procraft.core.livePalette
import io.github.artcraftandroid.procraft.tr
import java.nio.ByteBuffer
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

private const val TAG = "CameraPalette"

/** The swatches follow what the camera sees this often: often enough to look live, seldom enough to stay cool. */
private const val SWATCHES_EVERY_MS = 120L

/** The longer side of the small picture the swatches are made from, pixels. */
internal const val LIVE_PICTURE_SIDE = 160

private const val ACROSS = 10
private const val DOWN = 3

/**
 * What the camera sees over the whole screen, a palette of it over the middle, live: Visual, each
 * swatch the colour right behind it, or Indexed, the main colours of all that is seen. The shutter
 * keeps the swatches as they are ([onKeep]) and closes; [onNone] with no camera to use.
 */
@Composable
internal fun CameraPalette(onKeep: (List<Int>) -> Unit, onNone: () -> Unit, onClose: () -> Unit) {
    var visual by remember { mutableStateOf(true) }
    var swatches by remember { mutableStateOf<List<Int>>(emptyList()) }
    var seen by remember { mutableStateOf(IntSize.Zero) }
    var over by remember { mutableStateOf(Rect.Zero) }
    // (when the swatches were last made, on the camera's own thread)
    val last = remember { longArrayOf(0L) }
    val main = ContextCompat.getMainExecutor(LocalContext.current)
    val area = if (visual && seen.width > 0 && seen.height > 0) paletteArea(over, seen) else null
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black), contentAlignment = Alignment.Center) {
            CameraView(
                seen,
                Modifier.fillMaxSize().onSizeChanged { seen = it },
                analyse = { image, mirrored ->
                    val now = SystemClock.elapsedRealtime()
                    if (now - last[0] >= SWATCHES_EVERY_MS) {
                        last[0] = now
                        val small = image.small(mirrored)
                        val made = runCatching { livePalette(small.argb, small.width.toUInt(), area).map { it.toInt() } }.getOrNull()
                        if (!made.isNullOrEmpty()) main.execute { swatches = made }
                    }
                },
                onNone = {
                    onNone()
                    onClose()
                },
            )
            // the buttons at the palette's right, or under it where there is no room beside it
            val beside = maxWidth >= 640.dp
            val cell = if (beside) minOf(56.dp, (maxWidth - 260.dp) / ACROSS) else (maxWidth - 32.dp) / ACROSS
            val palette = @Composable { LiveSwatches(swatches, cell, Modifier.onGloballyPositioned { over = it.boundsInRoot() }) }
            val shutter = @Composable {
                Shutter(enabled = swatches.isNotEmpty()) {
                    onKeep(swatches)
                    onClose()
                }
            }
            val mode = @Composable { CameraButton(if (visual) tr("Visual") else tr("Indexed")) { visual = !visual } }
            val cancel = @Composable { CameraButton(tr("Cancel"), onClose) }
            if (beside) {
                palette()
                Column(
                    Modifier.align(Alignment.CenterEnd).safeDrawingPadding().padding(end = 20.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(28.dp),
                ) {
                    cancel()
                    shutter()
                    mode()
                }
            } else {
                palette()
                Row(
                    Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(bottom = 24.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(24.dp),
                ) {
                    cancel()
                    shutter()
                    mode()
                }
            }
        }
    }
}

/** Where the palette, at [over] on a view [seen] large, lies over it, 0..1. */
internal fun paletteArea(over: Rect, seen: IntSize) =
    PaletteArea(over.left / seen.width, over.top / seen.height, over.right / seen.width, over.bottom / seen.height)

@Composable
private fun LiveSwatches(swatches: List<Int>, cell: Dp, modifier: Modifier) {
    val shape = RoundedCornerShape(12.dp)
    Column(modifier.clip(shape).border(1.5.dp, Color.White.copy(alpha = 0.85f), shape)) {
        for (row in 0 until DOWN) {
            Row {
                for (column in 0 until ACROSS) {
                    val rgb = swatches.getOrNull(row * ACROSS + column)
                    Box(Modifier.size(cell).background(rgb?.let { Color(0xFF000000.toInt() or it) } ?: Color.Black.copy(alpha = 0.25f)))
                }
            }
        }
    }
}

@Composable
internal fun CameraButton(label: String, onClick: () -> Unit) {
    Box(
        Modifier.height(44.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.55f)).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 20.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, color = Color.White, fontSize = 17.sp, maxLines = 1)
    }
}

@Composable
internal fun Shutter(enabled: Boolean, onClick: () -> Unit) {
    val name = tr("Shutter")
    Box(
        Modifier.size(72.dp).semantics { contentDescription = name }.clip(CircleShape).border(4.dp, Color.White, CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(8.dp).background(Color.White.copy(alpha = if (enabled) 1f else 0.4f), CircleShape),
    )
}

/**
 * The back camera (else the front) over the view, let go as this leaves. Its frames go to [analyse]
 * on a thread of their own, cut off as on screen, and whether they are to be flipped across; [photo]
 * takes pictures of what it sees. [onNone] with no camera to use.
 */
@Composable
internal fun CameraView(seen: IntSize, modifier: Modifier, onNone: () -> Unit, photo: ImageCapture? = null, analyse: ((ImageProxy, Boolean) -> Unit)? = null) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val making by rememberUpdatedState(analyse)
    val none by rememberUpdatedState(onNone)
    val view = remember {
        PreviewView(context).apply {
            scaleType = PreviewView.ScaleType.FILL_CENTER
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
        }
    }
    AndroidView({ view }, modifier)
    // set up again as the view changes size (the tablet turned): what is cut off changes with it
    DisposableEffect(owner, seen) {
        if (seen == IntSize.Zero) return@DisposableEffect onDispose {}
        val main = ContextCompat.getMainExecutor(context)
        val worker = Executors.newSingleThreadExecutor()
        val gone = AtomicBoolean(false)
        var cameras: ProcessCameraProvider? = null
        val opening = ProcessCameraProvider.getInstance(context)
        opening.addListener({
            if (gone.get()) return@addListener
            val bound = runCatching {
                val provider = opening.get().also { cameras = it }
                val front = !provider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)
                val turned = view.display?.rotation ?: android.view.Surface.ROTATION_0
                val preview = Preview.Builder().setTargetRotation(turned).build().also { it.surfaceProvider = view.surfaceProvider }
                val group = UseCaseGroup.Builder().addUseCase(preview)
                if (making != null) {
                    val analysis = ImageAnalysis.Builder().setTargetRotation(turned)
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .setOutputImageFormat(ImageAnalysis.OUTPUT_IMAGE_FORMAT_RGBA_8888).build()
                    analysis.setAnalyzer(worker) { image -> image.use { if (!gone.get()) making?.invoke(it, front) } }
                    group.addUseCase(analysis)
                }
                photo?.let {
                    it.targetRotation = turned
                    group.addUseCase(it)
                }
                view.getViewPort(turned)?.let(group::setViewPort)
                provider.unbindAll()
                provider.bindToLifecycle(owner, if (front) CameraSelector.DEFAULT_FRONT_CAMERA else CameraSelector.DEFAULT_BACK_CAMERA, group.build())
            }
            bound.onFailure {
                AppLog.e(TAG, "opening the camera", it)
                none()
            }
        }, main)
        onDispose {
            gone.set(true)
            cameras?.unbindAll()
            worker.shutdown()
        }
    }
}

/** A small picture: its bytes, four a pixel (alpha, red, green, blue), and how many pixels across. */
internal class SmallPicture(val argb: ByteArray, val width: Int)

private fun ImageProxy.small(mirrored: Boolean): SmallPicture {
    val plane = planes[0]
    val cut = cropRect
    return smallPicture(plane.buffer, plane.rowStride, plane.pixelStride, cut.left, cut.top, cut.width(), cut.height(), imageInfo.rotationDegrees, mirrored)
}

/**
 * The part of a camera's frame shown on screen ([left], [top], [width] by [height] of [rgba]), made
 * upright (turned [degrees] clockwise, then flipped across if [mirrored], as a front camera is
 * shown) and small, [LIVE_PICTURE_SIDE] on its longer side.
 */
internal fun smallPicture(rgba: ByteBuffer, rowStride: Int, pixelStride: Int, left: Int, top: Int, width: Int, height: Int, degrees: Int, mirrored: Boolean): SmallPicture {
    val sideways = degrees % 180 != 0
    val (w, h) = if (sideways) height to width else width to height
    val scale = minOf(1f, LIVE_PICTURE_SIDE.toFloat() / maxOf(w, h, 1))
    val across = (w * scale).toInt().coerceAtLeast(1)
    val down = (h * scale).toInt().coerceAtLeast(1)
    val out = ByteArray(across * down * 4)
    for (y in 0 until down) {
        for (x in 0 until across) {
            val u = (x + 0.5f) / across
            val v = (y + 0.5f) / down
            val seenAt = if (mirrored) 1f - u else u
            val (fx, fy) = when (degrees) {
                90 -> v to 1f - seenAt
                180 -> 1f - seenAt to 1f - v
                270 -> 1f - v to seenAt
                else -> seenAt to v
            }
            val sx = left + (fx * width).toInt().coerceIn(0, width - 1)
            val sy = top + (fy * height).toInt().coerceIn(0, height - 1)
            val from = sy * rowStride + sx * pixelStride
            val to = (y * across + x) * 4
            out[to] = -1
            out[to + 1] = rgba.get(from)
            out[to + 2] = rgba.get(from + 1)
            out[to + 3] = rgba.get(from + 2)
        }
    }
    return SmallPicture(out, across)
}

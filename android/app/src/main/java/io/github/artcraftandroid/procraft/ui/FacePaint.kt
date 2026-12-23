package io.github.artcraftandroid.procraft.ui

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Shader
import android.media.MediaFormat
import android.media.MediaRecorder
import android.os.Build
import android.view.Surface
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCaptureException
import androidx.camera.core.ImageProxy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.PopupProperties
import androidx.core.content.ContextCompat
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.compose.LocalLifecycleOwner
import io.github.artcraftandroid.procraft.AppLog
import io.github.artcraftandroid.procraft.SaveToGalleryActivity
import io.github.artcraftandroid.procraft.canvas.CameraFrame
import io.github.artcraftandroid.procraft.canvas.CanvasViewModel
import io.github.artcraftandroid.procraft.canvas.Face
import io.github.artcraftandroid.procraft.canvas.FaceMesh
import io.github.artcraftandroid.procraft.canvas.FaceTracker
import io.github.artcraftandroid.procraft.canvas.LiteFaceNetworks
import io.github.artcraftandroid.procraft.canvas.VideoWriter
import io.github.artcraftandroid.procraft.canvas.toScreen
import io.github.artcraftandroid.procraft.tr
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.delay

private const val TAG = "FacePaint"

/** What the camera sees, as it is asked for: enough for a sharp window, little enough to follow at every frame. */
private const val FOLLOWED_LONG = 1280
private const val FOLLOWED_SHORT = 720

/** Pictures kept for the camera's frames: one shown, one the screen may still be drawing, one being written. */
private const val FRAMES_KEPT = 4

/** The seconds counted down before a photo is taken. */
private const val COUNTDOWN = 3

/** A video's longer side at most, and its frames a second and bits a pixel. */
private const val VIDEO_SIDE = 1920
private const val VIDEO_FPS = 30
private const val VIDEO_BITS = 6

/** A frame of the front camera as it is shown: its [picture] as the sensor gave it, and the [face] in it, if one is. */
internal class FaceFrame(val picture: Bitmap, val degrees: Int, val face: Face?)

/**
 * What the canvas has painted, put on a face: the camera's frame as in a mirror, filling the view, and
 * the paint over its face; or, the camera's picture turned off, the paint alone on [paper].
 */
internal class FacePainter(private val mesh: FaceMesh) {
    private val picture = Paint(Paint.FILTER_BITMAP_FLAG)
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    private val shown = ShortArray(mesh.triangles.size)
    private val points = FloatArray(FaceMesh.POINTS * 2)
    private val places = FloatArray(FaceMesh.POINTS * 2)
    private var art: Bitmap? = null
    private var whole: Bitmap? = null

    fun draw(canvas: android.graphics.Canvas, frame: FaceFrame, art: Bitmap?, paper: Int?, width: Int, height: Int) {
        // before Android 10 the screen's own canvas draws no triangles: made in a picture first
        if (canvas.isHardwareAccelerated && Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            val made = whole?.takeIf { it.width == width && it.height == height } ?: Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { whole = it }
            lay(android.graphics.Canvas(made), frame, art, paper, width, height)
            canvas.drawBitmap(made, 0f, 0f, null)
        } else {
            lay(canvas, frame, art, paper, width, height)
        }
    }

    private fun lay(canvas: android.graphics.Canvas, frame: FaceFrame, art: Bitmap?, paper: Int?, width: Int, height: Int) {
        val place = facePlace(frame.picture.width, frame.picture.height, frame.degrees, width, height)
        if (paper != null) canvas.drawColor(paper) else canvas.drawBitmap(frame.picture, faceMatrix(frame.picture.width, frame.picture.height, frame.degrees, place), picture)
        val face = frame.face ?: return
        if (art == null) return
        if (this.art !== art) {
            this.art = art
            paint.shader = BitmapShader(art, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP)
            // the paint as it is on the canvas in a mirror too: what is on its left stays on the left
            for (i in 0 until FaceMesh.POINTS) {
                places[i * 2] = (1f - mesh.places[i * 2]) * art.width
                places[i * 2 + 1] = mesh.places[i * 2 + 1] * art.height
            }
        }
        for (i in 0 until FaceMesh.POINTS) {
            points[i * 2] = place.x(face.points[i * 2])
            points[i * 2 + 1] = place.y(face.points[i * 2 + 1])
        }
        val count = mesh.facing(face, shown)
        canvas.drawVertices(android.graphics.Canvas.VertexMode.TRIANGLES, points.size, points, 0, places, 0, null, 0, shown, 0, count, paint)
    }
}

/** Where an upright frame's points lie on the view: flipped across, times [scale], from its right and top. */
internal class FacePlace(val scale: Float, private val right: Float, private val top: Float) {
    fun x(x: Float) = right - x * scale
    fun y(y: Float) = top + y * scale
}

/** A frame [w] by [h], upright once turned [degrees], filling a view [width] by [height] from its middle. */
internal fun facePlace(w: Int, h: Int, degrees: Int, width: Int, height: Int): FacePlace {
    val (uw, uh) = if (degrees % 180 != 0) h to w else w to h
    val scale = maxOf(width / uw.toFloat(), height / uh.toFloat())
    return FacePlace(scale, (width + uw * scale) / 2f, (height - uh * scale) / 2f)
}

/** The frame itself turned upright and laid at [place]. */
private fun faceMatrix(w: Int, h: Int, degrees: Int, place: FacePlace) = Matrix().apply {
    postTranslate(-w / 2f, -h / 2f)
    postRotate(degrees.toFloat())
    val sideways = degrees % 180 != 0
    postTranslate((if (sideways) h else w) / 2f, (if (sideways) w else h) / 2f)
    postScale(-place.scale, place.scale)
    postTranslate(place.x(0f), place.y(0f))
}

/**
 * The front camera while the window shows a face: each frame followed and shown, photos taken and
 * videos recorded of what the window shows. All of it stays on the device.
 */
internal class FaceSession(private val context: Context) {
    var frame by mutableStateOf<FaceFrame?>(null)
        private set
    var recording by mutableStateOf(false)
        private set

    /** What is painted, and the background's colour when the camera's picture is off: as the view last had them. */
    @Volatile var art: Bitmap? = null
    @Volatile var paper: Int? = null

    /** The size the window shows its picture at, pixels: what a photo or a video is shaped as. */
    @Volatile var seen: IntSize = IntSize.Zero

    val mesh by lazy { FaceMesh.read(context.assets) }

    // (the screen's own; the worker's draws photos and videos)
    val painter by lazy { FacePainter(mesh) }
    private val workerPainter by lazy { FacePainter(mesh) }

    private val worker = Executors.newSingleThreadExecutor()
    private val main = ContextCompat.getMainExecutor(context)
    private val pictures = arrayOfNulls<Bitmap>(FRAMES_KEPT)
    private var next = 0
    private var networks: LiteFaceNetworks? = null
    private var tracker: FaceTracker? = null
    private var video: FaceVideo? = null
    private var photo: ImageCapture? = null
    private var cameras: ProcessCameraProvider? = null
    private val gone = AtomicBoolean(false)

    /** The front camera begins, turned as the screen is ([turned], a [Surface] rotation); [onNone] with none to use. */
    fun open(owner: LifecycleOwner, turned: Int, onNone: () -> Unit) {
        val opening = ProcessCameraProvider.getInstance(context)
        opening.addListener({
            if (gone.get()) return@addListener
            runCatching {
                val provider = opening.get().also { cameras = it }
                val near = ResolutionSelector.Builder()
                    .setResolutionStrategy(ResolutionStrategy(android.util.Size(FOLLOWED_LONG, FOLLOWED_SHORT), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER)).build()
                val frames = ImageAnalysis.Builder().setTargetRotation(turned).setResolutionSelector(near)
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .setOutputImageFormat(ImageAnalysis.OUTPUT_IMAGE_FORMAT_RGBA_8888).build()
                frames.setAnalyzer(worker) { image -> image.use(::follow) }
                val still = ImageCapture.Builder().setTargetRotation(turned).setCaptureMode(ImageCapture.CAPTURE_MODE_MAXIMIZE_QUALITY).build()
                provider.unbindAll()
                provider.bindToLifecycle(owner, CameraSelector.DEFAULT_FRONT_CAMERA, frames, still)
                photo = still
            }.onFailure {
                AppLog.e(TAG, "opening the front camera", it)
                onNone()
            }
        }, main)
    }

    /** The camera let go, and what follows faces with it. */
    fun close() {
        if (!gone.compareAndSet(false, true)) return
        cameras?.unbindAll()
        worker.execute {
            // (one going as the window closes is kept)
            video?.finish()?.let { main.execute { toGallery(it, "video/mp4") } }
            video = null
            networks?.close()
        }
        worker.shutdown()
    }

    /** The camera let go for now: [open] begins it again (the screen turned). */
    fun pause() {
        cameras?.unbindAll()
    }

    private fun trackers(): FaceTracker? = tracker ?: runCatching { LiteFaceNetworks(context.assets).also { networks = it } }
        .onFailure { AppLog.e(TAG, "the face networks", it) }.getOrNull()?.let(::FaceTracker).also { tracker = it }

    private fun follow(image: ImageProxy) {
        if (gone.get()) return
        val plane = image.planes[0]
        val degrees = image.imageInfo.rotationDegrees
        val seenAt = CameraFrame(plane.buffer, plane.rowStride, image.width, image.height, degrees)
        val made = runCatching {
            val face = trackers()?.follow(seenAt, image.imageInfo.timestamp)
            FaceFrame(kept(image, plane), degrees, face)
        }.onFailure { AppLog.e(TAG, "following a face", it) }.getOrNull() ?: return
        video?.draw { canvas, w, h -> workerPainter.draw(canvas, made, art, paper, w, h) }
        main.execute { if (!gone.get()) frame = made }
    }

    /** [image]'s pixels in one of the pictures kept, its rows' padding left out. */
    private fun kept(image: ImageProxy, plane: ImageProxy.PlaneProxy): Bitmap {
        val (w, h) = image.width to image.height
        val picture = pictures[next]?.takeIf { it.width == w && it.height == h } ?: Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also { pictures[next] = it }
        next = (next + 1) % FRAMES_KEPT
        val from = plane.buffer.duplicate()
        from.rewind()
        if (plane.rowStride == w * 4) {
            picture.copyPixelsFromBuffer(from)
        } else {
            val rows = java.nio.ByteBuffer.allocateDirect(w * h * 4)
            for (y in 0 until h) {
                from.limit(y * plane.rowStride + w * 4)
                from.position(y * plane.rowStride)
                rows.put(from)
            }
            rows.rewind()
            picture.copyPixelsFromBuffer(rows)
        }
        return picture
    }

    /** What the window shows as a photo at the camera's full size, saved to the gallery; [failed] hears when it can't be. */
    fun takePhoto(failed: () -> Unit) {
        val still = photo ?: return failed()
        still.takePicture(worker, object : ImageCapture.OnImageCapturedCallback() {
            override fun onCaptureSuccess(image: ImageProxy) {
                val file = runCatching {
                    image.use {
                        val degrees = it.imageInfo.rotationDegrees
                        // (copied where the camera's own picture isn't four bytes a pixel in memory)
                        val taken = it.toBitmap().let { b -> if (b.config == Bitmap.Config.ARGB_8888) b else b.copy(Bitmap.Config.ARGB_8888, false) }
                        val pixels = java.nio.ByteBuffer.allocateDirect(taken.rowBytes * taken.height)
                        taken.copyPixelsToBuffer(pixels)
                        // looked for anew: this is another picture than the frames followed
                        val face = networks?.let(::FaceTracker)?.follow(CameraFrame(pixels, taken.rowBytes, taken.width, taken.height, degrees), 1L)
                        savePhoto(FaceFrame(taken, degrees, face))
                    }
                }.onFailure { e -> AppLog.e(TAG, "a photo of the face", e) }.getOrNull()
                main.execute { if (file == null) failed() else toGallery(file, "image/jpeg") }
            }

            override fun onError(exception: ImageCaptureException) {
                AppLog.e(TAG, "taking a photo of the face", exception)
                main.execute(failed)
            }
        })
    }

    private fun savePhoto(frame: FaceFrame): File {
        val (w, h) = photoSize(frame.picture.width, frame.picture.height, frame.degrees, seen)
        val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        workerPainter.draw(android.graphics.Canvas(out), frame, art, paper, w, h)
        return cached("jpg").also { file -> file.outputStream().use { out.compress(Bitmap.CompressFormat.JPEG, 95, it) } }
    }

    /** Begins a video of what the window shows, or ends the one going and saves it to the gallery. */
    fun toggleVideo(failed: () -> Unit) {
        val start = !recording
        recording = start
        worker.execute {
            if (start) {
                video = runCatching { FaceVideo.begin(context, cached("mp4"), seen) }.onFailure { AppLog.e(TAG, "a video of the face", it) }.getOrNull()
                if (video == null) {
                    main.execute {
                        recording = false
                        failed()
                    }
                }
            } else {
                val file = video?.finish()
                video = null
                main.execute { if (file == null) failed() else toGallery(file, "video/mp4") }
            }
        }
    }

    private fun cached(extension: String): File {
        val name = java.text.SimpleDateFormat("yyyyMMdd-HHmmss", java.util.Locale.ROOT).format(java.util.Date())
        return File(File(context.cacheDir, "exports").apply { mkdirs() }, "FacePaint-$name.$extension")
    }

    private fun toGallery(file: File, mime: String) =
        context.startActivity(SaveToGalleryActivity.intent(context, listOf(file), mime).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}

/** A photo's size: as much of the camera's picture as the window, [seen] large, shows of it. */
internal fun photoSize(w: Int, h: Int, degrees: Int, seen: IntSize): Pair<Int, Int> {
    val (uw, uh) = if (degrees % 180 != 0) h to w else w to h
    if (seen.width <= 0 || seen.height <= 0) return uw to uh
    val scale = minOf(uw / seen.width.toFloat(), uh / seen.height.toFloat())
    return (seen.width * scale).toInt().coerceIn(1, uw) to (seen.height * scale).toInt().coerceIn(1, uh)
}

/** A video being recorded, drawn a frame at a time as the camera gives them. */
private class FaceVideo(private val recorder: MediaRecorder, private val file: File, private val width: Int, private val height: Int) {
    private val surface: Surface = recorder.surface
    private var drawn = false

    fun draw(lay: (android.graphics.Canvas, Int, Int) -> Unit) {
        runCatching {
            val canvas = surface.lockHardwareCanvas()
            try {
                lay(canvas, width, height)
            } finally {
                surface.unlockCanvasAndPost(canvas)
            }
            drawn = true
        }.onFailure { AppLog.e(TAG, "a frame of the video", it) }
    }

    /** Ends it: the file, or none if nothing was recorded. */
    fun finish(): File? {
        val ended = drawn && runCatching { recorder.stop() }.onFailure { AppLog.e(TAG, "ending the video", it) }.isSuccess
        recorder.release()
        if (!ended) file.delete()
        return file.takeIf { ended }
    }

    companion object {
        /** A video at [file] of the window's picture, [seen] large, as big as the device takes up to 1080p. */
        fun begin(context: Context, file: File, seen: IntSize): FaceVideo? {
            if (seen.width <= 0 || seen.height <= 0) return null
            val up = VIDEO_SIDE / maxOf(seen.width, seen.height).toFloat()
            val (w, h) = VideoWriter.fit((seen.width * up).toInt(), (seen.height * up).toInt(), VIDEO_SIDE, MediaFormat.MIMETYPE_VIDEO_AVC, align = 16) ?: return null
            @Suppress("DEPRECATION")
            val recorder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) MediaRecorder(context) else MediaRecorder()
            return runCatching {
                recorder.setVideoSource(MediaRecorder.VideoSource.SURFACE)
                recorder.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
                recorder.setVideoEncoder(MediaRecorder.VideoEncoder.H264)
                recorder.setVideoSize(w, h)
                recorder.setVideoFrameRate(VIDEO_FPS)
                recorder.setVideoEncodingBitRate(w * h * VIDEO_BITS)
                recorder.setOutputFile(file.path)
                recorder.prepare()
                recorder.start()
                FaceVideo(recorder, file, w, h)
            }.onFailure {
                recorder.release()
                file.delete()
            }.getOrThrow()
        }
    }
}

/**
 * What the Reference window shows of a face: the camera's picture (or the background's colour) with
 * what is painted over the face in it, a photo's countdown, and over the whole screen when asked.
 */
@Composable
internal fun FaceView(vm: CanvasViewModel, w: CanvasViewModel.ReferenceWindow, session: FaceSession, onTap: () -> Unit, modifier: Modifier = Modifier) {
    val art = w.faceArt
    val background = w.facePaper
    session.art = art
    session.paper = background.takeIf { !w.faceCamera }
    // a photo a few seconds after it is asked for, the seconds counted down over the view
    var left by remember { mutableIntStateOf(0) }
    LaunchedEffect(w.facePhotos) {
        if (w.facePhotos == 0 || w.facePhotos == w.facePhotosTaken) return@LaunchedEffect
        for (n in COUNTDOWN downTo 1) {
            left = n
            delay(1000)
        }
        left = 0
        w.facePhotoTaken()
        session.takePhoto { vm.message = tr("The photo couldn't be taken.") }
    }
    Box(modifier.clipToBounds().onSizeChanged { session.seen = it }.clickable(interactionSource = null, indication = null, onClick = onTap), contentAlignment = Alignment.Center) {
        val frame = session.frame
        if (frame != null) {
            Canvas(Modifier.fillMaxSize()) {
                drawIntoCanvas { session.painter.draw(it.nativeCanvas, frame, art, background.takeIf { _ -> !w.faceCamera }, size.width.toInt(), size.height.toInt()) }
            }
            if (frame.face == null && left == 0) {
                Text(
                    tr("Look at the front camera"), color = Color.White, fontSize = 15.sp, maxLines = 1,
                    modifier = Modifier.clip(CircleShape).background(Color.Black.copy(alpha = 0.5f)).padding(horizontal = 14.dp, vertical = 7.dp),
                )
            }
        }
        if (left > 0) Text(left.toString(), color = Color.White, fontSize = 96.sp, fontWeight = FontWeight.Bold)
        if (session.recording) {
            Box(Modifier.align(Alignment.TopStart).padding(start = 16.dp, top = if (w.barsHidden || w.faceWhole) 22.dp else 76.dp).size(14.dp).clip(CircleShape).background(Color.Red))
        }
    }
}

/** The camera of [w] while it shows a face, let go as that ends; begun again as the screen turns. */
@Composable
internal fun rememberFaceSession(vm: CanvasViewModel, w: CanvasViewModel.ReferenceWindow): FaceSession {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val view = LocalView.current
    val session = remember { FaceSession(context.applicationContext) }
    val turned = LocalConfiguration.current.orientation
    DisposableEffect(session, owner, turned) {
        session.open(owner, view.display?.rotation ?: Surface.ROTATION_0) {
            vm.message = tr("The camera can't be used now.")
            w.changeMode(CanvasViewModel.ReferenceMode.CANVAS)
        }
        onDispose { session.pause() }
    }
    DisposableEffect(session) { onDispose { session.close() } }
    // the canvas's marks follow whether a face is seen
    val found = session.frame?.face != null
    LaunchedEffect(found) { w.faceFound = found }
    DisposableEffect(w) {
        onDispose {
            w.faceFound = false
            w.faceWhole = false
        }
    }
    return session
}

/** The face over the whole screen, a tap closing it. */
@Composable
internal fun FaceOverScreen(vm: CanvasViewModel, w: CanvasViewModel.ReferenceWindow, session: FaceSession) {
    Dialog(onDismissRequest = { w.faceWhole = false }, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Box(Modifier.fillMaxSize().background(Color.Black)) { FaceView(vm, w, session, onTap = { w.faceWhole = false }, Modifier.fillMaxSize()) }
    }
}

/** The face's options, under the window's button: a photo, a video, the camera's picture, and the whole screen. */
@Composable
internal fun FaceMenu(vm: CanvasViewModel, w: CanvasViewModel.ReferenceWindow, session: FaceSession, onDismiss: () -> Unit) {
    PcPopup(textScale = MATCHED_POPUP_TEXT, alignment = Alignment.TopEnd, offset = IntOffset(0, with(androidx.compose.ui.platform.LocalDensity.current) { 50.dp.roundToPx() }), onDismissRequest = onDismiss, properties = PopupProperties(focusable = true)) {
        Column(Modifier.width(230.dp).clip(RoundedCornerShape(20.dp)).background(Pc.MenuFill).padding(vertical = 6.dp)) {
            @Composable
            fun row(label: String, on: Boolean? = null, action: () -> Unit) = Row(
                Modifier.fillMaxWidth().height(44.dp).clickable {
                    action()
                    onDismiss()
                }.padding(horizontal = 18.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(label, color = Pc.Text, fontSize = 16.sp, maxLines = 1, modifier = Modifier.weight(1f))
                if (on == true) androidx.compose.material3.Icon(PcIcons.MenuTick, contentDescription = null, tint = Pc.Text, modifier = Modifier.size(18.dp))
            }
            row(tr("Take a Photo")) { w.askFacePhoto() }
            row(if (session.recording) tr("Stop Recording") else tr("Record a Video")) { session.toggleVideo { vm.message = tr("The video couldn't be recorded.") } }
            row(tr("Camera"), on = w.faceCamera) { w.faceCamera = !w.faceCamera }
            row(tr("Full Screen")) { w.faceWhole = true }
        }
    }
}

private val GuideDark = Color(0x66000000)
private val GuideLight = Color(0xB3FFFFFF)

/** Over the canvas while the window sees a face: where the eyes, the nose and the mouth will be. */
@Composable
internal fun FaceGuides(vm: CanvasViewModel) {
    if (vm.referenceWindows.none { it.on && it.mode == CanvasViewModel.ReferenceMode.FACE && it.faceFound }) return
    val context = LocalContext.current
    val mesh = remember { FaceMesh.read(context.assets) }
    val m = vm.viewMatrix
    val (w, h) = vm.canvasSize()
    val marks = remember(w, h) { mesh.marks(w.toFloat(), h.toFloat()) }
    Canvas(Modifier.fillMaxSize()) {
        val dashes = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 5.dp.toPx()))
        for (line in marks) {
            val path = Path()
            for (i in line.indices step 2) {
                val p: Offset = toScreen(line[i], line[i + 1], m)
                if (i == 0) path.moveTo(p.x, p.y) else path.lineTo(p.x, p.y)
            }
            drawPath(path, GuideDark, style = Stroke(2.5.dp.toPx()))
            drawPath(path, GuideLight, style = Stroke(1.5.dp.toPx(), pathEffect = dashes))
        }
    }
}

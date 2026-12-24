package io.github.artcraftandroid.procraft.canvas

import android.view.MotionEvent
import android.view.View
import androidx.input.motionprediction.MotionEventPredictor
import io.github.artcraftandroid.procraft.core.CanvasSession

/**
 * The stroke drawn ahead of the latest input on [view], to where the pen or finger is going, for
 * both interfaces' canvases: the library's own filter ([libraryPredictor]), left off if it ever
 * fails ([tell]).
 */
internal class StrokeAhead(private val view: View, tell: (Throwable) -> Unit) {
    private val predictor = Guarded<MotionEventPredictor>({ libraryPredictor(view.context) }, tell)

    /** The session last drawn ahead in. */
    private var session: CanvasSession? = null

    /** Input stopped coming, so the finger or pen has stopped: nothing runs ahead of it any more. */
    private val over = Runnable { session?.strokePredict(emptyList()) }

    /** Every touch on the canvas, as it comes. */
    fun record(e: MotionEvent) {
        predictor.use { it.record(e) }
    }

    /** Draws the predicted next samples of [pointer]'s stroke ahead of it (replaced at the next input). */
    fun draw(s: CanvasSession, pointer: Int) {
        view.removeCallbacks(over)
        val p = predictor.use { it.predict() } ?: return
        session = s
        try {
            val i = p.findPointerIndex(pointer)
            if (i >= 0) s.strokePredict(penSamples(p, i))
        } finally {
            p.recycle()
        }
        view.postDelayed(over, LASTS_MS)
    }

    /** The canvas goes: nothing more is drawn in its session. */
    fun forget() {
        view.removeCallbacks(over)
        session = null
    }

    private companion object {
        /** How long a prediction stands with no input after it, milliseconds: a few input intervals. */
        const val LASTS_MS = 40L
    }
}

package io.github.artcraftandroid.procraft.canvas

import android.os.Build
import android.view.Display
import android.view.Surface
import android.view.SurfaceView
import android.view.Window

/** [display]'s fastest refresh at the size it shows now, times a second. */
internal fun fastestRefresh(display: Display): Float {
    val now = display.mode
    return display.supportedModes
        .filter { it.physicalWidth == now.physicalWidth && it.physicalHeight == now.physicalHeight }
        .maxOfOrNull { it.refreshRate } ?: display.refreshRate
}

/**
 * The screen asked for its fastest refresh while the canvas is touched or a pen hovers over it.
 *
 * Android picks how often a screen refreshes by what it sees shown, and holds many a 90 or 120 Hz
 * screen to 60 for an app that never says what it wants: strokes then show a third as late again,
 * and half as often. So the canvas says ([ask]s for the rate, Android 11 on), from the pen's first
 * hover, and takes it back ([ask]ed 0) once nothing has touched it for [restMs], as an idle
 * canvas needs no refreshes. The person's own choice for the screen, and its battery saver, go first.
 */
internal class FastScreen(
    private val rate: () -> Float,
    private val ask: (Float) -> Unit,
    private val now: () -> Long,
    private val later: (Long, () -> Unit) -> Unit,
    private val restMs: Long = REST_MS,
) {
    private var asked = false
    private var waiting = false
    private var touchedAt = 0L

    /** The canvas was touched, or hovered over (told at every event: it asks once). */
    fun touched() {
        touchedAt = now()
        if (!asked) {
            val fastest = rate()
            if (fastest <= 0f) return
            asked = true
            ask(fastest)
        }
        if (!waiting) restIn(restMs)
    }

    /** The surface asked for is gone, and what it asked with it. */
    fun forget() {
        asked = false
    }

    private fun restIn(ms: Long) {
        waiting = true
        later(ms) {
            waiting = false
            val left = touchedAt + restMs - now()
            when {
                !asked -> Unit
                left > 0 -> restIn(left)
                else -> {
                    asked = false
                    ask(0f)
                }
            }
        }
    }

    companion object {
        /** How long after the last touch the screen is let go: a pause between strokes keeps it. */
        const val REST_MS = 3_000L

        /**
         * How long after the last touch a window lets the screen go: its asks lay the window out again, so it goes on
         * through a while's thinking.
         */
        const val WINDOW_REST_MS = 60_000L

        /**
         * The one for all of [window]: the gallery, and the panels and bars over the canvas, which its surface's ask says
         * nothing for. Lists scrolled and panels opened at 60 Hz on a 90 Hz screen.
         */
        fun of(window: Window) = FastScreen(
            rate = { window.decorView.display?.let(::fastestRefresh) ?: 0f },
            ask = { rate -> window.attributes = window.attributes.apply { preferredRefreshRate = rate } },
            now = android.os.SystemClock::uptimeMillis,
            later = { ms, act -> window.decorView.postDelayed(act, ms) },
            restMs = WINDOW_REST_MS,
        )

        /** The one for [view]'s surface. */
        fun of(view: SurfaceView) = FastScreen(
            rate = { view.display?.let(::fastestRefresh) ?: 0f },
            ask = { rate -> askSurface(view.holder.surface, rate) },
            now = android.os.SystemClock::uptimeMillis,
            later = { ms, act -> view.postDelayed(act, ms) },
        )

        private fun askSurface(surface: Surface, rate: Float) {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R || !surface.isValid) return
            // (never by a switch that blanks the screen: Android's default)
            runCatching { surface.setFrameRate(rate, Surface.FRAME_RATE_COMPATIBILITY_DEFAULT) }
        }
    }
}

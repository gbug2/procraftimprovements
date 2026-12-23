package io.github.artcraftandroid.procraft

import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.view.FrameMetrics
import android.view.Window

/**
 * Says in the log how smoothly the interface drew (its panels, bars and the gallery; the canvas's own frames are the
 * core's to tell): how many of its frames came late, the worst of them, what that one's time went on and what was
 * open, at most every [TELL_MS] and only where enough were late to be seen. Android measures each frame itself and
 * tells of it on a thread of this, so drawing doesn't wait on it.
 */
object FrameWatch {
    /** At most this often is a line written, ms. */
    const val TELL_MS = 60_000L

    private var thread: HandlerThread? = null
    private var listener: Window.OnFrameMetricsAvailableListener? = null

    /** Watches [window]'s frames from now on; [open] says what shows (a panel, the gallery). */
    fun start(window: Window, open: () -> String) {
        if (listener != null) return
        // i18n: literal (a thread's name)
        val on = HandlerThread("procraft-frame-watch").apply { start() }
        val refresh = window.decorView.display?.refreshRate?.takeIf { it > 1f } ?: 60f
        val tally = FrameTally((1e9f / refresh).toLong())
        val hears = Window.OnFrameMetricsAvailableListener { _, m, _ ->
            // (a window's first frame, its layout from nothing, is no stutter)
            if (m.getMetric(FrameMetrics.FIRST_DRAW_FRAME) == 1L) return@OnFrameMetricsAvailableListener
            val due = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) m.getMetric(FrameMetrics.DEADLINE) else 0L
            tally.frame(
                FrameTally.Frame(
                    total = m.getMetric(FrameMetrics.TOTAL_DURATION),
                    late = m.getMetric(FrameMetrics.UNKNOWN_DELAY_DURATION),
                    app = m.getMetric(FrameMetrics.INPUT_HANDLING_DURATION) + m.getMetric(FrameMetrics.ANIMATION_DURATION),
                    layout = m.getMetric(FrameMetrics.LAYOUT_MEASURE_DURATION),
                    draw = m.getMetric(FrameMetrics.DRAW_DURATION) + m.getMetric(FrameMetrics.SYNC_DURATION),
                    send = m.getMetric(FrameMetrics.COMMAND_ISSUE_DURATION) + m.getMetric(FrameMetrics.SWAP_BUFFERS_DURATION),
                ),
                due,
                open,
            )
            tally.told(SystemClock.uptimeMillis())?.let { AppLog.i("frames", it) }
        }
        runCatching { window.addOnFrameMetricsAvailableListener(hears, Handler(on.looper)) }
            .onSuccess {
                thread = on
                listener = hears
            }
            .onFailure { on.quitSafely() }
    }

    /** Stops watching [window] (the app went away). */
    fun stop(window: Window) {
        listener?.let { runCatching { window.removeOnFrameMetricsAvailableListener(it) } }
        listener = null
        thread?.quitSafely()
        thread = null
    }
}

/** The interface's frames counted between two lines of the log ([FrameWatch]). A frame has [refreshNs] unless it says when it was due. */
internal class FrameTally(private val refreshNs: Long) {
    /** A frame's time and what it went on, ns: waiting for the app's thread, its own work, laying out, drawing, sending it. */
    class Frame(val total: Long, val late: Long, val app: Long, val layout: Long, val draw: Long, val send: Long)

    private var frames = 0
    private var missed = 0
    private var worst: Frame? = null
    private var worstIn = ""
    private var toldAt: Long? = null

    /** A frame drawn, [due] ns after it began (0: not said), with [open] showing. */
    fun frame(f: Frame, due: Long, open: () -> String) {
        frames++
        val had = if (due > 0) due else refreshNs * 2
        if (f.total <= had) return
        missed++
        if (f.total > (worst?.total ?: 0L)) {
            worst = f
            worstIn = open()
        }
    }

    /** The line to write at [now] (ms), if one is due and frames enough were late; counting starts over with it. */
    fun told(now: Long): String? {
        val since = toldAt ?: now.also { toldAt = it }
        if (now - since < FrameWatch.TELL_MS) return null
        toldAt = now
        val w = worst
        val line = if (w != null && missed >= LATE_SEEN) {
            fun ms(ns: Long) = "%.1f".format(java.util.Locale.ROOT, ns / 1e6)
            // i18n: literal (the log's)
            "the interface drew $frames frames, $missed late; the worst took ${ms(w.total)} ms in $worstIn (waited ${ms(w.late)}, " +
                // i18n: literal
                "its own work ${ms(w.app)}, layout ${ms(w.layout)}, drawing ${ms(w.draw)}, sending ${ms(w.send)})"
        } else {
            null
        }
        frames = 0
        missed = 0
        worst = null
        return line
    }

    private companion object {
        /** Fewer late frames than this between two lines aren't told. */
        const val LATE_SEEN = 3
    }
}

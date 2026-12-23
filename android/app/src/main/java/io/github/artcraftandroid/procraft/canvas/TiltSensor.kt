package io.github.artcraftandroid.procraft.canvas

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.hardware.display.DisplayManager
import android.os.Handler
import android.os.HandlerThread
import android.view.Display
import io.github.artcraftandroid.procraft.AppLog
import io.github.artcraftandroid.procraft.core.MotionSource

/** The sensors a tilt can be read from, best first, and what each one's readings are to the core. */
internal val TiltSensors = listOf(
    // turns in every direction, from the gyroscope
    Sensor.TYPE_GAME_ROTATION_VECTOR to MotionSource.ATTITUDE,
    // tablets without a gyroscope (the Idea Tab Plus is one): which way is up
    Sensor.TYPE_GRAVITY to MotionSource.GRAVITY,
    Sensor.TYPE_ACCELEROMETER to MotionSource.GRAVITY,
)

/** The first of [TiltSensors] the device [has]; null if it can't tell a tilt. */
internal fun <T> tiltSensor(has: (Int) -> T?): Pair<T, MotionSource>? =
    TiltSensors.firstNotNullOfOrNull { (type, source) -> has(type)?.let { it to source } }

/** An attitude's reading as the core takes it: its real part last, worked out where an old device leaves it out. */
internal fun attitude(values: FloatArray): List<Float> {
    val (x, y, z) = values
    val w = if (values.size > 3) values[3] else kotlin.math.sqrt((1f - x * x - y * y - z * z).coerceAtLeast(0f))
    return listOf(x, y, z, w)
}

/**
 * Reads how the device is tilted, on a thread of its own, only while it is wanted: [onReading] gets
 * the sensor's kind, its values, how many quarter turns the display is turned, and the time (ms).
 */
internal class TiltSensor(context: Context, private val onReading: (MotionSource, List<Float>, UInt, Double) -> Unit) {
    private val sensors = context.getSystemService(Context.SENSOR_SERVICE) as? SensorManager
    private val display = (context.getSystemService(Context.DISPLAY_SERVICE) as? DisplayManager)?.getDisplay(Display.DEFAULT_DISPLAY)
    private val found = sensors?.let { m -> tiltSensor(m::getDefaultSensor) }
    private var thread: HandlerThread? = null

    private val listener = object : SensorEventListener {
        override fun onSensorChanged(event: SensorEvent) {
            val source = found?.second ?: return
            if (event.values.size < 3) return
            val values = if (source == MotionSource.ATTITUDE) attitude(event.values) else event.values.take(3)
            onReading(source, values, (display?.rotation ?: 0).toUInt(), event.timestamp / 1e6)
        }

        override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit
    }

    /** Whether the device can tell its tilt at all. */
    val works get() = found != null

    fun follow(on: Boolean) {
        val (sensor, _) = found ?: return
        if (on == (thread != null)) return
        if (on) {
            val made = HandlerThread("tilt").apply { start() }
            // (some devices refuse a sensor they list)
            if (sensors?.registerListener(listener, sensor, READING_US, Handler(made.looper)) == true) {
                thread = made
            } else {
                AppLog.w("ProCraft", "the tilt sensor wouldn't start")
                made.quitSafely()
            }
        } else {
            sensors?.unregisterListener(listener)
            thread?.quitSafely()
            thread = null
        }
    }

    private companion object {
        /** A reading for each frame of a 90 Hz screen, and a little over. */
        const val READING_US = 10_000
    }
}

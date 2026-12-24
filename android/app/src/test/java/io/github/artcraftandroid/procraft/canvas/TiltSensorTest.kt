package io.github.artcraftandroid.procraft.canvas

import android.hardware.Sensor
import io.github.artcraftandroid.procraft.core.MotionSource
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TiltSensorTest {
    private fun picked(vararg has: Int) = tiltSensor { type -> type.takeIf { it in has } }

    @Test
    fun aTabletWithoutAGyroscopeTiltsByItsAccelerometer() {
        assertEquals(Sensor.TYPE_ACCELEROMETER to MotionSource.GRAVITY, picked(Sensor.TYPE_ACCELEROMETER))
        assertEquals(Sensor.TYPE_GRAVITY to MotionSource.GRAVITY, picked(Sensor.TYPE_ACCELEROMETER, Sensor.TYPE_GRAVITY))
        assertEquals(
            Sensor.TYPE_GAME_ROTATION_VECTOR to MotionSource.ATTITUDE,
            picked(Sensor.TYPE_ACCELEROMETER, Sensor.TYPE_GRAVITY, Sensor.TYPE_GAME_ROTATION_VECTOR),
        )
        assertNull(picked())
    }

    @Test
    fun anAttitudeWithoutItsRealPartGetsIt() {
        assertEquals(listOf(0.6f, 0f, 0f, 0.8f), attitude(floatArrayOf(0.6f, 0f, 0f)).map { Math.round(it * 1000) / 1000f })
        assertEquals(listOf(0f, 0f, 0f, 1f), attitude(floatArrayOf(0f, 0f, 0f, 1f)))
    }
}

package io.github.artcraftandroid.procraft.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import io.github.artcraftandroid.procraft.tr

/** Said when the camera is wanted and the app isn't let use it. */
internal val CAMERA_REFUSED: String get() = tr("Allow ProCraft to use the camera in the system's settings first.")

/**
 * What a camera button does: [onReady] at once with the app let use the camera, else once that is
 * asked for and given; [onRefused] when it isn't. The camera app too needs it, as the app declares
 * the permission: without it, asking that for a photo fails.
 */
@Composable
internal fun rememberCameraAccess(onRefused: () -> Unit, onReady: () -> Unit): () -> Unit {
    val context = LocalContext.current
    val ready by rememberUpdatedState(onReady)
    val refused by rememberUpdatedState(onRefused)
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { given -> if (given) ready() else refused() }
    return {
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) ready() else ask.launch(Manifest.permission.CAMERA)
    }
}

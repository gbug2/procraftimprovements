package io.github.artcraftandroid.procraft.canvas

import android.content.Context
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.artcraftandroid.procraft.AppLog
import io.github.artcraftandroid.procraft.core.BrushFolderDone
import io.github.artcraftandroid.procraft.core.BrushFolderSync
import io.github.artcraftandroid.procraft.core.FolderAccess
import io.github.artcraftandroid.procraft.core.syncBrushFolder
import java.io.File

/**
 * The folder the brush libraries are kept in outside the app (Prefs), brought in step both ways
 * while the gallery shows: what goes where is the core's (crates/core brush_libraries/folder.rs).
 * An artwork opening stops it ([hold]) before it reads the brushes, so it never works beside
 * someone painting.
 */
class BrushFolder(context: Context, private val brushes: File, private val access: FolderAccess = SystemFolders(context)) {
    private val app = context.applicationContext
    private val prefs = app.getSharedPreferences("brushes", Context.MODE_PRIVATE)

    /** The folder's name as Prefs shows it; null with none picked. */
    var name by mutableStateOf(prefs.getString(NAME, null))
        private set

    /** The folder's address; null with none picked. */
    private val location: String? get() = prefs.getString(LOCATION, null)

    private val gate = Any()

    /** One run at a time; an opening artwork waits for it here. */
    private val running = Any()
    private var held = false
    private var run: BrushFolderSync? = null

    /** That it is out of reach was told: not again until it is reached or picked again. */
    private var toldUnreachable = false

    /** The folder at [tree] picked, its permission kept; false if it can't be used. Off the main thread. */
    fun pick(tree: Uri, otherwise: String): Boolean {
        val kept = runCatching { app.contentResolver.takePersistableUriPermission(tree, SystemFolders.KEPT) }
            .onFailure { AppLog.e(TAG, "keeping the brushes' folder's permission", it) }
            .isSuccess
        if (!kept) return false
        set(tree.toString(), SystemFolders.shownName(app, tree) ?: otherwise)
        return true
    }

    internal fun set(location: String, shown: String) {
        prefs.edit().putString(LOCATION, location).putString(NAME, shown).apply()
        name = shown
        toldUnreachable = false
    }

    /** The folder let go: its files stay there, the libraries here. (Its permission stays too: a plugin may have the same one.) */
    fun clear() {
        prefs.edit().remove(LOCATION).remove(NAME).apply()
        name = null
    }

    /** The gallery shows: it may run again, until [hold]. */
    fun release() = synchronized(gate) { held = false }

    /** An artwork opens: a run under way stops, and has ended when this returns; none starts until [release]. */
    fun hold() {
        synchronized(gate) {
            held = true
            run?.cancel()
        }
        synchronized(running) {}
    }

    /** The libraries and the folder brought in step, off the main thread; true if the folder can't be reached and that is to be told. */
    fun sync(): Boolean = synchronized(running) {
        val at = location ?: return false
        val now = BrushFolderSync()
        synchronized(gate) {
            if (held) return false
            run = now
        }
        val done: BrushFolderDone? = try {
            runCatching { syncBrushFolder(brushes.path, access, at, File(app.cacheDir, "brush-folder").path, now) }
                .onFailure { AppLog.e(TAG, "keeping the brush libraries in a folder", it) }
                .getOrNull()
        } finally {
            synchronized(gate) { run = null }
        }
        if (done == null) return false
        val tell = done.unreachable && !toldUnreachable
        toldUnreachable = done.unreachable
        tell
    }

    private companion object {
        const val TAG = "BrushFolder"
        const val LOCATION = "folder"
        const val NAME = "folder_name"
    }
}

package ai.rusttv.launcher

import ai.rusttv.shared.AlarmSource
import ai.rusttv.shared.Cities
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.pm.PackageManager
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Binder
import android.os.Bundle
import android.os.Process
import java.io.File
import java.io.IOException

/**
 * The dashboard app's settings (DASHBOARD.md): the launcher keeps them with
 * its own, because the settings page is the launcher's. One row, read only.
 *
 * The row can hold Home Assistant's token and the alarm's key, so it goes
 * only to an app signed with the launcher's own key.
 *
 * LocalTube TV has another key and an address of its own here, without
 * those secrets ([LocalTube]).
 */
class SettingsProvider : ContentProvider() {
    override fun onCreate(): Boolean = true

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor {
        val context = context ?: throw IllegalStateException("no context")
        if (uri.path == LocalTube.ADDRESS.path) {
            checkLocalTube(context)
            return LocalTube.settings(context.filesDir)
        }
        val caller = context.packageManager.checkSignatures(Binder.getCallingUid(), Process.myUid())
        if (caller != PackageManager.SIGNATURE_MATCH) {
            throw SecurityException("RustTV's settings are only for RustTV's own apps")
        }
        val dir = context.filesDir
        val text = { name: String -> File(dir, name).takeIf { it.isFile }?.readText() }
        return MatrixCursor(arrayOf("dashboard", "alarm", "station")).apply {
            addRow(arrayOf(text("dashboard.json"), text(AlarmSource.FILE), Cities.known(dir)?.station ?: 0))
        }
    }

    /** LocalTube TV's report: the only call. */
    override fun call(method: String, arg: String?, extras: Bundle?): Bundle? {
        val context = context ?: throw IllegalStateException("no context")
        checkLocalTube(context)
        require(method == LocalTube.REPORT) { "no such call" }
        try {
            LocalTube.report(context.filesDir, arg)
        } catch (e: IOException) {
            // A provider passes only some exceptions to the caller.
            throw IllegalStateException(e.message, e)
        }
        return null
    }

    private fun checkLocalTube(context: Context) {
        if (!LocalTube.isCaller(context, Binder.getCallingUid())) {
            throw SecurityException("these settings are only for LocalTube TV")
        }
    }

    override fun getType(uri: Uri): String? = null

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?): Int = 0

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int = 0
}

package ai.rusttv.dashboard

import ai.rusttv.shared.AlarmSource
import ai.rusttv.shared.Cities
import ai.rusttv.shared.City
import android.content.Context
import android.net.Uri
import org.json.JSONException
import org.json.JSONObject

/**
 * The app's settings (DASHBOARD.md § 4). An adult changes them on RustTV's
 * settings page, so the launcher keeps them (SettingsProvider.kt).
 */
class Settings(
    /** Null: the launcher doesn't know the city. */
    val city: City?,
    /** Null: no source chosen. */
    val alarm: AlarmSource?,
    /** Null: the board does without Home Assistant. */
    val home: Home?,
) {
    companion object {
        private val ROW: Uri = Uri.parse("content://ai.rusttv.launcher.settings/")

        /**
         * The settings now; the defaults without the launcher. Call only on
         * a background thread: Android may have to start the launcher.
         */
        fun read(context: Context): Settings {
            val none = Settings(null, null, null)
            val row = context.contentResolver.query(ROW, null, null, null, null) ?: return none
            return row.use {
                if (!it.moveToFirst()) return none
                Settings(
                    city = Cities.find(it.getInt(it.getColumnIndexOrThrow("station"))),
                    alarm = AlarmSource.parse(it.getString(it.getColumnIndexOrThrow("alarm"))),
                    home = home(it.getString(it.getColumnIndexOrThrow("dashboard"))),
                )
            }
        }

        private fun home(text: String?): Home? = try {
            text?.let { JSONObject(it).optJSONObject("home") }?.let(::Home)
        } catch (e: JSONException) {
            null
        }
    }
}

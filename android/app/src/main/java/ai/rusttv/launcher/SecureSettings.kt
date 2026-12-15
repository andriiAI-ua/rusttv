package ai.rusttv.launcher

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.provider.Settings

/**
 * The only code in the launcher that writes a system setting (HISTORY.md § 7).
 *
 * `WRITE_SECURE_SETTINGS` would let the app write any global or secure
 * setting; this object restricts it to the three animation scales, by enum,
 * with the CLI's value rule, and to the screensaver list with the CLI's
 * component rule (SCREENSAVER.md § 4a). A build check fails if anything else
 * in the APK calls a settings writer (android/check-dex.sh).
 */
object SecureSettings {
    /** The screensaver list; Android has no public name for this key. */
    private const val DREAMS = "screensaver_components"

    /** Whether the screensaver starts at all: 1 or 0. */
    private const val DREAMS_ON = "screensaver_enabled"

    /**
     * One dream service, `package/class`: the rule of `DreamComponents` in
     * rusttv-core and of the launcher's `valid_components`.
     */
    private const val COMPONENT =
        """[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)+/\.?[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)*"""

    /** A screensaver list: one or more components, joined by ",". */
    private val DREAM_LIST = Regex("""^$COMPONENT(,$COMPONENT)*$""")

    /** The longest screensaver list accepted, as in rusttv-core. */
    private const val DREAM_LIST_MAX = 1024

    /** The allowlisted keys, in rusttv-history's `SETTING_KEYS` order. */
    private val KEYS = arrayOf(
        Settings.Global.ANIMATOR_DURATION_SCALE,
        Settings.Global.TRANSITION_ANIMATION_SCALE,
        Settings.Global.WINDOW_ANIMATION_SCALE,
    )

    /** The CLI's rule for a scale: 1–2 digits, then up to 3 decimals. */
    private val VALUE = Regex("""^[0-9]{1,2}(\.[0-9]{1,3})?$""")

    /** Whether the launcher was granted `WRITE_SECURE_SETTINGS` (from the Mac). */
    fun canWrite(context: Context): Boolean =
        context.checkSelfPermission(Manifest.permission.WRITE_SECURE_SETTINGS) ==
            PackageManager.PERMISSION_GRANTED

    /** The key at [index], or null for any other index. */
    fun key(index: Int): String? = KEYS.getOrNull(index)

    /** An allowlisted setting's value; null when unset or not allowlisted. */
    fun get(context: Context, index: Int): String? =
        key(index)?.let { Settings.Global.getString(context.contentResolver, it) }

    /** Writes an allowlisted setting; false when refused or not allowed. */
    fun put(context: Context, index: Int, value: String): Boolean {
        val key = key(index) ?: return false
        if (!VALUE.matches(value) || !canWrite(context)) return false
        return try {
            Settings.Global.putString(context.contentResolver, key, value)
        } catch (e: SecurityException) {
            false
        }
    }

    /**
     * The screensaver list; null when unset (the TV's default). Throws
     * `SecurityException` when Android doesn't let apps read the key.
     */
    fun dreams(context: Context): String? =
        Settings.Secure.getString(context.contentResolver, DREAMS)

    /** Whether the screensaver starts at all: 1, 0, or -1 when unknown. */
    fun dreamsOn(context: Context): Int = try {
        Settings.Secure.getInt(context.contentResolver, DREAMS_ON, -1)
    } catch (e: SecurityException) {
        -1
    }

    /**
     * Writes the screensaver list; null makes it unset (the TV's default).
     * False when the value breaks the rule, without the grant, or refused.
     */
    fun putDreams(context: Context, value: String?): Boolean {
        if (value != null && (value.length > DREAM_LIST_MAX || !DREAM_LIST.matches(value))) {
            return false
        }
        if (!canWrite(context)) return false
        return try {
            Settings.Secure.putString(context.contentResolver, DREAMS, value)
        } catch (e: SecurityException) {
            false
        } catch (e: IllegalArgumentException) {
            false
        }
    }
}

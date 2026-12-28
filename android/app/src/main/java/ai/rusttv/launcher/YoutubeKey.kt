package ai.rusttv.launcher

import android.content.Context
import android.content.SharedPreferences
import android.util.Log
import android.view.KeyEvent

/**
 * The remote's YouTube key in the kids' profile (PROFILES.md § 11): which app
 * opens in place of YouTube, and which key it is. Kept in the app's private
 * preferences, because Android can restart the pointer's service before the
 * launcher runs.
 */
internal object YoutubeKey {
    /** In place of an app: the launcher decides (android.rs has the same word). */
    const val ASK = "ask"

    /** YouTube's app for TVs. */
    const val YOUTUBE = "com.google.android.youtube.tv"

    private const val FILE = "youtube_key"
    private const val APP = "app"
    private const val CODE = "code"

    @Volatile
    private var loaded: SharedPreferences? = null

    private fun store(context: Context): SharedPreferences =
        loaded ?: context.applicationContext
            .getSharedPreferences(FILE, Context.MODE_PRIVATE)
            .also { loaded = it }

    /** The app that opens in place of YouTube, or [ASK]; null: YouTube's key is its own. */
    fun app(context: Context): String? = store(context).getString(APP, null)

    /** The key's code; `KEYCODE_UNKNOWN` until YouTube opened with it once. */
    fun code(context: Context): Int = store(context).getInt(CODE, KeyEvent.KEYCODE_UNKNOWN)

    /** Gives YouTube's key to [app] or the launcher ([ASK]), or back to YouTube (null). */
    fun set(context: Context, app: String?) {
        if (app != app(context)) store(context).edit().putString(APP, app).apply()
        PointerService.watchKeys()
    }

    /** Keeps the code of the key that opened YouTube. */
    fun learn(context: Context, code: Int) {
        store(context).edit().putInt(CODE, code).apply()
        Log.i("RustTV", "the remote's YouTube key is ${KeyEvent.keyCodeToString(code)}")
    }

    /** Forgets the key: the next press opens YouTube and is learned again. */
    fun forget(context: Context) {
        store(context).edit().remove(CODE).apply()
    }

    /**
     * Whether the launcher gets the key itself, or the key has nothing to open:
     * the arrows, OK, Back, digits, volume, brightness and power.
     */
    fun own(code: Int): Boolean = when (code) {
        KeyEvent.KEYCODE_UNKNOWN, KeyEvent.KEYCODE_BACK, KeyEvent.KEYCODE_ESCAPE, KeyEvent.KEYCODE_DEL,
        KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER,
        KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_VOLUME_DOWN, KeyEvent.KEYCODE_VOLUME_MUTE,
        KeyEvent.KEYCODE_BRIGHTNESS_UP, KeyEvent.KEYCODE_BRIGHTNESS_DOWN,
        KeyEvent.KEYCODE_POWER, KeyEvent.KEYCODE_TV_POWER, KeyEvent.KEYCODE_STB_POWER,
        KeyEvent.KEYCODE_AVR_POWER, KeyEvent.KEYCODE_SLEEP, KeyEvent.KEYCODE_SOFT_SLEEP,
        KeyEvent.KEYCODE_WAKEUP -> true
        in KeyEvent.KEYCODE_DPAD_UP..KeyEvent.KEYCODE_DPAD_CENTER -> true
        in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 -> true
        in KeyEvent.KEYCODE_NUMPAD_0..KeyEvent.KEYCODE_NUMPAD_9 -> true
        else -> false
    }

    /**
     * Whether a key may be one that opens an app. Keys with a job of their own
     * (arrows, OK, Home, digits, letters, volume, media, inputs, search and
     * voice) never are: a voice command that opens YouTube must not teach the
     * service the microphone's key.
     */
    fun opensApps(code: Int): Boolean = when (code) {
        in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12 -> true
        KeyEvent.KEYCODE_BOOKMARK -> true
        in KeyEvent.KEYCODE_BUTTON_1..KeyEvent.KEYCODE_BUTTON_16 -> true
        in KeyEvent.KEYCODE_CONTACTS..KeyEvent.KEYCODE_CALCULATOR -> true
        // KEYCODE_VIDEO_APP_1 (API 33) and all later codes, also a maker's own.
        else -> code >= 289
    }
}

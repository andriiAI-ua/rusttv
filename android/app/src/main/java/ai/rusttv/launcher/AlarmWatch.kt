package ai.rusttv.launcher

import ai.rusttv.shared.Alarm
import ai.rusttv.shared.AlarmSource
import ai.rusttv.shared.Net
import android.content.Context
import android.os.Handler
import android.os.HandlerThread
import android.os.PowerManager
import android.util.Log
import java.io.IOException

/**
 * Watches the Gotify server for a red air alarm (ALARM.md) and has the
 * rocket shown over the app in front. The pointer's service runs it: the
 * service lives while the TV is on, and it can draw over other apps.
 *
 * It asks only while the screen is on and only the owner's own server. The
 * direct source has one request a minute for its key: the dashboard app
 * uses that one.
 */
internal class AlarmWatch(private val context: Context, private val onRed: () -> Unit) {
    private val thread = HandlerThread("alarm").apply { start() }
    private val handler = Handler(thread.looper)
    private val shown = context.getSharedPreferences("alarm", Context.MODE_PRIVATE)
    private val poll = Runnable { again(check()) }

    init {
        handler.post(poll)
    }

    /** Asks now: the settings changed. */
    fun now() = again(0)

    fun stop() {
        thread.quitSafely()
        state = ""
    }

    private fun again(delay: Long) {
        handler.removeCallbacks(poll)
        handler.postDelayed(poll, delay)
    }

    /** One look; returns the time to the next one. */
    private fun check(): Long {
        val source = AlarmSource.load(context.filesDir) as? AlarmSource.Gotify
        if (source == null) {
            state = ""
            return IDLE_MS
        }
        if (!context.getSystemService(PowerManager::class.java).isInteractive) return POLL_MS
        return try {
            val alarm = source.read()
            state = "${alarm.level.name.lowercase()}\n${alarm.region}"
            if (alarm.level == Alarm.Level.RED) red(alarm.levelSince ?: alarm.at)
            POLL_MS
        } catch (e: IOException) {
            Log.w("RustTV", "the alarm from Gotify: ${e.message}")
            state = when {
                e is AlarmSource.NoMessages -> "empty"
                e is Net.Refused && e.code in listOf(401, 403) -> "refused"
                else -> "silent"
            }
            RETRY_MS
        }
    }

    /**
     * Shows the rocket once for each red alarm, also after a restart. An
     * alarm that turned red long ago (the TV was off) is no news.
     */
    private fun red(since: Long) {
        if (since <= shown.getLong(SHOWN, 0) || System.currentTimeMillis() - since > NEWS_MS) return
        shown.edit().putLong(SHOWN, since).apply()
        onRed()
    }

    companion object {
        /** The last answer: "none", "yellow" or "red" with the region, "empty", "refused", "silent" or "". */
        @Volatile
        var state = ""
            private set

        private const val SHOWN = "red_since"
        private const val POLL_MS = 10_000L
        private const val RETRY_MS = 30_000L
        private const val IDLE_MS = 60_000L
        private const val NEWS_MS = 10L * 60 * 1000
    }
}

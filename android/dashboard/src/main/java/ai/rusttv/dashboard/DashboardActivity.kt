package ai.rusttv.dashboard

import ai.rusttv.shared.AlarmSource
import ai.rusttv.shared.Cities
import ai.rusttv.shared.Meteo
import ai.rusttv.shared.Net
import android.app.Activity
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.KeyEvent
import java.io.IOException
import java.util.concurrent.Executors

/**
 * The dashboard (DASHBOARD.md): one screen with the weather, the air alarm
 * and the power. The first picture comes from the copy in the app's files;
 * then the sources are asked at the same time, and each one's answer goes on
 * the board as it comes. OK on the remote asks again at once.
 *
 * The board doesn't hold the screen on: a still picture would burn in, so
 * the TV's screensaver may start over it.
 */
class DashboardActivity : Activity() {
    private val main = Handler(Looper.getMainLooper())
    private val pool = Executors.newCachedThreadPool()
    private lateinit var kept: Kept
    private lateinit var view: BoardView

    /** The sources that are being asked. */
    private val busy = mutableSetOf<Source>()
    /** The sources that answered or failed since the start. */
    private val asked = mutableSetOf<Source>()
    /** Why a source has no answer, for the board's last line. */
    private val problems = sortedMapOf<Source, String>()
    private val tick = Runnable { refresh() }

    private enum class Source { SETTINGS, WEATHER, ALARM, HOME }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        kept = Kept(filesDir)
        view = BoardView(this)
        setContentView(view)
        draw()
    }

    override fun onStart() {
        super.onStart()
        refresh()
    }

    override fun onStop() {
        main.removeCallbacks(tick)
        super.onStop()
    }

    override fun onDestroy() {
        pool.shutdownNow()
        super.onDestroy()
    }

    override fun onKeyDown(code: Int, event: KeyEvent): Boolean {
        val ok = code == KeyEvent.KEYCODE_DPAD_CENTER || code == KeyEvent.KEYCODE_ENTER
        if (!ok) return super.onKeyDown(code, event)
        if (event.repeatCount == 0) refresh()
        return true
    }

    private fun refresh() {
        main.removeCallbacks(tick)
        main.postDelayed(tick, EVERY_MS)
        ask(Source.SETTINGS, { Settings.read(this) }, ::ask)
        draw()
    }

    private fun ask(settings: Settings) {
        kept.alarmSet = settings.alarm != null
        kept.power = settings.home?.power ?: false
        kept.queue = settings.home?.queue.orEmpty()
        if (settings.home == null) kept.home = null
        if (settings.alarm == null) kept.alarm = null
        problems.keys.retainAll(
            setOfNotNull(
                Source.WEATHER,
                Source.ALARM.takeIf { settings.alarm != null },
                Source.HOME.takeIf { settings.home != null },
            ),
        )

        ask(Source.WEATHER, {
            // The launcher doesn't know the city yet, or it isn't there.
            val city = settings.city ?: Cities.resolve(filesDir)
            city to city?.let { Meteo(filesDir).refresh(it) }
        }) { (city, weather) ->
            kept.city = city
            kept.weather = weather
            if (city == null) problems[Source.WEATHER] = "Виберіть місто на сторінці RustTV"
        }
        settings.alarm?.let { source ->
            val now = System.currentTimeMillis()
            if (source is AlarmSource.Direct && now - kept.alarmAskedAt in 0 until KEY_EVERY_MS) return@let
            kept.alarmAskedAt = now
            ask(Source.ALARM, source::read) { kept.alarm = it }
        }
        settings.home?.let { home ->
            val old = kept.home
            ask(Source.HOME, {
                val values = home.read(old, pool)
                main.post {
                    kept.home = values
                    asked += Source.HOME
                    draw()
                }
                home.withYesterday(values) ?: values
            }) { kept.home = it }
        }
    }

    /**
     * Runs [work] on a thread of its own, then [done] on the main thread. A
     * source that still works on the last question isn't asked again.
     */
    private fun <T> ask(source: Source, work: () -> T, done: (T) -> Unit) {
        if (!busy.add(source)) return
        pool.execute {
            val result = try {
                Result.success(work())
            } catch (e: IOException) {
                Result.failure(e)
            } catch (e: SecurityException) {
                // The launcher has another signature (DASHBOARD.md § 4).
                Result.failure(e)
            }
            main.post {
                if (isDestroyed) return@post
                busy -= source
                asked += source
                result.onSuccess {
                    problems -= source
                    done(it)
                }.onFailure {
                    Log.w("RustTV", "dashboard: $source: ${it.message}")
                    problems[source] = problem(source, it)
                }
                if (busy.isEmpty() && problems.isEmpty()) kept.updatedAt = System.currentTimeMillis()
                save()
                draw()
            }
        }
    }

    private fun problem(source: Source, error: Throwable): String {
        val code = (error as? Net.Refused)?.code
        return when (source) {
            Source.SETTINGS -> "Немає доступу до налаштувань RustTV"
            Source.WEATHER -> "meteo.gov.ua не відповідає"
            Source.ALARM -> when {
                error is AlarmSource.NoMessages -> "У Gotify ще немає повідомлень про тривогу"
                code == 401 || code == 403 -> "Джерело тривоги не приймає ключ"
                code == 429 -> "Ключ тривоги використовує ще хтось"
                else -> "Джерело тривоги не відповідає"
            }
            Source.HOME -> if (code == 401) "Home Assistant не приймає токен" else "Home Assistant не відповідає"
        }
    }

    private fun save() {
        val text = kept.text()
        pool.execute {
            try {
                kept.store(text)
            } catch (e: IOException) {
                Log.w("RustTV", "dashboard: the copy: ${e.message}")
            }
        }
    }

    private fun draw() {
        view.show(
            Board.of(
                kept,
                now = System.currentTimeMillis(),
                weatherAsked = Source.WEATHER in asked,
                alarmAsked = Source.ALARM in asked,
                homeAsked = Source.HOME in asked,
                problem = problems.values.firstOrNull(),
            ),
        )
    }

    private companion object {
        /** A little over the minute that a key of the alarm service needs. */
        const val EVERY_MS = 61_000L
        const val KEY_EVERY_MS = 60_000L
    }
}

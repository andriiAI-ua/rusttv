package ai.rusttv.shared

import java.io.File
import java.io.IOException
import java.time.OffsetDateTime
import java.time.format.DateTimeParseException
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * The air alarm in [region]: [level] now, since [since] (null: not known),
 * as the source said at [at]. The level is this one since [levelSince]: an
 * alarm can turn from yellow to red. All times in milliseconds.
 */
class Alarm(val level: Level, val since: Long?, val levelSince: Long?, val region: String, val at: Long) {
    /** The two levels of the Cabinet of Ministers' resolution 1092. */
    enum class Level {
        NONE,
        /** Drones. */
        YELLOW,
        /** Missiles, a massive or combined attack. */
        RED,
    }
}

/**
 * Where the alarm comes from (ALARM.md): the settings page writes the choice
 * to `alarm.json` in the launcher's files (alarm.rs), and the dashboard app
 * gets it from the launcher.
 */
sealed class AlarmSource {
    /** The alarm now. Call only on a background thread. */
    abstract fun read(): Alarm

    /** Gotify answers, but it has no message about an alarm yet. */
    class NoMessages : IOException("no message about the alarm")

    /**
     * The messages of the owner's alarm service on a Gotify server. They are
     * events: the last one about the alarm is the state. The title starts
     * with the level's mark.
     */
    class Gotify(private val url: String, private val token: String) : AlarmSource() {
        override fun read(): Alarm {
            val now = System.currentTimeMillis()
            var last: Event? = null
            var since: Long? = null
            var levelSince: Long? = null
            var sameLevel = true
            var before: Long? = null
            fun found() = last?.let { Alarm(it.level, since, levelSince, it.region, now) }
                ?: throw NoMessages()
            repeat(MAX_PAGES) {
                val page = page(before)
                val messages = page.optJSONArray("messages") ?: throw IOException("not Gotify's answer")
                for (i in 0 until messages.length()) {
                    val message = messages.optJSONObject(i) ?: continue
                    val event = event(message) ?: continue
                    if (last == null) last = event
                    // The alarm can change its level: go back to its start.
                    if (last === event || event.level != Alarm.Level.NONE) since = event.at
                    sameLevel = sameLevel && event.level == last?.level
                    if (sameLevel) levelSince = event.at
                    if (event.starts || event.level == Alarm.Level.NONE) return found()
                }
                before = page.optJSONObject("paging")?.optLong("since")?.takeIf { it > 0 } ?: return found()
            }
            return found()
        }

        /** The newest messages, or those before the message [before]. */
        private fun page(before: Long?): JSONObject {
            val from = if (before != null) "&since=$before" else ""
            val answer = Net.get("$url/message?limit=$PAGE$from", MAX_BYTES, Net.Secret("X-Gotify-Key", token))
            return try {
                JSONObject(answer.text())
            } catch (e: JSONException) {
                throw IOException("not Gotify's answer")
            }
        }

        /** What a message says about the alarm. */
        private class Event(val level: Alarm.Level, val starts: Boolean, val region: String, val at: Long?)

        /** Null for a message about something else. */
        private fun event(message: JSONObject): Event? {
            val title = message.optString("title")
            val at = time(message.optString("date"))
            val region = title.substringAfter(": ", "")
            return when {
                title.startsWith("🟢 Відбій тривоги") -> Event(Alarm.Level.NONE, false, region, at)
                title.startsWith("🔴 Червона тривога:") -> Event(Alarm.Level.RED, true, region, at)
                title.startsWith("🟡 Жовта тривога:") -> Event(Alarm.Level.YELLOW, true, region, at)
                title.startsWith("🔴 Тривога стала червоною") || title.startsWith("🔴 Червона тривога триває") ->
                    Event(Alarm.Level.RED, false, region, at)
                title.startsWith("🟡 Тривога стала жовтою") || title.startsWith("🟡 Жовта тривога триває") ->
                    Event(Alarm.Level.YELLOW, false, region, at)
                // Another region: the body has its state.
                title.startsWith("📍 Регіон змінено") -> {
                    val body = message.optString("message")
                    val level = when {
                        "🔴" in body -> Alarm.Level.RED
                        "🟡" in body -> Alarm.Level.YELLOW
                        else -> Alarm.Level.NONE
                    }
                    Event(level, true, region, at)
                }
                else -> null
            }
        }

        private companion object {
            const val PAGE = 50
            /** Other apps' messages can bury the last one about the alarm. */
            const val MAX_PAGES = 10
        }
    }

    /**
     * The Ukraine Alarm service itself, with a key of one's own. It allows a
     * key one request a minute for everything that uses it.
     */
    class Direct(private val key: String, private val region: Int) : AlarmSource() {
        override fun read(): Alarm {
            val answer = Net.get(
                "https://api.ukrainealarm.com/api/v3/alerts/$region",
                MAX_BYTES,
                Net.Secret("Authorization", key),
            )
            val regions = try {
                JSONArray(answer.text())
            } catch (e: JSONException) {
                throw IOException("not the alarm service's answer")
            }
            var level = Alarm.Level.NONE
            var since: Long? = null
            for (alert in objects(regions).flatMap { objects(it.optJSONArray("activeAlerts")) }) {
                val levels = objects(alert.optJSONArray("activeAlertLevels")).map { it.optString("alertLevel") }
                // An alert without a level, or with a new one, counts as red.
                val yellow = levels.isNotEmpty() && levels.all { it.equals("Yellow", ignoreCase = true) }
                level = maxOf(level, if (yellow) Alarm.Level.YELLOW else Alarm.Level.RED)
                val at = time(alert.optString("lastUpdate"))
                if (at != null && at < (since ?: Long.MAX_VALUE)) since = at
            }
            // A region that the service doesn't know gives no entry at all.
            val name = objects(regions).firstOrNull()?.optString("regionName")
                ?: throw IOException("the alarm service doesn't know the region $region")
            return Alarm(level, since, since, name, System.currentTimeMillis())
        }

        private fun objects(array: JSONArray?): List<JSONObject> =
            (0 until (array?.length() ?: 0)).mapNotNull { array?.optJSONObject(it) }
    }

    companion object {
        /** The settings' file in the launcher's files directory. */
        const val FILE = "alarm.json"
        private const val MAX_BYTES = 1 shl 20

        /** Null: no source chosen. */
        fun parse(text: String?): AlarmSource? {
            val json = try {
                JSONObject(text ?: return null)
            } catch (e: JSONException) {
                return null
            }
            return when (json.optString("from")) {
                "gotify" -> Gotify(json.optString("url"), json.optString("token"))
                "direct" -> Direct(json.optString("key"), json.optInt("region"))
                else -> null
            }
        }

        /** The launcher's own choice, from its files directory. */
        fun load(dir: File): AlarmSource? = try {
            File(dir, FILE).takeIf { it.isFile }?.readText()?.let(::parse)
        } catch (e: IOException) {
            null
        }

        private fun time(text: String): Long? = try {
            OffsetDateTime.parse(text).toInstant().toEpochMilli()
        } catch (e: DateTimeParseException) {
            null
        }
    }
}

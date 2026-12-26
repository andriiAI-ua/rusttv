package ai.rusttv.dashboard

import ai.rusttv.shared.Net
import android.net.Uri
import java.io.IOException
import java.time.Instant
import java.time.OffsetDateTime
import java.time.format.DateTimeParseException
import java.util.Locale
import java.util.concurrent.Callable
import java.util.concurrent.ExecutionException
import java.util.concurrent.ExecutorService
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * Home Assistant's values for the board (DASHBOARD.md § 3), over its REST
 * API. [json] is the `home` that the launcher keeps (dashboard.rs).
 */
class Home(json: JSONObject) {
    private val url = json.optString("url")
    private val token = json.optString("token")

    /** The label over the outage schedule, for a home without Svitlo.live. */
    val queue: String = json.optString("queue")

    private val sensors: Map<String, List<String>> = json.optJSONObject("entities").let { all ->
        SENSORS.associateWith { name ->
            val list = all?.optJSONArray(name)
            (0 until (list?.length() ?: 0)).mapNotNull { list?.optString(it) }
        }
    }

    /** The names of Svitlo.live's sensors, from the next power-off's. */
    private val svitlo: List<String> =
        sensors.getValue("power_off").mapNotNull { SVITLO.matchEntire(it)?.groupValues?.get(1) }
    private val calendars = svitlo.map { "calendar.$it" }
    private val emergencies = svitlo.map { "binary_sensor.${it}_emergency_outages" }

    /** Whether the board has something to say about the power. */
    val power: Boolean =
        listOf("voltage", "ups", "grid", "power_off", "power_on").any { sensors.getValue(it).isNotEmpty() }

    /** The number of [entity], and its change since this time yesterday if known. */
    class Sensor(val entity: String, val value: Double, val change: Double?)

    /** The values that Home Assistant gave at [at]; null: no such value. */
    class Values(
        val at: Long,
        val temperature: Sensor? = null,
        val humidity: Sensor? = null,
        val airQuality: Sensor? = null,
        val voltage: Double? = null,
        /** Whether the home has power, from the grid or a generator. */
        val powered: Boolean? = null,
        /** Whether the power is the grid's. */
        val grid: Boolean? = null,
        /** The next changes by the schedule, in milliseconds. */
        val nextOff: Long? = null,
        val nextOn: Long? = null,
        /**
         * Whether there is a schedule, also one without outages; null: its
         * sensors gave nothing.
         */
        val schedule: Boolean? = null,
        /** Emergency outages: the schedule doesn't apply. */
        val emergency: Boolean = false,
        /** The outage queue that Svitlo.live names. */
        val queue: String? = null,
        /** The values of this time yesterday, by entity. */
        val yesterday: Map<String, Past> = emptyMap(),
    )

    /** A value of 24 hours ago, read at [readAt]. */
    class Past(val value: Double, val readAt: Long)

    private class State(val text: String, val attributes: JSONObject?, val changed: Long?, val reported: Long?) {
        /** The number, unless the sensor has been silent for long. */
        fun number(now: Long): Double? =
            text.toDoubleOrNull()?.takeIf { it.isFinite() && now - (reported ?: now) <= FRESH_MS }
    }

    /**
     * The values now, asked at the same time. The changes since yesterday
     * are the ones that [old] knows; [withYesterday] asks for the others.
     */
    fun read(old: Values?, pool: ExecutorService): Values {
        val now = System.currentTimeMillis()
        val asked = (sensors.values.flatten() + calendars + emergencies).distinct()
            .associateWith { id -> pool.submit(Callable { state(id) }) }
        var refused: IOException? = null
        val states = asked.mapNotNull { (id, answer) ->
            try {
                answer.get()?.let { id to it }
            } catch (e: ExecutionException) {
                refused = e.cause as? IOException ?: throw e
                null
            }
        }.toMap()
        // One silent sensor is no reason to drop the others.
        refused?.let { if (states.isEmpty()) throw it }

        val yesterday = old?.yesterday.orEmpty().filterValues { now - it.readAt <= PAST_MAX_AGE_MS }
        fun all(name: String) = sensors.getValue(name).mapNotNull { states[it] }
        fun sensor(name: String): Sensor? {
            for (id in sensors.getValue(name)) {
                val value = states[id]?.number(now) ?: continue
                return changed(name, Sensor(id, value, null), yesterday)
            }
            return null
        }
        val voltage = all("voltage").firstNotNullOfOrNull { it.number(now) }
        val changes = all("power_off") + all("power_on")
        val calendar = calendars.firstNotNullOfOrNull { states[it]?.attributes }
        val emergency = emergencies.firstNotNullOfOrNull { states[it] }
        return Values(
            at = now,
            temperature = sensor("temperature"),
            humidity = sensor("humidity"),
            airQuality = sensor("air_quality"),
            voltage = voltage,
            powered = all("ups").firstNotNullOfOrNull { ups(it.text) } ?: voltage?.let { it >= GRID_VOLTS },
            grid = all("grid").firstNotNullOfOrNull { state ->
                when (state.text) {
                    "on" -> true
                    "off" -> false
                    else -> null
                }
            },
            nextOff = all("power_off").firstNotNullOfOrNull { scheduled(it, now) },
            nextOn = all("power_on").firstNotNullOfOrNull { scheduled(it, now) },
            schedule = calendar?.let(::hasSchedule) ?: true.takeIf { changes.isNotEmpty() },
            emergency = emergency?.text == "on",
            queue = ((calendar ?: emergency?.attributes)?.opt("queue") as? String)?.trim()?.ifEmpty { null },
            yesterday = yesterday,
        )
    }

    /**
     * [values] with the changes since this time yesterday; null when they
     * are all known. Home Assistant's history is slow, so the board shows
     * the values first.
     */
    fun withYesterday(values: Values): Values? {
        val now = System.currentTimeMillis()
        val past = values.yesterday.toMutableMap()
        val shown = mapOf(
            "temperature" to values.temperature,
            "humidity" to values.humidity,
            "air_quality" to values.airQuality,
        )
        for ((name, sensor) in shown) {
            for (id in own(name, sensor ?: continue)) {
                if (now - (past[id]?.readAt ?: 0) <= PAST_EVERY_MS) break
                val value = try {
                    before(id, now - DAY_MS)
                } catch (e: IOException) {
                    null
                } ?: continue
                past[id] = Past(value, now)
                break
            }
        }
        if (past == values.yesterday) return null
        return Values(
            at = values.at,
            temperature = changed("temperature", values.temperature, past),
            humidity = changed("humidity", values.humidity, past),
            airQuality = changed("air_quality", values.airQuality, past),
            voltage = values.voltage,
            powered = values.powered,
            grid = values.grid,
            nextOff = values.nextOff,
            nextOn = values.nextOn,
            schedule = values.schedule,
            emergency = values.emergency,
            queue = values.queue,
            yesterday = past,
        )
    }

    /** The sensors for yesterday's value: [sensor]'s own, else the list's next one. */
    private fun own(name: String, sensor: Sensor): List<String> =
        (listOf(sensor.entity) + sensors.getValue(name)).distinct()

    private fun changed(name: String, sensor: Sensor?, past: Map<String, Past>): Sensor? {
        val was = own(name, sensor ?: return null).firstNotNullOfOrNull { past[it] }
        return Sensor(sensor.entity, sensor.value, was?.let { sensor.value - it.value })
    }

    /** Null: Home Assistant has no such entity, or no value for it. */
    private fun state(id: String): State? {
        val json = try {
            JSONObject(get("api/states/$id"))
        } catch (e: Net.Refused) {
            if (e.code == 404) return null else throw e
        } catch (e: JSONException) {
            throw IOException("not Home Assistant's answer")
        }
        val text = json.optString("state")
        if (text.isEmpty() || text == "unavailable" || text == "unknown") return null
        val changed = time(json.optString("last_changed"))
        return State(
            text = text,
            attributes = json.optJSONObject("attributes"),
            changed = changed,
            // It moves with each report, also when the value stays.
            reported = time(json.optString("last_reported")) ?: time(json.optString("last_updated")) ?: changed,
        )
    }

    /**
     * The number that [id] had at [at]: the last one in the hour before, else
     * the first one in the hour after.
     */
    private fun before(id: String, at: Long): Double? {
        val from = Instant.ofEpochMilli((at - PAST_WINDOW_MS) / 1000 * 1000)
        val until = Instant.ofEpochMilli((at + PAST_WINDOW_MS) / 1000 * 1000)
        val answer = get(
            "api/history/period/$from?filter_entity_id=$id&end_time=${Uri.encode(until.toString())}" +
                "&minimal_response&no_attributes",
        )
        val series = try {
            JSONArray(answer).optJSONArray(0) ?: return null
        } catch (e: JSONException) {
            throw IOException("not Home Assistant's answer")
        }
        var last: Double? = null
        for (i in 0 until series.length()) {
            val entry = series.optJSONObject(i) ?: continue
            val value = entry.optString("state").toDoubleOrNull()?.takeIf { it.isFinite() } ?: continue
            if ((time(entry.optString("last_changed")) ?: 0) > at) return last ?: value
            last = value
        }
        return last
    }

    private fun get(path: String): String =
        Net.get("$url/$path", MAX_BYTES, Net.Secret.bearer(token)).text()

    companion object {
        private val SENSORS =
            listOf("temperature", "humidity", "air_quality", "voltage", "ups", "grid", "power_off", "power_on")
        /** Svitlo.live names its sensors so, with one name for all of them. */
        private val SVITLO = Regex("""sensor\.(.+)_next_power_off""")
        private const val MAX_BYTES = 1 shl 20
        private const val DAY_MS = 24L * 60 * 60 * 1000
        /** A sensor silent for longer has no value now. */
        const val FRESH_MS = 30L * 60 * 1000
        /** More than this on the UPS's input is the grid or a generator. */
        private const val GRID_VOLTS = 100.0
        /** Yesterday's value moves slowly: asked this often, used so long. */
        private const val PAST_EVERY_MS = 15L * 60 * 1000
        private const val PAST_MAX_AGE_MS = 60L * 60 * 1000
        private const val PAST_WINDOW_MS = 60L * 60 * 1000
        private const val STEP_MS = 15L * 60 * 1000
        private val WAIT = Regex(
            """(?:(\d+)\s*d\s*)?(?:(\d+)\s*h\s*)?(?:(\d+)\s*m(?:in)?\s*)?""",
            RegexOption.IGNORE_CASE,
        )

        /** NUT's status, such as `OL CHRG` or `OB DISCHRG`. */
        private fun ups(text: String): Boolean? {
            val flags = text.uppercase(Locale.ROOT).split(' ')
            return when {
                "OB" in flags -> false
                "OL" in flags -> true
                else -> null
            }
        }

        /**
         * Whether Svitlo.live's calendar has a schedule: during emergency
         * outages, and when the supplier gives none, it has no state and no
         * half-hours for today.
         */
        private fun hasSchedule(calendar: JSONObject): Boolean =
            calendar.optString("now_status") in listOf("on", "off") ||
                (calendar.optJSONArray("today_48half")?.length() ?: 0) > 0

        /**
         * The time of the next change; null when it isn't still to come. The
         * state is a time, a number with a unit of time (without one:
         * minutes) or "1h 20m". A wait counts from the state's change, and
         * its end goes to the nearest 15 minutes: the schedules have steps
         * of 30, and "6.79 h" is some minutes off.
         */
        private fun scheduled(state: State, now: Long): Long? {
            val text = state.text.trim()
            val number = text.toDoubleOrNull()
            val wait = if (number != null) {
                if (!number.isFinite()) return null
                val minute = 60_000.0
                val unit = state.attributes?.optString("unit_of_measurement")
                (number * when (unit?.trim()?.lowercase(Locale.ROOT)) {
                    "d" -> 24 * 60 * minute
                    "h" -> 60 * minute
                    "s" -> 1000.0
                    "ms" -> 1.0
                    else -> minute
                }).toLong()
            } else {
                val parts = WAIT.matchEntire(text)?.groupValues?.drop(1)?.map { it.toLongOrNull() }
                if (parts == null || parts.all { it == null }) return time(text)?.takeIf { it > now }
                val (days, hours, minutes) = parts.map { it ?: 0 }
                ((days * 24 + hours) * 60 + minutes) * 60_000
            }
            val target = (state.changed ?: now) + wait
            return ((target + STEP_MS / 2) / STEP_MS * STEP_MS).takeIf { it > now }
        }

        private fun time(text: String): Long? = try {
            OffsetDateTime.parse(text.replace(' ', 'T')).toInstant().toEpochMilli()
        } catch (e: DateTimeParseException) {
            null
        }
    }
}

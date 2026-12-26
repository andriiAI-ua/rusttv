package ai.rusttv.dashboard

import ai.rusttv.shared.Alarm
import ai.rusttv.shared.Cities
import ai.rusttv.shared.City
import ai.rusttv.shared.Meteo
import ai.rusttv.shared.Net
import ai.rusttv.shared.Weather
import java.io.File
import java.io.IOException
import org.json.JSONException
import org.json.JSONObject

/**
 * What the board knows. It stays in [dir] between launches, so the first
 * picture needs no network (DASHBOARD.md § 2). No address, token or key goes
 * there. Only the main thread uses it.
 */
class Kept(private val dir: File) {
    var city: City? = null
    var weather: Weather? = null

    /** Whether an alarm source is chosen. */
    var alarmSet = false
    var alarm: Alarm? = null
    /** When the alarm's source was asked last: a key allows it once a minute. */
    var alarmAskedAt = 0L

    /** Whether the board has the power's card, and the settings' label on it. */
    var power = false
    var queue = ""
    var home: Home.Values? = null

    /** When all the sources answered last; 0: never. */
    var updatedAt = 0L

    init {
        val file = File(dir, FILE)
        try {
            if (file.isFile) read(JSONObject(file.readText()))
        } catch (e: IOException) {
            // Without the copy the board starts empty.
        } catch (e: JSONException) {
            // The same.
        }
        weather = city?.let { Meteo(dir).stored(it) }
    }

    /** The copy to write, for [store] on a background thread. */
    fun text(): String = JSONObject()
        .put("station", city?.station ?: 0)
        .put("updated_at", updatedAt)
        .put("alarm_set", alarmSet)
        .put("alarm_asked_at", alarmAskedAt)
        .put("alarm", alarm?.let {
            JSONObject().put("level", it.level.name).put("since", it.since).put("region", it.region).put("at", it.at)
        })
        .put("power", power)
        .put("queue", queue)
        .put("home", home?.let(::write))
        .toString()

    fun store(text: String) = synchronized(FILE) { Net.store(File(dir, FILE), text) }

    private fun read(json: JSONObject) {
        city = Cities.find(json.optInt("station"))
        updatedAt = json.optLong("updated_at")
        alarmSet = json.optBoolean("alarm_set")
        alarmAskedAt = json.optLong("alarm_asked_at")
        alarm = json.optJSONObject("alarm")?.let { kept ->
            val level = Alarm.Level.entries.find { it.name == kept.optString("level") } ?: return@let null
            val since = kept.long("since")
            Alarm(level, since, since, kept.optString("region"), kept.optLong("at"))
        }
        power = json.optBoolean("power")
        queue = json.optString("queue")
        home = json.optJSONObject("home")?.let { kept ->
            Home.Values(
                at = kept.optLong("at"),
                temperature = sensor(kept, "temperature"),
                humidity = sensor(kept, "humidity"),
                airQuality = sensor(kept, "air_quality"),
                voltage = kept.number("voltage"),
                powered = kept.flag("powered"),
                grid = kept.flag("grid"),
                nextOff = kept.long("next_off"),
                nextOn = kept.long("next_on"),
                schedule = kept.flag("schedule"),
                emergency = kept.optBoolean("emergency"),
                queue = kept.optString("queue").ifEmpty { null },
            )
        }
    }

    private fun write(home: Home.Values): JSONObject = JSONObject()
        .put("at", home.at)
        .put("temperature", home.temperature?.let(::write))
        .put("humidity", home.humidity?.let(::write))
        .put("air_quality", home.airQuality?.let(::write))
        .put("voltage", home.voltage)
        .put("powered", home.powered)
        .put("grid", home.grid)
        .put("next_off", home.nextOff)
        .put("next_on", home.nextOn)
        .put("schedule", home.schedule)
        .put("emergency", home.emergency)
        .put("queue", home.queue)

    private fun write(sensor: Home.Sensor): JSONObject =
        JSONObject().put("entity", sensor.entity).put("value", sensor.value).put("change", sensor.change)

    private fun sensor(json: JSONObject, name: String): Home.Sensor? = json.optJSONObject(name)?.let { kept ->
        kept.number("value")?.let { Home.Sensor(kept.optString("entity"), it, kept.number("change")) }
    }

    private fun JSONObject.number(name: String): Double? = if (has(name)) optDouble(name).takeIf { it.isFinite() } else null

    private fun JSONObject.long(name: String): Long? = if (has(name)) optLong(name) else null

    private fun JSONObject.flag(name: String): Boolean? = if (has(name)) optBoolean(name) else null

    private companion object {
        const val FILE = "board.json"
    }
}

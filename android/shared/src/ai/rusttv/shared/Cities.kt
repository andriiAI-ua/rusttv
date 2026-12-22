package ai.rusttv.shared

import java.io.File
import java.io.IOException
import kotlin.math.cos
import org.json.JSONException
import org.json.JSONObject

/** A city that meteo.gov.ua has an informer for, by its weather [station]. */
class City(
    val station: Int,
    val name: String,
    val latitude: Double,
    val longitude: Double,
)

/**
 * The cities and the TV's own one (SCREENSAVER.md § 3a). An adult chooses it
 * on the settings page; without a choice it is the nearest one to the place
 * of the TV's internet address.
 */
object Cities {
    /** The settings page's list has the same cities (`CITIES` in settings.rs). */
    val ALL = listOf(
        City(33562, "Вінниця", 49.23, 28.47),
        City(34504, "Дніпро", 48.46, 35.05),
        City(33325, "Житомир", 50.25, 28.66),
        City(34602, "Запоріжжя", 47.84, 35.14),
        City(33526, "Івано-Франківськ", 48.92, 24.71),
        City(33345, "Київ", 50.45, 30.52),
        City(33711, "Кропивницький", 48.51, 32.26),
        City(33187, "Луцьк", 50.75, 25.33),
        City(33393, "Львів", 49.84, 24.03),
        City(33846, "Миколаїв", 46.97, 31.99),
        City(33837, "Одеса", 46.48, 30.73),
        City(33699, "Первомайськ", 48.04, 30.85),
        City(33506, "Полтава", 49.59, 34.55),
        City(33301, "Рівне", 50.62, 26.25),
        City(33946, "Сімферополь", 44.95, 34.10),
        City(33275, "Суми", 50.91, 34.80),
        City(33415, "Тернопіль", 49.55, 25.59),
        City(33631, "Ужгород", 48.62, 22.29),
        City(33587, "Умань", 48.75, 30.22),
        City(34300, "Харків", 49.99, 36.23),
        City(33902, "Херсон", 46.64, 32.62),
        City(33429, "Хмельницький", 49.42, 26.99),
        City(33487, "Черкаси", 49.44, 32.06),
        City(33658, "Чернівці", 48.29, 25.94),
        City(33135, "Чернігів", 51.49, 31.29),
    )

    /** The adult's choice, written by the launcher (weather.rs). */
    private const val CHOSEN_FILE = "weather-city.json"
    /** The city of the internet address; station 0: not in Ukraine. */
    private const val FOUND_FILE = "weather-city-found.json"
    private const val FOUND_MAX_AGE_MS = 7L * 24 * 60 * 60 * 1000
    /** Gives the place of the address that asks; needs no account or key. */
    private const val PLACE_URL = "https://get.geojs.io/v1/ip/geo.json"
    private const val MAX_BYTES = 64 shl 10

    fun find(station: Int): City? = ALL.find { it.station == station }

    /** The adult's choice; null: by the internet address. */
    fun chosen(dir: File): City? = station(File(dir, CHOSEN_FILE))?.let(::find)

    /** The city found last by the internet address, without a request. */
    fun found(dir: File): City? = station(File(dir, FOUND_FILE))?.let(::find)

    /** What is known without a request: the choice, else the city found last. */
    fun known(dir: File): City? = chosen(dir) ?: found(dir)

    /**
     * The TV's city; null: the address isn't in Ukraine. Asks for the place
     * once a week; when the service doesn't answer, the last city stays.
     */
    fun resolve(dir: File): City? {
        chosen(dir)?.let { return it }
        val file = File(dir, FOUND_FILE)
        val age = System.currentTimeMillis() - file.lastModified()
        val stored = station(file)
        if (stored != null && age in 0 until FOUND_MAX_AGE_MS) return find(stored)
        val city = try {
            place(Net.get(PLACE_URL, MAX_BYTES).text())
        } catch (e: IOException) {
            return stored?.let { find(it) } ?: throw e
        }
        Net.store(file, JSONObject().put("station", city?.station ?: 0).toString())
        return city
    }

    /** The city nearest to the place in the service's answer. */
    private fun place(text: String): City? {
        val json = try {
            JSONObject(text)
        } catch (e: JSONException) {
            throw IOException("the place is not JSON")
        }
        if (json.optString("country_code") != "UA") return null
        val latitude = json.optString("latitude").toDoubleOrNull()
        val longitude = json.optString("longitude").toDoubleOrNull()
        if (latitude == null || longitude == null) throw IOException("the place has no coordinates")
        return ALL.minByOrNull { city ->
            val north = city.latitude - latitude
            // A degree of longitude is shorter here than one of latitude.
            val east = (city.longitude - longitude) * cos(Math.toRadians(latitude))
            north * north + east * east
        }
    }

    private fun station(file: File): Int? = try {
        if (file.isFile) JSONObject(file.readText()).optInt("station", 0) else null
    } catch (e: IOException) {
        null
    } catch (e: JSONException) {
        null
    }
}

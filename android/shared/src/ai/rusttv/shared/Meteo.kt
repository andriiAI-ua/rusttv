package ai.rusttv.shared

import java.io.File
import java.io.IOException
import java.time.DateTimeException
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.util.Locale
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.sin

/** The weather in one city, from meteo.gov.ua's informer. */
class Weather(val now: Now?, val days: List<Day>) {
    /** The last observation; [at] in milliseconds. */
    class Now(val degrees: Int, val humidity: Int?, val sky: String, val at: Long)

    /** The forecast for a day. */
    class Day(val date: LocalDate, val degrees: Int?, val sky: String)
}

/**
 * The weather informer of the Ukrainian Hydrometeorological Center: a script
 * of about 5 KB for web pages, with the last observation and up to 3 days.
 *
 * The last answer stays in [dir], so [stored] gives the weather at once, also
 * after a restart; [refresh] asks the site. Its file's time is the answer's.
 */
class Meteo(private val dir: File) {
    /** The last answer for [city], from the file; null without one. */
    fun stored(city: City): Weather? {
        val file = file(city)
        return try {
            if (file.isFile) parse(file.readText(), file.lastModified()) else null
        } catch (e: IOException) {
            null
        }
    }

    /** When the site answered last for [city], in milliseconds; 0: never. */
    fun storedAt(city: City): Long = file(city).lastModified()

    /** The weather now: the last answer for [ASK_EVERY_MS], then the site's. */
    fun refresh(city: City): Weather {
        val age = System.currentTimeMillis() - storedAt(city)
        if (age in 0 until ASK_EVERY_MS) stored(city)?.let { return it }
        val text = Net.get("https://www.meteo.gov.ua/ua/informer/${city.station}.js", MAX_BYTES).text()
        val weather = parse(text, System.currentTimeMillis())
            ?: throw IOException("the informer has no weather")
        Net.store(file(city), text)
        return weather
    }

    private fun file(city: City) = File(dir, "meteo-${city.station}.js")

    companion object {
        /** The informer's times are Kyiv's, whatever the TV's zone is. */
        val ZONE: ZoneId = ZoneId.of("Europe/Kiev")

        /** Often enough for the weather (owner decision 2026-12-22). */
        private const val ASK_EVERY_MS = 3L * 60 * 60 * 1000
        /** An older observation is not the weather now: two missed answers. */
        private const val MAX_AGE_MS = 3 * ASK_EVERY_MS
        private const val MAX_BYTES = 256 shl 10
        /** The TV's clock may be a little behind the site's. */
        private const val AHEAD_MS = 10L * 60 * 1000

        private val TIME = Regex("""<meteogovua-informer-header-dt title="(\d{1,2}):(\d{2})"""")
        private val SKY = Regex("""<meteogovua-informer-cw-i title="([^"]*)"""")
        private val DEGREES = Regex("""<meteogovua-informer-cw-t[^>]*>([^<]*)<""")
        private val HUMIDITY = Regex("""</meteogovua-informer-cw-p-d-vp>\s*(\d{1,3})""")
        private val DAY = Regex(
            """<meteogovua-informer-pr-d-dt>(\d{1,2})\.(\d{1,2})<.*?""" +
                """<meteogovua-informer-pr-d-icon title="([^"]*)".*?""" +
                """<meteogovua-informer-pr-d-t>([^<]*)<""",
            RegexOption.DOT_MATCHES_ALL,
        )

        /** The informer's text, as answered at [answeredAt]; null: no weather in it. */
        fun parse(text: String, answeredAt: Long): Weather? {
            val answered = Instant.ofEpochMilli(answeredAt).atZone(ZONE)
            val degrees = DEGREES.find(text)?.let { degrees(it.groupValues[1]) }
            val now = degrees?.let {
                val at = TIME.find(text)?.let { match ->
                    val (hour, minute) = match.destructured
                    try {
                        answered.toLocalDate()
                            .atTime(LocalTime.of(hour.toInt(), minute.toInt()))
                            .atZone(ZONE).toInstant().toEpochMilli()
                    } catch (e: DateTimeException) {
                        null
                    }
                } ?: answeredAt
                Weather.Now(
                    degrees = it,
                    humidity = HUMIDITY.find(text)?.groupValues?.get(1)?.toIntOrNull()?.takeIf { h -> h <= 100 },
                    sky = SKY.find(text)?.let { match -> plain(match.groupValues[1]) } ?: "",
                    // A time still to come is yesterday evening's.
                    at = if (at > answeredAt + AHEAD_MS) at - 24L * 60 * 60 * 1000 else at,
                )
            }
            val days = DAY.findAll(text).mapNotNull { match ->
                val (day, month, sky, warmth) = match.destructured
                val value = degrees(warmth)
                // A day without a forecast has a template's leftovers.
                if (value == null && plain(sky).isEmpty()) return@mapNotNull null
                val date = try {
                    LocalDate.of(answered.year, month.toInt(), day.toInt())
                } catch (e: DateTimeException) {
                    return@mapNotNull null
                }
                // The informer gives no year: a past date is next year's.
                val next = if (date.isBefore(answered.toLocalDate().minusDays(1))) date.plusYears(1) else date
                Weather.Day(next, value, plain(sky))
            }.toList()
            return if (now == null && days.isEmpty()) null else Weather(now, days)
        }

        /** [weather]'s observation, while it still is the weather now. */
        fun current(weather: Weather?, now: Long): Weather.Now? =
            weather?.now?.takeIf { now - it.at <= MAX_AGE_MS }

        /** "+8&deg;" as 8. */
        private fun degrees(text: String): Int? =
            plain(text).removeSuffix("°").trim().replace('−', '-').toIntOrNull()?.takeIf { it in -70..70 }

        private fun plain(text: String): String = text
            .replace("&deg;", "°").replace("&nbsp;", " ").replace("&quot;", "\"")
            .replace("&#39;", "'").replace("&#039;", "'").replace("&amp;", "&")
            .replace(Regex("""\s+"""), " ").trim()

        /**
         * The informer's words for the sky as a symbol; null for words that
         * are not known.
         */
        fun symbol(sky: String, dark: Boolean): String? {
            val words = sky.lowercase(Locale.ROOT)
            fun has(vararg parts: String) = parts.any { it in words }
            val rain = has("дощ", "мряка", "злив")
            val snow = has("сніг", "снігопад", "хуртовин", "заметіл", "завірюх", "крупа")
            val clearing = has("проясн", "мінлив", "малохмарн", "невелика хмарн")
            return when {
                has("гроз") -> "⛈️"
                has("град") || (rain && snow) || has("мокрий сніг", "мокрого снігу") -> "🌨️"
                snow -> "❄️"
                rain -> if (clearing && !dark) "🌦️" else "🌧️"
                has("туман", "серпан", "імла", "димка") -> "🌫️"
                clearing -> if (dark) "☁️" else "⛅"
                has("безхмарн", "ясно") -> if (dark) "🌙" else "☀️"
                has("хмарн") -> "☁️"
                else -> null
            }
        }

        /** Whether the sun is down in [city] at [now], to some minutes. */
        fun dark(city: City, now: Long): Boolean {
            val time = Instant.ofEpochMilli(now).atZone(ZoneId.of("UTC"))
            val tilt = Math.toRadians(-23.44) * cos(2 * Math.PI * (time.dayOfYear + 10) / 365.0)
            val hours = time.hour + time.minute / 60.0 + city.longitude / 15 - 12
            val latitude = Math.toRadians(city.latitude)
            val height = asin(
                sin(latitude) * sin(tilt) + cos(latitude) * cos(tilt) * cos(Math.toRadians(hours * 15)),
            )
            // The sun's edge, seen through the air.
            return Math.toDegrees(height) < -0.8
        }
    }
}

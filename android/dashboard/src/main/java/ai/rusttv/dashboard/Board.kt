package ai.rusttv.dashboard

import ai.rusttv.shared.Alarm
import ai.rusttv.shared.Meteo
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * The board's texts (DASHBOARD.md § 1): [BoardView] only draws them. They
 * are in Ukrainian, as the weather's own words are.
 */
class Board(
    val date: String,
    val weekday: String,
    val temperature: String,
    /** The change since yesterday; null: [outside] stands alone. */
    val temperatureTrend: Trend?,
    val outside: String,
    val tomorrow: String,
    val alert: Alert,
    val alertText: String,
    val air: Air,
    /** The power; null: the [forecast] in its place. */
    val power: Power?,
    val forecast: List<Day>,
    val year: Year,
    /** The board has triangles to explain. */
    val trends: Boolean,
    val updated: String,
    val problem: String?,
) {
    /** [direction]: 1 up, -1 down, 0 no change. */
    class Trend(val direction: Int, val text: String)

    enum class Alert { NONE, YELLOW, RED, UNKNOWN }

    enum class Tone { PLAIN, GOOD, WARN, BAD }

    class Air(
        val humidity: String,
        val humidityTrend: Trend?,
        /** The air quality index; null: the [sky] in its place. */
        val quality: String?,
        val qualityNote: String,
        val qualityTone: Tone,
        val qualityTrend: Trend?,
        val sky: String,
    )

    class Power(
        val status: String,
        val tone: Tone,
        val detail: String,
        /** The outage queue: it belongs to the schedule, so it stands over [event]. */
        val queue: String,
        val event: String,
        val eventTime: String,
        val voltage: String,
    )

    class Day(val name: String, val sky: String, val temperature: String)

    class Year(
        val number: Int,
        /** From 0 to 1. */
        val progress: Float,
        val percent: String,
        val passed: String,
        val daysPassed: String,
        val left: String,
        val daysLeft: String,
    )

    companion object {
        private val UK = Locale("uk", "UA")
        private const val NONE = "—"
        private const val NOT_KNOWN = "н/д"
        /** The kept values, until their source answers: up to a day old. */
        private const val KEPT_MS = 24L * 60 * 60 * 1000
        /** An older kept alarm says nothing about now. */
        private const val ALARM_FRESH_MS = 3L * 60 * 1000

        /**
         * The board at [now]. A source that was not [weatherAsked],
         * [alarmAsked] or [homeAsked] yet has its kept values on the board.
         */
        fun of(
            kept: Kept,
            now: Long,
            weatherAsked: Boolean,
            alarmAsked: Boolean,
            homeAsked: Boolean,
            problem: String?,
        ): Board {
            val time = Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault())
            val today = Instant.ofEpochMilli(now).atZone(Meteo.ZONE).toLocalDate()
            val home = kept.home?.takeIf { now - it.at <= if (homeAsked) Home.FRESH_MS else KEPT_MS }
            val observed = Meteo.current(kept.weather, now)
                ?: kept.weather?.now?.takeIf { !weatherAsked && now - it.at <= KEPT_MS }

            val temperature = home?.temperature
            val temperatureTrend = temperature?.change?.let { trend(tenths(it), "°", " за добу") }
            val humidity = home?.humidity
            val humidityTrend = humidity?.change?.let { trend(it.roundToInt().toDouble(), "", "") }
            val quality = home?.airQuality
            val qualityTrend = quality?.change?.let { cleaner(it.roundToInt()) }
            val (alert, alertText) = alert(kept, now, alarmAsked)
            return Board(
                date = time.format(DateTimeFormatter.ofPattern("d MMMM", UK)),
                weekday = time.format(DateTimeFormatter.ofPattern("EEEE", UK)),
                temperature = temperature?.let { degrees(it.value) } ?: observed?.let { degrees(it.degrees) } ?: NONE,
                temperatureTrend = temperatureTrend,
                outside = when {
                    temperatureTrend != null -> "надворі ·"
                    temperature == null && observed == null -> "надворі: н/д"
                    observed != null && observed.sky.isNotEmpty() -> "надворі · ${observed.sky.lowercase(UK)}"
                    else -> "надворі"
                },
                tomorrow = kept.weather?.days?.find { it.date == today.plusDays(1) }?.let { day ->
                    val warmth = day.degrees?.let { " " + degrees(it) }.orEmpty()
                    "завтра$warmth" + if (day.sky.isEmpty()) "" else " · ${day.sky}"
                }.orEmpty(),
                alert = alert,
                alertText = alertText,
                air = Air(
                    humidity = (humidity?.value?.roundToInt() ?: observed?.humidity)?.let { "$it %" } ?: NOT_KNOWN,
                    humidityTrend = humidityTrend,
                    quality = quality?.let { it.value.roundToInt().toString() },
                    qualityNote = quality?.let { quality(it.value.roundToInt()) }.orEmpty(),
                    qualityTone = when (quality?.value?.roundToInt() ?: -1) {
                        -1 -> Tone.PLAIN
                        in 0..50 -> Tone.GOOD
                        in 51..100 -> Tone.WARN
                        else -> Tone.BAD
                    },
                    qualityTrend = qualityTrend,
                    sky = observed?.sky?.ifEmpty { null } ?: NOT_KNOWN,
                ),
                power = if (kept.power) power(home?.queue?.let { "черга $it" } ?: kept.queue, home, time) else null,
                forecast = kept.weather?.days.orEmpty().filter { !it.date.isBefore(today) }.take(3).map { day ->
                    Day(dayName(day.date, today), day.sky, day.degrees?.let(::degrees) ?: NONE)
                },
                year = year(time),
                trends = listOfNotNull(temperatureTrend, humidityTrend, qualityTrend).isNotEmpty(),
                updated = when {
                    kept.updatedAt == 0L -> if (problem == null) "оновлюю…" else ""
                    else -> "оновлено " + moment(kept.updatedAt, time)
                },
                problem = problem,
            )
        }

        private fun alert(kept: Kept, now: Long, asked: Boolean): Pair<Alert, String> {
            if (!kept.alarmSet) return Alert.UNKNOWN to "Тривогу не налаштовано · сторінка RustTV → Тривога"
            val alarm = kept.alarm?.takeIf { now - it.at <= ALARM_FRESH_MS }
                ?: return Alert.UNKNOWN to if (asked) "Немає даних про тривогу" else "Перевіряю тривогу…"
            val at = Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault())
            val since = alarm.since?.let { " · з ${moment(it, at)}" }.orEmpty()
            return when (alarm.level) {
                Alarm.Level.NONE -> Alert.NONE to "Тривоги немає"
                Alarm.Level.YELLOW -> Alert.YELLOW to "Жовта тривога$since"
                Alarm.Level.RED -> Alert.RED to "Червона тривога$since"
            }
        }

        /** "18:05", or "21.12 18:05" for another day. */
        private fun moment(at: Long, now: ZonedDateTime): String {
            val time = Instant.ofEpochMilli(at).atZone(now.zone)
            return time.format(DateTimeFormatter.ofPattern(if (sameDay(time, now)) "HH:mm" else "dd.MM HH:mm"))
        }

        private fun sameDay(one: ZonedDateTime, other: ZonedDateTime) = one.toLocalDate() == other.toLocalDate()

        private fun tenths(value: Double): Double = Math.round(value * 10) / 10.0

        private fun degrees(value: Double): String {
            val rounded = tenths(value)
            return sign(rounded) + String.format(UK, "%.1f", abs(rounded)) + "°"
        }

        private fun degrees(value: Int): String = sign(value.toDouble()) + abs(value) + "°"

        private fun sign(value: Double) = if (value > 0) "+" else if (value < 0) "−" else ""

        private fun trend(change: Double, unit: String, span: String): Trend {
            if (change == 0.0) return Trend(0, "без змін$span")
            val size = abs(change)
            val text = if (unit.isEmpty()) size.roundToInt().toString() else String.format(UK, "%.1f", size)
            return Trend(if (change > 0) 1 else -1, "$text$unit$span")
        }

        /** Less of the index is cleaner air. */
        private fun cleaner(change: Int): Trend = when {
            change < 0 -> Trend(-1, "${-change} · чистіше")
            change > 0 -> Trend(1, "$change · брудніше")
            else -> Trend(0, "без змін")
        }

        private fun quality(index: Int): String = when {
            index <= 50 -> "чисте"
            index <= 100 -> "прийнятне"
            index <= 150 -> "погане"
            index <= 200 -> "нездорове"
            index <= 300 -> "дуже нездорове"
            else -> "небезпечне"
        }

        private fun dayName(date: LocalDate, today: LocalDate): String = when (ChronoUnit.DAYS.between(today, date)) {
            0L -> "сьогодні"
            1L -> "завтра"
            else -> date.format(DateTimeFormatter.ofPattern("EEEE", UK))
        }

        /**
         * The power: the UPS or its voltage tells whether the home has it,
         * the grid's sensor whether it is the grid's, and the schedule the
         * next change. The card's title is "Світло", so the status doesn't
         * say it again.
         */
        private fun power(queue: String, home: Home.Values?, now: ZonedDateTime): Power {
            // A change that has passed by now says nothing.
            fun ahead(at: Long?) = at?.let { Instant.ofEpochMilli(it).atZone(now.zone) }?.takeIf { it > now }
            val off = ahead(home?.nextOff)
            val on = ahead(home?.nextOn)
            val bySchedule = when {
                off != null && on != null -> off < on
                off != null -> true
                on != null -> false
                else -> null
            }
            val (status, detail, tone) = when {
                home?.powered == false -> Triple("немає", "працює ДБЖ", Tone.BAD)
                home?.grid == true -> Triple("від мережі", "", Tone.GOOD)
                home?.grid == false && home.powered == true -> Triple("від генератора", "", Tone.WARN)
                home?.grid == false -> Triple("немає", "від мережі", Tone.BAD)
                home?.powered == true -> Triple("є", "", Tone.GOOD)
                bySchedule == true -> Triple("є", "за графіком", Tone.GOOD)
                bySchedule == false -> Triple("немає", "за графіком", Tone.BAD)
                else -> Triple(NOT_KNOWN, "", Tone.PLAIN)
            }
            val lit = when (tone) {
                Tone.GOOD -> true
                Tone.WARN, Tone.BAD -> false
                Tone.PLAIN -> null
            }
            val hour = DateTimeFormatter.ofPattern("HH:mm")
            fun outage() = if (on != null && on > off) "${off?.format(hour)}–${on.format(hour)}" else "о ${off?.format(hour)}"
            val (event, eventTime) = when {
                lit == true && off != null -> "Вимкнення ${day(off, now)}" to outage()
                // An outage by the schedule now, but the power is on.
                lit == true && on != null -> "Вимкнення за графіком" to until(on, now)
                lit == false && on != null -> "Увімкнення ${day(on, now)}" to "о ${on.format(hour)}"
                // No power, but the schedule has no outage now.
                lit == false && off != null -> "За графіком світло є" to until(off, now)
                home?.emergency == true -> "Графік" to "аварійні відключення"
                else -> "Графік" to when (home?.schedule) {
                    true -> "без вимкнень"
                    false -> "немає"
                    null -> NOT_KNOWN
                }
            }
            return Power(
                status = status,
                tone = tone,
                detail = detail,
                queue = queue,
                event = event,
                eventTime = eventTime,
                voltage = home?.voltage?.let { "${it.roundToInt()} В" } ?: NOT_KNOWN,
            )
        }

        private fun day(time: ZonedDateTime, now: ZonedDateTime): String =
            when (ChronoUnit.DAYS.between(now.toLocalDate(), time.toLocalDate())) {
                0L -> "сьогодні"
                1L -> "завтра"
                else -> time.format(DateTimeFormatter.ofPattern("dd.MM"))
            }

        /** "до 18:30", "до завтра 06:00" or "до 14.11 06:00". */
        private fun until(time: ZonedDateTime, now: ZonedDateTime): String {
            val hour = time.format(DateTimeFormatter.ofPattern("HH:mm"))
            return if (sameDay(time, now)) "до $hour" else "до ${day(time, now)} $hour"
        }

        private fun year(now: ZonedDateTime): Year {
            val passed = now.dayOfYear
            val left = now.toLocalDate().lengthOfYear() - passed
            val progress = passed / now.toLocalDate().lengthOfYear().toFloat()
            return Year(
                number = now.year,
                progress = progress,
                percent = "${(progress * 100).toInt()} %",
                passed = form(passed, "Минув", "Минули", "Минуло"),
                daysPassed = "$passed ${form(passed, "день", "дні", "днів")}",
                left = form(left, "Залишився", "Залишились", "Залишилось"),
                daysLeft = "$left ${form(left, "день", "дні", "днів")}",
            )
        }

        /** The word's form for [number]: 1 день, 2 дні, 5 днів. */
        private fun form(number: Int, one: String, few: String, many: String): String = when {
            number % 100 in 11..14 -> many
            number % 10 == 1 -> one
            number % 10 in 2..4 -> few
            else -> many
        }
    }
}

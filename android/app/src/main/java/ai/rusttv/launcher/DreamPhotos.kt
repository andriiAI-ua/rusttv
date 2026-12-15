// Android 8 (API 26), the lowest version this app supports, has the fixed
// ExifInterface. The AndroidX copy adds nothing.
@file:android.annotation.SuppressLint("ExifInterface")

package ai.rusttv.launcher

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.Locale
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * The photo screensaver's settings (SCREENSAVER.md § 3), from
 * `screensaver.json` in the app's files. The launcher writes that file;
 * without it, or with a file that does not parse, [DEFAULT] applies.
 */
internal data class DreamConfig(
    /** How long each photo stays, in milliseconds. */
    val intervalMs: Long,
    /** Slow pan and zoom on each photo; otherwise a fade only. */
    val panZoom: Boolean,
    /** Photos from the Chromecast Ambient list. */
    val ambient: Boolean,
    /** Photo lists on the home network, as http(s) URLs. */
    val lists: List<String>,
    val clock: Boolean,
    val date: Boolean,
    /** The weather from Home Assistant; null when not set up. */
    val weather: WeatherConfig?,
) {
    companion object {
        const val FILE = "screensaver.json"
        private const val MIN_INTERVAL_S = 5
        private const val MAX_INTERVAL_S = 600
        private const val MAX_LISTS = 8
        private const val MAX_FILE_BYTES = 64L shl 10
        private val ENTITY = Regex("""^[a-z_]+\.[a-z0-9_]+$""")

        val DEFAULT = DreamConfig(
            intervalMs = 20_000,
            panZoom = false,
            ambient = true,
            lists = emptyList(),
            clock = true,
            date = true,
            weather = null,
        )

        /** Reads the file in [dir]; [DEFAULT] when it is missing or bad. */
        fun load(dir: File): DreamConfig {
            val file = File(dir, FILE)
            if (!file.isFile || file.length() > MAX_FILE_BYTES) return DEFAULT
            return try {
                parse(JSONObject(file.readText()))
            } catch (e: JSONException) {
                DEFAULT
            } catch (e: IOException) {
                DEFAULT
            }
        }

        private fun parse(json: JSONObject): DreamConfig {
            val seconds = json.optInt("interval_s", 20).coerceIn(MIN_INTERVAL_S, MAX_INTERVAL_S)
            val lists = mutableListOf<String>()
            val array = json.optJSONArray("lists") ?: JSONArray()
            for (i in 0 until minOf(array.length(), MAX_LISTS)) {
                array.optString(i).takeIf(::isWebUrl)?.let(lists::add)
            }
            return DreamConfig(
                intervalMs = seconds * 1000L,
                panZoom = json.optString("animation") == "pan_zoom",
                ambient = json.optBoolean("ambient", true),
                lists = lists,
                clock = json.optBoolean("clock", true),
                date = json.optBoolean("date", true),
                weather = json.optJSONObject("weather")?.let(::parseWeather),
            )
        }

        /** Null unless the URL, the token and the entity ids are all valid. */
        private fun parseWeather(json: JSONObject): WeatherConfig? {
            val url = json.optString("url").trimEnd('/')
            val token = json.optString("token")
            val weather = json.optString("weather")
            // An entity id goes into the request path, so only its own form passes.
            val temperature = json.optString("temperature").takeIf { it.isNotEmpty() }
            if (!isWebUrl(url) || token.isEmpty() || token.any { it.isWhitespace() }) return null
            if (!ENTITY.matches(weather)) return null
            if (temperature != null && !ENTITY.matches(temperature)) return null
            return WeatherConfig(url, token, weather, temperature)
        }

        fun isWebUrl(text: String): Boolean =
            text.startsWith("https://") || text.startsWith("http://")
    }
}

/** Home Assistant's address, a long-lived token and the entities to show. */
internal data class WeatherConfig(
    val url: String,
    val token: String,
    /** A `weather.*` entity: the sky and, without [temperature], the temperature. */
    val weather: String,
    /** A temperature sensor to show instead of the weather entity's temperature. */
    val temperature: String?,
)

/**
 * Network and decoding for the photo screensaver. Call only on a
 * background thread: every function here can block for seconds.
 */
internal object DreamPhotos {
    /** A list of Chromecast Ambient photos, kept by a third party on GitHub. */
    const val AMBIENT_LIST =
        "https://raw.githubusercontent.com/guss77/chromecast-ambient-scapper/refs/heads/main/chromecast.json"
    private const val AMBIENT_CACHE = "ambient.json"
    private const val AMBIENT_MAX_AGE_MS = 7L * 24 * 60 * 60 * 1000
    private const val CONNECT_TIMEOUT_MS = 10_000
    private const val READ_TIMEOUT_MS = 20_000
    private const val MAX_LIST_BYTES = 8 shl 20
    private const val MAX_PHOTO_BYTES = 24 shl 20
    private const val MAX_STATE_BYTES = 64 shl 10

    /** The file types that a folder list gives as photos (SCREENSAVER.md § 5). */
    private val PHOTO_TYPES = setOf("jpg", "jpeg", "png", "webp", "heic", "heif")

    /**
     * The Ambient photos' URLs. The list is cached in [cacheDir] for a week;
     * when GitHub does not answer, an older copy is used.
     */
    fun ambientPhotos(cacheDir: File): List<String> {
        val cache = File(cacheDir, AMBIENT_CACHE)
        val age = System.currentTimeMillis() - cache.lastModified()
        val text = if (cache.isFile && age in 0 until AMBIENT_MAX_AGE_MS) {
            cache.readText()
        } else {
            try {
                String(fetch(AMBIENT_LIST, MAX_LIST_BYTES, null), Charsets.UTF_8).also {
                    cache.writeText(it)
                }
            } catch (e: IOException) {
                if (cache.isFile) cache.readText() else throw e
            }
        }
        // Only Google's photo hosts: the list cannot send the TV elsewhere.
        return photoUrls(text, AMBIENT_LIST).filter { url ->
            val host = try {
                URL(url).host
            } catch (e: IOException) {
                ""
            }
            url.startsWith("https://") && host.endsWith(".googleusercontent.com")
        }
    }

    /**
     * The photos of a list on the home network (SCREENSAVER.md § 5). Relative
     * URLs count from the address after redirects: nginx sends a folder
     * address without the last `/` to the address with it.
     */
    fun listPhotos(url: String): List<String> {
        val list = download(url, MAX_LIST_BYTES, null)
        return photoUrls(String(list.bytes, Charsets.UTF_8), list.url.toString())
    }

    /**
     * The http(s) URLs in a JSON array of strings, of objects with a `url`,
     * or of files from nginx's `autoindex_format json`; a relative URL
     * counts from [base].
     */
    fun photoUrls(text: String, base: String): List<String> {
        val array = try {
            JSONArray(text)
        } catch (e: JSONException) {
            throw IOException("the photo list is not a JSON array")
        }
        val baseUrl = URL(base)
        val urls = ArrayList<String>(array.length())
        for (i in 0 until array.length()) {
            val entry = array.optJSONObject(i)
            val item = when {
                entry == null -> array.optString(i)
                entry.has("url") -> entry.optString("url")
                // nginx gives a folder as {"name", "type", ...}; a subfolder is not a photo.
                entry.optString("type") == "file" -> photoFile(entry.optString("name"))
                else -> ""
            }
            if (item.isEmpty()) continue
            val url = try {
                URL(baseUrl, item).toString()
            } catch (e: IOException) {
                continue
            }
            if (DreamConfig.isWebUrl(url)) urls.add(url)
        }
        return urls
    }

    /**
     * A file name from an nginx folder list as a relative URL: one encoded
     * path part. Empty when the name has no photo type.
     */
    private fun photoFile(name: String): String {
        if (name.isEmpty() || '/' in name) return ""
        val type = name.substringAfterLast('.', "").lowercase(Locale.ROOT)
        if (type !in PHOTO_TYPES) return ""
        // URLEncoder encodes for a form: a space becomes "+", a path needs "%20".
        return URLEncoder.encode(name, "UTF-8").replace("+", "%20")
    }

    /** Downloads and decodes a photo to about [width] x [height]; null if it is not an image. */
    fun photo(url: String, width: Int, height: Int): Bitmap? {
        val bytes = fetch(url, MAX_PHOTO_BYTES, null)
        val degrees = rotation(bytes)
        val (wide, high) = if (degrees == 90 || degrees == 270) height to width else width to height
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (bounds.outWidth / (sample * 2) >= wide && bounds.outHeight / (sample * 2) >= high) {
            sample *= 2
        }
        val options = BitmapFactory.Options().apply { inSampleSize = sample }
        val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: return null
        if (degrees == 0) return bitmap
        val matrix = Matrix().apply { postRotate(degrees.toFloat()) }
        return Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, matrix, true)
    }

    /** The clockwise rotation the photo's EXIF data asks for: 0, 90, 180 or 270. */
    private fun rotation(bytes: ByteArray): Int {
        val orientation = try {
            ExifInterface(ByteArrayInputStream(bytes))
                .getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
        } catch (e: IOException) {
            ExifInterface.ORIENTATION_NORMAL
        }
        return when (orientation) {
            ExifInterface.ORIENTATION_ROTATE_90 -> 90
            ExifInterface.ORIENTATION_ROTATE_180 -> 180
            ExifInterface.ORIENTATION_ROTATE_270 -> 270
            else -> 0
        }
    }

    /**
     * The sky and the temperature from Home Assistant, e.g. "☁ 3°"; null
     * when Home Assistant gives no temperature.
     */
    fun weather(config: WeatherConfig): String? {
        val weather = state(config, config.weather)
        val attributes = weather.optJSONObject("attributes") ?: JSONObject()
        val degrees = if (config.temperature != null) {
            state(config, config.temperature).optString("state").toDoubleOrNull()
        } else {
            attributes.optDouble("temperature").takeIf { !it.isNaN() }
        } ?: return null
        val icon = SKY[weather.optString("state")]
        val text = "${Math.round(degrees)}°"
        return if (icon != null) "$icon $text" else text
    }

    /** One entity's state from `GET /api/states/<entity>`. */
    private fun state(config: WeatherConfig, entity: String): JSONObject {
        val bytes = fetch("${config.url}/api/states/$entity", MAX_STATE_BYTES, config.token)
        return try {
            JSONObject(String(bytes, Charsets.UTF_8))
        } catch (e: JSONException) {
            throw IOException("Home Assistant did not answer with JSON")
        }
    }

    /** Home Assistant's weather conditions as symbols. */
    private val SKY = mapOf(
        "clear-night" to "🌙",
        "cloudy" to "☁️",
        "exceptional" to "⚠️",
        "fog" to "🌫️",
        "hail" to "🌨️",
        "lightning" to "🌩️",
        "lightning-rainy" to "⛈️",
        "partlycloudy" to "⛅",
        "pouring" to "🌧️",
        "rainy" to "🌦️",
        "snowy" to "❄️",
        "snowy-rainy" to "🌨️",
        "sunny" to "☀️",
        "windy" to "💨",
        "windy-variant" to "💨",
    )

    /** The body of an answer and the address it came from after redirects. */
    private class Download(val bytes: ByteArray, val url: URL)

    /** The body of [download]. */
    private fun fetch(url: String, max: Int, token: String?): ByteArray =
        download(url, max, token).bytes

    /**
     * GETs [url] and returns at most [max] bytes; an IOException for any
     * other answer than 2xx, or more bytes. With [token], sends it as a
     * bearer token (Home Assistant only).
     */
    private fun download(url: String, max: Int, token: String?): Download {
        val connection = URL(url).openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = CONNECT_TIMEOUT_MS
            connection.readTimeout = READ_TIMEOUT_MS
            // A token never follows a redirect to another address.
            connection.instanceFollowRedirects = token == null
            if (token != null) {
                connection.setRequestProperty("Authorization", "Bearer $token")
                connection.setRequestProperty("Accept", "application/json")
            }
            val code = connection.responseCode
            if (code !in 200..299) throw IOException("HTTP $code from ${connection.url.host}")
            if (connection.contentLengthLong > max) throw IOException("more than $max bytes")
            val bytes = connection.inputStream.use { input ->
                val out = ByteArrayOutputStream()
                val buffer = ByteArray(64 shl 10)
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    out.write(buffer, 0, read)
                    if (out.size() > max) throw IOException("more than $max bytes")
                }
                out.toByteArray()
            }
            // After the body, connection.url is the address after redirects.
            return Download(bytes, connection.url)
        } finally {
            connection.disconnect()
        }
    }
}

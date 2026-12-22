package ai.rusttv.shared

import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/**
 * HTTP for the launcher's screensaver and the dashboard app. Call only on a
 * background thread: a request can block for seconds.
 */
object Net {
    private const val CONNECT_TIMEOUT_MS = 10_000
    private const val READ_TIMEOUT_MS = 20_000

    /** The body of an answer and the address it came from after redirects. */
    class Answer(val bytes: ByteArray, val url: URL) {
        fun text() = String(bytes, Charsets.UTF_8)
    }

    /** A secret that a request carries, in the header [name]. */
    class Secret(val name: String, val value: String) {
        companion object {
            /** Home Assistant's long-lived token. */
            fun bearer(token: String) = Secret("Authorization", "Bearer $token")
        }
    }

    /** The server answered with [code] instead of 2xx. */
    class Refused(val code: Int, host: String) : IOException("HTTP $code from $host")

    /**
     * GETs [url] and returns at most [max] bytes; [Refused] for any other
     * answer than 2xx, an IOException for more bytes or no answer.
     */
    fun get(url: String, max: Int, secret: Secret? = null): Answer {
        val connection = URL(url).openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = CONNECT_TIMEOUT_MS
            connection.readTimeout = READ_TIMEOUT_MS
            // A secret never follows a redirect to another address.
            connection.instanceFollowRedirects = secret == null
            if (secret != null) {
                connection.setRequestProperty(secret.name, secret.value)
                connection.setRequestProperty("Accept", "application/json")
            }
            val code = connection.responseCode
            if (code !in 200..299) throw Refused(code, connection.url.host)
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
            return Answer(bytes, connection.url)
        } finally {
            connection.disconnect()
        }
    }

    /** Replaces [file] in one step: a reader never gets half of it. */
    fun store(file: File, text: String) {
        val temporary = File(file.path + ".tmp")
        temporary.writeText(text)
        if (!temporary.renameTo(file)) throw IOException("cannot replace ${file.name}")
    }
}

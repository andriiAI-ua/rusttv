package ai.rusttv.launcher

import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.net.URL
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.cert.CertificateFactory
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLException
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.TrustManagerFactory

/**
 * Asks the settings service on the NAS (NAS_PAGE.md § 2). Its certificate comes
 * from the home network's own authority, which Android doesn't know: this
 * connection trusts that authority and no other.
 */
internal object NasLink {
    private const val CONNECT_TIMEOUT_MS = 5_000
    private const val READ_TIMEOUT_MS = 15_000
    private const val MAX_ANSWER = 1 shl 20

    /** POSTs [body] on a thread of its own, then tells the launcher the answer. */
    fun ask(url: String, token: String, ca: String, body: String) {
        Thread({
            val result = try {
                post(url, token, ca, body)
            } catch (e: SSLException) {
                "tls\n${e.message}"
            } catch (e: GeneralSecurityException) {
                "tls\n${e.message}"
            } catch (e: IOException) {
                "connect\n${e.message}"
            } catch (e: RuntimeException) {
                "connect\n$e"
            }
            try {
                nativeAnswered(result)
            } catch (_: UnsatisfiedLinkError) {
                // The launcher ended while the NAS was asked.
            }
        }, "nas").start()
    }

    /** The status and, on the lines after it, the body. */
    private fun post(url: String, token: String, ca: String, body: String): String {
        val connection = URL(url).openConnection() as HttpsURLConnection
        try {
            connection.sslSocketFactory = trusting(ca)
            connection.connectTimeout = CONNECT_TIMEOUT_MS
            connection.readTimeout = READ_TIMEOUT_MS
            // The token never follows a redirect to another address.
            connection.instanceFollowRedirects = false
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.setRequestProperty("Authorization", "Bearer $token")
            connection.setRequestProperty("Content-Type", "application/json")
            val bytes = body.toByteArray()
            connection.setFixedLengthStreamingMode(bytes.size)
            connection.outputStream.use { it.write(bytes) }
            val code = connection.responseCode
            val answer = if (code == HttpsURLConnection.HTTP_OK) read(connection.inputStream) else ""
            return "$code\n$answer"
        } finally {
            connection.disconnect()
        }
    }

    private fun read(input: InputStream): String {
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(16 shl 10)
        input.use {
            while (true) {
                val read = it.read(buffer)
                if (read < 0) break
                out.write(buffer, 0, read)
                if (out.size() > MAX_ANSWER) throw IOException("the answer is too long")
            }
        }
        return out.toString("UTF-8")
    }

    /** TLS that trusts only the authority [ca] (PEM). The server's name is checked as always. */
    private fun trusting(ca: String): SSLSocketFactory {
        val authority = CertificateFactory.getInstance("X.509").generateCertificate(ca.byteInputStream())
        val store = KeyStore.getInstance(KeyStore.getDefaultType()).apply {
            load(null, null)
            setCertificateEntry("home", authority)
        }
        val trust = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
            .apply { init(store) }
        return SSLContext.getInstance("TLS").apply { init(null, trust.trustManagers, null) }.socketFactory
    }

    /** Tells the launcher the status and the body, or "tls" or "connect" and what went wrong. */
    @JvmStatic
    external fun nativeAnswered(result: String)
}

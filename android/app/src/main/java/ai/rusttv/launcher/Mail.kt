package ai.rusttv.launcher

import android.util.Base64
import java.io.BufferedInputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.Socket
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLException
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

/**
 * Sends a letter of the launcher (PROFILES.md § 2c) through the owner's mail
 * server, always over TLS with a certificate that Android trusts. The letter
 * comes ready from ask.rs.
 */
internal object Mail {
    /** TLS from the start on this port; STARTTLS on any other. */
    private const val TLS_PORT = 465
    private const val CONNECT_TIMEOUT_MS = 10_000
    private const val READ_TIMEOUT_MS = 20_000

    /** Who sends, to whom, through which server. */
    class Way(
        val server: String,
        val port: Int,
        val user: String,
        val password: String,
        val from: String,
        val to: String,
    )

    /** Sends [message] on a thread of its own, then tells the launcher how it ended. */
    fun send(way: Way, message: String) {
        Thread({
            val result = try {
                deliver(way, message)
                ""
            } catch (e: Smtp.Refused) {
                "${e.code}\n${e.message}"
            } catch (e: SSLException) {
                "tls\n${e.message}"
            } catch (e: IOException) {
                "connect\n${e.message}"
            } catch (e: RuntimeException) {
                "connect\n$e"
            }
            try {
                nativeSent(result)
            } catch (_: UnsatisfiedLinkError) {
                // The launcher ended while the letter was on its way.
            }
        }, "mail").start()
    }

    private fun deliver(way: Way, message: String) {
        val plain = Socket()
        try {
            plain.connect(InetSocketAddress(way.server, way.port), CONNECT_TIMEOUT_MS)
            plain.soTimeout = READ_TIMEOUT_MS
            val name = "[${plain.localAddress.hostAddress.orEmpty().substringBefore('%')}]"
            if (way.port == TLS_PORT) {
                val secure = secured(plain, way)
                val smtp = Smtp(secure.inputStream, secure.outputStream, name)
                smtp.greeting()
                letter(smtp, way, message)
            } else {
                val open = Smtp(plain.getInputStream(), plain.getOutputStream(), name)
                open.greeting()
                open.startTls()
                val secure = secured(plain, way)
                letter(Smtp(secure.inputStream, secure.outputStream, name), way, message)
            }
        } finally {
            plain.close()
        }
    }

    private fun letter(smtp: Smtp, way: Way, message: String) {
        smtp.signIn(way.user, way.password) { Base64.encodeToString(it, Base64.NO_WRAP) }
        smtp.send(way.from, way.to, message)
        smtp.quit()
    }

    /** TLS over [plain]. An SSLSocket doesn't check the server's name by itself. */
    private fun secured(plain: Socket, way: Way): SSLSocket {
        val factory = SSLSocketFactory.getDefault() as SSLSocketFactory
        val socket = factory.createSocket(plain, way.server, way.port, true) as SSLSocket
        socket.startHandshake()
        if (!HttpsURLConnection.getDefaultHostnameVerifier().verify(way.server, socket.session)) {
            throw SSLException("the certificate is not for ${way.server}")
        }
        return socket
    }

    /** Tells the launcher how the letter ended: "" or "<code>\n<the server's words>". */
    @JvmStatic
    external fun nativeSent(result: String)
}

/** The talk with a mail server (RFC 5321), as [name]. */
internal class Smtp(input: InputStream, private val output: OutputStream, private val name: String) {
    /** The server said no: [code] is "login", "refused" or "tls". */
    class Refused(val code: String, words: String) : IOException(words)

    private val input = BufferedInputStream(input)

    /** The server speaks first. */
    fun greeting() {
        expect(220, "refused")
    }

    /** Goes on to TLS: the next talk is over a new [Smtp]. */
    fun startTls() {
        if ("STARTTLS" !in hello()) throw Refused("tls", "the server has no STARTTLS")
        say("STARTTLS")
        expect(220, "tls")
        // Nothing may come before TLS: somebody on the way could add it.
        if (input.available() > 0) throw Refused("tls", "words before TLS")
    }

    fun signIn(user: String, password: String, base64: (ByteArray) -> String) {
        val ways = hello().filter { it.startsWith("AUTH ") }.flatMap { it.split(' ').drop(1) }
        when {
            "PLAIN" in ways -> say("AUTH PLAIN " + base64("\u0000$user\u0000$password".toByteArray()))
            "LOGIN" in ways -> {
                say("AUTH LOGIN")
                expect(334, "login")
                say(base64(user.toByteArray()))
                expect(334, "login")
                say(base64(password.toByteArray()))
            }
            else -> throw Refused("login", "the server has neither PLAIN nor LOGIN")
        }
        expect(235, "login")
    }

    fun send(from: String, to: String, message: String) {
        say("MAIL FROM:<$from>")
        expect(250, "refused")
        say("RCPT TO:<$to>")
        expect(250, "refused")
        say("DATA")
        expect(354, "refused")
        // A line with only a dot ends the letter: a dot at a line's start is doubled.
        val lines = message.trimEnd('\r', '\n').split("\r\n")
        say(lines.joinToString("\r\n") { if (it.startsWith(".")) ".$it" else it } + "\r\n.")
        expect(250, "refused")
    }

    /** The letter is with the server already: its last words don't matter. */
    fun quit() {
        try {
            say("QUIT")
        } catch (_: IOException) {
        }
    }

    /** What the server can do, one word or line each, in capitals. */
    private fun hello(): List<String> {
        say("EHLO $name")
        return expect(250, "refused").drop(1).map { it.uppercase(java.util.Locale.ROOT) }
    }

    private fun say(line: String) {
        output.write((line + "\r\n").toByteArray())
        output.flush()
    }

    /** The lines of the server's answer with the code [wanted]; else [Refused] as [code]. */
    private fun expect(wanted: Int, code: String): List<String> {
        val lines = mutableListOf<String>()
        while (true) {
            val line = line()
            lines += line.drop(4)
            if (line.length < 4 || line[3] != '-') {
                if (line.take(3) != wanted.toString()) {
                    throw Refused(code, (line.take(3) + " " + lines.joinToString(" ")).take(MAX_WORDS))
                }
                return lines
            }
            if (lines.size > MAX_LINES) throw IOException("too many lines")
        }
    }

    private fun line(): String {
        val bytes = java.io.ByteArrayOutputStream()
        while (true) {
            val byte = input.read()
            if (byte < 0) throw IOException("the server hung up")
            if (byte == '\n'.code) break
            bytes.write(byte)
            if (bytes.size() > MAX_LINE) throw IOException("a line is too long")
        }
        return bytes.toString("UTF-8").trimEnd('\r')
    }

    private companion object {
        const val MAX_LINE = 4096
        const val MAX_LINES = 100
        const val MAX_WORDS = 300
    }
}

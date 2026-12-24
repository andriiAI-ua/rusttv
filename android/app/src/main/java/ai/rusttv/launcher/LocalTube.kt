package ai.rusttv.launcher

import android.content.Context
import android.content.pm.PackageManager
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Build
import android.os.Process
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.security.MessageDigest

/**
 * The exchange with LocalTube TV (LOCALTUBE_TV.md): the launcher keeps the
 * app's settings, because the settings page is the launcher's. The app reads
 * them and sends the list of its profiles. The files are those of
 * localtube.rs: change both together.
 */
object LocalTube {
    /** Where the app asks, and what tells it that something changed. */
    val ADDRESS: Uri = Uri.parse("content://ai.rusttv.launcher.settings/localtube")
    private const val PACKAGE = "lan.localtube.tv"

    /** The SHA-256 of the app's certificate: it has a key of its own. */
    private const val CERTIFICATE = "757ef5ccbde9ab2aa4f8e7eee1edfe0b677548a2c0cd8e0b93ce532d15e688b1"

    /** The app's call that brings its profiles. */
    const val REPORT = "localtube.profiles"
    private const val MAX_REPORT = 64 * 1024

    /** Whether the app of [uid] is LocalTube TV, signed with its own key or the launcher's. */
    fun isCaller(context: Context, uid: Int): Boolean {
        val packages = context.packageManager
        if (packages.getPackagesForUid(uid)?.contains(PACKAGE) != true) return false
        return packages.checkSignatures(uid, Process.myUid()) == PackageManager.SIGNATURE_MATCH ||
            hasCertificate(packages, uid)
    }

    private fun hasCertificate(packages: PackageManager, uid: Int): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val digest = CERTIFICATE.chunked(2) { it.toString().toInt(16).toByte() }.toByteArray()
            return packages.hasSigningCertificate(uid, digest, PackageManager.CERT_INPUT_SHA256)
        }
        @Suppress("DEPRECATION")
        val signatures = packages.getPackageInfo(PACKAGE, PackageManager.GET_SIGNATURES).signatures
        val certificate = signatures?.singleOrNull()?.toByteArray() ?: return false
        val digest = MessageDigest.getInstance("SHA-256").digest(certificate)
        return digest.joinToString("") { "%02x".format(it) } == CERTIFICATE
    }

    /** One row: the settings (null before the first ones) and whether the kids' session is in use. */
    fun settings(dir: File): Cursor {
        val text = File(dir, "localtube.json").takeIf { it.isFile }?.readText()
        val kids = isKids(dir)
        return MatrixCursor(arrayOf("settings", "kids")).apply { addRow(arrayOf<Any?>(text, if (kids) 1 else 0)) }
    }

    /** Whether the kids' session is in use. */
    fun isKids(dir: File): Boolean = File(dir, "localtube-kids").exists()

    /** Keeps the app's profiles for the page (`localtube-profiles.json`). */
    @Synchronized
    fun report(dir: File, text: String?) {
        require(text != null && text.length <= MAX_REPORT) { "no report, or a too long one" }
        try {
            JSONObject(text)
        } catch (e: JSONException) {
            throw IllegalArgumentException("not a report", e)
        }
        val file = File(dir, "localtube-profiles.json")
        val temporary = File(dir, "localtube-profiles.json.tmp")
        temporary.writeText(text)
        if (!temporary.renameTo(file)) throw IOException("keeping the report failed")
    }
}

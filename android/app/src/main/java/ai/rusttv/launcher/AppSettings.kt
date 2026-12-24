package ai.rusttv.launcher

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.res.Resources
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Build
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.security.MessageDigest

/**
 * The settings of other apps (APPS.md): an app brings a form in its APK, an
 * adult allows the app on the settings page, and the app reads its values
 * here. The files are those of app_settings.rs: change both together.
 */
object AppSettings {
    /** The path of an app's address before its package. */
    const val PATH = "/app/"

    /** The app's call that brings its lists and its status. */
    const val REPORT = "app.report"

    /** The manifest entry that names the form, a raw resource. */
    private const val FORM = "ai.rusttv.settings"
    private const val MAX_FORM = 32 * 1024
    private const val MAX_REPORT = 64 * 1024

    /** Where the app [name] asks, and what tells it that something changed. */
    fun address(name: String): Uri = Uri.parse("content://ai.rusttv.launcher.settings$PATH$name")

    /** The apps with a form and an entry on Home, as "package\nlabel\ncertificate". */
    fun list(context: Context): Array<String> {
        val packages = context.packageManager
        return listOf(Intent.CATEGORY_LEANBACK_LAUNCHER, Intent.CATEGORY_LAUNCHER)
            .flatMap { packages.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(it), 0) }
            .map { it.activityInfo.packageName }
            .distinct()
            .mapNotNull { name ->
                val app = info(packages, name)?.takeIf { formOf(it) != 0 } ?: return@mapNotNull null
                val certificate = certificate(packages, name) ?: return@mapNotNull null
                "$name\n${app.loadLabel(packages).toString().replace('\n', ' ')}\n$certificate"
            }
            .toTypedArray()
    }

    /** The form in the APK of the app [name]; null without one, or when it is too long. */
    fun form(context: Context, name: String): String? {
        val packages = context.packageManager
        val app = info(packages, name) ?: return null
        val form = formOf(app)
        if (form == 0) return null
        return try {
            packages.getResourcesForApplication(app).openRawResource(form).use { input ->
                // One byte more shows that the form is too long.
                val bytes = ByteArray(MAX_FORM + 1)
                var length = 0
                while (length < bytes.size) {
                    val count = input.read(bytes, length, bytes.size - length)
                    if (count < 0) break
                    length += count
                }
                if (length > MAX_FORM) null else String(bytes, 0, length, Charsets.UTF_8)
            }
        } catch (e: PackageManager.NameNotFoundException) {
            null
        } catch (e: Resources.NotFoundException) {
            null
        } catch (e: IOException) {
            null
        }
    }

    /**
     * One row for the app [name]: its settings, with the secrets (null
     * before the first ones), and whether the kids' session is in use.
     */
    fun settings(context: Context, name: String?): Cursor {
        val stored = stored(context, name)
        val settings = stored.optJSONObject("values") ?: JSONObject()
        stored.optJSONObject("secrets")?.let { secrets ->
            for (key in secrets.keys()) settings.put(key, secrets.get(key))
        }
        val text = if (settings.length() == 0) null else settings.toString()
        val kids = LocalTube.isKids(context.filesDir)
        return MatrixCursor(arrayOf("settings", "kids")).apply { addRow(arrayOf<Any?>(text, if (kids) 1 else 0)) }
    }

    /** Keeps what the app [name] says about itself, for the page. */
    @Synchronized
    fun report(context: Context, name: String?, text: String?) {
        stored(context, name)
        require(text != null && text.length <= MAX_REPORT) { "no report, or a too long one" }
        try {
            JSONObject(text)
        } catch (e: JSONException) {
            throw IllegalArgumentException("not a report", e)
        }
        val file = File(directory(context), "$name-report.json")
        if (file.isFile && file.readText() == text) return
        val temporary = File(file.path + ".tmp")
        temporary.writeText(text)
        if (!temporary.renameTo(file)) throw IOException("keeping the report failed")
    }

    /**
     * What the launcher keeps for the app [name]. Only while an adult allows
     * it, and it has the certificate of that time: another author's app with
     * the same package gets nothing.
     */
    private fun stored(context: Context, name: String?): JSONObject {
        val file = File(directory(context), "$name.json")
        val stored = try {
            if (name != null && file.isFile) JSONObject(file.readText()) else null
        } catch (e: JSONException) {
            null
        }
        val certificate = name?.let { certificate(context.packageManager, it) }
        if (stored == null || certificate == null || stored.optString("certificate") != certificate) {
            throw SecurityException("allow $name on RustTV's settings page first")
        }
        return stored
    }

    private fun directory(context: Context) = File(context.filesDir, "apps")

    private fun info(packages: PackageManager, name: String): ApplicationInfo? = try {
        packages.getApplicationInfo(name, PackageManager.GET_META_DATA)
    } catch (e: PackageManager.NameNotFoundException) {
        null
    }

    /** The resource of the form, or 0. */
    private fun formOf(app: ApplicationInfo): Int = app.metaData?.getInt(FORM) ?: 0

    /** The SHA-256 of the certificate that the app is signed with now; null with several. */
    private fun certificate(packages: PackageManager, name: String): String? {
        val signatures = try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                packages.getPackageInfo(name, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo?.apkContentsSigners
            } else {
                @Suppress("DEPRECATION")
                packages.getPackageInfo(name, PackageManager.GET_SIGNATURES).signatures
            }
        } catch (e: PackageManager.NameNotFoundException) {
            null
        }
        val certificate = signatures?.singleOrNull()?.toByteArray() ?: return null
        return MessageDigest.getInstance("SHA-256").digest(certificate).joinToString("") { "%02x".format(it) }
    }
}

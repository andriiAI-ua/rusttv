package ai.rusttv.launcher

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.util.Log
import java.io.File
import java.io.IOException
import kotlin.random.Random

/**
 * Photos for Home's background (WALLPAPER.md § 3): downloads one, cuts it to
 * the screen's shape and leaves it in the app's files as plain pixels. The
 * Rust side (wallpaper.rs) decides when, and makes the photo dark enough for
 * Home's text. A failure leaves the old photo.
 */
internal object Wallpaper {
    /** The size of a photo file: `PHOTO_SIZE` in wallpaper.rs. */
    private const val WIDTH = 1920
    private const val HEIGHT = 1080

    /** Photos to try before it gives up until Rust asks again. */
    private const val MAX_TRIES = 5

    /** `AMBIENT_PHOTOS` and `ALL_LISTS` in rusttv-remote's settings.rs. */
    private const val AMBIENT = "ambient"
    private const val LISTS = "lists"

    /** One for the adult's Home and one for the kids'. All fields: synchronized. */
    private class Slot(val file: String) {
        /** Where the photo must come from; changes while a thread works. */
        var source = ""
        var busy = false
        var failed = false

        /** The photo's URL, so that the next one is another photo. */
        var url = ""
    }

    private val slots = listOf(Slot("wallpaper-adult.rgb"), Slot("wallpaper-kids.rgb"))

    private fun slot(kids: Boolean) = slots[if (kids) 1 else 0]

    /** "busy", "failed" after a try without a photo, or "". */
    fun state(kids: Boolean): String {
        val slot = slot(kids)
        return synchronized(slot) {
            when {
                slot.busy -> "busy"
                slot.failed -> "failed"
                else -> ""
            }
        }
    }

    /** Gets the next photo from [source] on a thread of its own. */
    fun next(context: Context, kids: Boolean, source: String) {
        val slot = slot(kids)
        synchronized(slot) {
            slot.source = source
            // The thread at work sees the new source at its end.
            if (slot.busy) return
            slot.busy = true
        }
        val app = context.applicationContext
        Thread({
            do {
                val again = work(app, slot)
            } while (again)
            nativeReady()
        }, "rusttv-photo").start()
    }

    /** One photo; true when the source changed meanwhile. */
    private fun work(context: Context, slot: Slot): Boolean {
        val (source, last) = synchronized(slot) { slot.source to slot.url }
        val part = File(context.filesDir, "${slot.file}.part")
        val url = try {
            load(context, source, last, part)
        } catch (e: IOException) {
            Log.w("RustTV", "no photo for the background: ${e.message}")
            null
        } catch (e: OutOfMemoryError) {
            Log.w("RustTV", "no memory for the background's photo")
            null
        }
        return synchronized(slot) {
            if (slot.source != source) {
                part.delete()
                true
            } else {
                val done = url != null && part.renameTo(File(context.filesDir, slot.file))
                if (done) slot.url = url ?: "" else part.delete()
                slot.failed = !done
                slot.busy = false
                false
            }
        }
    }

    /** Writes a photo to [part]; its URL, or null when none could be read. */
    private fun load(context: Context, source: String, last: String, part: File): String? {
        val urls = photos(context, source).shuffled(Random).sortedBy { it == last }
        for (url in urls.take(MAX_TRIES)) {
            val photo = try {
                DreamPhotos.photo(url, WIDTH, HEIGHT)
            } catch (e: IOException) {
                // A missing or broken photo: take the next one.
                null
            } ?: continue
            write(cover(photo), part)
            return url
        }
        return null
    }

    private fun photos(context: Context, source: String): List<String> = when (source) {
        AMBIENT -> DreamPhotos.ambientPhotos(context.cacheDir)
        LISTS -> DreamConfig.load(context.filesDir).lists.flatMap { list ->
            try {
                DreamPhotos.listPhotos(list)
            } catch (e: IOException) {
                // This list is down; the others still count.
                emptyList()
            }
        }
        else -> DreamPhotos.listPhotos(source)
    }

    /** The photo's middle, scaled to cover [WIDTH] x [HEIGHT]. */
    private fun cover(photo: Bitmap): Bitmap {
        val scale = maxOf(WIDTH / photo.width.toFloat(), HEIGHT / photo.height.toFloat())
        val x = (WIDTH - photo.width * scale) / 2
        val y = (HEIGHT - photo.height * scale) / 2
        val out = Bitmap.createBitmap(WIDTH, HEIGHT, Bitmap.Config.ARGB_8888)
        Canvas(out).drawBitmap(
            photo,
            null,
            RectF(x, y, WIDTH - x, HEIGHT - y),
            Paint(Paint.FILTER_BITMAP_FLAG),
        )
        photo.recycle()
        return out
    }

    /** Red, green and blue of each pixel, by rows. */
    private fun write(photo: Bitmap, file: File) {
        val pixels = IntArray(WIDTH)
        val row = ByteArray(WIDTH * 3)
        file.outputStream().use { out ->
            for (y in 0 until HEIGHT) {
                photo.getPixels(pixels, 0, WIDTH, 0, y, WIDTH, 1)
                for (x in 0 until WIDTH) {
                    row[x * 3] = (pixels[x] shr 16).toByte()
                    row[x * 3 + 1] = (pixels[x] shr 8).toByte()
                    row[x * 3 + 2] = pixels[x].toByte()
                }
                out.write(row)
            }
        }
        photo.recycle()
    }

    /** Tells the launcher that a photo came, or didn't. */
    @JvmStatic
    external fun nativeReady()
}

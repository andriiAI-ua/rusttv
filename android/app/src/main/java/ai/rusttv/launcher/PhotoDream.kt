package ai.rusttv.launcher

import android.animation.Animator
import android.animation.AnimatorSet
import android.animation.ObjectAnimator
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Handler
import android.os.Looper
import android.service.dreams.DreamService
import android.text.format.DateFormat
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.animation.LinearInterpolator
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextClock
import android.widget.TextView
import java.io.IOException
import java.util.Locale
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import kotlin.random.Random

/**
 * RustTV's photo screensaver (SCREENSAVER.md): photos, a clock, the date
 * and the weather, from meteo.gov.ua or from Home Assistant.
 *
 * Android starts it when the TV is idle, after `rusttv screensaver set`
 * chose it; any key ends it. The settings come from [DreamConfig]. One
 * background thread downloads and decodes; the views change on the main
 * thread only. Kept: the Ambient list and meteo.gov.ua's last answer.
 */
class PhotoDream : DreamService() {
    private val main = Handler(Looper.getMainLooper())
    private var worker: ExecutorService? = null
    private var config = DreamConfig.DEFAULT

    // Two photo views in their own layer: the new photo fades in over the old.
    private lateinit var stage: FrameLayout
    private lateinit var front: ImageView
    private lateinit var back: ImageView
    private lateinit var overlay: LinearLayout
    private lateinit var weatherText: TextView
    private lateinit var message: TextView
    private var animation: Animator? = null

    // Read and changed on the worker thread only.
    private var sources: List<PhotoSource> = emptyList()
    private var sourcesAt = 0L
    private var turn = 0

    private val showNext = Runnable { loadNext() }
    private val refreshWeather = Runnable { loadWeather() }
    private val drift = Runnable { moveOverlay() }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        isInteractive = false
        isFullscreen = true
        isScreenBright = true
        config = DreamConfig.load(filesDir)
        setContentView(buildViews())
    }

    override fun onDreamingStarted() {
        super.onDreamingStarted()
        worker = Executors.newSingleThreadExecutor()
        main.post(showNext)
        if (config.weather != null || config.meteo) main.post(refreshWeather)
        // The weather kept from the last time, until the site answers.
        if (config.meteo) submit { showWeather(DreamPhotos.meteo(filesDir, ask = false)) }
        main.postDelayed(drift, DRIFT_MS)
    }

    override fun onDreamingStopped() {
        main.removeCallbacksAndMessages(null)
        worker?.shutdownNow()
        worker = null
        animation?.cancel()
        super.onDreamingStopped()
    }

    override fun onDetachedFromWindow() {
        front.setImageDrawable(null)
        back.setImageDrawable(null)
        super.onDetachedFromWindow()
    }

    private fun buildViews(): View {
        val root = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        stage = FrameLayout(this)
        front = photoView()
        back = photoView()
        stage.addView(back, matchParent())
        stage.addView(front, matchParent())
        root.addView(stage, matchParent())

        // A dark band at the bottom keeps the text readable on light photos.
        val shade = View(this).apply {
            background = GradientDrawable(
                GradientDrawable.Orientation.BOTTOM_TOP,
                intArrayOf(0xB0000000.toInt(), 0x00000000),
            )
        }
        val shadeHeight = resources.displayMetrics.heightPixels * 2 / 5
        root.addView(
            shade,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                shadeHeight,
                Gravity.BOTTOM,
            ),
        )

        weatherText = text(40f).apply {
            visibility = View.GONE
            setPadding(0, 0, dp(28), dp(6))
        }
        val time = TextClock(this).apply {
            format12Hour = "h:mm"
            format24Hour = "HH:mm"
            style(this, 80f)
            typeface = Typeface.create("sans-serif-light", Typeface.NORMAL)
            visibility = if (config.clock) View.VISIBLE else View.GONE
        }
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.BOTTOM
            addView(weatherText)
            addView(time)
        }
        val pattern = DateFormat.getBestDateTimePattern(Locale.getDefault(), "EEEEdMMMM")
        val date = TextClock(this).apply {
            format12Hour = pattern
            format24Hour = pattern
            style(this, 26f)
            visibility = if (config.date) View.VISIBLE else View.GONE
        }
        overlay = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.END
            addView(row)
            addView(date)
        }
        root.addView(
            overlay,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM or Gravity.END,
            ).apply { setMargins(dp(64), dp(48), dp(64), dp(48)) },
        )

        message = text(28f).apply {
            visibility = View.GONE
            gravity = Gravity.CENTER
            setText(R.string.dream_no_photos)
        }
        root.addView(
            message,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.CENTER,
            ),
        )
        return root
    }

    private fun photoView() = ImageView(this).apply {
        scaleType = ImageView.ScaleType.CENTER_CROP
        alpha = 0f
    }

    private fun text(size: Float) = TextView(this).also { style(it, size) }

    private fun style(view: TextView, size: Float) {
        view.setTextSize(TypedValue.COMPLEX_UNIT_SP, size)
        view.setTextColor(Color.WHITE)
        view.setShadowLayer(dp(6).toFloat(), 0f, dp(1).toFloat(), 0xA0000000.toInt())
    }

    private fun matchParent() = FrameLayout.LayoutParams(
        FrameLayout.LayoutParams.MATCH_PARENT,
        FrameLayout.LayoutParams.MATCH_PARENT,
    )

    private fun dp(value: Int): Int = Math.round(value * resources.displayMetrics.density)

    /** Gets the next photo on the worker, then shows it on the main thread. */
    private fun loadNext() {
        val width = stage.width.takeIf { it > 0 } ?: resources.displayMetrics.widthPixels
        val height = stage.height.takeIf { it > 0 } ?: resources.displayMetrics.heightPixels
        submit {
            val bitmap = nextPhoto(width, height)
            main.post {
                if (worker == null) return@post
                if (bitmap != null) {
                    show(bitmap)
                    main.postDelayed(showNext, config.intervalMs)
                } else {
                    message.visibility = View.VISIBLE
                    main.postDelayed(showNext, RETRY_MS)
                }
            }
        }
    }

    /**
     * The next photo that downloads and decodes, from the sources in turn;
     * null after [MAX_TRIES] failures in a row. Worker thread only.
     */
    private fun nextPhoto(width: Int, height: Int): Bitmap? {
        val now = System.currentTimeMillis()
        if (sources.isEmpty() || now - sourcesAt !in 0 until SOURCES_MAX_AGE_MS) {
            sources = loadSources()
            sourcesAt = now
        }
        val ready = sources.filter { it.size > 0 }
        if (ready.isEmpty()) {
            // Try again later: the network may come up after boot.
            sources = emptyList()
            return null
        }
        repeat(MAX_TRIES) {
            val source = ready[turn++ % ready.size]
            val url = source.next()
            try {
                DreamPhotos.photo(url, width, height)?.let { return it }
            } catch (e: IOException) {
                // A missing or broken photo: take the next one.
            } catch (e: OutOfMemoryError) {
                // A photo far too large for this TV: take the next one.
            }
        }
        return null
    }

    /** Reads every photo list the settings name. Worker thread only. */
    private fun loadSources(): List<PhotoSource> {
        val loaded = mutableListOf<PhotoSource>()
        if (config.ambient) {
            try {
                loaded.add(PhotoSource(DreamPhotos.ambientPhotos(cacheDir)))
            } catch (e: IOException) {
                // No network and no cached copy: the other lists may still answer.
            }
        }
        for (list in config.lists) {
            try {
                loaded.add(PhotoSource(DreamPhotos.listPhotos(list)))
            } catch (e: IOException) {
                // This list is down; the others still count.
            }
        }
        return loaded
    }

    private fun show(bitmap: Bitmap) {
        message.visibility = View.GONE
        // The old photo's pan ends by itself as the new photo covers it.
        val incoming = back
        val outgoing = front
        incoming.setImageBitmap(bitmap)
        incoming.alpha = 0f
        incoming.bringToFront()
        val fade = ObjectAnimator.ofFloat(incoming, View.ALPHA, 0f, 1f).setDuration(FADE_MS)
        val set = AnimatorSet()
        if (config.panZoom) {
            // From one side to the other, slowly, across the whole interval.
            val dx = stage.width * PAN_SHARE * if (Random.nextBoolean()) 1 else -1
            val dy = stage.height * PAN_SHARE * if (Random.nextBoolean()) 1 else -1
            val duration = config.intervalMs + FADE_MS
            set.playTogether(
                fade,
                pan(incoming, View.SCALE_X, ZOOM_FROM, ZOOM_TO, duration),
                pan(incoming, View.SCALE_Y, ZOOM_FROM, ZOOM_TO, duration),
                pan(incoming, View.TRANSLATION_X, -dx, dx, duration),
                pan(incoming, View.TRANSLATION_Y, -dy, dy, duration),
            )
        } else {
            incoming.scaleX = 1f
            incoming.scaleY = 1f
            incoming.translationX = 0f
            incoming.translationY = 0f
            set.play(fade)
        }
        set.start()
        animation = set
        // The old photo goes once the new one covers it.
        main.postDelayed({
            if (front === incoming) outgoing.setImageDrawable(null)
        }, FADE_MS)
        front = incoming
        back = outgoing
    }

    private fun pan(
        view: View,
        property: android.util.Property<View, Float>,
        from: Float,
        to: Float,
        duration: Long,
    ) = ObjectAnimator.ofFloat(view, property, from, to).apply {
        this.duration = duration
        interpolator = LinearInterpolator()
    }

    /** Gets the weather on the worker; shows it, or hides it on failure. */
    private fun loadWeather() {
        submit {
            val text = try {
                config.weather?.let(DreamPhotos::weather) ?: if (config.meteo) {
                    DreamPhotos.meteo(filesDir, ask = true)
                } else {
                    null
                }
            } catch (e: IOException) {
                null
            }
            showWeather(text)
        }
        main.postDelayed(refreshWeather, WEATHER_MS)
    }

    /** Shows the weather's text; null hides it. Called on the worker. */
    private fun showWeather(text: String?) {
        main.post {
            if (worker == null) return@post
            weatherText.text = text ?: ""
            weatherText.visibility = if (text != null) View.VISIBLE else View.GONE
        }
    }

    /** Moves the text a little each minute, so it does not burn into an OLED panel. */
    private fun moveOverlay() {
        val reach = dp(DRIFT_DP).toFloat()
        for (view in listOf(overlay, message)) {
            view.translationX = Random.nextFloat() * 2 * reach - reach
            view.translationY = Random.nextFloat() * 2 * reach - reach
        }
        main.postDelayed(drift, DRIFT_MS)
    }

    private fun submit(task: () -> Unit) {
        try {
            worker?.execute(task)
        } catch (e: RejectedExecutionException) {
            // The screensaver stopped in between.
        }
    }

    /** One list's photos in a shuffled order; the order changes each round. */
    private class PhotoSource(photos: List<String>) {
        private val order = photos.shuffled().toMutableList()
        private var index = 0

        val size get() = order.size

        fun next(): String {
            if (index >= order.size) {
                order.shuffle()
                index = 0
            }
            return order[index++]
        }
    }

    private companion object {
        const val FADE_MS = 1_000L
        const val RETRY_MS = 60_000L
        const val WEATHER_MS = 10 * 60_000L
        const val DRIFT_MS = 60_000L
        const val DRIFT_DP = 12
        const val MAX_TRIES = 10
        const val SOURCES_MAX_AGE_MS = 6L * 60 * 60 * 1000
        const val PAN_SHARE = 0.04f
        const val ZOOM_FROM = 1.1f
        const val ZOOM_TO = 1.25f
    }
}

package ai.rusttv.launcher

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.view.View

/**
 * The kids' time ends soon (PROFILES.md § 2a): a yellow or red lock with the
 * time left under it, then the last seconds as a number, on a dark disc.
 */
internal class KidsSignView(context: Context) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        typeface = Typeface.DEFAULT_BOLD
    }
    private var color = RED
    private var text = ""

    /** The number shows, not the lock. */
    var counts = false
        private set

    fun lock(red: Boolean, left: String) {
        color = if (red) RED else YELLOW
        text = left
        counts = false
        invalidate()
    }

    fun count(seconds: Int) {
        color = RED
        text = seconds.toString()
        counts = true
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val size = minOf(width, height)
        canvas.translate(width / 2f, height / 2f)
        canvas.scale(size / 100f, size / 100f)
        // The dark disc keeps the sign readable over any picture.
        paint.style = Paint.Style.FILL
        paint.color = Color.argb(215, 16, 16, 18)
        canvas.drawCircle(0f, 0f, 50f, paint)
        if (counts) {
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = 5f
            paint.color = color
            canvas.drawCircle(0f, 0f, 45f, paint)
            paint.style = Paint.Style.FILL
            paint.color = Color.WHITE
            write(canvas, 0f, 52f, 76f)
            return
        }
        // The shackle, the body and the keyhole.
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 6f
        paint.color = color
        canvas.drawArc(RectF(-12f, -36f, 12f, -12f), 180f, 180f, false, paint)
        canvas.drawLine(-12f, -24f, -12f, -12f, paint)
        canvas.drawLine(12f, -24f, 12f, -12f, paint)
        paint.style = Paint.Style.FILL
        canvas.drawRoundRect(RectF(-20f, -14f, 20f, 14f), 4f, 4f, paint)
        paint.color = Color.rgb(16, 16, 18)
        canvas.drawCircle(0f, -3f, 4f, paint)
        canvas.drawRect(-1.8f, -2f, 1.8f, 7f, paint)
        paint.color = Color.WHITE
        write(canvas, 28f, 17f, 62f)
    }

    /** Writes [text] around [y], no larger than [most] and no wider than [wide]. */
    private fun write(canvas: Canvas, y: Float, most: Float, wide: Float) {
        paint.textSize = most
        val width = paint.measureText(text)
        if (width > wide) paint.textSize = most * wide / width
        canvas.drawText(text, 0f, y - (paint.ascent() + paint.descent()) / 2, paint)
    }

    private companion object {
        val YELLOW = Color.rgb(255, 196, 0)
        val RED = Color.rgb(236, 28, 36)
    }
}

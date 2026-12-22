package ai.rusttv.launcher

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.view.View

/** The red alarm's sign (ALARM.md): a red rocket on a dark disc. */
internal class RocketView(context: Context) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)

    // Drawn upright in a square of 100, around its centre.
    private val body = Path().apply {
        moveTo(0f, -38f)
        cubicTo(12f, -26f, 13f, -8f, 11f, 16f)
        lineTo(-11f, 16f)
        cubicTo(-13f, -8f, -12f, -26f, 0f, -38f)
        close()
    }
    private val fins = Path().apply {
        moveTo(11f, 0f)
        lineTo(23f, 14f)
        lineTo(23f, 26f)
        lineTo(10f, 17f)
        close()
        moveTo(-11f, 0f)
        lineTo(-23f, 14f)
        lineTo(-23f, 26f)
        lineTo(-10f, 17f)
        close()
    }
    private val flame = Path().apply {
        moveTo(-7f, 18f)
        lineTo(7f, 18f)
        lineTo(0f, 38f)
        close()
    }

    override fun onDraw(canvas: Canvas) {
        val size = minOf(width, height)
        canvas.translate(width / 2f, height / 2f)
        canvas.scale(size / 100f, size / 100f)
        // The dark disc keeps the red readable over any picture.
        paint.style = Paint.Style.FILL
        paint.color = Color.argb(215, 16, 16, 18)
        canvas.drawCircle(0f, 0f, 50f, paint)
        canvas.rotate(45f)
        paint.color = Color.rgb(255, 176, 0)
        canvas.drawPath(flame, paint)
        paint.color = Color.rgb(170, 12, 20)
        canvas.drawPath(fins, paint)
        paint.color = Color.rgb(236, 28, 36)
        canvas.drawPath(body, paint)
        paint.color = Color.WHITE
        canvas.drawCircle(0f, -10f, 5f, paint)
    }
}

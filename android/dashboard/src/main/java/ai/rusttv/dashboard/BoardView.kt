package ai.rusttv.dashboard

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.text.TextPaint
import android.text.TextUtils
import android.view.View

/**
 * Draws a [Board] (DASHBOARD.md § 1), in units of 1/480 of the screen's
 * height: the picture that a TRMNL server sends to Telegram, on the TV's wider
 * screen.
 */
class BoardView(context: Context) : View(context) {
    private var board: Board? = null
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val pen = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG)
    private val shape = Path()

    fun show(board: Board) {
        this.board = board
        contentDescription = "${board.date}, ${board.temperature}. ${board.alertText}"
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val board = board ?: return
        val scale = height / HEIGHT
        val width = width / scale
        canvas.drawColor(PAPER)
        canvas.scale(scale, scale)
        header(canvas, board, RectF(MARGIN, MARGIN, width - MARGIN, 160f))
        alert(canvas, board, RectF(MARGIN, 170f, width - MARGIN, 220f))
        val card = (width - 2 * MARGIN - 2 * GAP) / 3
        fun card(place: Int) = (MARGIN + place * (card + GAP)).let { RectF(it, 230f, it + card, 444f) }
        air(canvas, board.air, card(0))
        if (board.power != null) power(canvas, board.power, card(1)) else forecast(canvas, board.forecast, card(1))
        year(canvas, board.year, card(2))
        footer(canvas, board, width)
    }

    private fun header(canvas: Canvas, board: Board, box: RectF) {
        box(canvas, box, 16f, HEADER)
        val left = box.left + 24
        val right = box.right - 24
        text(canvas, board.date, 68f, PAPER, left, box.top + 74, bold = true)
        val weekday = text(canvas, board.weekday, 28f, HEADER_MUTED, left + 2, box.top + 122)
        text(canvas, board.temperature, 72f, PAPER, right, box.top + 74, bold = true, align = Paint.Align.RIGHT)
        val small = 22f
        val trend = board.temperatureTrend
        // Under the temperature; the last line goes under the weekday too.
        val room = right - left - weekday - 40
        if (trend != null) {
            val start = trend(canvas, trend, small, HEADER_MUTED, right, box.top + 104)
            text(canvas, board.outside, small, HEADER_MUTED, start - 8, box.top + 104, align = Paint.Align.RIGHT)
        } else {
            text(canvas, board.outside, small, HEADER_MUTED, right, box.top + 104, align = Paint.Align.RIGHT, room = room)
        }
        text(canvas, board.tomorrow, small, HEADER_MUTED, right, box.top + 134, align = Paint.Align.RIGHT, room = room)
    }

    private fun alert(canvas: Canvas, board: Board, box: RectF) {
        val (back, ink) = when (board.alert) {
            Board.Alert.RED -> BAD to PAPER
            Board.Alert.YELLOW -> YELLOW to INK
            Board.Alert.NONE -> CALM to CALM_TEXT
            Board.Alert.UNKNOWN -> PAPER to MUTED
        }
        if (board.alert == Board.Alert.UNKNOWN) {
            fill.style = Paint.Style.STROKE
            fill.strokeWidth = 2f
            box(canvas, RectF(box).apply { inset(1f, 1f) }, 12f, MUTED)
            fill.style = Paint.Style.FILL
        } else {
            box(canvas, box, 12f, back)
        }
        val baseline = box.centerY() + 26 * 0.36f
        if (board.alert == Board.Alert.NONE || board.alert == Board.Alert.UNKNOWN) {
            text(canvas, board.alertText, 26f, ink, box.centerX(), baseline, align = Paint.Align.CENTER)
            return
        }
        // A warning sign before the text, both in the middle.
        val icon = 30f
        val gap = 12f
        val start = box.centerX() - (icon + gap + width(board.alertText, 28f, bold = true)) / 2
        val top = box.centerY() - icon * 0.45f
        polygon(canvas, ink, start + icon / 2, top, start + icon, top + icon * 0.9f, start, top + icon * 0.9f)
        text(canvas, "!", 21f, back, start + icon / 2, top + icon * 0.9f - 3, bold = true, align = Paint.Align.CENTER)
        text(canvas, board.alertText, 28f, ink, start + icon + gap, baseline, bold = true)
    }

    private fun air(canvas: Canvas, air: Board.Air, box: RectF) {
        box(canvas, box, 16f, CARD)
        val left = box.left + 16
        val right = box.right - 16
        text(canvas, "Повітря надворі", 22f, INK, left, box.top + 34, bold = true)
        text(canvas, "Вологість", 20f, MUTED, left, box.top + 76)
        text(canvas, air.humidity, 40f, INK, left, box.top + 120, bold = true)
        air.humidityTrend?.let { trend(canvas, it, 20f, MUTED, right, box.top + 120) }
        if (air.quality == null) {
            text(canvas, "Небо", 20f, MUTED, left, box.top + 156)
            val size = fit(air.sky, 28f, 20f, right - left)
            text(canvas, air.sky, size, INK, left, box.top + 194, bold = true, room = right - left)
            return
        }
        text(canvas, "Якість (AQI)", 20f, MUTED, left, box.top + 156)
        text(canvas, air.quality, 40f, tone(air.qualityTone), left, box.top + 200, bold = true)
        air.qualityTrend?.let {
            val color = if (it.direction < 0) GOOD else if (it.direction > 0) BAD else MUTED
            trend(canvas, it, 18f, color, right, box.top + 177)
        }
        text(canvas, air.qualityNote, 20f, MUTED, right, box.top + 200, align = Paint.Align.RIGHT)
    }

    private fun power(canvas: Canvas, power: Board.Power, box: RectF) {
        box(canvas, box, 16f, CARD)
        val left = box.left + 16
        val right = box.right - 16
        val top = box.top
        // The bolt.
        polygon(
            canvas, INK,
            left + 8.4f, top + 14, left, top + 26.8f, left + 6.3f, top + 26.8f,
            left + 4.9f, top + 36, left + 14, top + 22.8f, left + 7.7f, top + 22.8f,
        )
        text(canvas, "Світло", 22f, INK, left + 20, top + 34, bold = true)
        text(canvas, power.status, 28f, tone(power.tone), left, top + 66, bold = true)
        text(canvas, power.detail, 18f, MUTED, left, top + 88)
        // The queue has its own line: with the next change it is too long for one.
        text(canvas, power.queue, 18f, MUTED, left, top + 115, room = right - left)
        text(canvas, power.event, 18f, MUTED, left, top + 136)
        val size = fit(power.eventTime, 32f, 16f, right - left)
        text(canvas, power.eventTime, size, INK, left, top + 167, bold = true)
        text(canvas, "Напруга", 20f, MUTED, left, top + 198)
        text(canvas, power.voltage, 22f, INK, right, top + 198, bold = true, align = Paint.Align.RIGHT)
    }

    private fun forecast(canvas: Canvas, days: List<Board.Day>, box: RectF) {
        box(canvas, box, 16f, CARD)
        val left = box.left + 16
        val right = box.right - 16
        text(canvas, "Прогноз", 22f, INK, left, box.top + 34, bold = true)
        if (days.isEmpty()) text(canvas, "н/д", 28f, INK, left, box.top + 82, bold = true)
        days.forEachIndexed { row, day ->
            val baseline = box.top + 72 + row * 53
            val warmth = text(canvas, day.temperature, 28f, INK, right, baseline, bold = true, align = Paint.Align.RIGHT)
            text(canvas, day.name, 20f, INK, left, baseline, room = right - left - warmth - 12)
            val size = fit(day.sky, 17f, 13f, right - left, bold = false)
            text(canvas, day.sky, size, MUTED, left, baseline + 21, room = right - left)
        }
    }

    private fun year(canvas: Canvas, year: Board.Year, box: RectF) {
        box(canvas, box, 16f, CARD)
        val left = box.left + 16
        val right = box.right - 16
        text(canvas, "Рік ${year.number}", 22f, INK, left, box.top + 34, bold = true)
        text(canvas, year.percent, 22f, INK, right, box.top + 34, bold = true, align = Paint.Align.RIGHT)

        // One cell a month; the marker is today.
        val bar = RectF(left, box.top + 66, right, box.top + 96)
        val cell = bar.width() / 12
        val today = bar.left + bar.width() * year.progress
        fill.color = PAPER
        canvas.drawRect(bar, fill)
        fill.color = HEADER
        canvas.drawRect(bar.left, bar.top, today, bar.bottom, fill)
        for (month in 1 until 12) {
            val x = bar.left + month * cell
            fill.color = if (x <= today) PAPER else HEADER
            canvas.drawRect(x - 1, bar.top, x + 1, bar.bottom, fill)
        }
        fill.style = Paint.Style.STROKE
        fill.strokeWidth = 2f
        fill.color = HEADER
        canvas.drawRect(bar, fill)
        fill.style = Paint.Style.FILL
        polygon(canvas, HEADER, today - 8, bar.top - 14, today + 8, bar.top - 14, today, bar.top - 3)
        listOf("I" to 0.5f, "IV" to 3.5f, "VII" to 6.5f, "X" to 9.5f).forEach { (month, place) ->
            text(canvas, month, 16f, MUTED, bar.left + cell * place, bar.bottom + 20, align = Paint.Align.CENTER)
        }

        text(canvas, year.passed, 19f, MUTED, left, box.top + 160)
        text(canvas, year.daysPassed, 24f, INK, right, box.top + 160, bold = true, align = Paint.Align.RIGHT)
        text(canvas, year.left, 19f, MUTED, left, box.top + 198)
        text(canvas, year.daysLeft, 24f, INK, right, box.top + 198, bold = true, align = Paint.Align.RIGHT)
    }

    private fun footer(canvas: Canvas, board: Board, width: Float) {
        val baseline = HEIGHT - 12
        val left = MARGIN + 4
        val right = width - MARGIN - 4
        val updated = text(canvas, board.updated, 18f, MUTED, right, baseline, align = Paint.Align.RIGHT)
        if (board.problem != null) {
            text(canvas, board.problem, 18f, WARN, left, baseline, room = right - left - updated - 20)
        } else if (board.trends) {
            triangle(canvas, MUTED, left + 4.5f, baseline, 18f, 1)
            triangle(canvas, MUTED, left + 16.5f, baseline, 18f, -1)
            text(canvas, "зміна за добу", 18f, MUTED, left + 29, baseline)
        }
    }

    private fun tone(tone: Board.Tone): Int = when (tone) {
        Board.Tone.PLAIN -> INK
        Board.Tone.GOOD -> GOOD
        Board.Tone.WARN -> WARN
        Board.Tone.BAD -> BAD
    }

    private fun box(canvas: Canvas, box: RectF, radius: Float, color: Int) {
        fill.color = color
        canvas.drawRoundRect(box, radius, radius, fill)
    }

    private fun polygon(canvas: Canvas, color: Int, vararg points: Float) {
        shape.rewind()
        shape.moveTo(points[0], points[1])
        for (i in 2 until points.size step 2) shape.lineTo(points[i], points[i + 1])
        shape.close()
        fill.color = color
        canvas.drawPath(shape, fill)
    }

    /** A trend's triangle around [x], as high as [size]'s small letters. */
    private fun triangle(canvas: Canvas, color: Int, x: Float, baseline: Float, size: Float, direction: Int) {
        val half = size / 4
        val middle = baseline - size * 0.36f
        val rise = half * 0.9f * direction
        polygon(canvas, color, x - half, middle + rise, x + half, middle + rise, x, middle - rise)
    }

    /** A trend that ends at [right]; returns where it starts. */
    private fun trend(canvas: Canvas, trend: Board.Trend, size: Float, color: Int, right: Float, baseline: Float): Float {
        val width = text(canvas, trend.text, size, color, right, baseline, align = Paint.Align.RIGHT)
        if (trend.direction == 0) return right - width
        val x = right - width - size / 4 - 6
        triangle(canvas, color, x, baseline, size, trend.direction)
        return x - size / 4
    }

    private fun style(size: Float, bold: Boolean) {
        pen.textSize = size
        pen.typeface = if (bold) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
    }

    private fun width(text: String, size: Float, bold: Boolean): Float {
        style(size, bold)
        return pen.measureText(text)
    }

    /** The size, from [most] down to [least], that puts [text] in [room]. */
    private fun fit(text: String, most: Float, least: Float, room: Float, bold: Boolean = true): Float {
        val width = width(text, most, bold)
        return if (width <= room) most else (most * room / width).coerceAtLeast(least)
    }

    /** Draws a line of text, cut to [room]; returns its width. */
    private fun text(
        canvas: Canvas,
        text: String,
        size: Float,
        color: Int,
        x: Float,
        baseline: Float,
        bold: Boolean = false,
        align: Paint.Align = Paint.Align.LEFT,
        room: Float = Float.MAX_VALUE,
    ): Float {
        if (text.isEmpty()) return 0f
        style(size, bold)
        pen.color = color
        pen.textAlign = align
        val line = if (pen.measureText(text) <= room) text
        else TextUtils.ellipsize(text, pen, room, TextUtils.TruncateAt.END).toString()
        canvas.drawText(line, x, baseline, pen)
        return pen.measureText(line)
    }

    private companion object {
        const val HEIGHT = 480f
        const val MARGIN = 12f
        const val GAP = 10f

        // The colours of the picture for Telegram.
        const val PAPER = 0xFFFFFFFF.toInt()
        const val INK = 0xFF1F2328.toInt()
        const val MUTED = 0xFF5F6B7A.toInt()
        const val CARD = 0xFFF1F4F8.toInt()
        const val HEADER = 0xFF1E3A5F.toInt()
        const val HEADER_MUTED = 0xFFC5D3E3.toInt()
        const val CALM = 0xFFE3F4E8.toInt()
        const val CALM_TEXT = 0xFF1B6B34.toInt()
        const val YELLOW = 0xFFF5B000.toInt()
        const val GOOD = 0xFF2E7D32.toInt()
        const val WARN = 0xFFD97706.toInt()
        const val BAD = 0xFFD32F2F.toInt()
    }
}

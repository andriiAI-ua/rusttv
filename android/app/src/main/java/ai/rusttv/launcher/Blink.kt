package ai.rusttv.launcher

/** A sign blinks [times] times in [length] milliseconds: on first, as long on as off. 0 times: it stays on. */
internal class Blink(private val times: Int, private val length: Long) {
    /** Whether the sign is on, [at] milliseconds after its start. After [length] it is. */
    fun on(at: Long): Boolean = ended(at) || at * 2 * times / length % 2 == 0L

    /** The milliseconds from [at] to the next change. */
    fun wait(at: Long): Long {
        if (ended(at)) return Long.MAX_VALUE
        val halves = 2L * times
        val next = at * halves / length + 1
        // Rounded up: at that moment the change is there.
        return (next * length + halves - 1) / halves - at
    }

    private fun ended(at: Long) = times <= 0 || at >= length
}

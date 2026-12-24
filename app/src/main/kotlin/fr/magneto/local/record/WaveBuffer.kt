package fr.magneto.local.record

import kotlin.math.abs
import kotlin.math.sqrt

/** Hauteur des barres de l'onde, neuf par seconde, pour l'écran d'enregistrement. */
class WaveBuffer {
    private var bars = FloatArray(1024)
    private var peak = 0
    private var filled = 0

    @Volatile var size = 0
        private set

    /** Position exacte dans l'onde, en barres. */
    @Volatile var position = 0f
        private set

    @Synchronized
    fun add(pcm: ShortArray, length: Int) {
        for (i in 0 until length) {
            peak = maxOf(peak, abs(pcm[i].toInt()))
            if (++filled == SAMPLES) {
                if (size == bars.size) bars = bars.copyOf(size * 2)
                bars[size++] = height(peak)
                peak = 0
                filled = 0
            }
        }
        position = size + filled / SAMPLES.toFloat()
    }

    @Synchronized
    operator fun get(index: Int): Float = when {
        index in 0 until size -> bars[index]
        index == size -> height(peak)
        else -> 0f
    }

    private fun height(peak: Int) = sqrt(peak / 32768f)

    companion object {
        const val PER_SECOND = 9f
        private const val SAMPLES = 48_000 / 9
    }
}

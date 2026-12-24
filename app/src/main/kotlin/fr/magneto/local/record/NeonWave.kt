package fr.magneto.local.record

import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import fr.magneto.local.ui.Tone
import fr.magneto.local.ui.clock
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/**
 * Onde en direct. Le néon n'existe qu'au curseur : les barres y naissent claires
 * et étirées par la vitesse, puis deviennent nettes et foncent en s'éloignant.
 */
@Composable
fun NeonWave(modifier: Modifier, live: LiveState, reduced: Boolean) {
    val state by rememberUpdatedState(live)
    var position by remember { mutableFloatStateOf(Recorder.wave.position) }
    var speed by remember { mutableFloatStateOf(1f) }
    val painter = remember { WavePainter() }

    LaunchedEffect(reduced) {
        if (reduced) {
            while (true) {
                position = Recorder.wave.position
                speed = 0f
                delay(200)
            }
        }
        var last = 0L
        while (true) withFrameNanos { now ->
            val dt = if (last == 0L) 0f else min(0.05f, (now - last) / 1e9f)
            last = now
            val moving = if (state.phase == Phase.RECORDING) 1f else 0f
            speed += (moving - speed) * min(1f, dt * 5)
            // Le micro livre le son par paquets : on avance régulièrement et on recale doucement.
            val target = Recorder.wave.position
            val next = position + dt * WaveBuffer.PER_SECOND * speed
            position = if (abs(target - next) > 9f) target else next + (target - next) * min(1f, dt * 3)
        }
    }
    Canvas(modifier) {
        drawIntoCanvas { painter.draw(it.nativeCanvas, size.width, size.height, density, position, speed, state, reduced) }
    }
}

private class WavePainter {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val glow = Paint(Paint.ANTI_ALIAS_FLAG)
    private val label = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER }
    private var scale = 0f

    fun draw(c: Canvas, w: Float, h: Float, dp: Float, position: Float, speed: Float, live: LiveState, reduced: Boolean) {
        val wave = Recorder.wave
        val gap = 6 * dp
        val bar = 3 * dp
        val cursor = w * 0.6f
        val mid = (h - 28 * dp) / 2
        val tall = mid - 6 * dp
        if (scale != dp) {
            scale = dp
            label.textSize = 12 * dp
        }

        // À venir.
        paint.shader = null
        paint.color = 0xFF2C3632.toInt()
        var x = cursor + 2 * gap
        while (x < w) {
            c.drawRect(x, mid - 2 * dp, x + 2.5f * dp, mid + 2 * dp, paint)
            x += gap
        }

        var i = floor(position).toInt()
        while (i >= 0) {
            val far = (position - i) * gap
            val at = cursor - far
            if (at < -gap) break
            val d = far / dp
            val birth = min(1f, d / 26)
            val half = max(2 * dp, wave[i] * tall * birth * (2 - birth))
            val base = Tone.voice(voiceAt(live, (i / WaveBuffer.PER_SECOND * 1000).toLong())).toArgb()
            val heat = if (reduced) 0f else max(0f, 1 - d / 105).pow(1.7f) * 0.55f
            val color = blend(shade(base, 1 - 0.55f * min(1f, d / 230)), 0xFFBEFFE8.toInt(), heat)
            val smear = if (reduced) 0f else 24 * dp * speed * max(0f, 1 - d / 96).pow(1.6f)
            if (smear > 1.5f * dp) {
                // Flou de vitesse : copies transparentes étalées dans le sens du défilement.
                for (k in 0 until GHOSTS) {
                    val f = k / (GHOSTS - 1f) - 0.5f
                    val gx = at + f * smear
                    if (gx > cursor) continue
                    paint.color = alpha(color, 0.15f - 0.2f * abs(f))
                    val gh = half * (1 - abs(f) * 0.35f)
                    c.drawRoundRect(gx - bar / 2, mid - gh, gx + bar / 2, mid + gh, bar / 2, bar / 2, paint)
                }
                halo(color, 0.3f * (0.4f + 0.6f * speed) * max(0f, 1 - d / 96), 9 * dp)
                c.drawRoundRect(at - bar, mid - half, at + bar, mid + half, bar, bar, glow)
            }
            paint.color = alpha(color, 1 - 0.5f * min(1f, smear / (20 * dp)))
            c.drawRoundRect(at - bar / 2, mid - half, at + bar / 2, mid + half, bar / 2, bar / 2, paint)
            i--
        }

        paint.color = Tone.Flag.toArgb()
        for (ms in live.marks) {
            val at = cursor - (position - ms * WaveBuffer.PER_SECOND / 1000) * gap
            if (at < 0) continue
            c.drawRect(at - 0.75f * dp, 4 * dp, at + 0.75f * dp, 2 * mid - 4 * dp, paint)
            c.drawCircle(at, 5 * dp, 3.5f * dp, paint)
        }

        // Curseur.
        val top = mid - 72 * dp
        val bottom = mid + 72 * dp
        if (!reduced) {
            halo(Tone.Mint.toArgb(), 0.35f + 0.5f * speed, 12 * dp)
            c.drawRect(cursor - 1.5f * dp, top, cursor + 1.5f * dp, bottom, glow)
        }
        paint.color = 0xFFFFFFFF.toInt()
        paint.shader = LinearGradient(0f, top, 0f, bottom, intArrayOf(0xFF6FFFD0.toInt(), 0xFFEFFFF9.toInt(), 0xFF6FFFD0.toInt()), null, Shader.TileMode.CLAMP)
        c.drawRect(cursor - dp, top, cursor + dp, bottom, paint)
        paint.shader = null

        // Graduations toutes les deux secondes.
        val now = position / WaveBuffer.PER_SECOND
        val second = WaveBuffer.PER_SECOND * gap
        var s = max(0, (floor((now - cursor / second) / 2) * 2).toInt())
        while (cursor + (s - now) * second < w + 20 * dp) {
            val at = cursor + (s - now) * second
            label.color = if (abs(at - cursor) < 30 * dp) 0xFFD9FFF2.toInt() else 0xFF9AA5A0.toInt()
            c.drawText(clock(s * 1000L), at, h - 6 * dp, label)
            s += 2
        }
    }

    /** Le calque d'ombre est accéléré par la puce graphique, contrairement aux filtres de flou. */
    private fun halo(color: Int, strength: Float, radius: Float) {
        glow.color = alpha(color, strength * 0.5f)
        glow.setShadowLayer(radius, 0f, 0f, alpha(color, strength))
    }

    private fun voiceAt(live: LiveState, ms: Long): Int {
        val index = live.lines.indexOfLast { it.startMs <= ms }
        return live.lines.getOrNull(index)?.voice ?: 0
    }

    private companion object {
        const val GHOSTS = 9
        fun channel(c: Int, shift: Int) = c ushr shift and 0xFF
        fun alpha(c: Int, a: Float) = (c and 0xFFFFFF) or ((a.coerceIn(0f, 1f) * 255).toInt() shl 24)
        fun blend(a: Int, b: Int, k: Float): Int {
            fun mix(s: Int) = (channel(a, s) + (channel(b, s) - channel(a, s)) * k).toInt()
            return (0xFF shl 24) or (mix(16) shl 16) or (mix(8) shl 8) or mix(0)
        }
        fun shade(c: Int, k: Float) = blend(0xFF000000.toInt(), c, k)
    }
}

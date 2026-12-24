package fr.magneto.local.record

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Process
import fr.magneto.local.engine.Engine
import kotlin.concurrent.thread

/** Fil du micro. Il écrit le son sur le disque et ne dépend jamais de l'IA. */
class MicSource(private val engine: Engine, private val wave: WaveBuffer, private val aacBitrate: Int?, private val onError: (Exception) -> Unit) {
    @Volatile private var running = true
    @Volatile var paused = false

    @SuppressLint("MissingPermission") // vérifiée par l'écran avant de lancer le service
    private val mic = AudioRecord(
        MediaRecorder.AudioSource.MIC, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
        maxOf(AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT) * 4, RATE * 2),
    )
    private val worker: Thread

    init {
        if (mic.state != AudioRecord.STATE_INITIALIZED) {
            mic.release()
            throw IllegalStateException("micro indisponible")
        }
        worker = thread(name = "micro") {
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
            try { loop() } catch (e: Exception) { onError(e) } finally { mic.release() }
        }
    }

    private fun loop() {
        val encoder = aacBitrate?.let { AacEncoder(RATE, it, engine::aac) }
        val buffer = ShortArray(RATE / 25)
        try {
            mic.startRecording()
            while (running) {
                if (paused) {
                    // Le micro est vraiment coupé : le voyant d'Android s'éteint.
                    mic.stop()
                    while (paused && running) Thread.sleep(20)
                    if (running) mic.startRecording()
                    continue
                }
                val n = mic.read(buffer, 0, buffer.size)
                if (n < 0) throw IllegalStateException("lecture du micro impossible ($n)")
                engine.pcm(buffer, n)
                encoder?.encode(buffer, n)
                wave.add(buffer, n)
            }
        } finally {
            encoder?.finish()
        }
    }

    /** Attend que le dernier son soit écrit. */
    fun close() {
        running = false
        worker.join(5_000)
    }

    companion object { const val RATE = 48_000 }
}

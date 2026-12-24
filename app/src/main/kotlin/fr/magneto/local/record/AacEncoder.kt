package fr.magneto.local.record

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat

/** Encodeur AAC du téléphone. Rend des trames brutes ; le moteur Rust écrit le fichier. */
class AacEncoder(private val rate: Int, bitrate: Int, private val onFrame: (ByteArray, Int) -> Unit) {
    private val codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
    private val info = MediaCodec.BufferInfo()
    private var samples = 0L
    private var frame = ByteArray(2048)

    init {
        val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, rate, 1)
        format.setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
        format.setInteger(MediaFormat.KEY_BIT_RATE, bitrate)
        codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        codec.start()
    }

    fun encode(pcm: ShortArray, length: Int) {
        var at = 0
        while (at < length) {
            val index = codec.dequeueInputBuffer(10_000)
            if (index >= 0) {
                val buffer = codec.getInputBuffer(index)!!.asShortBuffer()
                val n = minOf(buffer.remaining(), length - at)
                buffer.put(pcm, at, n)
                codec.queueInputBuffer(index, 0, n * 2, timeUs(), 0)
                at += n
                samples += n
            }
            drain(0)
        }
    }

    /** Récupère les dernières trames et ferme l'encodeur. */
    fun finish() {
        try {
            var index = -1
            for (attempt in 0 until 100) {
                index = codec.dequeueInputBuffer(10_000)
                if (index >= 0) break
                drain(0)
            }
            if (index >= 0) {
                codec.queueInputBuffer(index, 0, 0, timeUs(), MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                for (attempt in 0 until 100) if (drain(10_000)) break
            }
            codec.stop()
        } finally {
            codec.release()
        }
    }

    private fun timeUs() = samples * 1_000_000 / rate

    /** Vrai quand la dernière trame est sortie. */
    private fun drain(timeoutUs: Long): Boolean {
        while (true) {
            val index = codec.dequeueOutputBuffer(info, timeoutUs)
            if (index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) continue
            if (index < 0) return false
            val isConfig = info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0
            if (info.size > 0 && !isConfig) {
                if (frame.size < info.size) frame = ByteArray(info.size)
                val buffer = codec.getOutputBuffer(index)!!
                buffer.position(info.offset)
                buffer.get(frame, 0, info.size)
                onFrame(frame, info.size)
            }
            codec.releaseOutputBuffer(index, false)
            if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return true
        }
    }
}

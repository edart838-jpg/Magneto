package fr.magneto.local.record

import fr.magneto.local.engine.Line
import kotlinx.coroutines.flow.MutableStateFlow

/** Ce que l'écran d'enregistrement affiche. */
data class LiveState(
    val phase: Phase = Phase.IDLE,
    val id: String? = null,
    val ms: Long = 0,
    val marks: List<Long> = emptyList(),
    val lines: List<Line> = emptyList(),
    val partial: String = "",
    val lagMs: Long = 0,
    val modelReady: Boolean = false,
    val transcribe: Boolean = true,
    val error: String? = null,
)

enum class Phase { IDLE, RECORDING, PAUSED, SAVING, SAVED }

/** Pont entre le service, qui travaille écran éteint, et les écrans. */
object Recorder {
    val state = MutableStateFlow(LiveState())
    @Volatile var wave = WaveBuffer()
}

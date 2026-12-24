package fr.magneto.local.settings

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.reflect.KProperty

/** Réglages, visibles par les écrans et enregistrés aussitôt. */
class Settings(context: Context) {
    private val prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    var transcribe by Flag("transcribe", true)
    var voices by Flag("voices", true)
    var quiet by Flag("quiet", false)
    var nameAtEnd by Flag("name_at_end", false)
    var earpiece by Flag("earpiece", false)
    var reducedEffects by Flag("reduced_effects", false)
    var skipSilence by Flag("skip_silence", false)
    var highQuality by Flag("high_quality", true)
    var wav by Flag("wav", false)
    var english by Flag("english", false)

    val language get() = if (english) "en" else "fr"
    val format get() = if (wav) "wav" else "m4a"

    private inner class Flag(private val key: String, default: Boolean) {
        private var state by mutableStateOf(prefs.getBoolean(key, default))
        operator fun getValue(owner: Settings, property: KProperty<*>) = state
        operator fun setValue(owner: Settings, property: KProperty<*>, value: Boolean) {
            state = value
            prefs.edit().putBoolean(key, value).apply()
        }
    }
}

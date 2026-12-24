package fr.magneto.local.engine

import android.content.Context
import java.io.File

/**
 * Les modèles restent dans l'APK. Ils sont copiés le temps du chargement, puis
 * effacés : le téléphone ne les stocke pas en double.
 */
class ModelFiles(private val context: Context, private val engine: Engine) {
    companion object { const val PRECISE_DIR = "models-precise" }

    @Synchronized
    fun load(language: String, voices: Boolean) {
        if (engine.modelsReady(language, voices)) return
        val dir = File(context.cacheDir, "models")
        try {
            dir.deleteRecursively()
            copy(language, File(dir, language))
            if (voices) copy("voices", File(dir, "voices"))
            engine.loadModels(dir.path, language, voices)
        } finally {
            dir.deleteRecursively()
        }
    }

    private val preciseLock = Any()

    /** Verrou à part : charger ce gros modèle ne doit pas retarder une nouvelle dictée. */
    fun loadPrecise() = synchronized(preciseLock) {
        if (engine.preciseReady()) return@synchronized
        val dir = File(context.cacheDir, PRECISE_DIR)
        try {
            dir.deleteRecursively()
            copy("parakeet", dir)
            engine.loadPrecise(dir.path)
        } finally {
            dir.deleteRecursively()
        }
    }

    private fun copy(name: String, to: File) {
        to.mkdirs()
        for (file in context.assets.list("models/$name").orEmpty()) {
            context.assets.open("models/$name/$file").use { input ->
                File(to, file).outputStream().use { input.copyTo(it, 1 shl 20) }
            }
        }
    }
}

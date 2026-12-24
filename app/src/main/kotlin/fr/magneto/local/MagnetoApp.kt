package fr.magneto.local

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.util.Log
import fr.magneto.local.engine.Engine
import fr.magneto.local.engine.ModelFiles
import fr.magneto.local.record.RecordService
import fr.magneto.local.settings.Settings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import java.io.File

class MagnetoApp : Application() {
    val engine by lazy {
        Engine(File(filesDir, "magneto").apply { mkdirs() }.path).also { it.twoPasses(BuildConfig.PRECISE) }
    }
    val models by lazy { ModelFiles(this, engine) }
    val settings by lazy { Settings(this) }
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** Augmente à chaque changement de la bibliothèque : les écrans se relisent. */
    val libraryVersion = MutableStateFlow(0)
    fun libraryChanged() { libraryVersion.value += 1 }

    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(CHANNEL, getString(R.string.channel_record), NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }

    /** Remet en état ce qu'un arrêt brutal a laissé, puis finit les textes en attente. */
    fun recover() = background {
        File(cacheDir, "export").deleteRecursively()
        // Copie laissée par un arrêt brutal pendant le chargement.
        File(cacheDir, ModelFiles.PRECISE_DIR).deleteRecursively()
        engine.purgeOld()
        val pending = engine.recover()
        libraryChanged()
        if (pending.isNotEmpty()) RecordService.finishPending(this)
    }

    fun background(work: suspend () -> Unit) {
        scope.launch(Dispatchers.IO) {
            try { work() } catch (e: Exception) { Log.e("Magneto", "échec en arrière-plan", e) }
        }
    }

    companion object { const val CHANNEL = "record" }
}

val Context.app get() = applicationContext as MagnetoApp

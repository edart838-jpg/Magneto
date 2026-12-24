package fr.magneto.local.record

import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.content.ContextCompat
import fr.magneto.local.MagnetoApp
import fr.magneto.local.MainActivity
import fr.magneto.local.R
import fr.magneto.local.app
import fr.magneto.local.engine.Line
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Enregistre écran éteint, puis termine les transcriptions. */
class RecordService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    /** Les commandes passent une par une. */
    private val commands = Mutex()
    @Volatile private var mic: MicSource? = null
    private var ticker: Job? = null
    private var finisher: Job? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var previousFilter: Int? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action
        // Android exige la notification tout de suite, avant tout travail.
        when (action) {
            START -> foreground(ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
            FINISH -> if (mic == null) foreground(ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        }
        scope.launch {
            commands.withLock {
                try {
                    when (action) {
                        START -> start()
                        PAUSE -> pause(true)
                        RESUME -> pause(false)
                        MARK -> if (mic != null) app.engine.mark()
                        STOP -> stop()
                        FINISH -> finishLater()
                    }
                } catch (e: Exception) {
                    Log.e("Magneto", "commande $action", e)
                    fail(e)
                }
            }
        }
        return START_NOT_STICKY
    }

    private fun start() {
        if (mic != null) return
        val settings = app.settings
        val now = System.currentTimeMillis()
        val id = SimpleDateFormat("yyyyMMdd-HHmmss-SSS", Locale.ROOT).format(Date(now))
        val title = SimpleDateFormat("d MMMM, HH:mm", Locale.getDefault()).format(Date(now))
        val transcribe = settings.transcribe
        val voices = transcribe && settings.voices
        app.engine.start(id, title, now, settings.language, settings.format, MicSource.RATE, transcribe, voices)
        Recorder.wave = WaveBuffer()
        Recorder.state.value = LiveState(phase = Phase.RECORDING, id = id, transcribe = transcribe)
        val bitrate = if (settings.wav) null else if (settings.highQuality) 128_000 else 64_000
        try {
            mic = MicSource(app.engine, Recorder.wave, bitrate) { e -> scope.launch { commands.withLock { stop(); fail(e) } } }
        } catch (e: Exception) {
            app.engine.stop()
            throw e
        }
        silence(settings.quiet)
        keepAwake()
        if (transcribe) {
            val language = settings.language
            // Le chargement prend quelques secondes ; le son, lui, est déjà enregistré.
            scope.launch(Dispatchers.IO) {
                try { app.models.load(language, voices) } catch (e: Exception) { Log.e("Magneto", "modèles", e) }
            }
        }
        ticker = scope.launch { while (true) { refresh(); delay(120) } }
    }

    private fun refresh() {
        val old = Recorder.state.value
        val s = app.engine.snapshot(old.lines.size)
        if (s.id != old.id) return
        val phase = when (s.state) {
            "recording" -> Phase.RECORDING
            "paused" -> Phase.PAUSED
            else -> old.phase
        }
        val lines: List<Line> = if (s.lines.isEmpty()) old.lines else old.lines + s.lines
        Recorder.state.value = old.copy(
            phase = phase, ms = s.ms, marks = s.marks, lines = lines, partial = s.partial,
            lagMs = s.lagMs, modelReady = s.modelReady, error = s.error,
        )
    }

    private fun pause(on: Boolean) {
        val mic = mic ?: return
        mic.paused = on
        if (on) app.engine.pause() else app.engine.resume()
        refresh()
        notify(ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
    }

    private fun stop() {
        val current = mic ?: return
        Recorder.state.value = Recorder.state.value.copy(phase = Phase.SAVING)
        ticker?.cancel()
        try {
            current.close()
        } finally {
            mic = null
            silence(false)
            app.engine.stop()
        }
        Recorder.state.value = Recorder.state.value.copy(phase = Phase.SAVED)
        app.libraryChanged()
        finishLater()
    }

    /** Termine les textes, puis rend la mémoire et arrête le service. */
    private fun finishLater() {
        if (mic != null) return
        // Le micro est fermé : la notification devient celle d'un simple traitement.
        runCatching { foreground(ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) }
        if (finisher?.isActive == true) return
        keepAwake()
        finisher = scope.launch(Dispatchers.IO) {
            try {
                do {
                    follow()
                    // Un essai par enregistrement : une erreur ne tourne pas en boucle.
                    // Les premiers textes d'abord, les relectures précises ensuite.
                    val pending = app.engine.recover().filter { tried.add(key(it.id, it.refine)) }.sortedBy { it.refine }
                    for (p in pending) {
                        // Un échec (mémoire, fichier abîmé) ne bloque pas les suivants.
                        try {
                            if (p.refine) {
                                // Le gros modèle n'est pas chargé pendant une dictée.
                                while (mic != null) delay(1_000)
                                app.models.loadPrecise()
                                app.engine.refine(p.id)
                            } else {
                                app.models.load(p.language, p.voices)
                                app.engine.process(p.id)
                            }
                            app.libraryChanged()
                            follow()
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            Log.e("Magneto", "transcription de ${p.id}", e)
                        }
                    }
                } while (pending.isNotEmpty())
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.e("Magneto", "fin de transcription", e)
            }
            commands.withLock {
                if (mic != null) return@withLock
                // Une dictée arrêtée pendant qu'on terminait laisse peut-être du travail.
                val left = runCatching { app.engine.recover().any { key(it.id, it.refine) !in tried } }.getOrDefault(false)
                if (left) {
                    finisher = null
                    finishLater()
                } else {
                    withContext(Dispatchers.Main) { quit() }
                }
            }
        }
    }

    private suspend fun follow() {
        while (true) {
            val before = app.engine.progress()
            if (before.isEmpty()) break
            delay(500)
            if (app.engine.progress().map { it.id to it.stage } != before.map { it.id to it.stage }) app.libraryChanged()
        }
        app.libraryChanged()
    }

    private fun quit() {
        app.engine.releaseModels()
        wakeLock?.let { if (it.isHeld) it.release() }
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    private suspend fun fail(e: Exception) {
        Recorder.state.value = Recorder.state.value.copy(phase = if (mic == null) Phase.IDLE else Phase.RECORDING, error = e.message ?: e.toString())
        app.libraryChanged()
        if (mic == null && finisher?.isActive != true) withContext(Dispatchers.Main) { quit() }
    }

    /** Coupe les notifications pendant l'enregistrement, si l'autorisation est donnée. */
    private fun silence(on: Boolean) {
        val manager = getSystemService(NotificationManager::class.java)
        if (!manager.isNotificationPolicyAccessGranted) return
        val before = previousFilter
        if (on && before == null) {
            previousFilter = manager.currentInterruptionFilter
            manager.setInterruptionFilter(NotificationManager.INTERRUPTION_FILTER_PRIORITY)
        } else if (!on && before != null) {
            manager.setInterruptionFilter(before)
            previousFilter = null
        }
    }

    private fun keepAwake() {
        val lock = wakeLock ?: getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "magneto:record").also { it.setReferenceCounted(false); wakeLock = it }
        lock.acquire(12 * 60 * 60 * 1000L)
    }

    private fun foreground(type: Int) = startForeground(1, notification(type), type)

    private fun notify(type: Int) = getSystemService(NotificationManager::class.java).notify(1, notification(type))

    private fun notification(type: Int): Notification {
        val recording = type == ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
        val paused = mic?.paused == true
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val text = when {
            !recording -> R.string.waiting
            paused -> R.string.paused
            else -> R.string.recording
        }
        val builder = Notification.Builder(this, MagnetoApp.CHANNEL)
            .setSmallIcon(R.drawable.ic_note)
            .setColor(getColor(R.color.green))
            .setContentTitle(getString(text))
            .setContentIntent(open)
            .setOngoing(true)
            .setCategory(Notification.CATEGORY_SERVICE)
        if (recording) {
            if (!paused) builder.setUsesChronometer(true).setWhen(System.currentTimeMillis() - Recorder.state.value.ms)
            builder.addAction(action(if (paused) RESUME else PAUSE, if (paused) R.string.resume else R.string.pause))
            builder.addAction(action(MARK, R.string.mark))
            builder.addAction(action(STOP, R.string.stop))
        }
        return builder.build()
    }

    private fun action(name: String, label: Int): Notification.Action {
        val intent = PendingIntent.getService(this, 0, intent(this, name), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Action.Builder(Icon.createWithResource(this, R.drawable.ic_note), getString(label), intent).build()
    }

    /** Android 15 limite la durée des traitements : on s'arrête proprement, la suite se fera plus tard. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        if (mic != null) return
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        // Android peut arrêter le service : le son est déjà sur le disque et sera réparé au besoin.
        mic?.let { m ->
            m.close()
            runCatching { app.engine.stop() }
        }
        silence(false)
        wakeLock?.let { if (it.isHeld) it.release() }
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        private const val START = "start"
        private const val PAUSE = "pause"
        private const val RESUME = "resume"
        private const val MARK = "mark"
        private const val STOP = "stop"
        private const val FINISH = "finish"
        private val tried = java.util.Collections.synchronizedSet(mutableSetOf<String>())

        private fun intent(context: Context, action: String) = Intent(context, RecordService::class.java).setAction(action)

        fun start(context: Context) = ContextCompat.startForegroundService(context, intent(context, START))
        fun pause(context: Context) { context.startService(intent(context, PAUSE)) }
        fun resume(context: Context) { context.startService(intent(context, RESUME)) }
        fun mark(context: Context) { context.startService(intent(context, MARK)) }
        fun stop(context: Context) { context.startService(intent(context, STOP)) }

        fun finishPending(context: Context) {
            // Refusé par Android si l'app vient de passer en arrière-plan : ce sera pour le prochain lancement.
            runCatching { ContextCompat.startForegroundService(context, intent(context, FINISH)) }
        }
        private fun key(id: String, refine: Boolean) = "$id/$refine"

        fun retry(context: Context, id: String) {
            tried.remove(key(id, false))
            tried.remove(key(id, true))
            finishPending(context)
        }
    }
}

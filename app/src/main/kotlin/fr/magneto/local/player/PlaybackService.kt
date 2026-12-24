package fr.magneto.local.player

import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaController
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import fr.magneto.local.MainActivity
import java.io.File

/** Lecteur unique de l'app. À utiliser depuis le fil d'affichage. */
@OptIn(UnstableApi::class)
object Playback {
    private var player: ExoPlayer? = null
    private var link: ListenableFuture<MediaController>? = null
    private var focus: AudioFocusRequest? = null
    private var focusOwner: AudioManager? = null

    fun player(context: Context): ExoPlayer = player ?: ExoPlayer.Builder(context.applicationContext)
        .setAudioAttributes(speech(false), true)
        .setHandleAudioBecomingNoisy(true)
        .setSeekBackIncrementMs(10_000)
        .setSeekForwardIncrementMs(10_000)
        .build().also {
            player = it
            it.addListener(object : Player.Listener {
                override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                    if (!playWhenReady) dropFocus()
                    else if (it.audioAttributes.usage == C.USAGE_VOICE_COMMUNICATION) takeFocus(context.applicationContext)
                }
            })
        }

    fun open(context: Context, id: String, title: String, path: String, earpiece: Boolean, skipSilence: Boolean) {
        val player = player(context)
        if (player.currentMediaItem?.mediaId != id) {
            val item = MediaItem.Builder().setMediaId(id).setUri(Uri.fromFile(File(path)))
                .setMediaMetadata(MediaMetadata.Builder().setTitle(title).build()).build()
            player.setMediaItem(item)
            player.prepare()
        }
        val audio = context.getSystemService(AudioManager::class.java)
        val device = if (earpiece) audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS).find { it.type == AudioDeviceInfo.TYPE_BUILTIN_EARPIECE } else null
        // ExoPlayer refuse de gérer lui-même la priorité sonore d'un appel : on la demande à sa place.
        val call = device != null
        dropFocus()
        player.setAudioAttributes(speech(call), !call)
        if (call && player.playWhenReady) takeFocus(context.applicationContext)
        player.setPreferredAudioDevice(device)
        player.skipSilenceEnabled = skipSilence
        // Relie le lecteur à l'écran verrouillé et au casque.
        if (link == null) {
            val app = context.applicationContext
            link = MediaController.Builder(app, SessionToken(app, ComponentName(app, PlaybackService::class.java))).buildAsync()
        }
    }

    fun setSkipSilence(context: Context, on: Boolean) { player(context).skipSilenceEnabled = on }

    private fun takeFocus(context: Context) {
        if (focus != null) return
        val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
            .setAudioAttributes(
                android.media.AudioAttributes.Builder()
                    .setUsage(android.media.AudioAttributes.USAGE_VOICE_COMMUNICATION)
                    .setContentType(android.media.AudioAttributes.CONTENT_TYPE_SPEECH).build(),
            )
            .setOnAudioFocusChangeListener { change -> if (change < 0) player?.pause() }
            .build()
        val audio = context.getSystemService(AudioManager::class.java)
        if (audio.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            focus = request
            focusOwner = audio
        } else {
            player?.pause()
        }
    }

    private fun dropFocus() {
        focus?.let { focusOwner?.abandonAudioFocusRequest(it) }
        focus = null
    }

    fun close() {
        link?.let { MediaController.releaseFuture(it) }
        link = null
        player?.stop()
        dropFocus()
        player?.clearMediaItems()
    }

    private fun speech(call: Boolean) = AudioAttributes.Builder()
        .setUsage(if (call) C.USAGE_VOICE_COMMUNICATION else C.USAGE_MEDIA)
        .setContentType(C.AUDIO_CONTENT_TYPE_SPEECH).build()
}

/** Garde la lecture active écran éteint. */
class PlaybackService : MediaSessionService() {
    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        session = MediaSession.Builder(this, Playback.player(this)).setSessionActivity(open).build()
    }

    /** Seule cette app et le système peuvent piloter la lecture. */
    @OptIn(UnstableApi::class)
    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? =
        session.takeIf { controllerInfo.packageName == packageName || controllerInfo.isTrusted }

    override fun onDestroy() {
        session?.release()
        session = null
        super.onDestroy()
    }
}

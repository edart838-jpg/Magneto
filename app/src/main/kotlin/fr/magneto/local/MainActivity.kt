package fr.magneto.local

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.core.content.ContextCompat
import fr.magneto.local.library.LibraryScreen
import fr.magneto.local.library.TrashScreen
import fr.magneto.local.player.Playback
import fr.magneto.local.player.PlayerScreen
import fr.magneto.local.record.LiveState
import fr.magneto.local.record.Phase
import fr.magneto.local.record.RecordScreen
import fr.magneto.local.record.RecordService
import fr.magneto.local.record.Recorder
import fr.magneto.local.settings.SettingsScreen
import fr.magneto.local.ui.ConfirmDialog
import fr.magneto.local.ui.MagnetoTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(SystemBarStyle.dark(0), SystemBarStyle.dark(0))
        super.onCreate(savedInstanceState)
        if (savedInstanceState == null && Recorder.state.value.phase in listOf(Phase.IDLE, Phase.SAVED)) app.recover()
        setContent {
            MagnetoTheme { Surface(Modifier.fillMaxSize(), color = Color.Black) { Root() } }
        }
    }
}

private const val LIBRARY = "library"
private const val SETTINGS = "settings"
private const val TRASH = "trash"

@Composable
private fun Root() {
    val context = LocalContext.current
    val live by Recorder.state.collectAsState()
    var screen by rememberSaveable { mutableStateOf(LIBRARY) }
    var justSaved by remember { mutableStateOf<String?>(null) }
    var refused by remember { mutableStateOf(false) }

    val permissions = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { granted ->
        if (granted[Manifest.permission.RECORD_AUDIO] == true) RecordService.start(context) else refused = true
    }
    fun record() {
        Playback.close()
        val wanted = mutableListOf(Manifest.permission.RECORD_AUDIO)
        if (Build.VERSION.SDK_INT >= 33) wanted += Manifest.permission.POST_NOTIFICATIONS
        // Les notifications sont facultatives : seul le micro bloque.
        val missing = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED
        if (missing) permissions.launch(wanted.toTypedArray()) else RecordService.start(context)
    }

    LaunchedEffect(live.phase) {
        val id = live.id
        if (live.phase == Phase.SAVED && id != null) {
            justSaved = id
            screen = id
            Recorder.state.value = LiveStateIdle
        }
    }

    when {
        live.phase == Phase.RECORDING || live.phase == Phase.PAUSED || live.phase == Phase.SAVING -> RecordScreen()
        screen == LIBRARY -> LibraryScreen(onOpen = { justSaved = null; screen = it }, onRecord = ::record, onSettings = { screen = SETTINGS })
        screen == SETTINGS -> {
            BackHandler { screen = LIBRARY }
            SettingsScreen(onBack = { screen = LIBRARY }, onTrash = { screen = TRASH })
        }
        screen == TRASH -> {
            BackHandler { screen = SETTINGS }
            TrashScreen { screen = SETTINGS }
        }
        else -> {
            val back = { screen = LIBRARY }
            BackHandler(onBack = back)
            PlayerScreen(screen, askName = justSaved == screen && context.app.settings.nameAtEnd, onBack = back)
        }
    }

    val error = live.error
    if (live.phase == Phase.IDLE && error != null) {
        ConfirmDialog(stringResource(R.string.error, error), stringResource(R.string.ok), { Recorder.state.value = LiveStateIdle }) { Recorder.state.value = LiveStateIdle }
    }
    if (refused) ConfirmDialog(stringResource(R.string.mic_needed), stringResource(R.string.open_settings), { refused = false }) {
        refused = false
        context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
    }
}

private val LiveStateIdle = LiveState()

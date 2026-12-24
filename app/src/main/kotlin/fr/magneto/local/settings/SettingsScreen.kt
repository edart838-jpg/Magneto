package fr.magneto.local.settings

import android.app.NotificationManager
import android.content.Intent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import fr.magneto.local.R
import fr.magneto.local.app
import fr.magneto.local.ui.Card
import fr.magneto.local.ui.Header
import fr.magneto.local.ui.Section
import fr.magneto.local.ui.SwitchRow
import fr.magneto.local.ui.Tone
import fr.magneto.local.ui.ValueRow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun SettingsScreen(onBack: () -> Unit, onTrash: () -> Unit) {
    val context = LocalContext.current
    val app = context.app
    val s = app.settings
    val version by app.libraryVersion.collectAsState()
    var deleted by remember { mutableIntStateOf(0) }
    LaunchedEffect(version) { deleted = withContext(Dispatchers.IO) { app.engine.list("", trash = true).size } }

    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 16.dp)) {
        Header(stringResource(R.string.settings), onBack)
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
            Section(stringResource(R.string.ai))
            Card {
                SwitchRow(stringResource(R.string.set_text), stringResource(R.string.set_text_note), s.transcribe) { s.transcribe = it }
                if (s.transcribe) {
                    SwitchRow(stringResource(R.string.set_voices), stringResource(R.string.set_voices_note), s.voices) { s.voices = it }
                    ValueRow(stringResource(R.string.language), stringResource(if (s.english) R.string.english else R.string.french)) { s.english = !s.english }
                }
            }
            Section(stringResource(R.string.sound))
            Card {
                SwitchRow(stringResource(R.string.quiet), checked = s.quiet) { on ->
                    s.quiet = on
                    // Android demande une autorisation à part pour couper les notifications.
                    val manager = context.getSystemService(NotificationManager::class.java)
                    if (on && !manager.isNotificationPolicyAccessGranted) {
                        runCatching { context.startActivity(Intent(android.provider.Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS)) }
                    }
                }
                SwitchRow(stringResource(R.string.name_at_end), checked = s.nameAtEnd) { s.nameAtEnd = it }
                SwitchRow(stringResource(R.string.earpiece), checked = s.earpiece) { s.earpiece = it }
                ValueRow(stringResource(R.string.format), if (s.wav) "WAV" else "M4A") { s.wav = !s.wav }
                if (!s.wav) ValueRow(stringResource(R.string.quality), stringResource(if (s.highQuality) R.string.high else R.string.normal)) { s.highQuality = !s.highQuality }
            }
            Section(stringResource(R.string.display))
            Card { SwitchRow(stringResource(R.string.reduced), checked = s.reducedEffects) { s.reducedEffects = it } }
            Section(stringResource(R.string.data))
            Card {
                ValueRow(stringResource(R.string.recently_deleted), deleted.toString(), onTrash)
                Row(Modifier.padding(18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(painterResource(R.drawable.ic_lock), null, Modifier.size(22.dp), Tone.Mint)
                    Text(stringResource(R.string.privacy), color = Tone.Soft, fontSize = 14.sp)
                }
            }
            Text(stringResource(R.string.licences), Modifier.padding(14.dp), color = Tone.Muted, fontSize = 12.sp, lineHeight = 17.sp)
        }
    }
}

package fr.magneto.local.record

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import fr.magneto.local.R
import fr.magneto.local.app
import fr.magneto.local.ui.Card
import fr.magneto.local.ui.RoundAction
import fr.magneto.local.ui.Tone
import fr.magneto.local.ui.clock
import fr.magneto.local.ui.reducedEffects

@Composable
fun RecordScreen() {
    val live by Recorder.state.collectAsState()
    val context = LocalContext.current
    val settings = context.app.settings
    val paused = live.phase == Phase.PAUSED
    val saving = live.phase == Phase.SAVING

    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Spacer(Modifier.height(16.dp))
        // Chiffres de largeur fixe : l'heure ne tremble pas.
        Text(clock(live.ms), color = Tone.Text, style = TextStyle(fontSize = 60.sp, fontWeight = FontWeight.Light, fontFeatureSettings = "tnum"))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Box(Modifier.size(8.dp).background(if (live.phase == Phase.RECORDING) Tone.Mint else Tone.Muted, CircleShape))
            val quality = stringResource(if (settings.wav || settings.highQuality) R.string.high_quality else R.string.normal_quality)
            val status = when {
                saving -> stringResource(R.string.finishing)
                paused -> stringResource(R.string.paused)
                else -> stringResource(R.string.recording) + ", " + quality
            }
            Text(status, color = Tone.Muted, fontSize = 14.sp)
        }
        NeonWave(Modifier.fillMaxWidth().height(212.dp), live, reducedEffects())
        Transcript(live, Modifier.weight(1f))
        Row(Modifier.fillMaxWidth().padding(vertical = 20.dp, horizontal = 12.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.Top) {
            val markLabel = if (live.marks.isEmpty()) stringResource(R.string.mark) else stringResource(R.string.mark_n, live.marks.size)
            Labelled(markLabel) { RoundAction(R.drawable.ic_flag, stringResource(R.string.mark)) { RecordService.mark(context) } }
            val stop = stringResource(R.string.stop)
            Labelled(stop) {
                Box(
                    Modifier.size(76.dp).clip(CircleShape).background(Tone.Green)
                        .clickable(enabled = !saving, role = Role.Button) { RecordService.stop(context) }
                        .semantics { contentDescription = stop },
                    contentAlignment = Alignment.Center,
                ) { Box(Modifier.size(26.dp).background(Color.White, RoundedCornerShape(7.dp))) }
            }
            val pause = stringResource(if (paused) R.string.resume else R.string.pause)
            Labelled(pause) {
                RoundAction(if (paused) R.drawable.ic_record else R.drawable.ic_pause, pause, tint = if (paused) Tone.Mint else Tone.Text) {
                    if (paused) RecordService.resume(context) else RecordService.pause(context)
                }
            }
        }
    }
}

@Composable
private fun Labelled(label: String, content: @Composable () -> Unit) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(Modifier.height(76.dp), contentAlignment = Alignment.Center) { content() }
        Text(label, color = Tone.Soft, fontSize = 13.sp)
    }
}

@Composable
private fun Transcript(live: LiveState, modifier: Modifier) {
    val context = LocalContext.current
    val list = rememberLazyListState()
    val voices = live.lines.map { it.voice }.distinct().size
    val named = voices > 1
    LaunchedEffect(live.lines.size, live.partial) {
        // On suit le texte, sauf si la personne remonte pour relire.
        if (!list.isScrollInProgress) list.scrollToItem(live.lines.size)
    }
    Card(modifier) {
        Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 16.dp, bottom = 8.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.live_text), Modifier.semantics { heading() }, fontSize = 17.sp, fontWeight = FontWeight.Medium)
            if (named) Text(pluralStringResource(R.plurals.voices, voices, voices), color = Tone.Muted, fontSize = 13.sp)
        }
        LazyColumn(Modifier.fillMaxWidth().weight(1f).padding(horizontal = 20.dp), list, verticalArrangement = Arrangement.spacedBy(4.dp, Alignment.Bottom)) {
            itemsIndexed(live.lines) { i, line ->
                Column {
                    if (named && live.lines.getOrNull(i - 1)?.voice != line.voice) {
                        Text(stringResource(R.string.voice_n, line.voice + 1), Modifier.padding(top = 8.dp), color = Tone.voice(line.voice), fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    }
                    Text(line.text, color = Tone.Text, fontSize = 16.sp, lineHeight = 23.sp)
                }
            }
            item {
                val error = live.error
                val (text, color) = when {
                    !live.transcribe -> stringResource(R.string.text_off) to Tone.Muted
                    error != null -> stringResource(R.string.error, error) to Tone.Flag
                    live.partial.isNotEmpty() -> live.partial to Tone.Mint
                    !live.modelReady -> stringResource(R.string.loading_model) to Tone.Muted
                    live.lines.isEmpty() -> stringResource(R.string.listening) to Tone.Muted
                    else -> "" to Tone.Muted
                }
                Text(text, color = color, fontSize = 16.sp, lineHeight = 23.sp)
            }
        }
        HorizontalDivider(Modifier.padding(horizontal = 20.dp), color = Tone.Line)
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 14.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(if (context.app.settings.english) R.string.english else R.string.french), color = Tone.Soft, fontSize = 14.sp)
            if (live.modelReady && live.lagMs > 6000) {
                Text(stringResource(R.string.late, (live.lagMs / 1000).toInt()), color = Tone.Muted, fontSize = 13.sp)
            } else {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Icon(painterResource(R.drawable.ic_lock), null, Modifier.size(15.dp), Tone.Muted)
                    Text(stringResource(R.string.on_device), color = Tone.Muted, fontSize = 13.sp)
                }
            }
        }
    }
}

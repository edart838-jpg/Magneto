package fr.magneto.local.player

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import fr.magneto.local.R
import fr.magneto.local.app
import fr.magneto.local.engine.Detail
import fr.magneto.local.engine.Progress
import fr.magneto.local.engine.Turn
import fr.magneto.local.export.ExportFormat
import fr.magneto.local.export.Share
import fr.magneto.local.library.statusText
import fr.magneto.local.record.RecordService
import fr.magneto.local.ui.Card
import fr.magneto.local.ui.Chip
import fr.magneto.local.ui.Header
import fr.magneto.local.ui.IconAction
import fr.magneto.local.ui.NameDialog
import fr.magneto.local.ui.RoundAction
import fr.magneto.local.ui.Tone
import fr.magneto.local.ui.clock
import fr.magneto.local.ui.reducedEffects
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun PlayerScreen(id: String, askName: Boolean, onBack: () -> Unit) {
    val context = LocalContext.current
    val app = context.app
    val settings = app.settings
    val version by app.libraryVersion.collectAsState()
    var detail by remember { mutableStateOf<Detail?>(null) }
    var progress by remember { mutableStateOf<Progress?>(null) }
    var naming by remember { mutableStateOf(askName) }
    var renaming by remember { mutableStateOf<Int?>(null) }
    var exporting by remember { mutableStateOf(false) }

    LaunchedEffect(version) {
        val loaded = withContext(Dispatchers.IO) { runCatching { app.engine.detail(id) }.getOrNull() }
        if (loaded == null) { onBack(); return@LaunchedEffect }
        detail = loaded
        do {
            progress = withContext(Dispatchers.IO) { app.engine.progress().find { it.id == id } }
            delay(500)
        } while (progress != null)
    }
    val d = detail ?: return
    val r = d.recording

    val player = remember { Playback.player(context) }
    var position by remember { mutableLongStateOf(0L) }
    var playing by remember { mutableStateOf(false) }
    var speed by remember { mutableFloatStateOf(player.playbackParameters.speed) }
    LaunchedEffect(id) {
        if (r.status == "broken" || r.status == "recording") return@LaunchedEffect
        val path = withContext(Dispatchers.IO) { app.engine.audioPath(id) }
        Playback.open(context, id, r.title, path, settings.earpiece, settings.skipSilence)
        while (true) {
            position = player.currentPosition
            playing = player.isPlaying
            delay(if (playing) 60 else 200)
        }
    }
    fun seek(ms: Long) {
        position = ms.coerceIn(0, r.durationMs)
        player.seekTo(position)
    }

    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 16.dp)) {
        Header("", onBack) {
            IconAction(R.drawable.ic_share, stringResource(R.string.export)) { exporting = true }
            IconAction(R.drawable.ic_trash, stringResource(R.string.delete)) {
                Playback.close()
                app.background { app.engine.trash(id); app.libraryChanged() }
                onBack()
            }
        }
        val rename = stringResource(R.string.rename)
        Text(r.title, Modifier.padding(horizontal = 8.dp).clickable(onClickLabel = rename, role = Role.Button) { naming = true }, fontSize = 27.sp, lineHeight = 34.sp)
        Text(details(d), Modifier.padding(start = 8.dp, top = 2.dp, bottom = 10.dp), color = Tone.Muted, fontSize = 14.sp)
        statusText(r.copy(preview = d.turns.firstOrNull()?.text.orEmpty()), progress)?.let { text ->
            Row(Modifier.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(text, Modifier.weight(1f), color = Tone.Mint, fontSize = 14.sp)
                if ((r.status == "error" || r.status == "refine") && progress == null) TextButton(onClick = { RecordService.retry(context, id) }) { Text(stringResource(R.string.retry)) }
            }
        }
        Summary(d)
        Transcript(d, position, Modifier.weight(1f), onVoice = { renaming = it }, onSeek = ::seek)
        Peaks(d, position)
        val label = stringResource(R.string.position)
        Slider(
            value = position.toFloat(), onValueChange = { seek(it.toLong()) }, valueRange = 0f..maxOf(1f, r.durationMs.toFloat()),
            modifier = Modifier.height(32.dp).semantics { contentDescription = label },
            colors = SliderDefaults.colors(thumbColor = Tone.Mint, activeTrackColor = Tone.Mint, inactiveTrackColor = Tone.Off),
        )
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(clock(position), color = Tone.Soft, fontSize = 13.sp)
            Text(clock(r.durationMs), color = Tone.Soft, fontSize = 13.sp)
        }
        Row(Modifier.fillMaxWidth().padding(vertical = 12.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            TextControl(if (speed == 1f) "1×" else if (speed == 1.5f) "1,5×" else "2×", stringResource(R.string.speed), Tone.Text) {
                speed = if (speed == 1f) 1.5f else if (speed == 1.5f) 2f else 1f
                player.setPlaybackSpeed(speed)
            }
            TextControl("−10", stringResource(R.string.back_10), Tone.Text, Tone.Raised) { seek(position - 10_000) }
            RoundAction(if (playing) R.drawable.ic_pause else R.drawable.ic_play, stringResource(if (playing) R.string.pause else R.string.play), 76, Tone.Green, Color.White) {
                if (playing) player.pause() else {
                    if (position >= r.durationMs - 200) seek(0)
                    player.play()
                }
            }
            TextControl("+10", stringResource(R.string.forward_10), Tone.Text, Tone.Raised) { seek(position + 10_000) }
            val skip = stringResource(R.string.skip_silence)
            TextControl(skip, skip, if (settings.skipSilence) Tone.Mint else Tone.Muted) {
                settings.skipSilence = !settings.skipSilence
                Playback.setSkipSilence(context, settings.skipSilence)
            }
        }
    }

    if (naming) NameDialog(stringResource(R.string.title), r.title, false, { naming = false }) { name ->
        naming = false
        app.background { app.engine.rename(id, name); app.libraryChanged() }
    }
    renaming?.let { voice ->
        NameDialog(stringResource(R.string.voice_name), d.voices[voice], true, { renaming = null }) { name ->
            renaming = null
            app.background { app.engine.renameVoice(id, voice, name); app.libraryChanged() }
        }
    }
    if (exporting) ExportDialog(d) { exporting = false }
}

@Composable
private fun details(d: Detail): String {
    val r = d.recording
    val date = java.text.DateFormat.getDateTimeInstance(java.text.DateFormat.MEDIUM, java.text.DateFormat.SHORT).format(java.util.Date(r.createdMs))
    return "$date · ${r.format.uppercase()} · ${android.text.format.Formatter.formatShortFileSize(LocalContext.current, r.size)}"
}

/** Résumé, visible seulement si un analyseur est branché dans le moteur. */
@Composable
private fun Summary(d: Detail) {
    val app = LocalContext.current.app
    val analyzer = remember { app.engine.analyzers().firstOrNull() }
    if (d.summary != null) {
        Card(Modifier.padding(vertical = 8.dp)) {
            Text(stringResource(R.string.summary), Modifier.padding(start = 16.dp, top = 12.dp), color = Tone.Mint, fontSize = 13.sp, fontWeight = FontWeight.Medium)
            Text(d.summary, Modifier.padding(16.dp), fontSize = 15.sp, lineHeight = 21.sp)
        }
    } else if (analyzer != null && d.turns.isNotEmpty()) {
        TextButton(onClick = { app.background { app.engine.analyze(d.recording.id, analyzer.id); app.libraryChanged() } }) { Text(stringResource(R.string.summarize)) }
    }
}

@Composable
private fun Transcript(d: Detail, position: Long, modifier: Modifier, onVoice: (Int) -> Unit, onSeek: (Long) -> Unit) {
    val list = rememberLazyListState()
    val current = d.turns.indexOfLast { it.startMs <= position }
    LaunchedEffect(current) {
        if (current >= 0 && !list.isScrollInProgress) list.animateScrollToItem(maxOf(0, current - 1))
    }
    LazyColumn(modifier.fillMaxWidth(), list, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        itemsIndexed(d.turns) { i, turn ->
            val active = i == current && position <= turn.endMs + 1500
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(if (active) Tone.Active else Color.Transparent)
                    .clickable { onSeek(turn.startMs) }.padding(horizontal = 14.dp, vertical = 8.dp),
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (d.voices.size > 1) {
                        val rename = stringResource(R.string.voice_name)
                        Text(
                            d.voices[turn.voice], Modifier.clickable(onClickLabel = rename, role = Role.Button) { onVoice(turn.voice) }.padding(vertical = 4.dp),
                            color = Tone.voice(turn.voice), fontSize = 13.sp, fontWeight = FontWeight.Medium,
                        )
                    }
                    Text(clock(turn.startMs), color = Tone.Muted, fontSize = 13.sp)
                }
                if (active) SpokenText(turn, position) else Text(turn.text, color = Tone.Soft, fontSize = 16.sp, lineHeight = 23.sp)
            }
        }
    }
}

/** Le mot entendu est en vert. */
@Composable
private fun SpokenText(turn: Turn, position: Long) {
    val word = turn.words.indexOfLast { it.startMs <= position }
    val text = remember(turn, word) {
        buildAnnotatedString {
            turn.words.forEachIndexed { i, w ->
                if (i > 0) append(' ')
                if (i == word) withStyle(SpanStyle(color = Tone.Mint)) { append(w.text) } else append(w.text)
            }
        }
    }
    Text(text, color = Color.White, fontSize = 16.sp, lineHeight = 23.sp)
}

/** Onde de tout l'enregistrement. Un halo discret marque la position, comme à l'enregistrement. */
@Composable
private fun Peaks(d: Detail, position: Long) {
    val reduced = reducedEffects()
    Canvas(Modifier.fillMaxWidth().padding(top = 8.dp).height(52.dp)) {
        val step = 6.dp.toPx()
        val count = (size.width / step).toInt().coerceAtLeast(1)
        val duration = maxOf(1L, d.recording.durationMs)
        val at = size.width * position / duration
        for (i in 0 until count) {
            val from = d.peaks.size * i / count
            val to = maxOf(from + 1, d.peaks.size * (i + 1) / count)
            var peak = 0
            for (k in from until minOf(to, d.peaks.size)) peak = maxOf(peak, d.peaks[k])
            val h = maxOf(4.dp.toPx(), size.height * peak / 255f)
            val x = i * step
            drawRoundRect(if (x <= at) Tone.Mint else Tone.Off, Offset(x, (size.height - h) / 2), Size(3.dp.toPx(), h), CornerRadius(1.5.dp.toPx()))
        }
        for (mark in d.marks) {
            val x = size.width * mark / duration
            drawCircle(Tone.Flag, 3.dp.toPx(), Offset(x, 3.dp.toPx()))
        }
        if (!reduced) for (k in 3 downTo 1) drawLine(Tone.Mint.copy(alpha = 0.10f), Offset(at, 0f), Offset(at, size.height), (k * 4).dp.toPx())
        drawLine(Color.White, Offset(at, 0f), Offset(at, size.height), 2.dp.toPx())
    }
}

@Composable
private fun TextControl(text: String, label: String, color: Color, background: Color = Color.Transparent, onClick: () -> Unit) {
    Box(
        Modifier.heightIn(min = 56.dp).clip(RoundedCornerShape(28.dp)).background(background)
            .clickable(onClickLabel = label, role = Role.Button, onClick = onClick).padding(horizontal = 14.dp),
        contentAlignment = Alignment.Center,
    ) {
        // Deux mots passent sur deux lignes pour tenir dans la barre.
        Text(text.replace(' ', '\n'), color = color, fontSize = if (text.length > 4) 13.sp else 16.sp, lineHeight = 17.sp, textAlign = TextAlign.Center)
    }
}

@Composable
private fun ExportDialog(d: Detail, onDone: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val r = d.recording
    val formats = ExportFormat.entries.filter { it == ExportFormat.AUDIO || d.turns.isNotEmpty() }
    var format by remember { mutableStateOf(ExportFormat.AUDIO) }
    var error by remember { mutableStateOf<String?>(null) }
    fun run(work: () -> Unit) {
        scope.launch {
            val failure = withContext(Dispatchers.IO) { runCatching(work).exceptionOrNull() }
            if (failure == null) onDone() else error = failure.message ?: failure.toString()
        }
    }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(format.mimeFor(r))) { uri ->
        if (uri != null) run { Share.save(context, r, format, uri) }
    }
    AlertDialog(
        onDismissRequest = onDone,
        title = { Text(stringResource(R.string.export)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                for (pair in formats.chunked(2)) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (f in pair) Chip(f.label(r), format == f) { format = f }
                }
                error?.let { Text(stringResource(R.string.error, it), color = Tone.Flag, fontSize = 14.sp) }
            }
        },
        confirmButton = { TextButton(onClick = { picker.launch(Share.fileName(r, format)) }) { Text(stringResource(R.string.save)) } },
        dismissButton = {
            TextButton(onClick = {
                run { context.startActivity(Share.intent(context, r, format)) }
            }) { Text(stringResource(R.string.share)) }
        },
    )
}

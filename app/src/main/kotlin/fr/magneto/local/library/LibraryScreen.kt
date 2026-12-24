package fr.magneto.local.library

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import fr.magneto.local.R
import fr.magneto.local.app
import fr.magneto.local.engine.Progress
import fr.magneto.local.engine.Recording
import fr.magneto.local.ui.Card
import fr.magneto.local.ui.Chip
import fr.magneto.local.ui.ConfirmDialog
import fr.magneto.local.ui.Header
import fr.magneto.local.ui.IconAction
import fr.magneto.local.ui.Tone
import fr.magneto.local.ui.clock
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import java.text.DateFormat
import java.util.Date

@Composable
fun LibraryScreen(onOpen: (String) -> Unit, onRecord: () -> Unit, onSettings: () -> Unit) {
    val app = LocalContext.current.app
    val version by app.libraryVersion.collectAsState()
    var query by rememberSaveable { mutableStateOf("") }
    var filter by rememberSaveable { mutableIntStateOf(0) }
    var all by remember { mutableStateOf<List<Recording>?>(null) }
    var progress by remember { mutableStateOf<List<Progress>>(emptyList()) }

    LaunchedEffect(version, query) {
        if (query.isNotEmpty()) delay(120) // laisse finir la frappe
        all = withContext(Dispatchers.IO) { app.engine.list(query) }
        do {
            progress = withContext(Dispatchers.IO) { app.engine.progress() }
            delay(700)
        } while (progress.isNotEmpty())
    }
    val shown = all?.filter { filter == 0 || it.transcribe == (filter == 1) }

    Box(Modifier.fillMaxSize().safeDrawingPadding()) {
        Column(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
            Row(Modifier.fillMaxWidth().padding(top = 8.dp, start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.recordings), Modifier.weight(1f).semantics { heading() }, fontSize = 32.sp)
                IconAction(R.drawable.ic_settings, stringResource(R.string.settings), onClick = onSettings)
            }
            SearchField(query) { query = it }
            Row(Modifier.padding(vertical = 14.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(R.string.all, R.string.with_text, R.string.audio_only).forEachIndexed { i, label ->
                    Chip(stringResource(label), filter == i) { filter = i }
                }
            }
            LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp), contentPadding = PaddingValues(bottom = 130.dp)) {
                items(shown.orEmpty(), key = { it.id }) { r -> RecordingCard(r, progress.find { it.id == r.id }) { onOpen(r.id) } }
                if (shown?.isEmpty() == true) item {
                    val filtered = query.isNotBlank() || filter != 0
                    Text(stringResource(if (filtered) R.string.no_match else R.string.empty), Modifier.fillMaxWidth().padding(48.dp), color = Tone.Muted, fontSize = 16.sp, textAlign = TextAlign.Center)
                }
            }
        }
        val label = stringResource(R.string.new_recording)
        Box(
            Modifier.align(Alignment.BottomCenter).padding(bottom = 24.dp).size(84.dp).clip(CircleShape).background(Color.Black)
                .border(3.dp, Tone.Mint, CircleShape).clickable(role = Role.Button, onClick = onRecord).semantics { contentDescription = label },
            contentAlignment = Alignment.Center,
        ) { Box(Modifier.size(66.dp).background(Tone.Green, CircleShape)) }
    }
}

@Composable
private fun SearchField(value: String, onChange: (String) -> Unit) {
    val hint = stringResource(R.string.search)
    BasicTextField(
        value = value, onValueChange = onChange, singleLine = true,
        modifier = Modifier.padding(top = 12.dp).fillMaxWidth().semantics { contentDescription = hint },
        textStyle = TextStyle(color = Tone.Text, fontSize = 16.sp), cursorBrush = SolidColor(Tone.Mint),
        decorationBox = { field ->
            Row(
                Modifier.fillMaxWidth().height(48.dp).background(Tone.Card, RoundedCornerShape(24.dp)).padding(horizontal = 18.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(painterResource(R.drawable.ic_search), null, Modifier.size(20.dp), Tone.Muted)
                Box(Modifier.weight(1f)) {
                    if (value.isEmpty()) Text(hint, color = Tone.Muted, fontSize = 16.sp)
                    field()
                }
            }
        },
    )
}

@Composable
fun RecordingCard(r: Recording, progress: Progress?, onClick: () -> Unit) {
    Card(Modifier.clickable(role = Role.Button, onClick = onClick)) {
        Column(Modifier.padding(horizontal = 18.dp, vertical = 14.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(r.title, Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(clock(r.durationMs), color = Tone.Soft, fontSize = 14.sp)
            }
            val status = statusText(r, progress)
            Text(status ?: r.preview, color = if (status != null) Tone.Mint else Tone.Soft, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val date = DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(r.createdMs))
            val voices = if (r.voices > 0) " · " + pluralStringResource(R.plurals.voices, r.voices, r.voices) else ""
            Text(date + voices, color = Tone.Muted, fontSize = 13.sp)
        }
    }
}

/** Ce qui se passe pour cet enregistrement, ou `null` s'il est prêt et a du texte. */
@Composable
fun statusText(r: Recording, progress: Progress?): String? {
    val percent = ((progress?.progress ?: 0f) * 100).toInt().coerceIn(0, 100)
    return when {
        r.status == "broken" -> stringResource(R.string.broken)
        progress?.stage == "voices" -> stringResource(R.string.finishing_voices, percent)
        progress?.stage == "precise" -> stringResource(R.string.finishing_precise, percent)
        progress != null -> stringResource(R.string.finishing_text, percent)
        r.status == "recording" -> stringResource(R.string.recording)
        r.status == "processing" -> stringResource(R.string.waiting)
        r.status == "error" -> stringResource(R.string.failed)
        r.status == "refine" -> stringResource(R.string.waiting_precise)
        !r.transcribe -> stringResource(R.string.no_text)
        r.preview.isEmpty() && r.voices == 0 -> stringResource(R.string.no_speech)
        else -> null
    }
}

@Composable
fun TrashScreen(onBack: () -> Unit) {
    val app = LocalContext.current.app
    val version by app.libraryVersion.collectAsState()
    var items by remember { mutableStateOf<List<Recording>>(emptyList()) }
    var erase by remember { mutableStateOf<List<Recording>?>(null) }
    LaunchedEffect(version) { items = withContext(Dispatchers.IO) { app.engine.list("", trash = true) } }

    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 16.dp)) {
        Header(stringResource(R.string.recently_deleted), onBack) {
            if (items.isNotEmpty()) TextButton(onClick = { erase = items }) { Text(stringResource(R.string.erase_all)) }
        }
        Text(stringResource(if (items.isEmpty()) R.string.trash_empty else R.string.trash_note), Modifier.padding(14.dp), color = Tone.Muted, fontSize = 14.sp)
        LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            items(items, key = { it.id }) { r ->
                Card {
                    Row(Modifier.padding(start = 18.dp, end = 8.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(r.title, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(clock(r.durationMs), color = Tone.Muted, fontSize = 13.sp)
                        }
                        TextButton(onClick = { app.background { app.engine.restore(r.id); app.libraryChanged() } }) { Text(stringResource(R.string.restore)) }
                        IconAction(R.drawable.ic_trash, stringResource(R.string.erase), Tone.Soft) { erase = listOf(r) }
                    }
                }
            }
        }
    }
    erase?.let { chosen ->
        ConfirmDialog(stringResource(R.string.erase_question), stringResource(R.string.erase), { erase = null }) {
            erase = null
            app.background { chosen.forEach { app.engine.purge(it.id) }; app.libraryChanged() }
        }
    }
}

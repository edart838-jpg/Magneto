package fr.magneto.local.export

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import fr.magneto.local.app
import fr.magneto.local.engine.Recording
import java.io.File

enum class ExportFormat(val extension: String, val mime: String) {
    AUDIO("", ""), TXT("txt", "text/plain"), SRT("srt", "application/x-subrip"), JSON("json", "application/json");

    fun extensionFor(r: Recording) = if (this == AUDIO) r.format else extension
    fun mimeFor(r: Recording) = if (this != AUDIO) mime else if (r.format == "wav") "audio/x-wav" else "audio/mp4"
    fun label(r: Recording) = extensionFor(r).uppercase()
}

object Share {
    fun fileName(r: Recording, format: ExportFormat): String {
        val safe = r.title.map { if (it.isLetterOrDigit() || it in " -_.") it else ' ' }.joinToString("")
            .replace(Regex(" +"), " ").trim(' ', '.').take(80).ifEmpty { "enregistrement" }
        return safe + "." + format.extensionFor(r)
    }

    private fun prepare(context: Context, r: Recording, format: ExportFormat): File {
        val dir = File(context.cacheDir, "export")
        dir.deleteRecursively()
        dir.mkdirs()
        val file = File(dir, fileName(r, format))
        val engine = context.app.engine
        if (format == ExportFormat.AUDIO) File(engine.audioPath(r.id)).copyTo(file, overwrite = true)
        else engine.export(r.id, format.extension, file.path)
        return file
    }

    /** Copie vers l'endroit choisi par la personne. */
    fun save(context: Context, r: Recording, format: ExportFormat, target: Uri) {
        val file = prepare(context, r, format)
        val output = context.contentResolver.openOutputStream(target, "wt") ?: throw IllegalStateException("destination refusée")
        output.use { out -> file.inputStream().use { it.copyTo(out) } }
        file.delete()
    }

    fun intent(context: Context, r: Recording, format: ExportFormat): Intent {
        val uri = FileProvider.getUriForFile(context, context.packageName + ".files", prepare(context, r, format))
        val send = Intent(Intent.ACTION_SEND).setType(format.mimeFor(r)).putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = android.content.ClipData.newRawUri(null, uri)
        return Intent.createChooser(send, null)
    }
}

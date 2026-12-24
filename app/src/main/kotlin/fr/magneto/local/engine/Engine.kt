package fr.magneto.local.engine

import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

data class Recording(
    val id: String, val title: String, val createdMs: Long, val durationMs: Long, val format: String,
    val language: String, val transcribe: Boolean, val status: String, val size: Long, val voices: Int, val preview: String,
)
data class Word(val text: String, val startMs: Long, val endMs: Long)
data class Turn(val voice: Int, val startMs: Long, val endMs: Long, val text: String, val words: List<Word>)
data class Detail(
    val recording: Recording, val turns: List<Turn>, val voices: List<String>,
    val peaks: IntArray, val marks: List<Long>, val summary: String?,
)
data class Line(val voice: Int, val startMs: Long, val text: String)
data class Snapshot(
    val state: String, val id: String?, val ms: Long, val marks: List<Long>, val lines: List<Line>,
    val partial: String, val lagMs: Long, val modelReady: Boolean, val error: String?,
)
data class Progress(val id: String, val stage: String, val progress: Float)
data class Pending(val id: String, val language: String, val voices: Boolean, val refine: Boolean)
data class Analyzer(val id: String, val name: String)

/** Accès typé au moteur. Les appels lisent le disque : à faire hors du fil d'affichage. */
class Engine(dir: String) {
    private val handle = Native.open(dir)

    private fun call(name: String, vararg args: Pair<String, Any>): Any? {
        val request = JSONObject().put("do", name)
        for ((key, value) in args) request.put(key, value)
        return JSONTokener(Native.call(handle, request.toString())).nextValue()
    }

    fun start(id: String, title: String, createdMs: Long, language: String, format: String, rate: Int, transcribe: Boolean, voices: Boolean) {
        call("start", "id" to id, "title" to title, "created_ms" to createdMs, "language" to language,
            "format" to format, "rate" to rate, "transcribe" to transcribe, "diarize" to voices)
    }
    fun pcm(data: ShortArray, length: Int) = Native.pushPcm(handle, data, length)
    fun aac(frame: ByteArray, length: Int) = Native.pushAac(handle, frame, length)
    fun pause() { call("pause") }
    fun resume() { call("resume") }
    fun mark() { call("mark") }
    fun stop(): String = call("stop") as String

    fun snapshot(from: Int): Snapshot {
        val o = call("snapshot", "from" to from) as JSONObject
        return Snapshot(
            state = o.getString("state"), id = o.text("id"), ms = o.getLong("ms"),
            marks = o.getJSONArray("marks").longs(),
            lines = o.getJSONArray("lines").objects { Line(it.getInt("speaker"), it.getLong("start_ms"), it.getString("text")) },
            partial = o.getString("partial"), lagMs = o.getLong("lag_ms"),
            modelReady = o.getBoolean("model_ready"), error = o.text("error"),
        )
    }

    fun progress(): List<Progress> = (call("progress") as JSONArray)
        .objects { Progress(it.getString("id"), it.getString("stage"), it.getDouble("progress").toFloat()) }

    fun loadModels(dir: String, language: String, voices: Boolean) { call("load_models", "dir" to dir, "language" to language, "voices" to voices) }
    fun modelsReady(language: String, voices: Boolean) = call("models_ready", "language" to language, "voices" to voices) as Boolean
    fun releaseModels() = call("release_models") as Boolean

    fun recover(): List<Pending> = (call("recover") as JSONArray)
        .objects { Pending(it.getString("id"), it.getString("language"), it.getBoolean("diarize"), it.getBoolean("refine")) }
    fun process(id: String) { call("process", "id" to id) }

    /** Seconde passe (application Professional). */
    fun twoPasses(on: Boolean) { call("two_passes", "on" to on) }
    fun loadPrecise(dir: String) { call("load_precise", "dir" to dir) }
    fun preciseReady() = call("precise_ready") as Boolean
    fun refine(id: String) { call("refine", "id" to id) }

    fun list(query: String, trash: Boolean = false): List<Recording> =
        (call("list", "query" to query, "trash" to trash) as JSONArray).objects(::recording)

    fun detail(id: String): Detail {
        val o = call("detail", "id" to id) as JSONObject
        return Detail(
            recording = recording(o),
            turns = o.getJSONArray("turns").objects { t ->
                Turn(t.getInt("speaker"), t.getLong("start_ms"), t.getLong("end_ms"), t.getString("text"),
                    t.getJSONArray("words").objects { Word(it.getString("t"), it.getLong("s"), it.getLong("e")) })
            },
            voices = o.getJSONArray("speakers").let { a -> List(a.length()) { a.getString(it) } },
            peaks = o.getJSONArray("peaks").let { a -> IntArray(a.length()) { a.getInt(it) } },
            marks = o.getJSONArray("marks").longs(),
            summary = o.getJSONArray("analyses").optJSONObject(0)?.getString("summary"),
        )
    }

    fun audioPath(id: String) = call("audio_path", "id" to id) as String
    fun rename(id: String, title: String) { call("rename", "id" to id, "title" to title) }
    fun renameVoice(id: String, voice: Int, name: String) { call("rename_voice", "id" to id, "voice" to voice, "name" to name) }
    fun trash(id: String) { call("trash", "id" to id, "now" to System.currentTimeMillis()) }
    fun restore(id: String) { call("restore", "id" to id) }
    fun purge(id: String) { call("purge", "id" to id) }
    fun purgeOld() { call("purge_old", "now" to System.currentTimeMillis()) }
    fun export(id: String, format: String, path: String) { call("export", "id" to id, "format" to format, "path" to path) }

    /** Vide tant qu'aucun analyseur sémantique n'est branché dans le moteur. */
    fun analyzers(): List<Analyzer> = (call("analyzers") as JSONArray).objects { Analyzer(it.getString("id"), it.getString("name")) }
    fun analyze(id: String, analyzer: String) { call("analyze", "id" to id, "analyzer" to analyzer, "now" to System.currentTimeMillis()) }

    private fun recording(o: JSONObject) = Recording(
        o.getString("id"), o.getString("title"), o.getLong("created_ms"), o.getLong("duration_ms"), o.getString("format"),
        o.getString("language"), o.getBoolean("transcribe"), o.getString("status"), o.getLong("size"), o.getInt("voices"), o.getString("preview"),
    )
}

private fun JSONObject.text(key: String): String? = if (isNull(key)) null else getString(key)
private fun JSONArray.longs() = List(length()) { getLong(it) }
private fun <T> JSONArray.objects(make: (JSONObject) -> T): List<T> = List(length()) { make(getJSONObject(it)) }

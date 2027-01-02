package io.kyrenaios.diptych

import android.app.Application
import android.content.Context
import android.net.Uri
import androidx.compose.runtime.*
import io.kyrenaios.diptych.core.*
import java.io.File
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first

class App : Application() {
    val desk by lazy { Desk(this) }
}

/** The texts there are: all of them, or the Homer that comes with the app. */
class Shelves(val library: Texts, val authors: List<Author>, val whole: Boolean)

/** The passage being read. */
class Reading(
    val passage: Passage,
    /** The names of all passages of the work. */
    val names: List<String>,
) {
    val work = passage.work()
    val name = passage.name()
    val title = passage.title()
    val author = passage.author()
    val greek = passage.greek()
    val lines = passage.lines()
    val at = names.indexOf(name)
    var entries by mutableStateOf(emptyList<Entry>())
    val talk = Talk()
    /** A line to show. */
    var jump by mutableStateOf<Int?>(null)
}

data class Recent(val work: String, val name: String, val author: String, val title: String)

enum class Screen { Shelves, Work, Face, AddFace, Files, Help, Connect, About, Licences }

/** All that the app holds, for as long as it runs: the screens only show it. */
class Desk(val context: Context) {
    val motifs = Motifs(context)
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    init {
        scope.launch(Dispatchers.IO) { motifs.load() }
    }
    val settings = Settings(context.getSharedPreferences("diptych", Context.MODE_PRIVATE))
    val faces = Faces(File(context.filesDir, "fonts"))

    // Large, and to be had again: not for the backup, which would be too big
    val textsFile = File(context.noBackupFilesDir, "texts.sqlite")
    val lexiconFile = File(context.noBackupFilesDir, "dictionaries.sqlite")

    var shelves by mutableStateOf<Shelves?>(null)
        private set
    var lexicon by mutableStateOf<Lexicon?>(null)
        private set
    var reading by mutableStateOf<Reading?>(null)
        private set
    /** Something that went wrong, to be said once. */
    var trouble by mutableStateOf<String?>(null)

    /** The screens over the reader. */
    val screens = mutableStateListOf<Screen>()
    /** Whose passages are listed. */
    var listed by mutableStateOf<Work?>(null)
    /** Which typeface is being chosen. */
    var choosing by mutableStateOf(Role.Greek)

    val net = watchNet(context)
    val texts = Load(this, Goods.TEXTS, "All texts", "Some 200 authors", textsFile, 154_000_000)
    val dictionaries = Load(this, Goods.DICTIONARIES, "Dictionaries", "Liddell–Scott–Jones, Lewis and Short", lexiconFile, 61_000_000)
    val loads = listOf(texts, dictionaries)
    /** How much of a file that is being taken is here, and its size if that is known. */
    var taking by mutableStateOf<Pair<Long, Long>?>(null)
        private set
    /** What was found when looking for newer files. */
    var news by mutableStateOf<String?>(null)
        private set

    private val notebook by lazy { Notebook.open(File(context.filesDir, "notes.sqlite").path) }
    private val starting = scope.launch { open() }

    suspend fun ready() = starting.join()

    /** Open the files that are there, and the passage read last. */
    private suspend fun open() {
        openTexts()
        openLexicon()
        val last = recent().firstOrNull()
        if (last == null || !read(last.work, last.name, settings.row, settings.offset)) begin()
        loads.filter { it.goods.name in settings.wanted }.forEach { it.start() }
    }

    /** The beginning of the Iliad. */
    private suspend fun begin() {
        val works = shelves?.authors.orEmpty().flatMap { it.works }
        val first = works.firstOrNull { it.title == "Iliad" } ?: works.firstOrNull() ?: return
        read(first.id, null)
    }

    /** Wait until something may be fetched. */
    suspend fun allowed() {
        net.combine(snapshotFlow { settings.onlyWifi }) { net, only -> net.trouble(only) }.first { it == null }
    }

    /** A file has come, or gone. */
    suspend fun arrived(goods: Goods) {
        when (goods) {
            Goods.TEXTS -> openTexts()
            Goods.DICTIONARIES -> openLexicon()
        }
    }

    /** Take a file that the reader has, and say how that went. */
    fun import(uri: Uri) {
        if (taking != null) return
        taking = 0L to 0L
        scope.launch {
            try {
                val title = take(this@Desk, uri) { there, size -> scope.launch { if (taking != null) taking = there to size } }
                say("“$title” is on the phone now.")
            } catch (e: Exception) {
                say(e)
            } finally {
                taking = null
            }
        }
    }

    fun lookForNewer() {
        news = "Looking…"
        scope.launch {
            val found = loads.filter { it.here }.map { load ->
                val made = when (load.goods) { Goods.TEXTS -> shelves?.library?.about("made"); Goods.DICTIONARIES -> lexicon?.about("made") }
                runCatching { load.newer(made.orEmpty()) }.getOrElse { news = it.message; return@launch }?.let { load to it }
            }.filterNotNull()
            newer = found.map { it.first }
            news = if (found.isEmpty()) "These are the latest" else "There are newer ones, of ${found.maxOf { it.second }}"
        }
    }

    /** Files of which there is a newer one. */
    var newer by mutableStateOf(emptyList<Load>())

    suspend fun openTexts() {
        shelves = withContext(Dispatchers.IO) {
            val whole = if (textsFile.exists()) runCatching { Texts.open(textsFile.path) }.onFailure { say(it) }.getOrNull() else null
            runCatching {
                val library = whole ?: Texts.open(homer().path)
                Shelves(library, library.authors(), whole != null)
            }.onFailure { say(it) }.getOrNull()
        }
    }

    suspend fun openLexicon() {
        lexicon = withContext(Dispatchers.IO) {
            if (lexiconFile.exists()) runCatching { Lexicon.open(lexiconFile.path) }.onFailure { say(it) }.getOrNull() else null
        }
    }

    /** SQLite needs a file, which what is in the package is not. */
    private fun homer(): File {
        val made = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime
        val file = File(context.noBackupFilesDir, "homer-$made.sqlite")
        if (!file.exists()) {
            context.noBackupFilesDir.listFiles { f -> f.name.startsWith("homer-") }?.forEach { it.delete() }
            val part = File(file.path + ".part")
            context.assets.open("homer.sqlite").use { from -> part.outputStream().use { from.copyTo(it) } }
            check(part.renameTo(file))
        }
        return file
    }

    /** Open a passage, or the first of the work. False if it is not there. */
    suspend fun read(work: String, name: String?, row: Int = 0, offset: Int = 0): Boolean {
        val library = shelves?.library ?: return false
        val got = withContext(Dispatchers.IO) {
            runCatching {
                val names = library.passages(work)
                val passage = (name ?: names.firstOrNull())?.let { library.passage(work, it) } ?: return@runCatching null
                Reading(passage, names).also { it.entries = notebook.on(passage, library); it.talk.saved = notebook.saved(passage) }
            }.onFailure { say(it) }.getOrNull()
        } ?: return false
        reading?.talk?.stop()
        settings.row = row
        settings.offset = offset
        reading = got
        val now = Recent(got.work, got.name, got.author, got.title)
        settings.recent = (listOf(now) + recent().filter { it.work != now.work }).take(8)
            .joinToString("\n") { "${it.work}\t${it.name}\t${it.author}\t${it.title}" }
        return true
    }

    fun recent() = settings.recent.lines().mapNotNull { line ->
        line.split('\t').takeIf { it.size == 4 }?.let { Recent(it[0], it[1], it[2], it[3]) }
    }

    /** Go on or back by so many passages. */
    fun turn(by: Int) {
        val r = reading ?: return
        r.names.getOrNull(r.at + by)?.let { scope.launch { read(r.work, it) } }
    }

    /** Open from a list, and show the reader. */
    fun openFrom(work: String, name: String?) {
        scope.launch { if (read(work, name)) screens.clear() else say("This passage is not among the texts on this phone.") }
    }

    /** Go to a reference in the work that is being read. False if there is none. */
    suspend fun goTo(reference: String): Boolean {
        val r = reading ?: return false
        val wanted = reference.trim()
        r.passage.find(wanted)?.let { return read(r.work, r.name, it.toInt() + 1) }
        val name = r.names.firstOrNull { it == wanted } ?: seek(r.names, wanted) ?: return false
        if (!read(r.work, name)) return false
        reading?.passage?.find(wanted)?.let { read(r.work, name, it.toInt() + 1) }
        return true
    }

    fun favourites() = settings.favourites.lines().filter { it.isNotEmpty() }.toSet()

    fun favour(key: String) {
        val now = favourites()
        settings.favourites = (if (key in now) now - key else now + key).joinToString("\n")
    }

    /** Something with the notes, and then what they are now. */
    private fun note(what: Notebook.(Reading, Texts) -> Unit) {
        val r = reading ?: return
        val library = shelves?.library ?: return
        scope.launch {
            r.entries = withContext(Dispatchers.IO) {
                runCatching { notebook.what(r, library) }.onFailure { say(it) }
                runCatching { notebook.on(r.passage, library) }.getOrDefault(r.entries)
            }
        }
    }

    fun addNote(on: Choice?, body: String, model: String = "") = note { r, _ -> add(r.passage, on, body, model) }
    fun rewriteNote(id: Long, body: String) = note { r, library -> rewrite(r.passage, library, id, body) }
    fun deleteNote(id: Long) = note { _, _ -> delete(id) }

    // The AI

    val keys = Keys(context.noBackupFilesDir)
    var connected by mutableStateOf(Service.entries.filter { keys.has(it) }.toSet())
        private set
    /** Those of the service that is asked, as far as is known. */
    var models by mutableStateOf(emptyList<Model>())
        private set
    /** Other addresses of the services, for tests. */
    var services: (Service) -> String? = { null }

    /** The model that is asked. */
    val model: Model? get() {
        val id = if (settings.service == Service.GEMINI) settings.geminiModel else settings.claudeModel
        return models.firstOrNull { it.id == id } ?: id.takeIf { it.isNotEmpty() }?.let { Model(it, it) } ?: models.firstOrNull()
    }

    fun use(model: Model) = if (settings.service == Service.GEMINI) settings.geminiModel = model.id else settings.claudeModel = model.id

    fun choose(service: Service) {
        settings.service = service
        models = emptyList()
        if (service in connected) scope.launch { listModels() }
    }

    /** Ask the service which models there are now. */
    suspend fun listModels() {
        val service = settings.service
        val got = withContext(Dispatchers.IO) { runCatching { models(service, keys.get(service)!!, services(service)) }.getOrNull() } ?: return
        if (service == settings.service) models = got
    }

    /** Try a key, and keep it if it works. Otherwise says why it does not. */
    suspend fun connect(service: Service, key: String): String? {
        val got = withContext(Dispatchers.IO) { runCatching { models(service, key, services(service)).also { keys.put(service, key) } } }
        val all = got.getOrElse { return it.message ?: it.toString() }
        connected = connected + service
        if (service == settings.service) models = all
        return null
    }

    fun disconnect(service: Service) {
        keys.forget(service)
        connected = connected - service
        models = emptyList()
    }

    /** Ask about the passage; or once more, in place of an answer. */
    fun ask(question: String, again: Exchange? = null) {
        val r = reading ?: return
        val talk = r.talk
        if (question.isBlank() || talk.pending != null) return
        talk.pending = question
        talk.trouble = null
        val service = settings.service
        val mode = settings.mode
        talk.job = scope.launch {
            val got = withContext(Dispatchers.IO) {
                runCatching {
                    val key = keys.get(service) ?: error("The key cannot be read any more. Please enter it again.")
                    if (model == null) withContext(Dispatchers.Main) { listModels() }
                    val with = model ?: error("The service does not say which models it has. Is there a connection?")
                    val prompt = r.passage.prompt(mode.toUInt(), talk.exchanges.filter { it != again }, question)
                    val answer = async { ask(service, key, with.id, prompt.system, prompt.input, services(service)) }
                    Exchange(question, answer.await(), with.name, modes()[mode])
                }
            }
            // Stopped meanwhile, or the passage was left
            if (!isActive) return@launch
            got.onSuccess { e ->
                val at = talk.exchanges.indexOf(again)
                if (at >= 0) talk.exchanges[at] = e else talk.exchanges.add(e)
            }.onFailure { talk.trouble = it.message; talk.draft = talk.draft.ifEmpty { question } }
            talk.pending = null
        }
    }

    /** Save an answer with its question, or forget it. */
    fun keep(e: Exchange, saved: Boolean) {
        val r = reading ?: return
        scope.launch {
            r.talk.saved = withContext(Dispatchers.IO) {
                runCatching { if (saved) notebook.save(r.passage, e) else notebook.forget(r.passage, e.question) }.onFailure { say(it) }
                runCatching { notebook.saved(r.passage) }.getOrDefault(r.talk.saved)
            }
        }
    }

    fun say(what: String) { scope.launch { trouble = what } }
    private fun say(what: Throwable) = say(what.message ?: what.toString())
}

/**
 * The passage that a reference is in, by its numbers: the last that does not
 * begin after it. None if the reference is before the first or has no number.
 */
fun seek(names: List<String>, reference: String): String? {
    fun numbers(s: String) = Regex("\\d+").findAll(s).map { it.value.toLong() }.toList()
    fun before(a: List<Long>, b: List<Long>): Boolean {
        for (i in 0 until minOf(a.size, b.size)) if (a[i] != b[i]) return a[i] < b[i]
        return true
    }
    val wanted = numbers(reference.substringBefore('-').substringBefore('–'))
    if (wanted.isEmpty()) return null
    return names.lastOrNull { name -> numbers(name.substringBefore('-')).let { it.isNotEmpty() && before(it, wanted) } }
}

/** A name of a passage for the screen: 1.1 – 1.69. */
fun shownName(name: String) = name.replace("-", " – ")

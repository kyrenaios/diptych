package io.kyrenaios.diptych

import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.graphics.Brush
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.kyrenaios.diptych.core.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private enum class Sheet { Appearance, Passages, Companion, Write }

@Composable
fun look(desk: Desk, greek: Boolean): Look {
    val s = desk.settings
    val latin = desk.faces.of(s.latinFace, Role.Latin).family
    val original = if (greek) desk.faces.of(s.greekFace, Role.Greek).family else latin
    return Look(original, latin, desk.faces.of(s.titleFace, Role.Title).family, greek, s.original, s.translation, s.spacing)
}

@Composable
fun ReaderScreen(desk: Desk) {
    val reading = desk.reading
    if (reading == null) {
        Box(Modifier.fillMaxSize(), Alignment.Center) { CircularProgressIndicator() }
        return
    }
    val settings = desk.settings
    val look = look(desk, reading.greek)
    var turned by remember(reading) { mutableStateOf(false) }
    var chosen by remember(reading) { mutableStateOf<Choice?>(null) }
    var held by remember(reading) { mutableStateOf(false) }
    var sheet by remember { mutableStateOf<Sheet?>(null) }
    var tab by remember { mutableIntStateOf(0) }
    /** Ask about words: at once if that can be done. */
    fun explain(c: Choice) {
        chosen = null
        tab = 0
        sheet = Sheet.Companion
        if (settings.service in desk.connected) desk.ask(explaining(c.text)) else reading.talk.draft = explaining(c.text)
    }
    val word = chosen?.takeIf { !held && it.side == Side.SOURCE }

    val flips = if (reading.passage.verse()) settings.verseFlips else settings.proseFlips
    BackHandler(chosen != null || (flips && turned)) { if (chosen != null) chosen = null else turned = false }

    BoxWithConstraints {
    // Wide: what is a sheet on a phone stands beside the page. Broad or low: one bar for all
    val wide = maxWidth >= 840.dp && maxHeight >= 480.dp
    val oneBar = maxWidth >= 600.dp
    BackHandler(wide && sheet != null && sheet != Sheet.Write) { sheet = null }

    val passages = @Composable { modifier: Modifier ->
        Row(modifier, verticalAlignment = Alignment.CenterVertically) {
            IconButton({ desk.turn(-1) }, enabled = reading.at > 0) { Icon(Icons.left, "Previous passage") }
            TextButton({ sheet = Sheet.Passages }, Modifier.weight(1f, false)) {
                Text(shownName(reading.name), color = MaterialTheme.colorScheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, false))
                Icon(Icons.down, "Choose a passage", Modifier.padding(start = 4.dp).size(18.dp), MaterialTheme.colorScheme.onSurface)
            }
            IconButton({ desk.turn(1) }, enabled = reading.at in 0 until reading.names.lastIndex) { Icon(Icons.right, "Next passage") }
        }
    }
    val companions = @Composable {
        // The other side of the page is the other way of painting
        if (flips) FilledIconButton(
            { chosen = null; turned = !turned },
            colors = if (turned) IconButtonDefaults.filledIconButtonColors(Vase.ground, Vase.clay) else IconButtonDefaults.filledIconButtonColors(Vase.clay, Vase.glaze),
        ) {
            Icon(Icons.flip, if (turned) "Show the original" else "Show the translation")
        }
        // In the pane these close it again
        fun open(which: Int) { if (wide && sheet == Sheet.Companion && tab == which) sheet = null else { tab = which; sheet = Sheet.Companion } }
        IconButton({ open(1) }) { Icon(Icons.notes, "Notes") }
        IconButton({ open(0) }, Modifier.padding(end = if (oneBar) 0.dp else 8.dp)) { Icon(Icons.ask, "Ask") }
    }

    CompositionLocalProvider(LocalPane provides wide) {
    Row {
    Scaffold(
        Modifier.weight(1f),
        topBar = {
            val title = @Composable {
                if (oneBar) passages(Modifier)
                // What is read, once the heading is out of sight
                else AnimatedVisibility(settings.row > 0, enter = fadeIn(), exit = fadeOut()) { Text(reading.title, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }
            val library = @Composable { IconButton({ desk.screens.add(Screen.Shelves) }) { Icon(Icons.books, "Library") } }
            val actions: @Composable RowScope.() -> Unit = {
                if (oneBar) companions()
                TextButton({ sheet = if (wide && sheet == Sheet.Appearance) null else Sheet.Appearance }) {
                    Text("Aa", Modifier.semantics { contentDescription = "Appearance" }, fontFamily = Serif, fontSize = 22.sp, color = MaterialTheme.colorScheme.onSurface)
                }
            }
            Column {
                if (oneBar) TopAppBar(title, navigationIcon = library, actions = actions) else CenterAlignedTopAppBar(title, navigationIcon = library, actions = actions)
                // How far into the work this is
                if (reading.names.size > 1) Box(Modifier.fillMaxWidth().height(2.dp).background(MaterialTheme.colorScheme.surfaceContainerHigh)) {
                    val far by animateFloatAsState((reading.at + 1f) / reading.names.size, label = "far")
                    Box(Modifier.fillMaxWidth(far).fillMaxHeight().background(MaterialTheme.colorScheme.primary.copy(alpha = .7f)))
                }
            }
        },
    ) { inside ->
        Box(Modifier.padding(top = inside.calculateTopPadding()).fillMaxSize()) {
            key(reading) {
                Leaf(
                    reading, look, reading.entries.flatMap { it.marks }, settings.row to settings.offset,
                    { row, offset -> settings.row = row; settings.offset = offset },
                    flips, turned, { turned = it }, chosen, { c, h -> chosen = c; held = h },
                    Modifier.fillMaxSize(),
                )
            }
            // The text fades out under the toolbar, which floats
            val ground = MaterialTheme.colorScheme.surface
            val c = chosen
            val choosing = c != null && word == null
            Column(
                Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                    .then(if (oneBar && !choosing) Modifier else Modifier.background(Brush.verticalGradient(0f to Color.Transparent, .3f to ground.copy(alpha = .9f), .55f to ground)))
                    .navigationBarsPadding().padding(start = 12.dp, top = 28.dp, end = 12.dp, bottom = 10.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Incoming(desk)
                if (c != null && choosing) Floating {
                    if (c.side == Side.SOURCE && c.text.none { it.isWhitespace() }) Glance(desk, reading, c, look) { held = false }
                    ChoiceBar(
                        onUnderline = { desk.addNote(c, ""); chosen = null },
                        onNote = { sheet = Sheet.Write },
                        onAsk = { reading.talk.draft = "About “${c.text.replace('\n', ' ')}” (${c.place}): "; chosen = null; tab = 0; sheet = Sheet.Companion },
                        onClear = { chosen = null },
                    )
                } else if (!oneBar) Floating {
                    Row(Modifier.height(60.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) { passages(Modifier.weight(1f)); companions() }
                }
            }
        }
    }

    if (word != null) WordSheet(desk, reading, word, look, onNote = { held = true; sheet = Sheet.Write }, onAsk = { explain(word) }, onClose = { chosen = null })
    else when (sheet) {
        Sheet.Appearance -> AppearanceSheet(desk) { sheet = null }
        Sheet.Passages -> PassageSheet(desk, reading) { sheet = null }
        Sheet.Companion -> CompanionSheet(desk, reading, look, tab, { tab = it }, { reading.jump = it; turned = false; if (!wide) sheet = null }) { sheet = null }
        Sheet.Write -> WriteSheet(chosen, look, "", { sheet = null }) { desk.addNote(chosen, it); chosen = null; sheet = null }
        null -> {}
    }
    }
    }
    }
}

/** Whether there is room for a pane beside the page. */
private val LocalPane = staticCompositionLocalOf { false }

/** A sheet from below, or on a wide screen a pane at the side. */
@Composable
private fun Drawer(onClose: () -> Unit, scrim: Color = BottomSheetDefaults.ScrimColor, whole: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    if (!LocalPane.current) return ModalBottomSheet(onClose, sheetState = rememberModalBottomSheetState(whole), scrimColor = scrim, content = content)
    Surface(Modifier.width(400.dp).fillMaxHeight(), color = MaterialTheme.colorScheme.surfaceContainerLow) {
        Column(Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Vertical + WindowInsetsSides.End))) {
            IconButton(onClose, Modifier.align(Alignment.End).padding(end = 8.dp)) { Icon(Icons.close, "Close") }
            content()
        }
    }
}

/** What floats over the foot of the page. */
@Composable
private fun Floating(content: @Composable ColumnScope.() -> Unit) = Surface(
    Modifier.widthIn(max = 560.dp).fillMaxWidth(), RoundedCornerShape(30.dp), MaterialTheme.colorScheme.surfaceContainerHigh, shadowElevation = 6.dp,
) { Column(Modifier.animateContentSize(), content = content) }

/** What a word means, in short. The dictionary opens at a touch, and until then the handles are free. */
@Composable
private fun Glance(desk: Desk, reading: Reading, word: Choice, look: Look, onOpen: () -> Unit) {
    val found = found(desk, reading, word)
    val first = found?.lemmas?.firstOrNull()
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier.fillMaxWidth().clickable(onClickLabel = "Open the dictionary", onClick = onOpen).padding(start = 20.dp, top = 14.dp, end = 16.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(buildAnnotatedString {
                withStyle(SpanStyle(fontFamily = look.original, fontSize = 23.sp)) { append(first?.head ?: word.text) }
                if (!first?.gloss.isNullOrEmpty()) withStyle(SpanStyle(fontFamily = look.latin, fontSize = 19.sp, fontStyle = FontStyle.Italic)) { append("  ${first?.gloss}") }
            }, maxLines = 2, overflow = TextOverflow.Ellipsis)
            val about = when {
                desk.lexicon == null -> "Look it up"
                found == null -> "…"
                first == null -> "Not in the dictionary"
                else -> first.parses.joinToString(" · ")
            }
            if (about.isNotEmpty()) Text(about, color = quiet, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Icon(Icons.right, null, Modifier.size(20.dp), quiet)
    }
    HorizontalDivider(Modifier.padding(horizontal = 20.dp), color = MaterialTheme.colorScheme.outlineVariant)
}

@Composable
private fun found(desk: Desk, reading: Reading, word: Choice): Found? {
    val lexicon = desk.lexicon
    return produceState<Found?>(null, word.text, lexicon) {
        value = null
        value = lexicon?.let { withContext(Dispatchers.IO) { runCatching { it.find(word.text, reading.greek) }.getOrNull() } }
    }.value
}

/** What can be done with the words that were chosen. */
@Composable
private fun ChoiceBar(onUnderline: () -> Unit, onNote: () -> Unit, onAsk: () -> Unit, onClear: () -> Unit) = Row(
    Modifier.height(60.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically,
) {
    @Composable
    fun action(name: String, icon: androidx.compose.ui.graphics.vector.ImageVector, act: () -> Unit) = TextButton(act, contentPadding = PaddingValues(horizontal = 10.dp)) {
        Icon(icon, null, Modifier.size(20.dp))
        Text(name, Modifier.padding(start = 6.dp), maxLines = 1)
    }
    action("Underline", Icons.underline, onUnderline)
    action("Note", Icons.note, onNote)
    action("Ask", Icons.ask, onAsk)
    Spacer(Modifier.weight(1f))
    IconButton(onClear) { Icon(Icons.close, "Clear the choice") }
}

/** A run of an entry or an answer, in the typefaces of the reader. */
fun spelled(spans: List<Span>, greek: androidx.compose.ui.text.font.FontFamily, aside: Color) = buildAnnotatedString {
    for (s in spans) withStyle(
        SpanStyle(
            color = if (s.aside) aside else Color.Unspecified,
            fontFamily = if (s.greek) greek else null,
            fontWeight = if (s.bold) FontWeight.Bold else null,
            // Greek has no italic of its own in most of the typefaces
            fontStyle = if (s.italic && !s.greek) FontStyle.Italic else null,
        ),
    ) { append(s.text) }
}

/** What the dictionaries say of a word. */
@Composable
private fun WordSheet(desk: Desk, reading: Reading, word: Choice, look: Look, onNote: () -> Unit, onAsk: () -> Unit, onClose: () -> Unit) {
    val lexicon = desk.lexicon
    val greek = desk.faces.of(desk.settings.greekFace, Role.Greek).family
    val found = found(desk, reading, word)
    var open by remember(word.text) { mutableStateOf<Long?>(null) }
    LaunchedEffect(found) { open = found?.lemmas?.firstOrNull()?.entry }
    Drawer(onClose, Color.Transparent) {
        Column(Modifier.padding(horizontal = 20.dp).fillMaxWidth().then(if (LocalPane.current) Modifier else Modifier.heightIn(max = 460.dp))) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(word.text, Modifier.weight(1f), fontFamily = look.original, fontSize = 36.sp, lineHeight = 46.sp)
                IconButton({ desk.addNote(word, ""); onClose() }) { Icon(Icons.underline, "Underline") }
                IconButton(onNote) { Icon(Icons.note, "Write a note") }
            }
            // What the reader wrote about it
            val row = word.fromRow
            for (e in reading.entries.filter { e -> e.body.isNotEmpty() && e.marks.any { it.side == word.side && it.row == row && it.start < word.to && it.end > word.from } }) {
                Text(e.body, Modifier.padding(bottom = 10.dp), fontFamily = look.latin, fontSize = 17.sp, maxLines = 6, overflow = TextOverflow.Ellipsis)
            }
            FilledTonalButton(onAsk, Modifier.fillMaxWidth()) { Icon(Icons.ask, null, Modifier.size(20.dp)); Text("Explain here", Modifier.padding(start = 8.dp)) }
            val lemmas = found?.lemmas
            when {
                lexicon == null -> Column(Modifier.padding(vertical = 16.dp)) {
                    Text("The dictionaries are not on this phone yet.")
                    Button({ onClose(); desk.screens.add(Screen.Files) }, Modifier.padding(top = 12.dp)) { Text("Get them") }
                }
                lemmas == null -> LinearProgressIndicator(Modifier.fillMaxWidth().padding(vertical = 16.dp))
                lemmas.isEmpty() -> Text("Neither this form nor one like it is in the dictionary.", Modifier.padding(vertical = 16.dp))
                else -> LazyColumn(Modifier.weight(1f, false), contentPadding = PaddingValues(bottom = 24.dp)) {
                    if (found?.loosely == true) item { Text("With other accents:", color = MaterialTheme.colorScheme.onSurfaceVariant) }
                    for (lemma in lemmas) {
                        item {
                            Column(Modifier.fillMaxWidth().clickable { open = if (open == lemma.entry) null else lemma.entry }.padding(vertical = 8.dp)) {
                                Text(buildAnnotatedString {
                                    withStyle(SpanStyle(fontFamily = look.original, fontSize = 21.sp)) { append(lemma.head) }
                                    if (lemma.gloss.isNotEmpty()) withStyle(SpanStyle(fontFamily = look.latin, fontSize = 18.sp, fontStyle = FontStyle.Italic)) { append("  ${lemma.gloss}") }
                                })
                                FlowRow(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { lemma.parses.forEach { Pill(it) } }
                            }
                        }
                        if (open == lemma.entry) item { EntryText(lexicon, reading.greek, lemma.entry, greek, look) }
                    }
                    item {
                        Text(
                            (if (reading.greek) "Liddell–Scott–Jones" else "Lewis and Short") + ", by Perseus and Logeion, CC BY-SA 4.0",
                            Modifier.padding(top = 12.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun EntryText(lexicon: Lexicon, isGreek: Boolean, entry: Long, greek: androidx.compose.ui.text.font.FontFamily, look: Look) {
    val senses by produceState(emptyList<Sense>(), entry) { value = withContext(Dispatchers.IO) { lexicon.entry(isGreek, entry) } }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for (s in senses) Row(Modifier.padding(start = (s.level.toInt().coerceAtMost(4) * 10).dp)) {
            if (s.label.isNotEmpty()) Text(s.label, Modifier.padding(end = 8.dp), MaterialTheme.colorScheme.secondary, fontFamily = look.latin, fontSize = 16.sp, fontWeight = FontWeight.Bold)
            Text(spelled(s.spans, greek, MaterialTheme.colorScheme.onSurfaceVariant), fontFamily = look.latin, fontSize = 17.sp, lineHeight = 23.sp)
        }
    }
}

@Composable
private fun AppearanceSheet(desk: Desk, onClose: () -> Unit) = Drawer(onClose, Color.Transparent) {
    val s = desk.settings
    Column(Modifier.padding(horizontal = 20.dp).verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
        @Composable
        fun view(of: String, flips: Boolean, set: (Boolean) -> Unit) = Row(Modifier.padding(bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(of, Modifier.width(64.dp))
            SingleChoiceSegmentedButtonRow(Modifier.weight(1f)) {
                SegmentedButton(!flips, { set(false) }, SegmentedButtonDefaults.itemShape(0, 2), Modifier.semantics { contentDescription = "$of in parallel" }) { Text("Parallel") }
                SegmentedButton(flips, { set(true) }, SegmentedButtonDefaults.itemShape(1, 2), Modifier.semantics { contentDescription = "$of: original only" }) { Text("Original only") }
            }
        }
        view("Verse", s.verseFlips) { s.verseFlips = it }
        view("Prose", s.proseFlips) { s.proseFlips = it }
        if (s.verseFlips || s.proseFlips) Text("In “Original only”, swipe sideways to turn the page over to the translation.", Modifier.padding(bottom = 8.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        Measure("Original", s.original, 14f..36f, "%.0f") { s.original = Math.round(it).toFloat() }
        Measure("Translation", s.translation, 12f..32f, "%.0f") { s.translation = Math.round(it).toFloat() }
        Measure("Spacing", s.spacing, 1.1f..2f, "%.2f") { s.spacing = Math.round(it * 20) / 20f }
        HorizontalDivider(Modifier.padding(vertical = 8.dp))
        for ((role, name, id) in listOf(Triple(Role.Greek, "Greek", s.greekFace), Triple(Role.Latin, "Latin and translation", s.latinFace), Triple(Role.Title, "Titles", s.titleFace))) {
            val face = desk.faces.of(id, role)
            Row(
                Modifier.fillMaxWidth().clickable { desk.choosing = role; desk.screens.add(Screen.Face); onClose() }.padding(vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(name, Modifier.weight(1f))
                Text(face.name, fontFamily = face.family.takeIf { face.latin || face.capitals }, fontSize = 17.sp, maxLines = 1)
                Icon(Icons.right, null, Modifier.padding(start = 8.dp).size(18.dp))
            }
        }
    }
}

@Composable
private fun Measure(name: String, value: Float, range: ClosedFloatingPointRange<Float>, format: String, set: (Float) -> Unit) = Row(verticalAlignment = Alignment.CenterVertically) {
    Text(name, Modifier.width(96.dp))
    Slider(value, set, Modifier.weight(1f), valueRange = range)
    Text(format.format(java.util.Locale.ROOT, value), Modifier.padding(start = 12.dp).width(36.dp))
}

/** The passages of the work, and a field for a reference. */
@Composable
private fun PassageSheet(desk: Desk, reading: Reading, onClose: () -> Unit) = Drawer(onClose) {
    val scope = rememberCoroutineScope()
    var wanted by remember { mutableStateOf("") }
    var missing by remember { mutableStateOf(false) }
    fun go() { if (wanted.isNotBlank()) scope.launch { if (desk.goTo(wanted)) onClose() else missing = true } }
    Column(Modifier.padding(horizontal = 20.dp)) {
        Text(reading.title, style = MaterialTheme.typography.titleLarge)
        OutlinedTextField(
            wanted, { wanted = it; missing = false }, Modifier.fillMaxWidth().padding(vertical = 12.dp),
            label = { Text("Go to a line or section, such as ${reading.lines.firstNotNullOfOrNull { l -> l.number.takeIf { it.any(Char::isDigit) } } ?: "1.1"}") },
            isError = missing, supportingText = if (missing) ({ Text("There is no such place in this work.") }) else null,
            singleLine = true, keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go), keyboardActions = KeyboardActions(onGo = { go() }),
            trailingIcon = { IconButton({ go() }) { Icon(Icons.right, "Go") } },
        )
        LazyVerticalGrid(
            GridCells.Adaptive(132.dp), state = rememberLazyGridState((reading.at - 4).coerceAtLeast(0)), contentPadding = PaddingValues(bottom = 24.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
        ) { items(reading.names) { name -> Place(shownName(name), name == reading.name) { desk.openFrom(reading.work, name); onClose() } } }
    }
}

/** Questions; the reader's notes, those that came with the text, and where it is from. */
@Composable
private fun CompanionSheet(
    desk: Desk, reading: Reading, look: Look, tab: Int, onTab: (Int) -> Unit, onPlace: (Int) -> Unit, onClose: () -> Unit,
) = Drawer(onClose, whole = tab == 0) {
    var writing by remember { mutableStateOf<Entry?>(null) }
    var fresh by remember { mutableStateOf(false) }
    val remarks = remember(reading) { reading.passage.remarks() }
    PrimaryTabRow(tab, containerColor = Color.Transparent) {
        listOf("Ask", "Notes", "Source").forEachIndexed { i, name -> Tab(tab == i, { onTab(i) }, text = { Text(name) }) }
    }
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    if (tab == 0) {
        LaunchedEffect(desk.settings.service) { if (desk.models.isEmpty() && desk.settings.service in desk.connected) desk.listModels() }
        AskTab(desk, reading, look, onPlace) { onClose(); desk.screens.add(Screen.Connect) }
    } else if (tab == 1) LazyColumn(Modifier.fillMaxWidth(), contentPadding = PaddingValues(20.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item { FilledTonalButton({ fresh = true }) { Text("Write about the passage") } }
        if (reading.entries.isNotEmpty()) item { Text("Yours", color = quiet) }
        items(reading.entries, { it.id }) { e ->
            val first = e.marks.firstOrNull()
            Card(Modifier.fillMaxWidth().clickable(first != null, "Show in the text") { first?.let { onPlace(it.row.toInt()) } }) {
                Row(Modifier.padding(start = 16.dp, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(if (e.place.isEmpty()) "The passage" else e.place, Modifier.weight(1f), MaterialTheme.colorScheme.secondary)
                    IconButton({ writing = e }) { Icon(Icons.note, "Edit", Modifier.size(20.dp)) }
                    IconButton({ desk.deleteNote(e.id) }) { Icon(Icons.bin, "Delete", Modifier.size(20.dp)) }
                }
                Column(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 14.dp)) {
                    if (e.quote.isNotEmpty()) Text(e.quote, fontFamily = look.original, fontSize = 18.sp, maxLines = 6, overflow = TextOverflow.Ellipsis)
                    if (e.lost) Text("These words are not in the text any more.", color = quiet, style = MaterialTheme.typography.bodySmall)
                    if (e.body.isNotEmpty()) Text(e.body, fontFamily = look.latin, fontSize = 17.sp)
                    if (e.model.isNotEmpty()) Text("By ${e.model}", color = quiet, style = MaterialTheme.typography.bodySmall)
                }
            }
        }
        if (remarks.isNotEmpty()) item { Text("Humanitext", color = quiet) }
        items(remarks) { r ->
            Card(Modifier.fillMaxWidth(), colors = CardDefaults.outlinedCardColors(), border = CardDefaults.outlinedCardBorder()) {
                Column(Modifier.padding(16.dp)) {
                    Text(r.place, color = MaterialTheme.colorScheme.secondary)
                    if (r.lemma.isNotEmpty()) Text(r.lemma, fontFamily = look.original, fontSize = 18.sp)
                    Text(r.body, fontFamily = look.latin, fontSize = 17.sp)
                }
            }
        }
    } else {
        val source by produceState<Source?>(null, reading) {
            value = withContext(Dispatchers.IO) { desk.shelves?.library?.source(reading.work, reading.name) }
        }
        val uris = androidx.compose.ui.platform.LocalUriHandler.current
        Column(Modifier.verticalScroll(rememberScrollState()).padding(20.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            val summary = reading.passage.summary()
            if (summary.isNotEmpty()) Text(summary, fontFamily = look.latin, fontSize = 17.sp, lineHeight = 23.sp)
            source?.let { s ->
                Text(s.edition)
                if (s.translator.isNotEmpty()) Text("Translation: ${s.translator}")
                Text("${s.licence}. From the Humanitext Reader, ${s.accessed}.", color = quiet, style = MaterialTheme.typography.bodyMedium)
                TextButton({ runCatching { uris.openUri(s.url) } }) { Text("Open in the browser") }
            }
        }
    }
    writing?.let { e -> WriteSheet(null, look, e.body, { writing = null }) { desk.rewriteNote(e.id, it); writing = null } }
    if (fresh) WriteSheet(null, look, "", { fresh = false }) { desk.addNote(null, it); fresh = false }
}

@Composable
private fun WriteSheet(on: Choice?, look: Look, first: String, onClose: () -> Unit, onKeep: (String) -> Unit) = ModalBottomSheet(onClose, sheetState = rememberModalBottomSheetState(true)) {
    var body by remember { mutableStateOf(first) }
    Column(Modifier.padding(horizontal = 20.dp).padding(bottom = 20.dp).imePadding()) {
        if (on != null) Text(on.text, fontFamily = if (on.side == Side.SOURCE) look.original else look.latin, fontSize = 20.sp, maxLines = 4, overflow = TextOverflow.Ellipsis)
        OutlinedTextField(body, { body = it }, Modifier.fillMaxWidth().padding(vertical = 12.dp), label = { Text("Note") }, minLines = 3, maxLines = 10)
        Button({ onKeep(body.trim()) }, Modifier.align(Alignment.End), enabled = body.isNotBlank()) { Text("Keep") }
    }
}

package io.kyrenaios.diptych

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.sp
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.kyrenaios.diptych.core.Author
import io.kyrenaios.diptych.core.Work
import java.text.Normalizer

/** To compare names whatever their case and accents. */
fun folded(s: String) = Normalizer.normalize(s, Normalizer.Form.NFD).replace(Regex("\\p{M}+"), "").lowercase(java.util.Locale.ROOT)

/** The authors and works with this in their names: of an author who has it, all works. */
fun search(authors: List<Author>, wanted: String): List<Pair<Author, List<Work>>> {
    val w = folded(wanted.trim())
    return authors.mapNotNull { a ->
        val works = if (w in folded(a.name)) a.works else a.works.filter { w in folded(it.title) }
        if (works.isEmpty()) null else a to works
    }
}

@Composable
fun ShelvesScreen(desk: Desk) {
    val shelves = desk.shelves
    var wanted by rememberSaveable { mutableStateOf("") }
    var language by rememberSaveable { mutableIntStateOf(0) }
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    val authors = remember(shelves, language) {
        shelves?.authors.orEmpty().filter { language == 0 || it.greek == (language == 1) }
    }
    val found = remember(authors, wanted) { if (wanted.isBlank()) null else search(authors, wanted) }
    val favourites = desk.favourites()
    val face = desk.faces.of(desk.settings.titleFace, Role.Title).family

    Scaffold(topBar = { Bar("Library", desk) { IconButton({ desk.screens.add(Screen.Files) }) { Icon(Icons.download, "Texts on this phone") } } }) { inside ->
        LazyColumn(Modifier.padding(inside).fillMaxSize().imePadding(), contentPadding = PaddingValues(bottom = 32.dp)) {
            item {
                Column(Modifier.padding(horizontal = 16.dp)) {
                    OutlinedTextField(
                        wanted, { wanted = it }, Modifier.fillMaxWidth(), placeholder = { Text("Author or work") }, singleLine = true,
                        leadingIcon = { Icon(Icons.search, null) }, shape = MaterialTheme.shapes.extraLarge,
                        trailingIcon = if (wanted.isEmpty()) null else ({ IconButton({ wanted = "" }) { Icon(Icons.close, "Clear") } }),
                    )
                    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(vertical = 12.dp)) {
                        listOf("All", "Greek", "Latin").forEachIndexed { i, name ->
                            SegmentedButton(language == i, { language = i }, SegmentedButtonDefaults.itemShape(i, 3)) { Text(name) }
                        }
                    }
                }
            }
            if (found != null) {
                if (found.isEmpty()) item { Text("Nothing by that name.", Modifier.padding(16.dp)) }
                for ((author, works) in found) {
                    item {
                        Row(Modifier.padding(start = 16.dp, top = 20.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                            Medallion(desk.motifs.of(author.name), author.greek, 40.dp)
                            Text(author.name, Modifier.padding(start = 12.dp), MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleMedium)
                        }
                    }
                    items(works) { WorkRow(desk, it) }
                }
                return@LazyColumn
            }
            val recent = desk.recent()
            if (recent.isNotEmpty()) {
                item { Label("Continue reading") }
                item {
                    LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        items(recent.take(8)) { r ->
                            Cover(r, desk.motifs.of(r.author), authors.firstOrNull { it.name == r.author }?.greek ?: true) { if (r.work == desk.reading?.work) desk.screens.clear() else desk.openFrom(r.work, r.name) }
                        }
                    }
                }
            }
            fun group(title: String, all: List<Author>) {
                if (all.isEmpty()) return
                item { Label(title) }
                for (a in all) {
                    // An author may be in both groups
                    val id = "$title ${a.key}"
                    item(id) { AuthorRow(a, desk.motifs.of(a.name), a.key in favourites, { desk.favour(a.key) }) { open = if (open == id) null else id } }
                    if (open == id) items(a.works) { WorkRow(desk, it, under = true) }
                }
            }
            val works = authors.flatMap { a -> a.works.filter { it.id in favourites }.map { a to it } }
            if (works.isNotEmpty()) {
                item { Label("Favourite works") }
                items(works) { (a, w) -> WorkRow(desk, w, a.name) }
            }
            group("Favourite authors", authors.filter { it.key in favourites })
            if (shelves?.whole == false) item {
                Card({ desk.screens.add(Screen.Files) }, Modifier.fillMaxWidth().padding(16.dp)) {
                    Column(Modifier.padding(16.dp)) {
                        Text("Get the library", style = MaterialTheme.typography.titleMedium)
                        Text("Some 200 authors more, to read without a connection")
                    }
                }
            }
            group(if (shelves?.whole == false) "Comes with the app" else "All authors", authors)
            item { ListItem({ Text("About Diptych") }, Modifier.padding(top = 16.dp).clickable { desk.screens.add(Screen.About) }, supportingContent = { Text("Credits and licences") }) }
        }
    }
}

@Composable
private fun Label(text: String) = Text(text, Modifier.padding(start = 16.dp, top = 22.dp, bottom = 8.dp), MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleSmall)

/** A work that was read last, as a picture on a vase. */
@Composable
private fun Cover(r: Recent, motif: Motif?, greek: Boolean, onOpen: () -> Unit) {
    val (ink, ground) = if (greek) Vase.glaze to Vase.clay else Vase.clay to Vase.ground
    val words = if (greek) Vase.glaze else Vase.cream
    Surface(onOpen, Modifier.size(216.dp, 168.dp), shape = MaterialTheme.shapes.extraLarge, color = ground) {
        Box(Modifier.drawBehind {
            val edge = 5.dp.toPx()
            drawRoundRect(ink, Offset(edge, edge), Size(size.width - 2 * edge, size.height - 2 * edge), CornerRadius(23.dp.toPx()), Stroke(1.2.dp.toPx()))
            val side = 72.dp.toPx()
            motif?.draw(this, Offset(size.width - side - 16.dp.toPx(), size.height - side - 16.dp.toPx()), side, ink, ground)
        }) {
            Column(Modifier.padding(20.dp, 16.dp).fillMaxSize()) {
                Text(r.author, color = words, fontFamily = Serif, fontStyle = FontStyle.Italic, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(r.title, Modifier.weight(1f), words, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(shownName(r.name), Modifier.widthIn(max = 92.dp), words, fontFamily = Serif, fontSize = 16.sp, maxLines = 2)
            }
        }
    }
}

@Composable
private fun AuthorRow(author: Author, motif: Motif?, favourite: Boolean, onStar: () -> Unit, onOpen: () -> Unit) = ListItem(
    { Text(author.name, style = MaterialTheme.typography.titleMedium) },
    Modifier.clickable(onClick = onOpen),
    leadingContent = { Medallion(motif, author.greek) },
    supportingContent = {
        val works = if (author.works.size == 1) author.works[0].title else "${author.works.size} works"
        Text("${if (author.greek) "Greek" else "Latin"} · $works", maxLines = 1, overflow = TextOverflow.Ellipsis)
    },
    trailingContent = { Star(favourite, onStar) },
)

@Composable
private fun Star(favourite: Boolean, onStar: () -> Unit) = IconButton(onStar) {
    Icon(if (favourite) Icons.starred else Icons.star, if (favourite) "Not a favourite" else "Favourite", tint = MaterialTheme.colorScheme.primary)
}

/** The titles that a summary has between asterisks, in italics. */
fun slanted(text: String) = buildAnnotatedString {
    text.split(Regex("\\*+")).let { parts ->
        // An asterisk without its fellow is one that is meant
        if (parts.size % 2 == 0) append(text)
        else parts.forEachIndexed { i, part -> if (i % 2 == 0) append(part) else withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { append(part) } }
    }
}

@Composable
private fun WorkRow(desk: Desk, work: Work, about: String = work.summary, under: Boolean = false) = ListItem(
    { Text(work.title, style = MaterialTheme.typography.titleSmall) },
    Modifier.clickable { desk.listed = work; desk.screens.add(Screen.Work) }.padding(start = if (under) 60.dp else 0.dp),
    supportingContent = if (about.isEmpty()) null else ({ Text(slanted(about), maxLines = 2, overflow = TextOverflow.Ellipsis) }),
)

/** The passages of a work. */
@Composable
fun WorkScreen(desk: Desk) {
    val work = desk.listed ?: return
    val names by produceState(emptyList<String>(), work) {
        value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { desk.shelves!!.library.passages(work.id) }.getOrDefault(emptyList()) }
    }
    val author = desk.shelves?.authors?.firstOrNull { a -> a.works.any { it.id == work.id } }
    val face = desk.faces.of(desk.settings.titleFace, Role.Title).family
    Scaffold(topBar = { Bar("", desk) { Star(work.id in desk.favourites()) { desk.favour(work.id) } } }) { inside ->
        LazyVerticalGrid(
            GridCells.Adaptive(132.dp), Modifier.padding(inside).fillMaxSize(), contentPadding = PaddingValues(16.dp, 0.dp, 16.dp, 32.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item(span = { GridItemSpan(maxLineSpan) }) {
                Column(Modifier.padding(horizontal = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    if (author != null) Medallion(desk.motifs.of(author.name), author.greek, 88.dp)
                    if (author != null) Text(author.name, Modifier.padding(top = 12.dp), color = MaterialTheme.colorScheme.onSurfaceVariant, fontFamily = Serif, fontStyle = FontStyle.Italic, fontSize = 21.sp)
                    Heading(work.title, face, 36)
                    Ornament()
                    Button({ desk.openFrom(work.id, null) }, Modifier.padding(top = 22.dp).widthIn(min = 260.dp).height(52.dp), colors = ButtonDefaults.buttonColors(Vase.clay, Vase.glaze)) { Text("Read from the beginning") }
                    var whole by rememberSaveable { mutableStateOf(false) }
                    if (work.summary.isNotEmpty()) Text(
                        remember(work) { slanted(work.summary) },
                        Modifier.widthIn(max = 620.dp).padding(vertical = 18.dp).clickable(onClickLabel = if (whole) "Show less" else "Show all") { whole = !whole }.animateContentSize(),
                        fontFamily = Serif, fontSize = 18.sp, lineHeight = 26.sp, maxLines = if (whole) Int.MAX_VALUE else 5, overflow = TextOverflow.Ellipsis,
                    ) else Spacer(Modifier.height(18.dp))
                }
            }
            items(names) { Place(shownName(it), it == desk.reading?.name && work.id == desk.reading?.work) { desk.openFrom(work.id, it) } }
        }
    }
}

/** A passage to choose. */
@Composable
fun Place(name: String, here: Boolean, onOpen: () -> Unit) {
    val colours = MaterialTheme.colorScheme
    Surface(onOpen, shape = MaterialTheme.shapes.medium, color = if (here) colours.primaryContainer else colours.surfaceContainer) {
        Text(
            name, Modifier.padding(horizontal = 8.dp, vertical = 13.dp), if (here) colours.onPrimaryContainer else colours.onSurface,
            fontFamily = Serif, fontSize = 18.sp, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
    }
}

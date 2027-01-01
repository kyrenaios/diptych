package io.kyrenaios.diptych

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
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
    var wanted by remember { mutableStateOf("") }
    var language by remember { mutableIntStateOf(0) }
    var open by remember { mutableStateOf<String?>(null) }
    val authors = remember(shelves, language) {
        shelves?.authors.orEmpty().filter { language == 0 || it.greek == (language == 1) }
    }
    val found = remember(authors, wanted) { if (wanted.isBlank()) null else search(authors, wanted) }
    val favourites = desk.favourites()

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
                    item { Label(author.name) }
                    items(works) { WorkRow(desk, it) }
                }
                return@LazyColumn
            }
            val recent = desk.recent()
            if (recent.isNotEmpty()) {
                item { Label("Continue reading") }
                items(recent.take(4)) { r ->
                    ListItem(
                        { Text(r.title) }, Modifier.clickable { if (r.work == desk.reading?.work) desk.screens.clear() else desk.openFrom(r.work, r.name) },
                        supportingContent = { Text("${r.author} · ${shownName(r.name)}") },
                    )
                }
            }
            fun group(title: String, all: List<Author>) {
                if (all.isEmpty()) return
                item { Label(title) }
                for (a in all) {
                    // An author may be in both groups
                    val id = "$title ${a.key}"
                    item(id) { AuthorRow(a, a.key in favourites, { desk.favour(a.key) }) { open = if (open == id) null else id } }
                    if (open == id) items(a.works) { WorkRow(desk, it) }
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
private fun Label(text: String) = Text(text, Modifier.padding(start = 16.dp, top = 16.dp, bottom = 4.dp), MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleSmall)

@Composable
private fun AuthorRow(author: Author, favourite: Boolean, onStar: () -> Unit, onOpen: () -> Unit) = ListItem(
    { Text(author.name) },
    Modifier.clickable(onClick = onOpen),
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

@Composable
private fun WorkRow(desk: Desk, work: Work, about: String = work.summary) = ListItem(
    { Text(work.title) },
    Modifier.clickable { desk.listed = work; desk.screens.add(Screen.Work) }.padding(start = 16.dp),
    supportingContent = if (about.isEmpty()) null else ({ Text(about, maxLines = 2, overflow = TextOverflow.Ellipsis) }),
)

/** The passages of a work. */
@Composable
fun WorkScreen(desk: Desk) {
    val work = desk.listed ?: return
    val names by produceState(emptyList<String>(), work) {
        value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { desk.shelves!!.library.passages(work.id) }.getOrDefault(emptyList()) }
    }
    Scaffold(topBar = { Bar(work.title, desk) { Star(work.id in desk.favourites()) { desk.favour(work.id) } } }) { inside ->
        LazyColumn(Modifier.padding(inside).fillMaxSize(), contentPadding = PaddingValues(bottom = 32.dp)) {
            item {
                Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                    if (work.summary.isNotEmpty()) Text(work.summary, style = MaterialTheme.typography.bodyMedium)
                    Button({ desk.openFrom(work.id, null) }, Modifier.padding(top = 12.dp)) { Text("Read from the beginning") }
                }
            }
            items(names) { ListItem({ Text(shownName(it)) }, Modifier.clickable { desk.openFrom(work.id, it) }) }
        }
    }
}

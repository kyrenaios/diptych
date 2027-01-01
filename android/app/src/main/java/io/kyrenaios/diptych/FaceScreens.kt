package io.kyrenaios.diptych

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val GREEK = "μῆνιν ἄειδε θεὰ Πηληϊάδεω"
private const val LATIN = "Arma virumque canō, Trōiae"

@Composable
fun FaceScreen(desk: Desk) {
    val role = desk.choosing
    val s = desk.settings
    val now = desk.faces.of(when (role) { Role.Greek -> s.greekFace; Role.Latin -> s.latinFace; Role.Title -> s.titleFace }, role)
    fun use(id: String) = when (role) { Role.Greek -> s.greekFace = id; Role.Latin -> s.latinFace = id; Role.Title -> s.titleFace = id }
    val all = desk.faces.all.filter { it.serves(role) }

    Scaffold(topBar = { Bar(role.title, desk) }) { inside ->
        LazyColumn(Modifier.padding(inside).fillMaxSize(), contentPadding = PaddingValues(bottom = 32.dp)) {
            item {
                Button({ desk.screens.add(Screen.AddFace) }, Modifier.fillMaxWidth().padding(16.dp)) {
                    Icon(Icons.add, null, Modifier.size(20.dp)); Text("Add a font from this phone", Modifier.padding(start = 8.dp))
                }
            }
            items(all, { it.id }) { face ->
                ListItem(
                    {
                        val sample = when (role) { Role.Greek -> GREEK; Role.Latin -> LATIN; Role.Title -> if (face.capitals) "ILIAD · ΙΛΙΑΣ" else "ILIAD" }
                        Text(sample, fontFamily = face.family, fontSize = 22.sp, maxLines = 1)
                    },
                    Modifier.clickable { use(face.id) },
                    supportingContent = { Text(face.name) },
                    trailingContent = {
                        Row {
                            if (face.folder != null) IconButton({ desk.faces.remove(face) }) { Icon(Icons.bin, "Remove ${face.name}") }
                            if (face.id == now.id) Icon(Icons.check, "In use", Modifier.padding(12.dp), MaterialTheme.colorScheme.primary)
                        }
                    },
                )
            }
            item { Text("The typefaces that come with the app are under the SIL Open Font License.", Modifier.padding(16.dp), style = MaterialTheme.typography.bodySmall) }
        }
    }
}

/** A font file from the phone: what it holds, and what to use it for. */
@Composable
fun AddFaceScreen(desk: Desk) {
    val context = desk.context
    val scope = rememberCoroutineScope()
    var regular by remember { mutableStateOf<Picked?>(null) }
    var italic by remember { mutableStateOf<Picked?>(null) }
    var bold by remember { mutableStateOf<Picked?>(null) }
    var trouble by remember { mutableStateOf<String?>(null) }

    @Composable
    fun picker(then: (Picked) -> Unit) = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) scope.launch {
            withContext(Dispatchers.IO) { runCatching { pick(context.contentResolver, uri, context.cacheDir) } }
                .onSuccess { trouble = null; then(it) }.onFailure { trouble = it.message }
        }
    }
    // Many file managers do not know that a font is one: so anything can be picked
    val any = arrayOf("*/*")
    val pickRegular = picker { regular = it; italic = null; bold = null }
    val pickItalic = picker { italic = it }
    val pickBold = picker { bold = it }

    Scaffold(topBar = { Bar("Add a font", desk) }) { inside ->
        Column(Modifier.padding(inside).fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            val font = regular
            trouble?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            if (font == null) {
                Text("Any .ttf or .otf file will do: from the Downloads folder, a card, or a cloud folder. It is copied into the app, so the file can be deleted afterwards.")
                Button({ pickRegular.launch(any) }, Modifier.fillMaxWidth()) { Text("Choose a file") }
                return@Column
            }
            val report = font.report
            val family by produceState<FontFamily?>(null, font) {
                value = withContext(Dispatchers.IO) { FontFamily(Font(File.createTempFile("shown", null, context.cacheDir).apply { writeBytes(font.bytes); deleteOnExit() })) }
            }
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp)) {
                    if (report.greek) Text("$GREEK Ἀχιλῆος", fontFamily = family, fontSize = 26.sp, lineHeight = 36.sp)
                    if (report.latin) Text(LATIN, fontFamily = family, fontSize = 22.sp)
                }
            }
            Text("${report.name.ifEmpty { "No name" }} (${font.file})")
            Finding(report.polytonic, "Greek with all accents", when {
                report.polytonic -> "Every letter of polytonic Greek is there"
                report.greek -> "It lacks letters such as ${report.missing.take(5).toList().joinToString(" ")}"
                else -> "It has no Greek"
            })
            Finding(report.latin, "Latin letters", if (report.latin) "For Latin, translations and notes" else "It has none")
            Finding(italic != null, "Italic", italic?.file ?: "Slanted by the app, unless you add the file")
            Finding(bold != null, "Bold", bold?.file ?: "Thickened by the app, unless you add the file")
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton({ pickItalic.launch(any) }) { Text("Add italic") }
                OutlinedButton({ pickBold.launch(any) }) { Text("Add bold") }
            }
            HorizontalDivider()
            var forGreek by remember(font) { mutableStateOf(report.polytonic && desk.choosing == Role.Greek) }
            var forLatin by remember(font) { mutableStateOf(report.latin && desk.choosing == Role.Latin) }
            var forTitles by remember(font) { mutableStateOf(report.latin && desk.choosing == Role.Title) }
            Use("Use for Greek", forGreek, report.polytonic) { forGreek = it }
            Use("Use for Latin and translation", forLatin, report.latin) { forLatin = it }
            Use("Use for titles", forTitles, report.latin) { forTitles = it }
            Button({
                scope.launch {
                    withContext(Dispatchers.IO) { runCatching { desk.faces.add(font, italic, bold) } }.onSuccess { id ->
                        if (forGreek) desk.settings.greekFace = id
                        if (forLatin) desk.settings.latinFace = id
                        if (forTitles) desk.settings.titleFace = id
                        desk.screens.removeLastOrNull()
                    }.onFailure { trouble = it.message }
                }
            }, Modifier.fillMaxWidth(), enabled = report.polytonic || report.latin) { Text("Add this font") }
        }
    }
}

@Composable
private fun Finding(good: Boolean, title: String, about: String) = Row(verticalAlignment = Alignment.CenterVertically) {
    Icon(if (good) Icons.check else Icons.close, if (good) "Yes" else "No", tint = if (good) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
    Column(Modifier.padding(start = 14.dp)) {
        Text(title)
        Text(about, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun Use(title: String, on: Boolean, can: Boolean, set: (Boolean) -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(can) { set(!on) }, verticalAlignment = Alignment.CenterVertically,
) {
    Text(title, Modifier.weight(1f), color = if (can) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.outline)
    Checkbox(on, set, enabled = can)
}

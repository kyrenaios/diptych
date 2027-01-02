package io.kyrenaios.diptych

import android.Manifest
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.ui.res.painterResource
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

const val RELEASES = "https://github.com/kyrenaios/diptych-texts/releases/latest"

/** Ways to the files that lead through a screen of Android's. */
class Ways(val start: (List<Load>) -> Unit, val open: () -> Unit)

val LocalWays = staticCompositionLocalOf<Ways> { error("none") }

/**
 * For all screens, and outside of them: if the one that asked is gone when
 * Android answers, the answer is lost.
 */
@Composable
fun rememberWays(desk: Desk) = Ways(starter(desk), opener(desk))

/** Starts downloads, once Android has been asked whether they may be shown. */
@Composable
private fun starter(desk: Desk): (List<Load>) -> Unit {
    var then by remember { mutableStateOf(emptyList<Load>()) }
    // They go on whatever the answer is, only without a notification
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { then.forEach { it.start() } }
    return { loads ->
        val granted = Build.VERSION.SDK_INT < 33 ||
            desk.context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == android.content.pm.PackageManager.PERMISSION_GRANTED
        if (granted) loads.forEach { it.start() } else { then = loads; ask.launch(Manifest.permission.POST_NOTIFICATIONS) }
    }
}

@Composable
private fun opener(desk: Desk): () -> Unit {
    val open = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { it?.let(desk::import) }
    return { open.launch(arrayOf("*/*")) }
}

/** The first start: what to get, and how. */
@Composable
fun WelcomeScreen(desk: Desk) {
    val settings = desk.settings
    val (start, open) = LocalWays.current.run { start to open }
    val wanted = remember { mutableStateMapOf<Load, Boolean>().apply { desk.loads.forEach { put(it, true) } } }
    val look = look(desk, true)
    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 20.dp)) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
            Image(painterResource(R.drawable.ic_leaves_vase), null, Modifier.padding(top = 8.dp).size(168.dp))
            Text("μῆνιν ἄειδε", Modifier, fontFamily = look.original, fontSize = 40.sp, lineHeight = 52.sp)
            Text("Sing the anger", fontFamily = look.latin, fontSize = 24.sp, fontStyle = FontStyle.Italic, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Ornament(Modifier.padding(top = 18.dp))
            Text("Get the library", Modifier.padding(top = 20.dp), style = MaterialTheme.typography.headlineSmall)
            Text(
                "The Greek and Latin classics, each with its translation, to read without a connection. Homer is here already.",
                Modifier.padding(vertical = 12.dp), textAlign = TextAlign.Center,
            )
            Card(Modifier.fillMaxWidth().padding(top = 8.dp)) {
                for (load in desk.loads) ListItem(
                    { Text(load.title) }, Modifier.clickable { wanted[load] = wanted[load] != true },
                    supportingContent = { Text("${load.about} · ${megabytes(load.usual)}") },
                    trailingContent = { Checkbox(wanted[load] == true, { wanted[load] = it }) },
                )
                WifiRow(settings)
            }
        }
        val some = desk.loads.filter { wanted[it] == true }
        Button({ settings.welcomed = true; start(some) }, Modifier.fillMaxWidth(), enabled = some.isNotEmpty()) { Text("Download in the background") }
        FilledTonalButton({ settings.welcomed = true; desk.screens.add(Screen.Files); open() }, Modifier.fillMaxWidth()) { Text("I have the file") }
        TextButton({ settings.welcomed = true }, Modifier.fillMaxWidth()) { Text("Later, read Homer now") }
    }
}

@Composable
private fun WifiRow(settings: Settings) = ListItem(
    { Text("Only on Wi-Fi") }, Modifier.clickable { settings.onlyWifi = !settings.onlyWifi },
    supportingContent = { Text("Not over a connection that is paid by volume") },
    trailingContent = { Switch(settings.onlyWifi, { settings.onlyWifi = it }) },
)

/** What is on the phone, what is coming in, and how to bring more. */
@Composable
fun FilesScreen(desk: Desk) {
    val (start, open) = LocalWays.current.run { start to open }
    var removing by remember { mutableStateOf<Load?>(null) }
    Scaffold(topBar = { Bar("Texts on this phone", desk) }) { inside ->
        Column(Modifier.padding(inside).fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
            for (load in desk.loads) LoadRow(load, { start(listOf(load)) }) { removing = load }
            ListItem({ Text("Homer") }, supportingContent = { Text("Came with the app") }, trailingContent = { Icon(Icons.check, "Here", tint = MaterialTheme.colorScheme.primary) })
            HorizontalDivider()
            desk.taking?.let { (there, size) ->
                ListItem(
                    { Text("Taking the file") },
                    supportingContent = {
                        if (size > 0 && there < size) LinearProgressIndicator({ there.toFloat() / size }, Modifier.fillMaxWidth().padding(top = 8.dp))
                        else LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 8.dp))
                    },
                )
            }
            ListItem(
                { Text("Open a file") }, Modifier.clickable(desk.taking == null, onClick = open),
                supportingContent = { Text("From the Downloads folder, a card or USB stick, or a cloud folder") }, trailingContent = { Icon(Icons.right, null) },
            )
            ListItem(
                { Text("How to get the files on a computer") }, Modifier.clickable { desk.screens.add(Screen.Help) },
                supportingContent = { Text("Step by step") }, trailingContent = { Icon(Icons.right, null) },
            )
            HorizontalDivider()
            WifiRow(desk.settings)
            if (desk.loads.any { it.here }) ListItem(
                { Text("Look for newer files") }, Modifier.clickable { desk.lookForNewer() },
                supportingContent = { Text(desk.news ?: "Nothing is replaced without asking") },
                trailingContent = if (desk.newer.isEmpty()) null else ({
                    TextButton({ start(desk.newer); desk.newer = emptyList() }) { Text("Download") }
                }),
            )
        }
    }
    removing?.let { load ->
        AlertDialog(
            { removing = null },
            confirmButton = { TextButton({ removing = null; desk.scope.launch { load.remove() } }) { Text("Remove") } },
            dismissButton = { TextButton({ removing = null }) { Text("Keep") } },
            title = { Text("Remove “${load.title}”?") },
            text = { Text("It frees ${megabytes(load.file.length())}. Your notes stay, and it can be downloaded again.") },
        )
    }
}

@Composable
private fun LoadRow(load: Load, onStart: () -> Unit, onRemove: () -> Unit) {
    val stage = load.stage
    ListItem(
        { Text(load.title) },
        supportingContent = {
            Column {
                Text(
                    when (stage) {
                        is Stage.Running -> "${megabytes(stage.there)} of ${megabytes(stage.size)} · goes on in the background"
                        is Stage.Waiting -> stage.why
                        is Stage.Checking -> "Checking…"
                        is Stage.Paused -> "Paused at ${megabytes(stage.there)} of ${megabytes(stage.size)}"
                        is Stage.Failed -> stage.why
                        Stage.Idle -> if (load.here) "${load.about} · ${megabytes(load.file.length())}" else "${load.about} · ${megabytes(load.usual)} to download"
                    },
                    color = if (stage is Stage.Failed) MaterialTheme.colorScheme.error else LocalContentColor.current,
                )
                val modifier = Modifier.fillMaxWidth().padding(top = 8.dp)
                when (stage) {
                    is Stage.Running -> LinearProgressIndicator({ stage.there.toFloat() / stage.size }, modifier)
                    is Stage.Paused -> LinearProgressIndicator({ stage.there.toFloat() / stage.size }, modifier)
                    is Stage.Checking -> LinearProgressIndicator(modifier)
                    else -> {}
                }
            }
        },
        trailingContent = {
            Row {
                when {
                    stage is Stage.Checking -> {}
                    stage.busy -> IconButton(load::pause) { Icon(Icons.pause, "Pause the download") }
                    stage is Stage.Paused -> {
                        IconButton(load::cancel) { Icon(Icons.close, "Forget the download") }
                        IconButton(onStart) { Icon(Icons.download, "Go on with the download") }
                    }
                    load.here -> IconButton(onRemove) { Icon(Icons.bin, "Remove ${load.title}") }
                    else -> IconButton(onStart) { Icon(Icons.download, "Download ${load.title}") }
                }
            }
        },
    )
}

/** Above the bar of the reader, while something is coming in. */
@Composable
fun Incoming(desk: Desk) {
    val load = desk.loads.firstOrNull { it.stage is Stage.Running } ?: desk.loads.firstOrNull { it.stage.busy } ?: return
    val stage = load.stage
    Surface({ desk.screens.add(Screen.Files) }, Modifier.widthIn(max = 560.dp).padding(bottom = 8.dp), shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.surfaceContainerHigh, shadowElevation = 3.dp) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
            Row {
                Text(load.title, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
                Text(
                    when (stage) { is Stage.Running -> "${megabytes(stage.there)} of ${megabytes(stage.size)}"; is Stage.Waiting -> stage.why; else -> "Checking…" },
                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (stage is Stage.Running) LinearProgressIndicator({ stage.there.toFloat() / stage.size }, Modifier.fillMaxWidth().padding(top = 6.dp))
        }
    }
}

@Composable
fun HelpScreen(desk: Desk) {
    val uris = LocalUriHandler.current
    Scaffold(topBar = { Bar("From a computer", desk) }) { inside ->
        Column(Modifier.padding(inside).fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 32.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text("If the phone has a slow or costly connection, get the files on a computer, and bring them over in whichever way is easiest.")
            Head("1. Download on the computer")
            Text("Open this page in a browser on the computer:")
            Text(RELEASES, Modifier.clickable { runCatching { uris.openUri(RELEASES) } }, MaterialTheme.colorScheme.primary)
            Text("Under “Assets”, download the file whose name begins with diptych-texts (${megabytes(desk.texts.usual)}), and if you want the dictionaries, the one that begins with diptych-dictionaries (${megabytes(desk.dictionaries.usual)}). Both end in .sqlite. Leave them as they are: there is nothing to unpack.")
            Head("2. Bring them to the phone")
            Way("By cable", "Connect the phone and unlock it. In the notification about USB, choose “File transfer”. The phone appears on the computer among the drives: copy the files into its Download folder. A Mac needs an app for this, such as OpenMTP.")
            Way("Through a cloud folder", "Put the files into Google Drive, Nextcloud, Dropbox or the like on the computer. There is no need to download them on the phone first: step 3 can open them there.")
            Way("On a card or USB stick", "Copy the files onto it, and put it into the phone.")
            Way("Without a cable", "Send the files with Quick Share, LocalSend, KDE Connect or Bluetooth. They mostly arrive in the Download folder.")
            Head("3. Open them in Diptych")
            Text("Go back, tap “Open a file”, and choose a file. Or, in the app where the file is, tap “Share” or “Open with” and choose Diptych. Diptych sees by itself which of the two files it is, checks it, and copies it. Afterwards the file in the Download folder can be deleted.")
            Head("If it does not work")
            Text("“The file is damaged” means that it was not copied whole: copy it once more. “Another version of Diptych” means that the app is older or newer than the file: update the app, and get the latest file.")
        }
    }
}

@Composable
private fun Head(text: String) = Text(text, Modifier.padding(top = 12.dp), style = MaterialTheme.typography.titleMedium)

@Composable
private fun Way(title: String, text: String) = Column {
    Text(title, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleSmall)
    Text(text)
}

package io.kyrenaios.diptych

import android.content.ContentResolver
import android.graphics.Typeface
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import io.kyrenaios.diptych.core.FontReport
import io.kyrenaios.diptych.core.readFont
import java.io.File
import java.nio.ByteBuffer
import java.util.Properties

/** What a typeface is for. */
enum class Role(val title: String) { Greek("Greek typeface"), Latin("Latin and translation"), Title("Titles") }

class Face(
    val id: String,
    val name: String,
    val family: FontFamily,
    val greek: Boolean = true,
    /** With the macrons that dictionaries need. */
    val latin: Boolean = false,
    /** For titles only: it lacks the accents. */
    val capitals: Boolean = false,
    /** Where the reader's own are kept. */
    val folder: File? = null,
) {
    fun serves(role: Role) = when (role) {
        Role.Greek -> greek && !capitals
        Role.Latin -> latin && !capitals
        Role.Title -> latin || capitals
    }
}

private fun family(regular: Int, italic: Int? = null, bold: Int? = null) = FontFamily(
    listOfNotNull(
        Font(regular),
        italic?.let { Font(it, style = FontStyle.Italic) },
        bold?.let { Font(it, FontWeight.Bold) },
    ),
)

private val included = listOf(
    Face("gfs_didot", "GFS Didot", family(R.font.gfs_didot, R.font.gfs_didot_italic, R.font.gfs_didot_bold), latin = true),
    Face("gfs_porson", "GFS Porson", family(R.font.gfs_porson)),
    Face("gfs_artemisia", "GFS Artemisia", family(R.font.gfs_artemisia), latin = true),
    Face("gfs_neohellenic", "GFS Neohellenic", family(R.font.gfs_neohellenic), latin = true),
    Face("gfs_bodoni", "GFS Bodoni", family(R.font.gfs_bodoni), latin = true),
    Face("gfs_olga", "GFS Olga", family(R.font.gfs_olga)),
    Face("gfs_baskerville", "GFS Baskerville", family(R.font.gfs_baskerville)),
    Face("gfs_solomos", "GFS Solomos", family(R.font.gfs_solomos)),
    Face("gfs_theokritos", "GFS Theokritos", family(R.font.gfs_theokritos)),
    Face("gfs_galatea", "GFS Galatea", family(R.font.gfs_galatea), latin = true),
    Face("gfs_gazis", "GFS Gazis", family(R.font.gfs_gazis)),
    Face("eb_garamond", "EB Garamond", family(R.font.eb_garamond, R.font.eb_garamond_italic, R.font.eb_garamond_bold), latin = true),
    Face("gfs_nicefore", "GFS Nicefore", family(R.font.gfs_nicefore), capitals = true),
)

/** A font file that was picked, before it is added. */
class Picked(val file: String, val bytes: ByteArray, val report: FontReport)

/** The typefaces that come with the app, and those of the reader. */
class Faces(private val folder: File) {
    var own by mutableStateOf(load())
        private set

    val all get() = own + included

    fun of(id: String, role: Role): Face = all.firstOrNull { it.id == id && it.serves(role) }
        ?: included.first { it.serves(role) && (role != Role.Latin || it.id == "eb_garamond") && (role != Role.Title || it.capitals) }

    private fun load() = folder.listFiles { f -> f.isDirectory }.orEmpty().sortedBy { it.name }.mapNotNull { runCatching { read(it) }.getOrNull() }

    private fun read(at: File): Face {
        val about = Properties().apply { File(at, "about").reader().use { load(it) } }
        fun style(name: String, weight: FontWeight, style: FontStyle) = File(at, name).takeIf { it.exists() }?.let { Font(it, weight, style) }
        val fonts = listOfNotNull(
            style("regular", FontWeight.Normal, FontStyle.Normal),
            style("italic", FontWeight.Normal, FontStyle.Italic),
            style("bold", FontWeight.Bold, FontStyle.Normal),
        )
        fun has(key: String) = about.getProperty(key) == "true"
        return Face("own:${at.name}", about.getProperty("name"), FontFamily(fonts), has("greek"), has("latin"), folder = at)
    }

    /** Keep a font with the other styles of it, and give its id. */
    fun add(regular: Picked, italic: Picked?, bold: Picked?): String {
        val at = File(folder, System.currentTimeMillis().toString()).apply { mkdirs() }
        try {
            for ((name, font) in listOf("regular" to regular, "italic" to italic, "bold" to bold)) {
                if (font != null) File(at, name).writeBytes(font.bytes)
            }
            val about = Properties().apply {
                setProperty("name", regular.report.name.ifEmpty { regular.file })
                setProperty("greek", regular.report.polytonic.toString())
                setProperty("latin", regular.report.latin.toString())
            }
            File(at, "about").writer().use { about.store(it, null) }
        } catch (e: Exception) {
            at.deleteRecursively()
            throw e
        }
        own = load()
        return "own:${at.name}"
    }

    fun remove(face: Face) {
        face.folder?.deleteRecursively()
        own = load()
    }
}

/** Read a file that the reader picked. Throws, with words for them, if it is no font. */
fun pick(resolver: ContentResolver, uri: Uri, scratch: File): Picked {
    val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
        ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "This file"
    val bytes = resolver.openInputStream(uri)?.use { from ->
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(1 shl 16)
        while (true) {
            val n = from.read(buffer)
            if (n < 0) break
            out.write(buffer, 0, n)
            require(out.size() <= 40 shl 20) { "$name is too large for a font." }
        }
        out.toByteArray()
    } ?: error("$name cannot be read.")
    return judge(name, bytes, scratch)
}

fun judge(name: String, bytes: ByteArray, scratch: File): Picked {
    val report = readFont(ByteBuffer.allocateDirect(bytes.size).apply { put(bytes); flip() })
    requireNotNull(report) { "$name is not a font that Android can show. It takes .ttf and .otf files." }
    // Android has the last word on whether it can draw it
    val file = File.createTempFile("font", null, scratch)
    try {
        file.writeBytes(bytes)
        runCatching { Typeface.Builder(file).build()!! }.getOrElse { error("Android cannot show $name.") }
    } finally {
        file.delete()
    }
    return Picked(name, bytes, report)
}

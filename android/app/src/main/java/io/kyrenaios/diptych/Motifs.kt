package io.kyrenaios.diptych

import android.content.Context
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import org.json.JSONArray
import org.json.JSONObject

/** A picture in the manner of the vases, in a square of 64: silhouettes, with the details cut out of them. */
class Motif(json: JSONObject) {
    private class Stroked(val path: Path, val width: Float)

    private val groups = json.getJSONArray("groups").each { g -> (g as JSONArray).each { s -> (s as JSONObject).run { Stroked(path(getString("d")), optDouble("w", 0.0).toFloat()) } } }
    private val cuts = json.getJSONArray("cuts").each(::stroked)
    private val lines = json.getJSONArray("lines").each(::stroked)

    private fun stroked(of: Any) = (of as JSONArray).run { Stroked(path(getString(0)), getDouble(1).toFloat()) }

    /** Draw it into a square of this size. */
    fun draw(scope: DrawScope, at: Offset, size: Float, ink: Color, ground: Color) = with(scope) {
        fun line(s: Stroked, colour: Color) = drawPath(s.path, colour, style = Stroke(s.width, cap = StrokeCap.Round, join = StrokeJoin.Round))
        translate(at.x, at.y) {
            scale(size / 64f, Offset.Zero) {
                lines.forEach { line(it, ink) }
                groups.forEachIndexed { i, group ->
                    // What lies above keeps clear of what lies below
                    if (i > 0) group.forEach { line(Stroked(it.path, it.width + 5.2f), ground) }
                    group.forEach { if (it.width > 0) line(it, ink) else drawPath(it.path, ink, style = Fill) }
                }
                cuts.forEach { line(it, ground) }
            }
        }
    }

    companion object {
        private fun path(d: String) = PathParser().parsePathString(d).toPath()
        private fun <T> JSONArray.each(make: (Any) -> T) = List(length()) { make(get(it)) }
    }
}

/** The pictures of the authors, by their names. */
class Motifs(context: Context) {
    private val all by lazy { JSONObject(context.assets.open("motifs.json").use { it.readBytes().decodeToString() }) }
    private val made = HashMap<String, Motif?>()

    /** Read the file, which takes a moment, before the first is wanted. */
    fun load() { all.length() }

    fun of(author: String): Motif? = made.getOrPut(author) { all.optJSONObject(author)?.let(::Motif) }
}

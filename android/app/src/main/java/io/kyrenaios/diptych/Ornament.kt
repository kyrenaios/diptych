package io.kyrenaios.diptych

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The app's own serif, for headings; what is read is in the reader's choice. */
val Serif = FontFamily(
    Font(R.font.eb_garamond), Font(R.font.eb_garamond_italic, style = FontStyle.Italic), Font(R.font.eb_garamond_bold, FontWeight.Bold),
)

/** Android's sizes for what is small, and the serif for what is a heading. */
val Letters = Typography().run {
    fun serif(size: Int, line: Int) = TextStyle(fontFamily = Serif, fontSize = size.sp, lineHeight = line.sp)
    copy(
        headlineLarge = serif(36, 42), headlineMedium = serif(32, 38), headlineSmall = serif(28, 34),
        titleLarge = serif(25, 30), titleMedium = serif(21, 27), titleSmall = serif(18, 24),
    )
}

/** The title of a work in capitals, as large as its length and its longest word allow. */
@Composable
fun Heading(title: String, face: FontFamily, largest: Int) = BoxWithConstraints(Modifier.padding(top = 6.dp, bottom = 14.dp)) {
    val words = title.uppercase(java.util.Locale.ROOT)
    fun style(size: Float) = TextStyle(fontFamily = face, fontSize = size.sp, lineHeight = (size * 1.2f).sp, letterSpacing = 1.5.sp, textAlign = TextAlign.Center)
    val measurer = rememberTextMeasurer()
    val room = constraints.maxWidth
    val size = remember(words, face, largest, room, LocalDensity.current) {
        var size = when { words.length > 40 -> 23f; words.length > 18 -> 29f; else -> largest.toFloat() }
        while (size > 12 && words.split(' ').any { measurer.measure(it, style(size), softWrap = false).size.width > room }) size -= 1
        size
    }
    Text(words, style = style(size))
}

/** A meander between two rules, as around the neck of a vase. */
@Composable
fun Ornament(modifier: Modifier = Modifier) {
    val colour = MaterialTheme.colorScheme.primary
    Canvas(modifier.width(196.dp).height(11.dp)) {
        val u = size.height / 11f
        val keys = 7
        val wide = 12 * u
        val from = (size.width - keys * wide) / 2
        val foot = size.height - u
        val path = Path()
        repeat(keys) { i ->
            val x = from + i * wide
            path.moveTo(x, foot); path.lineTo(x + 2 * u, foot); path.lineTo(x + 2 * u, u)
            path.lineTo(x + 10 * u, u); path.lineTo(x + 10 * u, 6.5f * u); path.lineTo(x + 5.7f * u, 6.5f * u)
            path.moveTo(x + 2 * u, foot); path.lineTo(x + wide, foot)
        }
        drawPath(path, colour, style = Stroke(1.5f * u, join = StrokeJoin.Miter))
        for ((a, b) in listOf(0f to from, size.width - from to size.width)) drawLine(colour.copy(alpha = .6f), Offset(a, foot), Offset(b, foot), 1.5f * u)
    }
}

/** The picture of an author on a vase: black on clay for a Greek, and for a Roman clay on black. */
@Composable
fun Medallion(motif: Motif?, greek: Boolean, size: Dp = 48.dp) {
    val (ink, ground) = if (greek) Vase.glaze to Vase.clay else Vase.clay to Vase.ground
    Canvas(Modifier.size(size)) {
        val u = this.size.width / 64
        drawCircle(ground)
        drawCircle(ink, 29.5f * u, style = Stroke((if (greek) 1.2f else 1.6f) * u))
        val side = 64 * .76f * u
        motif?.draw(this, Offset((this.size.width - side) / 2, (this.size.width - side) / 2), side, ink, ground)
    }
}

/** The form of a word, such as “aor ind mid 1st sg”. */
@Composable
fun Pill(text: String) = Surface(shape = CircleShape, color = MaterialTheme.colorScheme.secondaryContainer) {
    Text(text, Modifier.padding(horizontal = 10.dp, vertical = 3.dp), MaterialTheme.colorScheme.onSecondaryContainer, style = MaterialTheme.typography.bodySmall)
}

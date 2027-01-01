package io.kyrenaios.diptych

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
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

/** A rule with a lozenge in the middle, as on a title page. */
@Composable
fun Ornament(modifier: Modifier = Modifier) {
    val colour = MaterialTheme.colorScheme.secondary
    Canvas(modifier.width(132.dp).height(10.dp)) {
        val (x, y) = center
        val r = 3.5.dp.toPx()
        val gap = 10.dp.toPx()
        val thin = 1.dp.toPx()
        drawLine(colour.copy(alpha = .55f), Offset(0f, y), Offset(x - gap, y), thin)
        drawLine(colour.copy(alpha = .55f), Offset(x + gap, y), Offset(size.width, y), thin)
        drawPath(Path().apply { moveTo(x, y - r); lineTo(x + r, y); lineTo(x, y + r); lineTo(x - r, y); close() }, colour)
    }
}

/** The first letter of a name, in the typeface of the titles. */
@Composable
fun Medallion(name: String, greek: Boolean, face: FontFamily) {
    val colours = MaterialTheme.colorScheme
    Box(
        Modifier.size(44.dp).background(if (greek) colours.secondaryContainer else colours.tertiaryContainer, CircleShape).clearAndSetSemantics { },
        Alignment.Center,
    ) {
        Text(
            name.first { it.isLetter() }.uppercase(), fontFamily = face, fontSize = 21.sp,
            color = if (greek) colours.onSecondaryContainer else colours.onTertiaryContainer,
        )
    }
}

/** The form of a word, such as “aor ind mid 1st sg”. */
@Composable
fun Pill(text: String) = Surface(shape = CircleShape, color = MaterialTheme.colorScheme.secondaryContainer) {
    Text(text, Modifier.padding(horizontal = 10.dp, vertical = 3.dp), MaterialTheme.colorScheme.onSecondaryContainer, style = MaterialTheme.typography.bodySmall)
}

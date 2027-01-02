package io.kyrenaios.diptych

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class MotifTest {
    private val context = RuntimeEnvironment.getApplication()

    @Test
    fun everyPictureIsDrawnAndNoTwoAreTheSame() {
        val motifs = Motifs(context)
        val names = JSONObject(context.assets.open("motifs.json").use { it.readBytes().decodeToString() }).keys().asSequence().toList()
        val seen = ArrayList<Pair<String, IntArray>>()
        for (name in names) {
            val image = ImageBitmap(64, 64)
            CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(image), Size(64f, 64f)) { motifs.of(name)!!.draw(this, Offset.Zero, 64f, Color.Black, Color.White) }
            val pixels = image.toPixelMap().buffer
            val inked = pixels.count { it == 0xff000000.toInt() }
            assertTrue("$name: $inked", inked in 150..3200)
            // How many pixels are another colour in the picture most like it
            for ((other, theirs) in seen) assertTrue("$name and $other", pixels.indices.count { pixels[it] != theirs[it] } > 300)
            seen += name to pixels
        }
        assertEquals(null, motifs.of("Nobody"))
    }
}

package io.kyrenaios.diptych

import android.graphics.Bitmap
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import java.io.File
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w390dp-h844dp-xhdpi")
class TouchTest {
    @get:Rule
    val rule = createAndroidComposeRule<MainActivity>()

    private val desk get() = (rule.activity.application as App).desk

    @Before
    fun begin() {
        rule.waitUntil(20_000) { desk.reading != null }
        rule.runOnUiThread { desk.settings.welcomed = true; desk.settings.verseFlips = true }
        rule.waitForIdle()
    }

    private fun chosen(text: String) {
        rule.runOnUiThread { desk.trouble = null }
        assertEquals(text, marked())
    }

    /** What is marked as chosen on the page that is seen. */
    private fun marked(): String {
        // The hidden side has no marks
        return rule.onAllNodes(hasAnyAncestor(hasTestTag("original") or hasTestTag("translation"))).fetchSemanticsNodes().mapNotNull { node ->
            val text = node.config.getOrNull(SemanticsProperties.Text)?.firstOrNull() ?: return@mapNotNull null
            text.getStringAnnotations("chosen", 0, text.length).lastOrNull()?.let { text.text.substring(it.start, it.end) }
        }.joinToString("\n")
    }

    private fun side(tag: String) = rule.onNodeWithTag(tag)

    private fun line(tag: String, start: String) =
        rule.onNode(hasText(start, substring = true) and hasAnyAncestor(hasTestTag(tag)))

    /** Where a word of a line is, on the screen. */
    private fun at(tag: String, start: String, word: String): Offset {
        val node = line(tag, start).fetchSemanticsNode()
        val got = mutableListOf<TextLayoutResult>()
        node.config[SemanticsActions.GetTextLayoutResult].action!!(got)
        val from = got[0].layoutInput.text.text.indexOf(word)
        assertTrue("$word in $start", from >= 0)
        val box = got[0].getBoundingBox(from + word.length / 2)
        return node.positionInRoot + box.center
    }

    private fun touch(block: TouchInjectionScope.() -> Unit) {
        rule.onRoot().performTouchInput(block)
        rule.waitForIdle()
    }

    private fun shoot(name: String) {
        val dir = File(System.getProperty("shots")!!).apply { mkdirs() }
        rule.runOnUiThread {
            val view = rule.activity.window.decorView
            val picture = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
            view.draw(android.graphics.Canvas(picture))
            File(dir, "$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    private fun top(tag: String): Float {
        val node = side(tag).fetchSemanticsNode()
        return node.config[SemanticsProperties.VerticalScrollAxisRange].value()
    }

    private fun flipped() = rule.onAllNodesWithContentDescription("Show the original").fetchSemanticsNodes().isNotEmpty()

    @Test
    fun aTapChoosesTheWordAndOpensTheDictionary() {
        for (word in listOf("μῆνιν", "ἄειδε", "Ἀχιλῆος")) {
            val p = at("original", "μῆνιν ἄειδε", word)
            touch { click(p) }
            rule.onNodeWithText("The dictionaries are not on this phone yet.").assertExists()
            chosen(word)
            androidx.test.espresso.Espresso.pressBack()
            rule.waitForIdle()
            assertEquals("", marked())
        }
    }

    @Test
    fun holdAndDragChoosesWholeWords() {
        val a = at("original", "μῆνιν ἄειδε", "ἄειδε")
        val b = at("original", "μῆνιν ἄειδε", "Πηληϊάδεω")
        touch { down(a); advanceEventTime(700); moveTo((a + b) / 2f); moveTo(b); up() }
        chosen("ἄειδε θεὰ Πηληϊάδεω")
        shoot("held")
        // Then the end handle, which hangs below the last letter, back to θεὰ
        val node = line("original", "μῆνιν ἄειδε").fetchSemanticsNode()
        val got = mutableListOf<TextLayoutResult>()
        node.config[SemanticsActions.GetTextLayoutResult].action!!(got)
        val text = got[0].layoutInput.text.text
        val d = rule.density.density
        val foot = node.positionInRoot + got[0].getBoundingBox(text.indexOf("Πηληϊάδεω") + 8).bottomRight + Offset(9 * d, 9 * d)
        val to = at("original", "μῆνιν ἄειδε", "θεὰ")
        touch { down(foot); moveTo(Offset((foot.x + to.x) / 2, foot.y)); moveTo(Offset(to.x + 9 * d, foot.y)); up() }
        chosen("ἄειδε θεὰ")
    }

    @Test
    fun aHeldWordShowsItsMeaningAndOpensTheDictionary() {
        val a = at("original", "μῆνιν ἄειδε", "ἄειδε")
        touch { down(a); advanceEventTime(700); up() }
        chosen("ἄειδε")
        rule.onNodeWithText("Underline").assertExists()
        rule.onNodeWithText("Look it up").performClick()
        rule.onNodeWithText("The dictionaries are not on this phone yet.").assertExists()
    }

    @Test
    fun aScrollChoosesNothingAndDoesNotFlip() {
        val before = top("original")
        touch { swipe(Offset(400f, 1100f), Offset(420f, 500f), 250) }
        assertTrue(top("original") > before)
        assertEquals("", marked())
        assertFalse(flipped())
    }

    /** The lines on the page of this side, by their index, and how far down they are. */
    private fun heights(tag: String): Map<Int, Float> {
        val lines = desk.reading!!.lines
        val page = side(tag).fetchSemanticsNode()
        return lines.withIndex().mapNotNull { (i, line) ->
            val text = if (tag == "translation") line.translation.text else line.source.text
            val node = rule.onAllNodes(hasText(text) and hasAnyAncestor(hasTestTag(tag))).fetchSemanticsNodes().firstOrNull()
            node?.let { i to it.positionInRoot.y - page.positionInRoot.y }
        }.filter { it.second >= 0 && it.second < page.size.height }.toMap()
    }

    @Test
    fun aDragGoesOverSeveralLinesAndBack() {
        val a = at("original", "μῆνιν ἄειδε", "Πηληϊάδεω")
        val b = at("original", "πολλὰς", "ἰφθίμους")
        touch { down(a); advanceEventTime(700); moveTo((a + b) / 2f); moveTo(b); up() }
        val three = marked()
        assertEquals(three, 11, three.split(Regex("\\s+")).size)
        assertEquals(3, three.lines().size)
        shoot("lines")
        rule.onNodeWithContentDescription("Clear the choice").performClick()
        // Upwards it is the same
        touch { down(b); advanceEventTime(700); moveTo((a + b) / 2f); moveTo(a); up() }
        chosen(three)
    }

    @Test
    fun aDragToTheEdgeScrollsOn() {
        val a = at("original", "μῆνιν ἄειδε", "ἄειδε")
        val page = side("original").fetchSemanticsNode()
        val low = Offset(a.x, page.positionInRoot.y + page.size.height - 20f)
        rule.onRoot().performTouchInput { down(a); advanceEventTime(700); moveTo((a + low) / 2f); moveTo(low) }
        rule.mainClock.advanceTimeBy(1500)
        rule.onRoot().performTouchInput { up() }
        rule.waitForIdle()
        assertTrue(top("original") > 0f)
        assertTrue(marked(), marked().lines().size > 4)
    }

    @Test
    fun aSwipeFlipsToTheTranslationAndNothingMoves() {
        touch { swipe(Offset(400f, 1200f), Offset(400f, 300f), 900) }
        val place = top("original")
        val before = heights("original")
        val head = side("original").fetchSemanticsNode().positionInRoot.y
        shoot("before-flip")
        touch { swipe(Offset(650f, 700f), Offset(150f, 710f), 300) }
        assertTrue(flipped())
        shoot("flipped")
        val after = heights("translation")
        val anchor = before.entries.last { it.value <= 700f - head }.key
        val moved = before.keys.intersect(after.keys).associateWith { after[it]!! - before[it]!! }
        println("MOVED line $anchor at the finger; $moved; page ${side("translation").fetchSemanticsNode().size.height}")
        assertEquals(0f, moved[anchor]!!, 12f)
        assertTrue(rule.onAllNodes(hasText("μῆνιν", substring = true) and hasAnyAncestor(hasTestTag("translation"))).fetchSemanticsNodes().isEmpty())
        touch { swipe(Offset(150f, 700f), Offset(650f, 690f), 300) }
        assertFalse(flipped())
        assertEquals(place, top("original"), 0f)
    }

    @Test
    fun theOriginalFollowsATranslationThatWasScrolled() {
        rule.onNodeWithContentDescription("Show the translation").performClick()
        rule.waitForIdle()
        touch { swipe(Offset(400f, 1200f), Offset(400f, 300f), 900) }
        val there = heights("translation").keys
        rule.onNodeWithContentDescription("Show the original").performClick()
        rule.waitForIdle()
        assertTrue(heights("original").keys.intersect(there).size > there.size / 2)
    }

    @Test
    fun smallSwipesFlipAndSlantingScrollsDoNot() {
        // A flick of the thumb, slanting
        touch { swipe(Offset(500f, 900f), Offset(400f, 840f), 120) }
        assertTrue(flipped())
        // A slow pull of a fifth of the width
        touch { swipe(Offset(300f, 900f), Offset(470f, 900f), 900) }
        assertFalse(flipped())
        // A scroll along the arc of a thumb
        touch { swipe(Offset(400f, 1200f), Offset(620f, 800f), 250) }
        assertFalse(flipped())
        // A touch that hardly moves sideways
        touch { swipe(Offset(400f, 700f), Offset(360f, 700f), 900) }
        assertFalse(flipped())
    }

    @Test
    fun theButtonFlipsAndTheTranslationCanBeChosen() {
        rule.onNodeWithContentDescription("Show the translation").performClick()
        rule.waitForIdle()
        val p = at("translation", "Sing, goddess", "goddess")
        touch { click(p) }
        chosen("goddess")
        shoot("translation")
    }
}

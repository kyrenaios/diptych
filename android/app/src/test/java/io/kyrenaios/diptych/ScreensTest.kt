package io.kyrenaios.diptych

import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.width
import androidx.activity.compose.setContent
import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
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
class ScreensTest {
    @get:Rule
    val rule = createAndroidComposeRule<MainActivity>()

    private val desk get() = (rule.activity.application as App).desk

    @Before
    fun begin() {
        rule.runOnUiThread { desk.settings.welcomed = true }
        rule.waitUntil(20_000) { desk.reading != null }
    }

    private fun shoot(name: String) {
        rule.waitForIdle()
        val dir = File(System.getProperty("shots")!!).apply { mkdirs() }
        rule.runOnUiThread {
            val view = rule.activity.window.decorView
            val picture = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
            view.draw(android.graphics.Canvas(picture))
            File(dir, "$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    @Test
    fun itBeginsWithTheIliadAndGoesOn() {
        assertEquals("Iliad" to "1.1-1.69", desk.reading!!.run { title to name })
        shoot("parallel")
        rule.onNodeWithContentDescription("Previous passage").assertIsNotEnabled()
        rule.onNodeWithContentDescription("Next passage").performClick()
        rule.waitUntil(5000) { desk.reading!!.name == "1.70-1.137" }
        shoot("next")
    }

    @Test
    fun aLongWordInATitleIsNotBroken() {
        rule.runOnUiThread {
            rule.activity.setContent { androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.width(260.dp)) { Heading("Metamorphoses", desk.faces.of(desk.settings.titleFace, Role.Title).family, 40) } }
        }
        val got = mutableListOf<androidx.compose.ui.text.TextLayoutResult>()
        rule.onNodeWithText("METAMORPHOSES").fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsActions.GetTextLayoutResult].action!!(got)
        assertEquals(1, got[0].lineCount)
        assertTrue(got[0].layoutInput.style.fontSize.value in 16f..39f)
    }

    @Test
    fun theLibraryOpensAWork() {
        rule.onNodeWithContentDescription("Library").performClick()
        rule.onAllNodesWithText("Homer").onLast().performClick()
        shoot("library")
        rule.onNodeWithText("Odyssey").performClick()
        rule.onNodeWithText("Read from the beginning").performClick()
        rule.waitUntil(5000) { desk.reading!!.title == "Odyssey" && desk.screens.isEmpty() }
        assertEquals(listOf("Odyssey", "Iliad"), desk.recent().map { it.title })
    }

    @Test
    fun aReferenceOpensItsPassageAtTheLine() {
        rule.onNode(hasText("1.1 – 1.69") and hasClickAction()).performClick()
        rule.onNode(hasSetTextAction()).performTextInput("9.410")
        rule.onNode(hasSetTextAction()).performImeAction()
        rule.waitUntil(5000) { desk.reading!!.name.startsWith("9.") }
        rule.waitForIdle()
        val line = desk.reading!!.lines[desk.reading!!.passage.find("9.410")!!.toInt()]
        rule.onNodeWithText(line.source.text).assertIsDisplayed()
        shoot("reference")
    }

    @Test
    fun aNoteIsKeptShownAndDeleted() {
        rule.onNodeWithContentDescription("Notes").performClick()
        rule.onNodeWithText("Write about the passage").performClick()
        rule.onNode(hasSetTextAction()).performTextInput("The proem")
        rule.onNodeWithText("Keep").performClick()
        rule.waitUntil(5000) { desk.reading!!.entries.size == 1 }
        rule.runOnUiThread { desk.addNote(desk.reading!!.passage.choose(io.kyrenaios.diptych.core.Side.SOURCE, 0u, 0u, 1u, 3u), "") }
        rule.waitUntil(5000) { desk.reading!!.entries.size == 2 }
        rule.onNodeWithText("The proem").assertExists()
        rule.runOnUiThread { desk.reading!!.entries.forEach { desk.deleteNote(it.id) } }
        rule.waitUntil(5000) { desk.reading!!.entries.isEmpty() }
    }

    @Test
    fun theAppearanceChangesAndStays() {
        rule.onNodeWithText("Aa").performClick()
        rule.onNodeWithContentDescription("Verse: original only").performClick()
        assertTrue(desk.settings.verseFlips)
        rule.onNodeWithText("GFS Didot").performClick()
        rule.onNodeWithText("GFS Porson").performClick()
        shoot("faces")
        assertEquals("gfs_porson", desk.settings.greekFace)
        // One without Latin letters is not offered for Latin
        rule.runOnUiThread { desk.choosing = Role.Latin }
        rule.onNodeWithText("GFS Porson").assertDoesNotExist()
        assertEquals("gfs_porson", Settings(rule.activity.getSharedPreferences("diptych", 0)).greekFace)
    }

    @Test
    fun aFontFileIsJudgedAddedAndRemoved() {
        fun bytes(id: Int) = rule.activity.resources.openRawResource(id).use { it.readBytes() }
        val didot = judge("didot.otf", bytes(R.font.gfs_didot), rule.activity.cacheDir)
        assertTrue(didot.report.polytonic && didot.report.latin)
        assertFalse(judge("porson.otf", bytes(R.font.gfs_porson), rule.activity.cacheDir).report.latin)
        assertFalse(judge("nicefore.otf", bytes(R.font.gfs_nicefore), rule.activity.cacheDir).report.polytonic)
        assertTrue(runCatching { judge("x.txt", "not a font".toByteArray(), rule.activity.cacheDir) }.isFailure)
        rule.runOnUiThread {
            val id = desk.faces.add(didot, null, null)
            assertEquals(id, desk.faces.of(id, Role.Greek).id)
            desk.settings.greekFace = id
        }
        shoot("own-font")
        rule.runOnUiThread { desk.faces.remove(desk.faces.own.single()) }
        // And without it, the first that comes with the app
        assertEquals("gfs_didot", desk.faces.of(desk.settings.greekFace, Role.Greek).id)
    }
}

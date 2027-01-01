package io.kyrenaios.diptych

import android.graphics.Bitmap
import androidx.compose.ui.semantics.SemanticsActions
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

/** A tablet, and a phone on its side. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w1280dp-h800dp-mdpi")
class WideTest {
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
        rule.runOnUiThread {
            val view = rule.activity.window.decorView
            val picture = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
            view.draw(android.graphics.Canvas(picture))
            File(File(System.getProperty("shots")!!).apply { mkdirs() }, "$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    private fun line(text: String) = rule.onAllNodesWithText(text, substring = true).onFirst()

    @Test
    fun theSidesStandBesideEachOtherAndThePaneBesideThem() {
        val greek = line("μῆνιν ἄειδε").getBoundsInRoot()
        val english = line("Sing, goddess").getBoundsInRoot()
        assertTrue(english.left > greek.right && english.top < greek.bottom)
        rule.onNodeWithContentDescription("Notes").performClick()
        rule.onNodeWithText("Write about the passage").assertExists()
        shoot("wide-notes")
        // The page can still be used, in both columns
        line("Sing, goddess").performTouchInput { longClick(centerLeft + androidx.compose.ui.geometry.Offset(10f, 0f)) }
        rule.onNodeWithText("Underline").assertExists()
        rule.onNodeWithContentDescription("Clear the choice").performClick()
        line("μῆνιν ἄειδε").performTouchInput { click(centerLeft + androidx.compose.ui.geometry.Offset(10f, 0f)) }
        rule.onNodeWithText("Explain here").assertExists()
        shoot("wide-word")
        rule.onNodeWithContentDescription("Close").performClick()
        rule.onNodeWithText("Write about the passage").assertExists()
        rule.onNodeWithContentDescription("Notes").performClick()
        rule.onNodeWithText("Write about the passage").assertDoesNotExist()
    }

    @Test
    @Config(qualifiers = "w844dp-h390dp-night-xhdpi")
    fun aPhoneOnItsSideHasOneBar() {
        rule.onNodeWithContentDescription("Next passage").assertExists()
        shoot("low")
    }

    @Test
    fun aScreenReaderCanDoWhatAFingerDoes() {
        val actions = line("μῆνιν ἄειδε").fetchSemanticsNode().config[SemanticsActions.CustomActions]
        rule.runOnUiThread { assertTrue(actions.first { it.label == "Look up ἄειδε" }.action()) }
        rule.onNodeWithText("Explain here").assertExists()
        rule.runOnUiThread { assertTrue(actions.first { it.label == "Choose this line" }.action()) }
        rule.onNodeWithText("Underline").assertExists()
    }

    @Test
    fun aNoteIsShownWithItsWordAndLeadsToItsLine() {
        rule.runOnUiThread {
            val at = desk.reading!!.lines.indexOfFirst { "χολωθεὶς" in it.source.text }
            val from = desk.reading!!.lines[at].source.text.indexOf("χολωθεὶς")
            desk.addNote(desk.reading!!.passage.choose(io.kyrenaios.diptych.core.Side.SOURCE, at.toUInt(), from.toUInt(), at.toUInt(), from.toUInt()), "Angry at the king")
        }
        rule.waitUntil(5_000) { desk.reading!!.entries.isNotEmpty() }
        val line = line("χολωθεὶς").fetchSemanticsNode().config[SemanticsActions.CustomActions]
        rule.runOnUiThread { line.first { it.label == "Look up χολωθεὶς" }.action() }
        rule.onNodeWithText("Angry at the king").assertExists()
        rule.onNodeWithContentDescription("Close").performClick()
        rule.onNodeWithTag("parallel").performTouchInput { swipeUp(); swipeUp() }
        rule.onAllNodesWithText("μῆνιν ἄειδε", substring = true).assertCountEquals(0)
        rule.onNodeWithContentDescription("Notes").performClick()
        rule.onNodeWithText("Angry at the king").performClick()
        rule.waitUntil(5_000) { rule.onAllNodesWithText("χολωθεὶς", substring = true).fetchSemanticsNodes().size == 2 }
        rule.runOnUiThread { desk.deleteNote(desk.reading!!.entries[0].id) }
    }

    @Test
    fun aWorkCanBeAFavourite() {
        rule.runOnUiThread { desk.listed = desk.shelves!!.authors[0].works[0]; desk.screens.add(Screen.Shelves); desk.screens.add(Screen.Work) }
        rule.onNodeWithContentDescription("Favourite").performClick()
        rule.onNodeWithContentDescription("Back").performClick()
        rule.onNodeWithText("Favourite works").assertExists()
        rule.runOnUiThread { desk.favour(desk.listed!!.id) }
    }

    /** Android refuses more than 32 actions, with a crash. The tests do not ask Android. */
    @Test
    fun aLongSectionOffersAListOfItsWords() {
        val file = File(System.getProperty("prose") ?: "none")
        org.junit.Assume.assumeTrue(file.exists())
        rule.runOnUiThread { desk.import(android.net.Uri.fromFile(file)) }
        rule.waitUntil(30_000) { desk.shelves?.whole == true }
        val work = desk.shelves!!.authors.first { it.name == "Plato" }.works.first { it.title == "Apology" }
        rule.runOnUiThread { desk.openFrom(work.id, null) }
        rule.waitUntil(10_000) { desk.reading?.title == "Apology" }
        rule.onNodeWithContentDescription("Show the translation").assertExists() // as prose begins
        rule.waitForIdle()
        val all = rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsActions.CustomActions)).fetchSemanticsNodes().map { it.config[SemanticsActions.CustomActions] }
        assertTrue(all.isNotEmpty() && all.all { it.size <= 32 })
        val pick = all.flatten().first { it.label == "Look up a word" }
        rule.runOnUiThread { pick.action() }
        rule.onNodeWithText("Cancel").assertExists()
        shoot("prose")
    }

    @Test
    fun theLicencesAreThere() {
        rule.runOnUiThread { desk.screens.add(Screen.About) }
        rule.onNodeWithText("Humanitext Reader", substring = true).assertExists()
        rule.onNodeWithText("Licences of typefaces and libraries").performClick()
        rule.waitUntil(5_000) { rule.onAllNodesWithText("Diptych is built with these libraries.").fetchSemanticsNodes().isNotEmpty() }
        val all = rule.activity.assets.open("licences.txt").bufferedReader().readText()
        for (it in listOf("GFS Porson", "EB Garamond", "uniffi ", "JNA", "AndroidX", "SIL OPEN FONT LICENSE", "Mozilla Public License")) assertTrue(it, it in all)
    }
}

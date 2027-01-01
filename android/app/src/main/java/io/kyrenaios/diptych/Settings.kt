package io.kyrenaios.diptych

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.properties.ReadWriteProperty
import kotlin.reflect.KProperty

/** What the reader has chosen, kept as it changes. */
class Settings(private val kept: SharedPreferences) {
    /** The original alone, with the translation on the other side of the leaf. A section of prose is too long to have it below. */
    var verseFlips by bool("flips", false)
    var proseFlips by bool("flips-prose", true)
    var original by float("original", 20f)
    var translation by float("translation", 17f)
    var spacing by float("spacing", 1.45f)
    var greekFace by text("greek", "gfs_didot")
    var latinFace by text("latin", "eb_garamond")
    var titleFace by text("title", "gfs_nicefore")

    var welcomed by bool("welcomed", false)
    /** The files that are to be fetched, until they are here. */
    var wanted: Set<String>
        get() = files.split(' ').filter { it.isNotEmpty() }.toSet()
        set(value) { files = value.joinToString(" ") }
    private var files by text("wanted", "")
    var onlyWifi by bool("only-wifi", true)

    /** Which AI is asked, and how. */
    var service: io.kyrenaios.diptych.core.Service
        get() = io.kyrenaios.diptych.core.Service.entries.firstOrNull { it.name == asked } ?: io.kyrenaios.diptych.core.Service.GEMINI
        set(value) { asked = value.name }
    private var asked by text("service", "")
    var geminiModel by text("model-gemini", "")
    var claudeModel by text("model-claude", "")
    var mode by int("mode", 0)

    /** The passages read last, newest first: a work, a name and a title to a line. */
    var recent by text("recent", "")
    /** The line at the top of the last, and how far it is scrolled. */
    var row by int("row", 0)
    var offset by int("offset", 0)
    /** The keys of the favourite authors and works, one to a line. */
    var favourites by text("favourites", "")

    private fun bool(key: String, first: Boolean) = Kept(kept.getBoolean(key, first)) { putBoolean(key, it) }
    private fun float(key: String, first: Float) = Kept(kept.getFloat(key, first)) { putFloat(key, it) }
    private fun int(key: String, first: Int) = Kept(kept.getInt(key, first)) { putInt(key, it) }
    private fun text(key: String, first: String) = Kept(kept.getString(key, first)!!) { putString(key, it) }

    private inner class Kept<T>(first: T, val put: SharedPreferences.Editor.(T) -> Unit) : ReadWriteProperty<Any, T> {
        private var value by mutableStateOf(first)
        override fun getValue(thisRef: Any, property: KProperty<*>) = value
        override fun setValue(thisRef: Any, property: KProperty<*>, value: T) {
            if (value == this.value) return
            this.value = value
            kept.edit().apply { put(value) }.apply()
        }
    }
}

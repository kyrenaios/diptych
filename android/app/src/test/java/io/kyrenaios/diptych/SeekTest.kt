package io.kyrenaios.diptych

import io.kyrenaios.diptych.core.Author
import io.kyrenaios.diptych.core.Work
import org.junit.Assert.*
import org.junit.Test

class SeekTest {
    private val names = listOf("1.1-1.69", "1.70-1.137", "1.138-1.203", "2.1-2.75", "10.1-10.50")

    @Test
    fun aReferenceIsInThePassageThatBeginsBeforeIt() {
        assertEquals("1.1-1.69", seek(names, "1.5"))
        assertEquals("1.70-1.137", seek(names, "1.70"))
        assertEquals("1.138-1.203", seek(names, "1.999"))
        assertEquals("10.1-10.50", seek(names, "10.2"))
        assertEquals("2.1-2.75", seek(names, "2.3-2.9"))
        assertNull(seek(names, "nowhere"))
        assertNull(seek(names, "0.1"))
    }

    @Test
    fun namesAreFoundWithoutTheirAccents() {
        val work = { title: String -> Work("urn:$title", title, "") }
        val authors = listOf(Author("1", "Æschylus É", "", true, listOf(work("Persæ"), work("Érga"))), Author("2", "Virgil", "", false, listOf(work("Aeneid"))))
        assertEquals(listOf("Érga"), search(authors, "erga").single().second.map { it.title })
        assertEquals(1, search(authors, "VIRG").single().second.size)
        assertTrue(search(authors, "xyz").isEmpty())
    }
}

package app.xnotix.truecaller

/** Finds out which line of a caller ID app's window is the caller's name. */
object CallerWindow {
    /** One line of text. `id` is the app's own word for it, if it has one, and `size` how big the text is. */
    class Line(val text: String, val id: String, val size: Float, val top: Int, val isButton: Boolean)

    /** The name, or null as long as the window doesn't show one for this number. */
    fun nameIn(lines: List<Line>, number: String): String? {
        // After a call, the window can stay with the one who called before.
        val numbers = lines.filter { isNumber(it.text) && digits(it.text).length >= SURE && ':' !in it.text && '/' !in it.text }
        if (numbers.isNotEmpty() && numbers.none { isSame(it.text, number) }) return null

        val texts = lines.filter { !it.isButton && it.text.length in 2..80 }
        val biggest = texts.filter { saysName(it.id) }.ifEmpty { texts }
            .sortedWith(compareByDescending<Line> { it.size }.thenBy { it.top })
            .firstOrNull { it.text.lowercase() !in LABELS } ?: return null
        // Until the app knows the name, the number has its place.
        return biggest.text.replace(Regex("\\s+"), " ").takeIf { text -> text.any(Char::isLetter) }
    }

    /** Whether this is a phone number and nothing else. It can be written in any digits, like Bengali ones. */
    private fun isNumber(text: CharSequence?): Boolean =
        text != null && text.none(Char::isLetter) && digits(text).length >= 3

    /** With or without the country's code and the zero before the number. */
    private fun isSame(one: CharSequence, other: CharSequence): Boolean {
        val (a, b) = digits(one) to digits(other)
        return a == b || (a.length >= SURE && b.length >= SURE && a.takeLast(SURE) == b.takeLast(SURE))
    }

    private fun digits(text: CharSequence) = buildString {
        for (c in text) Character.digit(c, 10).let { if (it >= 0) append(it) }
    }

    private fun saysName(id: String): Boolean {
        val word = id.lowercase()
        return "name" in word && OTHER_NAMES.none { it in word }
    }

    private const val SURE = 7
    private val OTHER_NAMES = listOf("app", "company", "brand", "user", "network", "carrier", "sim")
    private val LABELS = setOf(
        "truecaller", "identified by truecaller", "searching", "searching…", "searching...", "loading…", "loading...",
        "incoming call", "unknown", "unknown number", "unknown caller", "private number", "hidden number",
    )
}

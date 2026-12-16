package app.xnotix

import android.content.Context
import android.net.Uri

/** The PC this phone is paired with. */
data class Pairing(val address: String, val code: String) {
    val host get() = address.substringBefore(':')
    /** The usual one if it's missing or impossible. People can type it, and Java doesn't accept one above 65535. */
    val port get() = address.substringAfter(':', "").toIntOrNull()?.takeIf { it in 1..65535 } ?: PcConnection.PORT

    fun save(context: Context) {
        prefs(context).edit().putString("address", address).putString("code", code).apply()
    }

    companion object {
        const val CODE_LENGTH = 16

        fun load(context: Context): Pairing? {
            val address = prefs(context).getString("address", null) ?: return null
            val code = prefs(context).getString("code", null) ?: return null
            return Pairing(address, code)
        }

        /** Reads the widget's QR code, or returns null if it's some other code. */
        fun fromLink(link: String): Pairing? {
            val uri = Uri.parse(link)
            if (uri.scheme != "xnotix" || uri.host != "pair") return null
            val address = uri.getQueryParameter("pc").orEmpty()
            val code = normalizeCode(uri.getQueryParameter("code").orEmpty())
            return if (address.isEmpty() || code.length != CODE_LENGTH) null else Pairing(address, code)
        }

        fun normalizeCode(code: String) = code.uppercase().filter { it in 'A'..'Z' || it in '0'..'9' }

        private fun prefs(context: Context) =
            context.getSharedPreferences("pairing", Context.MODE_PRIVATE)
    }
}

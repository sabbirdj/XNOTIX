package app.xnotix

import android.content.Context
import android.net.Network
import android.os.Build
import android.util.Base64
import org.json.JSONException
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.Closeable
import java.io.IOException
import java.net.InetSocketAddress
import java.net.Socket
import java.security.GeneralSecurityException
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

class WrongCodeException : IOException("The PC refused the pairing code")

class NoWifiException : IOException("The phone isn't on Wi-Fi")

/**
 * One encrypted connection to the PC.
 *
 * Each side starts with a line "HI <random>". After that every line is
 * base64(nonce + AES-256-GCM ciphertext + tag). Both random values, the sender and a message number
 * are authenticated with each line, so nothing can be replayed, reordered or sent back.
 */
class PcConnection private constructor(
    val network: Network,
    private val socket: Socket,
    private val key: SecretKeySpec,
    /** The PC can then say when the app is too old for something. */
    private val version: String,
) : Closeable {
    private val input = BufferedInputStream(socket.getInputStream())
    private val output = socket.getOutputStream()
    private var session = ""
    private var sent = 0L
    private var received = 0L

    /** What the PC is called, or empty for an older widget. */
    var pcName = ""
        private set

    /** The PC knows that a phone can hang up and sleep. Older widgets think that it's gone then. */
    var canRest = false
        private set

    /** The PC still has everything from the sync that `greet` asked about. */
    var isResumed = false
        private set

    @Synchronized
    fun send(message: JSONObject) {
        val nonce = randomBytes(12)
        val cipher = cipher(Cipher.ENCRYPT_MODE, nonce, "phone", sent++)
        val sealed = cipher.doFinal(message.toString().toByteArray())
        writeLine(Base64.encodeToString(nonce + sealed, Base64.NO_WRAP))
    }

    fun receive(): JSONObject {
        val line = readLine()
        if (line == "NO") throw WrongCodeException()
        try {
            val data = Base64.decode(line, Base64.NO_WRAP)
            if (data.size < 12 + 16) throw IOException("Message too short")
            val cipher = cipher(Cipher.DECRYPT_MODE, data.copyOf(12), "pc", received++)
            return JSONObject(String(cipher.doFinal(data, 12, data.size - 12)))
        } catch (e: GeneralSecurityException) {
            throw IOException("This isn't the paired PC", e)
        } catch (e: IllegalArgumentException) {
            throw IOException("Unreadable message", e)
        } catch (e: JSONException) {
            throw IOException("Unreadable message", e)
        }
    }

    override fun close() = socket.close()

    private fun greet(test: Boolean, state: String?) {
        val pcRandom = readLine().removePrefix("HI ")
        val phoneRandom = Base64.encodeToString(randomBytes(16), Base64.NO_WRAP)
        writeLine("HI $phoneRandom")
        session = "$pcRandom:$phoneRandom"

        send(
            JSONObject()
                .put("type", "hello")
                .put("device", "${Build.MANUFACTURER.replaceFirstChar(Char::uppercase)} ${Build.MODEL}")
                .put("version", version)
                .put("test", test)
                .put("state", state),
        )
        // Only a PC with the same pairing code can answer this.
        val welcome = receive()
        if (welcome.optString("type") != "welcome") throw IOException("Unexpected answer")
        pcName = welcome.optString("name")
        canRest = welcome.optBoolean("rests")
        isResumed = welcome.optBoolean("resumed")
    }

    private fun cipher(mode: Int, nonce: ByteArray, sender: String, number: Long): Cipher =
        Cipher.getInstance("AES/GCM/NoPadding").apply {
            init(mode, key, GCMParameterSpec(128, nonce))
            updateAAD("$PROTOCOL:$sender:$session:$number".toByteArray())
        }

    private fun writeLine(line: String) {
        output.write((line + "\n").toByteArray())
        output.flush()
    }

    private fun readLine(): String {
        val line = StringBuilder()
        while (true) {
            val next = input.read()
            if (next == -1) throw IOException("The PC closed the connection")
            if (next == '\n'.code) return line.toString()
            if (line.length >= MAX_LINE) throw IOException("Line too long")
            line.append(next.toChar())
        }
    }

    companion object {
        const val PROTOCOL = "xnotix-v3"
        const val PORT = 45871
        private const val CONNECT_TIMEOUT_MS = 5000
        private const val MAX_LINE = 64 * 1024

        private val random = SecureRandom()

        fun randomBytes(size: Int) = ByteArray(size).also(random::nextBytes)

        private fun keyOf(code: String) =
            SecretKeySpec(MessageDigest.getInstance("SHA-256").digest("$PROTOCOL:$code".toByteArray()), "AES")

        /** Opens something from a PC with this pairing code that was sent outside a connection. */
        fun unseal(code: String, sealed: String, label: String): ByteArray {
            val data = Base64.decode(sealed, Base64.NO_WRAP)
            if (data.size < 12 + 16) throw IllegalArgumentException("Too short")
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, keyOf(code), GCMParameterSpec(128, data, 0, 12))
            cipher.updateAAD("$PROTOCOL:$label".toByteArray())
            return cipher.doFinal(data, 12, data.size - 12)
        }

        /**
         * Connects and proves that both sides have the same code. Blocks, so call it off the main thread. `state` is
         * the last sync that the PC should still have, see `isResumed`.
         */
        fun open(context: Context, pairing: Pairing, test: Boolean = false, state: String? = null): PcConnection {
            val network = LocalNetwork.current(context) ?: throw NoWifiException()
            val socket = Socket()
            try {
                network.bindSocket(socket)
                socket.tcpNoDelay = true
                socket.soTimeout = CONNECT_TIMEOUT_MS
                socket.connect(InetSocketAddress(pairing.host, pairing.port), CONNECT_TIMEOUT_MS)
                val connection = PcConnection(network, socket, keyOf(pairing.code), Updates.ownVersion(context))
                connection.greet(test, state)
                socket.soTimeout = 0 // PcLink checks whether the PC is still there.
                return connection
            } catch (e: IOException) {
                socket.close()
                throw e
            }
        }
    }
}

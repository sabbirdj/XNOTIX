package app.phonenotify

import android.content.Context
import android.util.Base64
import java.io.Closeable
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetSocketAddress
import java.net.SocketTimeoutException
import java.security.GeneralSecurityException
import kotlin.concurrent.thread

/**
 * Finds the paired PC when its address has changed, and hears it when it has just started and asks
 * the phone to connect.
 *
 * The PC answers "FIND <random>" with "HERE <random> <its port, encrypted with the pairing code>", so
 * another device can't pretend to be it.
 */
class PcFinder(private val context: Context, private val onCalled: (address: String) -> Unit) : Closeable {
    @Volatile private var ear: DatagramSocket? = null

    init {
        thread(name = "PcFinder") { listen() }
    }

    override fun close() {
        ear?.close()
    }

    /** Asks everyone on the network, and returns the PC's address. Takes up to two seconds. */
    fun find(pairing: Pairing): String? {
        val network = LocalNetwork.current(context) ?: return null
        val everyone = LocalNetwork.everyone(context, network) ?: return null
        return try {
            DatagramSocket().use { socket ->
                network.bindSocket(socket)
                socket.broadcast = true
                socket.soTimeout = ANSWER_MS
                val label = Base64.encodeToString(PcConnection.randomBytes(16), Base64.NO_WRAP)
                val question = "${PcConnection.PROTOCOL} FIND $label".toByteArray()
                // Packets can get lost on Wi-Fi, so it asks more than once.
                repeat(TRIES) {
                    socket.send(DatagramPacket(question, question.size, InetSocketAddress(everyone, pairing.port)))
                    receiveHere(socket, pairing, label)?.let { return it }
                }
                null
            }
        } catch (e: IOException) {
            null
        }
    }

    private fun listen() {
        try {
            val socket = DatagramSocket(null).apply {
                reuseAddress = true
                bind(InetSocketAddress(PcConnection.PORT))
            }
            ear = socket
            while (true) {
                val pairing = Pairing.load(context)
                val address = receiveHere(socket, pairing, KNOCK)
                if (address != null) onCalled(address)
            }
        } catch (e: IOException) {
            // Closed, or another app uses the port. The phone then only connects by itself.
        }
    }

    private fun receiveHere(socket: DatagramSocket, pairing: Pairing?, label: String): String? {
        val packet = DatagramPacket(ByteArray(256), 256)
        try {
            socket.receive(packet)
        } catch (e: SocketTimeoutException) {
            return null
        }
        val text = String(packet.data, 0, packet.length)
        val sealed = text.removePrefix("${PcConnection.PROTOCOL} HERE $label ")
        if (pairing == null || sealed == text) return null
        return try {
            val port = String(PcConnection.unseal(pairing.code, sealed, "here:$label")).toInt()
            val address = packet.address.hostAddress
            if (port == PcConnection.PORT) address else "$address:$port"
        } catch (e: GeneralSecurityException) {
            null
        } catch (e: IllegalArgumentException) {
            null
        }
    }

    private companion object {
        const val KNOCK = "knock"
        const val TRIES = 3
        const val ANSWER_MS = 600
    }
}

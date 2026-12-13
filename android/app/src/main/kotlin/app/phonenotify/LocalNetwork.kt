package app.phonenotify

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import java.net.Inet4Address
import java.net.InetAddress

/** The Wi-Fi or cable network that the PC is on. */
object LocalNetwork {
    /** Goes straight to the local network, even when a VPN or mobile data is on. */
    @Suppress("DEPRECATION") // The replacement is callback-only, and this needs an answer now.
    fun current(context: Context): Network? {
        val connectivity = context.getSystemService(ConnectivityManager::class.java)
        return connectivity.allNetworks.firstOrNull { network ->
            val capabilities = connectivity.getNetworkCapabilities(network) ?: return@firstOrNull false
            !capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                (capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
                    capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET))
        }
    }

    /** The address that reaches every device on the network, such as 192.168.0.255. */
    fun everyone(context: Context, network: Network): InetAddress? {
        val link = context.getSystemService(ConnectivityManager::class.java).getLinkProperties(network) ?: return null
        val own = link.linkAddresses.firstOrNull { it.address is Inet4Address } ?: return null
        return InetAddress.getByAddress(lastAddress(own.address.address, own.prefixLength))
    }

    /** Sets every bit after the network's part of the address. */
    private fun lastAddress(address: ByteArray, prefixLength: Int) = ByteArray(address.size) { i ->
        val fixedBits = (prefixLength - i * 8).coerceIn(0, 8)
        (address[i].toInt() or (0xFF shr fixedBits)).toByte()
    }
}

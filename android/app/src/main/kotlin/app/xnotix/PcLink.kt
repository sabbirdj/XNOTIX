package app.xnotix

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * Keeps a connection to the PC open while notification access is on.
 *
 * Every new connection starts with everything currently on the phone, so nothing has to be stored
 * while the PC is away.
 *
 * Normal timers stand still while the phone sleeps. So an alarm checks the connection every few
 * minutes, and it's also checked when the screen turns on, when Wi-Fi comes back and when the PC
 * calls.
 */
class PcLink(private val service: PhoneNotificationService) {
    private val outgoing = LinkedBlockingQueue<JSONObject>()
    private val somethingChanged = Semaphore(0)
    private val sentIcons = mutableSetOf<String>()
    private val connectivity = service.getSystemService(ConnectivityManager::class.java)
    private val power = service.getSystemService(PowerManager::class.java)
    private val alarms = service.getSystemService(AlarmManager::class.java)
    private val wakeLock = power
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "XNOTIX:link")
        .apply { setReferenceCounted(false) }
    private val alarm = PendingIntent.getBroadcast(
        service, 0, Intent(ACTION_CHECK).setPackage(service.packageName), PendingIntent.FLAG_IMMUTABLE,
    )

    @Volatile private var running = true
    @Volatile private var connection: PcConnection? = null

    /** When the last message from the PC came in, and when a check went out that it hasn't answered. */
    @Volatile private var heardAt = 0L
    @Volatile private var askedAt = 0L
    /** The time of day of that message. What came after it may not have reached the PC. */
    @Volatile private var heardTime = Long.MAX_VALUE
    @Volatile private var calledFrom: String? = null
    private var failures = 0

    private val networkCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) = tryNow()

        override fun onLost(network: Network) {
            connection?.takeIf { it.network == network }?.close()
        }
    }

    private val checkReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = check()
    }

    private val finder = PcFinder(service) { address ->
        calledFrom = address
        check()
    }

    init {
        val localNetworks = NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET)
            .build()
        connectivity.registerNetworkCallback(localNetworks, networkCallback)
        val moments = IntentFilter(ACTION_CHECK).apply {
            addAction(Intent.ACTION_SCREEN_ON)
            addAction(Intent.ACTION_USER_PRESENT)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            service.registerReceiver(checkReceiver, moments, Context.RECEIVER_NOT_EXPORTED)
        } else {
            service.registerReceiver(checkReceiver, moments)
        }
        thread(name = "PcLink") { stayConnected() }
    }

    fun send(message: JSONObject) {
        wakeLock.acquire(WAKE_MS)
        if (connection != null) outgoing.add(message) else tryNow()
    }

    /** Drops the connection and starts again, for example after pairing with another PC. */
    fun reconnect() {
        connection?.close()
        tryNow()
    }

    fun stop() {
        running = false
        connectivity.unregisterNetworkCallback(networkCallback)
        service.unregisterReceiver(checkReceiver)
        alarms.cancel(alarm)
        finder.close()
        reconnect()
        LinkStatus.set(LinkStatus.State.OFF)
    }

    private fun tryNow() = somethingChanged.release()

    /** Finds out whether the PC is still there, or connects if there's no connection. */
    private fun check() {
        wakeLock.acquire(WAKE_MS)
        val current = connection
        when {
            current == null -> tryNow()
            askedAt != 0L && now() > askedAt + ANSWER_MS -> current.close()
            else -> outgoing.add(CHECK)
        }
        setAlarm()
        Updates.checkDaily(service)
    }

    private fun stayConnected() {
        while (running) {
            wakeLock.acquire(WAKE_MS)
            somethingChanged.drainPermits()
            val problem = tryOnce()
            if (!running) return
            LinkStatus.set(problem)
            setAlarm()
            // Often while someone is using the phone, seldom in a pocket.
            val most = if (power.isInteractive) 15L else 120L
            val seconds = (1L shl failures.coerceAtMost(7)).coerceAtMost(most)
            failures++
            somethingChanged.tryAcquire(seconds, TimeUnit.SECONDS)
        }
    }

    /** Connects and stays until the connection ends. Returns why there's none now. */
    private fun tryOnce(): LinkStatus.State {
        val pairing = Pairing.load(service) ?: return LinkStatus.State.OFF
        return try {
            connect(pairing).use {
                failures = 0
                LinkStatus.set(LinkStatus.State.CONNECTED, it.pcName)
                serve(it)
            }
            LinkStatus.State.SEARCHING
        } catch (e: NoWifiException) {
            LinkStatus.State.NO_WIFI
        } catch (e: WrongCodeException) {
            LinkStatus.State.WRONG_CODE
        } catch (e: IOException) {
            // The PC is off, asleep or on another network.
            LinkStatus.State.SEARCHING
        } catch (e: RuntimeException) {
            // Android can refuse things at odd moments, such as while it restarts this service.
            Log.w("XNOTIX", "The connection ended", e)
            LinkStatus.State.SEARCHING
        }
    }

    private fun connect(pairing: Pairing): PcConnection {
        val address = calledFrom ?: pairing.address
        calledFrom = null
        try {
            return PcConnection.open(service, pairing.copy(address = address)).also { remember(pairing, address) }
        } catch (e: NoWifiException) {
            throw e
        } catch (e: IOException) {
            // The router may have given the PC another address.
            val found = finder.find(pairing)
            if (found == null || found == address) throw e
            return PcConnection.open(service, pairing.copy(address = found)).also { remember(pairing, found) }
        }
    }

    private fun remember(pairing: Pairing, address: String) {
        // Not if the user has just paired with another PC.
        if (address != pairing.address && Pairing.load(service) == pairing) pairing.copy(address = address).save(service)
    }

    private fun serve(current: PcConnection) {
        val newsSince = maxOf(heardTime, System.currentTimeMillis() - MISSED_MS)
        outgoing.clear()
        askedAt = 0
        connection = current
        setAlarm()
        val reader = thread(name = "PcLink reader") {
            try {
                while (true) {
                    val message = current.receive()
                    heardAt = now()
                    heardTime = System.currentTimeMillis()
                    handle(message)
                }
            } catch (e: Exception) {
                // Closed, or something that no PC with the right code sends. Either way it's over.
                outgoing.add(CLOSED)
            }
        }
        try {
            sendEverythingShowing(current, newsSince)
            while (true) {
                if (askedAt != 0L && heardAt >= askedAt) askedAt = 0
                val patience = if (askedAt == 0L) CHECK_MS else askedAt + ANSWER_MS - now()
                if (patience <= 0) return // The PC is gone.
                val message = outgoing.poll(patience, TimeUnit.MILLISECONDS)
                if (message === CLOSED) return
                if (message != null && message !== CHECK) {
                    sendWithIcon(current, message)
                } else if (askedAt == 0L) {
                    wakeLock.acquire(WAKE_MS)
                    askedAt = now()
                    current.send(JSONObject().put("type", "ping"))
                }
            }
        } finally {
            connection = null
            current.close()
            reader.join()
        }
    }

    private fun sendEverythingShowing(current: PcConnection, newsSince: Long) {
        sentIcons.clear()
        val showing = service.describeAllShowing()
        current.send(
            JSONObject().put("type", "sync").put("keys", JSONArray(showing.map { it.getString("key") })),
        )
        // What came while the connection was away for a moment pops up on the PC after all.
        showing.forEach { sendWithIcon(current, it.put("initial", it.getLong("time") <= newsSince)) }
    }

    /** Sends each app's icon once per connection, before its first notification. */
    private fun sendWithIcon(current: PcConnection, message: JSONObject) {
        val pkg = message.optString("pkg")
        if (pkg.isNotEmpty() && sentIcons.add(pkg)) {
            service.iconPng(pkg)?.let {
                current.send(JSONObject().put("type", "icon").put("pkg", pkg).put("png", it))
            }
        }
        current.send(message)
    }

    private fun handle(message: JSONObject) {
        when (message.optString("type")) {
            "dismiss" -> {
                val keys = message.optJSONArray("keys") ?: return
                for (i in 0 until keys.length()) service.cancelNotification(keys.getString(i))
            }
            "call" -> service.answerCall(message.optString("key"), message.optString("action"))
        }
    }

    /** Wakes the phone for the next check, which also moves the alarm on. */
    private fun setAlarm() {
        if (!running) return
        val minutes = if (connection != null) CONNECTED_MINUTES else RETRY_MINUTES[failures.coerceAtMost(RETRY_MINUTES.lastIndex)]
        val at = now() + minutes * 60_000
        try {
            alarms.setExactAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, alarm)
        } catch (e: SecurityException) {
            // Exact alarms need "Run while the phone sleeps". Without it they come a bit later.
            alarms.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, alarm)
        }
    }

    /** Keeps counting while the phone sleeps. */
    private fun now() = SystemClock.elapsedRealtime()

    private companion object {
        const val ACTION_CHECK = "app.xnotix.CHECK"
        val CLOSED = JSONObject()
        val CHECK = JSONObject()
        const val CHECK_MS = 60_000L
        const val ANSWER_MS = 10_000L
        /** Long enough to connect, search for the PC and send what's new. */
        const val WAKE_MS = 15_000L
        /** Older ones aren't news any more. */
        const val MISSED_MS = 10 * 60_000L
        const val CONNECTED_MINUTES = 5L
        val RETRY_MINUTES = longArrayOf(1, 1, 1, 2, 2, 5, 5, 5, 10, 10, 10, 15)
    }
}

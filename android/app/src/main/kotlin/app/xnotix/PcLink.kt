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
import android.util.Base64
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * Tells the PC what's new, while notification access is on.
 *
 * It connects when there's something to say and hangs up a few seconds later, so the phone can sleep. Android wakes
 * this app for every notification, and the PC knocks when it wants something. Nothing runs in between.
 *
 * It says "rest" before it hangs up. The PC's answer means that it has everything so far, and next time only what's
 * new goes out. After any other end, the next connection starts with everything that's on the phone.
 *
 * Older widgets take a phone that hung up for gone. The connection to those stays open, and an alarm checks it every
 * few minutes, because normal timers stand still while the phone sleeps.
 */
class PcLink(private val service: PhoneNotificationService) {
    /** What's new for the PC. Its lock also guards `connection`, so that nothing gets lost while one ends. */
    private val outgoing = LinkedBlockingQueue<JSONObject>()
    private val somethingToDo = Semaphore(0)

    /** Whether the PC has answered "rest", or false once the connection is over. */
    private val goodbyes = LinkedBlockingQueue<Boolean>()
    private val sentIcons = mutableSetOf<String>()
    private val prefs = service.getSharedPreferences("link", Context.MODE_PRIVATE)
    private val connectivity = service.getSystemService(ConnectivityManager::class.java)
    private val alarms = service.getSystemService(AlarmManager::class.java)
    private val wakeLock = service.getSystemService(PowerManager::class.java)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "XNOTIX:link")
        .apply { setReferenceCounted(false) }
    private val alarm = PendingIntent.getBroadcast(
        service, 0, Intent(ACTION_CHECK).setPackage(service.packageName), PendingIntent.FLAG_IMMUTABLE,
    )

    @Volatile private var running = true
    @Volatile private var connection: PcConnection? = null

    /** The name of the last sync, as long as the PC has everything since then. */
    @Volatile private var state: String? = null

    /** When the last message from the PC came in, and when a check went out that it hasn't answered. */
    @Volatile private var heardAt = 0L
    @Volatile private var askedAt = 0L
    /** The time of day of that message. What came after it may not have reached the PC. */
    @Volatile private var heardTime = prefs.getLong("heard", Long.MAX_VALUE)
    @Volatile private var calledFrom: String? = null
    private var failures = 0

    private val networkCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            if (connection == null) tryNow()
        }

        override fun onLost(network: Network) {
            connection?.takeIf { it.network == network }?.close()
        }
    }

    private val checkReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == ACTION_CHECK || LinkStatus.state != LinkStatus.State.RESTING) check()
        }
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
        thread(name = "PcLink") { stayInTouch() }
    }

    fun send(message: JSONObject) {
        wakeLock.acquire(WAKE_MS)
        synchronized(outgoing) {
            // Otherwise the next connection starts with everything, and that includes this.
            if (connection != null || state != null) outgoing.add(message)
            if (connection == null) tryNow()
        }
    }

    /** Drops the connection and starts again, for example after pairing with another PC. */
    fun reconnect() {
        state = null
        connection?.close()
        tryNow()
    }

    /** Shows whether the PC is there. */
    fun look() {
        if (connection == null) check()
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

    private fun tryNow() = somethingToDo.release()

    /** Finds out whether the PC is still there, or connects if there's no connection. */
    private fun check() {
        wakeLock.acquire(WAKE_MS)
        val current = connection
        when {
            current == null -> tryNow()
            askedAt != 0L && now() > askedAt + ANSWER_MS -> current.close()
            else -> outgoing.add(CHECK)
        }
        if (current?.canRest == false) setAlarm()
    }

    private fun stayInTouch() {
        while (running) {
            wakeLock.acquire(WAKE_MS)
            somethingToDo.drainPermits()
            val result = tryOnce()
            if (!running) return
            LinkStatus.set(result)
            if (result == LinkStatus.State.RESTING) {
                if (outgoing.isEmpty()) sleep() // Otherwise something came during the goodbye.
                continue
            }
            state = null
            // Without Wi-Fi, or when the PC is off, there's no use in trying on. A PC that starts knocks, and it also
            // tries again with the next notification, when the screen turns on and when Wi-Fi comes back.
            if (result == LinkStatus.State.NO_WIFI || failures >= TRIES) sleep()
            else somethingToDo.tryAcquire(1L shl failures++, TimeUnit.SECONDS)
        }
    }

    private fun sleep() {
        wakeLock.acquire(100) // Instead of the longer time from before.
        somethingToDo.acquire()
    }

    /** Connects and stays until the connection ends. Returns why there's none now. */
    private fun tryOnce(): LinkStatus.State {
        val pairing = Pairing.load(service) ?: return LinkStatus.State.OFF
        return try {
            connect(pairing).use {
                failures = 0
                LinkStatus.set(LinkStatus.State.CONNECTED, it.pcName)
                if (serve(it)) LinkStatus.State.RESTING else LinkStatus.State.SEARCHING
            }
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
            return PcConnection.open(service, pairing.copy(address = address), state = state).also { remember(pairing, address) }
        } catch (e: NoWifiException) {
            throw e
        } catch (e: IOException) {
            // The router may have given the PC another address.
            val found = finder.find(pairing)
            if (found == null || found == address) throw e
            return PcConnection.open(service, pairing.copy(address = found), state = state).also { remember(pairing, found) }
        }
    }

    private fun remember(pairing: Pairing, address: String) {
        // Not if the user has just paired with another PC.
        if (address != pairing.address && Pairing.load(service) == pairing) pairing.copy(address = address).save(service)
    }

    /** Returns whether it ended with a goodbye. */
    private fun serve(current: PcConnection): Boolean {
        val newsSince = maxOf(heardTime, System.currentTimeMillis() - MISSED_MS)
        goodbyes.clear()
        askedAt = 0
        synchronized(outgoing) {
            if (!current.isResumed) {
                outgoing.clear()
                state = Base64.encodeToString(PcConnection.randomBytes(12), Base64.NO_WRAP)
            }
            connection = current
            somethingToDo.drainPermits() // What it was about goes out now.
        }
        if (!current.canRest) setAlarm()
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
                goodbyes.add(false)
            }
        }
        try {
            if (!current.isResumed) sendEverythingShowing(current, newsSince)
            while (true) {
                if (askedAt != 0L && heardAt >= askedAt) askedAt = 0
                // While a call rings, the PC may still want to decline it.
                val canRest = current.canRest && askedAt == 0L && !service.isRinging
                val patience = if (canRest) QUIET_MS else if (askedAt == 0L) CHECK_MS else askedAt + ANSWER_MS - now()
                if (patience <= 0) return false // The PC is gone.
                val message = outgoing.poll(patience, TimeUnit.MILLISECONDS)
                if (message === CLOSED) return false
                if (message != null && message !== CHECK) {
                    sendWithIcon(current, message)
                } else if (message == null && canRest) {
                    return sayGoodbye(current)
                } else if (askedAt == 0L) {
                    wakeLock.acquire(WAKE_MS)
                    askedAt = now()
                    current.send(JSONObject().put("type", "ping"))
                }
            }
        } finally {
            synchronized(outgoing) { connection = null }
            current.close()
            reader.join()
            outgoing.removeAll(setOf(CLOSED, CHECK))
        }
    }

    /** What comes from now on waits for the next connection. */
    private fun sayGoodbye(current: PcConnection): Boolean {
        wakeLock.acquire(WAKE_MS)
        current.send(JSONObject().put("type", "rest"))
        if (goodbyes.poll(ANSWER_MS, TimeUnit.MILLISECONDS) != true) return false
        // Android may end this app while it rests. Then this still says what the PC hasn't heard of.
        prefs.edit().putLong("heard", heardTime).apply()
        return true
    }

    private fun sendEverythingShowing(current: PcConnection, newsSince: Long) {
        sentIcons.clear()
        val showing = service.describeAllShowing()
        current.send(
            JSONObject().put("type", "sync").put("keys", JSONArray(showing.map { it.getString("key") })).put("state", state),
        )
        // What came while the connection was away for a moment pops up on the PC after all.
        showing.forEach { sendWithIcon(current, it.put("initial", it.getLong("time") <= newsSince)) }
    }

    /** Sends each app's icon once after a sync, before its first notification. */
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
                val times = message.optJSONArray("times")
                for (i in 0 until keys.length()) service.clear(keys.getString(i), times?.optLong(i) ?: Long.MAX_VALUE)
            }
            "call" -> service.answerCall(message.optString("key"), message.optString("action"))
            "rest" -> goodbyes.add(true)
        }
    }

    /** Wakes the phone for the next check of a connection that stays open. */
    private fun setAlarm() {
        if (!running) return
        val at = now() + CHECK_MINUTES * 60_000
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
        /** Then it hangs up. Chat messages often come in twos and threes. */
        const val QUIET_MS = 5_000L
        const val CHECK_MS = 60_000L
        const val ANSWER_MS = 10_000L
        /** Long enough to connect, search for the PC and send what's new. */
        const val WAKE_MS = 15_000L
        /** Older ones aren't news any more. */
        const val MISSED_MS = 10 * 60_000L
        const val CHECK_MINUTES = 5L
        const val TRIES = 3
    }
}

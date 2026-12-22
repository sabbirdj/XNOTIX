package app.xnotix

import android.Manifest
import android.app.Notification
import android.app.PendingIntent
import android.app.Person
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.drawable.Icon
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import android.telecom.TelecomManager
import android.util.Log
import org.json.JSONObject

/**
 * Finds calls that are ringing, and declines or silences them when the PC asks for it.
 *
 * Everything comes from the notification that the phone or calling app shows for the call. Newer apps say there
 * that a call is coming in and how to decline it. For others, Android's sound mode tells whether it still rings.
 * Samsung's phone app even says "ongoing" while a call comes in, so only "incoming" can be believed there.
 *
 * `onChange` is called when a call starts or stops ringing without its notification changing.
 */
class Calls(private val service: NotificationListenerService, private val onChange: (StatusBarNotification) -> Unit) {
    private val audio = service.getSystemService(AudioManager::class.java)
    private val telecom = service.getSystemService(TelecomManager::class.java)
    private val silencer = Silencer(service)

    /** The calls that ring, as far as the PC knows. */
    private val ringing = mutableSetOf<String>()

    /** Calls that somebody has answered, until their notification goes. */
    private val answered = mutableSetOf<String>()

    /** When each notification of the phone app was first seen. */
    private val firstSeen = mutableMapOf<String, Long>()

    /** Calls that the PC doesn't know about yet. See `isUnclear`. */
    private val held = mutableSetOf<String>()
    private val handler = Handler(Looper.getMainLooper())
    @Volatile private var silenced: String? = null

    /** Names that Truecaller showed for numbers that aren't in the contacts. */
    private val names = mutableMapOf<String, String>()

    /** The call whose name is being looked for. */
    private var searching: String? = null

    private val stopListening: () -> Unit

    init {
        stopListening = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val listener = AudioManager.OnModeChangedListener { checkAgain() }
            audio.addOnModeChangedListener(service.mainExecutor, listener);
            { audio.removeOnModeChangedListener(listener) }
        } else {
            {}
        }
    }

    /** Whether the PC may still want to do something about a call. */
    val areRinging get() = synchronized(ringing) { ringing.isNotEmpty() }

    fun stop() {
        stopListening()
        handler.removeCallbacksAndMessages(null)
        silenced = null
        silencer.undo()
        CallerNames.stop()
    }

    /** Whether the PC should wait for this one. `onChange` sends it as soon as it's clear what it is. */
    fun holdBack(sbn: StatusBarNotification): Boolean {
        if (isFromPhone(sbn)) lookAgainLater(sbn.key)
        val isUnclear = isUnclear(sbn)
        synchronized(ringing) { if (isUnclear) held.add(sbn.key) else held.remove(sbn.key) }
        return isUnclear
    }

    /** What the PC needs to know about this call, or null if it doesn't ring. */
    fun describe(sbn: StatusBarNotification): JSONObject? {
        val rings = isRinging(sbn)
        synchronized(ringing) { if (rings) ringing.add(sbn.key) else ringing.remove(sbn.key) }
        if (!rings) {
            soundAgain(sbn.key)
            stopSearch(sbn.key)
            return null
        }
        searchName(sbn)
        return JSONObject()
            .put("decline", declineIntent(sbn.notification) != null || hangUpIntent(sbn) != null || canEndCalls())
            .put("silenced", silenced == sbn.key)
    }

    fun gone(key: String) {
        synchronized(ringing) {
            ringing.remove(key)
            answered.remove(key)
            firstSeen.remove(key)
            held.remove(key)
            names.remove(key)
        }
        soundAgain(key)
        stopSearch(key)
    }

    /** The name of a caller whom the phone only knows by number, once it was found. */
    fun foundName(key: String): String? = synchronized(ringing) { names[key] }

    private fun searchName(sbn: StatusBarNotification) {
        val key = sbn.key
        if (!isFromPhone(sbn)) return // Truecaller only shows itself for real phone calls.
        val shown = sbn.notification.extras.getCharSequence(Notification.EXTRA_TITLE) ?: callerName(sbn.notification)
        if (!CallerNames.isNumber(shown)) return
        synchronized(ringing) {
            if (searching == key) return
            searching = key
        }
        CallerNames.start(shown.toString()) { name ->
            val isNews = synchronized(ringing) { key in ringing && names.put(key, name) != name }
            if (isNews) find(key)?.let(onChange)
        }
    }

    private fun stopSearch(key: String) {
        synchronized(ringing) {
            if (searching != key) return
            searching = null
        }
        CallerNames.stop()
    }

    /** Who's calling, for apps that only say it in the part that's meant for calls. */
    fun callerName(notification: Notification): CharSequence? = caller(notification)?.name

    fun callerPhoto(notification: Notification): Icon? = notification.getLargeIcon() ?: caller(notification)?.icon

    fun decline(key: String) {
        val sbn = find(key) ?: return // It has stopped ringing, so there's nothing to decline.
        if (press(declineIntent(sbn.notification))) return
        if (canEndCalls() && endCall()) return
        press(hangUpIntent(sbn))
    }

    private fun press(button: PendingIntent?): Boolean = try {
        button?.send()
        button != null
    } catch (e: PendingIntent.CanceledException) {
        Log.w("XNOTIX", "The app took its button back", e)
        false
    }

    /** Stops the ringtone and the vibration of this call. It goes on ringing for the caller. */
    fun silence(key: String) {
        val sbn = find(key) ?: return
        if (!silencer.silence()) return // The PC then offers it again.
        silenced = key
        onChange(sbn)
    }

    private fun soundAgain(key: String) {
        if (silenced != key) return
        silenced = null
        silencer.undoSoon()
    }

    private fun find(key: String): StatusBarNotification? =
        runCatching { service.getActiveNotifications(arrayOf(key)) }.getOrNull()?.firstOrNull()?.takeIf(::isRinging)

    /** A phone app that doesn't say what its call does needs time to show it. See `isSilentCall`. */
    private fun lookAgainLater(key: String) {
        val isNew = synchronized(ringing) { firstSeen.putIfAbsent(key, SystemClock.elapsedRealtime()) == null }
        if (!isNew) return
        handler.postDelayed(::checkAgain, SETTLES_MS + 50)
        handler.postDelayed(::checkAgain, LONGEST_MS + 50)
    }

    /** The sound mode has changed, so a call began to ring, was answered or ended. */
    private fun checkAgain() {
        val showing = runCatching { service.activeNotifications }.getOrNull() ?: return // Not connected just now.
        for (sbn in showing) {
            val isNews = synchronized(ringing) { sbn.key in held } && !holdBack(sbn)
            val didRing = synchronized(ringing) { sbn.key in ringing }
            if (isNews || didRing != isRinging(sbn)) onChange(sbn)
        }
    }

    private fun isRinging(sbn: StatusBarNotification): Boolean {
        val notification = sbn.notification
        if (sbn.packageName == service.packageName) return false
        val isFromPhone = isFromPhone(sbn)
        when (notification.extras.getInt(Notification.EXTRA_CALL_TYPE, 0)) {
            Notification.CallStyle.CALL_TYPE_INCOMING -> return true
            Notification.CallStyle.CALL_TYPE_ONGOING, Notification.CallStyle.CALL_TYPE_SCREENING -> if (!isFromPhone) return false
        }
        // An app that doesn't say it. While a call comes in, it may cover the screen.
        val isCall = notification.category == Notification.CATEGORY_CALL
        val coversScreen = notification.fullScreenIntent != null
        return when (audio.mode) {
            AudioManager.MODE_RINGTONE ->
                isCall || isFromPhone || (sbn.isOngoing && notification.category != Notification.CATEGORY_ALARM && coversScreen)
            // The app plays its own ringtone, or the phone is on vibrate or silent. Right after a call it's the same,
            // so it can't be one that was answered.
            AudioManager.MODE_NORMAL ->
                synchronized(ringing) { sbn.key !in answered } && if (isFromPhone) isSilentCall(sbn) else isCall && coversScreen
            AudioManager.MODE_IN_CALL, AudioManager.MODE_IN_COMMUNICATION -> {
                if (isCall || isFromPhone) synchronized(ringing) { answered.add(sbn.key) }
                false
            }
            else -> false // For example, the phone answers by itself to find out who's calling.
        }
    }

    private fun isFromPhone(sbn: StatusBarNotification): Boolean {
        val pkg = sbn.packageName
        return sbn.isOngoing && (isCallScreen(pkg) || pkg == telecom.defaultDialerPackage || pkg == telecom.systemDialerPackage)
    }

    /** Samsung shows calls with an app of its own, which does nothing else. */
    private fun isCallScreen(pkg: String) = pkg.endsWith(".incallui")

    /**
     * Whether this is a call that comes in while the phone makes no sound. Android's sound mode doesn't show that.
     * When somebody makes a call, the mode only changes after a moment, so this waits for that. Other notifications
     * that a phone app may keep there have no two buttons like Answer and Decline, and no call rings for minutes.
     */
    private fun isSilentCall(sbn: StatusBarNotification) = looksLikeCall(sbn) && age(sbn) in SETTLES_MS..LONGEST_MS

    /** The phone app shows a call, but it's too early to say whether it comes in or goes out. */
    private fun isUnclear(sbn: StatusBarNotification) =
        isFromPhone(sbn) && looksLikeCall(sbn) && audio.mode == AudioManager.MODE_NORMAL && age(sbn) < SETTLES_MS &&
            synchronized(ringing) { sbn.key !in answered } && !isRinging(sbn)

    private fun looksLikeCall(sbn: StatusBarNotification) =
        isCallScreen(sbn.packageName) || sbn.notification.category == Notification.CATEGORY_CALL ||
            (sbn.notification.actions?.size ?: 0) >= 2

    /** For how long this notification of the phone app has been there. */
    private fun age(sbn: StatusBarNotification): Long =
        synchronized(ringing) { firstSeen[sbn.key] }?.let { SystemClock.elapsedRealtime() - it } ?: 0

    @Suppress("DEPRECATION") // The newer ways need Android 13.
    private fun declineIntent(notification: Notification): PendingIntent? =
        notification.extras.getParcelable(Notification.EXTRA_DECLINE_INTENT)

    /** The button "Hang up" of a phone app that calls everything ongoing. Only for calls that still ring. */
    @Suppress("DEPRECATION")
    private fun hangUpIntent(sbn: StatusBarNotification): PendingIntent? =
        sbn.notification.extras.getParcelable<PendingIntent>(Notification.EXTRA_HANG_UP_INTENT)?.takeIf { isFromPhone(sbn) }

    @Suppress("DEPRECATION")
    private fun caller(notification: Notification): Person? = notification.extras.getParcelable(Notification.EXTRA_CALL_PERSON)

    /** Not during another call, because Android could end that one instead. */
    private fun canEndCalls() = isAllowed(service) && (audio.mode == AudioManager.MODE_RINGTONE || audio.mode == AudioManager.MODE_NORMAL)

    @Suppress("DEPRECATION") // Android has no other way for apps that don't replace the phone app.
    private fun endCall(): Boolean = try {
        telecom.endCall()
    } catch (e: SecurityException) {
        Log.w("XNOTIX", "Android didn't let the app decline", e)
        false
    }

    companion object {
        private const val SETTLES_MS = 1500L
        private const val LONGEST_MS = 120_000L

        const val PERMISSION = Manifest.permission.ANSWER_PHONE_CALLS

        fun canRing(context: Context) = context.packageManager.hasSystemFeature(PackageManager.FEATURE_TELEPHONY)

        /** Whether Decline also works for phone apps that don't say how to decline a call. */
        fun isAllowed(context: Context) = context.checkSelfPermission(PERMISSION) == PackageManager.PERMISSION_GRANTED
    }
}

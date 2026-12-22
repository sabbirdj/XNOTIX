package app.xnotix

import android.app.Notification
import android.app.NotificationManager
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.AdaptiveIconDrawable
import android.graphics.drawable.Drawable
import android.graphics.drawable.Icon
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream

/** Android starts this once the user allows notification access, and calls it for every change. */
class PhoneNotificationService : NotificationListenerService() {
    private var link: PcLink? = null
    private var calls: Calls? = null

    override fun onListenerConnected() {
        current = this
        if (calls == null) calls = Calls(this) { link?.send(describe(it, currentRanking)) }
        if (link == null) link = PcLink(this)
        HourlyCheck.plan(this)
    }

    override fun onListenerDisconnected() {
        stopLink()
        ensureRunning(this) // Android sometimes lets go of this service while it should still run.
    }

    override fun onDestroy() {
        stopLink()
        super.onDestroy()
    }

    override fun onNotificationPosted(sbn: StatusBarNotification, rankingMap: RankingMap) {
        if (sbn.isWanted && calls?.holdBack(sbn) != true) link?.send(describe(sbn, rankingMap))
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification) {
        calls?.gone(sbn.key)
        if (sbn.packageName != packageName) link?.send(JSONObject().put("type", "removed").put("key", sbn.key))
    }

    val isRinging get() = calls?.areRinging == true

    /** The PC cleared these. Not one that has something newer now, which the PC hasn't shown yet. */
    fun clear(key: String, until: Long) {
        val showing = runCatching { getActiveNotifications(arrayOf(key)) }.getOrNull()?.firstOrNull() ?: return
        if (showing.postTime <= until) cancelNotification(key)
    }

    fun describeAllShowing(): List<JSONObject> {
        val rankingMap = currentRanking
        return activeNotifications.orEmpty()
            .filter { it.isWanted && calls?.holdBack(it) != true }
            .sortedBy { it.postTime }
            .map { describe(it, rankingMap) }
    }

    /** The PC's answer to a call that rings. */
    fun answerCall(key: String, action: String) {
        when (action) {
            "decline" -> calls?.decline(key)
            "silence" -> calls?.silence(key)
        }
    }

    /** The app's icon as a full square, so the PC can round the corners itself. */
    fun iconPng(pkg: String): String? {
        val icon = try {
            packageManager.getApplicationIcon(pkg)
        } catch (e: PackageManager.NameNotFoundException) {
            return null
        }
        return squarePng(icon)
    }

    private fun describe(sbn: StatusBarNotification, rankingMap: RankingMap?): JSONObject {
        val notification = sbn.notification
        val extras = notification.extras
        val text = extras.getCharSequence(Notification.EXTRA_BIG_TEXT)
            ?: extras.getCharSequenceArray(Notification.EXTRA_TEXT_LINES)?.takeIf { it.isNotEmpty() }?.joinToString("\n")
            ?: extras.getCharSequence(Notification.EXTRA_TEXT)
        val messages = ChatMessage.allIn(notification)
        val call = calls?.describe(sbn)
        val shownTitle = extras.getCharSequence(Notification.EXTRA_TITLE) ?: calls?.callerName(notification)
        // Who it is, if only Truecaller knows. The number stays, because a name there can be anything.
        val found = calls?.foundName(sbn.key)?.takeIf { CallerNames.isNumber(shownTitle) }
        val foundText = listOf(text?.toString().orEmpty().ifBlank { if (call != null) "Incoming call" else "" }, shownTitle.toString())
            .filter { it.isNotBlank() }.joinToString(" · ") + "\nName from Truecaller"
        val ranking = Ranking()
        val ranked = rankingMap?.getRanking(sbn.key, ranking) == true
        // Matches what makes a sound or pops up on the phone, including Do Not Disturb. A call rings by itself.
        val alerts = !ranked ||
            ((call != null || ranking.importance >= NotificationManager.IMPORTANCE_DEFAULT) && ranking.matchesInterruptionFilter())

        return JSONObject()
            .put("type", "posted")
            .put("key", sbn.key)
            .put("pkg", sbn.packageName)
            .put("app", appName(sbn.packageName))
            .put("title", (found ?: shownTitle).limitedTo(200))
            .put("text", (if (found != null) foundText else text).limitedTo(2000))
            .put("time", sbn.postTime)
            .put("group", groupOf(sbn))
            .put("summary", notification.has(Notification.FLAG_GROUP_SUMMARY))
            .put("ongoing", sbn.isOngoing)
            .put("clearable", sbn.isClearable)
            .put("alert", alerts)
            .put("alertOnce", notification.has(Notification.FLAG_ONLY_ALERT_ONCE))
            .apply {
                if (call != null) {
                    put("call", call)
                    put("photo", squarePhoto(calls?.callerPhoto(notification)))
                }
                if (messages.isEmpty()) return@apply
                put("messages", JSONArray(messages.map { it.toJson() }))
                // The same conversation keeps its id, even if the app uses a new notification for it.
                put("thread", "${sbn.user}|${notification.shortcutId ?: sbn.key}")
                put("conversation", extras.getCharSequence(Notification.EXTRA_CONVERSATION_TITLE).limitedTo(200))
                put("photo", photoOf(notification, messages))
            }
    }

    /**
     * The group the app chose. sbn.groupKey isn't reliable for this: when Android regroups
     * notifications by itself, a summary there no longer matches the notifications it sums up.
     */
    private fun groupOf(sbn: StatusBarNotification): String =
        sbn.notification.group?.let { "${sbn.user}|${sbn.packageName}|$it" } ?: sbn.key

    /** The picture of the person or group chat, if the app shares one. */
    private fun photoOf(notification: Notification, messages: List<ChatMessage>): String? =
        squarePhoto(notification.getLargeIcon() ?: messages.last().photo)

    private fun squarePhoto(photo: Icon?): String? {
        if (photo == null) return null
        // The picture can belong to an app that doesn't let others read it.
        return runCatching { photo.loadDrawable(this)?.let(::squarePng) }.getOrNull()
    }

    private fun squarePng(picture: Drawable): String {
        val bitmap = Bitmap.createBitmap(ICON_SIZE, ICON_SIZE, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        if (picture is AdaptiveIconDrawable) {
            // The layers are half as big again as the part that's normally visible.
            val bleed = ICON_SIZE / 4
            listOfNotNull(picture.background, picture.foreground).forEach { it.drawOn(canvas, -bleed, ICON_SIZE + bleed) }
        } else {
            picture.drawOn(canvas, 0, ICON_SIZE)
        }
        val png = ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        return Base64.encodeToString(png.toByteArray(), Base64.NO_WRAP)
    }

    /** Everything except this app, and what Android only adds for the phone itself. */
    private val StatusBarNotification.isWanted: Boolean
        get() = packageName != this@PhoneNotificationService.packageName &&
            !notification.has(FLAG_AUTOGROUP_SUMMARY) && // An empty header, when Android groups by itself.
            !(packageName == "android" && notification.channelId.orEmpty().startsWith(OVERLAY_CHANNEL))

    private fun appName(pkg: String): String = try {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString()
    } catch (e: PackageManager.NameNotFoundException) {
        pkg
    }

    private fun stopLink() {
        link?.stop()
        link = null
        calls?.stop()
        calls = null
        current = null
    }

    private fun Drawable.drawOn(canvas: Canvas, start: Int, end: Int) {
        setBounds(start, start, end, end)
        draw(canvas)
    }

    private fun Notification.has(flag: Int) = flags and flag != 0

    companion object {
        private const val ICON_SIZE = 96

        // Notification.FLAG_AUTOGROUP_SUMMARY, which Android sets but doesn't list for apps.
        private const val FLAG_AUTOGROUP_SUMMARY = 0x400

        /**
         * Android says "… is displaying over other apps" while an app draws over the phone's screen. Caller ID apps
         * do that for every call. The name of the app follows after this.
         */
        private const val OVERLAY_CHANNEL = "com.android.server.wm.AlertWindowNotification"

        private var current: PhoneNotificationService? = null

        fun hasAccess(context: Context) = context.getSystemService(NotificationManager::class.java)
            .isNotificationListenerAccessGranted(ComponentName(context, PhoneNotificationService::class.java))

        /** Some phones stop this service to save battery and don't start it again. */
        fun ensureRunning(context: Context) {
            if (current == null && hasAccess(context)) {
                requestRebind(ComponentName(context, PhoneNotificationService::class.java))
            }
        }

        /** Android only looks at what this app may see when it starts the service. `onListenerDisconnected` starts it again. */
        fun restart() {
            current?.requestUnbind()
        }

        /** Connects again using the saved pairing. */
        fun reconnect() {
            current?.link?.reconnect()
        }

        /** Finds out whether the PC is there, because somebody wants to see it. */
        fun look() {
            current?.link?.look()
        }
    }
}

/** Some phones stop the service above to save battery and don't start it again, so this looks once an hour. */
class HourlyCheck : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        PhoneNotificationService.ensureRunning(this)
        Updates.checkDaily(this)
        return false
    }

    override fun onStopJob(params: JobParameters) = false

    companion object {
        private const val ID = 1
        private const val HOUR_MS = 60 * 60_000L

        fun plan(context: Context) {
            val jobs = context.getSystemService(JobScheduler::class.java)
            if (jobs.getPendingJob(ID) != null) return
            jobs.schedule(JobInfo.Builder(ID, ComponentName(context, HourlyCheck::class.java)).setPeriodic(HOUR_MS).build())
        }
    }
}

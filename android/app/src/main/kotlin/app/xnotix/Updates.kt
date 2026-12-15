package app.xnotix

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.os.Handler
import android.os.Looper
import org.json.JSONException
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlin.concurrent.thread

/** A newer version on the website. */
class Release(private val json: JSONObject) {
    val version: String = json.getString("version")
    private val file = json.getJSONObject("file")
    val size = file.getLong("size")
    val sha256: String = file.getString("sha256")
    val url: String = file.getString("url")
    val megabytes get() = "%.1f MB".format(size / 1_000_000.0)

    /** What's new, without Markdown's signs. Tables and what comes after them are for the website. */
    val notes: String
        get() = json.optString("notes").lineSequence().map(String::trim)
            .takeWhile { !it.startsWith("|") }
            .filter { it.isNotEmpty() && !it.startsWith("#") }
            .take(8)
            .joinToString("\n") { it.replace(BULLET, "•  ").replace(LINK, "$1").replace("**", "").replace("`", "") }

    override fun toString() = json.toString()

    private companion object {
        val BULLET = Regex("^[-*] ")
        val LINK = Regex("\\[([^]]*)]\\([^)]*\\)")
    }
}

/**
 * Looks for newer versions and hands them to Android, which asks the user and installs them. Nothing here
 * runs before the user has said yes, or taps "Check for updates".
 *
 * The website can't slip in anything else: Android only replaces this app with one that is signed with the
 * same key, and that key isn't on the website.
 */
object Updates {
    const val WEBSITE = "xeroxviper.tech"
    private const val ADDRESS = "https://$WEBSITE/api/updates/xnotix/android"
    private const val CHANNEL = "updates"
    private const val DAY_MS = 24 * 60 * 60_000L
    private const val RETRY_MS = 30 * 60_000L
    private const val MOST_ANSWER = 1_000_000

    enum class State { IDLE, CHECKING, NEWEST, LOADING, ASKING, FAILED }

    @Volatile var state = State.IDLE
        private set

    /** How much of the new version is here, from 0 to 100. */
    @Volatile var percent = 0
        private set

    /** Why it failed, in words for the user. */
    @Volatile var problem = ""
        private set

    /** Called on the main thread after every change. */
    var onChange: (() -> Unit)? = null

    private val main = Handler(Looper.getMainLooper())

    /** Not before this time, after a check that failed. */
    @Volatile private var nextCheck = 0L

    private fun prefs(context: Context) = context.getSharedPreferences("updates", Context.MODE_PRIVATE)

    fun ownVersion(context: Context): String =
        context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()

    /** Whether the user wants the app to look by itself. */
    fun isOn(context: Context) = prefs(context).getBoolean("daily", false)

    fun setOn(context: Context, on: Boolean) = prefs(context).edit().putBoolean("daily", on).apply()

    /** The newer version that was found, also after the app has started again. */
    fun newest(context: Context): Release? {
        val saved = prefs(context).getString("newest", null) ?: return null
        val release = try {
            Release(JSONObject(saved))
        } catch (e: JSONException) {
            return null
        }
        return release.takeIf { isNewer(it.version, ownVersion(context)) }
    }

    /** Looks once a day, but only if the user said yes to that. */
    fun checkDaily(context: Context) {
        val now = System.currentTimeMillis()
        if (!isOn(context) || now < nextCheck) return
        if (now - prefs(context).getLong("checked", 0) in 0 until DAY_MS) return
        check(context, byHand = false)
    }

    fun check(context: Context, byHand: Boolean) {
        if (state in listOf(State.CHECKING, State.LOADING, State.ASKING)) return
        val app = context.applicationContext
        set(State.CHECKING)
        thread(name = "Updates") {
            try {
                val found = ask(app)
                prefs(app).edit().putLong("checked", System.currentTimeMillis()).putString("newest", found?.toString()).apply()
                set(if (found == null) State.NEWEST else State.IDLE)
                if (found != null && !byHand) tell(app, found)
            } catch (e: Exception) {
                nextCheck = System.currentTimeMillis() + RETRY_MS
                // Nobody has asked, so nobody needs to know.
                if (byHand) fail(wordsFor(e)) else set(State.IDLE)
            }
        }
    }

    /** Only this version's number goes out. */
    private fun ask(context: Context): Release? {
        val own = ownVersion(context)
        val connection = open(context, "$ADDRESS?current=$own")
        try {
            if (connection.responseCode == HttpURLConnection.HTTP_NO_CONTENT) return null
            val answer = connection.inputStream.use { it.readAtMost(MOST_ANSWER) }
            return Release(JSONObject(answer)).takeIf { isNewer(it.version, own) }
        } finally {
            connection.disconnect()
        }
    }

    /** Android doesn't allow plain HTTP here, also not after a redirect. */
    private fun open(context: Context, address: String) = (URL(address).openConnection() as HttpURLConnection).apply {
        connectTimeout = 15_000
        readTimeout = 30_000
        // Otherwise Android says which phone this is.
        setRequestProperty("User-Agent", "XNOTIX/${ownVersion(context)}")
        if (responseCode != HttpURLConnection.HTTP_OK && responseCode != HttpURLConnection.HTTP_NO_CONTENT) {
            throw WebsiteException()
        }
    }

    /** A wrong answer must not fill the memory. */
    private fun InputStream.readAtMost(most: Int): String {
        val all = ByteArrayOutputStream()
        val part = ByteArray(16 * 1024)
        while (true) {
            val read = read(part)
            if (read < 0) return all.toString("UTF-8")
            all.write(part, 0, read)
            if (all.size() > most) throw WebsiteException()
        }
    }

    /**
     * Gets the new version and gives it to Android, which asks the user. Android closes the app while it
     * replaces it, and starts its services again.
     */
    fun install(context: Context) {
        val app = context.applicationContext
        val release = newest(app) ?: return
        if (state in listOf(State.CHECKING, State.LOADING, State.ASKING)) return
        percent = 0
        set(State.LOADING)
        thread(name = "Updates") {
            val installer = app.packageManager.packageInstaller
            var session: PackageInstaller.Session? = null
            try {
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                // Then Android refuses any other app, such as a new one with a familiar name.
                params.setAppPackageName(app.packageName)
                params.setSize(release.size)
                val id = installer.createSession(params)
                session = installer.openSession(id)
                load(app, release, session)
                // An add-on only fits the version it was made for, so the new ones come along. Without one, the new version
                // comes without that add-on, and the user can add it again.
                for (name in AddOns.all(app)) {
                    runCatching { AddOns.load(app, AddOns.address(name, release.version), session, "$name.apk") }
                }
                set(State.ASKING)
                prefs(app).edit().putString("installing", release.version).commit()
                val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
                val answer = PendingIntent.getBroadcast(app, id, Intent(app, UpdateReceiver::class.java), mutable or PendingIntent.FLAG_UPDATE_CURRENT)
                session.commit(answer.intentSender)
                session.close()
            } catch (e: Exception) {
                runCatching { session?.abandon() }
                fail(wordsFor(e))
            }
        }
    }

    private fun load(context: Context, release: Release, session: PackageInstaller.Session) {
        val digest = MessageDigest.getInstance("SHA-256")
        val connection = open(context, release.url)
        try {
            connection.inputStream.use { input ->
                session.openWrite("XNOTIX.apk", 0, release.size).use { output ->
                    val part = ByteArray(64 * 1024)
                    var size = 0L
                    while (true) {
                        val read = input.read(part)
                        if (read < 0) break
                        size += read
                        if (size > release.size) throw NotGenuineException()
                        output.write(part, 0, read)
                        digest.update(part, 0, read)
                        val now = (size * 100 / release.size).toInt()
                        if (now != percent) {
                            percent = now
                            main.post { onChange?.invoke() }
                        }
                    }
                    session.fsync(output)
                }
            }
        } finally {
            connection.disconnect()
        }
        if (digest.digest().joinToString("") { "%02x".format(it) } != release.sha256.lowercase()) throw NotGenuineException()
    }

    /** The user came back from Android's question without an answer. */
    fun stopWaiting() {
        if (state == State.ASKING) set(State.IDLE)
    }

    /** This is the new version, just installed. The old one closed without a word, so this one says it. */
    fun installed(context: Context) {
        val version = ownVersion(context)
        if (prefs(context).getString("installing", null) != version) return
        prefs(context).edit().remove("installing").remove("newest").apply()
        notify(context, "XNOTIX is now version $version", "Your notifications keep going to your PC.")
    }

    /** What Android says about the installation. */
    fun answered(status: Int, message: String?) = when (status) {
        PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> set(State.IDLE)
        PackageInstaller.STATUS_FAILURE_CONFLICT, PackageInstaller.STATUS_FAILURE_INVALID -> fail(wordsFor(NotGenuineException()))
        PackageInstaller.STATUS_FAILURE_STORAGE -> fail("There isn't enough room on your phone.")
        else -> fail("Android didn't install it${if (message.isNullOrEmpty()) "." else ": $message"}")
    }

    /** Says once that there's a new version. Needs the permission for notifications from Android 13 on. */
    private fun tell(context: Context, release: Release) {
        if (prefs(context).getString("told", "") == release.version) return
        if (notify(context, "XNOTIX ${release.version} is here", "Tap to see what's new.")) {
            prefs(context).edit().putString("told", release.version).apply()
        }
    }

    private fun notify(context: Context, title: String, text: String): Boolean {
        val manager = context.getSystemService(NotificationManager::class.java)
        if (!manager.areNotificationsEnabled()) return false
        manager.createNotificationChannel(NotificationChannel(CHANNEL, "New versions", NotificationManager.IMPORTANCE_DEFAULT))
        val page = PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        manager.notify(
            1,
            Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_update)
                .setColor(context.getColor(R.color.accent))
                .setContentTitle(title)
                .setContentText(text)
                .setContentIntent(page)
                .setAutoCancel(true)
                .build(),
        )
        return true
    }

    private fun wordsFor(problem: Exception) = when (problem) {
        is NotGenuineException -> "The file isn't a genuine version of XNOTIX, so it wasn't installed. Nothing was changed."
        is WebsiteException, is JSONException -> "The website gave an answer that XNOTIX doesn't understand. Try again later."
        is IOException -> "The website can't be reached. Check your internet connection."
        else -> "Android doesn't allow installing it. You can get the new version from $WEBSITE instead."
    }

    private fun fail(words: String) {
        problem = words
        set(State.FAILED)
    }

    private fun set(state: State) {
        this.state = state
        main.post { onChange?.invoke() }
    }

    /** Compares the numbers, so that 1.10 is newer than 1.9. */
    private fun isNewer(version: String, than: String): Boolean {
        val (a, b) = listOf(version, than).map { text -> text.split('.').map { it.toIntOrNull() ?: 0 } }
        for (i in 0 until maxOf(a.size, b.size)) {
            val difference = a.getOrElse(i) { 0 } - b.getOrElse(i) { 0 }
            if (difference != 0) return difference > 0
        }
        return false
    }

    private class WebsiteException : IOException("Unexpected answer")

    private class NotGenuineException : IOException("Another file than announced")
}

/** Android answers here: first with its question for the user, later with how it went or that the new version is in. */
class UpdateReceiver : BroadcastReceiver() {
    @Suppress("DEPRECATION") // The newer way to read it needs Android 13.
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) return Updates.installed(context)
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            val question = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
            context.startActivity(question.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } else {
            Updates.answered(status, intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE))
        }
    }
}

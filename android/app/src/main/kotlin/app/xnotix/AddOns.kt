package app.xnotix

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.os.Handler
import android.os.Looper
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

/**
 * Add-ons are parts of XNOTIX that not everybody needs, like the one for Truecaller. They're no apps of their own:
 * XNOTIX installs them into itself, and the user still has one app. Android only accepts an add-on with the same
 * signature and version as XNOTIX, so each version of XNOTIX has its own, in the release on GitHub.
 */
object AddOns {
    enum class State { IDLE, LOADING, ASKING, FAILED }

    @Volatile var state = State.IDLE
        private set

    /** Why it failed, in words for the user. */
    @Volatile var problem = ""
        private set

    /** Called on the main thread after every change. */
    var onChange: (() -> Unit)? = null

    private val main = Handler(Looper.getMainLooper())
    private const val MOST_BYTES = 5_000_000L

    /** Where the add-on for this version is. */
    fun address(name: String, version: String) =
        "https://github.com/sabbirdj/XNOTIX/releases/download/v$version/XNOTIX-${name.replaceFirstChar(Char::uppercase)}-addon.apk"

    fun has(context: Context, name: String): Boolean =
        context.packageManager.getPackageInfo(context.packageName, 0).splitNames.orEmpty().contains(name)

    /** The add-ons that are there. */
    fun all(context: Context): List<String> = context.packageManager.getPackageInfo(context.packageName, 0).splitNames.orEmpty().toList()

    /** Gets the add-on and gives it to Android, which asks the user. */
    fun add(context: Context, name: String) = change(context) { session ->
        load(context, address(name, Updates.ownVersion(context)), session, "$name.apk")
    }

    fun remove(context: Context, name: String) = change(context) { session -> session.removeSplit(name) }

    /** Writes an add-on into an installation, for this one or for a new version of XNOTIX. */
    fun load(context: Context, address: String, session: PackageInstaller.Session, file: String) {
        val connection = (URL(address).openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000
            readTimeout = 30_000
            setRequestProperty("User-Agent", "XNOTIX/${Updates.ownVersion(context)}")
        }
        // All of it first: a part of it would spoil the whole installation.
        val bytes = try {
            if (connection.responseCode != HttpURLConnection.HTTP_OK) throw IOException("No add-on at $address")
            val size = connection.contentLengthLong.takeIf { it in 1..MOST_BYTES } ?: throw IOException("Unexpected size")
            connection.inputStream.use { it.readAtMost(size.toInt()) }.also { if (it.size.toLong() != size) throw IOException("Cut off") }
        } finally {
            connection.disconnect()
        }
        // Android checks the signature, so the file itself needs no other check.
        session.openWrite(file, 0, bytes.size.toLong()).use { output ->
            output.write(bytes)
            session.fsync(output)
        }
    }

    /** Throws if there's more. */
    private fun java.io.InputStream.readAtMost(most: Int): ByteArray {
        val all = java.io.ByteArrayOutputStream()
        val part = ByteArray(64 * 1024)
        while (true) {
            val read = read(part)
            if (read < 0) return all.toByteArray()
            all.write(part, 0, read)
            if (all.size() > most) throw IOException("Too big")
        }
    }

    private fun change(context: Context, work: (PackageInstaller.Session) -> Unit) {
        val app = context.applicationContext
        if (state == State.LOADING || state == State.ASKING) return
        set(State.LOADING)
        thread(name = "Add-ons") {
            val installer = app.packageManager.packageInstaller
            var session: PackageInstaller.Session? = null
            try {
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_INHERIT_EXISTING)
                params.setAppPackageName(app.packageName)
                // XNOTIX keeps running and passing on notifications.
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) params.setDontKillApp(true)
                val id = installer.createSession(params)
                session = installer.openSession(id)
                work(session)
                set(State.ASKING)
                val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
                val answer = PendingIntent.getBroadcast(app, id, Intent(app, AddOnReceiver::class.java), mutable or PendingIntent.FLAG_UPDATE_CURRENT)
                session.commit(answer.intentSender)
                session.close()
            } catch (e: Exception) {
                runCatching { session?.abandon() }
                fail(if (e is IOException) "The add-on can't be downloaded. Check your internet connection and try again." else "Android doesn't allow it.")
            }
        }
    }

    fun answered(status: Int, message: String?) = when (status) {
        PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> set(State.IDLE)
        PackageInstaller.STATUS_FAILURE_STORAGE -> fail("There isn't enough room on your phone.")
        // Not made for this version of XNOTIX, or not by its makers.
        PackageInstaller.STATUS_FAILURE_INVALID, PackageInstaller.STATUS_FAILURE_CONFLICT, PackageInstaller.STATUS_FAILURE_INCOMPATIBLE ->
            fail("The add-on doesn't fit this version of XNOTIX. Check for updates, then try again.")
        else -> fail("Android didn't install it${if (message.isNullOrEmpty()) "." else ": $message"}")
    }

    /** The user came back from Android's question without an answer. */
    fun stopWaiting() {
        if (state == State.ASKING) set(State.IDLE)
    }

    private fun fail(words: String) {
        problem = words
        set(State.FAILED)
    }

    private fun set(state: State) {
        this.state = state
        main.post { onChange?.invoke() }
    }
}

/** Android's question for the user, and later how it went. */
class AddOnReceiver : BroadcastReceiver() {
    @Suppress("DEPRECATION") // The newer way to read it needs Android 13.
    override fun onReceive(context: Context, intent: Intent) {
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            val question = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
            context.startActivity(question.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } else {
            AddOns.answered(status, intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE))
        }
    }
}

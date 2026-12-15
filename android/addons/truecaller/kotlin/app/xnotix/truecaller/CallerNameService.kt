package app.xnotix.truecaller

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.AccessibilityServiceInfo
import android.graphics.Rect
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import app.xnotix.CallerNames

/**
 * Reads the name of an unknown caller from the window that Truecaller shows while the phone rings. Truecaller has no
 * other way to tell it to apps. Part of the Truecaller add-on, and off unless the user turns this accessibility service
 * on. XNOTIX's `Calls` says when to look, through `CallerNames`.
 *
 * It looks only while a number rings that isn't in the contacts, and reads no window but Truecaller's. The rest of the
 * time it asks Android for nothing, and it never gets to know what the user types or taps.
 */
class CallerNameService : AccessibilityService(), CallerNames.Finder {
    private val handler = Handler(Looper.getMainLooper())
    private val lookAgain = Runnable(::lookOnce)
    private var search: Search? = null
    private var since = 0L

    /** What the last look found. Only the same name twice counts, because the window fills bit by bit. */
    private var lastSeen: String? = null

    override fun onServiceConnected() {
        ask(forWindows = false)
        CallerNames.finder = this
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent) = Unit

    override fun onInterrupt() = Unit

    override fun onDestroy() {
        if (CallerNames.finder === this) CallerNames.finder = null
        handler.removeCallbacksAndMessages(null)
        search = null
        super.onDestroy()
    }

    override fun look(number: String, onName: (String) -> Unit) {
        handler.post { start(Search(number, onName)) }
    }

    override fun stopLooking() {
        handler.post(::stop)
    }

    override fun turnOff() = disableSelf()

    private fun start(next: Search) {
        if (search?.number == next.number) return
        stop()
        search = next
        since = SystemClock.elapsedRealtime()
        ask(forWindows = true)
        handler.post(lookAgain)
    }

    private fun stop() {
        handler.removeCallbacks(lookAgain)
        if (search != null) ask(forWindows = false)
        search = null
        lastSeen = null
    }

    /** Without this, Android doesn't even keep a list of windows for the service. */
    private fun ask(forWindows: Boolean) {
        val info = serviceInfo ?: return
        info.eventTypes = 0
        info.packageNames = arrayOf(TRUECALLER)
        info.flags = if (!forWindows) 0 else
            AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS or
                AccessibilityServiceInfo.FLAG_REPORT_VIEW_IDS or
                AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS
        serviceInfo = info
    }

    private fun lookOnce() {
        val search = search ?: return
        val took = SystemClock.elapsedRealtime() - since
        if (took > LONGEST_MS) return stop()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) clearCache()

        val lines = truecallerWindow()?.let(::linesIn).orEmpty()
        val name = CallerWindow.nameIn(lines, search.number)
        if (name != null && name == lastSeen) search.onName(name)
        lastSeen = name
        handler.postDelayed(lookAgain, if (took < 10_000) 300 else 1000)
    }

    /** Only what lies over other apps. An app that fills the screen, like a bank's, isn't even asked whose it is. */
    private fun truecallerWindow(): AccessibilityNodeInfo? = windows.asSequence()
        .filter { it.type == AccessibilityWindowInfo.TYPE_SYSTEM }
        .mapNotNull(::rootOf)
        .firstOrNull { it.packageName?.toString() == TRUECALLER }

    /** Only the outermost part, without what's in it. */
    private fun rootOf(window: AccessibilityWindowInfo): AccessibilityNodeInfo? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) window.getRoot(0) else window.root

    private fun linesIn(root: AccessibilityNodeInfo): List<CallerWindow.Line> {
        val lines = mutableListOf<CallerWindow.Line>()
        val waiting = ArrayDeque(listOf(root))
        var count = 0
        while (waiting.isNotEmpty() && count++ < MOST_PARTS) {
            val part = waiting.removeFirst()
            if (!part.isVisibleToUser && part !== root) continue
            part.text?.toString()?.trim()?.takeIf { it.isNotEmpty() }?.let { lines += lineOf(part, it) }
            for (i in 0 until part.childCount) part.getChild(i)?.let(waiting::add)
        }
        return lines
    }

    private fun lineOf(part: AccessibilityNodeInfo, text: String): CallerWindow.Line {
        val place = Rect().also(part::getBoundsInScreen)
        var size = 0f
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val key = AccessibilityNodeInfo.EXTRA_DATA_RENDERING_INFO_KEY
            if (key in part.availableExtraData.orEmpty() && part.refreshWithExtraData(key, android.os.Bundle())) {
                size = part.extraRenderingInfo?.textSizeInPx ?: 0f
            }
        }
        val type = part.className?.toString().orEmpty()
        return CallerWindow.Line(
            text = text,
            id = part.viewIdResourceName?.substringAfterLast('/').orEmpty(),
            // Some apps don't say how big their text is. A line is about a third higher than its text.
            size = if (size > 0) size else place.height() / 1.33f,
            top = place.top,
            isButton = type.endsWith("Button") || type.endsWith("EditText"),
        )
    }

    /** Looking for who calls from this number. `onName` can be called again if Truecaller finds a better name. */
    private class Search(val number: String, val onName: (String) -> Unit)

    private companion object {
        const val TRUECALLER = "com.truecaller"
        const val LONGEST_MS = 120_000L
        const val MOST_PARTS = 400
    }
}

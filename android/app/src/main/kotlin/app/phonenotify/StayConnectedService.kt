package app.phonenotify

import android.accessibilityservice.AccessibilityService
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.view.accessibility.AccessibilityEvent

/**
 * Keeps the app running, because Android doesn't stop an app whose accessibility service is on. It
 * asks for no events and isn't allowed to read the screen (see res/xml/stay_connected.xml).
 */
class StayConnectedService : AccessibilityService() {
    private val screenOn = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = PhoneNotificationService.ensureRunning(context)
    }
    private var isListening = false

    override fun onServiceConnected() {
        if (!isListening) registerReceiver(screenOn, IntentFilter(Intent.ACTION_SCREEN_ON))
        isListening = true
        PhoneNotificationService.ensureRunning(this)
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent) = Unit

    override fun onInterrupt() = Unit

    override fun onDestroy() {
        if (isListening) unregisterReceiver(screenOn)
        super.onDestroy()
    }
}

package app.phonenotify

import android.app.Activity
import android.companion.AssociationInfo
import android.companion.AssociationRequest
import android.companion.CompanionDeviceManager
import android.companion.WifiDeviceFilter
import android.content.Context
import android.content.IntentSender
import android.content.pm.PackageManager
import android.os.Build

/**
 * Since Android 15, messages with a one-time code reach apps like this one only as "Sensitive notification
 * content hidden". Android makes an exception for an app that the user has linked with a device, and asks the
 * user for that itself. It only offers Bluetooth devices and Wi-Fi networks, so the user's own Wi-Fi stands in
 * for the PC. Nothing else is done with that link.
 */
object CodeAccess {
    const val REQUEST = 1

    fun isNeeded(context: Context) = Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM &&
        context.packageManager.hasSystemFeature(PackageManager.FEATURE_COMPANION_DEVICE_SETUP)

    fun isOn(context: Context) = isNeeded(context) && manager(context).myAssociations.isNotEmpty()

    /** Opens Android's question. `onProblem` is for when it can't be asked, not for when the user says no. */
    fun ask(activity: Activity, onAnswer: () -> Unit, onProblem: () -> Unit) {
        if (!isNeeded(activity)) return
        val request = AssociationRequest.Builder().addDeviceFilter(WifiDeviceFilter.Builder().build()).build()
        val answer = object : CompanionDeviceManager.Callback() {
            override fun onAssociationPending(question: IntentSender) {
                activity.startIntentSenderForResult(question, REQUEST, null, 0, 0, 0)
            }

            override fun onAssociationCreated(association: AssociationInfo) {
                PhoneNotificationService.restart()
                onAnswer()
            }

            override fun onFailure(error: CharSequence?) {
                val saidNo = error == null || error.contains("reject", true) || error.contains("cancel", true)
                if (saidNo) onAnswer() else onProblem()
            }
        }
        try {
            manager(activity).associate(request, activity.mainExecutor, answer)
        } catch (e: RuntimeException) {
            onProblem() // Phone makers can change what apps may ask for here.
        }
    }

    fun turnOff(context: Context) {
        if (!isNeeded(context)) return
        manager(context).myAssociations.forEach { manager(context).disassociate(it.id) }
        PhoneNotificationService.restart()
    }

    private fun manager(context: Context) = context.getSystemService(CompanionDeviceManager::class.java)
}

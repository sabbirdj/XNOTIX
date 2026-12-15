package app.xnotix

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.provider.Settings

/**
 * The names of unknown callers, from the Truecaller add-on. XNOTIX itself reads no screen: the add-on, which the user
 * can add in the step "Names from Truecaller" (see AddOns.kt), has an accessibility service that reads the name from
 * Truecaller's window. Its code is in android/addons/truecaller.
 */
object CallerNames {
    const val ADD_ON = "truecaller"
    private const val TRUECALLER = "com.truecaller"
    private const val SERVICE = "app.xnotix.truecaller.CallerNameService"

    /** What the add-on does for XNOTIX. */
    interface Finder {
        /** Looks for the name until `stopLooking`. `onName` can come again if Truecaller finds a better name. */
        fun look(number: String, onName: (String) -> Unit)
        fun stopLooking()
        fun turnOff()
    }

    /** The add-on, while the user has it turned on. */
    @Volatile var finder: Finder? = null

    fun hasTruecaller(context: Context): Boolean = try {
        context.packageManager.getApplicationInfo(TRUECALLER, 0).enabled
    } catch (e: PackageManager.NameNotFoundException) {
        false
    }

    /** Whether the user has turned on the add-on's accessibility service. */
    fun isOn(context: Context): Boolean {
        val own = ComponentName(context.packageName, SERVICE)
        return AddOns.has(context, ADD_ON) &&
            Settings.Secure.getString(context.contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES).orEmpty()
                .split(':').any { ComponentName.unflattenFromString(it) == own }
    }

    fun start(number: String, onName: (String) -> Unit) = finder?.look(number, onName)

    fun stop() = finder?.stopLooking()

    fun turnOff() = finder?.turnOff()

    /** Whether this is a phone number and nothing else, like the title of a call from someone who isn't a contact. */
    fun isNumber(text: CharSequence?): Boolean =
        text != null && text.none(Char::isLetter) && text.count { Character.digit(it, 10) >= 0 } >= 3
}

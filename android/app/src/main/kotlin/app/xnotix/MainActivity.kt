package app.xnotix

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.DialogInterface
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import android.text.InputType
import android.text.SpannableString
import android.text.style.LeadingMarginSpan
import android.transition.AutoTransition
import android.transition.TransitionManager
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView
import java.io.IOException
import kotlin.concurrent.thread

/** Shows how the connection is, and the steps to set it up: the permissions and the pairing. */
class MainActivity : Activity() {
    private lateinit var page: LinearLayout
    private lateinit var sign: StatusSign
    private lateinit var status: TextView
    private lateinit var statusNote: TextView
    private lateinit var tryNow: View
    private lateinit var access: StepRow
    private lateinit var stayConnected: StepRow
    private lateinit var battery: StepRow
    private var codes: StepRow? = null
    private var calls: StepRow? = null
    private var callerNames: StepRow? = null
    private lateinit var updates: StepRow
    private lateinit var newVersion: View
    private lateinit var newTitle: TextView
    private lateinit var newText: TextView
    private lateinit var newNotes: TextView
    private lateinit var newProgress: ProgressBar
    private lateinit var update: View
    private lateinit var checked: TextView
    private lateinit var checkNow: View
    /** What to install once the user comes back from Android's settings, having allowed it there. */
    private var afterAllowing: (() -> Unit)? = null
    private lateinit var restricted: View
    private lateinit var pcName: TextView
    private lateinit var pcAddress: TextView
    private lateinit var scanFirst: View
    private lateinit var scanAgain: View
    private lateinit var fields: View
    private lateinit var address: EditText
    private lateinit var code: EditText
    private lateinit var result: TextView
    private var hasCamera = false
    private var askedForCalls = 0L
    private var isAddingNames = false
    private var shownStatus = ""

    private val appUri get() = Uri.fromParts("package", packageName, null)

    @Suppress("DEPRECATION") // The newer window insets need Android 11, and these work everywhere.
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        page = column().apply {
            add(label("XNOTIX", 32f, isBold = true).apply {
                setPadding(dp(4), 0, 0, 0)
                isAccessibilityHeading = true
            }, top = 20)
            add(statusCard(), top = 16)
            newVersion = newVersionCard()
            add(newVersion, top = 12)
            add(heading("Setup"), top = 26)
            add(setupCard(), top = 8)
            restricted = restrictedNote()
            add(restricted, top = 10)
            add(heading("Your PC"), top = 26)
            add(pcCard(), top = 8)
            add(versionLine(), top = 22)
        }
        Pairing.load(this)?.let(::fill)

        // On a tablet the lines would get too long.
        val width = minOf(resources.displayMetrics.widthPixels - dp(32), dp(560))
        val scroll = ScrollView(this).apply {
            isVerticalScrollBarEnabled = false
            clipToPadding = false
            addView(page, FrameLayout.LayoutParams(width, WRAP_CONTENT, Gravity.CENTER_HORIZONTAL))
        }
        setContentView(
            FrameLayout(this).apply {
                addView(scroll)
                setOnApplyWindowInsetsListener { view, insets ->
                    // The page ends below the clock and above the keyboard, but goes on behind the navigation bar.
                    val bottom = insets.systemWindowInsetBottom
                    val keyboard = if (bottom > dp(120)) bottom else 0
                    view.setPadding(0, insets.systemWindowInsetTop, 0, keyboard)
                    scroll.setPadding(0, 0, 0, bottom - keyboard + dp(28))
                    insets
                }
            },
        )
    }

    override fun onResume() {
        super.onResume()
        PhoneNotificationService.ensureRunning(this)
        LinkStatus.onChange = ::refresh
        Updates.onChange = ::refresh
        AddOns.onChange = ::addOnChanged
        Updates.checkDaily(this)
        afterAllowing?.takeIf { packageManager.canRequestPackageInstalls() }?.invoke()
        afterAllowing = null
        if (Updates.state == Updates.State.ASKING) page.postDelayed(Updates::stopWaiting, 3000)
        if (AddOns.state == AddOns.State.ASKING) page.postDelayed(AddOns::stopWaiting, 3000)
        refresh()
    }

    override fun onPause() {
        LinkStatus.onChange = null
        Updates.onChange = null
        AddOns.onChange = null
        super.onPause()
    }

    // The parts of the page

    private fun statusCard() = card().apply {
        setPadding(dp(20), dp(6), dp(20), dp(22))
        sign = StatusSign(context)
        addView(sign, LinearLayout.LayoutParams(MATCH_PARENT, dp(136)))
        status = label("", 22f, isBold = true).apply {
            gravity = Gravity.CENTER
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        add(status)
        statusNote = label("", 15f, R.color.text_secondary).apply { gravity = Gravity.CENTER }
        add(statusNote, top = 4)
        tryNow = button("Try now", isMain = false) {
            statusNote.text = "Trying…"
            PhoneNotificationService.reconnect()
            statusNote.postDelayed(::refresh, 3000)
        }
        add(tryNow, top = 16, width = WRAP_CONTENT, gravity = Gravity.CENTER_HORIZONTAL)
    }

    @SuppressLint("BatteryLife") // Passing on notifications while the phone sleeps is the whole point.
    private fun setupCard() = card().apply {
        access = StepRow(context, R.drawable.ic_bell, RED, "Read notifications") {
            open(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
        }
        stayConnected = StepRow(context, R.drawable.ic_link, PURPLE, "Stay connected") { openAccessibility() }
        battery = StepRow(context, R.drawable.ic_battery, GREEN, "Run while the phone sleeps") {
            open(
                if (isUnlimited()) Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
                else Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:$packageName")),
            )
        }
        add(access)
        addLine()
        add(stayConnected)
        addLine()
        add(battery)
        if (CodeAccess.isNeeded(context)) {
            addLine()
            codes = StepRow(context, R.drawable.ic_key, TEAL, "Show one-time codes") { askForCodes() }.also { add(it) }
        }
        if (Calls.canRing(context)) {
            addLine()
            calls = StepRow(context, R.drawable.ic_call, ORANGE, "Decline calls") { askForCalls() }.also { add(it) }
            if (CallerNames.hasTruecaller(context) || AddOns.has(context, CallerNames.ADD_ON)) {
                addLine()
                callerNames = StepRow(context, R.drawable.ic_person, PINK, "Names from Truecaller") { askForNames() }.also { add(it) }
            }
        }
        addLine()
        updates = StepRow(context, R.drawable.ic_update, BLUE, "Look for updates") { askForUpdates() }
        add(updates)
    }

    /** Only shows when there's a new version. */
    private fun newVersionCard() = card().apply {
        setPadding(dp(20), dp(18), dp(20), dp(18))
        newTitle = label("", 18f, isBold = true).apply { isAccessibilityHeading = true }
        newText = label("", 14f, R.color.text_secondary).apply { accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE }
        newNotes = label("", 14f)
        newProgress = ProgressBar(context, null, android.R.attr.progressBarStyleHorizontal)
        update = button("Update", isMain = true, icon = R.drawable.ic_update, onClick = ::installUpdate)
        add(newTitle)
        add(newText, top = 2)
        add(newNotes, top = 12)
        add(newProgress, top = 14)
        add(update, top = 16)
    }

    /** The version at the end of the page, and a button that looks for a newer one. */
    private fun versionLine() = column().apply {
        checked = label("", 13f, R.color.text_secondary).apply {
            gravity = Gravity.CENTER
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        add(checked)
        checkNow = textButton("Check for updates") { Updates.check(context, byHand = true) }
        add(checkNow, width = WRAP_CONTENT, gravity = Gravity.CENTER_HORIZONTAL)
    }

    private fun restrictedNote() = column().apply {
        setPadding(dp(16), 0, dp(16), 0)
        add(
            label(
                "Does Android say that a setting is restricted? Open the app's info, tap the three dots at the top " +
                    "and choose Allow restricted settings. Then try again.",
                13f, R.color.text_secondary,
            ),
        )
        val info = textButton("Open app info") { open(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, appUri)) }
        add(info, width = WRAP_CONTENT)
        (info.layoutParams as LinearLayout.LayoutParams).marginStart = -dp(8) // Lines its words up with the text.
    }

    private fun pcCard() = card().apply {
        setPadding(dp(16), dp(16), dp(16), dp(8))
        val line = LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(badge(R.drawable.ic_pc, BLUE))
            pcName = label("", 16f)
            pcAddress = label("", 13f, R.color.text_secondary)
            addView(column().apply {
                add(pcName)
                add(pcAddress, top = 1)
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = dp(14) })
        }
        add(line)
        result = label("", 14f).apply {
            visibility = View.GONE
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        add(result, top = 14)
        hasCamera = packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)
        if (hasCamera) {
            scanFirst = button("Scan QR code", isMain = true, icon = R.drawable.ic_scan, onClick = ::scan)
            scanAgain = button("Pair with another PC", isMain = false, icon = R.drawable.ic_scan, onClick = ::scan)
            add(scanFirst, top = 16)
            add(scanAgain, top = 16)
        }
        add(textButton("Enter the code by hand") {
            animateChanges()
            fields.visibility = if (fields.visibility == View.VISIBLE) View.GONE else View.VISIBLE
        }, top = 4, width = WRAP_CONTENT, gravity = Gravity.CENTER_HORIZONTAL)
        fields = column().apply {
            visibility = View.GONE
            setPadding(0, 0, 0, dp(8))
            address = addField("PC address", "Such as 192.168.1.20")
            code = addField("Pairing code", "${Pairing.CODE_LENGTH} letters and numbers")
            add(button("Save and connect", isMain = false, onClick = ::saveAndTest), top = 16)
        }
        add(fields)
    }

    private fun LinearLayout.addLine() {
        addView(
            View(context).apply { setBackgroundColor(getColor(R.color.line)) },
            LinearLayout.LayoutParams(MATCH_PARENT, 1).apply { marginStart = dp(62) },
        )
    }

    private fun textButton(text: String, onClick: () -> Unit) = label(text, 15f, R.color.accent, isBold = true).apply {
        gravity = Gravity.CENTER
        minimumHeight = dp(48)
        setPadding(dp(8), dp(10), dp(8), dp(10))
        pressable(null, dp(12))
        setOnClickListener { onClick() }
        actsAsButton()
    }

    private fun LinearLayout.addField(name: String, example: String): EditText {
        val field = EditText(context).apply {
            id = View.generateViewId()
            hint = example
            textSize = 16f
            setTextColor(getColor(R.color.text))
            setHintTextColor(getColor(R.color.text_secondary))
            isSingleLine = true
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            background = rounded(getColor(R.color.control), dp(12))
            setPadding(dp(14), dp(13), dp(14), dp(13))
        }
        add(label(name, 13f, R.color.text_secondary).apply { labelFor = field.id }, top = 10)
        add(field, top = 4)
        return field
    }

    // What they show

    private fun refresh() {
        val pairing = Pairing.load(this)
        val state = LinkStatus.state
        val hasAccess = PhoneNotificationService.hasAccess(this)
        val staysConnected = isServiceOn(StayConnectedService::class.java)
        val isUnlimited = isUnlimited()
        val pc = LinkStatus.pcName.ifEmpty { "your PC" }

        access.show(hasAccess, if (hasAccess) "New notifications go to your PC" else "Needed to show them on your PC")
        stayConnected.show(
            staysConnected,
            if (staysConnected) "Android leaves the connection alone" else "An accessibility service keeps the app running",
        )
        battery.show(isUnlimited, if (isUnlimited) "No battery limit" else "Android may pause the app when the screen is off")
        val showsCodes = CodeAccess.isOn(this)
        codes?.show(showsCodes, if (showsCodes) "Messages with codes show on your PC" else "Android hides messages with codes from this app")
        val declines = Calls.isAllowed(this)
        calls?.show(declines, if (declines) "Your PC can decline a call that's ringing" else "Some phones need this before your PC can decline")
        when {
            CallerNames.isOn(this) -> callerNames?.show(true, "Unknown callers show with their name on your PC")
            AddOns.state == AddOns.State.LOADING -> callerNames?.show(false, "Getting the add-on…", action = "Get it")
            AddOns.state == AddOns.State.FAILED -> callerNames?.show(false, AddOns.problem, action = "Get it")
            AddOns.has(this, CallerNames.ADD_ON) -> callerNames?.show(false, "Turn on the add-on to see who an unknown caller is")
            else -> callerNames?.show(false, "With an add-on, your PC shows who an unknown caller is", action = "Get it")
        }
        val looks = Updates.isOn(this)
        updates.show(looks, if (looks) "Once a day, at ${Updates.WEBSITE}" else "The app can tell you about new versions")
        refreshUpdates()
        restricted.visibility = if (hasAccess && staysConnected) View.GONE else View.VISIBLE

        pcName.text = LinkStatus.pcName.ifEmpty { if (pairing == null) "No PC yet" else "Your PC" }
        pcAddress.text = pairing?.address ?: "On your PC, right-click the XNOTIX icon next to the clock and choose Pair a phone."

        val isConnected = pairing != null && hasAccess && state == LinkStatus.State.CONNECTED
        when {
            pairing == null -> show(R.drawable.ic_pc, BLUE, "Pair with your PC", "Scan the QR code that your PC shows.")
            !hasAccess -> show(R.drawable.ic_bell, ORANGE, "One step left", "Turn on Read notifications below.")
            isConnected -> show(R.drawable.ic_check, GREEN, "Connected", "Your notifications show on $pc.")
            state == LinkStatus.State.NO_WIFI ->
                show(R.drawable.ic_wifi_off, ORANGE, "Not on Wi-Fi", "Your phone connects by itself when Wi-Fi is back.")
            state == LinkStatus.State.WRONG_CODE ->
                show(R.drawable.ic_warning, ORANGE, "The code doesn't match", "Scan the QR code on your PC again.")
            else -> show(
                R.drawable.ic_search, BLUE, "Looking for your PC",
                "Connects by itself when the PC is on and on the same network.", spreads = true,
            )
        }
        status.setTextColor(getColor(if (isConnected) R.color.good else R.color.text))
        if (hasCamera) {
            val needsCode = pairing == null || state == LinkStatus.State.WRONG_CODE
            scanFirst.visibility = if (needsCode) View.VISIBLE else View.GONE
            scanAgain.visibility = if (needsCode) View.GONE else View.VISIBLE
        }
        if (isConnected) result.visibility = View.GONE // The top of the page says it now.
        tryNow.visibility = if (pairing != null && hasAccess && !isConnected) View.VISIBLE else View.GONE
    }

    private fun refreshUpdates() {
        val newest = Updates.newest(this)
        val state = Updates.state
        val own = Updates.ownVersion(this)
        val isBusy = state == Updates.State.LOADING || state == Updates.State.ASKING
        newVersion.visibility = if (newest == null) View.GONE else View.VISIBLE
        if (newest != null) {
            newTitle.text = "XNOTIX ${newest.version} is here"
            newText.text = when (state) {
                Updates.State.LOADING -> "Getting it… ${Updates.percent}% of ${newest.megabytes}"
                Updates.State.ASKING -> "Android asks you now. The app closes while it updates."
                Updates.State.FAILED -> Updates.problem
                else -> "You have $own. The new one is ${newest.megabytes}."
            }
            newNotes.text = withBullets(newest.notes)
            newNotes.visibility = if (newest.notes.isEmpty()) View.GONE else View.VISIBLE
            newProgress.visibility = if (isBusy) View.VISIBLE else View.GONE
            newProgress.isIndeterminate = state == Updates.State.ASKING
            newProgress.progress = Updates.percent
            update.visibility = if (isBusy) View.GONE else View.VISIBLE
        }
        checked.text = when {
            state == Updates.State.CHECKING -> "Looking for a new version…"
            newest != null -> "XNOTIX $own"
            state == Updates.State.NEWEST -> "XNOTIX $own is the newest version."
            state == Updates.State.FAILED -> Updates.problem
            else -> "XNOTIX $own"
        }
        checkNow.visibility = if (newest == null && state != Updates.State.CHECKING) View.VISIBLE else View.INVISIBLE
    }

    /** Lines after the first one start under the text, not under the bullet. */
    private fun withBullets(notes: String) = SpannableString(notes).apply {
        var start = 0
        for (line in notes.split('\n')) {
            if (line.startsWith("•")) {
                setSpan(LeadingMarginSpan.Standard(0, newNotes.paint.measureText("•  ").toInt()), start, start + line.length, 0)
            }
            start += line.length + 1
        }
    }

    private fun show(icon: Int, color: Int, title: String, text: String, spreads: Boolean = false) {
        statusNote.text = text
        if (title == shownStatus) return // Otherwise the rings would start over.
        if (shownStatus.isNotEmpty()) animateChanges()
        shownStatus = title
        status.text = title
        sign.show(icon, color, spreads)
    }

    private fun fill(pairing: Pairing) {
        address.setText(pairing.address)
        code.setText(pairing.code.chunked(4).joinToString("-"))
    }

    private fun say(text: String) {
        animateChanges()
        result.text = text
        result.visibility = View.VISIBLE
    }

    private fun animateChanges() = TransitionManager.beginDelayedTransition(page, AutoTransition().setDuration(220))

    // Permissions

    private fun isUnlimited() = getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName)

    private fun isServiceOn(service: Class<*>): Boolean {
        val own = ComponentName(this, service)
        val on = Settings.Secure.getString(contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES).orEmpty()
        return on.split(':').any { ComponentName.unflattenFromString(it) == own }
    }

    private fun openAccessibility() {
        val settings = Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)
        if (isServiceOn(StayConnectedService::class.java)) return open(settings)
        // Android's own warning is the same for every service, so say what this one really does first.
        AlertDialog.Builder(this)
            .setTitle("Stay connected")
            .setMessage(
                "Android doesn't stop an app while its accessibility service is on. XNOTIX uses it only for that.\n\n" +
                    "Android will warn that the service can control your phone. This one can't read your screen, " +
                    "see what you type or tap for you.\n\n" +
                    "On the next screen, open \"${getString(R.string.stay_connected)}\" and turn it on. " +
                    "Samsung phones list it under Installed apps.",
            )
            .setPositiveButton("Continue") { _, _ -> open(settings) }
            .setNegativeButton("Not now", null)
            .show()
    }

    private fun askForCodes() {
        val dialog = AlertDialog.Builder(this).setTitle("Show one-time codes")
        if (CodeAccess.isOn(this)) {
            dialog.setMessage("Messages with one-time codes show on your PC. If you turn this off, Android hides their text from XNOTIX again.")
                .setPositiveButton("Keep it on", null)
                .setNegativeButton("Turn off") { _, _ ->
                    CodeAccess.turnOff(this)
                    refresh()
                }
        } else {
            dialog.setMessage(
                "Android hides messages with one-time codes from other apps, because a code can let somebody sign in as you.\n\n" +
                    "XNOTIX sends them only to your own PC, and encrypted. But anyone who can see your PC's screen can see them too.\n\n" +
                    "Android allows this for apps that are linked with a device. It doesn't offer PCs there, so choose your own " +
                    "Wi-Fi on the next screen. Nothing about your Wi-Fi changes.",
            )
                .setPositiveButton("Continue") { _, _ ->
                    CodeAccess.ask(this, onAnswer = ::refresh, onProblem = ::sayCodesFailed)
                }
                .setNegativeButton("Not now", null)
        }
        dialog.show()
    }

    private fun askForCalls() {
        val info = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, appUri)
        val dialog = AlertDialog.Builder(this).setTitle("Decline calls")
        if (Calls.isAllowed(this)) {
            dialog.setMessage("When a call comes in, your PC shows it with a button to decline it. To turn this off, take the Phone permission back in the app's info.")
                .setPositiveButton("Keep it on", null)
                .setNegativeButton("App info") { _, _ -> open(info) }
        } else {
            dialog.setMessage(
                "When a call comes in, your PC shows who's calling. With many apps it can also decline the call already. " +
                    "If the button Decline is missing on your PC, turn this on.\n\n" +
                    "Android calls this permission \"make and manage phone calls\". XNOTIX uses it only to decline a call that's " +
                    "ringing, and only when you press Decline. It never calls anyone and can't hear your calls.",
            )
                .setPositiveButton("Continue") { _, _ ->
                    askedForCalls = SystemClock.elapsedRealtime()
                    requestPermissions(arrayOf(Calls.PERMISSION), FOR_CALLS)
                }
                .setNegativeButton("Not now", null)
        }
        dialog.show()
    }

    private fun askForNames() {
        val dialog = AlertDialog.Builder(this).setTitle("Names from Truecaller")
        val remove = { _: DialogInterface, _: Int -> AddOns.remove(this, CallerNames.ADD_ON) }
        when {
            CallerNames.isOn(this) -> dialog
                .setMessage("When a number calls that isn't in your contacts, your PC shows the name that Truecaller finds for it.")
                .setPositiveButton("Keep it on", null)
                .setNegativeButton("Turn off") { _, _ ->
                    CallerNames.turnOff()
                    page.postDelayed(::refresh, 500)
                }
                .setNeutralButton("Remove add-on", remove)
            AddOns.has(this, CallerNames.ADD_ON) -> dialog
                .setMessage(
                    "The add-on reads the name from Truecaller's window, because Truecaller doesn't share names with other apps. " +
                        "It uses an accessibility service for that. It only looks while a number rings that isn't in your contacts, " +
                        "and only reads Truecaller's window. The name goes to your PC and nowhere else.\n\n" +
                        "On the next screen, open \"XNOTIX: names from Truecaller\" and turn it on. Samsung phones list it under " +
                        "Installed apps.",
                )
                .setPositiveButton("Continue") { _, _ -> open(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) }
                .setNegativeButton("Not now", null)
                .setNeutralButton("Remove add-on", remove)
            else -> dialog
                .setMessage(
                    "If you use Truecaller, your PC can show who an unknown caller is, with the name that Truecaller finds.\n\n" +
                        "For that, XNOTIX adds a small add-on to itself, from the project's releases on GitHub. Android asks you " +
                        "first. You can remove it again here.",
                )
                .setPositiveButton("Add it") { _, _ ->
                    installAllowed("Allow add-ons") {
                        isAddingNames = true
                        AddOns.add(this, CallerNames.ADD_ON)
                    }
                }
                .setNegativeButton("Not now", null)
        }
        dialog.show()
    }

    /** Right after the add-on is in, it still has to be turned on. */
    private fun addOnChanged() {
        refresh()
        if (AddOns.state == AddOns.State.LOADING || AddOns.state == AddOns.State.ASKING) return
        if (isAddingNames && AddOns.has(this, CallerNames.ADD_ON)) askForNames()
        isAddingNames = false
    }

    private fun askForUpdates() {
        val dialog = AlertDialog.Builder(this).setTitle("Look for updates")
        if (Updates.isOn(this)) {
            dialog.setMessage("XNOTIX asks ${Updates.WEBSITE} once a day whether there's a new version. If you turn this off, you can still tap Check for updates.")
                .setPositiveButton("Keep it on", null)
                .setNegativeButton("Turn off") { _, _ ->
                    Updates.setOn(this, false)
                    refresh()
                }
        } else {
            dialog.setMessage(
                "XNOTIX can ask ${Updates.WEBSITE} once a day whether there's a new version. It sends only the version " +
                    "you have, and nothing about you, your phone or your notifications.\n\n" +
                    "When there is one, XNOTIX tells you. You always decide whether to install it.",
            )
                .setPositiveButton("Yes, once a day") { _, _ ->
                    Updates.setOn(this, true)
                    // To say that there's a new version while this page isn't open.
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                        checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
                    ) {
                        requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), FOR_UPDATES)
                    }
                    Updates.checkDaily(this)
                    refresh()
                }
                .setNegativeButton("Not now", null)
        }
        dialog.show()
    }

    private fun installUpdate() = installAllowed("Allow updates") { Updates.install(this) }

    private fun installAllowed(title: String, install: () -> Unit) {
        if (packageManager.canRequestPackageInstalls()) return install()
        AlertDialog.Builder(this)
            .setTitle(title)
            .setMessage(
                "Android asks once whether XNOTIX may install apps. It uses that only for its own new versions and add-ons.\n\n" +
                    "Turn it on on the next screen and come back. Android then asks before it installs anything.",
            )
            .setPositiveButton("Continue") { _, _ ->
                afterAllowing = install
                open(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:$packageName")))
            }
            .setNegativeButton("Not now", null)
            .show()
    }

    private fun sayCodesFailed() {
        if (isFinishing || isDestroyed) return
        AlertDialog.Builder(this)
            .setTitle("That didn't work")
            .setMessage("Android couldn't link the app. Check that Wi-Fi is on, then try again.")
            .setPositiveButton("OK", null)
            .show()
    }

    private fun open(settings: Intent) {
        try {
            startActivity(settings)
        } catch (e: ActivityNotFoundException) {
            // A few phones leave out single settings pages.
            startActivity(Intent(Settings.ACTION_SETTINGS))
        }
    }

    override fun onRequestPermissionsResult(request: Int, permissions: Array<String>, results: IntArray) {
        if (request == FOR_UPDATES) return // Without it, the new version still shows on this page.
        if (request == FOR_CALLS) {
            // After two times no, Android doesn't ask any more and answers by itself, faster than anyone could tap.
            val wasInstant = SystemClock.elapsedRealtime() - askedForCalls < 400
            if (results.firstOrNull() == PackageManager.PERMISSION_DENIED && wasInstant) {
                open(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, appUri))
            }
            return refresh()
        }
        if (results.firstOrNull() == PackageManager.PERMISSION_GRANTED) {
            scan()
        } else {
            say("To scan, allow the camera for XNOTIX in its app info. You can also enter the code by hand.")
        }
    }

    // Pairing

    private fun scan() {
        if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            startActivityForResult(Intent(this, ScanActivity::class.java), 0)
        } else {
            requestPermissions(arrayOf(Manifest.permission.CAMERA), FOR_SCANNING)
        }
    }

    override fun onActivityResult(request: Int, resultCode: Int, data: Intent?) {
        if (request == CodeAccess.REQUEST) return refresh()
        val link = data?.getStringExtra(ScanActivity.EXTRA_LINK) ?: return
        fill(Pairing.fromLink(link) ?: return)
        saveAndTest()
    }

    private fun saveAndTest() {
        val pairing = Pairing(address.text.toString().trim(), Pairing.normalizeCode(code.text.toString()))
        if (pairing.address.isEmpty()) return say("Enter the PC address shown on your PC.")
        if (pairing.code.length != Pairing.CODE_LENGTH) {
            return say("The pairing code has ${Pairing.CODE_LENGTH} letters and numbers. Check it and try again.")
        }
        pairing.save(this)
        say("Connecting…")
        thread {
            var isPaired = false
            val message = try {
                PcConnection.open(applicationContext, pairing, test = true).close()
                isPaired = true
                if (PhoneNotificationService.hasAccess(this)) {
                    "Paired. Your notifications now show on your PC."
                } else {
                    "Paired. Turn on Read notifications above to see them on your PC."
                }
            } catch (e: NoWifiException) {
                "Connect your phone to Wi-Fi, then try again."
            } catch (e: WrongCodeException) {
                "The PC refused the pairing code. Check it and try again."
            } catch (e: IOException) {
                "Couldn't reach the PC. Check the address, that both are on the same network, and that " +
                    "Windows Firewall allows XNOTIX."
            }
            runOnUiThread {
                say(message)
                if (isPaired) fields.visibility = View.GONE
                refresh()
                PhoneNotificationService.reconnect()
            }
        }
    }

    private companion object {
        const val FOR_SCANNING = 0
        const val FOR_UPDATES = 1
        const val FOR_CALLS = 2
        const val BLUE = 0xFF0A6ED1.toInt()
        const val GREEN = 0xFF23813C.toInt()
        const val ORANGE = 0xFFC85A00.toInt()
        const val PINK = 0xFFC2257A.toInt()
        const val PURPLE = 0xFF5856D6.toInt()
        const val RED = 0xFFD0342C.toInt()
        const val TEAL = 0xFF0E7C86.toInt()
    }
}

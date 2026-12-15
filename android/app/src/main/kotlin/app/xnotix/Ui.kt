package app.xnotix

import android.animation.ObjectAnimator
import android.animation.PropertyValuesHolder
import android.animation.ValueAnimator
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/** The building blocks of the app's screens. */
fun Context.dp(value: Int) = (value * resources.displayMetrics.density).toInt()

fun rounded(color: Int, radius: Int) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = radius.toFloat()
}

fun circle(color: Int) = GradientDrawable().apply {
    shape = GradientDrawable.OVAL
    setColor(color)
}

fun View.pressable(background: Drawable?, radius: Int) {
    this.background = RippleDrawable(ColorStateList.valueOf(context.getColor(R.color.press)), background, rounded(-1, radius))
}

fun Context.label(text: String, size: Float, color: Int = R.color.text, isBold: Boolean = false) = TextView(this).apply {
    this.text = text
    textSize = size
    setTextColor(getColor(color))
    typeface = if (isBold) Typeface.create("sans-serif-medium", Typeface.BOLD) else Typeface.create("sans-serif", Typeface.NORMAL)
    setLineSpacing(0f, 1.1f)
}

fun Context.column(padding: Int = 0) = LinearLayout(this).apply {
    orientation = LinearLayout.VERTICAL
    setPadding(dp(padding), dp(padding), dp(padding), dp(padding))
}

fun LinearLayout.add(view: View, top: Int = 0, width: Int = MATCH_PARENT, gravity: Int = Gravity.NO_GRAVITY) {
    addView(view, LinearLayout.LayoutParams(width, WRAP_CONTENT).apply {
        topMargin = context.dp(top)
        this.gravity = gravity
    })
}

fun Context.card() = column().apply {
    background = rounded(getColor(R.color.card), dp(22))
    clipToOutline = true
}

fun Context.heading(text: String) = label(text, 13f, R.color.text_secondary, isBold = true).apply {
    setPadding(dp(16), 0, dp(16), 0)
    isAccessibilityHeading = true
}

/** A colored square with an icon, like in the widget's control center. */
fun Context.badge(icon: Int, color: Int) = ImageView(this).apply {
    setImageResource(icon)
    imageTintList = ColorStateList.valueOf(-1)
    background = rounded(color, dp(9))
    setPadding(dp(6), dp(6), dp(6), dp(6))
    layoutParams = LinearLayout.LayoutParams(dp(32), dp(32))
}

fun Context.button(text: String, isMain: Boolean, icon: Int = 0, onClick: () -> Unit) = LinearLayout(this).apply {
    gravity = Gravity.CENTER
    minimumHeight = dp(50)
    setPadding(dp(22), dp(10), dp(22), dp(10))
    val color = if (isMain) R.color.on_accent else R.color.accent
    if (icon != 0) {
        addView(ImageView(context).apply {
            setImageResource(icon)
            imageTintList = ColorStateList.valueOf(getColor(color))
        }, LinearLayout.LayoutParams(dp(20), dp(20)).apply { marginEnd = dp(8) })
    }
    addView(label(text, 16f, color, isBold = true))
    pressable(rounded(getColor(if (isMain) R.color.accent else R.color.control), dp(25)), dp(25))
    contentDescription = text
    isFocusable = true
    setOnClickListener { onClick() }
    actsAsButton()
}

fun View.actsAsButton() {
    accessibilityDelegate = object : View.AccessibilityDelegate() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            info.className = "android.widget.Button"
        }
    }
}

/** A line with a badge, a title and a smaller text. On the right is a check mark once it's done. */
class StepRow(context: Context, icon: Int, color: Int, title: String, onClick: () -> Unit) : LinearLayout(context) {
    private val titleView = context.label(title, 16f)
    private val note = context.label("", 13f, R.color.text_secondary)
    private val done = ImageView(context).apply {
        setImageResource(R.drawable.ic_check)
        imageTintList = ColorStateList.valueOf(context.getColor(R.color.good))
    }
    private val turnOn = context.label("Turn on", 14f, R.color.on_accent, isBold = true).apply {
        setPadding(context.dp(14), context.dp(7), context.dp(14), context.dp(7))
        background = rounded(context.getColor(R.color.accent), context.dp(17))
    }

    init {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = context.dp(70)
        setPadding(context.dp(16), context.dp(12), context.dp(16), context.dp(12))
        addView(context.badge(icon, color))
        val texts = context.column().apply {
            add(titleView)
            add(note, top = 1)
        }
        addView(texts, LayoutParams(0, WRAP_CONTENT, 1f).apply {
            marginStart = context.dp(14)
            marginEnd = context.dp(10)
        })
        addView(FrameLayout(context).apply {
            addView(done, FrameLayout.LayoutParams(context.dp(24), context.dp(24), Gravity.CENTER_VERTICAL or Gravity.END))
            addView(turnOn, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER_VERTICAL or Gravity.END))
        })
        pressable(null, 0)
        isFocusable = true
        setOnClickListener { onClick() }
        actsAsButton()
    }

    fun show(isDone: Boolean, text: String, action: String = "Turn on") {
        note.text = text
        turnOn.text = action
        done.visibility = if (isDone) VISIBLE else GONE
        turnOn.visibility = if (isDone) GONE else VISIBLE
        contentDescription = "${titleView.text}, ${if (isDone) "on" else "off"}. $text"
    }
}

/** The big round sign at the top. Rings spread from it while the app looks for the PC. */
class StatusSign(context: Context) : FrameLayout(context) {
    private val rings = List(2) { View(context) }
    private val disc = ImageView(context)
    private var animations = emptyList<ObjectAnimator>()
    private var spreads = false

    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        val size = context.dp(76)
        rings.forEach { addView(it, LayoutParams(size, size, Gravity.CENTER)) }
        val padding = context.dp(19)
        disc.setPadding(padding, padding, padding, padding)
        disc.imageTintList = ColorStateList.valueOf(-1)
        addView(disc, LayoutParams(size, size, Gravity.CENTER))
    }

    fun show(icon: Int, color: Int, spreads: Boolean) {
        disc.setImageResource(icon)
        disc.background = circle(color)
        rings.forEach { it.background = circle(color) }
        this.spreads = spreads
        animateRings()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        animateRings()
    }

    override fun onDetachedFromWindow() {
        stop()
        super.onDetachedFromWindow()
    }

    private fun stop() {
        animations.forEach { it.cancel() }
        animations = emptyList()
        rings.forEach { it.alpha = 0f }
    }

    private fun animateRings() {
        stop()
        // Someone who turned animations off in Android's settings doesn't want these either.
        if (!spreads || !isAttachedToWindow || !ValueAnimator.areAnimatorsEnabled()) return
        animations = rings.mapIndexed { i, ring ->
            ObjectAnimator.ofPropertyValuesHolder(
                ring,
                PropertyValuesHolder.ofFloat(View.SCALE_X, 1f, 1.75f),
                PropertyValuesHolder.ofFloat(View.SCALE_Y, 1f, 1.75f),
                PropertyValuesHolder.ofFloat(View.ALPHA, 0.35f, 0f),
            ).apply {
                duration = 2200
                startDelay = i * 1100L
                repeatCount = ValueAnimator.INFINITE
                start()
            }
        }
    }
}

@file:Suppress("DEPRECATION", "OVERRIDE_DEPRECATION") // The newer camera API needs several times the code to do the same.

package app.xnotix

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.hardware.Camera
import android.os.Bundle
import android.view.Gravity
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.TextView
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.io.IOException
import java.util.concurrent.Executors
import kotlin.math.abs

/** Shows the camera until it sees the widget's QR code, then returns the pairing link in [EXTRA_LINK]. */
class ScanActivity : Activity(), SurfaceHolder.Callback, Camera.PreviewCallback {
    private val decoder = Executors.newSingleThreadExecutor()
    private var camera: Camera? = null
    private lateinit var preview: SurfaceView
    private lateinit var message: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        preview = SurfaceView(this)
        preview.holder.addCallback(this)

        message = label("Point your phone at the QR code on your PC", 16f).apply {
            gravity = Gravity.CENTER
            setTextColor(-1)
            background = rounded(0xB8000000.toInt(), dp(22))
            setPadding(dp(20), dp(13), dp(20), dp(13))
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        val cancel = label("Cancel", 16f, isBold = true).apply {
            gravity = Gravity.CENTER
            setTextColor(-1)
            minimumHeight = dp(48)
            setPadding(dp(26), dp(11), dp(26), dp(11))
            pressable(rounded(0xB8000000.toInt(), dp(24)), dp(24))
            setOnClickListener { finish() }
            actsAsButton()
        }
        val controls = column(20).apply {
            add(message, width = WRAP_CONTENT, gravity = Gravity.CENTER_HORIZONTAL)
            add(cancel, top = 14, width = WRAP_CONTENT, gravity = Gravity.CENTER_HORIZONTAL)
            // Keeps clear of the navigation bar.
            setOnApplyWindowInsetsListener { view, insets ->
                view.setPadding(dp(20), dp(20), dp(20), dp(24) + insets.systemWindowInsetBottom)
                insets
            }
        }
        setContentView(
            FrameLayout(this).apply {
                setBackgroundColor(0xFF000000.toInt())
                addView(preview, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT, Gravity.CENTER))
                addView(Viewfinder(context), FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
                addView(controls, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
            },
        )
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        if (camera != null) return
        try {
            val id = backCamera()
            camera = Camera.open(id).also { start(it, id, holder) }
        } catch (e: RuntimeException) {
            message.text = "The camera isn't available. Another app may be using it."
        } catch (e: IOException) {
            message.text = "The camera isn't available. Another app may be using it."
        }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        camera?.run {
            setOneShotPreviewCallback(null)
            stopPreview()
            release()
        }
        camera = null
    }

    override fun onDestroy() {
        decoder.shutdown()
        super.onDestroy()
    }

    /** Gets one camera frame. The next one is only requested after this one has been checked. */
    override fun onPreviewFrame(data: ByteArray, source: Camera) {
        val size = source.parameters.previewSize
        decoder.execute {
            val text = decode(data, size.width, size.height)
            runOnUiThread { onChecked(text) }
        }
    }

    private fun onChecked(text: String?) {
        if (isFinishing) return
        if (text != null && Pairing.fromLink(text) != null) {
            setResult(RESULT_OK, Intent().putExtra(EXTRA_LINK, text))
            finish()
            return
        }
        // The widget first shows a code that only opens the website.
        val isAppPage = text?.startsWith("https://xeroxviper.tech/") == true
        if (isAppPage) message.text = "That code is for getting this app. On your PC, click \"I have the app\" and scan the next one."
        else if (text != null) message.text = "That's a different QR code. Use the one in the widget on your PC."
        camera?.setOneShotPreviewCallback(this)
    }

    private fun start(camera: Camera, id: Int, holder: SurfaceHolder) {
        val settings = camera.parameters
        // Big enough to read the code from a distance, small enough to check quickly.
        val size = settings.supportedPreviewSizes.minBy { abs(it.width * it.height - 1280 * 720) }
        settings.setPreviewSize(size.width, size.height)
        if (Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE in settings.supportedFocusModes.orEmpty()) {
            settings.focusMode = Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE
        }
        camera.parameters = settings

        val rotation = rotationFor(id)
        camera.setDisplayOrientation(rotation)
        if (rotation % 180 == 0) fill(size.width, size.height) else fill(size.height, size.width)
        camera.setPreviewDisplay(holder)
        camera.startPreview()
        camera.setOneShotPreviewCallback(this)
    }

    /** Covers the screen with the camera picture without stretching it. */
    private fun fill(width: Int, height: Int) {
        val screen = preview.parent as FrameLayout
        val scale = maxOf(screen.width.toFloat() / width, screen.height.toFloat() / height)
        preview.layoutParams = FrameLayout.LayoutParams(
            (width * scale).toInt(),
            (height * scale).toInt(),
            Gravity.CENTER,
        )
    }

    private fun rotationFor(id: Int): Int {
        val info = Camera.CameraInfo().also { Camera.getCameraInfo(id, it) }
        val screen = when (windowManager.defaultDisplay.rotation) {
            Surface.ROTATION_90 -> 90
            Surface.ROTATION_180 -> 180
            Surface.ROTATION_270 -> 270
            else -> 0
        }
        // A front camera's picture is mirrored, so it turns the other way.
        return if (info.facing == Camera.CameraInfo.CAMERA_FACING_FRONT) {
            (720 - info.orientation - screen) % 360
        } else {
            (info.orientation - screen + 360) % 360
        }
    }

    /** The back camera, or whichever one there is. */
    private fun backCamera(): Int {
        val info = Camera.CameraInfo()
        return (0 until Camera.getNumberOfCameras()).firstOrNull {
            Camera.getCameraInfo(it, info)
            info.facing == Camera.CameraInfo.CAMERA_FACING_BACK
        } ?: 0
    }

    private fun decode(data: ByteArray, width: Int, height: Int): String? {
        val picture = PlanarYUVLuminanceSource(data, width, height, 0, 0, width, height, false)
        return try {
            QRCodeReader()
                .decode(BinaryBitmap(HybridBinarizer(picture)), mapOf(DecodeHintType.TRY_HARDER to true))
                .text
        } catch (e: ReaderException) {
            null
        }
    }

    companion object {
        const val EXTRA_LINK = "link"
    }
}

/** Four corners that show where to hold the code. The camera reads the whole picture anyway. */
private class Viewfinder(context: Context) : View(context) {
    private val corners = Path()
    private val around = Path().apply { fillType = Path.FillType.EVEN_ODD }
    private val shade = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x80000000.toInt() }
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = -1
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeWidth = context.dp(5).toFloat()
    }

    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        val half = minOf(width, height) * 0.36f
        val radius = half * 0.22f
        val arm = half * 0.42f
        val middle = height * 0.43f
        around.rewind()
        around.addRect(0f, 0f, width.toFloat(), height.toFloat(), Path.Direction.CW)
        around.addRoundRect(width / 2f - half, middle - half, width / 2f + half, middle + half, radius, radius, Path.Direction.CW)
        corners.reset()
        for ((x, y) in listOf(-1 to -1, 1 to -1, 1 to 1, -1 to 1)) {
            val cornerX = width / 2f + x * half
            val cornerY = middle + y * half
            corners.moveTo(cornerX, cornerY - y * arm)
            corners.lineTo(cornerX, cornerY - y * radius)
            corners.quadTo(cornerX, cornerY, cornerX - x * radius, cornerY)
            corners.lineTo(cornerX - x * arm, cornerY)
        }
    }

    override fun onDraw(canvas: Canvas) {
        canvas.drawPath(around, shade)
        canvas.drawPath(corners, paint)
    }
}

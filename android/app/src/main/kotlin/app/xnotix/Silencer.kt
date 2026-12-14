package app.xnotix

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import android.os.VibrationEffect
import android.os.Vibrator
import android.util.Log

/**
 * Makes the phone quiet while a call rings, and puts everything back when the call is over.
 *
 * Only the phone app may tell Android to stop the ringtone. Others can mute the volume of ringtones, which an app that
 * reads notifications may do. It stays muted if the app ends, so what to undo is saved first.
 */
class Silencer(private val context: Context) {
    private val audio = context.getSystemService(AudioManager::class.java)
    private val saved = context.getSharedPreferences("calls", Context.MODE_PRIVATE)
    private val main = Handler(Looper.getMainLooper())
    private val undoNow = Runnable { undo() }

    init {
        undo() // In case the app ended during a call.
    }

    /** Returns false if Android didn't allow it. */
    @Synchronized
    fun silence(): Boolean {
        main.removeCallbacks(undoNow)
        stopVibration()
        // Otherwise it's already muted, or muted by the user.
        if (audio.ringerMode != AudioManager.RINGER_MODE_NORMAL || audio.isStreamMute(AudioManager.STREAM_RING)) return true
        saved.edit().putBoolean(MUTED, true).commit()
        return try {
            audio.adjustStreamVolume(AudioManager.STREAM_RING, AudioManager.ADJUST_MUTE, 0)
            // Some phones switch to vibrating instead. If the user changes that later, it's not undone.
            saved.edit().putInt(MODE, audio.ringerMode).commit()
            audio.isStreamMute(AudioManager.STREAM_RING) || audio.ringerMode != AudioManager.RINGER_MODE_NORMAL
        } catch (e: SecurityException) {
            Log.w("XNOTIX", "Android didn't let the app mute the ringtone", e)
            saved.edit().clear().apply()
            false
        }
    }

    /** A moment later, because the ringtone can end a little after the call. */
    fun undoSoon() {
        main.removeCallbacks(undoNow)
        main.postDelayed(undoNow, 1000)
    }

    @Synchronized
    fun undo() {
        main.removeCallbacks(undoNow)
        if (!saved.getBoolean(MUTED, false)) return
        try {
            if (audio.ringerMode == saved.getInt(MODE, audio.ringerMode)) {
                audio.adjustStreamVolume(AudioManager.STREAM_RING, AudioManager.ADJUST_UNMUTE, 0)
                if (audio.ringerMode != AudioManager.RINGER_MODE_NORMAL) audio.ringerMode = AudioManager.RINGER_MODE_NORMAL
            }
            saved.edit().clear().apply()
        } catch (e: SecurityException) {
            Log.w("XNOTIX", "Android didn't let the app turn the ringtone back on", e) // Tries again next time.
        }
    }

    /** A vibration ends when one of the same kind begins, so this begins one that can't be felt and ends it. */
    private fun stopVibration() {
        @Suppress("DEPRECATION") // The newer ways need Android 12 and 13.
        val vibrator = context.getSystemService(Context.VIBRATOR_SERVICE) as Vibrator
        if (!vibrator.hasVibrator()) return
        val ringtone = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE).build()
        @Suppress("DEPRECATION")
        vibrator.vibrate(VibrationEffect.createWaveform(longArrayOf(100, 100), intArrayOf(0, 0), 0), ringtone)
        main.postDelayed({ vibrator.cancel() }, 300)
    }

    private companion object {
        const val MUTED = "muted"
        const val MODE = "mode"
    }
}

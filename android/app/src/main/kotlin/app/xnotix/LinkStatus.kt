package app.xnotix

import android.os.Handler
import android.os.Looper

/** What the connection is doing, for the app's screen. */
object LinkStatus {
    enum class State {
        OFF, NO_WIFI, SEARCHING, CONNECTED, WRONG_CODE,

        /** The PC has everything. The phone connects again when there's something new. */
        RESTING,
    }

    @Volatile var state = State.OFF
        private set

    /** The name of the PC that the phone is connected to, if it said so. */
    @Volatile var pcName = ""
        private set

    /** Called on the main thread after every change. */
    var onChange: (() -> Unit)? = null

    private val main = Handler(Looper.getMainLooper())

    fun set(state: State, pcName: String = this.pcName) {
        if (this.state == state && this.pcName == pcName) return
        this.state = state
        this.pcName = pcName
        main.post { onChange?.invoke() }
    }
}

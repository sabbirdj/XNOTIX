@file:Suppress("DEPRECATION") // The newer Bundle calls need Android 13.

package app.phonenotify

import android.app.Notification
import android.app.Person
import android.graphics.drawable.Icon
import android.os.Bundle
import org.json.JSONObject

/**
 * One message in a chat notification. Chat apps put a whole conversation into a single Android
 * notification, and the PC shows each message as its own card.
 */
class ChatMessage(private val sender: String, private val text: String, private val time: Long, val photo: Icon?) {
    fun toJson(): JSONObject = JSONObject().put("sender", sender).put("text", text).put("time", time)

    companion object {
        private const val MOST = 25

        /** The messages from other people, oldest first. Empty if this isn't a chat. */
        fun allIn(notification: Notification): List<ChatMessage> {
            val extras = notification.extras
            val me = extras.getParcelable<Person>(Notification.EXTRA_MESSAGING_PERSON)
            return extras.getParcelableArray(Notification.EXTRA_MESSAGES).orEmpty()
                .filterIsInstance<Bundle>()
                .mapNotNull { read(it, me) }
                .takeLast(MOST)
        }

        // Android can only unpack these itself since version 11. The names haven't changed since version 7.
        private fun read(message: Bundle, me: Person?): ChatMessage? {
            val person = message.getParcelable<Person>("sender_person")
            val sender = (person?.name ?: message.getCharSequence("sender")).limitedTo(200)
            val text = message.getCharSequence("text").limitedTo(2000)
            // Your own replies have no sender, or carry your details.
            val isMine = sender.isEmpty() || (person != null && me != null && person.isSameAs(me))
            return if (isMine || text.isEmpty()) null else ChatMessage(sender, text, message.getLong("time"), person?.icon)
        }

        private fun Person.isSameAs(other: Person) =
            if (key != null || other.key != null) key == other.key else name?.toString() == other.name?.toString()
    }
}

internal fun CharSequence?.limitedTo(length: Int) = this?.toString().orEmpty().take(length)

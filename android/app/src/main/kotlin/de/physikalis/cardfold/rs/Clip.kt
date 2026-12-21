package de.physikalis.cardfold.rs

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import java.text.DateFormat
import java.util.Date

/**
 * Kopieren als „vertraulich“ (keine Vorschau ab Android 13). Gelöscht wird nach der eingestellten Zeit,
 * falls inzwischen nichts anderes kopiert wurde (secs = 0: erst auf „Vergessen“).
 * Bleibt etwas länger als 30 s liegen, steht oben eine feste Benachrichtigung mit „Vergessen“ (wie bei OpenKeychain).
 */
object Clip {
    private const val CHANNEL = "zwischenablage"
    private const val NOTE_ID = 41
    const val FORGET = "de.physikalis.cardfold.rs.VERGESSEN"
    private var serial = 0
    private var listener: ClipboardManager.OnPrimaryClipChangedListener? = null
    private val handler = Handler(Looper.getMainLooper())

    fun copy(c: Context, label: String, text: String, secs: Int) {
        val cm = c.getSystemService(ClipboardManager::class.java) ?: return
        val clip = ClipData.newPlainText(label, text)
        clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
        val mine = ++serial
        listener?.let { cm.removePrimaryClipChangedListener(it) }
        cm.setPrimaryClip(clip)
        // Kopiert danach jemand anderes etwas, sind unsere Daten weg: Benachrichtigung entfernen, nichts mehr löschen.
        val l = ClipboardManager.OnPrimaryClipChangedListener {
            val d = cm.primaryClipDescription
            val stillOurs = d != null && d.label == label && d.extras?.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE) == true
            if (!stillOurs && mine == serial) { serial++; done(c) }
        }
        handler.post { if (mine == serial) { cm.addPrimaryClipChangedListener(l); listener = l } }
        if (secs > 0) handler.postDelayed({ if (mine == serial) forget(c) }, secs * 1000L)
        if (secs == 0 || secs > 30) note(c, label, secs) else cancelNote(c)
    }

    /** Zwischenablage leeren (die Benachrichtigung steht nur, solange unsere Daten darin liegen). */
    fun forget(c: Context) {
        val cm = c.getSystemService(ClipboardManager::class.java)
        listener?.let { cm?.removePrimaryClipChangedListener(it) }
        listener = null
        try { cm?.clearPrimaryClip() } catch (_: Exception) {}
        serial++
        cancelNote(c)
    }

    private fun done(c: Context) {
        val cm = c.getSystemService(ClipboardManager::class.java)
        listener?.let { cm?.removePrimaryClipChangedListener(it) }
        listener = null
        cancelNote(c)
    }

    private fun note(c: Context, label: String, secs: Int) {
        val nm = c.getSystemService(NotificationManager::class.java) ?: return
        if (!nm.areNotificationsEnabled()) return
        nm.createNotificationChannel(NotificationChannel(CHANNEL, T.t(c, "andKtClipChannel"), NotificationManager.IMPORTANCE_LOW).apply {
            description = T.t(c, "andKtClipChannelDesc")
            setShowBadge(false)
        })
        val forget = PendingIntent.getBroadcast(c, 1, Intent(c, ForgetReceiver::class.java).setAction(FORGET), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val open = PendingIntent.getActivity(c, 2, Intent(c, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val until = if (secs > 0) T.t(c, "andKtClipUntil", "time" to DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(System.currentTimeMillis() + secs * 1000L)))
                    else T.t(c, "andKtClipUntilForget")
        val n = Notification.Builder(c, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_menu_agenda)
            .setContentTitle(T.t(c, "andKtClipTitle", "label" to label))
            .setContentText(until)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(open)
            .setDeleteIntent(forget)
            .addAction(Notification.Action.Builder(null, T.t(c, "clipForget"), forget).build())
            .build()
        nm.notify(NOTE_ID, n)
    }

    private fun cancelNote(c: Context) { c.getSystemService(NotificationManager::class.java)?.cancel(NOTE_ID) }
}

/** „Vergessen“ in der Benachrichtigung: funktioniert auch, wenn die App nicht mehr läuft. */
class ForgetReceiver : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) { if (i.action == Clip.FORGET) Clip.forget(c.applicationContext) }
}

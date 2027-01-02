package de.physikalis.cardfold.rs

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import org.json.JSONObject
import java.io.File
import java.time.LocalDate
import java.util.Calendar

/**
 * Ablaufhinweise bei gesperrtem Tresor (9.5): Rust legt nach dem Entsperren „faellig.json“ ab – nur Termine
 * (ab wann melden, bis wann), Namen nur mit „Namen zeigen“. Einmal täglich prüft der Empfänger die Liste und
 * zeigt höchstens eine Benachrichtigung; dieselbe Meldung wiederholt er erst nach einer Woche.
 */
object Faellig {
    private const val CHANNEL = "ablauf"
    private const val NOTE_ID = 42

    /** Tägliche Prüfung planen (ungenau, gegen 9 Uhr; nach dem Neustart erneut über BOOT_COMPLETED). */
    fun plan(c: Context) {
        val am = c.getSystemService(AlarmManager::class.java) ?: return
        val pi = PendingIntent.getBroadcast(c, 3, Intent(c, FaelligReceiver::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val cal = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 9); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0)
            if (timeInMillis <= System.currentTimeMillis()) add(Calendar.DAY_OF_YEAR, 1)
        }
        am.setInexactRepeating(AlarmManager.RTC, cal.timeInMillis, AlarmManager.INTERVAL_DAY, pi)
    }

    fun check(c: Context) {
        val f = File(c.filesDir, "faellig.json")
        if (!f.exists()) return
        val heute = LocalDate.now()
        val namen = mutableListOf<String>()
        var anzahl = 0
        var abos = 0
        try {
            // Alle Tresore des Geräts; frühere Fassungen schrieben nur eine gemeinsame Liste.
            val j = JSONObject(f.readText())
            val listen = j.optJSONObject("tresore")?.let { t -> t.keys().asSequence().map { t.getJSONObject(it) }.toList() } ?: listOf(j)
            for (a in listen.mapNotNull { it.optJSONArray("eintraege") }) for (i in 0 until a.length()) {
                val e = a.getJSONObject(i)
                if (heute.isBefore(LocalDate.parse(e.getString("ab")))) continue
                anzahl++
                if (e.optBoolean("abo")) abos++
                e.optString("name").takeIf { it.isNotBlank() }?.let { namen.add(it) }
            }
        } catch (_: Exception) { return }
        val merk = File(c.filesDir, "faellig_gemeldet")
        if (anzahl == 0) { merk.delete(); return }
        // Gleiche Lage wie zuletzt gemeldet: erst nach 7 Tagen erneut erinnern.
        val schluessel = "$anzahl|$abos|${namen.joinToString(",")}"
        val alt = merk.takeIf { it.exists() }?.readText()?.split("\n")
        if (alt != null && alt.size == 2 && alt[0] == schluessel && System.currentTimeMillis() - (alt[1].toLongOrNull() ?: 0L) < 7L * 24 * 3600 * 1000) return
        // Nur Abos: „… müssen bald gekündigt werden“, sonst „… laufen bald ab“ (Einzahl/Mehrzahl in der Sprachdatei).
        val titel = T.t(c, if (abos == anzahl) "andKtDueSubs" else "andKtDueCards", "n" to anzahl)
        val hinweis = T.t(c, "andKtDueUnlockHint")
        val text = if (namen.isNotEmpty()) namen.joinToString(", ") + " · " + hinweis else hinweis
        if (show(c, titel, text)) merk.writeText("$schluessel\n${System.currentTimeMillis()}")
    }

    private fun show(c: Context, titel: String, text: String): Boolean {
        val nm = c.getSystemService(NotificationManager::class.java) ?: return false
        if (!nm.areNotificationsEnabled()) return false
        nm.createNotificationChannel(NotificationChannel(CHANNEL, T.t(c, "settingsExpiry"), NotificationManager.IMPORTANCE_DEFAULT).apply {
            description = T.t(c, "andKtDueChannelDesc")
        })
        val open = PendingIntent.getActivity(c, 4, Intent(c, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val n = Notification.Builder(c, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_lock_idle_alarm)
            .setContentTitle(titel)
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setContentIntent(open)
            .setAutoCancel(true)
            // Auf dem Sperrbildschirm ohne Namen
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(Notification.Builder(c, CHANNEL).setSmallIcon(android.R.drawable.ic_lock_idle_alarm).setContentTitle(T.t(c, "appTitle")).setContentText(T.t(c, "typeWarn")).build())
            .build()
        nm.notify(NOTE_ID, n)
        return true
    }
}

/** Tägliche Prüfung bzw. Neuplanung nach Neustart oder App-Update. */
class FaelligReceiver : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) {
        // Neustart und App-Update löschen die geplante Prüfung: neu planen und gleich einmal prüfen.
        if (i.action == Intent.ACTION_BOOT_COMPLETED || i.action == Intent.ACTION_MY_PACKAGE_REPLACED) {
            Faellig.plan(c.applicationContext)
            Faellig.check(c.applicationContext)
        } else Faellig.check(c.applicationContext)
    }
}

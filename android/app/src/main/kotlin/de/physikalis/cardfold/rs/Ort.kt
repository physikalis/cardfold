package de.physikalis.cardfold.rs

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import java.io.File

/**
 * Frei gewählter Speicherort eines Tresors (Storage Access Framework: Ordner, SD-Karte, Cloud-Anbieter).
 * Die Abgleichlogik liegt in Rust (orte.rs); hier nur Lesen, Schreiben und Berechtigungen.
 * Verknüpfungen: files/orte.json, Dateiname → { uri, anzeige, stand (SHA-256), zeit, fehler }.
 */
object Ort {
    /** Ganze Datei lesen; null, wenn nicht erreichbar. Höchstens 200 MB. */
    fun read(c: Context, uri: String): ByteArray? = try {
        c.contentResolver.openInputStream(Uri.parse(uri))?.use { s -> s.readBytes().takeIf { it.size <= 200 * 1024 * 1024 } }
    } catch (_: Exception) { null }

    /** Datei ersetzen. „wt“ kürzt die alte Datei; manche Anbieter kennen nur „w“. */
    fun write(c: Context, uri: String, b: ByteArray): Boolean {
        val u = Uri.parse(uri)
        for (mode in arrayOf("wt", "rwt", "w")) {
            try {
                c.contentResolver.openOutputStream(u, mode)?.use { it.write(b); it.flush() } ?: continue
                // Prüfen, ob die Datei wirklich so lang ist (bei „w“ ohne Kürzen bliebe alter Rest stehen).
                val n = read(c, uri)?.size ?: return true
                if (n == b.size) return true
            } catch (_: Exception) { }
        }
        return false
    }

    /** „Google Drive · Mein Tresor.kdbx“: Anbieter (App-Name) und Dateiname. */
    fun label(c: Context, u: Uri): String {
        val file = try {
            c.contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cur -> if (cur.moveToFirst()) cur.getString(0) else null }
        } catch (_: Exception) { null } ?: (u.lastPathSegment ?: "Tresor.kdbx")
        val app = try {
            val pi = c.packageManager.resolveContentProvider(u.authority ?: "", 0)
            pi?.loadLabel(c.packageManager)?.toString()
        } catch (_: Exception) { null }
        val anbieter = when {
            u.authority == "com.android.externalstorage.documents" -> T.t(c, "andKtDeviceStorage")
            app.isNullOrBlank() -> u.authority ?: ""
            else -> app
        }
        return if (anbieter.isBlank()) file else "$anbieter · $file"
    }

    fun take(c: Context, u: Uri) {
        try { c.contentResolver.takePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION) } catch (_: Exception) { }
    }

    fun release(c: Context, uri: String) {
        try { c.contentResolver.releasePersistableUriPermission(Uri.parse(uri), Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION) } catch (_: Exception) { }
    }

    /** Ein Anbieter ohne Netz kann beliebig lange nicht antworten. */
    private fun <R> mitFrist(ms: Long, f: () -> R): R? {
        var r: R? = null
        Thread { r = f() }.apply { start(); join(ms) }
        return r
    }

    /** Fassung vom Speicherort vor dem Ausfüllen lesen; läuft neben der Abfrage des Fingerabdrucks her. */
    class Holen(c: Context, dir: File) {
        private val d = dir.absolutePath
        @Volatile private var fern: ByteArray? = null
        private val faden = Thread { fern = Native.ortUri(d)?.let { read(c, it) } }.apply { start() }

        /** Vor dem Öffnen des Tresors: kurz warten und eine neuere Fassung übernehmen; was später kommt, bleibt liegen. */
        fun uebernehmen() {
            faden.join(3000)
            fern?.let { Native.ortGeholt(d, it) }
            fern = null
        }
    }

    /**
     * Nach dem Speichern durch den Autofill-Dienst (ohne geöffnete App): den Tresor zum Ausfüllen an seinen Speicherort
     * schreiben. Liegt dort eine fremde Änderung, bleibt sie unberührt, bis Cardfold sie beim Entsperren einarbeitet.
     * Ergebnis: Meldung für den Nutzer, null = alles in Ordnung.
     */
    fun nachAutofill(c: Context, dir: File): String? {
        val d = dir.absolutePath
        val uri = Native.ortUri(d) ?: return null
        val b = Native.ortHochladen(d, mitFrist(20_000) { read(c, uri) })
        if (b != null) Native.ortGeschrieben(d, b, mitFrist(60_000) { write(c, uri, b) } ?: false)
        return Native.ortFehler(d)?.takeIf { it.isNotEmpty() }
    }
}

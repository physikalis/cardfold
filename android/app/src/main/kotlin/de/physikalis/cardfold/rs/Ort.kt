package de.physikalis.cardfold.rs

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest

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
            u.authority == "com.android.externalstorage.documents" -> "Gerätespeicher"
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

    private fun sha256(b: ByteArray): String = MessageDigest.getInstance("SHA-256").digest(b).joinToString("") { "%02x".format(it) }

    /**
     * Nach dem Speichern durch den Autofill-Dienst (ohne geöffnete App): den Tresor „aktuell“ an seinen
     * Speicherort schreiben und den Stand vermerken. Gleiche Regeln wie orte::hochladen.
     */
    fun nachAutofill(c: Context, dir: File) {
        try {
            val f = File(dir, "orte.json"); if (!f.exists()) return
            val name = File(dir, "aktuell").takeIf { it.exists() }?.readText()?.trim() ?: return
            val all = JSONObject(f.readText())
            val o = all.optJSONObject(name) ?: return
            val b = File(dir, name).readBytes()
            val h = sha256(b)
            if (write(c, o.getString("uri"), b)) {
                o.put("stand", h); o.put("fehler", "")
                o.put("zeit", java.text.SimpleDateFormat("dd.MM.yyyy HH:mm", java.util.Locale.GERMANY).format(java.util.Date()))
            } else {
                o.put("fehler", "Speichern in ${o.optString("anzeige")} fehlgeschlagen; die Änderung liegt auf diesem Gerät und wird beim nächsten Öffnen nachgeholt.")
            }
            val tmp = File(dir, "orte.json.tmp"); tmp.writeText(all.toString(2)); tmp.renameTo(f)
        } catch (_: Exception) { }
    }
}

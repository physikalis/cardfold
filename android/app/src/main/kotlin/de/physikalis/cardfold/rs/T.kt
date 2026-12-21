package de.physikalis.cardfold.rs

import android.content.Context
import org.json.JSONObject

/**
 * Übersetzte Texte für Kotlin (Toasts, Dialoge, Benachrichtigungen, Autofill). Rust liefert den Text in der
 * Sprache der App (Einstellung bzw. Systemsprache, auch nachgeladene Sprachdateien), siehe sprache.rs.
 * Funktioniert auch ohne Activity (Autofill-Dienst, geplanter Hintergrundauftrag).
 */
object T {
    /** Text zu [key]; Platzhalter als Paare, z. B. t(c, "andKtSaved", "title" to "Visa"). Bei jedem Fehler der Schlüssel selbst. */
    fun t(c: Context, key: String, vararg args: Pair<String, Any>): String = try {
        val json = if (args.isEmpty()) "" else JSONObject().apply { args.forEach { (k, v) -> put(k, v) } }.toString()
        Native.tr(c.filesDir.absolutePath, key, json).ifEmpty { key }
    } catch (_: Throwable) { key }
}

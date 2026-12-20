package de.physikalis.cardfold.rs

import android.app.Activity
import android.app.AlertDialog
import android.content.pm.PackageManager
import android.os.Bundle
import android.text.InputType
import android.view.View
import android.widget.EditText
import android.widget.Toast
import org.json.JSONObject

/**
 * Neue Anmeldung aus dem Autofill speichern: entsperren → Rust prüft, ob es schon einen Eintrag gibt →
 * Rückfrage (Titel änderbar bzw. „Aktualisieren?“) → Rust schreibt in den Tresor „aktuell“.
 */
class AutofillSaveActivity : Activity() {

    private lateinit var user: String
    private lateinit var pass: String
    private lateinit var url: String
    private lateinit var title: String

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pkg = intent.getStringExtra("pkg") ?: ""
        val domain = intent.getStringExtra("domain") ?: ""
        user = intent.getStringExtra("user") ?: ""
        pass = intent.getStringExtra("pass") ?: ""
        if (pass.isEmpty()) { done("Kein Passwort erkannt"); return }
        val host = domain.substringAfter("://").substringBefore('/').substringBefore(':').removePrefix("www.").lowercase()
        if (host.isNotEmpty()) {
            url = "https://$host"
            title = host
        } else {
            url = "androidapp://$pkg"
            title = appLabel(pkg)
        }
        Unlock.password(this, "Anmeldung in Cardfold speichern", { pw -> check(pw) }, { done(it) })
    }

    /** Name der App für den Titel; ohne Sichtbarkeit (ab Android 11) bleibt der Paketname. */
    private fun appLabel(pkg: String): String = try {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString()
    } catch (_: PackageManager.NameNotFoundException) { pkg }

    private fun check(pw: String) {
        Thread {
            val json = JSONObject(Native.saveCheck(filesDir.absolutePath, pw, url, user))
            runOnUiThread {
                when {
                    json.has("error") -> done(json.optString("error"))
                    json.optString("status") == "exists" -> askUpdate(pw, json)
                    else -> askNew(pw)
                }
            }
        }.start()
    }

    private fun titleField(text: String) = EditText(this).apply {
        setText(text)
        hint = "Titel"
        // Ohne Vorschläge und Autokorrektur, wie alle Eingabefelder von Cardfold.
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        setSelectAllOnFocus(true)
    }

    private fun who() = if (user.isNotEmpty()) "Benutzer: $user" else "ohne Benutzernamen"

    private fun askNew(pw: String) {
        val field = titleField(title)
        AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle("Anmeldung speichern?")
            .setMessage("${who()}\n$url")
            .setView(Unlock.box(this, field))
            .setPositiveButton("Speichern") { _, _ -> commit(pw, "new", "", field.text.toString()) }
            .setNegativeButton("Abbrechen") { _, _ -> done("Nicht gespeichert") }
            .setOnCancelListener { done("Nicht gespeichert") }
            .show()
    }

    private fun askUpdate(pw: String, j: JSONObject) {
        val old = j.optString("title")
        AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle("Anmeldung aktualisieren?")
            .setMessage("Für „$old“ (${who()}) gibt es schon einen Eintrag. Soll er das neue Passwort bekommen?")
            .setPositiveButton("Aktualisieren") { _, _ -> commit(pw, "update", j.optString("uuid"), "") }
            .setNeutralButton("Als neu speichern") { _, _ -> askNew(pw) }
            .setNegativeButton("Abbrechen") { _, _ -> done("Nicht gespeichert") }
            .setOnCancelListener { done("Nicht gespeichert") }
            .show()
    }

    private fun commit(pw: String, action: String, uuid: String, newTitle: String) {
        val data = JSONObject().put("action", action).put("uuid", uuid).put("title", newTitle.trim().ifEmpty { title })
            .put("user", user).put("pass", pass).put("url", url).toString()
        Toast.makeText(this, "Cardfold: speichere …", Toast.LENGTH_SHORT).show()
        Thread {
            val r = JSONObject(Native.saveCommit(filesDir.absolutePath, pw, data))
            // Gewählter Speicherort (Cloud-Ordner o. Ä.): dorthin nachschreiben.
            if (r.optBoolean("ok")) Ort.nachAutofill(this, filesDir)
            runOnUiThread {
                if (r.optBoolean("ok")) done(if (action == "update") "„${r.optString("title")}“ aktualisiert" else "„${r.optString("title")}“ gespeichert")
                else done("Speichern fehlgeschlagen: ${r.optString("error")}")
            }
        }.start()
    }

    private fun done(msg: String) {
        Toast.makeText(this, "Cardfold: $msg", Toast.LENGTH_LONG).show()
        finish()
    }
}

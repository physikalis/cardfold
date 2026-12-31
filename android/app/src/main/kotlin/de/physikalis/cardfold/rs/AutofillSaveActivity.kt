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
        if (pass.isEmpty()) { done(T.t(this, "andKtNoPassword")); return }
        val host = domain.substringAfter("://").substringBefore('/').substringBefore(':').removePrefix("www.").lowercase()
        if (host.isNotEmpty()) {
            url = "https://$host"
            title = host
        } else {
            url = "androidapp://$pkg"
            title = appLabel(pkg)
        }
        Unlock.password(this, T.t(this, "andKtSaveLoginTitle"), { pw -> check(pw) }, { done(it) })
    }

    /** Name der App für den Titel; ohne Sichtbarkeit (ab Android 11) bleibt der Paketname. */
    private fun appLabel(pkg: String): String = try {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString()
    } catch (_: PackageManager.NameNotFoundException) { pkg }

    private fun check(pw: String) {
        Thread {
            val json = JSONObject(Native.saveCheck(filesDir.absolutePath, pw, url, user, pass))
            runOnUiThread {
                when {
                    Unlock.falsch(this, json.optString("error")) ->
                        Unlock.ask(this, T.t(this, "andKtSaveLoginTitle"), { check(it) }, { done(it) }, json.optString("error"))
                    json.has("error") -> done(json.optString("error"))
                    json.optBoolean("same") -> finish()  // steht genau so schon im Tresor
                    json.optString("status") == "exists" -> askUpdate(pw, json)
                    else -> askNew(pw)
                }
            }
        }.start()
    }

    private fun titleField(text: String) = EditText(this).apply {
        setText(text)
        hint = T.t(this@AutofillSaveActivity, "andKtTitleHint")
        // Ohne Vorschläge und Autokorrektur, wie alle Eingabefelder von Cardfold.
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        setSelectAllOnFocus(true)
    }

    private fun who() = if (user.isNotEmpty()) T.t(this, "andKtUserLabel", "user" to user) else T.t(this, "andKtNoUser")

    private fun askNew(pw: String) {
        val field = titleField(title)
        AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle(T.t(this, "andKtSaveLoginQuestion"))
            .setMessage("${who()}\n$url")
            .setView(Unlock.box(this, field))
            .setPositiveButton(T.t(this, "save")) { _, _ -> commit(pw, "new", "", field.text.toString()) }
            .setNegativeButton(T.t(this, "cancel")) { _, _ -> done(T.t(this, "andKtNotSaved")) }
            .setOnCancelListener { done(T.t(this, "andKtNotSaved")) }
            .show()
    }

    private fun askUpdate(pw: String, j: JSONObject) {
        val old = j.optString("title")
        AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle(T.t(this, "browserUpdateTitle"))
            .setMessage(T.t(this, "andKtUpdateQuestion", "title" to old, "who" to who()))
            .setPositiveButton(T.t(this, "browserUpdateOk")) { _, _ -> commit(pw, "update", j.optString("uuid"), "") }
            .setNeutralButton(T.t(this, "andKtSaveAsNew")) { _, _ -> askNew(pw) }
            .setNegativeButton(T.t(this, "cancel")) { _, _ -> done(T.t(this, "andKtNotSaved")) }
            .setOnCancelListener { done(T.t(this, "andKtNotSaved")) }
            .show()
    }

    private fun commit(pw: String, action: String, uuid: String, newTitle: String) {
        val data = JSONObject().put("action", action).put("uuid", uuid).put("title", newTitle.trim().ifEmpty { title })
            .put("user", user).put("pass", pass).put("url", url).toString()
        Toast.makeText(this, T.t(this, "appTitle") + ": " + T.t(this, "andKtSaving"), Toast.LENGTH_SHORT).show()
        Thread {
            val r = JSONObject(Native.saveCommit(filesDir.absolutePath, pw, data))
            // Gewählter Speicherort (Cloud-Ordner o. Ä.): dorthin nachschreiben.
            if (r.optBoolean("ok")) Ort.nachAutofill(this, filesDir)
            runOnUiThread {
                if (r.optBoolean("ok")) done(T.t(this, if (action == "update") "andKtUpdated" else "andKtSaved", "title" to r.optString("title")))
                else done(T.t(this, "saveFailed", "error" to r.optString("error")))
            }
        }.start()
    }

    private fun done(msg: String) {
        Toast.makeText(this, T.t(this, "appTitle") + ": $msg", Toast.LENGTH_LONG).show()
        finish()
    }
}

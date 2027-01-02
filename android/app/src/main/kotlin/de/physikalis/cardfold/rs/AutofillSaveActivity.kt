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

/** Adresse, unter der eine Anmeldung im Tresor steht: Webseite, sonst die App. */
internal fun zieladresse(pkg: String, domain: String): String {
    val host = domain.substringAfter("://").substringBefore('/').substringBefore(':').removePrefix("www.").lowercase()
    return if (host.isNotEmpty()) "https://$host" else "androidapp://$pkg"
}

/**
 * Neue Anmeldung aus dem Autofill speichern: entsperren → Rust prüft, ob es schon einen Eintrag gibt →
 * Rückfrage (Titel änderbar, „Aktualisieren?“ bzw. „Adresse hinzufügen“) → Rust schreibt in den Tresor zum Ausfüllen.
 */
class AutofillSaveActivity : Activity() {

    private lateinit var user: String
    private lateinit var pass: String
    private lateinit var url: String
    private lateinit var title: String
    private lateinit var ort: Ort.Holen

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pkg = intent.getStringExtra("pkg") ?: ""
        val domain = intent.getStringExtra("domain") ?: ""
        user = intent.getStringExtra("user") ?: ""
        pass = intent.getStringExtra("pass") ?: ""
        if (pass.isEmpty()) { done(T.t(this, "andKtNoPassword")); return }
        url = zieladresse(pkg, domain)
        title = if (url.startsWith("https://")) url.removePrefix("https://") else appLabel(pkg)
        ort = Ort.Holen(this, filesDir)
        Unlock.password(this, T.t(this, "andKtSaveLoginTitle"), { pw -> check(pw) }, { done(it) })
    }

    /** Name der App für den Titel; ohne Sichtbarkeit (ab Android 11) bleibt der Paketname. */
    private fun appLabel(pkg: String): String = try {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString()
    } catch (_: PackageManager.NameNotFoundException) { pkg }

    private fun check(pw: String) {
        Thread {
            ort.uebernehmen()
            val json = JSONObject(Native.saveCheck(filesDir.absolutePath, pw, url, user, pass))
            runOnUiThread {
                val falsch = Unlock.falsch(this, json.optString("error"))
                when {
                    falsch != null -> Unlock.ask(this, T.t(this, "andKtSaveLoginTitle"), { check(it) }, { done(it) }, falsch)
                    json.has("error") -> done(json.optString("error"))
                    json.optBoolean("same") -> done(T.t(this, "andKtAlreadySaved", "title" to json.optString("title")))
                    json.optString("status") == "exists" -> askExisting(pw, json, "update")
                    json.optString("status") == "address" -> askExisting(pw, json, "address")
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

    /** Vorhandener Eintrag: neues Passwort (update) oder dieselbe Anmeldung an einer weiteren Adresse (address). */
    private fun askExisting(pw: String, j: JSONObject, action: String) {
        val neu = action == "update"
        AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle(T.t(this, if (neu) "browserUpdateTitle" else "browserAddressTitle"))
            .setMessage(T.t(this, if (neu) "andKtUpdateQuestion" else "andKtAddressQuestion", "title" to j.optString("title"), "who" to who(), "url" to url))
            .setPositiveButton(T.t(this, if (neu) "browserUpdateOk" else "browserAddressOk")) { _, _ -> commit(pw, action, j.optString("uuid"), "") }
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
            val ortFehler = if (r.optBoolean("ok")) Ort.nachAutofill(this, filesDir) else null
            runOnUiThread {
                if (r.optBoolean("ok")) done(listOfNotNull(T.t(this, if (action == "new") "andKtSaved" else "andKtUpdated", "title" to r.optString("title")), ortFehler).joinToString("\n"))
                else done(T.t(this, "saveFailed", "error" to r.optString("error")))
            }
        }.start()
    }

    private fun done(msg: String) {
        Toast.makeText(this, T.t(this, "appTitle") + ": $msg", Toast.LENGTH_LONG).show()
        finish()
    }
}

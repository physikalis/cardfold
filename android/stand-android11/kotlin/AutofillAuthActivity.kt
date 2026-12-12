package de.physikalis.cardfold.rs

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.text.InputType
import android.view.View
import android.widget.EditText
import android.widget.FrameLayout
import android.os.Bundle
import android.os.SystemClock
import android.service.autofill.Dataset
import android.service.autofill.FillResponse
import android.util.Log
import android.view.autofill.AutofillId
import android.view.autofill.AutofillManager
import android.view.autofill.AutofillValue
import android.widget.RemoteViews
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject

/** Fingerabdruck → Hauptpasswort → Rust öffnet den Tresor und sucht passende Anmeldungen → Felder füllen. */
class AutofillAuthActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        @Suppress("DEPRECATION")
        val ids = (intent.getParcelableArrayExtra("ids") ?: arrayOf()).map { it as AutofillId }
        val pkg = intent.getStringExtra("pkg") ?: ""
        val domain = intent.getStringExtra("domain") ?: ""
        val hasUser = intent.getBooleanExtra("hasUser", false)
        if (ids.isEmpty()) { cancel("Keine Felder"); return }
        val search = { pw: String ->
            Thread {
                val t0 = SystemClock.elapsedRealtime()
                val json = Native.findLogins(filesDir.absolutePath, pw, pkg, domain)
                val ms = SystemClock.elapsedRealtime() - t0
                runOnUiThread { deliver(json, ids, hasUser, ms) }
            }.start()
        }
        if (Bio.enrolled(this)) {
            Bio.decrypt(this) { pw, msg -> if (pw == null) cancel(msg.ifEmpty { "Abgebrochen" }) else search(pw) }
        } else {
            askPassword(search)
        }
    }

    /** Ohne eingerichteten Fingerabdruck: Hauptpasswort eintippen. */
    private fun askPassword(then: (String) -> Unit) {
        val field = EditText(this).apply {
            hint = "Hauptpasswort"
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        }
        val pad = (20 * resources.displayMetrics.density).toInt()
        val box = FrameLayout(this).apply { setPadding(pad, pad / 2, pad, 0); addView(field) }
        AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle("Cardfold entsperren")
            .setView(box)
            .setPositiveButton("Entsperren") { _, _ -> then(field.text.toString()) }
            .setNegativeButton("Abbrechen") { _, _ -> cancel("Abgebrochen") }
            .setOnCancelListener { cancel("Abgebrochen") }
            .show()
        field.requestFocus()
    }

    private fun cancel(msg: String) {
        Toast.makeText(this, "Cardfold: $msg", Toast.LENGTH_LONG).show()
        setResult(RESULT_CANCELED)
        finish()
    }

    private fun label(text: String) = RemoteViews(packageName, android.R.layout.simple_list_item_1).apply {
        setTextViewText(android.R.id.text1, text)
    }

    @Suppress("DEPRECATION")
    private fun dataset(o: JSONObject, ids: List<AutofillId>, hasUser: Boolean): Dataset {
        val user = o.optString("user")
        val b = Dataset.Builder(label(o.getString("title") + if (user.isNotEmpty()) " · $user" else ""))
        if (hasUser) b.setValue(ids.first(), AutofillValue.forText(user))
        b.setValue(ids.last(), AutofillValue.forText(o.getString("pass")))
        return b.build()
    }

    private fun deliver(json: String, ids: List<AutofillId>, hasUser: Boolean, ms: Long) {
        if (json.trimStart().startsWith("{")) { cancel(JSONObject(json).optString("error", "Fehler")); return }
        val arr = JSONArray(json)
        val list = (0 until arr.length()).map { arr.getJSONObject(it) }
        val exact = list.filter { it.optBoolean("match") }
        Log.i("cardfold", "Autofill: ${list.size} Vorschläge, ${exact.size} passend, Rust (Entsperren + Suche) $ms ms")
        // Freigabe gilt für die ganze Antwort: Android erwartet eine FillResponse, passende Einträge zuerst.
        if (list.isEmpty()) { cancel("Keine Anmeldung im Tresor"); return }
        val r = FillResponse.Builder()
        list.forEach { r.addDataset(dataset(it, ids, hasUser)) }
        val result = Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, r.build())
        setResult(RESULT_OK, result)
        finish()
    }
}

package de.physikalis.cardfold.rs

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.os.Bundle
import android.os.SystemClock
import android.service.autofill.Dataset
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.util.Log
import android.view.View
import android.view.WindowManager
import android.view.autofill.AutofillId
import android.view.autofill.AutofillManager
import android.view.autofill.AutofillValue
import android.widget.ArrayAdapter
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.RemoteViews
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import java.util.Calendar

/**
 * Fingerabdruck bzw. Hauptpasswort → Rust öffnet den Tresor „aktuell“ → passende Anmeldungen bzw. Karten → Felder füllen.
 */
class AutofillAuthActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        @Suppress("DEPRECATION")
        val ids = (intent.getParcelableArrayExtra("ids") ?: arrayOf()).map { it as AutofillId }
        if (ids.isEmpty()) { cancel(T.t(this, "andKtNoFields")); return }
        val card = intent.getStringExtra("mode") == "card"
        val otpOnly = intent.getStringExtra("mode") == "otp"
        @Suppress("DEPRECATION")
        val otpId = intent.getParcelableExtra<AutofillId>("otp")
        val pkg = intent.getStringExtra("pkg") ?: ""
        val domain = intent.getStringExtra("domain") ?: ""
        val hasUser = intent.getBooleanExtra("hasUser", false)
        fun suchen(pw: String) {
            Thread {
                val t0 = SystemClock.elapsedRealtime()
                val json = if (card) Native.findCards(filesDir.absolutePath, pw) else Native.findLogins(filesDir.absolutePath, pw, pkg, domain)
                val ms = SystemClock.elapsedRealtime() - t0
                val fehler = if (json.trimStart().startsWith("{")) JSONObject(json).optString("error") else ""
                runOnUiThread { if (Unlock.falsch(this, fehler)) Unlock.ask(this, T.t(this, "biometricReason"), { suchen(it) }, { cancel(it) }, fehler) else if (card) deliverCards(json, ids, ms) else if (otpOnly) deliverOtp(json, ids.first(), ms) else deliver(json, ids, hasUser, otpId, ms) }
            }.start()
        }
        Unlock.password(this, T.t(this, "biometricReason"), { suchen(it) }, { cancel(it) })
    }

    private fun cancel(msg: String) {
        Toast.makeText(this, T.t(this, "appTitle") + ": $msg", Toast.LENGTH_LONG).show()
        setResult(RESULT_CANCELED)
        finish()
    }

    private fun label(text: String) = RemoteViews(packageName, android.R.layout.simple_list_item_1).apply {
        setTextViewText(android.R.id.text1, text)
    }

    /** Android setzt die Werte sofort ein. */
    private fun einsetzen(d: Dataset) {
        setResult(RESULT_OK, Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, d))
        finish()
    }

    /** Auswahl im eigenen Dialog (die Vorschlagsliste von Android zeigt nur wenige Zeilen und filtert nach getipptem Text). */
    private fun waehlen(titel: String, zeilen: List<String>, gewaehlt: (Int) -> Unit) {
        val sicht = zeilen.indices.toMutableList()
        val liste = ArrayAdapter(this, android.R.layout.simple_list_item_1, zeilen.toMutableList())
        val suche = EditText(this).apply {
            hint = T.t(this@AutofillAuthActivity, "andSearch")
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
            visibility = if (zeilen.size > 6) View.VISIBLE else View.GONE
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: Editable) {
                    sicht.clear(); sicht.addAll(zeilen.indices.filter { s.trim().toString().lowercase() in zeilen[it].lowercase() })
                    liste.clear(); liste.addAll(sicht.map { zeilen[it] })
                }
            })
        }
        val feld = ListView(this).apply { adapter = liste; isFocusable = false }
        val inhalt = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; addView(Unlock.box(this@AutofillAuthActivity, suche)); addView(feld) }
        val d = AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert).setTitle(titel).setView(inhalt)
            .setNegativeButton(T.t(this, "cancel")) { _, _ -> abbruch() }.setOnCancelListener { abbruch() }.create()
        feld.setOnItemClickListener { _, _, p, _ -> d.dismiss(); gewaehlt(sicht[p]) }
        d.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        d.show()
    }

    private fun abbruch() { setResult(RESULT_CANCELED); finish() }

    private fun zeile(o: JSONObject) = o.optString("title") + (o.optString("user").takeIf { it.isNotEmpty() }?.let { " · $it" } ?: "")

    // ---- Anmeldungen ----------------------------------------------------------------------------

    @Suppress("DEPRECATION")
    private fun dataset(o: JSONObject, ids: List<AutofillId>, hasUser: Boolean, otpId: AutofillId?): Dataset {
        val b = Dataset.Builder(label(zeile(o)))
        if (hasUser) b.setValue(ids.first(), AutofillValue.forText(o.optString("user")))
        b.setValue(ids.last(), AutofillValue.forText(o.getString("pass")))
        // Einmalcode-Feld auf derselben Seite
        val code = o.optString("totp")
        if (otpId != null && code.isNotEmpty()) b.setValue(otpId, AutofillValue.forText(code))
        return b.build()
    }

    /** Seite nur mit Einmalcode: Einträge mit Zwei-Faktor-Code, passende zuerst; Wert = aktueller Code. */
    @Suppress("DEPRECATION")
    private fun deliverOtp(json: String, id: AutofillId, ms: Long) {
        if (json.trimStart().startsWith("{")) { cancel(JSONObject(json).optString("error", T.t(this, "andKtErrorShort"))); return }
        val arr = JSONArray(json)
        val list = (0 until arr.length()).map { arr.getJSONObject(it) }.filter { it.optString("totp").isNotEmpty() }
        val exact = list.filter { it.optBoolean("match") }
        Log.i("cardfold", "Autofill (Zwei-Faktor): ${list.size} Einträge mit Code, ${exact.size} passend, Rust $ms ms")
        if (list.isEmpty()) { cancel(T.t(this, "andKtNoOtp")); return }
        val nimm = { o: JSONObject -> einsetzen(Dataset.Builder(label(zeile(o))).setValue(id, AutofillValue.forText(o.getString("totp"))).build()) }
        exact.singleOrNull()?.takeIf { it.optBoolean("sofort") }?.let { nimm(it); return }
        waehlen(T.t(this, "field_totp"), list.map { zeile(it) }) { nimm(list[it]) }
    }

    private fun deliver(json: String, ids: List<AutofillId>, hasUser: Boolean, otpId: AutofillId?, ms: Long) {
        if (json.trimStart().startsWith("{")) { cancel(JSONObject(json).optString("error", T.t(this, "andKtErrorShort"))); return }
        val arr = JSONArray(json)
        val list = (0 until arr.length()).map { arr.getJSONObject(it) }
        val exact = list.filter { it.optBoolean("match") }
        Log.i("cardfold", "Autofill: ${list.size} Einträge, ${exact.size} passend, Rust (Entsperren + Suche) $ms ms")
        if (list.isEmpty()) { cancel(T.t(this, "andKtNoLogin")); return }
        val nimm = { o: JSONObject ->
            // Zwei-Faktor-Code ohne eigenes Feld auf dieser Seite: gleich in die Zwischenablage
            // (vertraulich, Löschzeit wie eingestellt) für die nächste Seite.
            val code = o.optString("totp")
            if (code.isNotEmpty() && otpId == null) {
                Clip.copy(applicationContext, T.t(this, "field_totp"), code, o.optInt("clipSecs", 30))
                Toast.makeText(this, T.t(this, "appTitle") + ": " + T.t(this, "andKtOtpCopied"), Toast.LENGTH_LONG).show()
            }
            einsetzen(dataset(o, ids, hasUser, otpId))
        }
        // Genau ein Eintrag für diese App: sofort einsetzen. Sonst auswählen, passende stehen oben.
        exact.singleOrNull()?.takeIf { it.optBoolean("sofort") }?.let { nimm(it); return }
        waehlen(T.t(this, "andKtChoose"), list.map { zeile(it) }) { nimm(list[it]) }
    }

    // ---- Karten ---------------------------------------------------------------------------------

    /** Wert für ein Kartenfeld je nach Rolle und Feldart (Text, Liste, Datum); null = Feld leer lassen. */
    private fun cardValue(o: JSONObject, role: String, type: Int, opts: List<String>, maxLen: Int, text: String): AutofillValue? {
        val month = o.optString("month")                  // „03“
        val year = o.optString("year")                    // „2029“
        val yy = year.takeLast(2)
        fun pick(match: (String) -> Boolean): AutofillValue? = opts.indexOfFirst(match).takeIf { it >= 0 }?.let { AutofillValue.forList(it) }
        fun digits(s: String) = s.filter { it.isDigit() }
        fun t(s: String) = s.takeIf { it.isNotEmpty() }?.let { AutofillValue.forText(it) }
        return when (role) {
            "number" -> t(o.optString("number"))
            "member" -> t(o.optString("member"))?.takeIf { maxLen <= 0 || o.optString("member").length <= maxLen }
            "holder" -> t(o.optString("holder"))
            "cvv" -> t(o.optString("cvv"))
            "month" -> {
                if (month.isEmpty()) null
                else if (type == View.AUTOFILL_TYPE_LIST) pick { digits(it).toIntOrNull() == month.toInt() && digits(it).length <= 2 }
                    // Monatsnamen ohne Zahl: die letzten 12 Einträge sind Januar … Dezember (davor ggf. „Monat“).
                    ?: if (opts.size in 12..13) AutofillValue.forList(opts.size - 12 + month.toInt() - 1) else null
                else t(if (maxLen == 1) month.toInt().toString() else month)
            }
            "year" -> {
                if (year.isEmpty()) null
                else if (type == View.AUTOFILL_TYPE_LIST) pick { digits(it) == year } ?: pick { digits(it) == yy }
                else t(if (maxLen == 2 || ("yy" in text && "yyyy" !in text) || ("jj" in text && "jjjj" !in text)) yy else year)
            }
            "exp" -> {
                if (month.isEmpty() || year.isEmpty()) null
                else when (type) {
                    View.AUTOFILL_TYPE_DATE -> {
                        // Letzter Tag des Ablaufmonats, 12 Uhr Ortszeit.
                        val c = Calendar.getInstance().apply { clear(); set(year.toInt(), month.toInt() - 1, 1, 12, 0) }
                        c.set(Calendar.DAY_OF_MONTH, c.getActualMaximum(Calendar.DAY_OF_MONTH))
                        AutofillValue.forDate(c.timeInMillis)
                    }
                    View.AUTOFILL_TYPE_LIST -> pick { digits(it) == month + yy || digits(it) == month + year }
                    else -> t(when {
                        maxLen == 4 -> month + yy
                        maxLen in 6..7 || "yyyy" in text || "jjjj" in text -> "$month/$year"
                        else -> "$month/$yy"
                    })
                }
            }
            else -> null
        }
    }

    @Suppress("DEPRECATION")
    private fun deliverCards(json: String, ids: List<AutofillId>, ms: Long) {
        if (json.trimStart().startsWith("{")) { cancel(JSONObject(json).optString("error", T.t(this, "andKtErrorShort"))); return }
        val roles = intent.getStringArrayExtra("roles") ?: arrayOf()
        val types = intent.getIntArrayExtra("types") ?: IntArray(0)
        val maxLens = intent.getIntArrayExtra("maxLens") ?: IntArray(0)
        val texts = intent.getStringArrayExtra("texts") ?: arrayOf()
        val options = (intent.getStringArrayExtra("options") ?: arrayOf()).map { s -> if (s.isEmpty()) emptyList() else s.split('\u001F') }
        val arr = JSONArray(json)
        // Formular mit Kartennummer: Bankkarten; sonst Kunden-, Bonus- und Mitgliedskarten.
        val nummer = if ("number" in roles) "number" else "member"
        val list = (0 until arr.length()).map { arr.getJSONObject(it) }.filter { it.optString(nummer).isNotEmpty() }
        Log.i("cardfold", "Autofill (Karte): ${list.size} Karten, Rust $ms ms")
        if (list.isEmpty()) { cancel(T.t(this, "andKtNoCard")); return }
        val angebote = mutableListOf<Pair<String, Dataset>>()
        for (o in list) {
            val num = o.optString(nummer)
            val text = o.optString("title").ifEmpty { T.t(this, "group_card") } + " · •••• " + num.takeLast(4)
            val b = Dataset.Builder(label(text))
            var any = false
            for (i in ids.indices) {
                val v = cardValue(o, roles.getOrElse(i) { "" }, types.getOrElse(i) { View.AUTOFILL_TYPE_TEXT },
                    options.getOrElse(i) { emptyList() }, maxLens.getOrElse(i) { 0 }, texts.getOrElse(i) { "" }) ?: continue
                b.setValue(ids[i], v)
                any = true
            }
            if (any) angebote.add(text to b.build())
        }
        if (angebote.isEmpty()) { cancel(T.t(this, "andKtNoCardData")); return }
        // Zahlungsdaten nie ohne Auswahl einsetzen, auch wenn es nur eine Karte gibt.
        waehlen(T.t(this, "andKtChoose"), angebote.map { it.first }) { einsetzen(angebote[it].second) }
    }
}

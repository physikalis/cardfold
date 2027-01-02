package de.physikalis.cardfold.rs

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.service.autofill.Dataset
import android.util.Log
import android.view.View
import android.view.WindowManager
import android.view.autofill.AutofillId
import android.view.autofill.AutofillManager
import android.view.autofill.AutofillValue
import android.widget.RemoteViews
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import java.util.Calendar

/**
 * Fingerabdruck bzw. Hauptpasswort → Rust öffnet den Tresor zum Ausfüllen → passende Anmeldungen bzw. Karten → Felder füllen.
 */
class AutofillAuthActivity : Activity() {

    /** Adresse der Seite bzw. App, die sich einem gewählten Eintrag hinzufügen lässt; leer = nicht anbieten. */
    private var ziel = ""
    private var passwort = ""

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        @Suppress("DEPRECATION")
        val ids = (intent.getParcelableArrayExtra("ids") ?: arrayOf()).map { it as AutofillId }
        if (ids.isEmpty()) { cancel(T.t(this, "andKtNoFields")); return }
        val card = intent.getStringExtra("mode") == "card"
        val otpOnly = intent.getStringExtra("mode") == "otp"
        @Suppress("DEPRECATION")
        val otpIds = (intent.getParcelableArrayExtra("otp") ?: arrayOf()).map { it as AutofillId }
        val domain = intent.getStringExtra("domain") ?: ""
        // Ein Browser zeigt viele Seiten: Er zählt nie selbst als die App, zu der ein Eintrag gehört.
        val pkg = (intent.getStringExtra("pkg") ?: "").takeUnless { istBrowser(it) } ?: ""
        if (domain.isNotEmpty() || pkg.isNotEmpty()) ziel = zieladresse(pkg, domain)
        val hasUser = intent.getBooleanExtra("hasUser", false)
        val ort = Ort.Holen(this, filesDir)
        fun suchen(pw: String) {
            passwort = pw
            Thread {
                ort.uebernehmen()
                val t0 = SystemClock.elapsedRealtime()
                val json = if (card) Native.findCards(filesDir.absolutePath, pw) else Native.findLogins(filesDir.absolutePath, pw, pkg, domain)
                val ms = SystemClock.elapsedRealtime() - t0
                val fehler = if (json.trimStart().startsWith("{")) JSONObject(json).optString("error") else ""
                runOnUiThread { val falsch = Unlock.falsch(this, fehler); if (falsch != null) Unlock.ask(this, T.t(this, "biometricReason"), { suchen(it) }, { cancel(it) }, falsch) else if (card) deliverCards(json, ids, ms) else if (otpOnly) deliverOtp(json, ids, ms) else deliver(json, ids, hasUser, otpIds, ms) }
            }.start()
        }
        Unlock.password(this, T.t(this, "biometricReason"), { suchen(it) }, { cancel(it) })
    }

    @Suppress("DEPRECATION")
    private fun istBrowser(pkg: String) = packageManager.queryIntentActivities(
        Intent(Intent.ACTION_VIEW, Uri.parse("https://example.org")).addCategory(Intent.CATEGORY_BROWSABLE), PackageManager.MATCH_ALL).any { it.activityInfo.packageName == pkg }

    private fun melden(msg: String) = Toast.makeText(applicationContext, T.t(this, "appTitle") + ": $msg", Toast.LENGTH_LONG).show()

    /** Eintrag mit anderer Adresse gewählt: wie die Browser-Erweiterung anbieten, diese hinzuzufügen. Ausgefüllt wird in jedem Fall. */
    private fun mitAdresse(o: JSONObject, weiter: () -> Unit) {
        if (o.optBoolean("match") || ziel.isEmpty()) { weiter(); return }
        val user = o.optString("user")
        val wer = if (user.isEmpty()) T.t(this, "andKtNoUser") else T.t(this, "andKtUserLabel", "user" to user)
        val d = AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle(T.t(this, "browserAddressTitle"))
            .setMessage(T.t(this, "andKtAddressQuestion", "title" to o.optString("title"), "who" to wer, "url" to ziel))
            .setPositiveButton(T.t(this, "browserAddressOk")) { _, _ -> ergaenzen(o, weiter) }
            .setNegativeButton(T.t(this, "no")) { _, _ -> weiter() }
            .setOnCancelListener { abbruch() }
            .show()
        d.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }

    private fun ergaenzen(o: JSONObject, weiter: () -> Unit) {
        melden(T.t(this, "andKtSaving"))
        val daten = JSONObject().put("action", "address").put("uuid", o.getString("uuid")).put("url", ziel).toString()
        Thread {
            val r = JSONObject(Native.saveCommit(filesDir.absolutePath, passwort, daten))
            val ok = r.optBoolean("ok")
            runOnUiThread {
                melden(if (ok) T.t(this, "andKtUpdated", "title" to r.optString("title")) else T.t(this, "saveFailed", "error" to r.optString("error")))
                if (!isFinishing) weiter()
            }
            // Gewählter Speicherort: dauert in einer Cloud länger, darauf wartet das Ausfüllen nicht.
            if (ok) Ort.nachAutofill(applicationContext, filesDir)?.let { runOnUiThread { melden(it) } }
        }.start()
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
        entsperrt = true
        Auswahl.zeigen(this, titel, zeilen, { abbruch() }, gewaehlt)
    }

    /** Die Liste der Einträge ist zu sehen. */
    private var entsperrt = false

    /** Beim Verlassen nicht entsperrt stehen bleiben. */
    override fun onStop() {
        super.onStop()
        if (entsperrt && !isFinishing) abbruch()
    }

    private fun abbruch() { setResult(RESULT_CANCELED); finish() }

    private fun zeile(o: JSONObject) = o.optString("title") + (o.optString("user").takeIf { it.isNotEmpty() }?.let { " · $it" } ?: "")

    /** Code in ein Feld oder, bei einem Kästchen je Ziffer, auf alle verteilt. */
    @Suppress("DEPRECATION")
    private fun codeSetzen(b: Dataset.Builder, ids: List<AutofillId>, code: String) {
        if (ids.size == code.length) ids.forEachIndexed { i, id -> b.setValue(id, AutofillValue.forText(code[i].toString())) }
        else ids.firstOrNull()?.let { b.setValue(it, AutofillValue.forText(code)) }
    }

    // ---- Anmeldungen ----------------------------------------------------------------------------

    @Suppress("DEPRECATION")
    private fun dataset(o: JSONObject, ids: List<AutofillId>, hasUser: Boolean, otpIds: List<AutofillId>): Dataset {
        val b = Dataset.Builder(label(zeile(o)))
        if (hasUser) b.setValue(ids.first(), AutofillValue.forText(o.optString("user")))
        b.setValue(ids.last(), AutofillValue.forText(o.getString("pass")))
        // Einmalcode-Feld auf derselben Seite
        val code = o.optString("totp")
        if (code.isNotEmpty()) codeSetzen(b, otpIds, code)
        return b.build()
    }

    /** Seite nur mit Einmalcode: Einträge mit Zwei-Faktor-Code, passende zuerst; Wert = aktueller Code. */
    @Suppress("DEPRECATION")
    private fun deliverOtp(json: String, ids: List<AutofillId>, ms: Long) {
        if (json.trimStart().startsWith("{")) { cancel(JSONObject(json).optString("error", T.t(this, "andKtErrorShort"))); return }
        val arr = JSONArray(json)
        val list = (0 until arr.length()).map { arr.getJSONObject(it) }.filter { it.optString("totp").isNotEmpty() }
        val exact = list.filter { it.optBoolean("match") }
        Log.i("cardfold", "Autofill (Zwei-Faktor): ${list.size} Einträge mit Code, ${exact.size} passend, Rust $ms ms")
        if (list.isEmpty()) { cancel(T.t(this, "andKtNoOtp")); return }
        val nimm = { o: JSONObject -> einsetzen(Dataset.Builder(label(zeile(o))).also { codeSetzen(it, ids, o.getString("totp")) }.build()) }
        exact.singleOrNull()?.takeIf { it.optBoolean("sofort") }?.let { nimm(it); return }
        waehlen(T.t(this, "field_totp"), list.map { zeile(it) }) { i -> mitAdresse(list[i]) { nimm(list[i]) } }
    }

    private fun deliver(json: String, ids: List<AutofillId>, hasUser: Boolean, otpIds: List<AutofillId>, ms: Long) {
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
            if (code.isNotEmpty() && otpIds.isEmpty()) {
                Clip.copy(applicationContext, T.t(this, "field_totp"), code, o.optInt("clipSecs", 30))
                Toast.makeText(this, T.t(this, "appTitle") + ": " + T.t(this, "andKtOtpCopied"), Toast.LENGTH_LONG).show()
            }
            einsetzen(dataset(o, ids, hasUser, otpIds))
        }
        // Genau ein Eintrag für diese App: sofort einsetzen. Sonst auswählen, passende stehen oben.
        exact.singleOrNull()?.takeIf { it.optBoolean("sofort") }?.let { nimm(it); return }
        waehlen(T.t(this, "andKtChoose"), list.map { zeile(it) }) { i -> mitAdresse(list[i]) { nimm(list[i]) } }
    }

    // ---- Karten ---------------------------------------------------------------------------------

    /** Wert für ein Kartenfeld je nach Rolle und Feldart (Text, Liste, Datum); null = Feld leer lassen. */
    private fun cardValue(o: JSONObject, role: String, type: Int, opts: List<String>, maxLen: Int, text: String, ab: Int, summe: Int): AutofillValue? {
        val month = o.optString("month")                  // „03“
        val year = o.optString("year")                    // „2029“
        val yy = year.takeLast(2)
        fun pick(match: (String) -> Boolean): AutofillValue? = opts.indexOfFirst(match).takeIf { it >= 0 }?.let { AutofillValue.forList(it) }
        fun digits(s: String) = s.filter { it.isDigit() }
        fun t(s: String) = s.takeIf { it.isNotEmpty() }?.let { AutofillValue.forText(it) }
        return when (role) {
            "number" -> {
                val z = digits(o.optString("number"))
                if (summe == 0) t(z) else if (z.length > summe) null else t(z.drop(ab).take(maxLen))
            }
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
        val ab = intent.getIntArrayExtra("ab") ?: IntArray(0)
        val summen = intent.getIntArrayExtra("summen") ?: IntArray(0)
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
                    options.getOrElse(i) { emptyList() }, maxLens.getOrElse(i) { 0 }, texts.getOrElse(i) { "" }, ab.getOrElse(i) { 0 }, summen.getOrElse(i) { 0 }) ?: continue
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

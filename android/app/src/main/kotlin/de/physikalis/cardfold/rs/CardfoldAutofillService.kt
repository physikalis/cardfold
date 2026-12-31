package de.physikalis.cardfold.rs

import android.app.PendingIntent
import android.app.assist.AssistStructure
import android.content.Intent
import android.os.Build
import android.os.CancellationSignal
import android.os.Process
import android.os.SystemClock
import android.service.autofill.AutofillService
import android.service.autofill.FillCallback
import android.service.autofill.FillRequest
import android.service.autofill.Dataset
import android.service.autofill.FillResponse
import android.service.autofill.SaveCallback
import android.service.autofill.SaveInfo
import android.service.autofill.SaveRequest
import android.text.InputType
import android.util.Log
import android.view.View
import android.view.autofill.AutofillId
import android.widget.RemoteViews
import java.util.regex.Pattern

/**
 * Erkennt Anmelde- und Kartenfelder. Ausgefüllt wird erst nach Fingerabdruck bzw. Hauptpasswort in
 * AutofillAuthActivity; neue Anmeldungen speichert AutofillSaveActivity (ebenfalls erst nach Entsperren).
 */
class CardfoldAutofillService : AutofillService() {

    private companion object { val ALLES: Pattern = Pattern.compile("(?s).*"); const val FREI = 3 }

    /** Schon vorhandene Zeichen je Feld bei der Anfrage. */
    private val laengen = HashMap<AutofillId, Int>()

    /** Ein erkanntes Kartenfeld: Rolle, Autofill-Art, Auswahlliste (bei Listen), Höchstlänge, Hinweistexte. */
    class CardField(val id: AutofillId, val role: String, val type: Int, val options: List<String>, val maxLen: Int, val text: String)

    class Fields {
        var user: AutofillId? = null; var password: AutofillId? = null; var lastText: AutofillId? = null; var domain: String? = null
        /** Feld für den Zwei-Faktor-Code (Einmalcode) */
        var otp: AutofillId? = null
        var userValue: String? = null; var passwordValue: String? = null; var lastTextValue: String? = null
        val card = mutableListOf<CardField>()
        fun hasCardNumber() = card.any { it.role == "number" }
        /** Nummer einer Kunden-, Bonus- oder Mitgliedskarte */
        fun hasMember() = card.any { it.role == "member" }
    }

    /** Rolle eines Kartenfelds aus Autofill-Hinweisen, HTML-Attributen, Kennung und Platzhaltertext; null = kein Kartenfeld. */
    private fun cardRole(hints: List<String>, words: String): String? {
        for (h in hints) when (h) {
            View.AUTOFILL_HINT_CREDIT_CARD_NUMBER.lowercase(), "cc-number" -> return "number"
            View.AUTOFILL_HINT_CREDIT_CARD_SECURITY_CODE.lowercase(), "cc-csc" -> return "cvv"
            View.AUTOFILL_HINT_CREDIT_CARD_EXPIRATION_DATE.lowercase(), "cc-exp" -> return "exp"
            View.AUTOFILL_HINT_CREDIT_CARD_EXPIRATION_MONTH.lowercase(), "cc-exp-month" -> return "month"
            View.AUTOFILL_HINT_CREDIT_CARD_EXPIRATION_YEAR.lowercase(), "cc-exp-year" -> return "year"
            "cc-name", "cc-given-name", "cc-family-name", "creditcardholder", "creditcardholdername" -> return "holder"
        }
        fun any(vararg k: String) = k.any { it in words }
        return when {
            any("cvv", "cvc", "csc", "securitycode", "security_code", "security code", "sicherheitscode", "prüfziffer", "prüfnummer", "kartenprüf") -> "cvv"
            any("cardholder", "card_holder", "card holder", "holdername", "nameoncard", "name on card", "name_on_card", "ccname", "cc_name",
                "karteninhaber", "name auf der karte") -> "holder"
            any("expmonth", "exp_month", "exp-month", "expirymonth", "expiry_month", "expirationmonth", "ccmonth", "cc_month", "ablaufmonat") -> "month"
            any("expyear", "exp_year", "exp-year", "expiryyear", "expiry_year", "expirationyear", "ccyear", "cc_year", "ablaufjahr") -> "year"
            any("expir", "expdate", "exp_date", "exp-date", "ablauf", "gültig bis", "gueltig", "valid thru", "mm/yy", "mm/jj", "mm / yy", "mm / jj") -> "exp"
            any("membernumber", "member_number", "member-number", "member number", "membership", "memberid", "member_id", "member-id", "member id",
                "mitgliedsnummer", "mitgliedsnr", "mitglieds-nr", "kundennummer", "kundennr", "kunden-nr", "kundenkarte", "treuekarte", "bonusnummer", "bonuskarte", "vielflieger",
                "customernumber", "customer_number", "customer-number", "customer number", "loyalty", "frequentflyer", "frequent_flyer", "frequent-flyer", "frequent flyer",
                "número de socio", "numero de socio", "número de cliente", "numero de cliente", "pasajero frecuente") -> "member"
            any("cardnumber", "card_number", "card-number", "card number", "ccnumber", "cc_number", "ccnum", "kartennummer", "creditcard", "kreditkarte") -> "number"
            else -> null
        }
    }

    /** Feld für einen Einmalcode (TOTP aus einer Authenticator-App, nicht der SMS-Code einer Bank im Kartenformular)? */
    private fun isOtp(hints: List<String>, words: String): Boolean {
        if (hints.any { it == "one-time-code" || it == "otp" || "otpcode" in it || it == "2faappotpcode" }) return true
        return listOf("totp", "one-time", "onetime", "one_time", "otp_code", "otpcode", "otp-code", "2fa", "twofactor", "two-factor", "two_factor",
            "mfa_code", "mfacode", "authenticator", "verification code", "verificationcode", "einmalcode", "einmal-code", "zwei-faktor",
            "authentifizierungscode", "bestätigungscode").any { it in words } || Regex("(^|[^a-z])otp([^a-z]|$)").containsMatchIn(words)
    }

    /**
     * Felder einsammeln. Unsichtbare Felder (auch in einem ausgeblendeten Elternelement) zählen nicht: Versteckte Felder
     * werden weder ausgefüllt noch hängen sie an der Speicherregel „speichern, wenn alle unsichtbar sind“.
     * Grenze des Systems (geprüft auf Android 9 und 11): Nach einer abgeschickten Anmeldung zeigt Android in derselben
     * Activity keine weiteren Vorschläge (z. B. Kartenfelder), die Sitzung gilt als beendet; ein frischer Bildschirm geht.
     */
    private fun walk(n: AssistStructure.ViewNode, f: Fields) {
        if (n.visibility != View.VISIBLE) return
        n.webDomain?.let { if (it.isNotEmpty()) f.domain = it }
        val hints = n.autofillHints?.map { it.lowercase() } ?: emptyList()
        val idEntry = (n.idEntry ?: "").lowercase()
        val hint = (n.hint ?: "").lowercase()
        val attrs = n.htmlInfo?.attributes?.associate { (it.first ?: "").lowercase() to (it.second ?: "").lowercase() } ?: emptyMap()
        val htmlHints = (attrs["autocomplete"] ?: "").split(' ').filter { it.isNotEmpty() }
        val words = listOf(idEntry, hint, attrs["name"] ?: "", attrs["id"] ?: "", attrs["placeholder"] ?: "", attrs["aria-label"] ?: "").joinToString(" ")
        val cls = n.inputType and InputType.TYPE_MASK_CLASS
        val variation = n.inputType and InputType.TYPE_MASK_VARIATION
        val htmlPw = attrs["type"] == "password"
        val id = n.autofillId
        val textValue = n.autofillValue?.let { if (it.isText) it.textValue.toString() else null }
        if (id != null && textValue != null) laengen[id] = textValue.length
        val isPw = hints.any { "password" in it } || htmlPw || htmlHints.any { "password" in it } || (cls == InputType.TYPE_CLASS_TEXT && variation in listOf(
            InputType.TYPE_TEXT_VARIATION_PASSWORD, InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD, InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD)) ||
            // PIN-Feld mit Zifferntastatur (Einmalcodes sehen oft genauso aus)
            (cls == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD && !isOtp(hints + htmlHints, words))
        val isUser = !isPw && (hints.any { "user" in it || "email" in it || "login" in it } || htmlHints.any { it == "username" || it == "email" } ||
            variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS || variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS ||
            listOf("user", "mail", "login", "benutzer").any { it in idEntry || it in hint })
        val role = (if (id != null && n.autofillType != View.AUTOFILL_TYPE_NONE) cardRole(hints + htmlHints, words) else null)
            .takeIf { it != "member" || (!isPw && !isUser && n.autofillType == View.AUTOFILL_TYPE_TEXT) }
        if (role != null && id != null) {
            // Kundennummer vor einem Passwortfeld ist die Anmeldekennung (siehe unten).
            if (role == "member" && f.password == null) { f.lastText = id; f.lastTextValue = textValue }
            if (f.card.none { it.role == role }) {
                val opts = n.autofillOptions?.map { it.toString() } ?: emptyList()
                f.card.add(CardField(id, role, n.autofillType, opts, n.maxTextLength, words))
            }
        } else {
            if (id != null && n.autofillType == View.AUTOFILL_TYPE_TEXT) {
                when {
                    !isPw && f.otp == null && isOtp(hints + htmlHints, words) -> f.otp = id
                    isPw && f.password == null -> {
                        f.password = id; f.passwordValue = textValue
                        if (f.user == null) { f.user = f.lastText; f.userValue = f.lastTextValue; f.card.removeAll { it.role == "member" && it.id == f.user } }
                    }
                    isUser && f.user == null -> { f.user = id; f.userValue = textValue }
                    !isPw && f.password == null -> { f.lastText = id; f.lastTextValue = textValue }
                }
            }
        }
        for (i in 0 until n.childCount) walk(n.getChildAt(i), f)
    }

    /** Fokussiertes Feld (für Android 9, dort fehlt FillContext.focusedId). */
    private fun focusedIn(st: AssistStructure): android.view.autofill.AutofillId? {
        fun find(n: AssistStructure.ViewNode): android.view.autofill.AutofillId? {
            if (n.isFocused && n.autofillId != null) return n.autofillId
            for (i in 0 until n.childCount) find(n.getChildAt(i))?.let { return it }
            return null
        }
        for (i in 0 until st.windowNodeCount) find(st.getWindowNodeAt(i).rootViewNode)?.let { return it }
        return null
    }

    private fun fields(st: AssistStructure): Fields {
        val f = Fields()
        for (i in 0 until st.windowNodeCount) walk(st.getWindowNodeAt(i).rootViewNode, f)
        return f
    }

    /** Speichern anbieten, sobald Benutzer- und Passwortfeld verschwinden (Anmeldung abgeschickt). */
    private fun saveInfo(f: Fields): SaveInfo? {
        val pw = f.password ?: return null
        val b = SaveInfo.Builder(SaveInfo.SAVE_DATA_TYPE_PASSWORD or SaveInfo.SAVE_DATA_TYPE_USERNAME, arrayOf(pw))
        f.user?.let { b.setOptionalIds(arrayOf(it)) }
        return b.setFlags(SaveInfo.FLAG_SAVE_ON_ALL_VIEWS_INVISIBLE).build()
    }

    /**
     * Ein Vorschlag „Cardfold entsperren“ an allen Feldern; die Auswahl danach füllt sofort aus.
     * Als gesperrte Antwort (FillResponse.setAuthentication) blendet Android ihn aus, sobald im Feld ein Zeichen steht –
     * bei Apps, die das Passwortfeld gleich mit Tastatur öffnen, sah man ihn deshalb nie. Der Filter hält ihn sichtbar,
     * bis [FREI] Zeichen dazugekommen sind: Wer selbst weitertippt, soll den Knopf unter dem Feld sehen. Lief der Dienst gerade
     * erst an, kommt der Vorschlag spät und bleibt unabhängig davon stehen.
     */
    @Suppress("DEPRECATION")
    private fun antwort(ids: Array<AutofillId>, pi: PendingIntent): FillResponse.Builder {
        val rv = RemoteViews(packageName, android.R.layout.simple_list_item_1).apply { setTextViewText(android.R.id.text1, beschriftung()) }
        val b = Dataset.Builder(rv).setAuthentication(pi.intentSender)
        val spaet = SystemClock.elapsedRealtime() - Process.getStartElapsedRealtime() < 5000
        ids.forEach { b.setValue(it, null, if (spaet) ALLES else Pattern.compile("(?s).{0,${(laengen[it] ?: 0) + FREI}}"), rv) }
        return FillResponse.Builder().addDataset(b.build())
    }

    /**
     * Text des Vorschlags. Gemerkt, denn die Übersetzung lädt beim Kaltstart erst den ganzen Rust-Kern;
     * aufgefrischt wird er danach im Hintergrund (Sprache kann gewechselt haben).
     */
    private fun beschriftung(): String {
        val p = getSharedPreferences("autofill", MODE_PRIVATE)
        val neu = { T.t(this, "biometricReason").also { p.edit().putString("text", it).apply() } }
        val alt = p.getString("text", null) ?: return neu()
        Thread { neu() }.start()
        return alt
    }

    @Suppress("DEPRECATION")
    override fun onFillRequest(request: FillRequest, cancel: CancellationSignal, callback: FillCallback) {
        laengen.clear()
        val st = request.fillContexts.last().structure
        val pkg = st.activityComponent.packageName
        if (pkg == packageName) { callback.onSuccess(null); return }
        val f = fields(st)
        // Anmeldung und Karte auf einem Bildschirm: das angetippte Feld entscheidet.
        // ANDROID9: FillContext.focusedId gibt es erst ab Android 10; vorher das fokussierte Feld selbst suchen.
        val focused = if (Build.VERSION.SDK_INT >= 29) request.fillContexts.last().focusedId else focusedIn(st)
        val cardMode = (f.hasCardNumber() || f.hasMember()) && (f.password == null || f.card.any { it.id == focused })
        if (cardMode) {
            // Kartenfelder: nach dem Entsperren die Karten aus dem Tresor anbieten.
            val ids = f.card.map { it.id }.toTypedArray()
            Log.i("cardfold", "Autofill-Anfrage (Karte): $pkg, Felder ${f.card.joinToString { it.role }}")
            val intent = Intent(this, AutofillAuthActivity::class.java)
                .putExtra("mode", "card")
                .putExtra("ids", ids)
                .putExtra("roles", f.card.map { it.role }.toTypedArray())
                .putExtra("types", f.card.map { it.type }.toIntArray())
                .putExtra("maxLens", f.card.map { it.maxLen }.toIntArray())
                .putExtra("texts", f.card.map { it.text }.toTypedArray())
                .putExtra("options", f.card.map { it.options.joinToString("\u001F") }.toTypedArray())
            val pi = PendingIntent.getActivity(this, 2, intent, PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val r = antwort(ids, pi)
            saveInfo(f)?.let { r.setSaveInfo(it) }
            callback.onSuccess(r.build())
            return
        }
        val pw = f.password
        val otp = f.otp
        if (pw == null && otp != null) {
            // Seite nur mit Einmalcode (zweiter Schritt der Anmeldung): nach dem Entsperren die Codes anbieten.
            Log.i("cardfold", "Autofill-Anfrage (Zwei-Faktor): $pkg, Domain ${f.domain}")
            val ids = arrayOf(otp)
            val intent = Intent(this, AutofillAuthActivity::class.java)
                .putExtra("mode", "otp")
                .putExtra("ids", ids)
                .putExtra("pkg", pkg)
                .putExtra("domain", f.domain ?: "")
            val pi = PendingIntent.getActivity(this, 4, intent, PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            callback.onSuccess(antwort(ids, pi).build())
            return
        }
        if (pw == null) { callback.onSuccess(null); return }
        val ids = listOfNotNull(f.user, pw).toTypedArray()
        Log.i("cardfold", "Autofill-Anfrage: $pkg, Domain ${f.domain}, Benutzerfeld ${f.user != null}")
        val intent = Intent(this, AutofillAuthActivity::class.java)
            .putExtra("mode", "login")
            .putExtra("ids", ids)
            .putExtra("pkg", pkg)
            .putExtra("domain", f.domain ?: "")
            .putExtra("hasUser", f.user != null)
        // Einmalcode auf derselben Seite: wird mit ausgefüllt
        if (otp != null) intent.putExtra("otp", otp)
        val pi = PendingIntent.getActivity(this, 1, intent,
            PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val r = antwort(ids, pi)
        saveInfo(f)?.let { r.setSaveInfo(it) }
        callback.onSuccess(r.build())
    }

    /** Neue oder geänderte Anmeldung: Werte einsammeln und AutofillSaveActivity öffnen (Entsperren, Rückfrage, Speichern). */
    override fun onSaveRequest(request: SaveRequest, callback: SaveCallback) {
        var user = ""; var pass = ""; var domain = ""; var pkg = ""
        for (ctx in request.fillContexts) {
            val st = ctx.structure
            val f = fields(st)
            pkg = st.activityComponent.packageName
            f.domain?.let { domain = it }
            f.passwordValue?.takeIf { it.isNotEmpty() }?.let { pass = it }
            f.userValue?.takeIf { it.isNotEmpty() }?.let { user = it }
        }
        if (pass.isEmpty() || pkg == packageName) { callback.onSuccess(); return }
        val intent = Intent(this, AutofillSaveActivity::class.java)
            .putExtra("pkg", pkg)
            .putExtra("domain", domain)
            .putExtra("user", user)
            .putExtra("pass", pass)
        val pi = PendingIntent.getActivity(this, 3, intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_ONE_SHOT)
        // API 28: onSuccess(IntentSender) lässt das System die Activity starten.
        callback.onSuccess(pi.intentSender)
    }
}

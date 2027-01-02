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

    private companion object { val ALLES: Pattern = Pattern.compile("(?s).*"); const val FREI = 3
        // Codefelder. Die vier Muster stehen wortgleich in ios/safari/seite/felder.js (felder.test.mjs vergleicht sie).
        val CODE_STARK = Regex("""totp|2fa|2fpin|2sv|two[-_ ]?f(a|act|ak)|two[-_ ]?step|zwei[-_ ]?faktor|doble[-_ ]?factor|dos[-_ ]?factores|authenticator|one[-_ ]?time[-_ ]?(code|pass|pin|pw|token)|ein(mal|weg)[-_ ]?(code|kode|kennwort|passwort|pin)|(^|[^a-zäöüß])(otp|tan|mfa|otc)([^a-zäöüß]|$)|(^|[^a-zäöüß]|sms|txt|user|input|mail|login)(otp|mfa)[-_ ]?(code|input|pin|pass|field|feld|value|token|digit)|(^|[^a-zäöüß])(sms|m|push|photo|foto|chip|i|e|mail|app|qr)[-_ ]?tan([^a-zäöüß]|$)|(^|[^a-zäöüß]|sms|push|photo|foto|txt)tan[-_ ]?(code|nummer|nr|eingabe|eingeben|feld|input|field|wert|value)|(auth|authentication|authentifizierungs?|autorisierungs|authorization|verify|verification|verifizierungs|verif|bestätigungs|bestaetigungs|login|anmelde|sms|email|e-mail|access|zugangs|freigabe)[-_ ]?(code|kode|token)|c[oó]digo de (verificaci[oó]n|autenticaci[oó]n|acceso|un solo uso|uso [uú]nico)|code de (v[eé]rification|validation)|clave (din[aá]mica|temporal)""")
        val CODE_SCHWACH = Regex("""(^|[^a-zäöüß])(code|kode|c[oó]digo|token|challenge|verification|verificaci[oó]n|passcode|digits?|factor)([^a-zäöüß]|$)""")
        val CODE_PRUEF = Regex("""security[-_ ]?code|sicherheitscode|c[oó]digo de seguridad""")
        val CODE_NICHT = Regex("""post|plz|zip|promo|coupon|cup[oó]n|gutschein|voucher|rabatt|discount|descuento|(^|[^a-zäöüß])aktions|campaign|country|l[äa]nder|pa[ií]s|area|dial|vorwahl|captcha|refer|invit|einlad|empfehl|gift|geschenk|regalo|bar[-_ ]?code|qr[-_ ]?code|sort[-_ ]?code|swift|bic|iban|bank|produ|artikel|article|item|sku|color|colour|farb|source|lang|class|klasse|kurs|course|join|game|spiel|tax|steuer|station|airport|flug|flight|tracking|sendung|paket|reserv|buchung|booking|confirmation number|store|filial|branch|agent|partner|member|mitglied|kunden|customer|search|such|cvv|cvc|csc""")
        /** „txtTanInput“ → „txt tan input“, damit Wortgrenzen auch in Kennungen gelten */
        val KAMEL = Regex("([a-zäöü])([A-Z])")
        /** Felder, die nur „MM“ und „JJ“ heißen, und Kennungen wie „username“ oder „login[email]“: Regeln wie in felder.js */
        val MONAT = Regex("""\s*mm\s*"""); val JAHR = Regex("""\s*(jj|yy|aa){1,2}\s*""")
        val KENNUNG = Regex("""(^|[\[._-])(user(_?name|_?id)?|login(_?name|_?id)?|e-?mail|benutzer(name|kennung)?|usuario)\]?$""")
        fun worte(t: String?) = (t ?: "").replace(KAMEL, "$1 $2").lowercase()
    }

    /** Schon vorhandene Zeichen je Feld bei der Anfrage. */
    private val laengen = HashMap<AutofillId, Int>()

    /**
     * Ein erkanntes Kartenfeld: Rolle, Autofill-Art, Auswahlliste (bei Listen), Höchstlänge, Hinweistexte. Ist die Kartennummer
     * auf mehrere Felder verteilt: ab welcher Ziffer dieses Feld beginnt und wie viele alle zusammen fassen.
     */
    class CardField(val id: AutofillId, val role: String, val type: Int, val options: List<String>, val maxLen: Int, val text: String, val ab: Int = 0, val summe: Int = 0)

    /** Ein Textfeld der Seite mit seiner Kartenrolle (oder null) und den Platzhaltertexten, in Reihenfolge. */
    class Textfeld(val id: AutofillId, val role: String?, val laenge: Int, val text: String, val platzhalter: List<String>)

    class Fields {
        var user: AutofillId? = null; var password: AutofillId? = null; var lastText: AutofillId? = null; var domain: String? = null
        /** Feld für den Zwei-Faktor-Code (Einmalcode) */
        var otp: AutofillId? = null
        /** Kästchen für je eine Ziffer, in Reihenfolge (leer bei einem gewöhnlichen Codefeld) */
        val stellen = mutableListOf<AutofillId>()
        /** Mögliches Codefeld, das nur als einziges Textfeld gilt, und die Zahl der Textfelder */
        var vielleicht: AutofillId? = null; var textfelder = 0
        var userValue: String? = null; var passwordValue: String? = null; var lastTextValue: String? = null
        val card = mutableListOf<CardField>()
        val reihe = mutableListOf<Textfeld>()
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

    /** 2 = sicher ein Einmalcode, 1 = nur mit Zahlenfeld oder als einziges Textfeld, 0 = nein. Regeln wie in ios/safari/seite/felder.js. */
    private fun codeArt(hints: List<String>, words: String): Int {
        if (hints.any { it == "one-time-code" || it == "otp" || "otpcode" in it || it == "2faappotpcode" }) return 2
        if ("captcha" in words) return 0
        if (CODE_STARK.containsMatchIn(words)) return 2
        return if ((CODE_SCHWACH.containsMatchIn(words) || CODE_PRUEF.containsMatchIn(words)) && !CODE_NICHT.containsMatchIn(words)) 1 else 0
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
        val worte = listOf(worte(n.idEntry), worte(n.hint)).plus(listOf("name", "id", "placeholder", "aria-label").map { k -> worte(n.htmlInfo?.attributes?.firstOrNull { it.first.equals(k, true) }?.second) }).joinToString(" ")
        val code = codeArt(hints + htmlHints, worte)
        val laenge = attrs["maxlength"]?.toIntOrNull() ?: n.maxTextLength
        val cls = n.inputType and InputType.TYPE_MASK_CLASS
        val variation = n.inputType and InputType.TYPE_MASK_VARIATION
        // Ein Codefeld mit verdeckter Eingabe bekommt nie das Passwort.
        val htmlPw = attrs["type"] == "password" && !(code == 2 && "current-password" !in htmlHints)
        val id = n.autofillId
        val textValue = n.autofillValue?.let { if (it.isText) it.textValue.toString() else null }
        if (id != null && textValue != null) laengen[id] = textValue.length
        val zahlenfeld = cls == InputType.TYPE_CLASS_NUMBER || cls == InputType.TYPE_CLASS_PHONE || attrs["type"] in listOf("tel", "number") || attrs["inputmode"] == "numeric" || laenge in 4..10
        val istCode = code == 2 || (code == 1 && zahlenfeld)
        val isPw = hints.any { "password" in it } || htmlPw || htmlHints.any { "password" in it } || (cls == InputType.TYPE_CLASS_TEXT && !(code == 2 && attrs["type"] == "password") && variation in listOf(
            InputType.TYPE_TEXT_VARIATION_PASSWORD, InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD, InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD)) ||
            // PIN-Feld mit Zifferntastatur (Einmalcodes sehen oft genauso aus)
            (cls == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD && !istCode)
        val isUser = !isPw && (hints.any { "user" in it || "email" in it || "login" in it } || htmlHints.any { it == "username" || it == "email" } ||
            variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS || variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS ||
            listOf("user", "mail", "login", "benutzer").any { it in idEntry || it in hint } || KENNUNG.containsMatchIn(attrs["name"] ?: ""))
        // „Sicherheitscode“ ist nur neben anderen Kartenfeldern (oder kurz) die Prüfnummer der Karte.
        val role = (if (id != null && n.autofillType != View.AUTOFILL_TYPE_NONE) cardRole(hints + htmlHints, words) else null)
            .takeIf { it != "cvv" || code == 0 || "cc-csc" in htmlHints || laenge in 1..4 || f.card.any { c -> c.role != "cvv" && c.role != "member" } }
            .takeIf { it != "member" || (!isPw && !isUser && n.autofillType == View.AUTOFILL_TYPE_TEXT) }
        if (id != null && n.autofillType == View.AUTOFILL_TYPE_TEXT)
            f.reihe.add(Textfeld(id, role, laenge, words, listOf(hint, attrs["placeholder"] ?: "", attrs["aria-label"] ?: "")))
        if (role != null && id != null) {
            // Kundennummer vor einem Passwortfeld ist die Anmeldekennung (siehe unten).
            if (role == "member" && f.password == null) { f.lastText = id; f.lastTextValue = textValue }
            if (f.card.none { it.role == role }) {
                val opts = n.autofillOptions?.map { it.toString() } ?: emptyList()
                f.card.add(CardField(id, role, n.autofillType, opts, laenge, words))
            }
        } else {
            if (id != null && n.autofillType == View.AUTOFILL_TYPE_TEXT) {
                f.textfelder++
                if (!isPw && laenge == 1) f.stellen.add(id)
                else if (!isPw && code == 1 && !istCode) f.vielleicht = id
                when {
                    !isPw && laenge == 1 -> {}
                    !isPw && istCode -> if (f.otp == null) f.otp = id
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

    /** Kartennummer in Gruppen (4-4-4-4, 4-6-5 oder 4-4-4-4-3) und Ablauf als „MM“ und „JJ“ nebeneinander. */
    private fun gruppen(f: Fields) {
        val r = f.reihe
        val erstes = r.indexOfFirst { it.role == "number" }
        if (erstes >= 0) {
            fun teil(i: Int) = r.getOrNull(i)?.let { it.laenge in 3..6 && (it.role == null || it.role == "number") } == true
            var n = 0; var summe = 0
            while (summe < 15 && teil(erstes + n)) summe += r[erstes + n++].laenge
            if (summe == 16 && teil(erstes + n) && r[erstes + n].laenge == 3 && r[erstes + n].role == "number") summe += r[erstes + n++].laenge
            if (n >= 3 && summe in listOf(15, 16, 19)) {
                f.card.removeAll { it.role == "number" }
                var ab = 0
                for (x in r.subList(erstes, erstes + n)) { f.card.add(CardField(x.id, "number", View.AUTOFILL_TYPE_TEXT, emptyList(), x.laenge, x.text, ab, summe)); ab += x.laenge }
            }
        }
        for ((m, j) in r.zipWithNext()) {
            if (m.role != null || j.role != null || m.platzhalter.none { MONAT.matches(it) } || j.platzhalter.none { JAHR.matches(it) }) continue
            if (f.card.any { it.role == "month" || it.role == "year" || it.role == "exp" }) break
            f.card.add(CardField(m.id, "month", View.AUTOFILL_TYPE_TEXT, emptyList(), m.laenge, m.text))
            f.card.add(CardField(j.id, "year", View.AUTOFILL_TYPE_TEXT, emptyList(), j.laenge, j.text))
            break
        }
    }

    private fun fields(st: AssistStructure): Fields {
        val f = Fields()
        for (i in 0 until st.windowNodeCount) walk(st.getWindowNodeAt(i).rootViewNode, f)
        if (f.stellen.size !in 4..8) f.stellen.clear() else if (f.otp == null) f.otp = f.stellen.first() else f.stellen.clear()
        if (f.otp == null && f.password == null && f.textfelder == 1) f.otp = f.vielleicht
        gruppen(f)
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
                .putExtra("ab", f.card.map { it.ab }.toIntArray())
                .putExtra("summen", f.card.map { it.summe }.toIntArray())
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
            val ids = if (f.stellen.isEmpty()) arrayOf(otp) else f.stellen.toTypedArray()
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
        if (otp != null) intent.putExtra("otp", if (f.stellen.isEmpty()) arrayOf(otp) else f.stellen.toTypedArray())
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

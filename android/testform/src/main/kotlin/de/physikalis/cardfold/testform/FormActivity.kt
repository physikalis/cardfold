package de.physikalis.cardfold.testform

import android.app.Activity
import android.os.Bundle
import android.text.Editable
import android.text.InputFilter
import android.text.InputType
import android.text.TextWatcher
import android.util.Log
import android.view.View
import android.view.autofill.AutofillManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/** Fremde App mit Anmelde- und Kartenformular, an der der Cardfold-Autofill-Dienst geprüft wird. */
class FormActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val d = resources.displayMetrics.density
        val pad = (24 * d).toInt()
        // Nur für android/probe/emulator.py mit erfundenen Daten: Eingaben ins Protokoll, nie ohne diesen Schalter.
        val protokoll = intent.getBooleanExtra("protokoll", false)
        if (protokoll) Log.i("testform", "start")
        fun feld(h: String, typ: Int, vararg hints: String) = EditText(this).apply {
            hint = h; inputType = typ; setAutofillHints(*hints)
            if (!protokoll) return@apply
            setOnFocusChangeListener { _, hat -> if (hat) Log.i("testform", "fokus|$h") }
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: Editable) { Log.i("testform", "wert $h|$s") }
            })
        }
        // Weitere Formulare ohne Autofill-Hinweise: adb shell am start -n …/.FormActivity --es form bonus|kunde|gruppen
        intent.getStringExtra("form")?.let { art ->
            val text = InputType.TYPE_CLASS_TEXT
            fun kurz(h: String, n: Int) = feld(h, InputType.TYPE_CLASS_NUMBER).apply { filters = arrayOf(InputFilter.LengthFilter(n)) }
            val felder = if (art == "gruppen") listOf(kurz("Kartennummer", 4), kurz("Teil 2", 4), kurz("Teil 3", 4), kurz("Teil 4", 4), kurz("MM", 2), kurz("JJ", 2), kurz("CVV", 4))
                else if (art == "bonus") listOf(feld("Nachname", text), feld("Mitgliedsnummer", text)) else
                listOf(feld("Kundennummer", text), feld("Passwort", text or InputType.TYPE_TEXT_VARIATION_PASSWORD))
            setContentView(LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(pad, pad * 3, pad, pad)
                felder.forEach { addView(it) }
            })
            return
        }
        val title = TextView(this).apply { text = "Testformular"; textSize = 26f }
        val user = feld("E-Mail", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS, View.AUTOFILL_HINT_USERNAME)
        val pass = feld("Passwort", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD, View.AUTOFILL_HINT_PASSWORD)
        val out = TextView(this).apply { textSize = 16f }
        val login = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val btn = Button(this).apply {
            text = "Anmelden"
            setOnClickListener {
                if (pass.text.isEmpty()) { out.text = "Passwort fehlt"; return@setOnClickListener }
                out.text = "Angemeldet als ${user.text} (Passwort mit ${pass.text.length} Zeichen)"
                // Wie eine echte App: Formular verschwindet, Autofill darf jetzt „Speichern?“ fragen.
                login.visibility = View.GONE
                getSystemService(AutofillManager::class.java)?.commit()
            }
        }
        login.addView(user); login.addView(pass); login.addView(btn)

        val kTitel = TextView(this).apply { text = "Bezahlen"; textSize = 22f; setPadding(0, pad, 0, 0) }
        val nr = feld("Kartennummer", InputType.TYPE_CLASS_NUMBER, View.AUTOFILL_HINT_CREDIT_CARD_NUMBER)
        val name = feld("Karteninhaber", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PERSON_NAME, "cc-name")
        val ablauf = feld("Gültig bis (MM/JJ)", InputType.TYPE_CLASS_TEXT, View.AUTOFILL_HINT_CREDIT_CARD_EXPIRATION_DATE)
        val cvc = feld("Prüfnummer", InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD, View.AUTOFILL_HINT_CREDIT_CARD_SECURITY_CODE)
        val kOut = TextView(this).apply { textSize = 16f }
        val zahlen = Button(this).apply {
            text = "Bezahlen (nur Anzeige)"
            setOnClickListener {
                val n = nr.text.toString().filter { it.isDigit() }
                kOut.text = "Nummer ${n.length} Ziffern, endet auf ${n.takeLast(4)} · Inhaber „${name.text}“ · bis ${ablauf.text} · Prüfnummer ${cvc.text.length} Ziffern"
            }
        }
        setContentView(ScrollView(this).apply {
            addView(LinearLayout(this@FormActivity).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(pad, pad * 3, pad, pad)
                addView(title); addView(login); addView(out)
                addView(kTitel); addView(nr); addView(name); addView(ablauf); addView(cvc); addView(zahlen); addView(kOut)
            })
        })
    }
}

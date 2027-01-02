package de.physikalis.cardfold.rs

import android.app.Activity
import android.app.AlertDialog
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.View
import android.view.WindowManager
import android.widget.ArrayAdapter
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView

/** Eintrag auswählen (Ausfüllen, Tastatur): Liste mit Suche in einem Dialog ohne Bildschirmfotos. */
object Auswahl {
    fun zeigen(a: Activity, titel: String, zeilen: List<String>, abbruch: () -> Unit, gewaehlt: (Int) -> Unit) {
        val sicht = zeilen.indices.toMutableList()
        val liste = ArrayAdapter(a, android.R.layout.simple_list_item_1, zeilen.toMutableList())
        val suche = EditText(a).apply {
            hint = T.t(a, "andSearch")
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
        val feld = ListView(a).apply { adapter = liste; isFocusable = false }
        val inhalt = LinearLayout(a).apply { orientation = LinearLayout.VERTICAL; addView(Unlock.box(a, suche)); addView(feld) }
        val d = AlertDialog.Builder(a, android.R.style.Theme_DeviceDefault_Dialog_Alert).setTitle(titel).setView(inhalt)
            .setNegativeButton(T.t(a, "cancel")) { _, _ -> abbruch() }.setOnCancelListener { abbruch() }.create()
        feld.setOnItemClickListener { _, _, p, _ -> d.dismiss(); gewaehlt(sicht[p]) }
        d.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        d.show()
    }
}

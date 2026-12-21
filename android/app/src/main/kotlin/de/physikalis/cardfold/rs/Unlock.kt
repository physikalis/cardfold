package de.physikalis.cardfold.rs

import android.app.Activity
import android.app.AlertDialog
import android.text.InputType
import android.view.View
import android.widget.EditText
import android.widget.FrameLayout

/** Hauptpasswort für die Autofill-Activitys: per Fingerabdruck (falls für diesen Tresor eingerichtet), sonst eintippen. */
object Unlock {

    fun password(a: Activity, title: String, ok: (String) -> Unit, cancel: (String) -> Unit) {
        if (Bio.matchesCurrent(a)) {
            Bio.decrypt(a) { pw, msg ->
                when {
                    pw != null -> ok(pw)
                    // Abgebrochen, „Passwort eingeben“, Fingerabdruck ungültig oder Schlüssel fehlt:
                    // immer auf das Hauptpasswort ausweichen; ganz abbrechen geht im Passwortdialog.
                    // Kurz warten, bis der Fingerabdruck-Dialog verschwunden ist (Android 9 schließt sonst den neuen mit).
                    else -> a.window.decorView.postDelayed({ if (!a.isFinishing) ask(a, title, ok, cancel) }, 350)
                }
            }
        } else {
            ask(a, title, ok, cancel)
        }
    }

    /** Ohne passenden Fingerabdruck: Hauptpasswort eintippen. */
    fun ask(a: Activity, title: String, ok: (String) -> Unit, cancel: (String) -> Unit) {
        val field = EditText(a).apply {
            hint = T.t(a, "masterPassword")
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        }
        AlertDialog.Builder(a, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle(title)
            .setView(box(a, field))
            .setPositiveButton(T.t(a, "unlockButton")) { _, _ -> ok(field.text.toString()) }
            .setNegativeButton(T.t(a, "cancel")) { _, _ -> cancel(T.t(a, "andKtCancelled")) }
            .setOnCancelListener { cancel(T.t(a, "andKtCancelled")) }
            .show()
        field.requestFocus()
    }

    /** Eingabefeld mit Rand für einen Dialog. */
    fun box(a: Activity, v: View): FrameLayout {
        val pad = (20 * a.resources.displayMetrics.density).toInt()
        return FrameLayout(a).apply { setPadding(pad, pad / 2, pad, 0); addView(v) }
    }
}

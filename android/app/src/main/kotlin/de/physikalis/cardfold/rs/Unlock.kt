package de.physikalis.cardfold.rs

import android.app.Activity
import android.app.AlertDialog
import android.text.InputType
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.FrameLayout

/** Hauptpasswort für die Autofill-Activitys: per Fingerabdruck (falls für diesen Tresor eingerichtet), sonst eintippen. */
object Unlock {

    /** Tresor, dessen hinter dem Fingerabdruck gespeichertes Passwort gerade geprüft wird. */
    private var ausBio: String? = null

    /** Tresor zum Ausfüllen (Dateiname); derselbe, den Rust gleich öffnet. */
    private fun tresor(a: Activity) = Native.ausfuellTresor(a.filesDir.absolutePath)

    fun password(a: Activity, title: String, ok: (String) -> Unit, cancel: (String) -> Unit) {
        val tresor = tresor(a) ?: run { cancel(T.t(a, "andAfNoVault")); return }
        if (Bio.enrolled(a, tresor)) wennVorn(a) {
            Bio.decrypt(a, tresor) { pw, _ ->
                when {
                    pw != null -> { ausBio = tresor; ok(pw) }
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

    /**
     * Führt [dann] einmal aus, sobald das Fenster den Fokus hat, spätestens nach 1,5 s. Gilt noch die andere App als
     * vorderste, bricht Android die Fingerabdruck-Abfrage sonst gleich wieder ab.
     */
    private fun wennVorn(a: Activity, dann: () -> Unit) {
        if (a.hasWindowFocus()) { dann(); return }
        val v = a.window.decorView
        var offen = true
        lateinit var hoerer: ViewTreeObserver.OnWindowFocusChangeListener
        val los = {
            if (offen) {
                offen = false
                v.viewTreeObserver.removeOnWindowFocusChangeListener(hoerer)
                if (!a.isFinishing) dann()
            }
        }
        hoerer = ViewTreeObserver.OnWindowFocusChangeListener { if (it) v.post { los() } }
        v.viewTreeObserver.addOnWindowFocusChangeListener(hoerer)
        v.postDelayed({ los() }, 1500)
    }

    /**
     * Antwort des Rust-Teils: falsches Hauptpasswort? Dann Hinweis für die erneute Frage, sonst null.
     * Kam es vom Fingerabdruck, wurde es inzwischen geändert: Der Platz ist veraltet und wird verworfen.
     */
    fun falsch(a: Activity, fehler: String): String? {
        if (fehler != T.t(a, "andWrongPassword")) return null
        val t = ausBio ?: return fehler
        ausBio = null
        Bio.clear(a, t)
        return T.t(a, "andBioStale")
    }

    /** Ohne passenden Fingerabdruck: Hauptpasswort eintippen; [hinweis] steht über dem Feld. */
    fun ask(a: Activity, title: String, ok: (String) -> Unit, cancel: (String) -> Unit, hinweis: String? = null) {
        ausBio = null
        val name = T.t(a, "andKtVaultLabel", "name" to (tresor(a) ?: "").removeSuffix(".kdbx"))
        val field = EditText(a).apply {
            hint = T.t(a, "masterPassword")
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            imeOptions = EditorInfo.IME_ACTION_DONE
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        }
        val d = AlertDialog.Builder(a, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle(title)
            .setMessage(listOfNotNull(hinweis, name).joinToString("\n\n"))
            .setView(box(a, field))
            .setPositiveButton(T.t(a, "unlockButton")) { _, _ -> ok(field.text.toString()) }
            .setNegativeButton(T.t(a, "cancel")) { _, _ -> cancel(T.t(a, "andKtCancelled")) }
            .setOnCancelListener { cancel(T.t(a, "andKtCancelled")) }
            .create()
        d.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        // Die Tastatur kommt von selbst, ohne dass man erst ins Feld tippt.
        d.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE)
        d.show()
        // „Fertig“ auf der Tastatur entsperrt wie der Knopf.
        field.setOnEditorActionListener { _, _, _ -> d.getButton(AlertDialog.BUTTON_POSITIVE).performClick(); true }
        field.requestFocus()
    }

    /** Eingabefeld mit Rand für einen Dialog. */
    fun box(a: Activity, v: View): FrameLayout {
        val pad = (20 * a.resources.displayMetrics.density).toInt()
        return FrameLayout(a).apply { setPadding(pad, pad / 2, pad, 0); addView(v) }
    }
}

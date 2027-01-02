package de.physikalis.cardfold.rs

import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.inputmethod.InputMethodManager
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject

/** Für die Cardfold-Tastatur: entsperren wie beim Ausfüllen, Eintrag wählen, Felder an [Freigabe] geben. */
class TastaturActivity : Activity() {
    /** Die Tastaturauswahl von Android liegt über dieser Activity. */
    private var auswahlOffen = false
    /** Die Liste der Einträge ist zu sehen. */
    private var entsperrt = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pkg = intent.getStringExtra("pkg") ?: ""
        val ort = Ort.Holen(this, filesDir)
        fun suchen(pw: String) {
            Thread {
                ort.uebernehmen()
                val json = Native.keyboardEntries(filesDir.absolutePath, pw, pkg)
                runOnUiThread {
                    if (isFinishing) { Native.keyboardPick(-1); return@runOnUiThread }
                    val fehler = if (json.startsWith("{")) JSONObject(json).optString("error") else ""
                    val falsch = Unlock.falsch(this, fehler)
                    when {
                        falsch != null -> Unlock.ask(this, T.t(this, "biometricReason"), { suchen(it) }, { ende(it) }, falsch)
                        fehler.isNotEmpty() -> ende(fehler)
                        else -> waehlen(JSONArray(json), pkg)
                    }
                }
            }.start()
        }
        Unlock.password(this, T.t(this, "biometricReason"), { suchen(it) }, { ende(it) })
    }

    private fun waehlen(a: JSONArray, pkg: String) {
        val liste = (0 until a.length()).map { a.getJSONObject(it) }
        if (liste.isEmpty()) { ende(T.t(this, "andKeyboardNone")); return }
        entsperrt = true
        val zeilen = liste.map { o -> o.optString("titel") + (o.optString("zusatz").takeIf { it.isNotEmpty() }?.let { " · $it" } ?: "") }
        Auswahl.zeigen(this, T.t(this, "andKtChoose"), zeilen, { finish() }) { i ->
            val felder = Native.keyboardPick(i)
            if (felder.isEmpty()) { finish(); return@zeigen }
            Freigabe.setzen(JSONObject(felder), pkg)
            if (gewaehlt(this)) finish() else zurueckZurTastatur()
        }
    }

    /** Zum Tippen wurde auf die gewöhnliche Tastatur gewechselt; zurück darf nur der Nutzer wählen. */
    private fun zurueckZurTastatur() {
        Toast.makeText(this, T.t(this, "andKeyboardChoose"), Toast.LENGTH_LONG).show()
        val v = window.decorView
        // Erst wenn der Auswahldialog zu ist, hat dieses Fenster den Fokus, den Android für die Tastaturauswahl verlangt.
        v.postDelayed({
            getSystemService(InputMethodManager::class.java).showInputMethodPicker()
            v.postDelayed({ if (!auswahlOffen) finish() }, 1500)
        }, 300)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (Freigabe.inhalt == null) return
        if (!hasFocus) auswahlOffen = true else if (auswahlOffen) finish()
    }

    /** Beim Verlassen nicht entsperrt stehen bleiben. */
    override fun onStop() {
        super.onStop()
        if (entsperrt) finish()
    }

    override fun onDestroy() {
        super.onDestroy()
        Native.keyboardPick(-1)
    }

    private fun ende(msg: String) {
        Toast.makeText(this, T.t(this, "appTitle") + ": $msg", Toast.LENGTH_LONG).show()
        finish()
    }

    companion object {
        /** Ist die Cardfold-Tastatur gerade die aktive? */
        fun gewaehlt(a: Activity) = if (Build.VERSION.SDK_INT >= 34) a.getSystemService(InputMethodManager::class.java).currentInputMethodInfo?.packageName == a.packageName
            else Settings.Secure.getString(a.contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD)?.startsWith("${a.packageName}/") == true
    }
}

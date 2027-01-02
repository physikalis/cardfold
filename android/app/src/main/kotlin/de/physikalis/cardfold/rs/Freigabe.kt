package de.physikalis.cardfold.rs

import android.os.Handler
import android.os.Looper
import org.json.JSONObject

/**
 * Felder des Eintrags, die die Cardfold-Tastatur gerade einsetzen darf. Nur im Arbeitsspeicher, nur für eine App, und
 * nach [RUHE_MS] ohne Bedienung, beim Ausblenden der Tastatur oder Ausschalten des Bildschirms vergessen. Inhalt siehe schritt.rs (`freigabe`).
 */
object Freigabe {
    private const val RUHE_MS = 60_000L

    /** Wert und, beim Zwei-Faktor-Code, das Ende seiner Gültigkeit (Sekunden). */
    class Wert(val text: String, val bis: Long?)

    class Feld(private val j: JSONObject) {
        val name: String = j.optString("name")
        fun jetzt(t: Long): Wert? {
            val codes = j.optJSONArray("codes") ?: return Wert(j.optString("wert"), null)
            return (0 until codes.length()).map { codes.getJSONObject(it) }.firstOrNull { it.getLong("ab") <= t && t < it.getLong("bis") }
                ?.let { Wert(it.getString("wert"), it.getLong("bis")) }
        }
    }

    class Inhalt(j: JSONObject) {
        val titel: String = j.optString("titel")
        val bis = j.getLong("bis")
        val felder = j.getJSONArray("felder").let { a -> (0 until a.length()).map { Feld(a.getJSONObject(it)) } }
        val benutzt = HashSet<Int>()
    }

    var inhalt: Inhalt? = null
        private set

    /** App, für die der Eintrag gewählt wurde; null = die erste, in der die Tastatur erscheint. */
    var paket: String? = null
        private set

    /** Freigegeben, aber von der Tastatur noch nicht gezeigt. */
    var wartet = false
        private set

    /** Sagt der Tastatur, dass sich [inhalt] geändert hat. */
    var geaendert: (() -> Unit)? = null

    private val uhr = Handler(Looper.getMainLooper())
    private val ende = Runnable { vergessen() }

    fun sekunden() = System.currentTimeMillis() / 1000

    private fun stellen(ms: Long) {
        uhr.removeCallbacks(ende)
        uhr.postDelayed(ende, ms.coerceAtLeast(0))
    }

    private fun rest() = ((inhalt?.bis ?: 0) - sekunden()) * 1000

    fun setzen(j: JSONObject, fuer: String?) {
        inhalt = Inhalt(j)
        paket = fuer
        wartet = true
        // In der App freigegeben: Zeit für den Wechsel. In der Tastatur gewählt: Sie erscheint gleich wieder.
        stellen(if (fuer == null) rest() else RUHE_MS.coerceAtMost(rest()))
        geaendert?.invoke()
    }

    /** Die Tastatur erscheint in der App [p]: nur dort weiter gelten lassen. */
    fun zeigen(p: String?) {
        if (inhalt == null) return
        if (rest() <= 0 || (paket != null && paket != p)) { vergessen(); return }
        paket = p
        wartet = false
        beruehrt()
    }

    /** Taste gedrückt: Die Ruhezeit beginnt von vorn. */
    fun beruehrt() { if (inhalt != null) stellen(RUHE_MS.coerceAtMost(rest())) }

    fun vergessen() {
        uhr.removeCallbacks(ende)
        if (inhalt == null) return
        inhalt = null
        paket = null
        wartet = false
        geaendert?.invoke()
    }
}

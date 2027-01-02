package de.physikalis.cardfold.rs

import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.inputmethodservice.InputMethodService
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * Cardfold-Tastatur („Schrittweise einfügen“) für Apps und Seiten, die das automatische Ausfüllen nicht unterstützen.
 * Wie auf iPhone und iPad zeigt sie nur Knöpfe mit den Feldnamen eines Eintrags, nie die Werte; ein Tipp setzt ein.
 * Der Eintrag kommt aus der App („Schrittweise einfügen“) oder aus [TastaturActivity], siehe [Freigabe].
 */
class Tastatur : InputMethodService() {
    private val uhr = Handler(Looper.getMainLooper())
    private val takt = object : Runnable { override fun run() { restzeiten(); uhr.postDelayed(this, 1000) } }
    /** Tasten mit Zwei-Faktor-Code: Nummer des Feldes und Taste */
    private val codes = ArrayList<Pair<Int, Button>>()

    private lateinit var titel: TextView
    private lateinit var wechseln: Button
    private lateinit var hinweis: TextView
    private lateinit var felder: LinearLayout
    private var gebaut = false

    private val dunkel get() = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
    private val schrift get() = if (dunkel) Color.WHITE else Color.BLACK
    private fun dp(n: Int) = (n * resources.displayMetrics.density).toInt()

    private val bildschirmAus = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) = Freigabe.vergessen()
    }

    override fun onCreate() {
        super.onCreate()
        Freigabe.geaendert = { fuellen() }
        registerReceiver(bildschirmAus, IntentFilter(Intent.ACTION_SCREEN_OFF))
    }

    override fun onDestroy() {
        unregisterReceiver(bildschirmAus)
        Freigabe.geaendert = null
        uhr.removeCallbacks(takt)
        super.onDestroy()
    }

    // Im Querformat nicht das ganze Fenster verdecken: Das Feld in der App soll sichtbar bleiben.
    override fun onEvaluateFullscreenMode() = false

    override fun onStartInput(info: EditorInfo, restarting: Boolean) {
        super.onStartInput(info, restarting)
        // Nach der Auswahl eines Eintrags wieder erscheinen, sobald das Feld der App den Fokus zurückhat.
        if (Freigabe.wartet && Freigabe.paket == info.packageName && info.inputType != InputType.TYPE_NULL) requestShowSelf(0)
    }

    override fun onStartInputView(info: EditorInfo, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        // Auf dem Sperrbildschirm des Geräts gibt es nichts einzusetzen.
        if (getSystemService(KeyguardManager::class.java).isKeyguardLocked) { Freigabe.vergessen(); andereTastatur(); return }
        // Eigene Felder (Hauptpasswort, Suche) brauchen Buchstaben.
        if (info.packageName == packageName) { andereTastatur(); return }
        Freigabe.zeigen(info.packageName)
        fuellen()
        uhr.removeCallbacks(takt)
        takt.run()
    }

    override fun onWindowHidden() {
        super.onWindowHidden()
        uhr.removeCallbacks(takt)
        if (!Freigabe.wartet) Freigabe.vergessen()
    }

    // ---- Tasten ----------------------------------------------------------------------------------

    private fun andereTastatur() {
        if (!switchToPreviousInputMethod() && !switchToNextInputMethod(false)) getSystemService(InputMethodManager::class.java).showInputMethodPicker()
    }

    private fun eintragWaehlen() {
        Freigabe.vergessen()
        startActivity(Intent(this, TastaturActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
            .putExtra("pkg", currentInputEditorInfo?.packageName ?: ""))
    }

    private fun einsetzen(i: Int, b: Button) {
        val f = Freigabe.inhalt ?: return
        val w = f.felder[i].jetzt(Freigabe.sekunden()) ?: return
        if (currentInputConnection?.commitText(w.text, 1) != true) return
        f.benutzt.add(i)
        beschriften(i, b)
    }

    /** Wie „Weiter“ auf einer gewöhnlichen Tastatur; ohne diese Aktion hilft die Tabulatortaste (Webseiten). */
    private fun naechstesFeld() {
        val o = currentInputEditorInfo?.imeOptions ?: 0
        val weiter = o and EditorInfo.IME_MASK_ACTION == EditorInfo.IME_ACTION_NEXT && o and EditorInfo.IME_FLAG_NO_ENTER_ACTION == 0
        if (!weiter || currentInputConnection?.performEditorAction(EditorInfo.IME_ACTION_NEXT) != true) sendDownUpKeyEvents(KeyEvent.KEYCODE_TAB)
    }

    private fun eingabe() { if (!sendDefaultEditorAction(true)) sendKeyChar('\n') }

    private fun loeschen() = sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)

    // ---- Inhalt ----------------------------------------------------------------------------------

    private fun fuellen() {
        if (!gebaut) return
        felder.removeAllViews()
        codes.clear()
        val f = Freigabe.inhalt
        titel.text = f?.titel ?: T.t(this, "appTitle")
        wechseln.text = T.t(this, if (f == null) "andKeyboardPick" else "andKeyboardOther")
        hinweis.visibility = if (f == null) View.VISIBLE else View.GONE
        if (f == null) return
        val n = if (resources.configuration.screenWidthDp > 560) 4 else 2
        for (anfang in f.felder.indices step n) {
            val zeile = reihe()
            for (i in anfang until anfang + n) {
                if (i >= f.felder.size) { zeile.addView(View(this), breit(1f)); continue }
                val b = taste("") { b -> einsetzen(i, b) }
                b.maxLines = 2
                b.ellipsize = TextUtils.TruncateAt.END
                if (f.felder[i].jetzt(Freigabe.sekunden())?.bis != null) codes.add(i to b)
                beschriften(i, b)
                zeile.addView(b, breit(1f))
            }
            felder.addView(zeile)
        }
    }

    private fun beschriften(i: Int, b: Button) {
        val f = Freigabe.inhalt ?: return
        val t = Freigabe.sekunden()
        val rest = f.felder[i].jetzt(t)?.bis?.let { " · ${it - t} s" } ?: ""
        b.text = (if (i in f.benutzt) "✓ " else "") + f.felder[i].name + rest
        b.contentDescription = f.felder[i].name
    }

    private fun restzeiten() { for ((i, b) in codes) beschriften(i, b) }

    // ---- Aufbau ----------------------------------------------------------------------------------

    private fun breit(anteil: Float) = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, anteil).apply { setMargins(dp(3), dp(3), dp(3), dp(3)) }

    private fun reihe() = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(54))
    }

    private fun taste(text: String, aktion: (Button) -> Unit) = Button(this).apply {
        this.text = text
        isAllCaps = false
        textSize = 15f
        setTextColor(schrift)
        minWidth = 0
        minimumWidth = 0
        setPadding(dp(6), 0, dp(6), 0)
        stateListAnimator = null
        val flaeche = GradientDrawable().apply { cornerRadius = dp(8).toFloat(); setColor(if (dunkel) 0xFF3A3A3C.toInt() else Color.WHITE) }
        background = RippleDrawable(ColorStateList.valueOf(0x40808080), flaeche, null)
        setOnClickListener { performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP); Freigabe.beruehrt(); aktion(this) }
    }

    /** Beschriftung kleiner setzen statt abschneiden, z. B. „Leerzeichen“ auf schmalen Handys. */
    private fun Button.passend(zeilen: Int) = apply {
        maxLines = zeilen
        setAutoSizeTextTypeUniformWithConfiguration(9, 15, 1, TypedValue.COMPLEX_UNIT_SP)
    }

    override fun onCreateInputView(): View {
        titel = TextView(this).apply {
            textSize = 16f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(schrift)
            isSingleLine = true
            ellipsize = TextUtils.TruncateAt.END
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), 0, dp(8), 0)
        }
        wechseln = taste("") { eintragWaehlen() }
        val kopf = reihe().apply {
            addView(titel, breit(1f))
            addView(wechseln, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.MATCH_PARENT).apply { setMargins(dp(3), dp(3), dp(3), dp(3)) })
        }
        hinweis = TextView(this).apply {
            text = T.t(this@Tastatur, "andKeyboardEmpty")
            textSize = 14f
            setTextColor(schrift)
            setPadding(dp(8), dp(4), dp(8), dp(8))
        }
        felder = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val mitte = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; addView(hinweis); addView(felder) }
        val rolle = ScrollView(this).apply { addView(mitte) }

        val abc = taste("ABC") { andereTastatur() }.apply { contentDescription = T.t(this@Tastatur, "andKeyboardPrevious") }
        val weiter = taste(T.t(this, "andKeyboardNext")) { naechstesFeld() }.passend(2)
        val leer = taste(T.t(this, "andKeyboardSpace")) { currentInputConnection?.commitText(" ", 1) }.passend(1)
        val zurueck = taste("⌫") { loeschen() }.apply {
            textSize = 20f
            contentDescription = T.t(this@Tastatur, "delete")
            // Gedrückt halten löscht weiter.
            setOnLongClickListener { b ->
                object : Runnable { override fun run() { if (b.isPressed) { loeschen(); Freigabe.beruehrt(); b.postDelayed(this, 60) } } }.run()
                true
            }
        }
        val enter = taste("↵") { eingabe() }.apply { textSize = 20f; contentDescription = T.t(this@Tastatur, "andKeyboardEnter") }
        val unten = reihe().apply {
            addView(abc, breit(1f)); addView(weiter, breit(1.6f)); addView(leer, breit(1.6f)); addView(zurueck, breit(1f)); addView(enter, breit(1f))
        }

        gebaut = true
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(if (dunkel) 0xFF1C1C1E.toInt() else 0xFFE3E5EA.toInt())
            setPadding(dp(5), dp(4), dp(5), dp(4))
            addView(kopf)
            addView(rolle, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(if (resources.configuration.screenHeightDp < 480) 110 else 170)))
            addView(unten)
            // Ab Android 15 reicht das Fenster bis unter die Gestenleiste.
            setOnApplyWindowInsetsListener { v, i ->
                @Suppress("DEPRECATION")
                val rand = if (Build.VERSION.SDK_INT >= 30) i.getInsets(WindowInsets.Type.navigationBars()).bottom else i.systemWindowInsetBottom
                v.setPadding(dp(5), dp(4), dp(5), dp(4) + rand)
                i
            }
        }
    }
}

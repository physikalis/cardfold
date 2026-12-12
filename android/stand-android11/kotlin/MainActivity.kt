package de.physikalis.cardfold.rs

import android.app.NativeActivity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.biometrics.BiometricManager
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.view.WindowInsets
import android.view.WindowManager
import java.io.File

/**
 * Slint zeichnet in diese NativeActivity (libcardfold.so, android_main).
 * Hier liegt nur, was Android-Schnittstellen braucht: Fingerabdruck, Zwischenablage, Sperre, Bildschirmränder.
 */
class MainActivity : NativeActivity() {
    companion object {
        // Zusätzlich über System.loadLibrary laden, damit die JNI-Rückrufe (native…) gefunden werden.
        init { System.loadLibrary("cardfold") }
        private const val SCAN = 7
    }

    external fun nativeBioResult(ok: Boolean, msg: String, pw: String?)
    external fun nativeLock()
    external fun nativeScanResult(text: String?, error: String?)

    private var mcLock: WifiManager.MulticastLock? = null

    private var stoppedAt = 0L
    // Sperrregeln aus den Einstellungen (Rust ruft setLockPolicy): Millisekunden nach Verlassen, -1 = nie.
    private var lockAfterMs = 2 * 60 * 1000L
    private var lockOnScreenOff = true
    private var scanning = false
    private val screenOff = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) { if (lockOnScreenOff) nativeLock() }
    }

    fun setLockPolicy(secs: Int, screenOffLock: Boolean) {
        lockAfterMs = if (secs < 0) -1L else secs * 1000L
        lockOnScreenOff = screenOffLock
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Bildschirmfotos und Vorschau in „Zuletzt verwendet“ sperren; Testmodus (Datei „testmodus“) erlaubt sie für die Prüfung.
        if (!File(filesDir, "testmodus").exists()) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        super.onCreate(savedInstanceState)
        registerReceiver(screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF))
    }

    override fun onDestroy() {
        try { unregisterReceiver(screenOff) } catch (_: Exception) {}
        multicast(false)
        super.onDestroy()
    }

    override fun onStop() {
        stoppedAt = SystemClock.elapsedRealtime()
        if (lockAfterMs == 0L && !scanning) nativeLock()
        super.onStop()
    }

    override fun onStart() {
        super.onStart()
        if (stoppedAt > 0 && lockAfterMs > 0 && SystemClock.elapsedRealtime() - stoppedAt > lockAfterMs) nativeLock()
        stoppedAt = 0
    }

    // ---- von Rust über JNI aufgerufen ----

    fun bioAvailable(): Boolean =
        getSystemService(BiometricManager::class.java)?.canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG) == BiometricManager.BIOMETRIC_SUCCESS

    fun bioEnrolled(): Boolean = Bio.enrolled(this)

    fun bioEnroll(pw: String) = runOnUiThread {
        Bio.encrypt(this, pw) { ok, msg -> nativeBioResult(ok, msg, null) }
    }

    fun bioUnlock() = runOnUiThread {
        Bio.decrypt(this) { pw, msg -> nativeBioResult(pw != null, msg, pw) }
    }

    fun copyText(label: String, text: String, secs: Int) = runOnUiThread { Clip.copy(this, label, text, secs) }

    fun forgetClip() = runOnUiThread { Clip.forget(this) }

    /** Für die feste Benachrichtigung „Daten in der Zwischenablage“ (Android 13+ fragt einmal nach). */
    fun askNotify() = runOnUiThread {
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED)
            requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 8)
    }

    /** Gerätename für die Geräteliste des Abgleichs. */
    fun deviceName(): String = Build.MODEL ?: "Android"

    /** Rundrufe im WLAN empfangen (nur solange ein Tresor geöffnet ist). */
    fun multicast(on: Boolean) {
        if (on && mcLock == null) {
            mcLock = getSystemService(WifiManager::class.java)?.createMulticastLock("cardfold-abgleich")?.apply { setReferenceCounted(false); acquire() }
        } else if (!on) { mcLock?.release(); mcLock = null }
    }

    fun scanQr() = runOnUiThread {
        scanning = true
        @Suppress("DEPRECATION")
        startActivityForResult(Intent(this, ScanActivity::class.java), SCAN)
    }

    @Deprecated("Activity-Ergebnis der Scan-Ansicht")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == SCAN) scanning = false
        if (requestCode == SCAN) nativeScanResult(data?.getStringExtra("text"), data?.getStringExtra("error"))
    }

    /** Statusleiste oben und Navigationsleiste unten in Pixeln, gepackt als (oben shl 16) or unten. */
    fun insets(): Int {
        val i = window?.decorView?.rootWindowInsets ?: return 0
        val s = i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
        return (s.top shl 16) or (s.bottom and 0xFFFF)
    }
}

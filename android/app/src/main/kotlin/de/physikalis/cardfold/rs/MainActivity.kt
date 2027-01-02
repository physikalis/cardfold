package de.physikalis.cardfold.rs

import android.app.NativeActivity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.biometrics.BiometricManager
import android.net.Uri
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
        private const val BILD = 9
        private const val KAMERA = 11
        private const val ORT = 13
        private const val SPRACHE = 15
        private const val VORLAGE = 17
        private const val WAPPEN = 19
        private const val DATEN = 21
        /** So lange darf eine Auswahl (Datei, Kamera, Druck) offen bleiben, ohne dass danach gesperrt wird. */
        private const val AUSWAHL_MS = 10 * 60 * 1000L
    }

    /** Antwort zum Fingerabdruck von [tresor] (Dateiname): Passwort, Einrichtung fertig (ohne Passwort) oder Grund. */
    external fun nativeBioResult(tresor: String, ok: Boolean, msg: String, pw: String?)
    /** Hinweis mit dem Textschlüssel [key], wenn eine Aktion des Nutzers hier scheitert. */
    external fun nativeHinweis(key: String)
    /** Startfenster: lauscht der Sensor gerade (Hinweis „Finger auflegen“ zeigen)? */
    external fun nativeBioListening(on: Boolean)
    external fun nativeLock()
    /** App verlassen, ohne zu sperren: nicht gespeicherte Eingaben sichern, falls Android die App beendet. */
    external fun nativeHintergrund()
    external fun nativeScanResult(text: String?, error: String?)
    /** Ergebnis der ScanActivity in den Modi „qr“, „mrz“ und „chip“ (QR-Text, MRZ-Zeilen bzw. JSON des Chips). */
    external fun nativeCameraResult(mode: String, text: String?, error: String?)
    /** Gewähltes Bild (QR-Code aus Bildschirmfoto, MRZ aus Foto der Datenseite); null = abgebrochen bzw. mit Namen nicht lesbar. */
    external fun nativeImagePicked(bytes: ByteArray?, name: String)
    /** Ergebnis der Dateiauswahl für Tresore: Modus „oeffnen“, „ort“ oder „kopie“; uri null = abgebrochen. */
    external fun nativeOrtGewaehlt(mode: String, uri: String?, label: String)
    private var ortModus = ""
    /** Inhalt der gewählten Sprachdatei (höchstens 2 MB); null = abgebrochen, leer = nicht lesbar. */
    external fun nativeLanguageFile(bytes: ByteArray?)
    external fun nativeEmblemFile(path: String?)
    external fun nativeOpenedFiles(paths: String?)
    /** Gewählte Datenpakete und Bankdateien (Kopien im Cache-Ordner, ein Pfad je Zeile; fehlt die Kopie, war die Datei nicht lesbar); null = abgebrochen. */
    external fun nativeDataFiles(paths: String?)
    /** Vorlage zum Übersetzen gespeichert: ok, Anzeigename des Ziels (leer und false = abgebrochen). */
    external fun nativeTemplateSaved(ok: Boolean, label: String)
    // Text der Vorlage bis zum Ergebnis von „Speichern unter“.
    private var vorlageText: String? = null

    private var mcLock: WifiManager.MulticastLock? = null

    private var stoppedAt = 0L
    // Sperrregeln aus den Einstellungen (Rust ruft setLockPolicy): Millisekunden nach Verlassen, -1 = nie.
    private var lockAfterMs = 2 * 60 * 1000L
    private var lockOnScreenOff = true
    private var scanning = false
    /** Die Auswahl war zu lange offen: sperren, sobald ihr Ergebnis verarbeitet ist. */
    private var danachSperren = false
    private var scanMode = ""
    // Tresor, für den das Startfenster still lauschen möchte; läuft nur, solange die App im Vordergrund ist.
    private var bioWant: String? = null
    private var bioRuns: String? = null
    private var started = false
    private val screenOff = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) { Freigabe.vergessen(); if (lockOnScreenOff) nativeLock() }
    }

    fun setLockPolicy(secs: Int, screenOffLock: Boolean) {
        lockAfterMs = if (secs < 0) -1L else secs * 1000L
        lockOnScreenOff = screenOffLock
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Bildschirmfotos und Vorschau in „Zuletzt verwendet“ sperren (Standard). Abschaltbar in den Einstellungen
        // (Merkdatei „bildschirmfotos-erlaubt“); die Datei „testmodus“ erlaubt sie ebenfalls.
        if (!File(filesDir, "testmodus").exists() && !File(filesDir, "bildschirmfotos-erlaubt").exists())
            window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        super.onCreate(savedInstanceState)
        registerReceiver(screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF))
        // Tägliche Ablaufprüfung auch ohne Entsperren planen (z. B. nach „Stopp erzwingen“).
        Faellig.plan(applicationContext)
        if (savedInstanceState == null) angekommen(intent)
    }

    override fun onDestroy() {
        try { unregisterReceiver(screenOff) } catch (_: Exception) {}
        multicast(false)
        super.onDestroy()
    }

    // „Zurück“ auf der Hauptliste: in den Hintergrund statt beenden. Slint hängt an dieser Activity;
    // eine neu erzeugte bekäme keine Bildschirmränder mehr (Kopf rutscht unter die Statusleiste).
    @Deprecated("Bis Android 13 der Weg für die Zurück-Taste")
    override fun onBackPressed() { moveTaskToBack(true) }

    override fun onStop() {
        stoppedAt = SystemClock.elapsedRealtime()
        if (lockAfterMs == 0L && !scanning) nativeLock() else nativeHintergrund()
        started = false
        bioStop()
        super.onStop()
    }

    override fun onStart() {
        super.onStart()
        // Während einer Auswahl, der Kamera oder des Druckens nicht sperren, sonst ginge ihr Ergebnis verloren.
        val weg = if (stoppedAt > 0) SystemClock.elapsedRealtime() - stoppedAt else 0
        if (lockAfterMs > 0 && !scanning && weg > lockAfterMs) nativeLock()
        danachSperren = scanning && lockAfterMs >= 0 && weg > maxOf(lockAfterMs, AUSWAHL_MS)
        stoppedAt = 0
        started = true
        Freigabe.vergessen()
        bioStart()
    }

    // ---- von Rust über JNI aufgerufen ----

    fun bioAvailable(): Boolean = when {
        Build.VERSION.SDK_INT >= 30 ->
            getSystemService(BiometricManager::class.java)?.canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG) == BiometricManager.BIOMETRIC_SUCCESS
        // ANDROID9: Android 10 kennt nur canAuthenticate() ohne Stufe, Android 9 nur den FingerprintManager.
        Build.VERSION.SDK_INT == 29 ->
            @Suppress("DEPRECATION") (getSystemService(BiometricManager::class.java)?.canAuthenticate() == BiometricManager.BIOMETRIC_SUCCESS)
        else -> @Suppress("DEPRECATION") getSystemService(android.hardware.fingerprint.FingerprintManager::class.java)
            ?.let { it.isHardwareDetected && it.hasEnrolledFingerprints() } == true
    }

    fun bioEnrolled(tresor: String): Boolean = Bio.enrolled(this, tresor)

    fun bioEnroll(tresor: String, pw: String) = runOnUiThread {
        Bio.encrypt(this, tresor, pw) { ok, msg -> nativeBioResult(tresor, ok, msg, null) }
    }

    /** Fingerabdruck dieses Tresors verwerfen (ausgeschaltet, Hauptpasswort geändert, Tresor entfernt). */
    fun bioClear(tresor: String) = Bio.clear(this, tresor)

    /**
     * Vom Startfenster: Sensor still für [tresor] lauschen lassen oder abschalten (leer). Antwort: Kann dieses
     * Gerät still lauschen? Sonst bleibt der Knopf „Mit Fingerabdruck“ (BiometricPrompt).
     */
    @Suppress("DEPRECATION")
    fun bioListen(tresor: String): Boolean {
        val can = tresor.isNotEmpty() && Bio.enrolled(this, tresor) && getSystemService(android.hardware.fingerprint.FingerprintManager::class.java)
            ?.let { try { it.isHardwareDetected && it.hasEnrolledFingerprints() } catch (_: SecurityException) { false } } == true
        runOnUiThread {
            bioWant = tresor.takeIf { can }
            if (bioWant != null) bioStart() else bioStop()
        }
        return can
    }

    private fun bioStart() {
        val tresor = bioWant ?: return
        if (!started || (Bio.isListening() && bioRuns == tresor)) return
        bioRuns = tresor
        val ok = Bio.listen(this, tresor, { msg -> nativeBioResult(tresor, false, msg, null) }) { pw, msg ->
            nativeBioListening(false)
            if (pw != null) { bioWant = null; nativeBioResult(tresor, true, "", pw) } else if (msg.isNotEmpty()) nativeBioResult(tresor, false, msg, null)
        }
        nativeBioListening(ok)
    }

    private fun bioStop() {
        if (!Bio.isListening()) return
        Bio.stopListening()
        nativeBioListening(false)
    }

    fun bioUnlock(tresor: String) = runOnUiThread {
        Bio.decrypt(this, tresor) { pw, msg -> nativeBioResult(tresor, pw != null, msg, pw) }
    }

    fun copyText(label: String, text: String, secs: Int) = runOnUiThread { Clip.copy(this, label, text, secs) }

    fun forgetClip() = runOnUiThread { Clip.forget(this) }

    /** Für die feste Benachrichtigung „Daten in der Zwischenablage“ (Android 13+ fragt einmal nach). */
    /** Android-Version (API-Stufe), für Hinweise in der Oberfläche. */
    fun sdkInt(): Int = Build.VERSION.SDK_INT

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

    /** Kamera (QR-Code, MRZ) bzw. NFC (Pass-Chip) für den Editor; Texte kommen übersetzt aus dem Rust-Kern. */
    fun scanStart(mode: String, hint: String, hint2: String, extra: String, err: String) = runOnUiThread {
        scanning = true
        scanMode = mode
        val i = Intent(this, ScanActivity::class.java).putExtra("mode", mode).putExtra("hint", hint)
            .putExtra("hint2", hint2).putExtra("extra", extra).putExtra("err", err)
        @Suppress("DEPRECATION")
        startActivityForResult(i, KAMERA)
    }

    /** Laufende Chip-Lesung beenden (der gekoppelte PC hat seine Anfrage abgebrochen oder die Frist ist um).
     *  Das Ergebnis kommt dann wie bei „Zurück“ leer über nativeCameraResult. */
    fun scanStop() = runOnUiThread { if (scanning && scanMode == "chip") finishActivity(KAMERA) }

    /** Autofill: 0 = nicht verfügbar, 1 = Cardfold ist nicht der Autofill-Dienst, 2 = Cardfold füllt aus. */
    fun autofillState(): Int {
        val am = getSystemService(android.view.autofill.AutofillManager::class.java) ?: return 0
        return try {
            // hasEnabledAutofillServices() liefert nach einer Aktualisierung oder dem Beenden der App zunächst false,
            // obwohl Cardfold gewählt ist; dann zählt die Android-Einstellung selbst.
            val gewaehlt = try { android.provider.Settings.Secure.getString(contentResolver, "autofill_service") } catch (_: Exception) { null }
            if (!am.isAutofillSupported) 0 else if (am.hasEnabledAutofillServices() || gewaehlt?.startsWith("$packageName/") == true) 2 else 1
        } catch (_: Exception) { 0 }
    }

    /** Android-Auswahl „Autofill-Dienst“ mit Cardfold vorgeschlagen öffnen (die Bestätigung gibt der Nutzer selbst). */
    fun openAutofillSettings() = runOnUiThread {
        val ziele = listOf(
            Intent(android.provider.Settings.ACTION_REQUEST_SET_AUTOFILL_SERVICE, android.net.Uri.parse("package:$packageName")),
            Intent(android.provider.Settings.ACTION_SETTINGS))
        if (ziele.none { i -> try { startActivity(i); true } catch (_: Exception) { false } }) nativeHinweis("openFailed")
    }

    /** Ist die Cardfold-Tastatur in Android eingeschaltet? */
    fun keyboardOn(): Boolean = getSystemService(android.view.inputmethod.InputMethodManager::class.java).enabledInputMethodList.any { it.packageName == packageName }

    /** Android-Liste der Tastaturen öffnen; einschalten muss der Nutzer selbst. */
    fun openKeyboardSettings() = runOnUiThread {
        try { startActivity(Intent(android.provider.Settings.ACTION_INPUT_METHOD_SETTINGS)) } catch (_: Exception) { nativeHinweis("openFailed") }
    }

    /** „Schrittweise einfügen“: Felder eines Eintrags an die Tastatur geben; sie gelten, bis Cardfold wieder geöffnet wird. */
    fun shareFields(json: String): Boolean = try {
        val j = org.json.JSONObject(json)
        runOnUiThread { Freigabe.setzen(j, null) }
        true
    } catch (_: org.json.JSONException) { false }

    /** NFC: 0 = kein NFC, 1 = vorhanden, aber aus, 2 = an. */
    fun nfcState(): Int {
        val a = android.nfc.NfcAdapter.getDefaultAdapter(this) ?: return 0
        return if (a.isEnabled) 2 else 1
    }

    /** NFC-Einstellung öffnen („Chip lesen“ bei ausgeschaltetem NFC). Bei der Rückkehr meldet sich die App mit Modus „nfc“. */
    fun openNfcSettings() = runOnUiThread {
        scanning = true  // nicht sperren, während die Einstellung offen ist
        scanMode = "nfc"
        val ziele = listOf(android.provider.Settings.ACTION_NFC_SETTINGS, android.provider.Settings.ACTION_WIRELESS_SETTINGS)
        val ok = ziele.any { a ->
            try { @Suppress("DEPRECATION") startActivityForResult(Intent(a), KAMERA); true } catch (_: Exception) { false }
        }
        if (!ok) { scanning = false; nativeHinweis("openFailed") }
    }

    /** Bild aus der Android-Auswahl holen (keine Kamera, keine Berechtigung nötig). */
    fun pickImage() = runOnUiThread {
        scanning = true  // nicht sperren, während die Auswahl offen ist
        val i = Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE)
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(Intent.createChooser(i, T.t(this, "chooseImage")), BILD)
        } catch (_: Exception) { scanning = false; nativeImagePicked(null, ""); nativeHinweis("andNoImagePicker") }
    }

    /** Speicherort eines Tresors: Datei öffnen („oeffnen“), neuen Ort anlegen („ort“) oder Kopie bzw. Anhang speichern („kopie“, „anhang“). */
    fun ortWaehlen(mode: String, name: String) = runOnUiThread {
        scanning = true  // nicht sperren, während die Auswahl offen ist
        ortModus = mode
        val i = if (mode == "oeffnen") Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
        else Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/octet-stream").putExtra(Intent.EXTRA_TITLE, name)
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(i, ORT)
        } catch (_: Exception) { scanning = false; nativeOrtGewaehlt(mode, null, ""); nativeHinweis("andNoFilePicker") }
    }

    /** Seite für den laufenden Druckauftrag; muss bis zum Ende des Auftrags leben. */
    private var druckseite: android.webkit.WebView? = null
    private var druckt = false

    override fun onResume() {
        super.onResume()
        if (druckt) { druckt = false; scanning = false }
        nachholen()  // kommt nach onActivityResult
    }

    /** Aufgeschobene Sperre nach einer zu lange offenen Auswahl. */
    private fun nachholen() { if (danachSperren && !scanning) { danachSperren = false; nativeLock() } }

    /** Druckt eine HTML-Seite über den Druckdialog von Android (auch „Als PDF speichern“), ohne eine Datei anzulegen. */
    fun drucken(name: String, html: String): Boolean {
        if (!packageManager.hasSystemFeature("android.software.print") || !packageManager.hasSystemFeature("android.software.webview")) return false
        runOnUiThread {
            val seite = android.webkit.WebView(this)
            druckseite = seite
            seite.webViewClient = object : android.webkit.WebViewClient() {
                override fun onPageFinished(v: android.webkit.WebView, url: String?) {
                    if (v !== druckseite || druckt) return
                    scanning = true  // nicht sperren, während der Druckdialog offen ist
                    druckt = true
                    try {
                        getSystemService(android.print.PrintManager::class.java).print(name, v.createPrintDocumentAdapter(name), null)
                    } catch (_: Exception) { scanning = false; druckt = false; nativeHinweis("openFailed") }
                }
            }
            seite.loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
        }
        return true
    }

    /** Sprachdatei (ARB) aus der Android-Auswahl; ARB hat keinen festen MIME-Typ, daher alle Dateien. */
    fun pickLanguageFile() = runOnUiThread {
        scanning = true  // nicht sperren, während die Auswahl offen ist
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(i, SPRACHE)
        } catch (_: Exception) { scanning = false; nativeLanguageFile(null); nativeHinweis("andNoFilePicker") }
    }

    /** Wappendateien wählen, auch mehrere; SVG hat nicht bei jedem Anbieter den richtigen MIME-Typ, daher alle Dateien. */
    fun pickEmblemFile() = runOnUiThread {
        scanning = true  // nicht sperren, während die Auswahl offen ist
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(i, WAPPEN)
        } catch (_: Exception) { scanning = false; nativeHinweis("andNoFilePicker") }
    }

    /** Datenpakete (.paket) und eigene Bankdateien (.md, .csv) wählen, auch mehrere auf einmal. */
    fun pickDataFiles() = runOnUiThread {
        scanning = true  // nicht sperren, während die Auswahl offen ist
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(i, DATEN)
        } catch (_: Exception) { scanning = false; nativeDataFiles(null); nativeHinweis("andNoFilePicker") }
    }

    /** Gewählte Dateien samt Namen in den Cache-Ordner kopieren (höchstens gut 200 MB; darüber wird
     *  abgeschnitten, Rust meldet die Datei dann als zu groß); Rust liest und löscht sie. Der Pfad einer nicht
     *  lesbaren Datei kommt ohne Kopie mit, damit Rust sie mit Namen melden kann. */
    private fun copyFiles(uris: List<Uri>, ordner: String, fertig: (String) -> Unit) = Thread {
        val dir = java.io.File(cacheDir, ordner)
        dir.deleteRecursively()
        dir.mkdirs()
        val paths = ArrayList<String>()
        for ((k, uri) in uris.withIndex()) {
            val name = try {
                contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
            } catch (_: Exception) { null } ?: "datei"
            // Pfadzeichen im Namen sind ungültig; der Name entscheidet in Rust, ob es ein Paket, eine .md oder eine .csv ist.
            val f = java.io.File(dir, "$k-" + name.replace(Regex("[\\/:*?\"<>|\n\r]"), "_"))
            try {
                contentResolver.openInputStream(uri)?.use { s ->
                    f.outputStream().use { o ->
                        val buf = ByteArray(1 shl 16)
                        var n = 0L
                        while (true) {
                            val r = s.read(buf)
                            if (r < 0) break
                            n += r
                            o.write(buf, 0, r)
                            if (n > 201L * 1024 * 1024) break
                        }
                    }
                }
            } catch (_: Exception) { f.delete() }
            paths.add(f.absolutePath)
        }
        fertig(paths.joinToString("\n"))
    }.start()

    /** Über „Teilen“ oder „Öffnen mit“ angekommene Dateien an Rust geben, jede nur einmal. */
    private fun angekommen(i: Intent?) {
        if (i == null || (i.action != Intent.ACTION_VIEW && i.action != Intent.ACTION_SEND)) return
        @Suppress("DEPRECATION")
        val uri = i.data ?: i.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)
        // Nur fremde Inhalte: Ein „file:“ könnte auf eigene Dateien der App zeigen.
        if (uri == null || uri.scheme != "content" || uri.authority?.startsWith(packageName) == true) return
        i.action = null
        copyFiles(listOf(uri), "geoeffnet") { nativeOpenedFiles(it) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        angekommen(intent)
    }

    /** Text (Übersetzungsvorlage, Bedarfsliste) über „Speichern unter“ ablegen; [name] = vorgeschlagener Dateiname. */
    fun saveTemplate(name: String, text: String) = runOnUiThread {
        scanning = true  // nicht sperren, während die Auswahl offen ist
        vorlageText = text
        val i = Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
            .setType(if (name.endsWith(".txt")) "text/plain" else "application/json").putExtra(Intent.EXTRA_TITLE, name)
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(i, VORLAGE)
        } catch (_: Exception) { scanning = false; vorlageText = null; nativeTemplateSaved(false, ""); nativeHinweis("andNoFilePicker") }
    }

    fun ortLesen(uri: String): ByteArray? = Ort.read(this, uri)
    fun ortSchreiben(uri: String, b: ByteArray): Boolean = Ort.write(this, uri, b)
    fun ortFreigeben(uri: String) = Ort.release(this, uri)

    @Deprecated("Activity-Ergebnis der Scan-Ansicht bzw. der Bildauswahl")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == SCAN) scanning = false
        if (requestCode == SCAN) nativeScanResult(data?.getStringExtra("text"), data?.getStringExtra("error"))
        if (requestCode == KAMERA) {
            scanning = false
            nativeCameraResult(scanMode, data?.getStringExtra("text"), data?.getStringExtra("error"))
        }
        if (requestCode == ORT) {
            scanning = false
            val uri = data?.data
            if (resultCode != RESULT_OK || uri == null) { nativeOrtGewaehlt(ortModus, null, ""); return }
            // Für „oeffnen“ und „ort“ dauerhaft merken (auch nach Neustart); eine Kopie und ein Anhang brauchen das nicht.
            if (ortModus == "oeffnen" || ortModus == "ort") Ort.take(this, uri)
            nativeOrtGewaehlt(ortModus, uri.toString(), Ort.label(this, uri))
        }
        if (requestCode == SPRACHE) {
            scanning = false
            val uri = data?.data
            if (resultCode != RESULT_OK || uri == null) { nativeLanguageFile(null); return }
            // Höchstens 2 MB; größere Dateien gelten als nicht lesbar.
            val bytes = try { contentResolver.openInputStream(uri)?.use { s -> s.readBytes().takeIf { it.size <= 2 * 1024 * 1024 } } } catch (_: Exception) { null }
            nativeLanguageFile(bytes ?: ByteArray(0))
        }
        if (requestCode == WAPPEN) {
            scanning = false
            val uris = ArrayList<Uri>()
            data?.clipData?.let { c -> for (k in 0 until c.itemCount) uris.add(c.getItemAt(k).uri) }
            data?.data?.let { if (uris.isEmpty()) uris.add(it) }
            if (resultCode == RESULT_OK && uris.isNotEmpty()) copyFiles(uris, "wappen-import") { nativeEmblemFile(it) }
        }
        if (requestCode == DATEN) {
            val uris = ArrayList<Uri>()
            data?.clipData?.let { c -> for (k in 0 until c.itemCount) uris.add(c.getItemAt(k).uri) }
            data?.data?.let { if (uris.isEmpty()) uris.add(it) }
            if (resultCode == RESULT_OK && uris.isNotEmpty()) {
                // Kopiert wird im Hintergrund; erst danach darf die Sperre kommen, sonst fehlte die Datei im Entwurf.
                copyFiles(uris, "daten-import") { nativeDataFiles(it); runOnUiThread { scanning = false; nachholen() } }
            } else { scanning = false; nativeDataFiles(null) }
        }
        if (requestCode == VORLAGE) {
            scanning = false
            val text = vorlageText
            vorlageText = null
            val uri = data?.data
            if (resultCode != RESULT_OK || uri == null || text == null) { nativeTemplateSaved(false, ""); return }
            val label = Ort.label(this, uri)
            val b = text.toByteArray(Charsets.UTF_8)
            // „wt“ kürzt eine vorhandene Datei; manche Anbieter kennen nur „w“.
            val ok = arrayOf("wt", "w").any { mode ->
                try { contentResolver.openOutputStream(uri, mode)?.use { it.write(b); it.flush() } != null } catch (_: Exception) { false }
            }
            nativeTemplateSaved(ok, label)
        }
        if (requestCode == BILD) {
            scanning = false
            val uri = data?.data
            if (resultCode != RESULT_OK || uri == null) { nativeImagePicked(null, ""); return }
            // Höchstens 20 MB lesen; der Name bestimmt nur die Bildart.
            val bytes = try { contentResolver.openInputStream(uri)?.use { s -> s.readBytes().takeIf { it.size <= 20 * 1024 * 1024 } } } catch (_: Exception) { null }
            nativeImagePicked(bytes, uri.lastPathSegment ?: "bild")
        }
    }

    /** Adresse, E-Mail oder Telefonnummer mit der passenden App öffnen. */
    fun openUrl(url: String) = runOnUiThread {
        try {
            // „androidapp://<Paket>“ (KeePass-Schreibweise) startet die App selbst.
            val app = url.trim().takeIf { it.startsWith("androidapp://") }?.substringAfter("://")?.substringBefore('/')
            startActivity((if (app != null) packageManager.getLaunchIntentForPackage(app)!! else Intent(Intent.ACTION_VIEW, Uri.parse(url))).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: Exception) { nativeHinweis("openFailed") }
    }

    /** Volle Helligkeit für den großen QR-Code (nur dieses Fenster, solange er offen ist). */
    /** Bildschirmfoto-Sperre sofort an- oder ausschalten (Einstellung „Bildschirmfotos sperren“). */
    fun setSecure(on: Boolean) = runOnUiThread {
        if (on) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }

    fun setBrightness(full: Boolean) = runOnUiThread {
        val lp = window.attributes
        lp.screenBrightness = if (full) 1f else WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
        window.attributes = lp
    }

    /** Vorbereitetes Bild als Widget anlegen lassen (siehe widget.rs und CodeWidget.kt). */
    fun pinWidget(token: String): Boolean = CodeWidget.anlegen(applicationContext, token)

    /** Widgets nach einer Änderung im Tresor neu zeichnen. */
    fun refreshWidgets() = CodeWidget.alle(applicationContext)

    /** Land des Geräts (für die Reihenfolge der Bankliste). */
    fun country(): String = resources.configuration.locales[0].country ?: ""

    /** Ablaufhinweise: tägliche Prüfung der Fälligkeitsliste planen (siehe Faellig.kt). */
    fun scheduleDue() = runOnUiThread { Faellig.plan(applicationContext) }

    /** Statusleiste oben und Navigationsleiste unten in Pixeln, gepackt als (oben shl 16) or unten. */
    fun insets(): Int {
        val i = window?.decorView?.rootWindowInsets ?: return 0
        if (Build.VERSION.SDK_INT < 30) {
            // ANDROID9: alte Abfrage der Systemleisten (enthält die Kamera-Aussparung oben).
            @Suppress("DEPRECATION")
            return (i.stableInsetTop shl 16) or (i.stableInsetBottom and 0xFFFF)  // stabil: ohne offene Tastatur, sonst bleibt die Liste nach dem Entsperren halb hoch
        }
        val s = i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
        return (s.top shl 16) or (s.bottom and 0xFFFF)
    }
}

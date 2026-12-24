package de.physikalis.cardfold.rs

import android.app.Activity
import android.content.Context
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Hauptpasswort mit einem Keystore-Schlüssel verschlüsselt ablegen, der nur nach Fingerabdruck
 * (BIOMETRIC_STRONG, je Nutzung) entsperrt wird. Neue Fingerabdrücke machen den Schlüssel ungültig.
 */
object Bio {
    private const val ALIAS = "cardfold_hauptpasswort"
    private const val TRANSFORM = "AES/GCM/NoPadding"

    private fun prefs(c: Context) = c.getSharedPreferences("bio", Context.MODE_PRIVATE)
    private fun b64(b: ByteArray) = Base64.encodeToString(b, Base64.NO_WRAP)
    private fun unb64(s: String) = Base64.decode(s, Base64.NO_WRAP)

    fun enrolled(c: Context) = prefs(c).contains("ct")

    /** Gespeichertes Passwort und Schlüssel verwerfen (z. B. nach Änderung des Hauptpassworts). */
    fun clear(c: Context) {
        prefs(c).edit().clear().apply()
        try { KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(ALIAS) } catch (_: Exception) { }
    }

    /**
     * Gilt der Fingerabdruck für den Tresor, den Autofill öffnet (Datei „aktuell“)? Er gehört zu dem Tresor,
     * der in „bio_tresor“ steht; fehlt „aktuell“, nimmt Rust den ersten Tresor nach Namen.
     */
    fun matchesCurrent(c: Context): Boolean {
        if (!enrolled(c)) return false
        val dir = c.filesDir
        val bio = java.io.File(dir, "bio_tresor").takeIf { it.exists() }?.readText()?.trim() ?: return true
        val cur = java.io.File(dir, "aktuell").takeIf { it.exists() }?.readText()?.trim()
            ?: dir.listFiles()?.filter { it.name.endsWith(".kdbx") }?.map { it.name }?.sorted()?.firstOrNull()
        return cur == null || cur == bio
    }

    private fun existingKey(): SecretKey? {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        return ks.getKey(ALIAS, null) as? SecretKey
    }

    private fun newKey(): SecretKey {
        val kg = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        kg.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setUserAuthenticationRequired(true)
                .apply {
                    // ANDROID9: setUserAuthenticationParameters gibt es erst ab Android 11.
                    // Dauer -1 bedeutet auch dort: Fingerabdruck bei jeder Nutzung.
                    if (Build.VERSION.SDK_INT >= 30) setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
                    else @Suppress("DEPRECATION") setUserAuthenticationValidityDurationSeconds(-1)
                }
                .setInvalidatedByBiometricEnrollment(true)
                .build()
        )
        return kg.generateKey()
    }

    fun encrypt(a: Activity, pw: String, done: (Boolean, String) -> Unit) {
        try {
            val c = Cipher.getInstance(TRANSFORM)
            c.init(Cipher.ENCRYPT_MODE, newKey())
            prompt(a, T.t(a, "andKtBioSetupTitle"), c, { cc ->
                val ct = cc.doFinal(pw.toByteArray(Charsets.UTF_8))
                prefs(a).edit().putString("ct", b64(ct)).putString("iv", b64(cc.iv)).apply()
                done(true, T.t(a, "andKtBioSetupDone"))
            }, { done(false, it) })
        } catch (e: Exception) {
            done(false, T.t(a, "andKtError", "error" to (e.message ?: "")))
        }
    }

    fun decrypt(a: Activity, done: (String?, String) -> Unit) {
        val p = prefs(a)
        val ct = p.getString("ct", null)
        val iv = p.getString("iv", null)
        if (ct == null || iv == null) { done(null, T.t(a, "andKtBioNotSetUp")); return }
        try {
            val k = existingKey() ?: run { p.edit().clear().apply(); done(null, T.t(a, "andKtBioKeyMissing")); return }
            val c = Cipher.getInstance(TRANSFORM)
            c.init(Cipher.DECRYPT_MODE, k, GCMParameterSpec(128, unb64(iv)))
            prompt(a, T.t(a, "biometricReason"), c, { cc -> done(String(cc.doFinal(unb64(ct)), Charsets.UTF_8), "") }, { done(null, it) })
        } catch (e: KeyPermanentlyInvalidatedException) {
            p.edit().clear().apply()
            done(null, T.t(a, "andKtBioChanged"))
        } catch (e: Exception) {
            done(null, T.t(a, "andKtError", "error" to (e.message ?: "")))
        }
    }

    private fun prompt(a: Activity, title: String, c: Cipher, ok0: (Cipher) -> Unit, fail0: (String) -> Unit) {
        // ANDROID9: Android 9 meldet „Passwort eingeben“ zusätzlich als Fehler; nur die erste Antwort zählt.
        var answered = false
        val ok: (Cipher) -> Unit = { if (!answered) { answered = true; ok0(it) } }
        val fail: (String) -> Unit = { if (!answered) { answered = true; fail0(it) } }
        val bp = BiometricPrompt.Builder(a)
            .setTitle(title)
            .setDescription(T.t(a, "andKtBioSubtitle"))  // Untertitel ist einzeilig und wurde am Wiko abgeschnitten
            // ANDROID9: vor Android 11 ohne Auswahl; ein CryptoObject verlangt dort ohnehin starke Biometrie.
            .apply { if (Build.VERSION.SDK_INT >= 30) setAllowedAuthenticators(BIOMETRIC_STRONG) }
            .setNegativeButton(T.t(a, "andKtBioUsePassword"), a.mainExecutor) { _, _ -> fail(T.t(a, "andKtCancelled")) }
            .build()
        bp.authenticate(BiometricPrompt.CryptoObject(c), CancellationSignal(), a.mainExecutor,
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(r: BiometricPrompt.AuthenticationResult) {
                    try { ok(r.cryptoObject!!.cipher!!) } catch (e: Exception) { fail(T.t(a, "andKtError", "error" to (e.message ?: ""))) }
                }
                override fun onAuthenticationError(code: Int, msg: CharSequence) { fail(msg.toString()) }
            })
    }

    // ---- Stilles Lauschen im Startfenster (wie der Sperrbildschirm: Finger oder Passwort) ----

    private var listening: CancellationSignal? = null

    /** Lauscht der Sensor gerade? */
    fun isListening() = listening != null

    /**
     * Fingerabdrucksensor ohne Systemfenster scharf schalten. Der FingerprintManager ist seit Android 9
     * als veraltet markiert, funktioniert aber weiter; ohne ihn gibt es false (dann bleibt der Knopf).
     * [hint] meldet Zwischenstände (falscher Finger …), [done] das Ende: Passwort oder null mit Grund.
     */
    @Suppress("DEPRECATION")
    fun listen(a: Activity, hint: (String) -> Unit, done: (String?, String) -> Unit): Boolean {
        stopListening()
        val fm = a.getSystemService(android.hardware.fingerprint.FingerprintManager::class.java) ?: return false
        try { if (!fm.isHardwareDetected || !fm.hasEnrolledFingerprints()) return false } catch (_: SecurityException) { return false }
        val p = prefs(a)
        val ct = p.getString("ct", null) ?: return false
        val iv = p.getString("iv", null) ?: return false
        val c = try {
            val k = existingKey() ?: return false
            Cipher.getInstance(TRANSFORM).apply { init(Cipher.DECRYPT_MODE, k, GCMParameterSpec(128, unb64(iv))) }
        } catch (e: KeyPermanentlyInvalidatedException) {
            p.edit().clear().apply()
            done(null, T.t(a, "andKtBioChanged"))
            return false
        } catch (e: Exception) { return false }
        val sig = CancellationSignal()
        listening = sig
        val mine = { listening === sig }
        fm.authenticate(android.hardware.fingerprint.FingerprintManager.CryptoObject(c), sig, 0,
            object : android.hardware.fingerprint.FingerprintManager.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(r: android.hardware.fingerprint.FingerprintManager.AuthenticationResult) {
                    if (!mine()) return
                    listening = null
                    try { done(String(r.cryptoObject.cipher.doFinal(unb64(ct)), Charsets.UTF_8), "") }
                    catch (e: Exception) { done(null, T.t(a, "andKtError", "error" to (e.message ?: ""))) }
                }
                override fun onAuthenticationFailed() { if (mine()) hint(T.t(a, "andKtBioNotRecognized")) }
                override fun onAuthenticationHelp(code: Int, msg: CharSequence?) { if (mine() && msg != null) hint(msg.toString()) }
                override fun onAuthenticationError(code: Int, msg: CharSequence?) {
                    if (!mine()) return
                    listening = null
                    // 5 = abgebrochen (z. B. App im Hintergrund): kein Fehler, nur nicht mehr bereit.
                    done(null, if (code == 5) "" else (msg?.toString() ?: T.t(a, "andKtBioUnavailable")))
                }
            }, Handler(Looper.getMainLooper()))
        return true
    }

    fun stopListening() {
        val s = listening ?: return
        listening = null
        s.cancel()
    }
}

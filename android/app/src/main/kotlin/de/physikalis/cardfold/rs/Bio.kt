package de.physikalis.cardfold.rs

import android.app.Activity
import android.content.Context
import android.content.SharedPreferences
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
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Hauptpasswort mit einem Keystore-Schlüssel verschlüsselt ablegen, der nur nach Fingerabdruck
 * (BIOMETRIC_STRONG, je Nutzung) entsperrt wird. Neue Fingerabdrücke machen den Schlüssel ungültig.
 * Jeder Tresor (Dateiname) hat seinen eigenen Platz mit eigenem Schlüssel; keiner berührt den eines anderen.
 */
object Bio {
    private const val ALIAS = "cardfold_hauptpasswort"
    private const val TRANSFORM = "AES/GCM/NoPadding"

    private class Platz(val ct: ByteArray, val iv: ByteArray, val alias: String)

    /** Ablage der Plätze; den einen Platz früherer Fassungen dabei seinem Tresor zuordnen (sein Schlüssel bleibt gültig). */
    @Synchronized
    private fun prefs(c: Context): SharedPreferences {
        val p = c.getSharedPreferences("bio", Context.MODE_PRIVATE)
        val ct = p.getString("ct", null) ?: return p
        fun lies(n: String) = File(c.filesDir, n).takeIf { it.exists() }?.readText()?.trim()?.takeIf { it.isNotEmpty() }
        val tresor = lies("bio_tresor") ?: lies("aktuell") ?: c.filesDir.list()?.filter { it.endsWith(".kdbx") }?.minOrNull() ?: return p
        p.edit().putString("ct:$tresor", ct).putString("iv:$tresor", p.getString("iv", null)).putString("alias:$tresor", ALIAS)
            .remove("ct").remove("iv").commit()
        return p
    }

    private fun platz(c: Context, tresor: String): Platz? {
        val p = prefs(c)
        val ct = p.getString("ct:$tresor", null) ?: return null
        val iv = p.getString("iv:$tresor", null) ?: return null
        return Platz(unb64(ct), unb64(iv), p.getString("alias:$tresor", ALIAS)!!)
    }

    private fun b64(b: ByteArray) = Base64.encodeToString(b, Base64.NO_WRAP)
    private fun unb64(s: String) = Base64.decode(s, Base64.NO_WRAP)

    fun enrolled(c: Context, tresor: String) = platz(c, tresor) != null

    /** Gespeichertes Passwort und Schlüssel dieses Tresors verwerfen (z. B. nach Änderung des Hauptpassworts). */
    fun clear(c: Context, tresor: String) {
        val alias = platz(c, tresor)?.alias
        prefs(c).edit().remove("ct:$tresor").remove("iv:$tresor").remove("alias:$tresor").commit()
        alias?.let { deleteKey(it) }
    }

    private fun keystore() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    private fun deleteKey(alias: String) { try { keystore().deleteEntry(alias) } catch (_: Exception) { } }

    /** Schlüssel, zu denen kein Platz gehört (Einrichten abgebrochen, App beendet). */
    private fun tidyKeys(c: Context) {
        val used = prefs(c).all.filterKeys { it.startsWith("alias:") }.values.toSet()
        try { keystore().aliases().toList().filter { it.startsWith(ALIAS) && it !in used }.forEach { deleteKey(it) } } catch (_: Exception) { }
    }

    private fun existingKey(alias: String): SecretKey? = keystore().getKey(alias, null) as? SecretKey

    private fun newKey(alias: String): SecretKey {
        val kg = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        kg.init(
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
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

    /** Platz einrichten: eigener neuer Schlüssel; ein bisheriger Platz des Tresors gilt, bis der neue steht. */
    fun encrypt(a: Activity, tresor: String, pw: String, done: (Boolean, String) -> Unit) {
        tidyKeys(a)
        val alias = "${ALIAS}_${System.currentTimeMillis()}"
        val fail = { msg: String -> deleteKey(alias); done(false, msg) }
        try {
            val c = Cipher.getInstance(TRANSFORM)
            c.init(Cipher.ENCRYPT_MODE, newKey(alias))
            prompt(a, T.t(a, "andKtBioSetupTitle"), tresor, c, { cc -> cc.doFinal(pw.toByteArray(Charsets.UTF_8)) to cc.iv }, { (ct, iv) ->
                val alt = platz(a, tresor)?.alias
                prefs(a).edit().putString("ct:$tresor", b64(ct)).putString("iv:$tresor", b64(iv)).putString("alias:$tresor", alias).commit()
                alt?.let { deleteKey(it) }
                done(true, T.t(a, "andKtBioSetupDone"))
            }, fail)
        } catch (e: Exception) {
            fail(T.t(a, "andKtError", "error" to (e.message ?: "")))
        }
    }

    fun decrypt(a: Activity, tresor: String, done: (String?, String) -> Unit) {
        val p = platz(a, tresor) ?: run { done(null, T.t(a, "andKtBioNotSetUp")); return }
        try {
            val k = existingKey(p.alias) ?: run { clear(a, tresor); done(null, T.t(a, "andKtBioKeyMissing")); return }
            val c = Cipher.getInstance(TRANSFORM)
            c.init(Cipher.DECRYPT_MODE, k, GCMParameterSpec(128, p.iv))
            prompt(a, T.t(a, "biometricReason"), tresor, c, { cc -> String(cc.doFinal(p.ct), Charsets.UTF_8) }, { done(it, "") }, { done(null, it) })
        } catch (e: KeyPermanentlyInvalidatedException) {
            clear(a, tresor)
            done(null, T.t(a, "andKtBioChanged"))
        } catch (e: Exception) {
            done(null, T.t(a, "andKtError", "error" to (e.message ?: "")))
        }
    }

    /** [work] rechnet mit dem freigegebenen Schlüssel; auch sein Fehler erreicht [fail0]. */
    private fun <R> prompt(a: Activity, title: String, tresor: String, c: Cipher, work: (Cipher) -> R, ok: (R) -> Unit, fail0: (String) -> Unit) {
        // ANDROID9: Android 9 meldet „Passwort eingeben“ zusätzlich als Fehler; nur die erste Antwort zählt.
        var answered = false
        val fail: (String) -> Unit = { if (!answered) { answered = true; fail0(it) } }
        val bp = BiometricPrompt.Builder(a)
            .setTitle(title)
            .setSubtitle(tresor.removeSuffix(".kdbx"))
            .setDescription(T.t(a, "andKtBioSubtitle"))  // Untertitel ist einzeilig und wurde am Wiko abgeschnitten
            // ANDROID9: vor Android 11 ohne Auswahl; ein CryptoObject verlangt dort ohnehin starke Biometrie.
            .apply { if (Build.VERSION.SDK_INT >= 30) setAllowedAuthenticators(BIOMETRIC_STRONG) }
            .setNegativeButton(T.t(a, "andKtBioUsePassword"), a.mainExecutor) { _, _ -> fail(T.t(a, "andKtCancelled")) }
            .build()
        bp.authenticate(BiometricPrompt.CryptoObject(c), CancellationSignal(), a.mainExecutor,
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(r: BiometricPrompt.AuthenticationResult) {
                    if (answered) return
                    val x = try { work(r.cryptoObject!!.cipher!!) } catch (e: Exception) { fail(T.t(a, "andKtError", "error" to (e.message ?: ""))); return }
                    answered = true
                    ok(x)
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
    fun listen(a: Activity, tresor: String, hint: (String) -> Unit, done: (String?, String) -> Unit): Boolean {
        stopListening()
        val fm = a.getSystemService(android.hardware.fingerprint.FingerprintManager::class.java) ?: return false
        try { if (!fm.isHardwareDetected || !fm.hasEnrolledFingerprints()) return false } catch (_: SecurityException) { return false }
        val p = platz(a, tresor) ?: return false
        val c = try {
            val k = existingKey(p.alias) ?: return false
            Cipher.getInstance(TRANSFORM).apply { init(Cipher.DECRYPT_MODE, k, GCMParameterSpec(128, p.iv)) }
        } catch (e: KeyPermanentlyInvalidatedException) {
            clear(a, tresor)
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
                    val pw = try { String(r.cryptoObject.cipher.doFinal(p.ct), Charsets.UTF_8) }
                        catch (e: Exception) { done(null, T.t(a, "andKtError", "error" to (e.message ?: ""))); return }
                    done(pw, "")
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

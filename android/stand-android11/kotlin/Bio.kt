package de.physikalis.cardfold.rs

import android.app.Activity
import android.content.Context
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal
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
                .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
                .setInvalidatedByBiometricEnrollment(true)
                .build()
        )
        return kg.generateKey()
    }

    fun encrypt(a: Activity, pw: String, done: (Boolean, String) -> Unit) {
        try {
            val c = Cipher.getInstance(TRANSFORM)
            c.init(Cipher.ENCRYPT_MODE, newKey())
            prompt(a, "Fingerabdruck einrichten", c, { cc ->
                val ct = cc.doFinal(pw.toByteArray(Charsets.UTF_8))
                prefs(a).edit().putString("ct", b64(ct)).putString("iv", b64(cc.iv)).apply()
                done(true, "Fingerabdruck eingerichtet")
            }, { done(false, it) })
        } catch (e: Exception) {
            done(false, "Fehler: ${e.message}")
        }
    }

    fun decrypt(a: Activity, done: (String?, String) -> Unit) {
        val p = prefs(a)
        val ct = p.getString("ct", null)
        val iv = p.getString("iv", null)
        if (ct == null || iv == null) { done(null, "Fingerabdruck ist nicht eingerichtet"); return }
        try {
            val k = existingKey() ?: run { p.edit().clear().apply(); done(null, "Schlüssel fehlt – bitte neu einrichten"); return }
            val c = Cipher.getInstance(TRANSFORM)
            c.init(Cipher.DECRYPT_MODE, k, GCMParameterSpec(128, unb64(iv)))
            prompt(a, "Cardfold entsperren", c, { cc -> done(String(cc.doFinal(unb64(ct)), Charsets.UTF_8), "") }, { done(null, it) })
        } catch (e: KeyPermanentlyInvalidatedException) {
            p.edit().clear().apply()
            done(null, "Fingerabdrücke wurden geändert – bitte mit Passwort entsperren und neu einrichten")
        } catch (e: Exception) {
            done(null, "Fehler: ${e.message}")
        }
    }

    private fun prompt(a: Activity, title: String, c: Cipher, ok: (Cipher) -> Unit, fail: (String) -> Unit) {
        val bp = BiometricPrompt.Builder(a)
            .setTitle(title)
            .setSubtitle("Hauptpasswort mit Fingerabdruck freigeben")
            .setAllowedAuthenticators(BIOMETRIC_STRONG)
            .setNegativeButton("Abbrechen", a.mainExecutor) { _, _ -> fail("Abgebrochen") }
            .build()
        bp.authenticate(BiometricPrompt.CryptoObject(c), CancellationSignal(), a.mainExecutor,
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(r: BiometricPrompt.AuthenticationResult) {
                    try { ok(r.cryptoObject!!.cipher!!) } catch (e: Exception) { fail("Fehler: ${e.message}") }
                }
                override fun onAuthenticationError(code: Int, msg: CharSequence) { fail(msg.toString()) }
            })
    }
}

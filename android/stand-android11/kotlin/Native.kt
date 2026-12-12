package de.physikalis.cardfold.rs

/** Rust-Kern ohne Oberfläche (für den Autofill-Dienst). */
object Native {
    init { System.loadLibrary("cardfold") }

    /** JSON-Liste [{"title","user","pass","match"}] oder {"error": …}. */
    /** QR-Code aus einem Graustufenbild (Y-Ebene) lesen; null, wenn keiner erkannt wurde. */
    @JvmStatic external fun decodeQr(y: ByteArray, width: Int, height: Int, stride: Int): String?

    @JvmStatic external fun findLogins(dir: String, pw: String, pkg: String, domain: String): String
}

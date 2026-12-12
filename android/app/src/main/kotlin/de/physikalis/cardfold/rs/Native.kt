package de.physikalis.cardfold.rs

/** Rust-Kern ohne Oberfläche (für den Autofill-Dienst). Alle Funktionen öffnen den Tresor „aktuell“ in [dir]. */
object Native {
    init { System.loadLibrary("cardfold") }

    /** QR-Code aus einem Graustufenbild (Y-Ebene) lesen; null, wenn keiner erkannt wurde. */
    @JvmStatic external fun decodeQr(y: ByteArray, width: Int, height: Int, stride: Int): String?

    /** JSON-Liste [{"title","user","pass","match"}] oder {"error": …}. */
    @JvmStatic external fun findLogins(dir: String, pw: String, pkg: String, domain: String): String

    /** JSON-Liste [{"title","number","holder","expiry","month","year","cvv","network"}] oder {"error": …}. */
    @JvmStatic external fun findCards(dir: String, pw: String): String

    /** {"status":"new"} | {"status":"exists","uuid","title","user"} | {"error": …}. */
    @JvmStatic external fun saveCheck(dir: String, pw: String, url: String, user: String): String

    /** [json]: {"action":"new"|"update","uuid","title","user","pass","url"} → {"ok":true,"title"} | {"error": …}. */
    @JvmStatic external fun saveCommit(dir: String, pw: String, json: String): String
}

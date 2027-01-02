package de.physikalis.cardfold.rs

/** Rust-Kern ohne Oberfläche (für den Autofill-Dienst). Alle Funktionen öffnen den Tresor zum Ausfüllen in [dir]. */
object Native {
    init { System.loadLibrary("cardfold") }

    /** QR-Code aus einem Graustufenbild (Y-Ebene) lesen; null, wenn keiner erkannt wurde. */
    @JvmStatic external fun decodeQr(y: ByteArray, width: Int, height: Int, stride: Int): String?

    /** QR- oder Strichcode (EAN-13, EAN-8, UPC-A, Code 128, Code 39) aus einem Graustufenbild: „Art\nInhalt“ oder null. */
    @JvmStatic external fun decodeCode(y: ByteArray, width: Int, height: Int, stride: Int): String?

    /** MRZ-Kamerafolge neu beginnen. */
    @JvmStatic external fun resetMrz()

    /** MRZ aus einem Graustufenbild (Y-Ebene): Zeilen durch „\n“ getrennt, erst wenn mehrere Bilder übereinstimmen und alle Prüfziffern stimmen; sonst null. */
    @JvmStatic external fun readMrz(y: ByteArray, width: Int, height: Int, stride: Int): String?

    /** Reisepass-Chip lesen (BAC, Secure Messaging, DG1, DG2) über [tag].transceive; [access] = „Nummer|JJMMTT|JJMMTT“. Antwort JSON. */
    @JvmStatic external fun readChip(tag: android.nfc.tech.IsoDep, access: String): String

    /** JSON-Liste [{"uuid","title","user","pass","match"}] oder {"error": …}. */
    @JvmStatic external fun findLogins(dir: String, pw: String, pkg: String, domain: String): String

    /** JSON-Liste [{"title","number","holder","expiry","month","year","cvv","network"}] oder {"error": …}. */
    @JvmStatic external fun findCards(dir: String, pw: String): String

    /** {"status":"new"} | {"status":"exists","uuid","title","user","same"} | {"status":"address","uuid","title"} | {"error": …}; same = genau so schon gespeichert, address = nur ohne diese Adresse. */
    @JvmStatic external fun saveCheck(dir: String, pw: String, url: String, user: String, pass: String): String

    /** [json]: {"action":"new"|"update"|"address","uuid","title","user","pass","url"} → {"ok":true,"title"} | {"error": …}. */
    @JvmStatic external fun saveCommit(dir: String, pw: String, json: String): String

    /** Einträge für die Cardfold-Tastatur als JSON-Liste, nur Titel und Zusatz, zur App [pkg] passende zuerst; oder {"error"}. */
    @JvmStatic external fun keyboardEntries(dir: String, pw: String, pkg: String): String

    /** Felder des Eintrags [i] aus [keyboardEntries] als JSON, leer wenn es ihn nicht gibt (-1 = keiner). Vergisst danach die ganze Liste. */
    @JvmStatic external fun keyboardPick(i: Int): String

    /** Dateiname des Tresors zum Ausfüllen; null = kein Tresor auf dem Gerät. */
    @JvmStatic external fun ausfuellTresor(dir: String): String?

    /** Adresse seines gewählten Speicherorts; null = nur auf dem Gerät. Ablauf siehe [Ort]. */
    @JvmStatic external fun ortUri(dir: String): String?

    /** Dort gelesene Fassung: Ist nur sie neuer, ersetzt sie die Arbeitskopie. */
    @JvmStatic external fun ortGeholt(dir: String, fern: ByteArray)

    /** Nach dem Speichern: was dorthin geschrieben werden soll; null = nichts (Grund in [ortFehler]). [fern] = Fassung dort, null = nicht erreichbar. */
    @JvmStatic external fun ortHochladen(dir: String, fern: ByteArray?): ByteArray?

    @JvmStatic external fun ortGeschrieben(dir: String, b: ByteArray, ok: Boolean)

    /** Offener Fehler des Speicherorts; leer = in Ordnung. */
    @JvmStatic external fun ortFehler(dir: String): String?

    /** Übersetzter Text zu [key] in der Sprache der App; [args] = JSON-Objekt mit Platzhalterwerten oder "". Siehe [T]. */
    @JvmStatic external fun tr(dir: String, key: String, args: String): String
}

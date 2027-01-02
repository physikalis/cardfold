//! Klick auf die offene Karte: Welcher Wert steht dort? Gemeinsam für PC, Android, iOS und Reader.
//! Dazu die eine Regel, wie Nummern Cardfold verlassen: ohne die Lücken, die nur zur Anzeige gehören.
#![allow(dead_code)]

/// Ein Wert des Eintrags, der auf der Karte stehen kann.
#[derive(Clone, Debug)]
pub struct Feld { pub key: String, pub label: String, pub wert: String, pub geheim: bool }

/// Ein Text in der Nähe des Klicks: Kennung im Kartenbild, Inhalt, Abstand.
pub type Kasten = (String, String, f64);

/// Kennung eines Textes im Kartenbild, der das Eintragsfeld `key` zeigt (`n` macht sie eindeutig).
pub fn kennung(n: usize, key: &str) -> String { format!("feld-{n}-{}", key.replace(' ', "_")) }

/// Eintragsfeld aus der Kennung; davor darf ein Vorsatz stehen (der Reader nummeriert seine Bilder).
fn aus_kennung(id: &str) -> Option<String> {
    let (_, k) = id[id.find("feld-")? + 5..].split_once('-')?;
    Some(k.replace('_', " "))
}

fn luecke(c: char) -> bool { c.is_whitespace() || matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}') }
fn strich(c: char) -> bool { matches!(c, '-' | '\u{2010}'..='\u{2015}' | '\u{2212}') }

/// Wert zum Kopieren, Eintippen und Ausfüllen. Die Vierergruppen einer Kartennummer oder IBAN sind Darstellung und
/// gehören nicht zum Wert; entfernt werden auch geschützte und unsichtbare Leerzeichen sowie Bindestriche.
/// Andere Nummern (Konto, Mitglied, Ausweis) verlieren Lücken nur, wenn sonst nichts als Ziffern und Buchstaben dasteht.
/// Alles Übrige, vor allem Passwörter, bleibt Zeichen für Zeichen gleich.
pub fn reiner_wert(kind: &str, key: &str, roh: &str) -> String {
    if roh.contains('{') { return roh.to_string(); }   // KeePass-Verweis, noch nicht aufgelöst
    if matches!(kind, "pan" | "iban" | "bic") || matches!(key, "Card Number" | "IBAN" | "BIC" | "CVV") {
        return roh.chars().filter(|c| !luecke(*c) && !strich(*c)).collect();
    }
    if kind == "number" || (matches!(kind, "" | "text" | "secret") && (key.ends_with(" Number") || key == "Account Number Same Bank")) {
        let z: String = roh.chars().filter(|c| !luecke(*c)).collect();
        if z.chars().all(char::is_alphanumeric) && z.chars().any(|c| c.is_ascii_digit()) { return z; }
    }
    roh.to_string()
}

/// Kann ein Klick auf die Karte dieses Feld kopieren? Auswahlwerte stehen als Kürzel im Tresor und sind keine Daten zum Einfügen.
pub fn anklickbar(kind: &str, key: &str) -> bool {
    !matches!(kind, "select" | "select_free" | "boolean" | "multiline" | "url" | "link") && !matches!(key, "Notes" | "URL" | "Linked Account")
}

fn flach(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

/// Ziffernfolgen, in denen ein Datum gedruckt sein kann (Ausweise schreiben es je nach Land anders).
fn datumsformen(w: &str) -> Vec<String> {
    let t: Vec<&str> = w.trim().split(['.', '-', '/', ' ']).filter(|x| !x.is_empty()).collect();
    if t.iter().any(|x| !x.bytes().all(|b| b.is_ascii_digit())) { return vec![]; }
    let (d, m, j) = match t[..] {
        [j, m, d] if j.len() == 4 => (d, m, j),
        [d, m, j] if j.len() == 4 => (d, m, j),
        _ => return vec![],
    };
    let (d, m, k) = (format!("{d:0>2}"), format!("{m:0>2}"), &j[2..]);
    vec![format!("{d}{m}{j}"), format!("{d}{m}{k}"), format!("{j}{m}{d}"), format!("{k}{m}{d}"), format!("{m}{d}{j}"), format!("{m}{j}"), format!("{m}{k}")]
}

/// Wie gut passt der gedruckte Text zum Feld? 0 = gar nicht.
fn guete(text: &str, f: &Feld) -> usize {
    let (t, w) = (flach(text), flach(&f.wert));
    if t.is_empty() || w.is_empty() || (f.geheim && (f.key.contains("PIN") || f.key.contains("PUK"))) { return 0; }
    if t == w { return 4000; }
    if f.geheim { return 0; }
    if t.bytes().all(|b| b.is_ascii_digit()) && datumsformen(&f.wert).contains(&t) { return 3000; }
    // Gekürzt gedruckt bzw. eine Zeile von mehreren (lange Namen, MRZ)
    if t.chars().count() >= 4 && w.contains(&t) { return 2000; }
    if w.chars().count() >= 4 && t.contains(&w) { return 1000 + w.len().min(900); }
    0
}

/// Welches Feld liegt unter dem Klick? `nur_gekennzeichnet`: Bankkarten nennen ihre Felder im Bild selbst; Bankname und
/// Logo sind dort freie Fläche. Sonst entscheidet der Inhalt des Textes.
pub fn finden<'a>(mut naehe: Vec<Kasten>, felder: &'a [Feld], nur_gekennzeichnet: bool) -> Option<&'a Feld> {
    naehe.sort_by(|a, b| a.2.total_cmp(&b.2));
    naehe.iter().find_map(|(id, text, _)| match aus_kennung(id) {
        Some(k) => felder.iter().find(|f| f.key == k && !f.wert.trim().is_empty()),
        None if nur_gekennzeichnet => None,
        None => felder.iter().map(|f| (guete(text, f), f)).filter(|(g, _)| *g > 0).reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|(_, f)| f),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(key: &str, wert: &str, geheim: bool) -> Feld { Feld { key: key.into(), label: key.into(), wert: wert.into(), geheim } }

    #[test]
    fn nummern_ohne_anzeigeluecken() {
        for roh in ["4111 1111 1111 1111", "4111\u{a0}1111\u{a0}1111\u{a0}1111", "4111\u{202f}1111\u{2009}1111\u{200b}1111", "4111-1111-1111-1111", " 4111111111111111\n"] {
            assert_eq!(reiner_wert("pan", "Card Number", roh), "4111111111111111", "{roh:?}");
            assert_eq!(reiner_wert("text", "Card Number", roh), "4111111111111111", "auch als Textfeld");
            assert_eq!(reiner_wert("pan", "Zweitkarte", roh), "4111111111111111", "eigenes Kartenfeld");
        }
        assert_eq!(reiner_wert("iban", "IBAN", "DE89 3704 0044 0532 0130 00"), "DE89370400440532013000");
        assert_eq!(reiner_wert("secret", "CVV", " 123 "), "123");
        assert_eq!(reiner_wert("text", "Member Number", "992 0012 3456"), "99200123456");
        assert_eq!(reiner_wert("text", "Passport Number", "C01X 0006 H"), "C01X0006H");
        // Was keine reine Nummer ist, bleibt wie eingegeben; Passwörter ohnehin.
        assert_eq!(reiner_wert("text", "Policy Number", "12/34 5"), "12/34 5");
        assert_eq!(reiner_wert("password", "Password", " a b-c "), " a b-c ");
        assert_eq!(reiner_wert("text", "Cardholder", "ERIKA MUSTER"), "ERIKA MUSTER");
    }

    #[test]
    fn klick_findet_das_feld() {
        let v = [f("Card Number", "4111111111111111", true), f("CVV", "123", true), f("PIN", "1111", true), f("Cardholder", "Erika Musterfrau", false),
                 f("Date Of Birth", "12.08.1984", false), f("MRZ", "P<D<<MUSTERFRAU<<ERIKA<<\nC01X00T478D<<6408125F", false)];
        let k = |id: &str, t: &str, d: f64| (id.to_string(), t.to_string(), d);
        let key = |n: Vec<Kasten>, nur: bool| finden(n, &v, nur).map(|f| f.key.as_str());
        assert_eq!(key(vec![k(&kennung(7, "Card Number"), "•••• 1111", 0.0)], true), Some("Card Number"));
        assert_eq!(key(vec![k("c3_feld-7-Card_Number", "4111", 0.0)], true), Some("Card Number"), "Vorsatz des Readers");
        assert_eq!(key(vec![k("", "Musterbank", 0.0)], true), None, "Bankname dreht");
        assert_eq!(key(vec![k(&kennung(1, "Expiry"), "GÜLTIG BIS", 0.0)], true), None, "leeres Feld dreht");
        assert_eq!(key(vec![k("", "MUSTERFRAU", 1.0), k("", "1111", 0.0)], false), Some("Cardholder"), "die PIN steht nie auf einer Karte");
        assert_eq!(key(vec![k("", "120884", 0.0)], false), Some("Date Of Birth"));
        assert_eq!(key(vec![k("", "C01X00T478D<<6408125F", 0.0)], false), Some("MRZ"));
        assert_eq!(key(vec![k("", "••••••", 0.0)], false), None);
        assert_eq!(key(vec![], false), None);
    }
}

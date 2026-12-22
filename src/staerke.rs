//! Stärke eines Passworts schätzen, komplett offline (eigene Heuristik nach dem Vorbild von zxcvbn).
//!
//! Gezählt wird, wie viele Versuche ein Angreifer mit Wörterbuch und Mustern ungefähr braucht
//! (als Bit, log₂ der Versuche): Das Passwort wird in Teile zerlegt – häufige Passwörter und Wörter
//! (auch rückwärts und in Leetspeak), Folgen wie „abc“ oder „4321“, Tastaturreihen, Wiederholungen,
//! Jahreszahlen und Daten – und für den Rest wird reines Durchprobieren angenommen. Gewählt wird die
//! billigste Zerlegung. Das Passwort selbst wird nirgends gespeichert oder protokolliert.

/// Häufige Passwörter (Rangfolge grob nach Häufigkeit; DE, EN, ES).
const PASSWOERTER: &[&str] = &[
    "123456", "password", "123456789", "12345678", "12345", "qwerty", "123123", "111111", "1234567", "1234567890",
    "000000", "abc123", "password1", "passwort", "hallo", "hallo123", "passwort1", "qwertz", "iloveyou", "admin",
    "welcome", "monkey", "dragon", "letmein", "football", "fussball", "master", "sunshine", "princess", "shadow",
    "superman", "batman", "trustno1", "starwars", "whatever", "qazwsx", "asdfgh", "asdf", "zxcvbn", "654321",
    "666666", "121212", "112233", "7777777", "987654321", "michael", "jennifer", "jordan", "hunter", "secret",
    "geheim", "schatz", "ficken", "baseball", "soccer", "contraseña", "contrasena", "clave", "teamo", "tequiero",
    "123abc", "qwerty123", "1q2w3e4r", "1q2w3e", "zaq12wsx", "q1w2e3r4", "passw0rd", "p@ssw0rd", "test", "test123",
    "login", "root", "toor", "changeme", "default", "guest", "user", "access", "computer", "internet",
];

/// Häufige Wörter und Namen, die gern in Passwörtern stecken (Rang = Position).
const WOERTER: &[&str] = &[
    // Deutsch
    "sommer", "winter", "fruehling", "frühling", "herbst", "liebe", "schatz", "sonne", "mond", "stern", "blume", "katze",
    "hund", "maus", "baer", "bär", "tiger", "loewe", "löwe", "engel", "teufel", "himmel", "hoelle", "hölle", "freiheit",
    "familie", "mama", "papa", "oma", "opa", "kinder", "schule", "arbeit", "urlaub", "berlin", "hamburg", "muenchen",
    "münchen", "koeln", "köln", "frankfurt", "dresden", "leipzig", "bayern", "borussia", "schalke", "werder", "eintracht",
    "januar", "februar", "maerz", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober", "november",
    "dezember", "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag", "zuhause", "haus",
    "auto", "computer", "zugang", "kennwort", "sicher", "sicherheit", "geheimnis", "willkommen", "anfang", "start",
    "deutschland", "germany", "kuchen", "schokolade", "musik", "gitarre", "fussball", "handball", "tennis",
    // Englisch
    "love", "summer", "spring", "autumn", "flower", "angel", "devil", "heaven", "freedom", "family", "mother", "father",
    "baby", "honey", "sweet", "happy", "lucky", "magic", "money", "power", "dragon", "monkey", "master", "secret",
    "football", "soccer", "hockey", "basketball", "baseball", "golf", "music", "guitar", "pepper", "cheese", "chocolate",
    "coffee", "orange", "apple", "banana", "cherry", "purple", "yellow", "silver", "golden", "diamond", "dolphin",
    "january", "february", "march", "june", "july", "october", "december", "monday", "friday", "sunday",
    "london", "paris", "madrid", "lima", "peru", "spain", "america", "welcome", "hello", "friend", "forever", "starwars",
    // Spanisch
    "amor", "verano", "invierno", "primavera", "otono", "otoño", "corazon", "corazón", "princesa", "mariposa", "estrella",
    "familia", "madre", "padre", "hijo", "hija", "casa", "perro", "gato", "futbol", "fútbol", "alianza", "universitario",
    "cristal", "realmadrid", "barcelona", "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto",
    "septiembre", "octubre", "noviembre", "diciembre", "lunes", "martes", "domingo", "dios", "jesus", "maria", "hola",
    "bienvenido", "secreto",
    // Vornamen
    "anna", "maria", "laura", "julia", "lena", "lisa", "sarah", "sara", "lara", "emma", "mia", "hannah", "sophie", "lukas",
    "leon", "paul", "jonas", "felix", "max", "moritz", "thomas", "michael", "andreas", "stefan", "peter", "klaus",
    "wolfgang", "juergen", "jürgen", "frank", "martin", "markus", "christian", "daniel", "alexander", "sebastian",
    "erika", "sabine", "petra", "andrea", "claudia", "susanne", "monika", "nicole", "jessica", "jennifer", "ashley",
    "jose", "juan", "luis", "carlos", "jorge", "miguel", "pedro", "diego", "rosa", "carmen", "lucia", "valeria",
    "camila", "sofia", "daniela", "gabriela", "fernando", "ricardo", "eduardo", "alejandro", "david", "john", "james",
    "robert", "william", "charlie", "oliver", "jack", "harry", "george", "emily", "olivia", "mustermann", "musterfrau",
];

/// Tastaturreihen (QWERTZ, QWERTY, AZERTY, Ziffern).
const REIHEN: &[&str] = &["1234567890", "qwertzuiopü", "asdfghjklöä", "yxcvbnm", "qwertyuiop", "asdfghjkl", "zxcvbnm", "azertyuiop", "qsdfghjklm", "wxcvbn"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Staerke {
    /// Geschätzte Versuche als Bit (log₂).
    pub bits: f64,
    /// 0 sehr schwach, 1 schwach, 2 mittel, 3 stark, 4 sehr stark.
    pub stufe: u8,
}

impl Staerke {
    /// Für die Sicherheitsübersicht: schwach heißt unter 40 Bit (Stufe 0 oder 1).
    pub fn schwach(&self) -> bool { self.stufe <= 1 }
}

/// Stufe aus den Bit: < 20 sehr schwach, < 40 schwach, < 60 mittel, < 80 stark, sonst sehr stark.
pub fn stufe(bits: f64) -> u8 {
    if bits < 20.0 { 0 } else if bits < 40.0 { 1 } else if bits < 60.0 { 2 } else if bits < 80.0 { 3 } else { 4 }
}

/// Zeichenvorrat beim Durchprobieren (aus den vorkommenden Zeichenarten).
fn vorrat(z: &[char]) -> f64 {
    let mut n = 0.0;
    if z.iter().any(|c| c.is_ascii_lowercase()) { n += 26.0; }
    if z.iter().any(|c| c.is_ascii_uppercase()) { n += 26.0; }
    if z.iter().any(|c| c.is_ascii_digit()) { n += 10.0; }
    if z.iter().any(|c| c.is_ascii() && !c.is_ascii_alphanumeric()) { n += 33.0; }
    if z.iter().any(|c| !c.is_ascii()) { n += 60.0; }
    f64::max(n, 10.0)
}

fn leet(c: char, eins: char) -> char {
    match c {
        '4' | '@' => 'a', '3' | '€' => 'e', '1' => eins, '!' | '|' => 'i', '0' => 'o', '$' | '5' => 's', '7' | '+' => 't', '8' => 'b', '9' => 'g',
        _ => c,
    }
}

fn binom(n: u32, k: u32) -> f64 {
    let mut r = 1.0;
    for i in 0..k { r = r * (n - i) as f64 / (i + 1) as f64; }
    r
}

/// Zusatz-Bit für Groß-/Kleinschreibung eines Wortteils (wie zxcvbn).
fn gross_klein(teil: &[char]) -> f64 {
    let gross = teil.iter().filter(|c| c.is_uppercase()).count() as u32;
    let klein = teil.iter().filter(|c| c.is_lowercase()).count() as u32;
    if gross == 0 { return 0.0; }
    if klein == 0 || (gross == 1 && teil[0].is_uppercase()) || (gross == 1 && teil[teil.len() - 1].is_uppercase()) { return 1.0; }
    let mut s = 0.0;
    for i in 1..=gross.min(klein) { s += binom(gross + klein, i); }
    s.max(2.0).log2()
}

/// Rang je Wort (erste Nennung gilt), einmal aufgebaut.
fn rangliste(liste: &'static [&'static str], zelle: &'static std::sync::OnceLock<std::collections::HashMap<&'static str, usize>>) -> &'static std::collections::HashMap<&'static str, usize> {
    zelle.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        for (i, w) in liste.iter().enumerate() { m.entry(*w).or_insert(i); }
        m
    })
}

static PW_RANG: std::sync::OnceLock<std::collections::HashMap<&'static str, usize>> = std::sync::OnceLock::new();
static WORT_RANG: std::sync::OnceLock<std::collections::HashMap<&'static str, usize>> = std::sync::OnceLock::new();

/// Kosten (Bit) für einen Wörterbuchtreffer an der Stelle `i..j`, falls es einer ist.
/// `eigene` = Wörter aus dem Eintrag selbst (Titel, Benutzername, Website), klein geschrieben.
fn wort_kosten(z: &[char], i: usize, j: usize, eigene: &[String]) -> Option<f64> {
    let teil = &z[i..j];
    let klein: String = teil.iter().flat_map(|c| c.to_lowercase()).collect();
    let mut best: Option<f64> = None;
    let mut nimm = |rang: usize, extra: f64| {
        let k = ((rang + 1) as f64).log2() + extra;
        best = Some(best.map_or(k, |b: f64| b.min(k)));
    };
    let gk = gross_klein(teil);
    let rueck: String = klein.chars().rev().collect();
    let leet_formen: Vec<(String, f64)> = ['i', 'l'].iter().filter_map(|eins| {
        let l: String = klein.chars().map(|c| leet(c, *eins)).collect();
        (l != klein).then(|| { let n = teil.iter().filter(|c| leet(**c, *eins) != **c).count() as f64; (l, n) })
    }).collect();
    for (karte, grund) in [(rangliste(PASSWOERTER, &PW_RANG), 0.0), (rangliste(WOERTER, &WORT_RANG), 2.0)] {
        if let Some(r) = karte.get(klein.as_str()) { nimm(*r, grund + gk); }
        if let Some(r) = karte.get(rueck.as_str()) { nimm(*r, grund + gk + 1.0); }
        for (l, n) in &leet_formen { if let Some(r) = karte.get(l.as_str()) { nimm(*r, grund + gk + 1.0 + n); } }
    }
    // Eigene Wörter des Eintrags kennt ein gezielter Angreifer zuerst.
    for (r, w) in eigene.iter().enumerate() {
        if *w == klein { nimm(r, gk); }
        if *w == rueck { nimm(r, gk + 1.0); }
        for (l, n) in &leet_formen { if l == w { nimm(r, gk + 1.0 + n); } }
    }
    best
}

/// Folge mit gleichem Abstand (abc, 9876, aceg) an `i..j`.
fn folge_kosten(z: &[char], i: usize, j: usize) -> Option<f64> {
    if j - i < 3 { return None; }
    let d = z[i + 1] as i64 - z[i] as i64;
    if d == 0 || d.abs() > 2 { return None; }
    if !(i + 1..j).all(|k| z[k] as i64 - z[k - 1] as i64 == d) { return None; }
    let start = z[i].to_ascii_lowercase();
    let basis = if matches!(start, 'a' | 'z' | '0' | '1' | '9') { 2.0 } else if start.is_ascii_digit() { 3.3 } else { 4.7 };
    Some(basis + ((j - i) as f64).log2() + if d < 0 { 1.0 } else { 0.0 })
}

/// Stück einer Tastaturreihe (mindestens 4 Zeichen, auch rückwärts).
fn reihe_kosten(z: &[char], i: usize, j: usize) -> Option<f64> {
    if j - i < 4 { return None; }
    let klein: String = z[i..j].iter().flat_map(|c| c.to_lowercase()).collect();
    let rueck: String = klein.chars().rev().collect();
    REIHEN.iter().find(|r| r.contains(&klein) || r.contains(&rueck)).map(|_| 6.0 + ((j - i) as f64).log2() + gross_klein(&z[i..j]))
}

/// Wiederholung eines Blocks (aaa, abcabc) an `i..j`.
fn wiederholung_kosten(z: &[char], i: usize, j: usize, je_zeichen: f64) -> Option<f64> {
    let n = j - i;
    if n < 3 { return None; }
    for p in 1..=n / 2 {
        if n % p != 0 { continue; }
        if (i + p..j).all(|k| z[k] == z[k - p]) {
            let basis = (p as f64 * je_zeichen).min(p as f64 * 6.6);
            return Some(basis + ((n / p) as f64).log2());
        }
    }
    None
}

/// Jahreszahl (1900–2099) oder Datum aus 6 bzw. 8 Ziffern an `i..j`.
fn datum_kosten(z: &[char], i: usize, j: usize) -> Option<f64> {
    let s: String = z[i..j].iter().collect();
    if !s.chars().all(|c| c.is_ascii_digit()) { return None; }
    let zahl = |a: usize, b: usize| s[a..b].parse::<u32>().unwrap_or(0);
    match s.len() {
        4 if (1900..2100).contains(&zahl(0, 4)) => Some(7.6),
        4 if (1..=31).contains(&zahl(0, 2)) && (1..=12).contains(&zahl(2, 4)) => Some(8.5),
        6 if (1..=31).contains(&zahl(0, 2)) && (1..=12).contains(&zahl(2, 4)) => Some(15.2),
        8 if (1..=31).contains(&zahl(0, 2)) && (1..=12).contains(&zahl(2, 4)) && (1900..2100).contains(&zahl(4, 8)) => Some(15.2),
        8 if (1900..2100).contains(&zahl(0, 4)) && (1..=12).contains(&zahl(4, 6)) && (1..=31).contains(&zahl(6, 8)) => Some(15.2),
        _ => None,
    }
}

/// Stärke schätzen.
pub fn schaetzen(pw: &str) -> Staerke { schaetzen_mit(pw, &[]) }

/// Wörter aus Titel, Benutzername und Website eines Eintrags (ab 3 Zeichen, klein geschrieben).
pub fn eigene_woerter(texte: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for t in texte {
        for w in t.split(|c: char| !c.is_alphanumeric()) {
            let w = w.to_lowercase();
            if w.chars().count() >= 3 && !v.contains(&w) { v.push(w); }
        }
    }
    v
}

/// Stärke schätzen, mit Wörtern aus dem Eintrag selbst (siehe `eigene_woerter`).
pub fn schaetzen_mit(pw: &str, eigene: &[String]) -> Staerke {
    let z: Vec<char> = pw.chars().collect();
    let n = z.len();
    if n == 0 { return Staerke { bits: 0.0, stufe: 0 }; }
    let je_zeichen = vorrat(&z).log2();
    // billigste Zerlegung: best[j] = Bit für die ersten j Zeichen
    let mut best = vec![f64::INFINITY; n + 1];
    best[0] = 0.0;
    for j in 1..=n {
        let mut b = best[j - 1] + je_zeichen;
        for i in j.saturating_sub(24)..j.saturating_sub(2) {
            let k = [wort_kosten(&z, i, j, eigene), folge_kosten(&z, i, j), reihe_kosten(&z, i, j), wiederholung_kosten(&z, i, j, je_zeichen), datum_kosten(&z, i, j)]
                .into_iter().flatten().fold(f64::INFINITY, f64::min);
            // ein Bit für jedes erkannte Teilstück (Reihenfolge der Muster)
            if k.is_finite() { b = b.min(best[i] + k + 1.0); }
        }
        best[j] = b;
    }
    let bits = best[n].min(n as f64 * je_zeichen).max(0.0);
    Staerke { bits, stufe: stufe(bits) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(p: &str) -> f64 { schaetzen(p).bits }

    #[test]
    fn haeufige_und_muster_sind_schwach() {
        for p in ["123456", "passwort", "Passwort1", "qwertz", "Sommer2024!", "Erika1985", "abcdef", "aaaaaaaa", "asdfghjk", "P@ssw0rd",
                  "hallo123", "Maria0101", "12345678910", "Fussball!", "amor123"] {
            assert!(schaetzen(p).schwach(), "{p}: {} Bit", bits(p));
        }
    }

    #[test]
    fn zufall_ist_stark() {
        for p in ["k8#Lm2pQ-vX7!rT9", "c4Hf!9wQ@z2Lm#8P", "Zq7&uLp3^Vn8*Ks1", "tKw9-mZp4-Ld7x-QrA2"] {
            assert!(schaetzen(p).stufe >= 3, "{p}: {} Bit", bits(p));
        }
        // acht zufällige Kleinbuchstaben: schwach (Durchprobieren offline in Sekunden)
        assert!(schaetzen("kdjrhwqz").stufe <= 1);
        // lange Passphrase aus nicht ganz gewöhnlichen Wörtern
        assert!(schaetzen("Wanderdüne-Fahrradklingel-Kompass-Eule").stufe >= 3);
    }

    #[test]
    fn reihenfolge_der_stufen() {
        assert!(bits("Sommer2024!") < bits("Sommer2024!xQ7#"));
        assert!(bits("password") < bits("pa55w0rd") + 0.001);
        assert_eq!(schaetzen("").stufe, 0);
        assert_eq!(stufe(19.9), 0);
        assert_eq!(stufe(39.9), 1);
        assert_eq!(stufe(80.0), 4);
    }

    #[test]
    fn eigene_woerter_zaehlen() {
        let eigene = eigene_woerter(&["Testbank Online", "erika.musterfrau@example.com", "https://www.testbank.example"]);
        assert!(eigene.contains(&"testbank".to_string()) && eigene.contains(&"musterfrau".to_string()));
        assert!(schaetzen_mit("Testbank#Online", &eigene).bits < schaetzen("Testbank#Online").bits);
        assert!(schaetzen_mit("Testbank#Online", &eigene).schwach());
    }
}

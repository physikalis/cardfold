//! Zwei-Faktor-Codes (TOTP nach RFC 6238, HOTP nach RFC 4226) – ohne Netz, alles lokal.
//!
//! Gelesen werden alle verbreiteten Ablageformen in KDBX-Einträgen:
//! - KeePassXC/KeePassDX: Feld `otp` mit `otpauth://totp/…?secret=…&period=…&digits=…&algorithm=…`
//!   (Steam: `encoder=steam`),
//! - KeePass 2 (ab 2.47): `TimeOtp-Secret-Base32` / `TimeOtp-Secret` / `TimeOtp-Secret-Hex` / `TimeOtp-Secret-Base64`
//!   mit `TimeOtp-Period`, `TimeOtp-Length`, `TimeOtp-Algorithm`,
//! - ältere Erweiterungen: KeeOtp (`otp` = `key=…&step=…&size=…`) und KeeTrayTOTP bzw. frühes KeePassXC
//!   (`TOTP Seed` + `TOTP Settings` = „30;6“ oder „30;S“ für Steam).
//!
//! Vorhandenes bleibt beim Speichern unverändert; neu eingerichtete Codes kommen als `otpauth://`-Adresse ins Feld
//! `otp` (das lesen KeePassXC und KeePassDX).

use sha2::Digest;
use std::collections::HashMap;

/// Feld für neu eingerichtete Codes (KeePassXC-Format).
pub const KEY_OTP: &str = "otp";

/// Alle Felder, in denen Zwei-Faktor-Daten stehen können. Sie erscheinen nicht als gewöhnliche Detailzeilen;
/// stattdessen zeigt Cardfold den aktuellen Code.
pub const OTP_KEYS: [&str; 10] = [
    KEY_OTP, "TimeOtp-Secret-Base32", "TimeOtp-Secret", "TimeOtp-Secret-Hex", "TimeOtp-Secret-Base64",
    "TimeOtp-Period", "TimeOtp-Length", "TimeOtp-Algorithm", "TOTP Seed", "TOTP Settings",
];

pub fn is_otp_key(k: &str) -> bool { OTP_KEYS.contains(&k) }

/// Pseudo-Feld für Auto-Type und Kopieren: steht für den aktuellen Code.
pub const CODE_FIELD: &str = "\u{1}totp";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algo { Sha1, Sha256, Sha512 }

impl Algo {
    fn parse(s: &str) -> Option<Algo> {
        let u: String = s.trim().to_ascii_uppercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        match u.as_str() {
            "SHA1" | "HMACSHA1" | "" => Some(Algo::Sha1),
            "SHA256" | "HMACSHA256" => Some(Algo::Sha256),
            "SHA512" | "HMACSHA512" => Some(Algo::Sha512),
            _ => None,
        }
    }
    fn uri_name(self) -> &'static str { match self { Algo::Sha1 => "SHA1", Algo::Sha256 => "SHA256", Algo::Sha512 => "SHA512" } }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Totp {
    pub secret: Vec<u8>,
    /// Gültigkeit eines Codes in Sekunden
    pub period: u64,
    pub digits: u32,
    pub algo: Algo,
    /// Steam Guard: 5 Zeichen aus eigenem Alphabet
    pub steam: bool,
}

const STEAM_CHARS: &[u8] = b"23456789BCDFGHJKMNPQRTVWXY";

fn hmac<D: Digest>(block: usize, key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut k = if key.len() > block { D::digest(key).to_vec() } else { key.to_vec() };
    k.resize(block, 0);
    let mut inner = D::new();
    inner.update(k.iter().map(|b| b ^ 0x36).collect::<Vec<u8>>());
    inner.update(msg);
    let ih = inner.finalize();
    let mut outer = D::new();
    outer.update(k.iter().map(|b| b ^ 0x5c).collect::<Vec<u8>>());
    outer.update(ih);
    outer.finalize().to_vec()
}

/// Gekürzter HMAC-Wert nach RFC 4226 (31 Bit).
pub fn hotp_value(secret: &[u8], counter: u64, algo: Algo) -> u32 {
    let msg = counter.to_be_bytes();
    let h = match algo {
        Algo::Sha1 => hmac::<sha1::Sha1>(64, secret, &msg),
        Algo::Sha256 => hmac::<sha2::Sha256>(64, secret, &msg),
        Algo::Sha512 => hmac::<sha2::Sha512>(128, secret, &msg),
    };
    let o = (h[h.len() - 1] & 0x0f) as usize;
    u32::from_be_bytes([h[o] & 0x7f, h[o + 1], h[o + 2], h[o + 3]])
}

/// Zeitpunkt jetzt (Sekunden seit 1970, UTC). Über chrono, damit es auch im Browser (WebAssembly) geht.
pub fn now_secs() -> u64 { chrono::Utc::now().timestamp().max(0) as u64 }

impl Totp {
    pub fn new(secret: Vec<u8>) -> Totp { Totp { secret, period: 30, digits: 6, algo: Algo::Sha1, steam: false } }

    pub fn code_at(&self, unix: u64) -> String {
        let v = hotp_value(&self.secret, unix / self.period.max(1), self.algo);
        if self.steam {
            let mut v = v;
            (0..5).map(|_| { let c = STEAM_CHARS[(v % 26) as usize] as char; v /= 26; c }).collect()
        } else {
            let m = 10u64.pow(self.digits);
            format!("{:0w$}", v as u64 % m, w = self.digits as usize)
        }
    }

    pub fn code(&self) -> String { self.code_at(now_secs()) }

    /// Restliche Sekunden, bis der Code wechselt (1 … Periode).
    pub fn remaining_at(&self, unix: u64) -> u64 { let p = self.period.max(1); p - unix % p }
    pub fn remaining(&self) -> u64 { self.remaining_at(now_secs()) }

    /// Adresse im KeePassXC-Format (`otpauth://totp/Aussteller:Konto?secret=…&period=…&digits=…&issuer=…`).
    pub fn to_uri(&self, issuer: &str, account: &str) -> String {
        let (issuer, account) = (issuer.trim(), account.trim());
        let label = match (issuer.is_empty(), account.is_empty()) {
            (false, false) => format!("{}:{}", enc(issuer), enc(account)),
            (false, true) => enc(issuer),
            (true, false) => enc(account),
            (true, true) => "Cardfold".into(),
        };
        let mut s = format!("otpauth://totp/{label}?secret={}&period={}&digits={}", base32_encode(&self.secret), self.period, if self.steam { 5 } else { self.digits });
        if !issuer.is_empty() { s.push_str(&format!("&issuer={}", enc(issuer))); }
        if self.algo != Algo::Sha1 { s.push_str(&format!("&algorithm={}", self.algo.uri_name())); }
        if self.steam { s.push_str("&encoder=steam"); }
        s
    }

    fn checked(self) -> Option<Totp> {
        let ok = !self.secret.is_empty() && (1..=3600).contains(&self.period) && (self.steam || (4..=10).contains(&self.digits));
        ok.then_some(self)
    }
}

/// Code zum Lesen gruppiert: „123 456“, „1234 5678“; Steam-Codes bleiben ungeteilt.
pub fn group(code: &str) -> String {
    let n = code.chars().count();
    if n < 6 || !code.chars().all(|c| c.is_ascii_digit()) { return code.to_string(); }
    let cut = if n % 2 == 0 { n / 2 } else { 3 };
    format!("{} {}", &code[..cut], &code[cut..])
}

// ---- Kodierungen ---------------------------------------------------------------------------------

/// Base32 (RFC 4648) tolerant lesen: Groß-/Kleinschreibung, Leerzeichen, Bindestriche und „=“ egal.
pub fn base32_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = vec![];
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in s.chars() {
        if c.is_whitespace() || c == '-' || c == '=' { continue; }
        let v = match c.to_ascii_uppercase() {
            ch @ 'A'..='Z' => ch as u32 - 'A' as u32,
            ch @ '2'..='7' => ch as u32 - '2' as u32 + 26,
            _ => return None,
        };
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 { bits -= 8; out.push((buf >> bits) as u8); buf &= (1 << bits) - 1; }
    }
    Some(out)
}

pub fn base32_encode(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for &x in b {
        buf = (buf << 8) | x as u32;
        bits += 8;
        while bits >= 5 { bits -= 5; out.push(A[((buf >> bits) & 31) as usize] as char); }
        buf &= (1 << bits) - 1;
    }
    if bits > 0 { out.push(A[((buf << (5 - bits)) & 31) as usize] as char); }
    out
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    let h: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if h.is_empty() || h.len() % 2 != 0 { return None; }
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok()).collect()
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    let t: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD.decode(&t).ok()
        .or_else(|| base64::engine::general_purpose::STANDARD_NO_PAD.decode(t.trim_end_matches('=')).ok())
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(v); i += 3; continue; }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn query(s: &str) -> Vec<(String, String)> {
    s.split('&').filter(|p| !p.is_empty()).map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (percent_decode(k).trim().to_ascii_lowercase(), percent_decode(v).trim().to_string())
    }).collect()
}

// ---- Formate ------------------------------------------------------------------------------------

/// `otpauth://totp/…?secret=…` (Google-Authenticator-Format, KeePassXC). HOTP (Zähler) wird nicht unterstützt.
pub fn parse_uri(s: &str) -> Option<Totp> {
    let s = s.trim();
    let rest = s.get(..10).filter(|p| p.eq_ignore_ascii_case("otpauth://")).map(|_| &s[10..])?;
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    if !rest[..cut].eq_ignore_ascii_case("totp") { return None; }
    let q = rest[cut..].split_once('?').map(|(_, q)| q).unwrap_or("");
    let p = query(q);
    let get = |k: &str| p.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str());
    let mut t = Totp::new(base32_decode(get("secret")?)?);
    if let Some(v) = get("period").filter(|v| !v.is_empty()) { t.period = v.parse().ok()?; }
    if let Some(v) = get("digits").filter(|v| !v.is_empty()) { t.digits = v.parse().ok()?; }
    if let Some(v) = get("algorithm") { t.algo = Algo::parse(v)?; }
    if get("encoder").is_some_and(|e| e.eq_ignore_ascii_case("steam")) || s.to_ascii_lowercase().contains("steam://") { t.steam = true; t.digits = 5; }
    t.checked()
}

/// KeeOtp: `key=BASE32&step=30&size=6&type=Totp&otpHashMode=Sha256`
pub fn parse_keeotp(s: &str) -> Option<Totp> {
    let p = query(s.trim());
    let get = |k: &str| p.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str());
    let mut t = Totp::new(base32_decode(get("key")?)?);
    if get("type").is_some_and(|x| !x.eq_ignore_ascii_case("totp")) { return None; }
    if let Some(v) = get("step") { t.period = v.parse().ok()?; }
    if let Some(v) = get("size") { t.digits = v.parse().ok()?; }
    if let Some(v) = get("otphashmode") { t.algo = Algo::parse(v)?; }
    t.checked()
}

fn is_keeotp(s: &str) -> bool { s.trim_start().to_ascii_lowercase().starts_with("key=") }

/// Steht hier ein Export aus Google Authenticator (mehrere Konten in einem QR-Code)?
pub fn is_migration(s: &str) -> bool { s.trim_start().to_ascii_lowercase().starts_with("otpauth-migration://") }

/// Eingabe im Editor: `otpauth://`-Adresse, KeeOtp-Text oder das Geheimnis als Base32-Text.
pub fn parse_input(s: &str) -> Option<Totp> {
    let s = s.trim();
    if s.is_empty() { return None; }
    if s.to_ascii_lowercase().starts_with("otpauth://") { return parse_uri(s); }
    if is_keeotp(s) { return parse_keeotp(s); }
    Totp::new(base32_decode(s)?).checked()
}

/// Zwei-Faktor-Daten eines Eintrags (in der Reihenfolge KeePassXC, KeePass 2, ältere Erweiterungen).
pub fn from_values(v: &HashMap<String, String>) -> Option<Totp> {
    let get = |k: &str| v.get(k).map(|s| s.trim()).filter(|s| !s.is_empty());
    if let Some(t) = get(KEY_OTP).and_then(parse_input) { return Some(t); }
    // KeePass 2
    let secret = get("TimeOtp-Secret-Base32").and_then(base32_decode)
        .or_else(|| get("TimeOtp-Secret").map(|s| s.as_bytes().to_vec()))
        .or_else(|| get("TimeOtp-Secret-Hex").and_then(hex_decode))
        .or_else(|| get("TimeOtp-Secret-Base64").and_then(base64_decode));
    if let Some(sec) = secret {
        let mut t = Totp::new(sec);
        if let Some(p) = get("TimeOtp-Period").and_then(|p| p.parse().ok()) { t.period = p; }
        if let Some(d) = get("TimeOtp-Length").and_then(|d| d.parse().ok()) { t.digits = d; }
        if let Some(a) = get("TimeOtp-Algorithm") { t.algo = Algo::parse(a)?; }
        return t.checked();
    }
    // KeeTrayTOTP und frühes KeePassXC: „TOTP Seed“ mit „TOTP Settings“ (Periode;Stellen bzw. S für Steam)
    let seed = get("TOTP Seed")?;
    let mut t = if seed.to_ascii_lowercase().starts_with("otpauth://") { parse_uri(seed)? } else { Totp::new(base32_decode(seed)?) };
    if let Some(st) = get("TOTP Settings") {
        let parts: Vec<&str> = st.split(';').map(str::trim).collect();
        if let Some(p) = parts.first().and_then(|p| p.parse().ok()) { t.period = p; }
        match parts.get(1).copied() {
            Some("S") | Some("s") => { t.steam = true; t.digits = 5; }
            Some(d) => { if let Ok(d) = d.parse() { t.digits = d; } }
            None => {}
        }
        if let Some(a) = parts.get(2).and_then(|a| Algo::parse(a)) { t.algo = a; }
    }
    t.checked()
}

/// Wert des Felds `otp` beim Speichern: Adressen und KeeOtp-Texte bleiben, wie sie sind; ein bloßes Geheimnis
/// wird zur `otpauth://`-Adresse (Aussteller = Bezeichnung des Eintrags, Konto = Benutzername).
/// `Err` = nicht lesbar, `Ok(None)` = leer.
pub fn for_save(raw: &str, issuer: &str, account: &str) -> Result<Option<String>, ()> {
    let s = raw.trim();
    if s.is_empty() { return Ok(None); }
    let t = parse_input(s).ok_or(())?;
    if s.to_ascii_lowercase().starts_with("otpauth://") || is_keeotp(s) { return Ok(Some(s.to_string())); }
    Ok(Some(t.to_uri(issuer, account)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 6238, Anhang B: Schlüssel je Verfahren (ASCII „12345678901234567890“ verlängert), 8 Stellen, 30 s
    const K1: &[u8] = b"12345678901234567890";
    const K256: &[u8] = b"12345678901234567890123456789012";
    const K512: &[u8] = b"1234567890123456789012345678901234567890123456789012345678901234";

    fn t(secret: &[u8], algo: Algo) -> Totp { Totp { secret: secret.to_vec(), period: 30, digits: 8, algo, steam: false } }

    #[test]
    fn rfc6238_vektoren() {
        let cases: [(u64, &str, &str, &str); 6] = [
            (59, "94287082", "46119246", "90693936"),
            (1111111109, "07081804", "68084774", "25091201"),
            (1111111111, "14050471", "67062674", "99943326"),
            (1234567890, "89005924", "91819424", "93441116"),
            (2000000000, "69279037", "90698825", "38618901"),
            (20000000000, "65353130", "77737706", "47863826"),
        ];
        for (time, s1, s256, s512) in cases {
            assert_eq!(t(K1, Algo::Sha1).code_at(time), s1, "SHA1 bei {time}");
            assert_eq!(t(K256, Algo::Sha256).code_at(time), s256, "SHA256 bei {time}");
            assert_eq!(t(K512, Algo::Sha512).code_at(time), s512, "SHA512 bei {time}");
        }
    }

    #[test]
    fn rfc4226_hotp() {
        // RFC 4226, Anhang D: 6 Stellen, Zähler 0 … 9
        let want = ["755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583", "399871", "520489"];
        for (i, w) in want.iter().enumerate() {
            assert_eq!(format!("{:06}", hotp_value(K1, i as u64, Algo::Sha1) % 1_000_000), *w);
        }
    }

    #[test]
    fn base32() {
        let b = base32_decode("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap();
        assert_eq!(b, K1);
        assert_eq!(base32_encode(K1), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        // tolerant: klein, Leerzeichen, Gruppen, Padding
        assert_eq!(base32_decode("gezd gnbv-gy3t qojq gezd gnbv gy3t qojq====").unwrap(), K1);
        assert_eq!(base32_encode(b"f"), "MY");
        assert_eq!(base32_decode("MY").unwrap(), b"f");
        assert_eq!(base32_decode("MZXW6YQ").unwrap(), b"foob");
        assert!(base32_decode("ABC1").is_none());
    }

    #[test]
    fn keepassxc_adresse() {
        let u = "otpauth://totp/Beispielbank:erika%40example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&period=30&digits=8&issuer=Beispielbank";
        let x = parse_uri(u).unwrap();
        assert_eq!(x, t(K1, Algo::Sha1));
        assert_eq!(x.code_at(59), "94287082");
        let y = parse_uri("otpauth://totp/X?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA&algorithm=SHA256&digits=8").unwrap();
        assert_eq!(y.algo, Algo::Sha256);
        assert_eq!(y.code_at(59), "46119246");
        // HOTP und Unsinn werden abgelehnt
        assert!(parse_uri("otpauth://hotp/X?secret=GEZDGNBV&counter=1").is_none());
        assert!(parse_uri("otpauth://totp/X?digits=6").is_none());
        // Steam
        let s = parse_uri("otpauth://totp/Steam:erika?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&period=30&digits=5&issuer=Steam&encoder=steam").unwrap();
        assert!(s.steam);
        let c = s.code_at(59);
        assert_eq!(c.len(), 5);
        assert!(c.bytes().all(|b| STEAM_CHARS.contains(&b)));
    }

    #[test]
    fn keepass2_felder() {
        let mut v = HashMap::new();
        v.insert("TimeOtp-Secret-Base32".to_string(), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".to_string());
        v.insert("TimeOtp-Length".to_string(), "8".to_string());
        assert_eq!(from_values(&v).unwrap().code_at(1111111109), "07081804");
        // Rohtext, Hex und Base64; Verfahren als „HMAC-SHA-512“
        let mut v = HashMap::new();
        v.insert("TimeOtp-Secret".to_string(), String::from_utf8(K512.to_vec()).unwrap());
        v.insert("TimeOtp-Length".to_string(), "8".to_string());
        v.insert("TimeOtp-Algorithm".to_string(), "HMAC-SHA-512".to_string());
        assert_eq!(from_values(&v).unwrap().code_at(1234567890), "93441116");
        let mut v = HashMap::new();
        v.insert("TimeOtp-Secret-Hex".to_string(), K256.iter().map(|b| format!("{b:02x}")).collect());
        v.insert("TimeOtp-Length".to_string(), "8".to_string());
        v.insert("TimeOtp-Algorithm".to_string(), "HMAC-SHA-256".to_string());
        v.insert("TimeOtp-Period".to_string(), "30".to_string());
        assert_eq!(from_values(&v).unwrap().code_at(2000000000), "90698825");
        let mut v = HashMap::new();
        use base64::Engine as _;
        v.insert("TimeOtp-Secret-Base64".to_string(), base64::engine::general_purpose::STANDARD.encode(K1));
        assert_eq!(from_values(&v).unwrap().code_at(59), "287082");
        // Standard: 6 Stellen, 30 s
        assert_eq!(from_values(&v).unwrap().remaining_at(59), 1);
    }

    #[test]
    fn alte_erweiterungen() {
        let mut v = HashMap::new();
        v.insert("TOTP Seed".to_string(), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".to_string());
        v.insert("TOTP Settings".to_string(), "30;8".to_string());
        assert_eq!(from_values(&v).unwrap().code_at(59), "94287082");
        v.insert("TOTP Settings".to_string(), "30;S".to_string());
        assert!(from_values(&v).unwrap().steam);
        let mut v = HashMap::new();
        v.insert("otp".to_string(), "key=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&step=30&size=8".to_string());
        assert_eq!(from_values(&v).unwrap().code_at(59), "94287082");
        assert!(from_values(&HashMap::new()).is_none());
    }

    /// Die Feldlisten hier und in types.rs (Bezeichnung, Schutz) müssen zusammenpassen.
    #[test]
    fn felder_wie_kartentypen() {
        for k in OTP_KEYS { assert!(crate::types::OTP_FIELDS.iter().any(|f| f.0 == k), "{k} fehlt in types::OTP_FIELDS"); }
        // Felder mit dem Geheimnis selbst werden geschützt gespeichert und verdeckt angezeigt.
        for k in [KEY_OTP, "TimeOtp-Secret-Base32", "TimeOtp-Secret", "TimeOtp-Secret-Hex", "TimeOtp-Secret-Base64", "TOTP Seed"] {
            assert!(crate::types::otp_protected(k), "{k} nicht geschützt");
        }
        assert_eq!(crate::types::OTP_FIELDS.len(), OTP_KEYS.len());
    }

    #[test]
    fn speichern_und_gruppieren() {
        // bloßes Geheimnis → Adresse; Adresse bleibt, wie sie ist
        let s = for_save("gezd gnbv gy3t qojq gezd gnbv gy3t qojq", "Beispielbank", "erika@example.com").unwrap().unwrap();
        assert_eq!(s, "otpauth://totp/Beispielbank:erika%40example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&period=30&digits=6&issuer=Beispielbank");
        assert_eq!(parse_uri(&s).unwrap().secret, K1);
        let u = "otpauth://totp/A?secret=GEZDGNBV&issuer=A";
        assert_eq!(for_save(u, "B", "").unwrap().as_deref(), Some(u));
        assert_eq!(for_save("  ", "B", ""), Ok(None));
        assert!(for_save("kein geheimnis!", "B", "").is_err());
        assert_eq!(group("123456"), "123 456");
        assert_eq!(group("12345678"), "1234 5678");
        assert_eq!(group("1234567"), "123 4567");
        assert_eq!(group("BCDFG"), "BCDFG");
        assert!(is_migration("otpauth-migration://offline?data=abc"));
    }
}

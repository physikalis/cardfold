//! Von Cardfold und dem Vermittler `cardfold-browser.exe` benutzt: Schlüsseltausch mit der Browser-Erweiterung und
//! gegenseitiger Nachweis, dass beide denselben Zugangsschlüssel aus `browser.json` kennen.
#![allow(dead_code)]

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use crypto_box::{PublicKey, SecretKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// Gemeldete Fassung: ab 2.7.0 Passwortgenerator, unter 2.7.7 keine Passkeys (die kann Cardfold nicht).
pub const VERSION: &str = "2.7.6";
/// Nachricht des Vermittlers an Cardfold mit den Schlüsseln einer Erweiterung (keine Antwort).
pub const UEBERGABE: &str = "cardfold-schluessel";

/// Schlüssel einer Erweiterung, gültig, solange der Browser den Vermittler laufen lässt.
#[derive(Clone)]
pub struct Schluessel { pub client_id: String, pub sk: SecretKey, pub pk: PublicKey }

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).and_then(Value::as_str).unwrap_or("") }
fn b32(t: &str) -> Option<[u8; 32]> { B64.decode(t).ok()?.try_into().ok() }

/// Nonce um eins erhöhen (wie `sodium_increment`: Byte 0 zuerst, mit Übertrag).
pub fn increment_nonce(n: &[u8]) -> Vec<u8> {
    let mut v = n.to_vec();
    for b in v.iter_mut() {
        let (r, carry) = b.overflowing_add(1);
        *b = r;
        if !carry { break; }
    }
    v
}

pub fn random_key() -> SecretKey {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("Zufallszahlen");
    SecretKey::from(b)
}

/// „change-public-keys“ beantworten: neues Schlüsselpaar für diese Erweiterung; None = unvollständige Anfrage.
pub fn tausch(req: &Value) -> Option<(Schluessel, Value)> {
    let pk = PublicKey::from(b32(s(req, "publicKey"))?);
    let nonce = B64.decode(s(req, "nonce")).ok().filter(|n| n.len() == 24)?;
    let sk = random_key();
    let antwort = json!({"action": "change-public-keys", "version": VERSION, "publicKey": B64.encode(sk.public_key().as_bytes()),
                         "success": "true", "nonce": B64.encode(increment_nonce(&nonce))});
    Some((Schluessel { client_id: s(req, "clientID").to_string(), sk, pk }, antwort))
}

impl Schluessel {
    pub fn uebergabe(&self) -> Value {
        json!({"action": UEBERGABE, "clientID": self.client_id, "sk": B64.encode(self.sk.to_bytes()), "pk": B64.encode(self.pk.as_bytes())})
    }
    pub fn aus_uebergabe(v: &Value) -> Option<Schluessel> {
        if s(v, "action") != UEBERGABE { return None; }
        Some(Schluessel { client_id: s(v, "clientID").to_string(), sk: SecretKey::from(b32(s(v, "sk"))?), pk: PublicKey::from(b32(s(v, "pk"))?) })
    }
}

/// Nachweis über den Zugangsschlüssel, ohne ihn zu senden. `wer` trennt die beiden Richtungen.
pub fn nachweis(token: &str, frage: &str, wer: &str) -> String {
    Sha256::digest(format!("{wer}|{token}|{frage}")).iter().map(|b| format!("{b:02x}")).collect()
}

/// Vergleich ohne frühen Abbruch.
pub fn gleich(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |x, (y, z)| x | (y ^ z)) == 0 }

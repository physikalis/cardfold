//! Sprachen im Leser: Liste, Nachladen einer ARB-Datei, Texte mit Platzhaltern. lib.rs bietet das als wasm-Exporte an;
//! ohne wasm-bindgen, damit tests/sprachen.rs es nativ prüfen kann.

use crate::i18n;
use serde_json::{json, Value};

/// Gültiger Sprachindex; ein unbekannter Index (z. B. nach dem Neuladen ohne die nachgeladene Sprache) wird Englisch.
pub fn sprache(lang: usize) -> usize { if lang < i18n::anzahl() { lang } else { 1 } }

/// Text mit Platzhaltern; `args` ist ein JSON-Objekt (Zahlen werden zu Text, Ungültiges zählt als leer).
pub fn trf(key: &str, lang: usize, args: &str) -> String {
    let werte: Vec<(String, String)> = serde_json::from_str::<serde_json::Map<String, Value>>(args).unwrap_or_default().into_iter()
        .map(|(k, v)| { let v = match v { Value::String(s) => s, x => x.to_string() }; (k, v) }).collect();
    let refs: Vec<(&str, &str)> = werte.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    i18n::trf(key, sprache(lang), &refs)
}

/// Verfügbare Sprachen als JSON `[{"code", "name"}, …]`; die Position ist der Sprachindex.
pub fn liste() -> String {
    let l: Vec<Value> = i18n::codes().into_iter().zip(i18n::namen()).map(|(code, name)| json!({"code": code, "name": name})).collect();
    Value::Array(l).to_string()
}

/// Sprachdatei prüfen und übernehmen. Ergebnis als JSON: `{"ok": true, "index", "count", "code", "name"}` oder
/// `{"error": Meldung in Sprache lang, "key", "detail"}` (Schlüssel und Einzelheit, um die Meldung später in einer
/// anderen Sprache zu zeigen).
pub fn laden(text: &str, lang: usize) -> String {
    match i18n::laden(text) {
        Ok((index, count)) => {
            let name = i18n::namen().get(index).cloned().unwrap_or_default();
            json!({"ok": true, "index": index, "count": count, "code": i18n::code(index), "name": name}).to_string()
        }
        Err(f) => json!({"error": f.text(sprache(lang)), "key": f.key, "detail": f.detail}).to_string(),
    }
}

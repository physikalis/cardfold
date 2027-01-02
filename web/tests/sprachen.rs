//! Übersetzung des Lesers, nativ geprüft (die Tests der übrigen eingebundenen Module brauchen slint und laufen hier nicht):
//!   cargo test --target x86_64-pc-windows-msvc --test sprachen
//! Mit eingebunden: die Tests von src/i18n.rs.

#[path = "../../src/i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../src/sprachen.rs"] mod sprachen;

use serde_json::Value;
use std::collections::HashSet;

const APP_JS: &str = include_str!("../www/app.js");

/// Schlüssel, die app.js über R("…"), RF("…", …), W.tr("…" oder W.trf("…" holt.
fn js_schluessel() -> HashSet<String> {
    let mut out = HashSet::new();
    for muster in ["R(\"", "RF(\"", "W.tr(\"", "W.trf(\""] {
        for (i, _) in APP_JS.match_indices(muster) {
            // nur der Aufruf selbst, nicht z. B. „xR(“
            if !muster.starts_with('W') && APP_JS[..i].chars().last().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') { continue; }
            let rest = &APP_JS[i + muster.len()..];
            out.insert(rest[..rest.find('"').expect("Schlüssel ohne Ende")].to_string());
        }
    }
    out
}

/// Jeder in app.js benutzte Schlüssel steht in app_de.arb; jeder reader…-Schlüssel der ARB-Datei wird benutzt.
#[test]
fn leser_schluessel_vorhanden() {
    let benutzt = js_schluessel();
    assert!(benutzt.len() > 60, "zu wenige Schlüssel gefunden: {}", benutzt.len());
    let mut fehlt: Vec<_> = benutzt.iter().filter(|k| !i18n::has(k)).collect();
    fehlt.sort();
    assert!(fehlt.is_empty(), "in app_de.arb fehlen: {fehlt:?}");
    let mut unbenutzt: Vec<_> = i18n::schluessel().into_iter().filter(|k| k.starts_with("reader") && !benutzt.contains(k)).collect();
    unbenutzt.sort();
    assert!(unbenutzt.is_empty(), "nicht benutzte reader-Schlüssel: {unbenutzt:?}");
    // Die alte Texttabelle T ist aufgelöst
    assert!(!APP_JS.contains("L()") && !APP_JS.contains("const T = {"));
    println!("{} Schlüssel in app.js, alle vorhanden", benutzt.len());
}

/// Die englischen Notfalltexte in app.js (ohne wasm-Modul) stimmen mit app_en.arb überein.
#[test]
fn notfalltexte_wie_englisch() {
    let start = APP_JS.find("const NOTFALL = ").expect("NOTFALL fehlt") + "const NOTFALL = ".len();
    let ende = start + APP_JS[start..].find(';').unwrap();
    let o: serde_json::Map<String, Value> = serde_json::from_str(&APP_JS[start..ende]).expect("NOTFALL ist kein JSON");
    assert!(!o.is_empty());
    for (k, v) in o { assert_eq!(v.as_str(), Some(i18n::tr(&k, 1).as_str()), "{k}"); }
}

/// Sprachliste, Nachladen (Erfolg und übersetzte Ablehnung), Platzhalter, unbekannter Index → Englisch.
#[test]
fn sprachen_schnittstelle() {
    let l: Vec<Value> = serde_json::from_str(&sprachen::liste()).unwrap();
    assert_eq!(l[0]["code"], "de");
    assert_eq!(l[2]["name"], "Español");
    assert!(l.len() >= i18n::LANGS.len());
    assert_eq!(i18n::index("es-PE"), Some(2));
    assert_eq!(i18n::index("xx"), None);
    // Gleiches Kürzel wie im Test in i18n.rs, ohne dessen Schlüssel (cancel, save) zu berühren
    let r: Value = serde_json::from_str(&sprachen::laden(r#"{"@@locale": "sv", "languageName": "Svenska", "readerSearch": "Sök", "readerOpenFailed": "Kunde inte öppna: {error}"}"#, 0)).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let i = r["index"].as_u64().unwrap() as usize;
    assert_eq!(i, i18n::LANGS.len());
    assert_eq!((r["code"].as_str(), r["name"].as_str()), (Some("sv"), Some("Svenska")));
    assert_eq!(i18n::index("sv-SE"), Some(i));
    assert_eq!(i18n::tr("readerSearch", i), "Sök");
    assert_eq!(i18n::tr("readerTitle", i), i18n::tr("readerTitle", 1));
    assert_eq!(sprachen::trf("readerOpenFailed", i, r#"{"error": "x"}"#), "Kunde inte öppna: x");
    assert_eq!(sprachen::trf("langLoaded", 0, r#"{"name": "Français", "count": 3}"#), "Sprache „Français“ geladen (3 Texte).");
    assert_eq!(sprachen::trf("readerOpenFailed", 0, "kein json"), "Öffnen fehlgeschlagen: ");
    assert_eq!(sprachen::sprache(999), 1);
    assert_eq!(sprachen::trf("readerSearch", 999, "{}"), "Search");
    let f: Value = serde_json::from_str(&sprachen::laden(r#"{"@@locale": "sv", "readerOpenFailed": "Fel"}"#, 0)).unwrap();
    assert_eq!(f["key"], "langErrPlaceholder");
    let meldung = f["error"].as_str().unwrap();
    assert!(meldung.contains("readerOpenFailed") && meldung.starts_with("Im Text"), "{f}");
    let f: Value = serde_json::from_str(&sprachen::laden("kein json", 2)).unwrap();
    assert_eq!(f["key"], "langErrJson");
    // Vorlage enthält die Leser-Texte
    let v: Value = serde_json::from_str(&i18n::vorlage()).unwrap();
    assert_eq!(v["readerTitle"], "Cardfold Reader");
}

/// Leser-Texte: in allen eingebauten Sprachen vorhanden und – wo es Anführungszeichen gibt – im Stil der Sprache.
#[test]
fn leser_texte_in_allen_sprachen() {
    for k in i18n::schluessel().into_iter().filter(|k| k.starts_with("reader")) {
        let (de, en, es) = (i18n::tr(&k, 0), i18n::tr(&k, 1), i18n::tr(&k, 2));
        for (i, l) in i18n::LANGS.iter().enumerate() {
            let text = i18n::tr(&k, i);
            assert!(!text.is_empty(), "{k}: {l}");
            // Mehrere Wörter wie im Englischen heißt: nicht übersetzt
            assert!(i == 1 || en.split(' ').count() < 3 || text != en, "{k}: {l} unübersetzt");
        }
        assert!(!de.contains('“') || de.contains('„'), "{k}: de {de}");
        assert!(!es.contains('“') && !es.contains('„'), "{k}: es {es}");
    }
}

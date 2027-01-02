//! Übersetzungen: ARB-Dateien aus `data/l10n`
//! mit einer kleinen ICU-Auswertung für {name} und {n, plural, =0{…} =1{…} other{…}}.
//!
//! Eingebaut sind zehn Sprachen ([`LANGS`], Index ab 0). Weitere Sprachen kommen als
//! ARB-Datei hinzu (nachladbar: PC `%APPDATA%\Cardfold\sprachen`, Handy `files/sprachen`, Leser per
//! Dateiauswahl). Eine geladene Datei mit dem Kürzel einer vorhandenen Sprache ergänzt bzw.
//! überschreibt deren Texte, sonst kommt eine neue Sprache ans Ende der Liste. Fehlt ein Text,
//! gilt Englisch, dann Deutsch, zuletzt der Schlüssel selbst.

use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{OnceLock, RwLock};

/// Kürzel der eingebauten Sprachen (Index ab 0); die ersten drei behalten ihren Platz.
pub const LANGS: [&str; 10] = ["de", "en", "es", "fr", "it", "pt", "nl", "pl", "ja", "ko"];
/// Englisch: gilt, wenn es die Sprache des Systems nicht gibt.
pub const ERSATZ: usize = 1;
/// Größte zulässige Sprachdatei.
pub const MAX_BYTES: usize = 1024 * 1024;
/// Größte zulässige Länge eines einzelnen Textes (Zeichen).
const MAX_TEXT: usize = 8000;
/// Name des Ordners für nachgeladene Sprachdateien (im Datenordner der App).
pub const ORDNER: &str = "sprachen";

const DE: &str = include_str!("../data/l10n/app_de.arb");
const EN: &str = include_str!("../data/l10n/app_en.arb");
const ES: &str = include_str!("../data/l10n/app_es.arb");
const DATEIEN: [&str; LANGS.len()] = [DE, EN, ES, include_str!("../data/l10n/app_fr.arb"), include_str!("../data/l10n/app_it.arb"),
    include_str!("../data/l10n/app_pt.arb"), include_str!("../data/l10n/app_nl.arb"), include_str!("../data/l10n/app_pl.arb"),
    include_str!("../data/l10n/app_ja.arb"), include_str!("../data/l10n/app_ko.arb")];

struct Sprache { code: String, name: String, texte: HashMap<String, String> }

fn sprachen() -> &'static RwLock<Vec<Sprache>> {
    static S: OnceLock<RwLock<Vec<Sprache>>> = OnceLock::new();
    S.get_or_init(|| {
        let v = LANGS.into_iter().zip(DATEIEN).map(|(code, txt)| {
            let texte = texte_aus(txt);
            let name = texte.get("languageName").cloned().unwrap_or_else(|| code.to_string());
            Sprache { code: code.into(), name, texte }
        }).collect();
        RwLock::new(v)
    })
}

fn lesen<R>(f: impl FnOnce(&Vec<Sprache>) -> R) -> R { f(&sprachen().read().unwrap_or_else(|e| e.into_inner())) }

fn texte_aus(s: &str) -> HashMap<String, String> {
    serde_json::from_str::<Value>(s).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default()
        .into_iter().filter(|(k, _)| !k.starts_with('@')).filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect()
}

/// Übersetzung in Sprache `lang` (Index in [`codes`]); Rückfall Englisch, dann Deutsch, dann der Schlüssel.
pub fn tr(key: &str, lang: usize) -> String {
    lesen(|t| {
        t.get(lang).and_then(|s| s.texte.get(key)).or_else(|| t[1].texte.get(key)).or_else(|| t[0].texte.get(key))
            .cloned().unwrap_or_else(|| key.to_string())
    })
}

/// Aktuelle Sprache der App (Index wie bei [`tr`]). Die App setzt sie beim Start und beim
/// Sprachwechsel; gemeinsame Module ohne eigene Sprachangabe (Abgleich, Tresor, Kartenbild) lesen sie.
pub static SPRACHE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Übersetzung in der aktuellen Sprache der App ([`SPRACHE`]).
pub fn t(key: &str) -> String { tr(key, SPRACHE.load(std::sync::atomic::Ordering::Relaxed)) }

/// Übersetzung mit Platzhaltern in der aktuellen Sprache der App.
pub fn tf(key: &str, args: &[(&str, &str)]) -> String { trf(key, SPRACHE.load(std::sync::atomic::Ordering::Relaxed), args) }

/// Übersetzung mit Platzhaltern.
pub fn trf(key: &str, lang: usize, args: &[(&str, &str)]) -> String { format_icu(&tr(key, lang), args) }

/// Hat die Grundsprache (Deutsch) diesen Schlüssel?
pub fn has(key: &str) -> bool { lesen(|t| t[0].texte.contains_key(key)) }

/// Anzahl der verfügbaren Sprachen (eingebaute und geladene).
pub fn anzahl() -> usize { lesen(|t| t.len()) }

/// Sprachkürzel in Listenreihenfolge (Index = Sprachindex).
pub fn codes() -> Vec<String> { lesen(|t| t.iter().map(|s| s.code.clone()).collect()) }

/// Name jeder Sprache in ihr selbst (für Auswahlmenüs), Reihenfolge wie [`codes`].
pub fn namen() -> Vec<String> { lesen(|t| t.iter().map(|s| s.name.clone()).collect()) }

/// Kürzel der Sprache `lang` („de“, wenn es sie nicht gibt).
pub fn code(lang: usize) -> String { lesen(|t| t.get(lang).map_or_else(|| "de".to_string(), |s| s.code.clone())) }

fn norm(c: &str) -> String { c.trim().replace('_', "-").to_lowercase() }

/// Sprachindex zu einem Kürzel wie „de“, „pt-BR“ oder „es_PE“: genaue Übereinstimmung,
/// sonst die Grundsprache („es-PE“ → „es“).
pub fn index(code: &str) -> Option<usize> {
    let c = norm(code);
    lesen(|t| {
        t.iter().position(|s| norm(&s.code) == c)
            .or_else(|| { let basis = c.split('-').next().unwrap_or(""); t.iter().position(|s| norm(&s.code) == basis) })
    })
}

/// Eingebauter Name (Vorlage, Muster, Bank) in Sprache `lang`. Die Daten tragen deutsche Namen wie
/// „Spanien · Reisepass“ oder „Revolut (Litauen)“; übersetzt werden die bekannten Teile (Schlüssel `name_…` und
/// `design_country_…`), Eigennamen und Bezeichnungen in der Landessprache bleiben stehen.
pub fn name(text: &str, lang: usize) -> String {
    static WOERTER: OnceLock<HashMap<String, String>> = OnceLock::new();
    if lang == 0 { return text.to_string(); }
    let woerter = WOERTER.get_or_init(|| {
        let mut v: Vec<(String, String)> = texte_aus(DE).into_iter().filter(|(k, _)| k.starts_with("name_") || k.starts_with("design_country_")).map(|(k, v)| (v, k)).collect();
        v.sort_by(|a, b| b.cmp(a));
        v.into_iter().collect()
    });
    let teil = |t: &str| woerter.get(t).map(|k| tr(k, lang));
    text.split(" · ").map(|t| teil(t).unwrap_or_else(|| match t.strip_suffix(')').and_then(|x| x.rsplit_once(" (")) {
        Some((a, b)) => format!("{} ({})", teil(a).unwrap_or_else(|| a.to_string()), teil(b).unwrap_or_else(|| b.to_string())),
        None => t.to_string(),
    })).collect::<Vec<_>>().join(" · ")
}

/// Eingebautes Schlagwort der Bankkarten. Im Tresor steht es in jeder Sprache gleich: Geräte mit verschiedenen Sprachen
/// ordnen die Karten sonst verschieden ein. Übersetzt wird es nur in der Anzeige.
const TAG_BANKKARTE: &str = "Bankkarte";

/// Schlagwort aus dem Tresor in der Anzeigesprache
pub fn tag_zeigen(t: &str, lang: usize) -> String { if t.eq_ignore_ascii_case(TAG_BANKKARTE) { tr("type_credit_card", lang) } else { t.to_string() } }

/// Eingegebenes Schlagwort, wie es im Tresor steht
pub fn tag_speichern(t: &str, lang: usize) -> String { if t.to_lowercase() == tr("type_credit_card", lang).to_lowercase() { TAG_BANKKARTE.to_string() } else { t.to_string() } }

/// Übliche Schreibweise eines Datums in Ziffern (Muster für chrono)
pub fn datumsformat(lang: usize) -> &'static str {
    match code(lang).as_str() {
        "en" => "%-m/%-d/%Y",
        "es" | "fr" | "it" | "pt" => "%d/%m/%Y",
        "nl" => "%d-%m-%Y",
        "ja" => "%Y/%-m/%-d",
        "ko" => "%Y. %-m. %-d.",
        _ => "%d.%m.%Y",
    }
}

/// „2026-12-13…“ in der üblichen Schreibweise der Sprache; anderes bleibt, wie es ist.
pub fn datum_aus_iso(s: &str, lang: usize) -> String {
    s.get(..10).and_then(|t| chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d").ok()).map_or_else(|| s.to_string(), |d| d.format(datumsformat(lang)).to_string())
}

// ---- Nachladbare Sprachdateien ---------------------------------------------------------------

/// Grund, warum eine Sprachdatei abgelehnt wurde: Übersetzungsschlüssel und Einzelheit.
#[derive(Debug, Clone, PartialEq)]
pub struct Fehler { pub key: &'static str, pub detail: String }

impl Fehler {
    pub fn neu(key: &'static str, detail: impl Into<String>) -> Self { Fehler { key, detail: detail.into() } }
    /// Meldung für den Nutzer in Sprache `lang`.
    pub fn text(&self, lang: usize) -> String { trf(self.key, lang, &[("detail", &self.detail)]) }
}

/// Geprüfter Inhalt einer Sprachdatei.
#[derive(Debug, Clone)]
pub struct Datei {
    pub code: String,
    pub name: String,
    pub texte: HashMap<String, String>,
    /// Schlüssel, die Cardfold nicht kennt (werden übergangen).
    pub unbekannt: usize,
}

/// Sammelt die Platzhalternamen eines ICU-Textes; `None`, wenn die Klammern nicht aufgehen.
pub fn platzhalter(p: &str) -> Option<BTreeSet<String>> {
    let s: Vec<char> = p.chars().collect();
    let mut tiefe = 0i32;
    for c in &s { if *c == '{' { tiefe += 1; } if *c == '}' { tiefe -= 1; if tiefe < 0 { return None; } } }
    if tiefe != 0 { return None; }
    let mut out = BTreeSet::new();
    sammeln(&s, &mut out);
    Some(out)
}

fn sammeln(s: &[char], out: &mut BTreeSet<String>) {
    let mut i = 0;
    while i < s.len() {
        if s[i] != '{' { i += 1; continue; }
        let end = find_close(s, i);
        let inner: String = s[i + 1..end].iter().collect();
        let parts: Vec<&str> = inner.splitn(3, ',').collect();
        out.insert(parts[0].trim().to_string());
        if parts.len() == 3 {
            let body: Vec<char> = parts[2].chars().collect();
            let mut j = 0;
            while j < body.len() {
                while j < body.len() && body[j] != '{' { j += 1; }
                if j >= body.len() { break; }
                let e = find_close(&body, j);
                sammeln(&body[j + 1..e], out);
                j = e + 1;
            }
        }
        i = end + 1;
    }
}

fn kuerzel_ok(c: &str) -> bool {
    let mut teile = c.split(['-', '_']);
    let erst = teile.next().unwrap_or("");
    (2..=3).contains(&erst.len()) && erst.chars().all(|x| x.is_ascii_lowercase())
        && teile.all(|t| (2..=8).contains(&t.len()) && t.chars().all(|x| x.is_ascii_alphanumeric()))
}

/// Prüft eine Sprachdatei (ARB/JSON), ohne sie zu übernehmen: Größe, Aufbau, Sprachkürzel,
/// nur Zeichenketten, keine Steuerzeichen, Platzhalter wie in der Grundsprache.
pub fn pruefen(text: &str) -> Result<Datei, Fehler> {
    if text.len() > MAX_BYTES { return Err(Fehler::neu("langErrTooLarge", format!("{} KB", MAX_BYTES / 1024))); }
    let text = text.trim_start_matches('\u{feff}');
    let v: Value = serde_json::from_str(text).map_err(|e| Fehler::neu("langErrJson", e.to_string()))?;
    let obj = v.as_object().ok_or_else(|| Fehler::neu("langErrJson", "{ … }"))?;
    let code = obj.get("@@locale").and_then(Value::as_str).map(str::trim).unwrap_or("");
    if !kuerzel_ok(code) { return Err(Fehler::neu("langErrLocale", code)); }
    let basis = lesen(|t| t[0].texte.iter().map(|(k, v)| (k.clone(), platzhalter(v).unwrap_or_default())).collect::<HashMap<_, _>>());
    let mut texte = HashMap::new();
    let mut unbekannt = 0;
    for (k, wert) in obj {
        if k.starts_with('@') { continue; }
        let Some(s) = wert.as_str() else { return Err(Fehler::neu("langErrNotString", k.clone())) };
        if s.chars().count() > MAX_TEXT || s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
            return Err(Fehler::neu("langErrChars", k.clone()));
        }
        let Some(soll) = basis.get(k) else { unbekannt += 1; continue };
        if platzhalter(s).as_ref() != Some(soll) { return Err(Fehler::neu("langErrPlaceholder", k.clone())); }
        if !s.trim().is_empty() { texte.insert(k.clone(), s.to_string()); }
    }
    if texte.is_empty() { return Err(Fehler::neu("langErrEmpty", "")); }
    let name = texte.get("languageName").filter(|n| !n.trim().is_empty() && n.chars().count() <= 40).cloned()
        .unwrap_or_else(|| code.to_string());
    Ok(Datei { code: code.to_string(), name, texte, unbekannt })
}

/// Prüft eine Sprachdatei und übernimmt sie. Ergebnis: Sprachindex und Anzahl der übernommenen Texte.
pub fn laden(text: &str) -> Result<(usize, usize), Fehler> {
    let d = pruefen(text)?;
    Ok(uebernehmen(d))
}

fn uebernehmen(d: Datei) -> (usize, usize) {
    let mut t = sprachen().write().unwrap_or_else(|e| e.into_inner());
    let n = d.texte.len();
    let c = norm(&d.code);
    if let Some(i) = t.iter().position(|s| norm(&s.code) == c) {
        let s = &mut t[i];
        if d.texte.contains_key("languageName") { s.name = d.name; }
        s.texte.extend(d.texte);
        (i, n)
    } else {
        t.push(Sprache { code: d.code, name: d.name, texte: d.texte });
        (t.len() - 1, n)
    }
}

/// Lädt alle `*.arb`/`*.json` aus `dir` (alphabetisch). Ergebnis je Datei: Name und Erfolg bzw. Fehler.
pub fn ordner_laden(dir: &Path) -> Vec<(String, Result<(usize, usize), Fehler>)> {
    let mut dateien: Vec<_> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("arb") || x.eq_ignore_ascii_case("json"))).collect())
        .unwrap_or_default();
    dateien.sort();
    dateien.into_iter().map(|p| {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let r = match std::fs::metadata(&p) {
            Ok(m) if m.len() as usize > MAX_BYTES => Err(Fehler::neu("langErrTooLarge", format!("{} KB", MAX_BYTES / 1024))),
            _ => std::fs::read_to_string(&p).map_err(|e| Fehler::neu("langErrRead", e.to_string())).and_then(|t| laden(&t)),
        };
        (name, r)
    }).collect()
}

/// Prüft eine Datei, übernimmt sie und legt eine Kopie als `<kürzel>.arb` in `dir` ab, damit sie
/// beim nächsten Start wieder geladen wird. Ergebnis: Sprachindex und Anzahl der Texte.
pub fn laden_und_merken(text: &str, dir: &Path) -> Result<(usize, usize), Fehler> {
    let d = pruefen(text)?;
    let datei = dir.join(format!("{}.arb", d.code.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_', "")));
    std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&datei, text.trim_start_matches('\u{feff}')))
        .map_err(|e| Fehler::neu("langErrWrite", e.to_string()))?;
    Ok(uebernehmen(d))
}

/// Schlüssel der Grundsprache in der Reihenfolge der deutschen ARB-Datei.
pub fn schluessel() -> Vec<String> {
    let mut v = Vec::new();
    // Nur oberste Ebene (zwei Leerzeichen Einzug); tiefer eingerückt sind die Angaben in „@…“-Einträgen.
    for z in DE.lines() {
        if let Some(rest) = z.strip_prefix("  \"") {
            if let Some(e) = rest.find("\":") { let k = &rest[..e]; if !k.starts_with('@') { v.push(k.to_string()); } }
        }
    }
    v
}

/// Vorlage zum Übersetzen: alle Schlüssel mit englischem Text als Wert (zum Überschreiben) und
/// dem deutschen Text als Beschreibung, dazu die Platzhalter.
pub fn vorlage() -> String {
    let keys = schluessel();
    let mut s = String::from("{\n");
    let mut zeile = |k: &str, v: Value, letzte: bool| {
        s.push_str(&format!("  {}: {}{}\n", Value::String(k.to_string()), v, if letzte { "" } else { "," }));
    };
    zeile("@@locale", Value::String("xx".into()), false);
    zeile("@@x-anleitung", Value::String(tr("langTemplateNote", 1)), false);
    lesen(|t| {
        for (n, k) in keys.iter().enumerate() {
            let de = t[0].texte.get(k).cloned().unwrap_or_default();
            let en = t[1].texte.get(k).cloned().unwrap_or_else(|| de.clone());
            zeile(k, Value::String(if k == "languageName" { String::new() } else { en.clone() }), false);
            let mut meta = serde_json::Map::new();
            meta.insert("description".into(), Value::String(format!("Deutsch: {de}")));
            meta.insert("x-en".into(), Value::String(en));
            let ph = platzhalter(&de).unwrap_or_default();
            if !ph.is_empty() {
                meta.insert("placeholders".into(), Value::Object(ph.into_iter().map(|p| (p, Value::Object(Default::default()))).collect()));
            }
            zeile(&format!("@{k}"), Value::Object(meta), n + 1 == keys.len());
        }
    });
    s.push_str("}\n");
    s
}

fn find_close(s: &[char], open: usize) -> usize {
    let mut depth = 0;
    for (i, c) in s.iter().enumerate().skip(open) {
        if *c == '{' { depth += 1; }
        if *c == '}' { depth -= 1; if depth == 0 { return i; } }
    }
    s.len() - 1
}

pub fn format_icu(pattern: &str, args: &[(&str, &str)]) -> String {
    let s: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        if s[i] != '{' { out.push(s[i]); i += 1; continue; }
        let end = find_close(&s, i);
        let inner: String = s[i + 1..end].iter().collect();
        let parts: Vec<&str> = inner.splitn(3, ',').collect();
        let name = parts[0].trim();
        let val = args.iter().find(|(k, _)| *k == name).map(|(_, v)| *v).unwrap_or("");
        if parts.len() == 3 && parts[1].trim() == "plural" {
            let n: i64 = val.parse().unwrap_or(0);
            let body: Vec<char> = parts[2].chars().collect();
            let mut j = 0;
            let mut chosen: Option<String> = None;
            let mut other = String::new();
            while j < body.len() {
                if body[j].is_whitespace() { j += 1; continue; }
                let sel_start = j;
                while j < body.len() && body[j] != '{' { j += 1; }
                if j >= body.len() { break; }
                let sel: String = body[sel_start..j].iter().collect::<String>().trim().to_string();
                let e = find_close(&body, j);
                let text: String = body[j + 1..e].iter().collect();
                if sel == format!("={n}") && chosen.is_none() { chosen = Some(text.clone()); }
                if sel == "other" { other = text; }
                j = e + 1;
            }
            let txt = chosen.unwrap_or(other);
            out.push_str(&format_icu(&txt.replace('#', val), args));
        } else {
            out.push_str(val);
        }
        i = end + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datum_je_sprache() {
        let d = |kuerzel: &str| datum_aus_iso("2026-12-03T10:00:00", (0..LANGS.len()).find(|i| code(*i) == kuerzel).unwrap());
        assert_eq!([d("de"), d("en"), d("ja"), d("ko"), d("nl")], ["03.12.2026", "12/3/2026", "2026/12/3", "2026. 12. 3.", "03-12-2026"]);
        assert_eq!(datum_aus_iso("unbekannt", 0), "unbekannt");
    }

    /// Alle eingebauten Sprachen haben dieselben Schlüssel und je Schlüssel dieselben Platzhalter.
    #[test]
    fn sprachen_vollstaendig_und_platzhalter_gleich() {
        let de = texte_aus(DE);
        let mut fehler = Vec::new();
        for (name, txt) in LANGS.into_iter().zip(DATEIEN).skip(1) {
            let t = texte_aus(txt);
            for k in de.keys() { if !t.contains_key(k) { fehler.push(format!("{name}: fehlt {k}")); } }
            for k in t.keys() { if !de.contains_key(k) { fehler.push(format!("{name}: überzählig {k}")); } }
            for (k, v) in &t {
                let Some(d) = de.get(k) else { continue };
                let (a, b) = (platzhalter(d), platzhalter(v));
                if a.is_none() || a != b { fehler.push(format!("{name}: Platzhalter in {k}: de {a:?}, {name} {b:?}")); }
            }
        }
        fehler.sort();
        assert!(fehler.is_empty(), "{} Abweichungen:\n{}", fehler.len(), fehler.join("\n"));
    }

    /// Jede eingebaute Datei ist für sich gültig, mit @@locale und Sprachnamen, ohne doppelte Schlüssel.
    #[test]
    fn eingebaute_dateien_gueltig() {
        for (c, txt) in LANGS.into_iter().zip(DATEIEN) {
            let d = pruefen(txt).unwrap_or_else(|e| panic!("{c}: {e:?}"));
            assert_eq!(d.code, c);
            assert_eq!(d.unbekannt, 0, "{c}");
            assert!(!d.name.is_empty() && d.name != c, "{c}: languageName fehlt");
        }
        let k = schluessel();
        let mut doppelt: Vec<_> = k.iter().filter(|x| k.iter().filter(|y| y == x).count() > 1).collect();
        doppelt.dedup();
        assert!(doppelt.is_empty(), "doppelte Schlüssel in app_de.arb: {doppelt:?}");
    }

    #[test]
    fn platzhalter_erkannt() {
        let p = platzhalter("{n, plural, =0{keine} =1{ein {x}} other{# Einträge von {name}}}").unwrap();
        assert_eq!(p.into_iter().collect::<Vec<_>>(), vec!["n", "name", "x"]);
        assert!(platzhalter("offen {").is_none());
        assert!(platzhalter("zu }").is_none());
    }

    #[test]
    fn datei_laden_rueckfall_und_ablehnung() {
        // Neue Sprache: ein Text übersetzt, Rest fällt auf Englisch zurück.
        let (i, n) = laden(r#"{"@@locale": "sv", "languageName": "Svenska", "cancel": "Avbryt", "@cancel": {"description": "x"}, "gibtsnicht": "y"}"#).unwrap();
        assert_eq!(n, 2);
        assert_eq!(code(i), "sv");
        assert_eq!(tr("cancel", i), "Avbryt");
        assert_eq!(tr("save", i), tr("save", 1));
        assert!(namen().contains(&"Svenska".to_string()));
        assert_eq!(index("sv_SE"), Some(i));
        assert_eq!(index("es-PE"), Some(2));
        // Gleiches Kürzel wie eine vorhandene Sprache: nur ergänzen, keine neue Sprache.
        let vorher = anzahl();
        let (j, _) = laden(r#"{"@@locale": "sv", "save": "Spara"}"#).unwrap();
        assert_eq!((j, anzahl()), (i, vorher));
        assert_eq!(tr("cancel", i), "Avbryt");
        assert_eq!(tr("save", i), "Spara");
        // Ablehnungen
        let err = |s: &str| pruefen(s).unwrap_err().key;
        assert_eq!(err("kein json"), "langErrJson");
        assert_eq!(err(r#"["a"]"#), "langErrJson");
        assert_eq!(err(r#"{"cancel": "x"}"#), "langErrLocale");
        assert_eq!(err(r#"{"@@locale": "Französisch", "cancel": "x"}"#), "langErrLocale");
        assert_eq!(err(r#"{"@@locale": "sv", "cancel": 3}"#), "langErrNotString");
        assert_eq!(err(r#"{"@@locale": "sv", "cancel": {"a": "b"}}"#), "langErrNotString");
        assert_eq!(err(r#"{"@@locale": "sv", "cancel": "a\u0007b"}"#), "langErrChars");
        assert_eq!(err(r#"{"@@locale": "sv", "unknown": "x"}"#), "langErrEmpty");
        assert_eq!(err(&format!(r#"{{"@@locale": "sv", "cancel": "{}"}}"#, "x".repeat(MAX_BYTES))), "langErrTooLarge");
        // Platzhalter: fehlend, umbenannt, zusätzlich, Klammer offen
        let k = schluessel().into_iter().find(|k| platzhalter(&tr(k, 0)).is_some_and(|p| p.len() == 1)).unwrap();
        let p = platzhalter(&tr(&k, 0)).unwrap().into_iter().next().unwrap();
        for falsch in ["ohne".to_string(), "{anders}".to_string(), format!("{{{p}}} {{mehr}}"), format!("{{{p}")] {
            assert_eq!(err(&serde_json::json!({"@@locale": "sv", &k: falsch}).to_string()), "langErrPlaceholder", "{k}: {falsch}");
        }
        assert!(pruefen(&serde_json::json!({"@@locale": "sv", &k: format!("… {{{p}}} …")}).to_string()).is_ok());
        // Fehlermeldungen sind übersetzt und nennen die Einzelheit.
        let f = pruefen(r#"{"@@locale": "sv", "cancel": 3}"#).unwrap_err();
        assert!(has(f.key) && f.text(0).contains("cancel"), "{}", f.text(0));
    }

    /// Die Vorlage ist selbst eine gültige Sprachdatei (nach Eintragen eines Kürzels) mit allen Schlüsseln.
    #[test]
    fn vorlage_vollstaendig() {
        let v = vorlage();
        let j: Value = serde_json::from_str(&v).unwrap();
        let o = j.as_object().unwrap();
        for k in schluessel() { assert!(o.contains_key(&k) && o.contains_key(&format!("@{k}")), "{k}"); }
        assert_eq!(schluessel().len(), texte_aus(DE).len());
        let d = pruefen(&v.replacen("\"xx\"", "\"pt-BR\"", 1)).unwrap();
        assert_eq!(d.unbekannt, 0);
        assert_eq!(d.code, "pt-BR");
    }

    /// Kein Text enthält einen ausgeschriebenen Rückstrich-n statt eines Zeilenumbruchs; alle Sprachen haben dieselben Schlüssel.
    #[test]
    fn texte_sauber() {
        for (n, t) in LANGS.into_iter().zip(DATEIEN) {
            let j: Value = serde_json::from_str(t).unwrap();
            for (k, v) in j.as_object().unwrap().iter().filter(|(k, _)| !k.starts_with('@')) {
                let v = v.as_str().unwrap();
                assert!(!v.contains("\\n") && !v.contains("\\t"), "{n}: {k}");
                assert!(!v.trim().is_empty(), "{n}: {k} leer");
            }
            assert_eq!(texte_aus(t).len(), texte_aus(DE).len(), "{n}");
        }
    }
}

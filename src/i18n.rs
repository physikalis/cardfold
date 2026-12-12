//! Übersetzungen: dieselben ARB-Dateien wie die Flutter-Fassung (de, en, es),
//! mit einer kleinen ICU-Auswertung für {name} und {n, plural, =0{…} =1{…} other{…}}.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

pub const LANGS: [&str; 3] = ["de", "en", "es"];
/// Name jeder Sprache in ihr selbst, in derselben Reihenfolge wie LANGS (für das Auswahlmenü).
pub const LANG_NAMES: [&str; 3] = ["Deutsch", "English", "Español"];

fn tables() -> &'static [HashMap<String, String>; 3] {
    static T: OnceLock<[HashMap<String, String>; 3]> = OnceLock::new();
    T.get_or_init(|| {
        let load = |s: &str| -> HashMap<String, String> {
            serde_json::from_str::<Value>(s).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default()
                .into_iter().filter(|(k, _)| !k.starts_with('@')).filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect()
        };
        [load(include_str!("../data/l10n/app_de.arb")), load(include_str!("../data/l10n/app_en.arb")), load(include_str!("../data/l10n/app_es.arb"))]
    })
}

/// Sprache 0 = de, 1 = en, 2 = es.
pub fn tr(key: &str, lang: usize) -> String {
    let t = tables();
    t[lang.min(2)].get(key).or_else(|| t[0].get(key)).cloned().unwrap_or_else(|| key.to_string())
}

/// Übersetzung mit Platzhaltern.
pub fn trf(key: &str, lang: usize, args: &[(&str, &str)]) -> String { format_icu(&tr(key, lang), args) }

/// Hat die Tabelle diesen Schlüssel?
pub fn has(key: &str) -> bool { tables()[0].contains_key(key) }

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

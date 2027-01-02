//! Merkdaten je Tresor (`files/tresormerker.json`) und die Frage, welcher Tresor gerade gilt.
//!
//! Jeder Tresor ist unabhängig: Erinnerung an das Hauptpasswort, letzte Nutzung, Fingerabdruck (bio.rs), Ablauftermine
//! (`faellig.json`) und Entwurf (entwurf_handy.rs) hängen am Dateinamen des Tresors, nie an „dem“ Tresor.
//!
//! * `aktuell`: zuletzt wirklich geöffneter Tresor; er steht beim nächsten Start auf dem Sperrbildschirm.
//! * Ausgewählt ist ein anderer nur, bis er geöffnet oder die App beendet ist (`GEWAEHLT`).
//! * `ausfuellen`: Tresor für das automatische Ausfüllen; ändert sich nur über „Tresore verwalten“.

use crate::ablauf;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

const DATEI: &str = "tresormerker.json";
const AKTUELL: &str = "aktuell";
const AUSFUELLEN: &str = "ausfuellen";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Merker {
    /// Nächste Erinnerung an das Hauptpasswort (ms) und Stufe in `REMINDER_DAYS`
    pub naechste: Option<i64>,
    pub stufe: usize,
    /// Zuletzt entsperrt (ms)
    pub benutzt: i64,
    /// Aus einer Sicherung geöffnet: Beim ersten Entsperren wird der Abgleich gelöst, sonst käme der neue Stand gleich zurück.
    pub kopie: bool,
}

/// Lesen, Ändern und Schreiben gehören zusammen; Entsperren läuft in einem eigenen Faden.
static SPERRE: std::sync::Mutex<()> = std::sync::Mutex::new(());

thread_local! { static GEWAEHLT: RefCell<Option<String>> = const { RefCell::new(None) }; }

/// Dateiname als Kennung des Tresors.
pub fn name(p: &Path) -> String { p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default() }

fn alle(dir: &Path) -> Map<String, Value> {
    std::fs::read(dir.join(DATEI)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Erst daneben schreiben, dann umbenennen: Bricht die App ab, bleibt die alte Datei ganz.
pub fn ersetzen(datei: &Path, inhalt: &[u8]) -> std::io::Result<()> {
    let neu = datei.with_extension("neu");
    std::fs::write(&neu, inhalt)?;
    std::fs::rename(&neu, datei)
}

pub fn von(dir: &Path, tresor: &Path) -> Merker {
    let m = alle(dir);
    let Some(j) = m.get(&name(tresor)) else { return Merker::default() };
    Merker { naechste: j["erinnerungNaechste"].as_i64(), stufe: j["erinnerungStufe"].as_u64().unwrap_or(0) as usize,
             benutzt: j["benutzt"].as_i64().unwrap_or(0), kopie: j["kopie"].as_bool().unwrap_or(false) }
}

pub fn aendern(dir: &Path, tresor: &Path, f: impl FnOnce(&mut Merker)) {
    let _g = SPERRE.lock().unwrap_or_else(|e| e.into_inner());
    let mut m = von(dir, tresor);
    f(&mut m);
    let mut a = alle(dir);
    a.insert(name(tresor), json!({"erinnerungNaechste": m.naechste, "erinnerungStufe": m.stufe, "benutzt": m.benutzt, "kopie": m.kopie}));
    let _ = ersetzen(&dir.join(DATEI), Value::Object(a).to_string().as_bytes());
}

/// Tresor entfernt: seine Merkdaten und Ablauftermine löschen, die der anderen bleiben.
pub fn vergessen(dir: &Path, tresor: &Path) {
    let n = name(tresor);
    {
        let _g = SPERRE.lock().unwrap_or_else(|e| e.into_inner());
        let mut a = alle(dir);
        if a.remove(&n).is_some() { let _ = ersetzen(&dir.join(DATEI), Value::Object(a).to_string().as_bytes()); }
    }
    faellig_setzen(dir, tresor, None);
    GEWAEHLT.with(|g| { let mut g = g.borrow_mut(); if g.as_deref() == Some(n.as_str()) { *g = None; } });
    for d in [AKTUELL, AUSFUELLEN] { if lesen(dir, d).as_deref() == Some(n.as_str()) { let _ = std::fs::remove_file(dir.join(d)); } }
}

/// Ablauftermine eines Tresors in `faellig.json` ersetzen (`None` = entfernen); `true`, wenn sich die Datei ändert.
pub fn faellig_setzen(dir: &Path, tresor: &Path, termine: Option<Value>) -> bool {
    let p = dir.join("faellig.json");
    let alt = std::fs::read_to_string(&p).unwrap_or_default();
    let neu = ablauf::faellig_mit(&alt, &name(tresor), termine);
    neu != alt && ersetzen(&p, neu.as_bytes()).is_ok()
}

/// Beim Start einmal: Merkdaten älterer Fassungen (eine Erinnerung, eine Liste der Ablauftermine, ein Tresor) übernehmen.
pub fn start(dir: &Path) {
    if dir.join(DATEI).exists() { return; }
    let alt: Value = std::fs::read(dir.join("einstellungen.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let j = json!({"erinnerungNaechste": alt["reminderNext"].as_i64(), "erinnerungStufe": alt["reminderStage"].as_u64().unwrap_or(0), "benutzt": 0});
    let a: Map<String, Value> = crate::vault_files(dir).iter().map(|p| (name(p), j.clone())).collect();
    if let Some(cur) = vault_path(dir) {
        let termine: Value = std::fs::read(dir.join("faellig.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if termine["eintraege"].is_array() { faellig_setzen(dir, &cur, Some(termine)); }
        // iPhone und iPad: Die Ablage gehörte schon bisher einem bestimmten Tresor.
        let apple = lesen(dir, "autofill-tresor").filter(|n| dir.join(n).exists());
        let _ = std::fs::write(dir.join(AUSFUELLEN), apple.unwrap_or_else(|| name(&cur)));
    }
    let _ = ersetzen(&dir.join(DATEI), Value::Object(a).to_string().as_bytes());
}

// ---- Welcher Tresor? -----------------------------------------------------------------------------

fn lesen(dir: &Path, datei: &str) -> Option<String> { std::fs::read_to_string(dir.join(datei)).ok().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) }

fn vorhanden(dir: &Path, n: Option<String>) -> Option<PathBuf> { n.map(|n| dir.join(n)).filter(|p| p.is_file()) }

/// Zuletzt geöffneter Tresor, sonst der zuletzt benutzte, sonst der erste nach Namen.
fn zuletzt(dir: &Path) -> Option<PathBuf> {
    vorhanden(dir, lesen(dir, AKTUELL)).or_else(|| {
        let v = crate::vault_files(dir);
        let neuster = v.iter().map(|p| (von(dir, p).benutzt, p)).filter(|x| x.0 > 0).max_by_key(|x| x.0).map(|x| x.1.clone());
        neuster.or_else(|| v.into_iter().next())
    })
}

/// Tresor des Sperrbildschirms: der ausgewählte, sonst der zuletzt geöffnete.
pub fn vault_path(dir: &Path) -> Option<PathBuf> { vorhanden(dir, GEWAEHLT.with(|g| g.borrow().clone())).or_else(|| zuletzt(dir)) }

/// Auf dem Sperrbildschirm auswählen; gemerkt wird der Tresor erst, wenn er sich öffnen lässt.
pub fn auswaehlen(tresor: &Path) { GEWAEHLT.with(|g| *g.borrow_mut() = Some(name(tresor))); }

/// Tresor ist offen: für den nächsten Start merken. Der erste Tresor ist zugleich der zum Ausfüllen.
pub fn geoeffnet(dir: &Path, tresor: &Path) {
    let n = name(tresor);
    GEWAEHLT.with(|g| *g.borrow_mut() = None);
    if lesen(dir, AKTUELL).as_deref() != Some(n.as_str()) { let _ = std::fs::write(dir.join(AKTUELL), &n); }
    if vorhanden(dir, lesen(dir, AUSFUELLEN)).is_none() { zum_ausfuellen(dir, tresor); }
}

/// Tresor für das automatische Ausfüllen (auch im Autofill-Dienst ohne Oberfläche).
pub fn ausfuell_tresor(dir: &Path) -> Option<PathBuf> { vorhanden(dir, lesen(dir, AUSFUELLEN)).or_else(|| zuletzt(dir)) }

pub fn zum_ausfuellen(dir: &Path, tresor: &Path) { let _ = std::fs::write(dir.join(AUSFUELLEN), name(tresor)); }

#[cfg(test)]
mod tests {
    use super::*;

    fn ordner(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cardfold-merker-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn alte_merkdaten_gelten_weiter() {
        let d = ordner("alt");
        for n in ["A.kdbx", "B.kdbx"] { std::fs::write(d.join(n), b"x").unwrap(); }
        std::fs::write(d.join("aktuell"), "B.kdbx").unwrap();
        std::fs::write(d.join("einstellungen.json"), r#"{"reminderNext":42,"reminderStage":2}"#).unwrap();
        std::fs::write(d.join("faellig.json"), r#"{"eintraege":[{"ab":"2027-01-10"}]}"#).unwrap();
        start(&d);
        for n in ["A.kdbx", "B.kdbx"] { assert_eq!((von(&d, &d.join(n)).naechste, von(&d, &d.join(n)).stufe), (Some(42), 2)); }
        assert_eq!(ausfuell_tresor(&d), Some(d.join("B.kdbx")));
        let t = std::fs::read_to_string(d.join("faellig.json")).unwrap();
        assert_eq!((ablauf::faellig_liste(&t, Some("B.kdbx")).len(), ablauf::faellig_liste(&t, Some("A.kdbx")).len()), (1, 0));
        // Ein zweiter Start ändert nichts mehr
        aendern(&d, &d.join("A.kdbx"), |m| m.naechste = Some(7));
        start(&d);
        assert_eq!(von(&d, &d.join("A.kdbx")).naechste, Some(7));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn zweiter_tresor_aendert_am_ersten_nichts() {
        let d = ordner("zwei");
        let (a, b) = (d.join("A.kdbx"), d.join("B.kdbx"));
        std::fs::write(&a, b"x").unwrap();
        start(&d);
        geoeffnet(&d, &a);
        aendern(&d, &a, |m| { m.naechste = Some(1); m.benutzt = 5; });
        faellig_setzen(&d, &a, Some(json!({"eintraege": [{"ab": "2027-01-10"}]})));
        let vorher = von(&d, &a);
        // Auswählen allein merkt sich nichts
        std::fs::write(&b, b"x").unwrap();
        auswaehlen(&b);
        assert_eq!((vault_path(&d), lesen(&d, AKTUELL).as_deref()), (Some(b.clone()), Some("A.kdbx")));
        geoeffnet(&d, &b);
        aendern(&d, &b, |m| { m.naechste = Some(99); m.benutzt = 9; });
        faellig_setzen(&d, &b, Some(json!({"eintraege": []})));
        assert_eq!((von(&d, &a), ausfuell_tresor(&d)), (vorher.clone(), Some(a.clone())));
        // Löschen des zweiten: der erste ist wieder da, wie er war
        std::fs::remove_file(&b).unwrap();
        vergessen(&d, &b);
        assert_eq!((vault_path(&d), von(&d, &a)), (Some(a.clone()), vorher));
        assert_eq!(ablauf::faellig_liste(&std::fs::read_to_string(d.join("faellig.json")).unwrap(), None).len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}

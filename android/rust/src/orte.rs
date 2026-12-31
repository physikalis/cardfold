//! Speicherort der Tresore auf dem Handy.
//!
//! Jeder Tresor hat eine Arbeitskopie im geschützten App-Speicher (`files/<Name>.kdbx`); mit ihr arbeiten
//! App und Autofill-Dienst, auch ohne Netz. Zusätzlich lässt sich ein Speicherort frei wählen
//! (Android-Dateiauswahl: Ordner auf dem Gerät, SD-Karte, Google Drive, Nextcloud, OneDrive …). Dann gilt:
//!
//! * Nach jedem Speichern wird die Datei dorthin geschrieben (`nach_speichern`).
//! * Vor dem Entsperren wird der Speicherort gelesen (`holen`): Hat sich nur dort etwas geändert, ersetzt
//!   er die Arbeitskopie; haben sich beide geändert (z. B. am PC über die Cloud und hier), werden beide
//!   Fassungen nach dem Entsperren zusammengeführt wie bei der Synchronisation.
//!
//! Die Verknüpfungen stehen in `files/orte.json`: Dateiname → { uri, anzeige, stand, zeit }.
//! `stand` ist die SHA-256-Prüfsumme der Fassung, die zuletzt mit dem Speicherort abgeglichen war.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[cfg_attr(target_os = "ios", allow(unused_imports))]
use jni::objects::{JByteArray, JObject, JValue};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ort {
    pub uri: String,
    /// Für die Anzeige: Anbieter und Dateiname, z. B. „Google Drive · Mein Tresor.kdbx“.
    pub anzeige: String,
    /// SHA-256 der zuletzt abgeglichenen Fassung (hex).
    pub stand: String,
    /// Zeitpunkt des letzten Abgleichs („17.12.2026 12:53“).
    pub zeit: String,
    /// Letzter Fehler beim Schreiben (leer = in Ordnung).
    pub fehler: String,
}

fn datei(dir: &Path) -> PathBuf { dir.join("orte.json") }

pub fn alle(dir: &Path) -> BTreeMap<String, Ort> {
    let v: Value = std::fs::read(datei(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let t = |o: &Value, k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    v.as_object().map(|m| m.iter().filter(|(_, o)| !t(o, "uri").is_empty())
        .map(|(k, o)| (k.clone(), Ort { uri: t(o, "uri"), anzeige: t(o, "anzeige"), stand: t(o, "stand"), zeit: t(o, "zeit"), fehler: t(o, "fehler") })).collect())
        .unwrap_or_default()
}

fn schreiben(dir: &Path, m: &BTreeMap<String, Ort>) {
    let v: serde_json::Map<String, Value> = m.iter().map(|(k, o)| (k.clone(), json!({"uri": o.uri, "anzeige": o.anzeige, "stand": o.stand, "zeit": o.zeit, "fehler": o.fehler}))).collect();
    if let Ok(t) = serde_json::to_vec_pretty(&Value::Object(v)) {
        let tmp = dir.join("orte.json.tmp");
        if std::fs::write(&tmp, t).is_ok() { let _ = std::fs::rename(&tmp, datei(dir)); }
    }
}

fn name_von(p: &Path) -> String { p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default() }

pub fn von(dir: &Path, vault: &Path) -> Option<Ort> { alle(dir).remove(&name_von(vault)) }

pub fn hash(b: &[u8]) -> String { Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect() }

fn jetzt() -> String { chrono::Local::now().format("%d.%m.%Y %H:%M").to_string() }

/// Verknüpfung setzen bzw. ersetzen (nach „Speicherort wählen“ oder „Datei öffnen“).
pub fn verknuepfen(dir: &Path, vault: &Path, uri: &str, anzeige: &str, stand: &str) {
    let mut m = alle(dir);
    if let Some(alt) = m.get(&name_von(vault)) { if alt.uri != uri { freigeben(&alt.uri); } }
    m.insert(name_von(vault), Ort { uri: uri.into(), anzeige: anzeige.into(), stand: stand.into(), zeit: jetzt(), fehler: String::new() });
    schreiben(dir, &m);
}

/// Verknüpfung lösen („Nur auf diesem Gerät“); die Datei am Speicherort bleibt unverändert.
pub fn loesen(dir: &Path, vault: &Path) {
    let mut m = alle(dir);
    if let Some(o) = m.remove(&name_von(vault)) { freigeben(&o.uri); }
    schreiben(dir, &m);
}

/// Umbenennen der Arbeitskopie: Verknüpfung mitnehmen.
pub fn umbenennen(dir: &Path, alt: &Path, neu: &Path) {
    let mut m = alle(dir);
    if let Some(o) = m.remove(&name_von(alt)) { m.insert(name_von(neu), o); schreiben(dir, &m); }
}

fn merken(dir: &Path, vault: &Path, f: impl FnOnce(&mut Ort)) {
    let mut m = alle(dir);
    if let Some(o) = m.get_mut(&name_von(vault)) { f(o); schreiben(dir, &m); }
}

// ---- Zugriff über die Activity (ContentResolver) -------------------------------------------------

/// Datei am Speicherort lesen; `None`, wenn nicht erreichbar (keine Berechtigung, offline, gelöscht).
pub fn lesen(uri: &str) -> Option<Vec<u8>> {
    #[cfg(target_os = "ios")]
    return super::ios::ort_lesen(uri);
    #[cfg(not(target_os = "ios"))]
    super::with_activity(|env, act| {
        let s = env.new_string(uri)?;
        let r = env.call_method(act, "ortLesen", "(Ljava/lang/String;)[B", &[JValue::Object(&s)])?.l()?;
        if r.is_null() { return Ok(None); }
        let arr = JByteArray::from(r);
        Ok(Some(env.convert_byte_array(&arr)?))
    }).flatten()
}

/// Datei am Speicherort ersetzen; `true` bei Erfolg.
pub fn schreiben_nach(uri: &str, b: &[u8]) -> bool {
    #[cfg(test)]
    if let Some(p) = uri.strip_prefix("datei:") { return std::fs::write(p, b).is_ok(); }
    #[cfg(target_os = "ios")]
    return super::ios::ort_schreiben(uri, b);
    #[cfg(not(target_os = "ios"))]
    super::with_activity(|env, act| {
        let s = env.new_string(uri)?;
        let arr = env.byte_array_from_slice(b)?;
        env.call_method(act, "ortSchreiben", "(Ljava/lang/String;[B)Z", &[JValue::Object(&s), JValue::Object(&JObject::from(arr))])?.z()
    }).unwrap_or(false)
}

fn freigeben(uri: &str) { super::call_void_str("ortFreigeben", uri); }

/// Android-Dateiauswahl öffnen: `modus` = „oeffnen“ (vorhandene Tresordatei), „ort“ (neuer Speicherort
/// für den gewählten Tresor) oder „kopie“ (Kopie speichern unter); `name` = vorgeschlagener Dateiname,
/// `tresor` = Arbeitskopie (iOS legt die neue Datei gleich mit ihrem Inhalt an).
pub fn waehlen(modus: &str, name: &str, tresor: Option<&Path>) {
    // Android schreibt erst nach der Auswahl (`schreiben_nach`) und braucht den Inhalt hier nicht.
    let inhalt = if cfg!(target_os = "ios") { tresor.and_then(|p| std::fs::read(p).ok()).unwrap_or_default() } else { vec![] };
    fragen(modus, name, &inhalt);
}

/// Eine Datei aus dem Tresor über „Speichern unter“ ausgeben (Anhang); weiter in `anhang::ausgegeben`.
pub fn ausgeben(name: &str, inhalt: &[u8]) { fragen("anhang", name, inhalt); }

fn fragen(modus: &str, name: &str, inhalt: &[u8]) {
    #[cfg(target_os = "ios")]
    super::ios::ort_waehlen(modus, name, inhalt);
    #[cfg(not(target_os = "ios"))]
    let _ = inhalt;
    super::with_activity(|env, act| {
        let m = env.new_string(modus)?;
        let n = env.new_string(name)?;
        env.call_method(act, "ortWaehlen", "(Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&m), JValue::Object(&n)])?;
        Ok(())
    });
}

// ---- Abgleich ------------------------------------------------------------------------------------

/// Ergebnis von `holen` vor dem Entsperren.
#[derive(Debug, Default)]
pub struct Geholt {
    /// Beide Seiten geändert: diese Fassung nach dem Entsperren einarbeiten.
    pub zusammenfuehren: Option<Vec<u8>>,
    /// Hinweis für die Statuszeile (leer = nichts zu sagen).
    pub hinweis: String,
    /// Hier geändert, Speicherort unverändert: nach dem Entsperren hochladen.
    pub hochladen: bool,
    /// Arbeitskopie durch die neuere Fassung vom Speicherort ersetzt (geöffneten Tresor neu laden).
    pub ersetzt: bool,
}

/// Speicherort lesen und die Arbeitskopie danach richten. Läuft im Hintergrundfaden.
pub fn holen(dir: &Path, vault: &Path) -> Geholt {
    let Some(o) = von(dir, vault) else { return Geholt::default() };
    let Some(fern) = lesen(&o.uri) else {
        return Geholt { hinweis: super::trf("andOrtUnreachable", &[("place", &o.anzeige)]), ..Default::default() };
    };
    let hf = hash(&fern);
    let lokal = std::fs::read(vault).unwrap_or_default();
    let hl = hash(&lokal);
    if hf == hl {
        if o.stand != hf { merken(dir, vault, |x| { x.stand = hf; x.zeit = jetzt(); }); }
        return Geholt::default();
    }
    if hf == o.stand {
        // Nur hier geändert (z. B. Speichern ohne Netz): nachholen.
        return Geholt { hochladen: true, ..Default::default() };
    }
    if hl == o.stand || lokal.is_empty() {
        // Nur am Speicherort geändert: Arbeitskopie ersetzen (vorher sichern wie beim Speichern).
        let tmp = vault.with_extension("kdbx.cardfold-tmp");
        if std::fs::write(&tmp, &fern).is_ok() && std::fs::rename(&tmp, vault).is_ok() {
            merken(dir, vault, |x| { x.stand = hf; x.zeit = jetzt(); x.fehler.clear(); });
            return Geholt { hinweis: super::trf("andOrtNewer", &[("place", &o.anzeige)]), ersetzt: true, ..Default::default() };
        }
        return Geholt { hinweis: super::tr("andOrtNewerFailed"), ..Default::default() };
    }
    Geholt { zusammenfuehren: Some(fern), hinweis: super::trf("andOrtMerged", &[("place", &o.anzeige)]), hochladen: true, ersetzt: false }
}

static SCHREIBEN: Mutex<()> = Mutex::new(());

/// Arbeitskopie an den Speicherort schreiben (nach jedem Speichern; auch aus Hintergrundfäden).
pub fn hochladen(dir: &Path, vault: &Path) -> Result<(), String> {
    let Some(o) = von(dir, vault) else { return Ok(()) };
    let _g = SCHREIBEN.lock().unwrap_or_else(|e| e.into_inner());
    let b = std::fs::read(vault).map_err(|e| e.to_string())?;
    let h = hash(&b);
    if h == o.stand && o.fehler.is_empty() { return Ok(()); }
    if schreiben_nach(&o.uri, &b) {
        merken(dir, vault, |x| { x.stand = h; x.zeit = jetzt(); x.fehler.clear(); });
        Ok(())
    } else {
        let f = super::trf("andOrtSaveFailed", &[("place", &o.anzeige)]);
        merken(dir, vault, |x| x.fehler = f.clone());
        Err(f)
    }
}

/// Wird nach jedem `Vault::save` aufgerufen (siehe `vault::NACH_SPEICHERN`): im Hintergrund hochladen.
pub fn nach_speichern(vault: &Path) {
    let Some(dir) = vault.parent().map(Path::to_path_buf) else { return };
    if von(&dir, vault).is_none() { return; }
    let vault = vault.to_path_buf();
    std::thread::spawn(move || {
        if let Err(f) = hochladen(&dir, &vault) {
            log::warn!("Speicherort: {f}");
            let _ = slint::invoke_from_event_loop(move || super::flash(f));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verknuepfung_speichern_und_umbenennen() {
        let d = std::env::temp_dir().join(format!("cardfold-orte-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let v = d.join("Mein Tresor.kdbx");
        verknuepfen(&d, &v, "content://beispiel/1", "Beispiel · Mein Tresor.kdbx", "abc");
        assert_eq!(von(&d, &v).unwrap().anzeige, "Beispiel · Mein Tresor.kdbx");
        let n = d.join("Neu.kdbx");
        umbenennen(&d, &v, &n);
        assert!(von(&d, &v).is_none());
        assert_eq!(von(&d, &n).unwrap().uri, "content://beispiel/1");
        assert_eq!(hash(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let _ = std::fs::remove_dir_all(&d);
    }
}

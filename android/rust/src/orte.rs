//! Speicherort der Tresore auf dem Handy.
//!
//! Jeder Tresor hat eine Arbeitskopie im geschützten App-Speicher (`files/<Name>.kdbx`); mit ihr arbeiten
//! App und Autofill-Dienst, auch ohne Netz. Zusätzlich lässt sich ein Speicherort frei wählen
//! (Android-Dateiauswahl: Ordner auf dem Gerät, SD-Karte, Google Drive, Nextcloud, OneDrive …). Dann gilt:
//!
//! * Nach jedem Speichern wird die Datei dorthin geschrieben (`nach_speichern`). Vorher wird der Speicherort gelesen:
//!   Liegt dort eine Fassung mit Änderungen, die hier fehlen, wird sie erst eingearbeitet und nie überschrieben.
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
use jni::objects::{JByteArray, JClass, JObject, JString, JValue};
use jni::sys::jstring;
use jni::JNIEnv;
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

fn jetzt() -> String { chrono::Local::now().format(&super::mit_uhrzeit("%H:%M")).to_string() }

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

/// Ein Cloud-Anbieter ohne Netz kann beliebig lange nicht antworten; danach gilt der Speicherort als nicht erreichbar.
fn mit_frist<T: Send + 'static>(sekunden: u64, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || { let _ = tx.send(f()); });
    rx.recv_timeout(std::time::Duration::from_secs(sekunden)).ok()
}

/// Datei am Speicherort lesen; `None`, wenn nicht erreichbar (keine Berechtigung, offline, gelöscht).
pub fn lesen(uri: &str) -> Option<Vec<u8>> {
    let u = uri.to_string();
    mit_frist(20, move || lesen_sofort(&u)).flatten()
}

fn lesen_sofort(uri: &str) -> Option<Vec<u8>> {
    #[cfg(test)]
    if let Some(p) = uri.strip_prefix("datei:") { return std::fs::read(p).ok(); }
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
    let (u, b) = (uri.to_string(), b.to_vec());
    mit_frist(60, move || schreiben_sofort(&u, &b)).unwrap_or(false)
}

fn schreiben_sofort(uri: &str, b: &[u8]) -> bool {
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

/// Ist das eine vollständige KDBX-Datei? Eine halb hochgeladene Fassung darf die Arbeitskopie nie ersetzen
/// (KDBX 4 endet mit einem leeren Block, dessen Länge 0 die letzten vier Bytes sind).
pub fn vollstaendig(b: &[u8]) -> bool {
    ist_kdbx(b) && b.len() > 12 && (b[10] < 4 || b.ends_with(&[0; 4]))
}

pub fn ist_kdbx(b: &[u8]) -> bool { b.starts_with(&[0x03, 0xd9, 0xa2, 0x9a]) }

/// Was mit der Arbeitskopie geschehen muss, wenn am Speicherort `fern` liegt.
#[derive(Debug, PartialEq)]
enum Lage { Gleich, /** nur hier geändert */ Hochladen, /** nur dort geändert */ Ersetzen, /** beide geändert */ Beide }

fn lage(stand: &str, fern: &[u8], lokal: &[u8]) -> Lage {
    let (hf, hl) = (hash(fern), hash(lokal));
    if hf == hl { Lage::Gleich }
    else if fern.is_empty() || hf == stand { Lage::Hochladen }
    else if hl == stand || lokal.is_empty() { Lage::Ersetzen }
    else { Lage::Beide }
}

fn abgeglichen(dir: &Path, vault: &Path, stand: String) {
    merken(dir, vault, |x| { x.stand = stand; x.zeit = jetzt(); x.fehler.clear(); });
}

/// Speicherort lesen und die Arbeitskopie danach richten. Läuft im Hintergrundfaden.
pub fn holen(dir: &Path, vault: &Path) -> Geholt {
    let Some(o) = von(dir, vault) else { return Geholt::default() };
    match lesen(&o.uri) {
        Some(fern) => uebernehmen(dir, vault, &o, fern),
        None => Geholt { hinweis: super::trf("andOrtUnreachable", &[("place", &o.anzeige)]), ..Default::default() },
    }
}

fn uebernehmen(dir: &Path, vault: &Path, o: &Ort, fern: Vec<u8>) -> Geholt {
    let lokal = std::fs::read(vault).unwrap_or_default();
    let l = lage(&o.stand, &fern, &lokal);
    if matches!(l, Lage::Ersetzen | Lage::Beide) && !vollstaendig(&fern) {
        return Geholt { hinweis: super::tr("andOrtNewerFailed"), ..Default::default() };
    }
    match l {
        Lage::Gleich => {
            if o.stand != hash(&fern) || !o.fehler.is_empty() { abgeglichen(dir, vault, hash(&fern)); }
            Geholt::default()
        }
        Lage::Hochladen => Geholt { hochladen: true, ..Default::default() },
        Lage::Ersetzen => {
            let tmp = vault.with_extension("kdbx.cardfold-tmp");
            // Die bisherige Fassung bleibt als Sicherung erhalten, wie beim Speichern.
            let ok = (lokal.is_empty() || sichern(vault, &lokal).is_ok()) && std::fs::write(&tmp, &fern).is_ok() && std::fs::rename(&tmp, vault).is_ok();
            if !ok { return Geholt { hinweis: super::tr("andOrtNewerFailed"), ..Default::default() }; }
            abgeglichen(dir, vault, hash(&fern));
            Geholt { hinweis: super::trf("andOrtNewer", &[("place", &o.anzeige)]), ersetzt: true, ..Default::default() }
        }
        Lage::Beide => Geholt { zusammenfuehren: Some(fern), ..Default::default() },
    }
}

fn sichern(vault: &Path, inhalt: &[u8]) -> std::io::Result<()> {
    let d = super::vault::backup_dir_for(vault, None);
    std::fs::create_dir_all(&d)?;
    std::fs::write(d.join(format!("{}.kdbx", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S-%3f"))), inhalt)
}

static SCHREIBEN: Mutex<()> = Mutex::new(());

/// Arbeitskopie an den Speicherort schreiben. `Some` = dort liegt eine Fassung mit Änderungen, die hier fehlen: nichts
/// geschrieben, sie muss erst eingearbeitet werden. Läuft im Hintergrundfaden.
pub fn hochladen(dir: &Path, vault: &Path) -> Result<Option<Vec<u8>>, String> {
    let _g = SCHREIBEN.lock().unwrap_or_else(|e| e.into_inner());
    let Some(o) = von(dir, vault) else { return Ok(None) };
    let fehler = || {
        let f = super::trf("andOrtSaveFailed", &[("place", &o.anzeige)]);
        merken(dir, vault, |x| x.fehler = f.clone());
        f
    };
    let Some(fern) = lesen(&o.uri) else { return Err(fehler()) };
    let b = std::fs::read(vault).map_err(|e| e.to_string())?;
    match lage(&o.stand, &fern, &b) {
        Lage::Gleich => abgeglichen(dir, vault, hash(&b)),
        Lage::Hochladen => if schreiben_nach(&o.uri, &b) { abgeglichen(dir, vault, hash(&b)) } else { return Err(fehler()) },
        Lage::Ersetzen | Lage::Beide => return Ok(Some(fern)),
    }
    Ok(None)
}

/// Fassung vom Speicherort in einen geöffneten Tresor einarbeiten; sie gilt danach als abgeglichen und darf ersetzt werden.
/// `frueher`: bisheriges Hauptpasswort, falls es gerade geändert wurde.
pub fn einarbeiten(dir: &Path, v: &mut super::vault::Vault, fern: &[u8], pw: &str, frueher: Option<&str>) -> Result<(), String> {
    let r = v.merge_transfer(fern, pw).or_else(|e| match frueher { Some(p) => v.merge_transfer(fern, p), None => Err(e) });
    let fehler = match r {
        Ok(_) => { abgeglichen(dir, &v.path, hash(fern)); return Ok(()); }
        Err(_) if matches!(super::vault::Vault::open_bytes_readonly("", fern, pw, None), Err(super::vault::VaultError::WrongPassword)) => super::tr("andMergeOtherPassword"),
        Err(e) => super::trf("andMergeError", &[("error", &e.to_string())]),
    };
    merken(dir, &v.path, |x| x.fehler = fehler.clone());
    Err(fehler)
}

/// Wie [`einarbeiten`] für den Tresor, der in der App offen ist (UI-Faden); danach wird das Ergebnis hochgeladen.
pub fn im_offenen_einarbeiten(vault: PathBuf, fern: Vec<u8>) {
    let Some(dir) = vault.parent().map(Path::to_path_buf) else { return };
    let ort = von(&dir, &vault).map(|o| o.anzeige).unwrap_or_default();
    let r = super::with_st(|s| {
        let (pw, frueher) = (s.password.clone(), s.password_frueher.clone());
        s.vault.as_mut().filter(|v| v.path == vault).map(|v| einarbeiten(&dir, v, &fern, &pw, frueher.as_deref()))
    }).flatten();
    match r {
        // Inzwischen gesperrt: Die Fassung bleibt unangetastet, `holen` führt beim nächsten Entsperren zusammen.
        None => merken(&dir, &vault, |x| x.fehler = super::tr("andMergeLater")),
        Some(Ok(())) => {
            super::reload_list();
            super::sync_android::push(true);
            super::flash(super::trf("andOrtMerged", &[("place", &ort)]));
            nach_speichern(&vault);
        }
        Some(Err(f)) => super::flash(f),
    }
}

/// Wird nach jedem `Vault::save` aufgerufen (siehe `vault::NACH_SPEICHERN`): im Hintergrund hochladen.
pub fn nach_speichern(vault: &Path) {
    let Some(dir) = vault.parent().map(Path::to_path_buf) else { return };
    if von(&dir, vault).is_none() { return; }
    let vault = vault.to_path_buf();
    std::thread::spawn(move || match hochladen(&dir, &vault) {
        Ok(None) => {}
        Ok(Some(fern)) => { let _ = slint::invoke_from_event_loop(move || im_offenen_einarbeiten(vault, fern)); }
        Err(f) => {
            log::warn!("Speicherort: {f}");
            let _ = slint::invoke_from_event_loop(move || super::flash(f));
        }
    });
}

// ---- Autofill-Dienst ohne geöffnete App (Ort.kt) -------------------------------------------------
// Ohne Activity liest und schreibt Kotlin selbst; die Regeln stehen nur hier. Es geht immer um den Tresor zum Ausfüllen.

fn autofill_ort(dir: &Path) -> Option<(PathBuf, Ort)> { let v = super::merker::ausfuell_tresor(dir)?; let o = von(dir, &v)?; Some((v, o)) }

/// Adresse des Speicherorts; null = keiner gewählt.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_ortUri<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>) -> jstring {
    let dir = PathBuf::from(super::jstr(&mut env, &dir).unwrap_or_default());
    autofill_ort(&dir).and_then(|(_, o)| env.new_string(o.uri).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// Gelesene Fassung vom Speicherort: Hat sich nur dort etwas geändert, ersetzt sie die Arbeitskopie.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_ortGeholt<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, fern: JByteArray<'l>) {
    let dir = PathBuf::from(super::jstr(&mut env, &dir).unwrap_or_default());
    let (Some((v, o)), Ok(fern)) = (autofill_ort(&dir), env.convert_byte_array(&fern)) else { return };
    if uebernehmen(&dir, &v, &o, fern).ersetzt { let _ = slint::invoke_from_event_loop(move || super::reload_from_disk(v)); }
}

/// Nach dem Speichern durch Autofill: Was soll an den Speicherort? null = nichts (Grund in `ortFehler`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_ortHochladen<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, fern: JByteArray<'l>) -> jni::sys::jbyteArray {
    let dir = PathBuf::from(super::jstr(&mut env, &dir).unwrap_or_default());
    let nichts = std::ptr::null_mut();
    let Some((v, o)) = autofill_ort(&dir) else { return nichts };
    let fern = if fern.is_null() { None } else { env.convert_byte_array(&fern).ok() };
    autofill_hochladen(&dir, &v, &o, fern).and_then(|b| env.byte_array_from_slice(&b).ok()).map_or(nichts, |a| a.into_raw())
}

fn autofill_hochladen(dir: &Path, v: &Path, o: &Ort, fern: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let fehler = match fern {
        None => super::sprache::ktf("andOrtSaveFailed", &[("place", &o.anzeige)]),
        Some(fern) => {
            let b = std::fs::read(v).ok()?;
            match lage(&o.stand, &fern, &b) {
                Lage::Gleich => { abgeglichen(dir, v, hash(&b)); return None; }
                Lage::Hochladen => return Some(b),
                Lage::Ersetzen | Lage::Beide => super::sprache::kt("andMergeLater"),
            }
        }
    };
    merken(dir, v, |x| x.fehler = fehler);
    None
}

/// Ergebnis des Schreibens vermerken.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_ortGeschrieben<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, b: JByteArray<'l>, ok: jni::sys::jboolean) {
    let dir = PathBuf::from(super::jstr(&mut env, &dir).unwrap_or_default());
    let (Some((v, o)), Ok(b)) = (autofill_ort(&dir), env.convert_byte_array(&b)) else { return };
    if ok != 0 { abgeglichen(&dir, &v, hash(&b)) } else { merken(&dir, &v, |x| x.fehler = super::sprache::ktf("andOrtSaveFailed", &[("place", &o.anzeige)])) }
}

/// Offener Fehler des Speicherorts, leer = in Ordnung.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_ortFehler<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>) -> jstring {
    let dir = PathBuf::from(super::jstr(&mut env, &dir).unwrap_or_default());
    let f = autofill_ort(&dir).map(|(_, o)| o.fehler).unwrap_or_default();
    env.new_string(f).map_or(std::ptr::null_mut(), |s| s.into_raw())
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

    #[test]
    fn lage_entscheidet_nach_dem_letzten_abgleich() {
        let s = hash(b"alt");
        assert_eq!(lage(&s, b"neu", b"neu"), Lage::Gleich);
        assert_eq!(lage(&s, b"alt", b"hier"), Lage::Hochladen);
        assert_eq!(lage(&s, b"dort", b"alt"), Lage::Ersetzen);
        assert_eq!(lage(&s, b"dort", b"hier"), Lage::Beide);
        // Ein abgebrochenes Schreiben hinterlässt eine leere Datei: Sie enthält nichts, was fehlen könnte.
        assert_eq!(lage(&s, b"", b"hier"), Lage::Hochladen);
    }

    /// Gerät und PC ändern denselben Tresor am Speicherort: Keine Änderung geht verloren, eine halbe Datei ersetzt nichts.
    #[test]
    fn fremde_aenderungen_werden_nie_ueberschrieben() {
        use crate::vault::Vault;
        let d = std::env::temp_dir().join(format!("cardfold-orte-fern-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (hier, dort) = (d.join("Probe.kdbx"), d.join("dort.bin"));
        let neu = |v: &mut Vault, titel: &str| { let mut e = v.new_entry("login"); e.title = titel.into(); v.upsert(&e).unwrap(); };
        let titel = |v: &mut Vault| { let mut t: Vec<String> = v.entries().0.into_iter().map(|e| e.title).collect(); t.sort(); t };
        let mut v = Vault::create(&hier, "Testpasswort 1", "Probe").unwrap();
        neu(&mut v, "gemeinsam");
        std::fs::copy(&hier, &dort).unwrap();
        verknuepfen(&d, &hier, &format!("datei:{}", dort.display()), "Beispiel", &hash(&std::fs::read(&hier).unwrap()));
        // Der PC ändert die Datei am Speicherort, danach speichert das Handy.
        let am_pc = d.join("pc.kdbx");
        std::fs::copy(&dort, &am_pc).unwrap();
        let mut p = Vault::open(&am_pc, "Testpasswort 1").unwrap();
        neu(&mut p, "vom PC");
        std::fs::copy(&am_pc, &dort).unwrap();
        neu(&mut v, "vom Handy");
        let fern = hochladen(&d, &hier).unwrap().expect("fremde Fassung nicht erkannt");
        assert_eq!(fern, std::fs::read(&dort).unwrap(), "Speicherort überschrieben");
        einarbeiten(&d, &mut v, &fern, "Testpasswort 1", None).unwrap();
        assert_eq!(hochladen(&d, &hier), Ok(None));
        assert_eq!(titel(&mut Vault::open(&am_pc, "Testpasswort 1").unwrap()).len(), 2);
        std::fs::copy(&dort, &am_pc).unwrap();
        assert_eq!(titel(&mut Vault::open(&am_pc, "Testpasswort 1").unwrap()), ["gemeinsam", "vom Handy", "vom PC"]);
        // Anderes Hauptpasswort: verständliche Meldung, nichts überschrieben, später weiter möglich
        let mut p = Vault::open(&am_pc, "Testpasswort 1").unwrap();
        p.change_password("Testpasswort 2").unwrap();
        std::fs::copy(&am_pc, &dort).unwrap();
        neu(&mut v, "noch einer");
        let fern = hochladen(&d, &hier).unwrap().unwrap();
        assert!(einarbeiten(&d, &mut v, &fern, "Testpasswort 1", None).is_err());
        assert!(!von(&d, &hier).unwrap().fehler.is_empty() && hochladen(&d, &hier).unwrap().is_some());
        // Halbe Datei: bleibt liegen, die Arbeitskopie ebenso
        let vorher = std::fs::read(&hier).unwrap();
        merken(&d, &hier, |o| o.stand = hash(&vorher));
        std::fs::write(&dort, &fern[..fern.len() / 2]).unwrap();
        assert!(!holen(&d, &hier).ersetzt);
        assert_eq!(std::fs::read(&hier).unwrap(), vorher);
        // Ganze neuere Datei: ersetzt die Arbeitskopie, die alte bleibt als Sicherung
        std::fs::write(&dort, &fern).unwrap();
        assert!(holen(&d, &hier).ersetzt);
        let sicherungen = crate::vault::backup_dir_for(&hier, None);
        assert!(std::fs::read_dir(sicherungen).unwrap().flatten().any(|f| std::fs::read(f.path()).unwrap() == vorher));
        // Nicht erreichbar: melden, nichts tun
        std::fs::remove_file(&dort).unwrap();
        assert!(hochladen(&d, &hier).is_err() && !dort.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}

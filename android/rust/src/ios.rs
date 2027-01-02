//! iPhone/iPad: Rust-Seite der Brücke `ios/bruecke.m` (Gegenstück zu den JNI-Aufrufen in MainActivity.kt).

use std::ffi::{c_char, c_void, CStr, CString};

use crate::einlesen::Suche;
use crate::with_st;
use std::sync::Mutex;

unsafe extern "C" {
    fn cf_start();
    fn cf_frei(p: *mut c_void);
    fn cf_kopieren(text: *const c_char, sekunden: i32);
    fn cf_url(adresse: *const c_char) -> bool;
    fn cf_geraet() -> *mut c_char;
    fn cf_nachbarn(port: i32);
    fn cf_land() -> *mut c_char;
    fn cf_sprache() -> *mut c_char;
    fn cf_raender(oben: *mut f32, unten: *mut f32);
    fn cf_hell(voll: bool);
    fn cf_sperrregel(sekunden: i32, bildschirm: bool);
    fn cf_sichtschutz(an: bool);
    fn cf_ort_lesen(uri: *const c_char, laenge: *mut usize) -> *mut u8;
    fn cf_ort_schreiben(uri: *const c_char, daten: *const u8, laenge: usize) -> bool;
    fn cf_ort_waehlen(modus: *const c_char, name: *const c_char, daten: *const u8, laenge: usize);
    fn cf_drucken(name: *const c_char, html: *const c_char);
    fn cf_sprachdatei();
    fn cf_daten_waehlen();
    fn cf_wappen_waehlen();
    fn cf_oeffnen_einrichten();
    fn cf_vorlage(name: *const c_char, text: *const c_char);
    fn cf_bild();
    fn cf_kamera(modus: *const c_char, hinweis: *const c_char, abbrechen: *const c_char, verboten: *const c_char, fehlt: *const c_char);
    fn cf_widget_ordner() -> *mut c_char;
    fn cf_widgets_neu();
    fn cf_schritt_da() -> bool;
    fn cf_schritt_ablegen(json: *const c_char) -> bool;
    fn cf_safari_da() -> bool;
    fn cf_safari_ablegen(json: *const c_char) -> bool;
    fn cf_eingang_lesen() -> *mut c_char;
    fn cf_eingang_weg(id: *const c_char);
    fn cf_autofill_stand() -> i32;
    fn cf_autofill_ablegen(json: *const c_char, passwort: *const c_char, bio: bool, tresor: *const c_char);
    fn cf_autofill_weg();
    fn cf_autofill_einstellungen();
    fn cf_code_offen() -> bool;
    fn cf_nfc_da() -> bool;
    fn cf_chip(pace: bool, hinweis: *const c_char, liest: *const c_char, zugang: *const c_char);
    fn cf_chip_stop();
    fn cf_chip_apdu(karte: *mut c_void, apdu: *const u8, laenge: usize, antwort: *mut usize) -> *mut u8;
    fn cf_mitteilungen_erlauben();
    fn cf_mitteilungen_planen(json: *const c_char);
    fn cf_bio_art() -> i32;
    fn cf_bio_da(konto: *const c_char) -> bool;
    fn cf_bio_weg(konto: *const c_char);
    fn cf_bio_merken(konto: *const c_char, passwort: *const c_char, grund: *const c_char, abbrechen: *const c_char);
    fn cf_bio_lesen(konto: *const c_char, grund: *const c_char, abbrechen: *const c_char);
}

/// C-Text; Nullzeichen (in Einträgen nicht vorgesehen) fallen weg.
fn c(s: &str) -> CString { CString::new(s.replace('\0', "")).unwrap_or_default() }

fn aus(p: *const c_char) -> Option<String> {
    if p.is_null() { return None; }
    Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

fn uebernehmen(p: *mut c_char) -> String {
    let s = aus(p).unwrap_or_default();
    unsafe { cf_frei(p.cast()) };
    s
}

fn bytes(p: *const u8, n: usize) -> Option<Vec<u8>> {
    if p.is_null() { return None; }
    Some(unsafe { std::slice::from_raw_parts(p, n) }.to_vec())
}

pub fn kopieren(text: &str, sekunden: u32) { unsafe { cf_kopieren(c(text).as_ptr(), sekunden as i32) } }
pub fn url(adresse: &str) -> bool { unsafe { cf_url(c(adresse).as_ptr()) } }
/// Im Netz melden und nach anderen Geräten suchen (Bonjour); Rundrufe sind Apps auf iOS nur mit Sonderrecht erlaubt.
pub fn nachbarn(port: u16) { unsafe { cf_nachbarn(port as i32) } }
/// Anderes Gerät im Netz gefunden.
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_nachbar(ip: *const c_char, port: i32) {
    if ip.is_null() { return; }
    let t = unsafe { CStr::from_ptr(ip) }.to_string_lossy();
    let (Ok(ip), Ok(port)) = (t.parse::<std::net::IpAddr>(), u16::try_from(port)) else { return };
    if let Some(e) = with_st(|s| s.sync.engine.clone()).flatten() { e.nachbar(std::net::SocketAddr::new(ip, port)); }
}
pub fn geraet() -> String { uebernehmen(unsafe { cf_geraet() }) }
pub fn sprache() -> String { uebernehmen(unsafe { cf_sprache() }) }
pub fn land() -> String { uebernehmen(unsafe { cf_land() }) }
pub fn hell(voll: bool) { unsafe { cf_hell(voll) } }
pub fn sperrregel(sekunden: i32, bildschirm: bool) { unsafe { cf_sperrregel(sekunden, bildschirm) } }
pub fn sichtschutz(an: bool) { unsafe { cf_sichtschutz(an) } }
pub fn bild() { unsafe { cf_bild() } }

/// Laufende Kamerasuche und ihr Ergebnis; die Bilder kommen auf dem Kamerafaden.
static KAMERA: Mutex<Option<(Suche, Option<String>)>> = Mutex::new(None);

/// Kamera öffnen (Modi wie `einlesen::scan_start`, dazu „pair“). Die Antwort kommt über `cardfold_ios_kamera_ende`.
pub fn kamera(modus: &str, hinweis: &str, extra: &str, verboten: &str) {
    if let Ok(mut k) = KAMERA.lock() { *k = Some((Suche::neu(modus, extra), None)); }
    unsafe {
        cf_kamera(c(modus).as_ptr(), c(hinweis).as_ptr(), c(&crate::tr("cancel")).as_ptr(), c(verboten).as_ptr(), c(&crate::tr("cameraUnavailable")).as_ptr())
    }
}

/// Gemeinsamer Ordner von App und Widget; None = kein Widget auf diesem Gerät (vor iOS 17 oder ohne App-Gruppe).
pub fn widget_ordner() -> Option<std::path::PathBuf> {
    static ORDNER: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    ORDNER.get_or_init(|| {
        let p = unsafe { cf_widget_ordner() };
        if p.is_null() { None } else { Some(uebernehmen(p).into()) }
    }).clone()
}
pub fn widgets_neu() { unsafe { cf_widgets_neu() } }

/// Ist die Cardfold-Tastatur in dieser Fassung enthalten und die gemeinsame Ablage erreichbar?
pub fn schritt_da() -> bool { unsafe { cf_schritt_da() } }
/// Freigegebene Felder für die Tastatur ablegen (`ios/tastatur/TastaturAppSeite.swift`).
pub fn schritt_ablegen(json: &str) -> bool { unsafe { cf_schritt_ablegen(c(json).as_ptr()) } }

/// Ist die Safari-Erweiterung in dieser Fassung enthalten?
pub fn safari_da() -> bool { unsafe { cf_safari_da() } }

/// Freigegebene Angaben für die Safari-Erweiterung ablegen (`ios/safari/SafariAppSeite.swift`).
pub fn safari_ablegen(json: &str) -> bool { unsafe { cf_safari_ablegen(c(json).as_ptr()) } }

/// Vorgemerkte Anmeldungen als JSON-Liste (`ios/safari/Eingang.swift`), älteste zuerst.
pub fn eingang_lesen() -> String { uebernehmen(unsafe { cf_eingang_lesen() }) }
pub fn eingang_weg(id: &str) { unsafe { cf_eingang_weg(c(id).as_ptr()) } }

/// AutoFill von Apple: 0 = in dieser Fassung nicht enthalten (kostenlose Konten bekommen die Berechtigung nicht),
/// 1 = in den iOS-Einstellungen aus, 2 = an.
pub fn autofill_stand() -> i32 { unsafe { cf_autofill_stand() } }
/// Verschlüsselte Ablage für die Erweiterung erneuern; mit `bio` zusätzlich über Touch ID bzw. Face ID zu öffnen.
/// `tresor`: Name, damit die Erweiterung sagen kann, wessen Hauptpasswort sie verlangt.
pub fn autofill_ablegen(json: &str, passwort: &str, bio: bool, tresor: &str) {
    unsafe { cf_autofill_ablegen(c(json).as_ptr(), c(passwort).as_ptr(), bio, c(tresor).as_ptr()) }
}
pub fn autofill_weg() { unsafe { cf_autofill_weg() } }
pub fn autofill_einstellungen() { unsafe { cf_autofill_einstellungen() } }

/// Kann dieses Gerät Ausweis-Chips lesen? Beim iPad nie; beim iPhone nur, wenn die App mit der NFC-Berechtigung
/// signiert ist (kostenlose Apple-Konten bekommen sie nicht).
pub fn nfc_da() -> bool { unsafe { cf_nfc_da() } }

/// Chip lesen: Hinweise und Zugangsdaten wie `einlesen::scan_start`. Die Antwort kommt über `cardfold_ios_chip_ende`.
pub fn chip(hinweis: &str, liest: &str, zugang: &str) {
    // Personalausweise öffnen ihre Anwendung erst nach PACE; iOS sucht solche Karten auf einem eigenen Weg.
    let editor = || with_st(|s| s.ed.as_ref().is_some_and(|e| e.work.type_id == "identity_card")).unwrap_or(false);
    let ausweis = with_st(|s| s.sync.chip.as_ref().map(|f| f.anfrage.dokument == "identity_card")).flatten().unwrap_or_else(editor);
    unsafe { cf_chip(ausweis || zugang.starts_with("CAN|"), c(hinweis).as_ptr(), c(liest).as_ptr(), c(zugang).as_ptr()) }
}
pub fn chip_stop() { unsafe { cf_chip_stop() } }

/// ISO-7816-Karte von Core NFC als Kartenleser.
struct IosLeser(*mut c_void);

impl crate::pass_chip::Kartenleser for IosLeser {
    fn uebertragen(&mut self, apdu: &[u8]) -> Result<Vec<u8>, String> {
        let mut n = 0usize;
        let p = unsafe { cf_chip_apdu(self.0, apdu.as_ptr(), apdu.len(), &mut n) };
        let b = bytes(p, n);
        if !p.is_null() { unsafe { cf_frei(p.cast()) } }
        b.ok_or_else(|| "Core NFC".into())
    }
}

pub fn mitteilungen_erlauben() { unsafe { cf_mitteilungen_erlauben() } }

/// Ablaufhinweise im Voraus planen (Gegenstück zu `Faellig.plan`). „faellig_plan.json“ merkt sich Tag und Lage der
/// geplanten Hinweise, damit dieselbe Meldung auch nach dem Neuplanen erst nach einer Woche wiederkommt.
pub fn mitteilungen_planen() {
    let Some(dir) = with_st(|s| s.data_dir.clone()) else { return };
    let jetzt = chrono::Local::now();
    // 9 Uhr heute schon vorbei: ab morgen
    let ab = jetzt.date_naive() + chrono::Duration::days((jetzt.time() >= chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default()) as i64);
    let merk = dir.join("faellig_plan.json");
    let frueher: Vec<(String, String)> = std::fs::read(&merk).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let zuletzt = frueher.into_iter()
        .filter_map(|(t, l)| Some((chrono::NaiveDate::parse_from_str(&t, "%Y-%m-%d").ok()?, l)))
        .filter(|(t, _)| *t < ab).max_by_key(|(t, _)| *t);
    let liste = std::fs::read_to_string(dir.join("faellig.json")).unwrap_or_default();
    let plan = crate::ablauf::meldeplan(&liste, ab, zuletzt.clone());
    let neu: Vec<(String, String)> = zuletzt.into_iter().chain(plan.iter().map(|m| (m.tag, m.lage.clone()))).map(|(t, l)| (t.to_string(), l)).collect();
    let _ = std::fs::write(&merk, serde_json::to_vec(&neu).unwrap_or_default());
    let json: Vec<_> = plan.iter().map(|m| serde_json::json!({ "tag": m.tag.to_string(), "titel": m.titel, "text": m.text })).collect();
    unsafe { cf_mitteilungen_planen(c(&serde_json::Value::from(json).to_string()).as_ptr()) }
}

/// „Face ID“ oder „Touch ID“ (Eigennamen, in jeder Sprache gleich); None = nicht verfügbar.
pub fn bio_name() -> Option<&'static str> {
    match unsafe { cf_bio_art() } { 1 => Some("Touch ID"), 2 => Some("Face ID"), _ => None }
}
/// Welcher Tresor welchen Platz („Konto“) im Schlüsselbund hat: {"<Datei>": "<Konto>"}.
const BIO_PLAETZE: &str = "bio_tresore.json";
/// Fassungen mit nur einem Platz: das Konto und die Datei mit dem Namen seines Tresors.
const BIO_ALT: &str = "hauptpasswort";
const BIO_ALT_TRESOR: &str = "bio_tresor";

type Plaetze = std::collections::BTreeMap<String, String>;

/// Laufende Abfrage: Tresor, Konto und ob ein Platz eingerichtet wird.
static BIO_ANFRAGE: Mutex<Option<(String, String, bool)>> = Mutex::new(None);

fn bio_plaetze() -> Plaetze { std::fs::read(crate::datenort::config_dir().join(BIO_PLAETZE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }

fn bio_plaetze_setzen(p: &Plaetze) { let _ = crate::merker::ersetzen(&crate::datenort::config_dir().join(BIO_PLAETZE), &serde_json::to_vec(p).unwrap_or_default()); }

/// Beim Start einmal: den bisherigen einen Platz seinem Tresor zuordnen. Ohne Zuordnung stammt er von einer früheren
/// Installation (der Schlüsselbund überlebt das Löschen der App) und wird entfernt.
pub fn bio_uebernehmen() {
    let dir = crate::datenort::config_dir();
    if dir.join(BIO_PLAETZE).exists() { return; }
    let mut p = Plaetze::new();
    match std::fs::read_to_string(dir.join(BIO_ALT_TRESOR)).ok().map(|n| n.trim().to_string()).filter(|n| !n.is_empty() && dir.join(n).exists()) {
        Some(n) => { p.insert(n, BIO_ALT.into()); }
        None => unsafe { cf_bio_weg(std::ptr::null()) },
    }
    bio_plaetze_setzen(&p);
}

pub fn bio_da(tresor: &std::path::Path) -> bool { bio_plaetze().get(&crate::merker::name(tresor)).is_some_and(|k| unsafe { cf_bio_da(c(k).as_ptr()) }) }

pub fn bio_weg(tresor: &std::path::Path) {
    let mut p = bio_plaetze();
    if let Some(k) = p.remove(&crate::merker::name(tresor)) { bio_plaetze_setzen(&p); unsafe { cf_bio_weg(c(&k).as_ptr()) } }
}

fn bio_anfragen(tresor: &std::path::Path, konto: String, einrichten: bool) -> bool {
    let Ok(mut a) = BIO_ANFRAGE.lock() else { return false };
    if a.is_some() { return false; }
    *a = Some((crate::merker::name(tresor), konto, einrichten));
    true
}

/// Eigener neuer Platz; der bisherige dieses Tresors verschwindet erst, wenn der neue steht.
pub fn bio_merken(tresor: &std::path::Path, pw: &str) {
    let konto = format!("{BIO_ALT}-{}", chrono::Utc::now().timestamp_micros());
    if !bio_anfragen(tresor, konto.clone(), true) { return; }
    unsafe { cf_bio_merken(c(&konto).as_ptr(), c(pw).as_ptr(), c(&crate::tr("andKtBioSubtitle")).as_ptr(), c(&crate::tr("cancel")).as_ptr()) }
}

pub fn bio_lesen(tresor: &std::path::Path) {
    let Some(konto) = bio_plaetze().remove(&crate::merker::name(tresor)) else { return };
    if !bio_anfragen(tresor, konto.clone(), false) { return; }
    unsafe { cf_bio_lesen(c(&konto).as_ptr(), c(&crate::tr("andKtBioSubtitle")).as_ptr(), c(&crate::tr("andKtBioUsePassword")).as_ptr()) }
}

/// Beim Start und nach der Rückkehr in die gesperrte App gleich nach dem Finger fragen
/// (nicht nach dem Sperren von Hand, sonst wäre der Tresor sofort wieder offen).
/// Face ID fragt nie von selbst, nur auf Knopfdruck: Sonst genügt es, jemandem das Gerät vors Gesicht zu halten.
pub fn bio_anbieten() {
    if unsafe { cf_bio_art() } != 1 { return; }
    slint::Timer::single_shot(std::time::Duration::from_millis(400), || {
        let Some(w) = with_st(|s| s.w()) else { return };
        if unsafe { cf_code_offen() } || w.get_screen() != "unlock" || w.get_busy() { return; }
        if let Some(p) = crate::bio::tresor().filter(|p| bio_da(p)) { bio_lesen(&p); }
    });
}
pub fn sprachdatei() { unsafe { cf_sprachdatei() } }
pub fn daten_waehlen() { unsafe { cf_daten_waehlen() } }
/// „Teilen“ und „Öffnen mit“ annehmen; nach dem Anlegen des Fensters aufrufen.
pub fn oeffnen_einrichten() { unsafe { cf_oeffnen_einrichten() } }
pub fn wappen_waehlen() { unsafe { cf_wappen_waehlen() } }
pub fn vorlage(name: &str, text: &str) { unsafe { cf_vorlage(c(name).as_ptr(), c(text).as_ptr()) } }

pub fn ort_lesen(uri: &str) -> Option<Vec<u8>> {
    let mut n = 0usize;
    let p = unsafe { cf_ort_lesen(c(uri).as_ptr(), &mut n) };
    let b = bytes(p, n);
    if !p.is_null() { unsafe { cf_frei(p.cast()) } }
    b
}

pub fn ort_schreiben(uri: &str, b: &[u8]) -> bool { unsafe { cf_ort_schreiben(c(uri).as_ptr(), b.as_ptr(), b.len()) } }

pub fn drucken(name: &str, html: &str) { unsafe { cf_drucken(c(name).as_ptr(), c(html).as_ptr()) } }

pub fn ort_waehlen(modus: &str, name: &str, inhalt: &[u8]) {
    unsafe { cf_ort_waehlen(c(modus).as_ptr(), c(name).as_ptr(), inhalt.as_ptr(), inhalt.len()) }
}

/// Nach `crate::start`: Beobachter anmelden und die sicheren Ränder übernehmen, sobald das Fenster steht.
pub fn start(w: &crate::AppWindow) {
    unsafe { cf_start() };
    bio_anbieten();
    for ms in [60, 600] {
        let ww = slint::ComponentHandle::as_weak(w);
        slint::Timer::single_shot(std::time::Duration::from_millis(ms), move || {
            let Some(w) = ww.upgrade() else { return };
            let (mut oben, mut unten) = (0f32, 0f32);
            unsafe { cf_raender(&mut oben, &mut unten) };
            if oben > 0.0 { w.set_top_inset(oben + 4.0); w.set_bottom_inset(unten + 4.0); }
        });
    }
}

// ---- Rückrufe aus bruecke.m ----------------------------------------------------------------------

#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_sperren() {
    let _ = slint::invoke_from_event_loop(|| { with_st(|s| s.sperren()); });
}

/// App verlassen, ohne zu sperren: nicht gespeicherte Eingaben sichern, falls iOS die App beendet.
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_hintergrund() {
    let _ = slint::invoke_from_event_loop(|| { with_st(crate::entwurf_handy::im_hintergrund); });
}

/// App ist wieder vorn (nach dem Verlassen, nicht nach einer Systemabfrage).
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_zurueck() {
    let _ = slint::invoke_from_event_loop(|| { bio_anbieten(); crate::eingang::pruefen(); crate::sync_android::aus_hintergrund(); });
}

#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_bio(ergebnis: i32, passwort: *const c_char) {
    let pw = aus(passwort);
    let Some((tresor, konto, einrichten)) = BIO_ANFRAGE.lock().ok().and_then(|mut a| a.take()) else { return };
    let _ = slint::invoke_from_event_loop(move || {
        if einrichten {
            if ergebnis == 0 {
                let mut p = bio_plaetze();
                let alt = p.insert(tresor.clone(), konto);
                bio_plaetze_setzen(&p);
                if let Some(k) = alt { unsafe { cf_bio_weg(c(&k).as_ptr()) } }
            } else { unsafe { cf_bio_weg(c(&konto).as_ptr()) } }
        } else if ergebnis == 4 { bio_weg(&crate::datenort::config_dir().join(&tresor)); }
        let text = match (ergebnis, &pw) {
            (0, None) => crate::tr("andKtBioSetupDone"),
            (0, _) | (1, _) => String::new(),
            (2, _) => crate::tr("andKtBioNotRecognized"),
            (3, _) => crate::tr("andKtBioLockedIos"),
            (4, _) => crate::tr("andKtBioChanged"),
            _ => crate::tr("andKtBioUnavailable"),
        };
        crate::bio::ergebnis(tresor, ergebnis == 0, text, pw);
    });
}

/// Ein Kamerabild (Helligkeitsebene), aufgerufen auf dem Kamerafaden; `true` = gefunden, die Kamera schließt sich.
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_kamerabild(y: *const u8, laenge: usize, breite: i32, hoehe: i32, zeile: i32) -> bool {
    if y.is_null() || breite <= 0 || hoehe <= 0 || zeile <= 0 { return false; }
    let b = unsafe { std::slice::from_raw_parts(y, laenge) };
    // Ein Fehler beim Lesen eines Bilds darf die App nicht beenden (wie `catch` in ScanActivity.kt).
    std::panic::catch_unwind(|| {
        let Ok(mut k) = KAMERA.lock() else { return false };
        let Some((suche, text)) = k.as_mut() else { return false };
        if text.is_none() { *text = suche.bild(b, breite as u32, hoehe as u32, zeile as u32); }
        text.is_some()
    }).unwrap_or_else(|_| { KAMERA.clear_poison(); false })
}

/// Die Kamera ist zu: Ergebnis, Abbruch (kein Text, kein Fehler) oder Fehlertext weitergeben.
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_kamera_ende(fehler: *const c_char) {
    let f = aus(fehler);
    let Some((suche, text)) = KAMERA.lock().ok().and_then(|mut k| k.take()) else { return };
    let _ = slint::invoke_from_event_loop(move || {
        if suche.modus == "pair" { crate::sync_android::scan_result(text, f) } else { crate::einlesen::kamera_ergebnis(&suche.modus, text, f) }
    });
}

/// Karte ist verbunden: lesen (eigener Faden) und das Ergebnis weitergeben. `true` = Daten vollständig.
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_chip_lesen(karte: *mut c_void, zugang: *const c_char) -> bool {
    let z = aus(zugang).unwrap_or_default();
    let r = std::panic::catch_unwind(|| crate::pass_chip::lies_zugang(&mut IosLeser(karte), &z))
        .unwrap_or_else(|_| Err(crate::pass_chip::ChipFehler::Daten("Abbruch beim Lesen".into())));
    let gut = r.is_ok();
    chip_fertig(Some(crate::einlesen::chip_ergebnis_json(r)));
    gut
}

/// Ende ohne Lesen: abgebrochen (`verbindung` = false) oder Zeit abgelaufen bzw. Störung.
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_chip_ende(verbindung: bool) {
    chip_fertig(verbindung.then(|| r#"{"error":"chipErrLink","detail":"Core NFC"}"#.to_string()));
}

fn chip_fertig(json: Option<String>) {
    let _ = slint::invoke_from_event_loop(move || crate::einlesen::kamera_ergebnis("chip", json, None));
}

/// Mitteilungen sind in den iOS-Einstellungen abgelehnt.
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_mitteilungen_aus() {
    let _ = slint::invoke_from_event_loop(|| crate::flash(crate::tr("andNotifyDeniedIos")));
}

#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_ort(modus: *const c_char, uri: *const c_char, anzeige: *const c_char) {
    let (m, u, a) = (aus(modus).unwrap_or_default(), aus(uri), aus(anzeige).unwrap_or_default());
    let _ = slint::invoke_from_event_loop(move || crate::tresore::gewaehlt(m, u, a));
}

#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_bild(daten: *const u8, laenge: usize, name: *const c_char) {
    let (b, n) = (bytes(daten, laenge), aus(name).unwrap_or_default());
    let _ = slint::invoke_from_event_loop(move || crate::bild_gewaehlt(b, n));
}

#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_sprache(daten: *const u8, laenge: usize) {
    let b = bytes(daten, laenge);
    let _ = slint::invoke_from_event_loop(move || crate::sprache::datei_geladen(b));
}

/// Hinweis (Textschlüssel), wenn eine Aktion des Nutzers in iOS scheitert.
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_hinweis(schluessel: *const c_char) {
    if let Some(k) = aus(schluessel) { let _ = slint::invoke_from_event_loop(move || crate::flash(crate::tr(&k))); }
}

/// Gewählte Datenpakete und Bankdateien (Kopien im Cache-Ordner, ein Pfad je Zeile); NULL = Auswahl abgebrochen.
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_daten(pfade: *const c_char) {
    let p = aus(pfade);
    let _ = slint::invoke_from_event_loop(move || match p {
        Some(p) => crate::daten::gewaehlt(p.lines().filter(|z| !z.is_empty()).map(Into::into).collect()),
        None => crate::anhang::auswahl_vergessen(),
    });
}

/// Aus der Dateien-App oder über „Teilen“ geöffnete Dateien (Kopien im Cache-Ordner, ein Pfad je Zeile).
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_geoeffnet(pfade: *const c_char) {
    let p: Vec<std::path::PathBuf> = aus(pfade).unwrap_or_default().lines().filter(|z| !z.is_empty()).map(Into::into).collect();
    crate::geoeffnet_melden(p);
}

/// Gewählte Wappendateien (Kopien im Cache-Ordner, ein Pfad je Zeile).
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_wappen(pfad: *const c_char) {
    let p: Vec<std::path::PathBuf> = aus(pfad).unwrap_or_default().lines().filter(|z| !z.is_empty()).map(Into::into).collect();
    let _ = slint::invoke_from_event_loop(move || crate::wappen_einlesen(p));
}

#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_vorlage(ok: bool, anzeige: *const c_char) {
    let a = aus(anzeige).unwrap_or_default();
    let _ = slint::invoke_from_event_loop(move || crate::sprache::vorlage_gespeichert(ok, a));
}

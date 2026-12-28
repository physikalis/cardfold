//! iPhone/iPad: Rust-Seite der Brücke `ios/bruecke.m` (Gegenstück zu den JNI-Aufrufen in MainActivity.kt).

use std::ffi::{c_char, c_void, CStr, CString};

use crate::with_st;

unsafe extern "C" {
    fn cf_start();
    fn cf_frei(p: *mut c_void);
    fn cf_kopieren(text: *const c_char, sekunden: i32);
    fn cf_url(adresse: *const c_char) -> bool;
    fn cf_geraet() -> *mut c_char;
    fn cf_land() -> *mut c_char;
    fn cf_sprache() -> *mut c_char;
    fn cf_raender(oben: *mut f32, unten: *mut f32);
    fn cf_hell(voll: bool);
    fn cf_sperrregel(sekunden: i32, bildschirm: bool);
    fn cf_sichtschutz(an: bool);
    fn cf_ort_lesen(uri: *const c_char, laenge: *mut usize) -> *mut u8;
    fn cf_ort_schreiben(uri: *const c_char, daten: *const u8, laenge: usize) -> bool;
    fn cf_ort_waehlen(modus: *const c_char, name: *const c_char, daten: *const u8, laenge: usize);
    fn cf_sprachdatei();
    fn cf_vorlage(name: *const c_char, text: *const c_char);
    fn cf_bild();
    fn cf_bio_art() -> i32;
    fn cf_bio_da() -> bool;
    fn cf_bio_weg();
    fn cf_bio_merken(passwort: *const c_char, grund: *const c_char, abbrechen: *const c_char);
    fn cf_bio_lesen(grund: *const c_char, abbrechen: *const c_char);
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
pub fn geraet() -> String { uebernehmen(unsafe { cf_geraet() }) }
pub fn sprache() -> String { uebernehmen(unsafe { cf_sprache() }) }
pub fn land() -> String { uebernehmen(unsafe { cf_land() }) }
pub fn hell(voll: bool) { unsafe { cf_hell(voll) } }
pub fn sperrregel(sekunden: i32, bildschirm: bool) { unsafe { cf_sperrregel(sekunden, bildschirm) } }
pub fn sichtschutz(an: bool) { unsafe { cf_sichtschutz(an) } }
pub fn bild() { unsafe { cf_bild() } }

/// „Face ID“ oder „Touch ID“ (Eigennamen, in jeder Sprache gleich); None = nicht verfügbar.
pub fn bio_name() -> Option<&'static str> {
    match unsafe { cf_bio_art() } { 1 => Some("Touch ID"), 2 => Some("Face ID"), _ => None }
}
pub fn bio_da() -> bool { unsafe { cf_bio_da() } }
pub fn bio_weg() { unsafe { cf_bio_weg() } }
pub fn bio_merken(pw: &str) {
    // Erst verwerfen: Wer die Abfrage abbricht, soll nicht das Passwort eines anderen Tresors behalten.
    bio_weg();
    unsafe { cf_bio_merken(c(pw).as_ptr(), c(&crate::tr("andKtBioSubtitle")).as_ptr(), c(&crate::tr("cancel")).as_ptr()) }
}
pub fn bio_lesen() {
    unsafe { cf_bio_lesen(c(&crate::tr("andKtBioSubtitle")).as_ptr(), c(&crate::tr("andKtBioUsePassword")).as_ptr()) }
}

/// Beim Start und nach der Rückkehr in die gesperrte App gleich nach dem Finger fragen
/// (nicht nach dem Sperren von Hand, sonst wäre der Tresor sofort wieder offen).
/// Face ID fragt nie von selbst, nur auf Knopfdruck: Sonst genügt es, jemandem das Gerät vors Gesicht zu halten.
pub fn bio_anbieten() {
    if unsafe { cf_bio_art() } != 1 { return; }
    slint::Timer::single_shot(std::time::Duration::from_millis(400), || {
        let Some(w) = with_st(|s| s.w()) else { return };
        if w.get_screen() == "unlock" && !w.get_busy() && crate::bio_ok() { bio_lesen(); }
    });
}
pub fn sprachdatei() { unsafe { cf_sprachdatei() } }
pub fn vorlage(name: &str, text: &str) { unsafe { cf_vorlage(c(name).as_ptr(), c(text).as_ptr()) } }

pub fn ort_lesen(uri: &str) -> Option<Vec<u8>> {
    let mut n = 0usize;
    let p = unsafe { cf_ort_lesen(c(uri).as_ptr(), &mut n) };
    let b = bytes(p, n);
    if !p.is_null() { unsafe { cf_frei(p.cast()) } }
    b
}

pub fn ort_schreiben(uri: &str, b: &[u8]) -> bool { unsafe { cf_ort_schreiben(c(uri).as_ptr(), b.as_ptr(), b.len()) } }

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
    let _ = slint::invoke_from_event_loop(|| { with_st(|s| if s.vault.is_some() { s.lock() }); });
}

/// App ist wieder vorn (nach dem Verlassen, nicht nach einer Systemabfrage).
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_zurueck() {
    let _ = slint::invoke_from_event_loop(bio_anbieten);
}

#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_bio(ergebnis: i32, passwort: *const c_char) {
    let pw = aus(passwort);
    let _ = slint::invoke_from_event_loop(move || {
        let text = match (ergebnis, &pw) {
            (0, None) => crate::tr("andKtBioSetupDone"),
            (0, _) | (1, _) => String::new(),
            (2, _) => crate::tr("andKtBioNotRecognized"),
            (3, _) => crate::tr("andKtBioLockedIos"),
            (4, _) => crate::tr("andKtBioChanged"),
            _ => crate::tr("andKtBioUnavailable"),
        };
        crate::bio_ergebnis(ergebnis == 0, text, pw);
    });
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

#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_vorlage(ok: bool, anzeige: *const c_char) {
    let a = aus(anzeige).unwrap_or_default();
    let _ = slint::invoke_from_event_loop(move || crate::sprache::vorlage_gespeichert(ok, a));
}

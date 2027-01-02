//! Cardfold-Android-Probe: derselbe Rust-Kern wie am PC (KDBX, Kartengrafik), Slint-Oberfläche,
//! Kotlin nur für Fingerabdruck/Keystore, Zwischenablage und den Autofill-Dienst (über JNI).
#![cfg_attr(not(target_os = "android"), allow(dead_code))]
#[path = "../../../src/design.rs"] #[allow(dead_code)] mod design;
#[path = "../../../src/entwurf.rs"] #[allow(dead_code)] mod entwurf;
#[path = "../../../src/keyfile.rs"] mod keyfile;
#[path = "../../../src/notfall.rs"] mod notfall;
#[path = "../../../src/gaestekarte.rs"] mod gaestekarte;
#[path = "../../../src/card.rs"] #[allow(dead_code)] mod card;
#[path = "../../../src/klickfeld.rs"] mod klickfeld;
#[path = "../../../src/strichcode.rs"] #[allow(dead_code)] mod strichcode;
// Kunden- und Mitgliedskarten mit QR- bzw. Strichcode (Zeichnen) und Code-Erkennung (rxing), wie am PC
#[path = "../../../src/codekarte.rs"] #[allow(dead_code)] mod codekarte;
#[path = "../../../src/code_lesen.rs"] #[allow(dead_code)] mod code_lesen;
#[path = "../../../src/templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../../../src/types.rs"] #[allow(dead_code)] mod types;
#[path = "../../../src/vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../../../src/import.rs"] #[allow(dead_code)] mod import;
#[path = "../../../src/staerke.rs"] #[allow(dead_code)] mod staerke;
#[path = "../../../src/sicherheit.rs"] #[allow(dead_code)] mod sicherheit;
#[path = "../../../src/sync.rs"] #[allow(dead_code)] mod sync;
#[path = "../../../src/i18n.rs"] #[allow(dead_code)] mod i18n;
// Nur lesend eingebunden: Material-Symbolname → Zeichen der Ikonenschrift (gleiche Tabelle wie am PC).
#[path = "../../../src/icons.rs"] #[allow(dead_code)] mod icons;
// Sonderkarten (Ausweise, Pass, WLAN, Bezahldienst, Allzweckkarte), Strichcodes, Bankdaten, MRZ – wie am PC.
#[path = "../../../src/wappen.rs"] #[allow(dead_code)] mod wappen;
#[path = "../../../src/doks.rs"] #[allow(dead_code)] mod doks;
#[path = "../../../src/esta.rs"] #[allow(dead_code)] mod esta;
#[path = "../../../src/vielflieger.rs"] #[allow(dead_code)] mod vielflieger;
#[path = "../../../src/vorlagen.rs"] #[allow(dead_code)] mod vorlagen;
#[path = "../../../src/datenpaket.rs"] #[allow(dead_code)] mod datenpaket;
#[path = "../../../src/logolager.rs"] mod logolager;
#[path = "../../../src/bankdaten.rs"] #[allow(dead_code)] mod bankdaten;
#[path = "../../../src/vorbelegung.rs"] #[allow(dead_code)] mod vorbelegung;
#[path = "../../../src/mrz_lesen.rs"] #[allow(dead_code)] mod mrz_lesen;
#[path = "../../../src/pass_chip.rs"] #[allow(dead_code)] mod pass_chip;
// Zwei-Faktor-Codes (RFC 6238) aus KeePassXC- und KeePass-2-Feldern, wie am PC
#[path = "../../../src/totp.rs"] #[allow(dead_code)] mod totp;
#[path = "../../../src/totp_uebernahme.rs"] #[allow(dead_code)] mod totp_uebernahme;
// KeePass-Feldverweise, Platzhalter und Passkeys lesen; Passphrasen aus der eingebauten Wortliste (wie am PC)
#[path = "../../../src/verweise.rs"] #[allow(dead_code)] mod verweise;
#[path = "../../../src/adressen.rs"] #[allow(dead_code)] mod adressen;
#[path = "../../../src/passphrase.rs"] #[allow(dead_code)] mod passphrase;
mod datenort;
mod ablauf;
mod sonder;
mod bank;
mod daten;
mod sync_android;
mod pwgen;
mod edit;
mod autofill;
mod anhang;
mod gestalt;
mod kategorien;
mod schluessel;
mod typen;
mod vorlagen_handy;
mod eingang;
mod einlesen;
mod chip_handy;
mod codezeigen;
mod widget;
mod schritt;
mod tastatur;
mod gauth;
// Konto-Karte mit GiroCode, Visa-Tabelle, Foto der Datenseite, Feldnummern (auch vom Leser eingebunden)
mod gemeinsam;
mod orte;
mod tresore;
// Je Tresor eigen: Merkdaten, Fingerabdruck, Entwurf des Editors, Sicherungen
mod merker;
mod bio;
mod zwischenstand;
mod entwurf_handy;
mod sicherungen;
use merker::vault_path;
mod sicherheit_android;
// Sprache der App: Wahl, Systemsprache, nachgeladene Dateien, Übersetzungen für Kotlin
mod sprache;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
mod tastatur_ios;
#[cfg(test)]
mod oberflaeche_test;

slint::include_modules!();

use jni::objects::{JClass, JObject, JString, JValue};
use jni::objects::JByteArray;
use jni::sys::{jboolean, jint, jstring};
use jni::JNIEnv;
#[cfg(target_os = "android")]
use jni::JavaVM;
use slint::{ComponentHandle, Image, Model, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
#[cfg(target_os = "android")]
use std::sync::OnceLock;
use std::time::Instant;
use chrono::TimeZone;

#[cfg(target_os = "android")]
static APP: OnceLock<slint::android::AndroidApp> = OnceLock::new();

fn ss(s: impl AsRef<str>) -> SharedString { SharedString::from(s.as_ref()) }

// ---- JNI: Aufrufe in die Kotlin-Activity -------------------------------------------------------

/// Auf dem PC (Oberflächentest) gibt es keine Activity: alle Aufrufe ergeben `None`.
#[cfg(not(target_os = "android"))]
fn with_activity<R>(_f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> { None }

#[cfg(target_os = "android")]
fn with_activity<R>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
    let app = APP.get()?;
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }.ok()?;
    let mut env = vm.attach_current_thread_permanently().ok()?;
    let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let r = f(&mut env, &act);
    if env.exception_check().unwrap_or(false) { let _ = env.exception_describe(); let _ = env.exception_clear(); }
    match r { Ok(v) => Some(v), Err(e) => { log::error!("JNI: {e}"); None } }
}

/// ANDROID9: Android-Version (API-Stufe) für Hinweise; 0, wenn unbekannt.
fn sdk_int() -> i32 {
    with_activity(|env, act| env.call_method(act, "sdkInt", "()I", &[])?.i()).unwrap_or(0)
}

/// 0 = Autofill nicht verfügbar, 1 = Cardfold ist nicht der Autofill-Dienst, 2 = Cardfold füllt aus.
fn autofill_state() -> i32 {
    #[cfg(target_os = "ios")]
    return ios::autofill_stand();
    #[cfg(not(target_os = "ios"))]
    with_activity(|env, act| env.call_method(act, "autofillState", "()I", &[])?.i()).unwrap_or(0)
}

// ---- Erinnerung an das Hauptpasswort (Signal-Prinzip, wie am PC) ----------------------------------

/// Abstände der Abfragen in Tagen; richtige Antwort → nächste Stufe, „Später“/„Vergessen“ → von vorn.
const REMINDER_DAYS: [i64; 4] = [1, 3, 7, 14];

fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }

fn reminder_reset(m: &mut merker::Merker) {
    m.stufe = 0;
    m.naechste = Some(now_ms() + REMINDER_DAYS[0] * 86_400_000);
}

/// Passwort bewiesen (Erinnerung richtig beantwortet oder beim Entsperren eingetippt): nächste Abfrage später.
fn reminder_passed(m: &mut merker::Merker) {
    m.stufe = if m.naechste.is_none() { 0 } else { (m.stufe + 1).min(REMINDER_DAYS.len() - 1) };
    m.naechste = Some(now_ms() + REMINDER_DAYS[m.stufe] * 86_400_000);
}

/// Merkdaten des geöffneten Tresors ändern.
fn merke(f: impl FnOnce(&mut merker::Merker)) {
    if let Some((dir, p)) = with_st(|s| s.vault.as_ref().map(|v| (s.data_dir.clone(), v.path.clone()))).flatten() { merker::aendern(&dir, &p, f); }
}

/// Nach dem Entsperren: Passwort eingetippt = bestanden; nach Fingerabdruck fragen, wenn fällig.
/// Gibt true zurück, wenn die Abfrage jetzt angezeigt wird.
fn reminder_after_unlock() -> bool {
    let Some((an, how)) = with_st(|s| (s.cfg.reminder_enabled, s.unlock_typed.take())) else { return false };
    let mut show = false;
    merke(|m| {
        m.benutzt = now_ms();
        match how {
            None => reminder_reset(m),
            _ if m.naechste.is_none() => reminder_reset(m),
            Some(true) => reminder_passed(m),
            Some(false) => show = an && m.naechste.is_some_and(|n| now_ms() >= n),
        }
    });
    if show { open_remind(); }
    show
}

fn open_remind() {
    let Some(w) = with_st(|s| s.w()) else { return };
    let name = with_st(|s| s.vault.as_ref().map(|v| v.name())).flatten().unwrap_or_default();
    w.set_rm_text(ss(trf("reminderText", &[("vault", &name)])));
    w.set_rm_pw(ss(""));
    w.set_rm_error(ss(""));
    w.set_screen(ss("remind"));
}

fn rm_submit(pw: &str) {
    let Some(w) = with_st(|s| s.w()) else { return };
    if pw.is_empty() { return; }
    let ok = with_st(|s| s.vault.as_ref().is_some_and(|v| v.verify_password(pw))).unwrap_or(false);
    if !ok { w.set_rm_error(ss(tr("reminderWrong"))); return; }
    merke(reminder_passed);
    w.set_rm_pw(ss(""));
    w.set_screen(ss("list"));
    flash(tr("reminderCorrect"));
    nach_entsperren();
}

/// „Später“ oder Zurück: morgen wieder fragen.
fn rm_later() {
    merke(reminder_reset);
    with_st(|s| { let w = s.w(); w.set_rm_pw(ss("")); w.set_screen(ss("list")); });
    nach_entsperren();
}

/// Was nach dem Entsperren ansteht, eins nach dem anderen: nicht Gespeichertes, Entwurf, Frage zum Ausfüllen, vorgemerkte Anmeldungen.
/// Auch nach jeder beantworteten Frage aufgerufen; die nächste kommt erst, wenn die Liste wieder frei ist.
fn nach_entsperren() {
    if !entwurf_handy::melden() && !entwurf_handy::anbieten() { ask_autofill_once(); }
    eingang::nach_entsperren();
}

/// „Vergessen“: Der Tresor ist offen, also neues Hauptpasswort ohne das alte festlegen.
fn rm_forgot() {
    with_st(|s| { let w = s.w(); w.set_rm_pw(ss("")); w.set_pc_reset(true); w.set_pc_a(ss("")); w.set_pc_error(ss("")); w.set_pc_busy(false); w.set_screen(ss("pwchange")); });
}

/// Nach dem Entsperren genau einmal je Gerät fragen, falls Cardfold noch nicht der Autofill-Dienst ist
/// (Merkdatei „autofill-gefragt“); danach nur noch über die Einstellungen.
fn ask_autofill_once() {
    let Some(dir) = with_st(|s| s.data_dir.clone()) else { return };
    let mark = dir.join("autofill-gefragt");
    if mark.exists() || autofill_state() != 1 { return; }
    let _ = std::fs::write(&mark, b"1");
    edit::ask_autofill();
}

/// Merkdatei: Aus diesem Tresor stammt die Ablage für AutoFill auf iPhone und iPad.
#[cfg(target_os = "ios")]
const APPLE_TRESOR: &str = "autofill-tresor";

/// Tresor vom Gerät entfernt: Seine Anmeldungen dürfen auch in der Ablage für AutoFill nicht bleiben.
fn apple_ablage_weg(_tresor: &Path) {
    #[cfg(target_os = "ios")]
    if let Some(dir) = with_st(|s| s.data_dir.clone()) {
        if std::fs::read_to_string(dir.join(APPLE_TRESOR)).is_ok_and(|n| n == widget::tresor(_tresor)) { ios::autofill_weg(); let _ = std::fs::remove_file(dir.join(APPLE_TRESOR)); }
    }
}

/// iPhone/iPad: Anmeldungen für AutoFill verschlüsselt ablegen (nur, wenn es in iOS eingeschaltet ist und der Tresor zum
/// Ausfüllen offen ist); sonst bleibt der Stand. Auf Android liest der Autofill-Dienst den Tresor selbst.
fn apple_ablage() {
    #[cfg(target_os = "ios")]
    if autofill_state() > 0 {
        let Some((liste, pw, dir, pfad, name)) = with_st(|s| {
            let (pw, dir) = (s.password.clone(), s.data_dir.clone());
            s.vault.as_mut().filter(|v| merker::ausfuell_tresor(&dir).as_ref() == Some(&v.path))
                .map(|v| (autofill::apple_liste(&v.entries().0, &ablauf::archive_folders(v, &v.folders())), pw, dir, v.path.clone(), v.name()))
        }).flatten() else { return };
        let _ = std::fs::write(dir.join(APPLE_TRESOR), widget::tresor(&pfad));
        ios::autofill_ablegen(&liste.to_string(), &pw, bio::da(&pfad), &name);
    }
}

fn call_void(name: &str) {
    #[cfg(target_os = "ios")]
    match name {
        "refreshWidgets" => ios::widgets_neu(),
        "askNotify" => ios::mitteilungen_erlauben(),
        "scheduleDue" => ios::mitteilungen_planen(),
        "openAutofillSettings" => ios::autofill_einstellungen(),
        _ => {}
    }
    with_activity(|env, act| { env.call_method(act, name, "()V", &[])?; Ok(()) });
}

fn call_void_str(name: &str, arg: &str) {
    with_activity(|env, act| { let s = env.new_string(arg)?; env.call_method(act, name, "(Ljava/lang/String;)V", &[JValue::Object(&s)])?; Ok(()) });
}

/// Druckdialog des Systems mit einer HTML-Seite öffnen; dabei entsteht keine Datei. Ohne Druckdienst: Datei sichern.
pub(crate) fn drucken(name: &str, html: String) {
    #[cfg(target_os = "ios")]
    ios::drucken(name, &html);
    #[cfg(not(target_os = "ios"))]
    {
        let ok = with_activity(|env, act| {
            let (n, h) = (env.new_string(name)?, env.new_string(&html)?);
            env.call_method(act, "drucken", "(Ljava/lang/String;Ljava/lang/String;)Z", &[JValue::Object(&n), JValue::Object(&h)])?.z()
        });
        if ok != Some(true) { anhang::ausgeben(&format!("{name}.html"), html.into_bytes()); }
    }
}

/// WLAN-Eintrag als Gästekarte A6 drucken.
fn gaestekarte_drucken() {
    let Some(html) = with_st(|s| {
        let uuid = s.detail.as_ref()?.uuid.clone();
        let v = s.vault.as_mut()?;
        let live = v.entries().0;
        let e = verweise::aufgeloest(&live, live.iter().find(|e| e.uuid == uuid)?).0;
        let (_, code) = sonder::qr_of(&e, &typ(v, &e.type_id))?;
        Some(gaestekarte::html(&e, &sonder::qr_svg(&code, 300)?, sprache::aktuell()))
    }).flatten() else { return };
    drucken(&tr("guestTitle"), html);
}

fn insets_px() -> (i32, i32) {
    with_activity(|env, act| {
        let v = env.call_method(act, "insets", "()I", &[])?.i()?;
        Ok((v >> 16, v & 0xFFFF))
    }).unwrap_or((0, 0))
}

// Im Test ohne Gerät: was zuletzt in die Zwischenablage gegangen wäre.
#[cfg(test)]
thread_local! { static KOPIERT: RefCell<Option<String>> = const { RefCell::new(None) }; }

fn copy_to_clipboard(label: &str, text: &str, secs: u32) {
    #[cfg(test)]
    KOPIERT.with(|k| *k.borrow_mut() = Some(text.to_string()));
    #[cfg(target_os = "ios")]
    ios::kopieren(text, secs);
    with_activity(|env, act| {
        let (l, t) = (env.new_string(label)?, env.new_string(text)?);
        env.call_method(act, "copyText", "(Ljava/lang/String;Ljava/lang/String;I)V", &[JValue::Object(&l), JValue::Object(&t), JValue::Int(secs as i32)])?;
        Ok(())
    });
}

// ---- Einstellungen (einstellungen.json in den App-Daten) ----------------------------------------

/// Löschzeiten der Zwischenablage in Sekunden; 0 = erst auf „Vergessen“.
const CLIP_SECS: [u32; 6] = [10, 30, 120, 600, 3600, 0];
/// Bezeichnungen der Löschzeiten (Einheiten wie am PC; die letzte übersetzt).
fn clip_labels() -> Vec<String> { let mut v: Vec<String> = ["10 s", "30 s", "2 min", "10 min", "1 h"].map(String::from).to_vec(); v.push(tr("clipForgetOnly")); v }
/// Sperre nach Verlassen der App in Sekunden; -1 = nie.
const LOCK_SECS: [i32; 6] = [0, 30, 120, 600, 3600, -1];
fn lock_labels() -> Vec<String> { vec![tr("durationImmediately"), "30 s".into(), "2 min".into(), "10 min".into(), "1 h".into(), tr("durationNever")] }

#[derive(Clone)]
struct Cfg { theme: usize, list_icons: bool, icons_large: bool, detail_compact: bool, clip_secs: u32, lock_secs: i32, lock_screen_off: bool,
             /// Schrift auf allen Karten: 0 = je Karte, 1 = alle geprägt, 2 = alle gedruckt (wie „design.globalTextStyle“ am PC)
             text_style: usize,
             /// Vorwarnzeiten in Tagen je Art (Bankkarten, Pässe, Ausweise, Übriges, Abos, Dienste, Software) wie am PC
             warn_days: [i64; 7],
             /// Diskrete Kacheln: Ziffern als 0 statt •
             mask_zero: bool,
             /// Archivordner melden nie
             archive_silent: bool,
             /// Benachrichtigung auch bei gesperrtem Tresor; Namen darin zeigen
             notify_locked: bool,
             notify_names: bool,
             /// Bildschirmfotos und Vorschau in „Zuletzt verwendet“ sperren (FLAG_SECURE); abschaltbar.
             screenshots_blocked: bool,
             /// Erinnerung an das Hauptpasswort (Signal-Prinzip, wie am PC) an/aus; die Fristen stehen je Tresor in merker.rs
             reminder_enabled: bool,
             /// Sprachkürzel der Oberfläche; `None` = wie das System
             sprache: Option<String> }

impl Default for Cfg {
    fn default() -> Self { Cfg { theme: 0, list_icons: true, icons_large: false, detail_compact: true, clip_secs: 30, lock_secs: 120, lock_screen_off: true, text_style: 0,
                                 warn_days: ablauf::WARN_DEFAULT, mask_zero: false, archive_silent: true, notify_locked: true, notify_names: false, screenshots_blocked: true,
                                 reminder_enabled: true, sprache: None } }
}

impl Cfg {
    fn load(dir: &Path) -> Cfg {
        let d = Cfg::default();
        let Ok(t) = std::fs::read_to_string(dir.join("einstellungen.json")) else { return d };
        let Ok(j) = serde_json::from_str::<serde_json::Value>(&t) else { return d };
        let b = |k: &str, v: bool| j.get(k).and_then(|x| x.as_bool()).unwrap_or(v);
        let n = |k: &str| j.get(k).and_then(|x| x.as_i64());
        let mut warn = d.warn_days;
        if let Some(a) = j.get("warnDays").and_then(|x| x.as_array()) {
            for (k, v) in a.iter().take(7).enumerate() { if let Some(x) = v.as_i64().filter(|x| ablauf::WARN_DAYS.contains(x)) { warn[k] = x; } }
        }
        Cfg { theme: n("theme").map_or(d.theme, |x| x.clamp(0, 2) as usize), list_icons: b("listIcons", d.list_icons), icons_large: b("iconsLarge", d.icons_large),
              detail_compact: b("detailCompact", d.detail_compact),
              clip_secs: n("clipSecs").map(|x| x as u32).filter(|x| CLIP_SECS.contains(x)).unwrap_or(d.clip_secs),
              lock_secs: n("lockSecs").map(|x| x as i32).filter(|x| LOCK_SECS.contains(x)).unwrap_or(d.lock_secs),
              lock_screen_off: b("lockScreenOff", d.lock_screen_off),
              text_style: n("textStyle").map_or(0, |x| x.clamp(0, 2) as usize),
              warn_days: warn, mask_zero: b("maskZero", d.mask_zero), archive_silent: b("archiveSilent", d.archive_silent),
              notify_locked: b("notifyLocked", d.notify_locked), notify_names: b("notifyNames", d.notify_names),
              screenshots_blocked: b("screenshotsBlocked", d.screenshots_blocked),
              reminder_enabled: b("reminderEnabled", d.reminder_enabled),
              sprache: j.get("sprache").and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(String::from) }
    }
    fn save(&self, dir: &Path) {
        let j = serde_json::json!({ "theme": self.theme, "listIcons": self.list_icons, "iconsLarge": self.icons_large, "detailCompact": self.detail_compact,
                                    "clipSecs": self.clip_secs, "lockSecs": self.lock_secs, "lockScreenOff": self.lock_screen_off, "textStyle": self.text_style,
                                    "warnDays": self.warn_days, "maskZero": self.mask_zero, "archiveSilent": self.archive_silent,
                                    "notifyLocked": self.notify_locked, "notifyNames": self.notify_names, "screenshotsBlocked": self.screenshots_blocked,
                                    "reminderEnabled": self.reminder_enabled,
                                    "sprache": self.sprache });
        let _ = std::fs::write(dir.join("einstellungen.json"), j.to_string());
    }
    fn clip_secs(&self) -> u32 { self.clip_secs }
    /// Hinweis nach dem Kopieren: „{label} kopiert – wird nach … gelöscht“.
    fn copied_text(&self, label: &str) -> String {
        match self.clip_secs {
            0 => trf("andCopiedForget", &[("label", label)]),
            s if s < 60 => trf("andCopiedSecs", &[("label", label), ("n", &s.to_string())]),
            3600 => trf("andCopiedHour", &[("label", label)]),
            s => trf("andCopiedMin", &[("label", label), ("n", &(s / 60).to_string())]),
        }
    }
    /// Einheitliche Schrift für alle Karten (None = wie bei jeder Karte eingestellt).
    fn style(&self) -> Option<design::TextStyleKind> {
        match self.text_style { 1 => Some(design::TextStyleKind::Embossed), 2 => Some(design::TextStyleKind::Printed), _ => None }
    }
    /// Sperrregeln an Kotlin geben (Verlassen der App, Bildschirm aus).
    fn apply_lock(&self) {
        let (secs, off) = (self.lock_secs, self.lock_screen_off);
        #[cfg(target_os = "ios")]
        { ios::sperrregel(secs, off); ios::sichtschutz(self.screenshots_blocked); }
        with_activity(|env, act| { env.call_method(act, "setLockPolicy", "(IZ)V", &[JValue::Int(secs), JValue::Bool(off as u8)])?; Ok(()) });
    }
}

/// Hilfe: Absätze aus den gemeinsamen Übersetzungen, mit Art für die Darstellung.
fn help_items() -> Vec<HelpPara> {
    let p = |kind: &str, key: &str| HelpPara { kind: ss(kind), text: ss(tr(key)) };
    let mut v = vec![p("text", "helpIntro"),
         p("title", "helpClipTitle"), p("sub", "helpClipShort"), p("text", "helpClipShortPro"), p("text", "helpClipShortCon"),
         p("sub", "helpClipLong"), p("text", "helpClipLongPro"), p("text", "helpClipLongCon"),
         p("sub", "helpClipOnce"), p("text", "helpClipOncePro"), p("text", "helpClipOnceCon"), p("note", "helpClipCardfold"),
         p("title", "helpLockTitle"), p("sub", "helpLockShort"), p("text", "helpLockShortPro"), p("text", "helpLockShortCon"),
         p("sub", "helpLockLong"), p("text", "helpLockLongPro"), p("text", "helpLockLongCon"),
         p("tip", "helpRecommendation")];
    v.extend([p("title", "helpWappenTitle"), p("text", "helpWappen")]);
    // ANDROID9: vor Android 10 darf jede App im Hintergrund die Zwischenablage lesen.
    if (1..29).contains(&sdk_int()) {
        v.insert(2, HelpPara { kind: ss("tip"), text: ss(tr("andHelpAndroid9")) });
    }
    v
}

// ---- Symbole -----------------------------------------------------------------------------------

/// Material-Symbolname → Zeichen der Ikonenschrift (Zuordnung wie type_icon in der PC-App).
fn sym(name: &str) -> &'static str {
    let n = match name {
        "badge" | "id_card" => "badge_outlined",
        "health_and_safety" => "health_and_safety_outlined",
        "sticky_note_2" | "note" => "sticky_note_2_outlined",
        "shopping_bag" => "shopping_bag_outlined",
        "directions_car" => "directions_car_outlined",
        "home" => "home_outlined",
        "school" => "school_outlined",
        "work" => "work_outline",
        "local_library" => "local_library_outlined",
        "login" | "password" => "key",
        "vpn_key" => "vpn_key_outlined",
        "person" => "person_outline",
        "description" => "description_outlined",
        "loyalty" => "loyalty_outlined",
        "medical_services" => "medical_services_outlined",
        "local_hospital" => "local_hospital_outlined",
        "lock" => "lock_outline",
        "payments" => "payments_outlined",
        "account_balance_wallet" => "account_balance_wallet_outlined",
        "router" => "router_outlined",
        "folder" => "folder_outlined",
        x => x,
    };
    icons::icon(n)
}

/// Ordnersymbol: "sym:<Name>" → Zeichen; sonst das Ordnerzeichen.
fn folder_glyph(icon: &str) -> &'static str {
    match icon.strip_prefix("sym:") { Some(n) if !n.is_empty() => sym(n), _ => icons::icon("folder_outlined") }
}

/// Logo-Datei einer Bank im App-Speicher (logos/<Kennung>.svg; einige Kennungen haben ein gemeinsames Logo).
fn bank_logo(dir: &Path, bank_id: &str) -> Option<String> {
    let n = match bank_id { "easybank-de" => "easybank", "amex-de" => "amex", "diners-pe" => "diners", x => x };
    logolager::logo_datei(dir, n).map(|p| p.to_string_lossy().into_owned())
}

/// Pfad eines Ordners („Bank › Visa“).
fn folder_path(folders: &[vault::Folder], uuid: &str) -> String {
    let mut parts = vec![];
    let mut cur = uuid.to_string();
    for _ in 0..32 {
        if cur.is_empty() { break; }
        match folders.iter().find(|f| f.uuid == cur) { Some(f) => { parts.push(f.name.clone()); cur = f.parent.clone(); } None => break }
    }
    parts.reverse();
    parts.join(" › ")
}

// ---- Zustand -----------------------------------------------------------------------------------

struct Row {
    title: String,
    /// Benutzername (nur Zugänge; Karten bleiben diskret)
    sub: String,
    is_card: bool,
    uuid: String,
    values: HashMap<String, String>,
    folder: String,
    favorite: bool,
    icon: &'static str,
    thumb: Image,
    portrait: bool,
    /// Ablauf: 0 nichts, 1 läuft bald ab, 2 abgelaufen; dazu der kurze Hinweis
    level: i32,
    badge: String,
    /// Kennungen der Kategorien, zu denen der Eintrag gehört
    cats: HashSet<String>,
}

/// Sichtbare Zeile der Liste: Überschrift, Ordner (Index in `folders`) oder Eintrag (Index in `rows`).
#[derive(Clone, PartialEq)]
enum Vis { Header(String), Folder(usize), Entry(usize) }

/// Zeile der Detailansicht (wie DField am PC).
#[derive(Clone, Default)]
struct DRow {
    header: String,
    label: String,
    value: String,
    secret: bool,
    /// text, pan, url, email, phone, entry (Sprung zu einem Eintrag)
    kind: String,
    warn: String,
    /// Kopierwert bzw. Ziel (Adresse, Kennung des Eintrags)
    copy: String,
    /// Tippen auf die Karte kann diesen Wert kopieren
    auf_karte: bool,
    /// Feldschlüssel (Verknüpfung zur Konto-Karte steht hinter der IBAN)
    key: String,
}

/// Geöffneter Eintrag der Detailansicht. Die unmaskierte Karte gibt es nur hier, nie in der Liste.
#[derive(Default)]
struct Detail {
    uuid: String,
    front: Image,
    back: Image,
    back_shown: bool,
    rows: Vec<DRow>,
    revealed: HashSet<usize>,
    /// Bild der Karte für das Vollbild (SVG der Vorder- und Rückseite)
    svg: Option<(sonder::Bild, sonder::Bild)>,
    sonderkarte: bool,
    mrz: Vec<String>,
    qr: Option<(String, String)>,
    /// Kunden- bzw. Mitgliedskarte: Code zum Abspielen
    code: Option<codezeigen::Zeigen>,
    app_url: Option<String>,
    /// Reisepass: Kennungen der Visa in der Tabelle (Reihenfolge der Zeilen)
    visas: Vec<String>,
    /// Zwei-Faktor-Code (Zeile „totp“, jede Sekunde nachgeführt)
    totp: Option<totp::Totp>,
}

struct St {
    /// Wie zuletzt entsperrt wurde (für die Passwort-Erinnerung): Some(true) = Passwort eingetippt, Some(false) = Fingerabdruck,
    /// None = Tresor gerade angelegt/übernommen.
    unlock_typed: Option<bool>,
    w: slint::Weak<AppWindow>,
    data_dir: PathBuf,
    vault: Option<vault::Vault>,
    password: String,
    /// Bisheriges Hauptpasswort nach einer Änderung: Am Speicherort kann noch eine Fassung damit liegen.
    password_frueher: Option<String>,
    rows: Vec<Row>,
    /// Sichtbare Zeilen mit Einrückungstiefe
    visible: Vec<(Vis, i32)>,
    model: Rc<VecModel<Item>>,
    tpl: Rc<templates::Templates>,
    generation: u64,
    install_id: String,
    sync: sync_android::SyncSt,
    detail: Option<Detail>,
    cfg: Cfg,
    folders: Vec<vault::Folder>,
    /// Ordnerbilder (Banklogo oder eigenes Bild) nach Ordnerkennung
    folder_imgs: HashMap<String, Image>,
    /// Startseite: gewählte Kategorie und geöffneter Ordner („“ = oberste Ebene)
    cats: Vec<ablauf::Cat>,
    cat: String,
    cur_folder: String,
    query: String,
    /// Bildzwischenspeicher (Miniaturen, Vorlagen, Ordnerbilder); wird beim Sperren geleert.
    img_cache: HashMap<String, Image>,
    /// Bankdaten (beim ersten Bearbeiten geladen) und Land des Geräts
    daten: Option<Rc<bankdaten::Bankdaten>>,
    /// Bisherige Liste zum Vergleich („Aktualisierte Daten verfügbar“): der eingebaute Stand, wenn nachgeladen wurde.
    daten_bisher: Option<Rc<bankdaten::Bankdaten>>,
    land: Option<String>,
    /// Vollbild: gezeigte Seite
    zoom_back: bool,
    // Bearbeiten
    ed: Option<edit::Ed>,
    ed_gen: u64,
    tpl_model: Rc<VecModel<Tpl>>,
    confirm: Option<edit::ConfirmAct>,
    pick: Option<edit::PickAct>,
    fe: Option<edit::FolderEd>,
    trash: Vec<vault::Entry>,
}

thread_local! { static ST: RefCell<Option<St>> = const { RefCell::new(None) }; }

// ---- Eigene Wappen (Sammel-SVG, siehe wappen.rs) --------------------------------------------

/// Gewählte Wappendateien (Kopien im Cache-Ordner, ein Pfad je Zeile); `None` = nicht lesbar.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeEmblemFile<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, path: JString<'l>) {
    let p = (!path.is_null()).then(|| jstr(&mut env, &path)).flatten().unwrap_or_default();
    let pfade: Vec<PathBuf> = p.lines().filter(|z| !z.is_empty()).map(PathBuf::from).collect();
    let _ = slint::invoke_from_event_loop(move || wappen_einlesen(pfade));
}

/// Gewählte Datenpakete und Bankdateien (Kopien im Cache-Ordner, ein Pfad je Zeile); `None` = abgebrochen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeDataFiles<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, paths: JString<'l>) {
    let p = (!paths.is_null()).then(|| jstr(&mut env, &paths)).flatten();
    let _ = slint::invoke_from_event_loop(move || match p {
        Some(p) => daten::gewaehlt(p.lines().filter(|z| !z.is_empty()).map(PathBuf::from).collect()),
        None => anhang::auswahl_vergessen(),
    });
}

/// Dateien, die das System an Cardfold übergibt (Teilen, „Öffnen mit“). Beim Kaltstart steht die App noch nicht.
/// Aus jedem Faden aufrufbar.
#[cfg(any(target_os = "android", target_os = "ios"))]
fn geoeffnet_melden(pfade: Vec<PathBuf>) {
    // Vor dem Start der Oberfläche nimmt Slint noch nichts an.
    std::thread::spawn(move || for _ in 0..40 {
        let q = pfade.clone();
        if slint::invoke_from_event_loop(move || geoeffnet(q, 40)).is_ok() { return; }
        std::thread::sleep(std::time::Duration::from_millis(250));
    });
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn geoeffnet(pfade: Vec<PathBuf>, versuche: u32) {
    if with_st(|_| ()).is_some() {
        // Eine offene Auswahl galt etwas anderem; Tresore gehen zum Öffnen, alles Übrige in den Import.
        anhang::auswahl_vergessen();
        let (tresore, rest): (Vec<_>, Vec<_>) = pfade.into_iter().partition(|p| tresore::ist_tresor(p));
        for p in tresore { tresore::uebergeben(p); }
        daten::gewaehlt(rest);
    }
    else if versuche > 0 { slint::Timer::single_shot(std::time::Duration::from_millis(250), move || geoeffnet(pfade, versuche - 1)); }
}

/// Über Android geteilte oder geöffnete Dateien (Kopien im Cache-Ordner, ein Pfad je Zeile).
#[unsafe(no_mangle)]
#[cfg(target_os = "android")]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeOpenedFiles<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, paths: JString<'l>) {
    let Some(p) = (!paths.is_null()).then(|| jstr(&mut env, &paths)).flatten() else { return };
    geoeffnet_melden(p.lines().filter(|z| !z.is_empty()).map(PathBuf::from).collect());
}

fn wappen_einlesen(pfade: Vec<PathBuf>) {
    let dateien = pfade.into_iter().map(|p| {
        let r = std::fs::read(&p).map_err(|e| i18n::Fehler::neu("wappenErrRead", e.to_string()));
        let _ = std::fs::remove_file(&p);
        (daten::dateiname(&p), r)
    }).collect();
    wappen_uebernehmen(dateien);
}

/// Wappendateien (Name, Inhalt) im Hintergrund übernehmen. Das Ergebnis steht kurz unten und bleibt in den Einstellungen stehen.
fn wappen_uebernehmen(dateien: Vec<(String, Result<Vec<u8>, i18n::Fehler>)>) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let Some(ziel) = doks::WAPPEN_DIR.get().filter(|_| !dateien.is_empty()) else { wappen_neu(trf("wappenErrRead", &[("detail", "")])); return };
    w.set_st_wappen_laeuft(true);
    w.set_st_wappen_stand(ss(tr("wappenRunning")));
    flash(tr("wappenRunning"));
    std::thread::spawn(move || {
        let (mut n, mut fehler) = (0, vec![]);
        for (name, inhalt) in dateien {
            match inhalt.and_then(|b| wappen::importieren(&name, &b, ziel)) { Ok(k) => n += k, Err(e) => fehler.push((name, e)) }
        }
        let _ = slint::invoke_from_event_loop(move || {
            let mut text: Vec<String> = fehler.into_iter().map(|(name, e)| format!("{name}: {}", e.text(sprache::aktuell()))).collect();
            // Gesamtzahl, denn darunter stehen alle Länder
            if n > 0 { text.insert(0, trf("wappenCount", &[("count", &doks::WAPPEN_DIR.get().map_or(n, |d| wappen::anzahl(d)).to_string())])); }
            wappen_neu(text.join("\n"));
        });
    });
}

/// Länderkodes der importierten Wappen, z. B. „D · USA“.
fn wappen_liste() -> String { doks::WAPPEN_DIR.get().map_or(String::new(), |d| wappen::kodes(d).join(" · ")) }

fn wappen_entfernen() {
    if let Some(d) = doks::WAPPEN_DIR.get() { wappen::entfernen(d); }
    wappen_neu(trf("wappenCount", &[("count", "0")]));
    if let Some(w) = with_st(|s| s.w()) { w.set_st_wappen_stand("".into()); }
}

fn wappen_neu(meldung: String) {
    let Some(w) = with_st(|s| { s.img_cache.clear(); s.w() }) else { return };
    w.set_st_wappen_laeuft(false);
    w.set_st_wappen(doks::WAPPEN_DIR.get().map_or(0, |d| wappen::anzahl(d)) as i32);
    texte_neu(&w);
    let liste = wappen_liste();
    w.set_st_wappen_stand(ss(if liste.is_empty() { meldung.clone() } else { format!("{meldung}\n{liste}") }));
    flash(meldung);
}

fn with_st<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> { ST.with(|s| s.borrow_mut().as_mut().map(f)) }

/// Alle Tresordateien im App-Speicher, nach Namen sortiert.
fn vault_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "kdbx")).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Tresorauswahl im Sperrbildschirm auffrischen (Name, Liste, gewählter Eintrag).
fn refresh_vaults(w: &AppWindow) {
    let Some(dir) = with_st(|s| s.data_dir.clone()) else { return };
    let files = vault_files(&dir);
    let cur = vault_path(&dir);
    let stem = |p: &PathBuf| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    w.set_vault_list(Rc::new(VecModel::from(files.iter().map(|p| ss(stem(p))).collect::<Vec<_>>())).into());
    w.set_vault_index(cur.as_ref().and_then(|c| files.iter().position(|p| p == c)).unwrap_or(0) as i32);
    // Ist ein Tresor offen, steht oben sein Name, auch wenn sich die Liste ändert.
    if with_st(|s| s.vault.is_none()).unwrap_or(true) { w.set_vault_name(ss(cur.as_ref().map(stem).unwrap_or_else(|| tr("andNoVault")))); }
    w.set_due_hint(ss(cur.as_ref().map(|p| due_hint(&dir, p)).unwrap_or_default()));
    schluessel::zeigen(w);
}

/// Ablaufhinweis für den Sperrbildschirm aus „faellig.json“ (dieselbe Liste wie die tägliche Benachrichtigung):
/// zeigt ohne Entsperren, wie viele Karten des gewählten Tresors bald ablaufen; Namen nur, wenn „Namen zeigen“ eingeschaltet war.
fn due_hint(dir: &Path, tresor: &Path) -> String {
    let t = std::fs::read_to_string(dir.join("faellig.json")).unwrap_or_default();
    let heute = ablauf::today();
    let (mut n, mut abos, mut namen) = (0usize, 0usize, Vec::<String>::new());
    for e in ablauf::faellig_liste(&t, Some(&merker::name(tresor))) {
        let Some(ab) = e["ab"].as_str().and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) else { continue };
        if ab > heute { continue; }
        n += 1;
        if e["abo"].as_bool() == Some(true) { abos += 1; }
        if let Some(name) = e["name"].as_str().filter(|s| !s.trim().is_empty()) { namen.push(name.to_string()); }
    }
    if n == 0 { return String::new(); }
    let titel = trf(if abos == n { "andKtDueSubs" } else { "andKtDueCards" }, &[("n", &n.to_string())]);
    if namen.is_empty() { titel } else { format!("{titel}: {}", namen.join(", ")) }
}

fn pick_vault(i: usize) {
    let Some((w, dir)) = with_st(|s| (s.w(), s.data_dir.clone())) else { return };
    if let Some(p) = vault_files(&dir).get(i) { merker::auswaehlen(p); }
    refresh_vaults(&w);
    w.set_bio_enrolled(bio::ok());
    w.set_status(ss(""));
    w.set_pw(ss(""));
    bio::lauschen(w.get_screen() == "unlock");
}

/// Anlegen bzw. Übernehmen verlassen: dorthin zurück, wo es begonnen hat.
fn adopt_ende() { with_st(|s| { s.sync.adopt = None; let ziel = if s.vault.is_some() { "vaults" } else { "unlock" }; s.w().set_screen(ss(ziel)); }); }

/// Neuer Tresor ist gespeichert: einen noch offenen sperren, dann den neuen zeigen.
fn neuen_zeigen(v: vault::Vault, pw: String) {
    if with_st(|s| { if s.vault.is_some() { s.lock(); } s.unlock_typed = None; s.w().set_screen(ss("unlock")); }).is_some() { opened(Ok(v), pw, 0); }
}

fn open_new_vault() {
    let Some(w) = with_st(|s| { s.sync.adopt = None; s.w() }) else { return };
    w.set_adopt_new(true);
    w.set_adopt_info(ss(tr("andNewVaultInfo")));
    // Namen vorschlagen (änderbar): „Mein Tresor“, sonst „Mein Tresor 2“ …
    let dir = with_st(|s| s.data_dir.clone()).unwrap_or_default();
    let name = (1..100).map(|n| if n == 1 { tr("andMyVault") } else { trf("andMyVaultN", &[("n", &n.to_string())]) })
        .find(|n| !dir.join(format!("{n}.kdbx")).exists()).unwrap_or_default();
    w.set_adopt_name(ss(name));
    w.set_adopt_error(ss(""));
    w.set_screen(ss("adopt"));
}

/// Neuen, leeren Tresor im App-Speicher anlegen und öffnen.
fn create_vault(name: &str, p1: &str, p2: &str) {
    let Some((w, dir)) = with_st(|s| (s.w(), s.data_dir.clone())) else { return };
    let name = name.trim().to_string();
    if name.is_empty() { w.set_adopt_error(ss(tr("andNameRequired"))); return; }
    if p1.chars().count() < 8 { w.set_adopt_error(ss(tr("andMasterPwTooShort"))); return; }
    if p1 != p2 { w.set_adopt_error(ss(tr("passwordsDoNotMatch"))); return; }
    let file: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let path = dir.join(format!("{file}.kdbx"));
    if path.exists() { w.set_adopt_error(ss(tr("andVaultNameTaken"))); return; }
    let pw = p1.to_string();
    w.set_busy(true);
    w.set_adopt_error(ss(""));
    std::thread::spawn(move || {
        let r = vault::Vault::create(&path, &pw, &name);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(w) = with_st(|s| s.w()) else { return };
            match r {
                Ok(v) => { tresore::neu(&path); neuen_zeigen(v, pw); }
                Err(e) => { w.set_busy(false); w.set_adopt_error(ss(trf("andCreateFailed", &[("error", &e.to_string())]))); }
            }
        });
    });
}

/// Übersetzung in der Sprache der App (siehe sprache.rs).
fn tr(k: &str) -> String { bio_wort(i18n::tr(&schluessel(k), sprache::aktuell())) }
/// Muster für Tag und Uhrzeit in der Schreibweise der Anzeigesprache
fn mit_uhrzeit(uhrzeit: &str) -> String { format!("{} {uhrzeit}", i18n::datumsformat(sprache::aktuell())) }
fn trf(k: &str, a: &[(&str, &str)]) -> String { i18n::trf(&schluessel(k), sprache::aktuell(), a) }

/// Plattformtext: Auf iPhone/iPad gilt ein Schlüssel mit Endung „Ios“, wenn es ihn gibt
/// (dort gibt es weder SD-Karte noch Android-Dateiauswahl noch Fingerabdruck).
fn schluessel(k: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(target_os = "ios") {
        let ios = format!("{k}Ios");
        if i18n::has(&ios) { return ios.into(); }
    }
    k.into()
}
/// iPhone/iPad: „{bio}“ in Texten = „Face ID“ oder „Touch ID“, je nach Gerät.
fn bio_wort(t: String) -> String {
    #[cfg(target_os = "ios")]
    if t.contains("{bio}") { return t.replace("{bio}", ios::bio_name().unwrap_or("Face ID / Touch ID")); }
    t
}
fn t_or(k: &str, fallback: &str) -> String { if i18n::has(k) { tr(k) } else { fallback.to_string() } }
fn type_name(t: &types::CardType) -> String { edit::type_name(t) }

/// Kartentyp eines Eintrags; die Konto-Karte erscheint als Karte mit GiroCode (wie am PC).
pub(crate) fn typ(v: &vault::Vault, id: &str) -> types::CardType { gemeinsam::als_karte(v, v.type_by_id(id)) }

impl St {
    fn w(&self) -> AppWindow { self.w.upgrade().expect("Fenster") }

    /// Detailansicht verlassen: unmaskierte Bilder und Werte sofort aus der Oberfläche nehmen.
    fn close_detail(&mut self) {
        self.detail = None;
        let w = self.w();
        w.set_d_card(Image::default());
        w.set_d_card_back(Image::default());
        w.set_d_lines(Rc::new(VecModel::<DLine>::default()).into());
        w.set_d_title(ss(""));
        w.set_d_sub(ss(""));
        w.set_d_path(ss(""));
        w.set_d_notes(ss(""));
        w.set_d_banner(ss(""));
        w.set_d_neuigkeit(false);
        w.set_d_mrz(Image::default());
        w.set_d_mrz_show(false);
        w.set_d_menu(false);
        schritt::leeren(&w);
        w.set_zoom_open(false);
        w.set_zoom_img(Image::default());
        w.set_qr_open(false);
        w.set_qr_img(Image::default());
        if w.get_code_open() {
            w.set_code_open(false);
            codezeigen::helligkeit(false);
        }
        w.set_code_img(Image::default());
        w.set_d_code(false);
        w.set_d_visas(Rc::new(VecModel::<VisaRow>::default()).into());
        w.set_d_page_photo(Image::default());
        w.set_d_page_photo_label(ss(""));
        w.set_photo_open(false);
        w.set_photo_img(Image::default());
        if w.get_screen() == "detail" {
            // aus der Sicherheitsübersicht geöffnet: dorthin zurück (neu berechnet)
            if sicherheit_android::zurueck() { w.set_screen(ss("sicherheit")); slint::Timer::single_shot(std::time::Duration::ZERO, sicherheit_android::auffrischen); }
            else { w.set_screen(ss("list")); }
        }
    }

    fn show_cfg(&self) {
        let w = self.w();
        let c = &self.cfg;
        w.set_st_theme(c.theme as i32);
        w.set_st_bankdaten(ss(daten::stand_text(self.daten.as_deref())));
        w.set_st_eigene(daten::eigene_da());
        w.set_st_logos(daten::logos_da());
        w.set_st_list_icons(c.list_icons);
        w.set_st_icons_large(c.icons_large);
        w.set_st_detail_compact(c.detail_compact);
        w.set_st_text(c.text_style as i32);
        w.set_st_clip(CLIP_SECS.iter().position(|x| *x == c.clip_secs).unwrap_or(1) as i32);
        w.set_st_lock(LOCK_SECS.iter().position(|x| *x == c.lock_secs).unwrap_or(2) as i32);
        w.set_st_lock_screen_off(c.lock_screen_off);
        w.set_st_warn(Rc::new(VecModel::from(c.warn_days.iter().map(|d| ablauf::WARN_DAYS.iter().position(|x| x == d).unwrap_or(3) as i32).collect::<Vec<_>>())).into());
        w.set_st_mask_zero(c.mask_zero);
        w.set_st_archive_silent(c.archive_silent);
        w.set_st_notify_locked(c.notify_locked);
        w.set_st_notify_names(c.notify_names);
        w.set_st_screenshots_blocked(c.screenshots_blocked);
        w.set_st_reminder(c.reminder_enabled);
        w.set_st_autofill(autofill_state());
        w.set_vault_open(self.vault.is_some());
        w.set_st_vault_name(ss(self.vault.as_ref().map(|v| v.name()).unwrap_or_default()));
        w.set_st_keyfile_on(self.vault.as_ref().is_some_and(|v| v.has_keyfile()));
        sprache::auswahl(&w, c.sprache.as_deref());
    }

    fn show_detail(&self) {
        let Some(d) = &self.detail else { return };
        let w = self.w();
        w.set_d_back(d.back_shown);
        w.set_d_card(d.front.clone());
        w.set_d_card_back(d.back.clone());
        let code = d.totp.as_ref().map(|t| totp::group(&t.code())).unwrap_or_default();
        let lines: Vec<DLine> = d.rows.iter().enumerate().map(|(i, r)| {
            let revealed = d.revealed.contains(&i);
            let value: &str = if r.kind == "totp" { &code } else if r.secret && !revealed { "••••••••" } else { &r.value };
            DLine { header: ss(&r.header), label: ss(&r.label), value: ss(value), secret: r.secret, revealed,
                    kind: ss(&r.kind), warn: ss(&r.warn), open: matches!(r.kind.as_str(), "url" | "email" | "phone" | "entry") }
        }).collect();
        w.set_d_lines(Rc::new(VecModel::from(lines)).into());
        self.totp_uhr();
    }

    /// Zwei-Faktor-Code der Detailansicht nachführen: Restzeit jede Sekunde, der Code beim Wechsel.
    fn totp_uhr(&self) {
        let w = self.w();
        let g = w.global::<Otp>();
        let Some(tp) = self.detail.as_ref().and_then(|d| d.totp.as_ref()) else { g.set_left(0); return };
        g.set_period(tp.period as i32);
        g.set_left(tp.remaining() as i32);
        g.set_left_text(ss(trf("durationSeconds", &[("n", &tp.remaining().to_string())])));
        let code = ss(totp::group(&tp.code()));
        let m = w.get_d_lines();
        if let Some(i) = (0..m.row_count()).find(|&i| m.row_data(i).is_some_and(|r| r.kind == "totp")) {
            let mut r = m.row_data(i).unwrap();
            if r.value != code { r.value = code; m.set_row_data(i, r); }
        }
    }

    /// Listenzeile für einen Eintrag, Ordner oder eine Überschrift. `path` = Ordnerpfad als Untertitel.
    fn item(&self, v: &Vis, path: bool) -> Item {
        let empty = Item { title: ss(""), sub: ss(""), is_card: false, has_number: false, has_user: false, has_pw: false, folder: false, count: 0,
                           icon: ss(""), icon_img: Image::default(), icon_tint: false, thumb: Image::default(), portrait: false, favorite: false,
                           header: ss(""), warn: 0, badge: ss("") };
        match v {
            Vis::Header(h) => Item { header: ss(h), ..empty },
            Vis::Entry(i) => {
                let r = &self.rows[*i];
                // In Suche, Kategorien und Favoriten: Ordnerpfad anzeigen (bei Zugängen zusätzlich den Benutzer).
                let sub = if path {
                    let p = folder_path(&self.folders, &r.folder);
                    [p, r.sub.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
                } else { r.sub.clone() };
                Item {
                    title: ss(&r.title), sub: ss(sub), is_card: r.is_card,
                    has_number: r.values.get("Card Number").is_some_and(|v| !v.is_empty()),
                    has_user: r.values.get("UserName").is_some_and(|v| !v.is_empty()),
                    has_pw: r.values.get("Password").is_some_and(|v| !v.is_empty()),
                    icon: ss(r.icon), thumb: r.thumb.clone(), portrait: r.portrait, favorite: r.favorite,
                    warn: r.level, badge: ss(&r.badge), ..empty
                }
            }
            Vis::Folder(k) => {
                let f = &self.folders[*k];
                let below: Vec<&Row> = self.rows.iter().filter(|r| r.folder == f.uuid || self.is_below(&r.folder, &f.uuid)).collect();
                let mut count = below.len() as i64;
                // Nur Unterordner, keine Einträge: keine Zahl zeigen (−1), ganz leer: „leer“ (0)
                if count == 0 && self.folders.iter().any(|g| g.parent == f.uuid) { count = -1; }
                Item {
                    title: ss(&f.name), folder: true, count: count as i32,
                    icon: ss(folder_glyph(&f.icon)), icon_img: self.folder_imgs.get(&f.uuid).cloned().unwrap_or_default(),
                    icon_tint: f.icon.starts_with("bank:"),
                    warn: below.iter().map(|r| r.level).max().unwrap_or(0), ..empty
                }
            }
        }
    }

    /// Liegt Ordner `child` (irgendwo) unterhalb von `ancestor`?
    fn is_below(&self, child: &str, ancestor: &str) -> bool {
        let mut cur = child.to_string();
        for _ in 0..32 {
            let Some(f) = self.folders.iter().find(|f| f.uuid == cur) else { return false };
            if f.parent == ancestor { return true; }
            if f.parent.is_empty() { return false; }
            cur = f.parent.clone();
        }
        false
    }

    /// Zeigen die Zeilen den Ordnerpfad? (Suche, Kategorie, Favoriten auf der Startseite)
    fn path_view(&self) -> bool { !self.query.trim().is_empty() || self.cat != ablauf::ALL }

    fn refresh_row(&self, i: usize) {
        for (p, (v, _)) in self.visible.iter().enumerate() {
            if *v == Vis::Entry(i) {
                let path = self.path_view() || self.visible[..p].iter().rev().find_map(|(v, _)| if let Vis::Header(h) = v { Some(h == &tr("sectionFavorites").to_uppercase()) } else { None }).unwrap_or(false);
                self.model.set_row_data(p, self.item(v, path));
            }
        }
    }

    fn refresh_folder_row(&self, k: usize) {
        if let Some(p) = self.visible.iter().position(|(v, _)| *v == Vis::Folder(k)) {
            self.model.set_row_data(p, self.item(&self.visible[p].0, false));
        }
    }

    /// Startseite neu aufbauen (wie 1.12): Suche flach; Kategorie flach; geöffneter Ordner mit Unterordnern und
    /// Einträgen; sonst „Ordner“ (oberste Ebene), Einträge ohne Ordner und „Favoriten“.
    fn apply_filter(&mut self, q: &str) {
        self.query = q.to_string();
        let q = q.trim().to_lowercase();
        if !self.cur_folder.is_empty() && !self.folders.iter().any(|f| f.uuid == self.cur_folder) { self.cur_folder.clear(); }
        let mut vis: Vec<(Vis, bool)> = vec![];
        if !q.is_empty() {
            for (i, r) in self.rows.iter().enumerate() {
                let path = folder_path(&self.folders, &r.folder).to_lowercase();
                if r.title.to_lowercase().contains(&q) || r.sub.to_lowercase().contains(&q) || path.contains(&q) { vis.push((Vis::Entry(i), true)); }
            }
        } else if self.cat != ablauf::ALL {
            for (i, r) in self.rows.iter().enumerate() { if r.cats.contains(&self.cat) { vis.push((Vis::Entry(i), true)); } }
        } else {
            let known: HashSet<&str> = self.folders.iter().map(|f| f.uuid.as_str()).collect();
            let cur = self.cur_folder.clone();
            let mut subs: Vec<usize> = self.folders.iter().enumerate().filter(|(_, f)| f.parent == cur).map(|(k, _)| k).collect();
            subs.sort_by_key(|&k| self.folders[k].name.to_lowercase());
            let entries: Vec<usize> = self.rows.iter().enumerate()
                .filter(|(_, r)| if cur.is_empty() { !known.contains(r.folder.as_str()) } else { r.folder == cur }).map(|(i, _)| i).collect();
            if cur.is_empty() {
                if !subs.is_empty() { vis.push((Vis::Header(tr("folders").to_uppercase()), false)); }
                for k in subs { vis.push((Vis::Folder(k), false)); }
                if !entries.is_empty() { vis.push((Vis::Header(tr("noFolder").to_uppercase()), false)); }
                for i in entries { vis.push((Vis::Entry(i), false)); }
                let favs: Vec<usize> = self.rows.iter().enumerate().filter(|(_, r)| r.favorite).map(|(i, _)| i).collect();
                if !favs.is_empty() { vis.push((Vis::Header(tr("sectionFavorites").to_uppercase()), false)); }
                for i in favs { vis.push((Vis::Entry(i), true)); }
            } else {
                for k in subs { vis.push((Vis::Folder(k), false)); }
                for i in entries { vis.push((Vis::Entry(i), false)); }
            }
        }
        let items: Vec<Item> = vis.iter().map(|(v, p)| self.item(v, *p)).collect();
        self.visible = vis.into_iter().map(|(v, _)| (v, 0)).collect();
        self.model.set_vec(items);
        let w = self.w();
        let f = self.folders.iter().find(|f| f.uuid == self.cur_folder);
        w.set_l_folder(ss(f.map(|f| f.name.clone()).unwrap_or_default()));
        w.set_l_folder_path(ss(f.map(|f| {
            let n = self.rows.iter().filter(|r| r.folder == f.uuid || self.is_below(&r.folder, &f.uuid)).count();
            let parent = folder_path(&self.folders, &f.parent);
            let mut p = [parent, trf("nEntries", &[("n", &n.to_string())])].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
            if self.archive().contains(&f.uuid) { p = format!("{p} · {}", tr("archive")); }
            p
        }).unwrap_or_default()));
        w.set_l_empty(ss(if self.model.row_count() > 0 { String::new() }
            else if !q.is_empty() { tr("readerEmpty") } else if self.cat == ablauf::EXPIRING { tr("readerNoneExpiring") } else { tr("noEntries") }));
        self.show_cats();
    }

    /// Chips der Kategorien (ausgeblendete fehlen); „Läuft ab“ mit Anzahl.
    fn show_cats(&self) {
        let w = self.w();
        let chips: Vec<CatChip> = self.cats.iter().filter(|c| !c.hidden).map(|c| {
            let n = self.rows.iter().filter(|r| r.cats.contains(&c.id)).count();
            let name = if c.id == ablauf::EXPIRING && n > 0 { format!("{} ({n})", ablauf::cat_name(c)) } else { ablauf::cat_name(c) };
            CatChip { name: ss(name), icon: ss(sym(&c.icon)), selected: c.id == self.cat, warn: c.id == ablauf::EXPIRING && n > 0 }
        }).collect();
        w.set_cats(Rc::new(VecModel::from(chips)).into());
    }

    fn archive(&self) -> HashSet<String> {
        self.vault.as_ref().map(|v| ablauf::archive_folders(v, &self.folders)).unwrap_or_default()
    }

    /// Sperre durch das System (Bildschirm aus, App verlassen). Ist kein Tresor offen, bleibt die Seite stehen,
    /// aber ein getipptes, nicht abgeschicktes Hauptpasswort verschwindet aus dem Feld.
    fn sperren(&mut self) {
        if self.vault.is_some() { self.lock() } else { self.w().set_pw(ss("")) }
    }

    fn lock(&mut self) {
        entwurf_handy::sichern(self);
        entwurf_handy::rest_speichern(self);
        gauth::leeren();
        anhang::vergessen();
        gestalt::vergessen(&self.w());
        typen::vergessen();
        self.w().global::<Kategorien>().set_offen(-1);
        self.vault = None;
        self.password.clear();
        self.password_frueher = None;
        self.rows.clear();
        self.visible.clear();
        self.folders.clear();
        self.folder_imgs.clear();
        self.img_cache.clear();
        self.cats.clear();
        self.cat = ablauf::ALL.into();
        self.cur_folder.clear();
        self.query.clear();
        self.trash.clear();
        self.model.set_vec(vec![]);
        self.generation += 1;
        self.close_detail();
        edit::reset(self);
        let w = self.w();
        w.set_pw(ss(""));
        w.set_query(ss(""));
        w.set_status(ss(""));
        w.set_vault_open(false);
        w.set_cats(Rc::new(VecModel::<CatChip>::default()).into());
        w.set_l_folder(ss(""));
        w.set_screen(ss("unlock"));
        sync_android::on_lock(self);
    }
}

fn logos_for(dir: &Path, d: &design::CardDesign, network: Option<&str>) -> card::Logos {
    card::logos_with(d, network, |n: &str| logolager::logo_datei(dir, n).map(|p| p.to_string_lossy().into_owned()))
}

fn face_of(e: &vault::Entry, t: &types::CardType, masked: bool) -> card::Face {
    let plain = |k: &str| e.get(k).map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    let on_card = |k: &str| plain(k).filter(|_| t.field(k).is_none_or(|f| f.show_on_card));
    card::Face { issuer: plain("Issuer"), product: plain("Product"), number: on_card("Card Number"), holder: on_card("Cardholder"),
                 expiry: on_card("Expiry"), valid_from: on_card("Valid From"), cvv: on_card("CVV"), network: plain("Network"), masked,
                 iban: on_card("IBAN"), phone: plain("Service Phone"),
               sperre: plain("Block Hotline Domestic"), sperre_ausland: plain("Block Hotline International"), web: plain("URL"),
                 barcode: plain("Barcode Value").map(|v| (e.get("Barcode Format").unwrap_or("code128").to_string(), v))
                     .filter(|(f, _)| strichcode::FORMATE_1D.contains(&f.as_str())) }
}

fn data_uri(name: &str, bytes: &[u8]) -> String {
    use base64::Engine;
    let n = name.to_lowercase();
    let mime = if n.ends_with(".png") { "image/png" } else if n.ends_with(".jpg") || n.ends_with(".jpeg") { "image/jpeg" } else if n.ends_with(".webp") { "image/webp" }
        else if n.ends_with(".gif") { "image/gif" } else if n.ends_with(".svg") { "image/svg+xml" } else { "application/octet-stream" };
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// PNG (eigenes Ordnerbild) in die Pixelgröße w × h bringen.
fn png_image(png: &[u8], w: u32, h: u32) -> Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>> {
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><image xlink:href=\"{}\" x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" preserveAspectRatio=\"xMidYMid meet\"/></svg>", data_uri("bild.png", png));
    card::rasterize(&svg, w, h)
}

// ---- Entsperren --------------------------------------------------------------------------------

/// Tresor des Sperrbildschirms mit dem getippten Hauptpasswort entsperren.
fn unlock_typed(pw: String) {
    let Some((dir, w)) = with_st(|s| (s.data_dir.clone(), s.w())) else { return };
    match vault_path(&dir) {
        Some(p) => start_unlock(p, pw, true),
        None => w.set_status(ss(trf("andNoVaultIn", &[("path", &dir.display().to_string())]))),
    }
}

/// `typed`: Hauptpasswort eingetippt (true) oder per Fingerabdruck entschlüsselt (false).
fn start_unlock(path: PathBuf, pw: String, typed: bool) {
    let Some((dir, w)) = with_st(|s| (s.data_dir.clone(), s.w())) else { return };
    w.set_busy(true);
    w.set_status(ss(""));
    std::thread::spawn(move || {
        let t0 = Instant::now();
        // Gewählter Speicherort (Cloud-Ordner o. Ä.): neuere Fassung holen, sonst die Kopie auf dem Gerät.
        let g = orte::holen(&dir, &path);
        let mut r = schluessel::oeffnen(&path, &pw);
        let mut hinweis = g.hinweis;
        if let Ok(v) = r.as_mut() {
            sicherungen::kopie_loesen(&dir, v);
            let mut offen = g.hochladen;
            if let Some(fern) = g.zusammenfuehren.as_ref() {
                match orte::einarbeiten(&dir, v, fern, &pw, None) {
                    Ok(()) => { offen = true; hinweis = trf("andOrtMerged", &[("place", &orte::von(&dir, &path).map(|o| o.anzeige).unwrap_or_default())]); }
                    Err(f) => hinweis = f,
                }
            }
            if offen {
                match orte::hochladen(&dir, &path) { Ok(None) => {} Ok(Some(_)) => hinweis = tr("andMergeLater"), Err(f) => hinweis = f }
            }
        }
        let ms = t0.elapsed().as_millis();
        log::info!("Entsperren: {ms} ms");
        let _ = slint::invoke_from_event_loop(move || {
            let falsch = matches!(r, Err(vault::VaultError::WrongPassword));
            if falsch && !typed { bio::veraltet(&path); return; }
            let ok = r.is_ok();
            with_st(|s| s.unlock_typed = Some(typed));
            opened(r, pw, ms);
            if hinweis.is_empty() { return; }
            if ok { flash(hinweis); }
            // Mit der neueren Fassung kann auch ein neues Hauptpasswort gekommen sein.
            else if falsch && g.ersetzt { w_status(format!("{} {hinweis} {}", tr("andWrongPassword"), tr("andPwMaybeChanged"))); }
        });
    });
}

fn w_status(text: String) { with_st(|s| { let w = s.w(); w.set_status_ok(false); w.set_status(ss(text)); }); }

/// Auftrag für den Zeichen-Faden: Kartenminiatur bzw. Ordnerbild.
enum Job {
    Thumb { i: usize, key: String, bild: sonder::Bild, px: f64 },
    Logo { k: usize, key: String, src: String, w: u32, h: u32 },
    Png { k: usize, key: String, png: Vec<u8>, w: u32, h: u32 },
}

fn opened(r: Result<vault::Vault, vault::VaultError>, pw: String, unlock_ms: u128) {
    let Some(w) = with_st(|s| s.w()) else { return };
    w.set_busy(false);
    let mut v = match r {
        Ok(v) => v,
        Err(vault::VaultError::WrongPassword) => { w.set_status_ok(false); w.set_status(ss(tr("andWrongPassword"))); w.set_pw(ss("")); return; }
        Err(e) => { w.set_status_ok(false); w.set_status(ss(trf("andKtError", &[("error", &e.to_string())]))); return; }
    };
    let t0 = Instant::now();
    let (mut live, _) = v.entries();
    live.sort_by(|a, b| b.favorite.cmp(&a.favorite).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    let (top, bottom) = insets_px();
    let scale = w.window().scale_factor();
    if top > 0 || bottom > 0 {
        w.set_top_inset(top as f32 / scale + 4.0);
        w.set_bottom_inset(bottom as f32 / scale + 4.0);
    }
    let large = with_st(|s| s.cfg.icons_large).unwrap_or(false);
    // Miniaturbreite wie in android.slint (54 bzw. 82 px), Ordnerlogo 40 × 24 bzw. 54 × 32 px.
    let tpx = ((if large { 82.0 } else { 54.0 }) * scale).round() as f64;
    let (lw, lh) = (((if large { 54.0 } else { 40.0 }) * scale).round() as u32, ((if large { 32.0 } else { 24.0 }) * scale).round() as u32);
    let ipx = (28.0 * scale).round() as u32;
    let mut jobs: Vec<Job> = vec![];
    let (generation, due, widgets) = with_st(|s| {
        s.rows.clear();
        let logo_dir = s.data_dir.join("logos");
        let ts = s.cfg.text_style;
        let list_icons = s.cfg.list_icons;
        s.folders = v.folders();
        s.folder_imgs.clear();
        s.cats = ablauf::categories(&v);
        if !s.cats.iter().any(|c| c.id == s.cat) { s.cat = ablauf::ALL.into(); }
        let archive = ablauf::archive_folders(&v, &s.folders);
        for (k, f) in s.folders.iter().enumerate() {
            if let Some(b) = f.icon.strip_prefix("bank:") {
                let Some(src) = bank_logo(&logo_dir, b) else { continue };
                let key = format!("flogo|{src}|{lw}|{lh}");
                match s.img_cache.get(&key) { Some(i) => { s.folder_imgs.insert(f.uuid.clone(), i.clone()); } None => jobs.push(Job::Logo { k, key, src, w: lw, h: lh }) }
            } else if f.icon == "img" {
                let Some(png) = f.icon_png.clone() else { continue };
                let key = format!("fimg|{}|{}|{ipx}", f.uuid, png.len());
                match s.img_cache.get(&key) { Some(i) => { s.folder_imgs.insert(f.uuid.clone(), i.clone()); } None => jobs.push(Job::Png { k, key, png, w: ipx, h: ipx }) }
            }
        }
        for e in &live {
            let t = typ(&v, &e.type_id);
            let is_card = t.show_as_card || e.design.is_some();
            let st = ablauf::status(&s.cfg, &t, e, &archive);
            // Diskret: Karten ohne Nummer, nur Name und Miniatur; Zugänge mit Benutzername.
            // KeePass-Feldverweise aufgelöst: Untertitel, Suche und Schnellkopie zeigen den echten Wert.
            let werte = verweise::aufgeloest(&live, e).0;
            let sub = if is_card { String::new() } else { werte.get("UserName").unwrap_or("").to_string() };
            let cats = s.cats.iter().filter(|c| ablauf::cat_matches(c, e, &t, st)).map(|c| c.id.clone()).collect();
            let mut row = Row { title: if werte.title.is_empty() { tr("untitled") } else { werte.title.clone() }, sub, is_card, uuid: e.uuid.clone(), values: werte.values,
                                folder: e.folder.clone(), favorite: e.favorite, icon: sym(&t.icon), thumb: Image::default(), portrait: false,
                                level: ablauf::level(st), badge: ablauf::badge(e, st), cats };
            if is_card {
                let d = design_of(s, e, &t);
                // Diskrete Kachel: Nummern verdeckt, Pass als Umschlag, keine QR-Codes (wie die Kacheln am PC).
                let bild = sonder::bild(Some(&v), &logo_dir, &d, e, &t, false, true, s.cfg.mask_zero, s.cfg.style(), &[]);
                row.portrait = bild.portrait;
                if list_icons {
                    let key = format!("thumb|{}|{}|{tpx}|{ts}|{}", e.uuid, e.modified, s.cfg.mask_zero);
                    match s.img_cache.get(&key) {
                        Some(i) => row.thumb = i.clone(),
                        None => jobs.push(Job::Thumb { i: s.rows.len(), key, bild, px: tpx }),
                    }
                }
            }
            s.rows.push(row);
        }
        let types = |id: &str| typ(&v, id);
        let due = ablauf::faellig_json(&s.cfg, &live, &types, &archive);
        let widgets = widget::abgleich(&widget::ablage(&s.data_dir), &widget::tresor(&v.path), &live, &types);
        s.vault = Some(v);
        s.password = pw;
        let q = s.query.clone();
        s.apply_filter(&q);
        (s.generation, due, widgets)
    }).unwrap_or_default();
    if let Some((dir, p)) = with_st(|s| s.vault.as_ref().map(|v| (s.data_dir.clone(), v.path.clone()))).flatten() {
        merker::geoeffnet(&dir, &p);
        // Termine für die tägliche Prüfung bei gesperrtem Tresor (9.5); danach plant das System neu.
        merker::faellig_setzen(&dir, &p, Some(due));
        call_void("scheduleDue");
    }
    apple_ablage();
    if widgets { call_void("refreshWidgets"); }
    if unlock_ms > 0 { log::info!("Entsperrt in {unlock_ms} ms, Liste in {} ms", t0.elapsed().as_millis()); }
    refresh_vaults(&w);
    w.set_vault_name(ss(with_st(|s| s.vault.as_ref().map(|v| v.name())).flatten().unwrap_or_default()));
    w.set_vault_open(true);
    w.set_bio_enrolled(bio::ok());
    sync_android::after_unlock();
    let scr = w.get_screen();
    if scr == "unlock" || scr == "adopt" {
        w.set_screen(ss("list"));
        if !reminder_after_unlock() { nach_entsperren(); }
    }
    let n = jobs.len();
    std::thread::spawn(move || {
        let t0 = Instant::now();
        for job in jobs {
            match job {
                Job::Thumb { i, key, bild, px } => {
                    let Some(buf) = bild.raster(px) else { continue };
                    let _ = slint::invoke_from_event_loop(move || {
                        with_st(|s| {
                            let img = Image::from_rgba8_premultiplied(buf);
                            if s.img_cache.len() > 800 { s.img_cache.clear(); }
                            s.img_cache.insert(key, img.clone());
                            if s.generation != generation || i >= s.rows.len() { return; }
                            s.rows[i].thumb = img;
                            s.refresh_row(i);
                        });
                    });
                }
                Job::Logo { k, key, src, w, h } => {
                    let Some(buf) = card::logo_mark(&src, w, h) else { continue };
                    let _ = slint::invoke_from_event_loop(move || folder_img_done(generation, k, key, Image::from_rgba8(buf)));
                }
                Job::Png { k, key, png, w, h } => {
                    let Some(buf) = png_image(&png, w, h) else { continue };
                    let _ = slint::invoke_from_event_loop(move || folder_img_done(generation, k, key, Image::from_rgba8_premultiplied(buf)));
                }
            }
        }
        log::info!("{n} Bilder: {} ms", t0.elapsed().as_millis());
    });
    // Nach einem Abgleich/einer Änderung: offene Detailansicht mit dem neuen Stand zeigen (oder schließen, falls gelöscht).
    if w.get_screen() == "detail" {
        if let Some(uuid) = with_st(|s| s.detail.as_ref().map(|d| d.uuid.clone())).flatten() { open_uuid_ex(&uuid, false); }
    }
    if w.get_screen() == "trash" { edit::refresh_trash(); }
}

fn folder_img_done(generation: u64, k: usize, key: String, img: Image) {
    with_st(|s| {
        s.img_cache.insert(key, img.clone());
        if s.generation != generation || k >= s.folders.len() { return; }
        s.folder_imgs.insert(s.folders[k].uuid.clone(), img);
        s.refresh_folder_row(k);
    });
}

fn design_of(s: &St, e: &vault::Entry, t: &types::CardType) -> design::CardDesign {
    e.design.clone().or_else(|| t.default_design_id.as_deref().and_then(|id| s.tpl.design_by_id(id)).cloned())
        .unwrap_or_else(design::CardDesign::fallback)
}

fn field_label(f: &types::FieldDef) -> String {
    if let Some(k) = f.label_key.as_deref().filter(|k| i18n::has(k)) { return tr(k); }
    if let Some(c) = f.custom_label.as_deref().filter(|c| !c.trim().is_empty()) { return c.to_string(); }
    f.key.clone()
}

fn option_label(f: &types::FieldDef, v: &str) -> String {
    let t_or = |k: String| if i18n::has(&k) { tr(&k) } else { v.to_string() };
    match f.key.as_str() {
        "Network" | "Network 2" => t_or(format!("network_{v}")),
        "Card Kind" => t_or(format!("cardKind_{v}")),
        "Document Type" => t_or(format!("docType_{v}")),
        "Account Type" => t_or(format!("accountType_{v}")),
        "WiFi Security" => if v == "none" { tr("wifiSecurity_none") } else { doks::wifi_security_label(v) },
        "EAP Method" => v.to_uppercase(),
        "Phase 2" => if v == "none" { tr("wifiPhase2_none") } else { doks::wifi_phase2_label(v) },
        "Barcode Format" => match v {
            "none" => tr("barcode_none"),
            _ => { let n = strichcode::format_name(v); if n.is_empty() { v.into() } else { n.into() } }
        },
        "Code Design" => t_or(format!("codeDesign_{v}")),
        "Brand Color" => t_or(format!("brandColor_{v}")),
        "Provider" => doks::provider(v).map(|p| p.1.to_string()).unwrap_or_else(|| t_or(format!("provider_{v}"))),
        "Program" => vielflieger::programm(v).map(|p| p.name.clone()).unwrap_or_else(|| if v == "other" { tr("program_other") } else { v.to_string() }),
        "Card Design" => t_or(format!("cardDesign_{v}")),
        "Seat Preference" => t_or(format!("seat_{v}")),
        "Sex" => t_or(format!("sex_{v}")),
        "Entries" => t_or(format!("entries_{v}")),
        "Billing Cycle" => t_or(format!("billing_{v}")),
        "Notice Period" => t_or(format!("notice_{v}")),
        _ => v.to_string(),
    }
}

/// Anzeigedauer eines Hinweises: kurze Texte 4 s, längere nach Lesezeit, höchstens 10 s.
fn hinweis_dauer(text: &str) -> std::time::Duration {
    std::time::Duration::from_millis((2000 + 60 * text.chars().count() as u64).clamp(4000, 10_000))
}

#[test]
fn hinweise_stehen_nach_lesezeit() {
    assert_eq!(hinweis_dauer("Kopiert").as_millis(), 4000);
    assert_eq!(hinweis_dauer(&"x".repeat(100)).as_millis(), 8000);
    assert_eq!(hinweis_dauer(&"x".repeat(500)).as_millis(), 10_000);
}

/// Kurzer Hinweis unten in der App (verschwindet nach [`hinweis_dauer`]).
fn flash(msg: impl Into<String>) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let msg = msg.into();
    let dauer = hinweis_dauer(&msg);
    w.set_status(ss(msg));
    w.set_status_ok(true);
    // Nur die jüngste Meldung räumt auf, sonst verschwindet eine neue mit dem Zeitgeber der vorigen.
    thread_local!(static NR: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
    let nr = NR.with(|n| { n.set(n.get().wrapping_add(1)); n.get() });
    let ww = w.as_weak();
    slint::Timer::single_shot(dauer, move || {
        if NR.with(|n| n.get()) != nr { return; }
        if let Some(w) = ww.upgrade() { w.set_status(ss("")); w.set_status_ok(false); }
    });
}

/// Kopieren mit Hinweis oben in der App; die Löschzeit kommt aus den Einstellungen.
fn copy_value(label: &str, value: &str) {
    let Some((secs, text)) = with_st(|s| (s.cfg.clip_secs(), s.cfg.copied_text(label))) else { return };
    copy_to_clipboard(label, value, secs);
    flash(text);
}

/// Zeile in der Liste angetippt: Ordner öffnen, Eintrag öffnen.
fn open_entry(p: usize) {
    let hit = with_st(|s| s.visible.get(p).map(|(v, _)| v.clone())).flatten();
    match hit {
        Some(Vis::Folder(k)) => {
            with_st(|s| {
                s.cur_folder = s.folders[k].uuid.clone();
                s.query.clear();
                s.w().set_query(ss(""));
                s.apply_filter("");
            });
        }
        Some(Vis::Entry(i)) => {
            if let Some(uuid) = with_st(|s| s.rows.get(i).map(|r| r.uuid.clone())).flatten() { open_uuid(&uuid); }
        }
        _ => {}
    }
}

/// Eine Ebene höher (Zurück im geöffneten Ordner).
fn folder_up() -> bool {
    with_st(|s| {
        if s.cur_folder.is_empty() { return false; }
        s.cur_folder = s.folders.iter().find(|f| f.uuid == s.cur_folder).map(|f| f.parent.clone()).unwrap_or_default();
        s.apply_filter("");
        true
    }).unwrap_or(false)
}

/// CatChip angetippt: Kategorie wählen (oberste Ebene der Startseite).
fn cat_pick(i: usize) {
    with_st(|s| {
        let Some(c) = s.cats.iter().filter(|c| !c.hidden).nth(i) else { return };
        s.cat = c.id.clone();
        s.cur_folder.clear();
        let q = s.query.clone();
        s.apply_filter(&q);
    });
}

fn open_uuid(uuid: &str) { open_uuid_ex(uuid, true) }

/// Gruppenüberschrift: eingebaute übersetzt, eigene wie eingegeben.
fn group_label(g: &str) -> String { t_or(&format!("group_{g}"), g) }

/// Detailansicht füllen (wie refresh_detail am PC); `show` wechselt auf den Bildschirm „detail“ (sonst nur auffrischen).
fn open_uuid_ex(uuid: &str, show: bool) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let job = with_st(|s| {
        let archive = s.archive();
        let (live, _) = s.vault.as_mut()?.entries();
        let Some(roh) = live.iter().find(|e| e.uuid == uuid).cloned() else { s.close_detail(); return None };
        // KeePass-Feldverweise und Platzhalter für Anzeige und Kopieren auflösen; gespeichert bleibt der Rohtext.
        let (e, verweise) = verweise::aufgeloest(&live, &roh);
        let t = typ(s.vault.as_ref()?, &e.type_id);
        let neuigkeit = !bank::abweichungen(s, &roh, &t).is_empty();
        let is_card = t.show_as_card || e.design.is_some();
        let st = ablauf::status(&s.cfg, &t, &e, &archive);
        let fields = sonder::all_fields(&e, &t);
        // Ausweise, Pässe, Visa: Nummern wie auf dem Dokument („1. Name“, „4a Ausstellungsdatum“), aus dessen Vorlage
        let nummern = gemeinsam::feldnummern(&t, &e);
        let mut rows: Vec<DRow> = vec![];
        let mut notes = String::new();
        for g in types::group_order(&fields) {
            let mut first = true;
            for f in fields.iter().filter(|f| f.group == g && !types::INTERNAL_KEYS.contains(&f.key.as_str()) && !totp::is_otp_key(&f.key)) {
                let Some(raw) = e.get(&f.key).filter(|v| !v.trim().is_empty()) else { continue };
                // Notizen stehen in einem eigenen Block unter den Details.
                if f.key == "Notes" { notes = raw.to_string(); continue; }
                let mut label = gemeinsam::nummeriert(&nummern, &f.key, &field_label(f));
                // Aufgelöster Verweis: dezent an der Bezeichnung kennzeichnen
                if let Some(b) = verweise.get(&f.key) { label = format!("{label} · {}", tr(if b.fehler { "refBrokenShort" } else { "refShort" })); }
                let display = match f.kind.as_str() {
                    "pan" => card::format_pan(raw),
                    "iban" => card::group4(raw),
                    "select" | "select_free" => option_label(f, raw),
                    "boolean" => if raw == "true" { tr("yes") } else { tr("no") },
                    // Ältere Einträge: Datum einheitlich TT.MM.JJJJ zeigen (gespeichert bleibt, was da steht).
                    "date" => ablauf::normalize_date(raw, &f.key).unwrap_or_else(|| raw.to_string()),
                    _ => raw.to_string(),
                };
                let mut kind = match f.kind.as_str() { "link" => "url", "url" => "url", "email" => "email", "phone" => "phone", "pan" | "iban" | "bic" => "pan", _ => "text" }.to_string();
                if f.key == "URL" { kind = "url".into(); }
                // Android-Apps lassen sich auf iPhone und iPad nicht öffnen.
                if cfg!(target_os = "ios") && raw.trim().starts_with("androidapp://") { kind = "text".into(); }
                // Textfeld mit Webadresse (z. B. „Banking-App“ mit Play-Store-Link): wie ein Link öffnen
                if kind == "text" && !f.protected && { let r = raw.trim().to_ascii_lowercase(); (r.starts_with("https://") || r.starts_with("http://")) && !r.contains(' ') } { kind = "url".into(); }
                let mut copy = klickfeld::reiner_wert(&f.kind, &f.key, raw);
                // Verknüpftes Konto/Karte: Sprung zum Eintrag gleichen Titels
                if f.key == "Linked Account" {
                    if let Some(x) = live.iter().find(|x| x.uuid != e.uuid && x.title.trim().eq_ignore_ascii_case(raw.trim())) { kind = "entry".into(); copy = x.uuid.clone(); }
                }
                rows.push(DRow { header: if first { group_label(&g).to_uppercase() } else { String::new() }, label, value: display, secret: f.protected,
                                 kind, warn: ablauf::field_warn(&t, &e, &f.key, raw, st), copy, key: f.key.clone(), auf_karte: klickfeld::anklickbar(&f.kind, &f.key) });
                first = false;
            }
        }
        // Passkey aus KeePassXC: lesbare Angabe; der private Schlüssel wird nie gezeigt oder kopiert.
        if let Some((rp, user)) = verweise::passkey(&e) {
            let site = if rp.is_empty() { tr("passkeyUnknownSite") } else { rp };
            let value = if user.is_empty() { trf("passkeyFor", &[("site", &site)]) } else { trf("passkeyForUser", &[("site", &site), ("user", &user)]) };
            rows.push(DRow { header: tr("passkey").to_uppercase(), label: tr("passkey"), value: value.clone(), kind: "text".into(), copy: value, key: "Passkey".into(), ..Default::default() });
        }
        // Vielfliegerkonto: Vorteile der Stufe, bei Partnern, Allianz, nächste Stufe (eingebaute Programmdaten).
        if t.id == "frequent_flyer" {
            let get = |k: &str| e.get(k).map(String::from);
            // Jede Listenzeile (Vorteil) als eigene Zeile, wie unter Windows.
            let mut n = 0;
            for (label, value) in vielflieger::vorteil_zeilen(&get, &|k: &str, a: &[(&str, &str)]| trf(k, a)) {
                for (j, zeile) in value.split('\n').filter(|z| !z.trim().is_empty()).enumerate() {
                    let header = if n == 0 { tr("ffBenefitsHead").to_uppercase() } else { String::new() };
                    let l = if j == 0 { label.clone() } else { String::new() };
                    rows.push(DRow { header, label: l, value: zeile.to_string(), kind: "text".into(), copy: zeile.trim_start_matches("• ").to_string(), key: format!("ff:{n}"), ..Default::default() });
                    n += 1;
                }
            }
        }
        // ESTA: was heute gilt und die Regeln dazu, wie am PC
        if esta::ist_esta(&e) {
            for (n, z) in esta::zeilen(&e, &live, ablauf::today(), &|k, a| trf(k, a)).into_iter().enumerate() {
                let header = if n == 0 { trf("estaHead", &[("date", esta::STAND)]).to_uppercase() } else { String::new() };
                rows.push(DRow { header, label: z.label, copy: z.wert.clone(), value: z.wert, warn: z.warn, kind: if z.url { "url" } else { "text" }.into(), key: format!("esta:{n}"), ..Default::default() });
            }
        }
        // Bankkarte ↔ Konto-Karte mit GiroCode (gleiche IBAN): Verknüpfung als Zeile direkt hinter der IBAN (13.2).
        let v = s.vault.as_ref()?;
        let links = gemeinsam::giro_links(&live, &e, &t, &|id| typ(v, id).is_payment_card);
        let can_guest = t.id == "wifi" && sonder::qr_of(&e, &t).is_some();
        let can_giro = gemeinsam::kann_giro(&t, &e, links.len());
        let at = rows.iter().position(|r| r.key == "IBAN").map(|i| i + 1).unwrap_or(rows.len());
        for (k, (label, x)) in links.iter().enumerate() {
            let header = if k == 0 && rows.is_empty() { group_label("account_secrets").to_uppercase() } else { String::new() };
            let title = if x.title.trim().is_empty() { type_name(&typ(v, &x.type_id)) } else { x.title.clone() };
            rows.insert(at + k, DRow { header, label: tr(label), value: title, kind: "entry".into(), copy: x.uuid.clone(), key: format!("giro:{}", x.uuid), ..Default::default() });
        }
        // Zwei-Faktor-Code statt der Felder mit dem Geheimnis: hinter dem Passwort, sonst am Ende. Antippen kopiert.
        let totp_code = totp::from_values(&e.values);
        if totp_code.is_some() {
            let at = ["Password", "UserName"].iter().find_map(|k| rows.iter().position(|r| r.key == *k)).map(|i| i + 1);
            let header = if at.is_none() { tr("totpHead").to_uppercase() } else { String::new() };
            rows.insert(at.unwrap_or(rows.len()), DRow { header, label: tr("field_totp"), kind: "totp".into(), copy: totp::CODE_FIELD.into(), key: totp::KEY_OTP.into(), ..Default::default() });
        }
        // Reisepass: eingetragene Visa als Tabelle (14.6), auf dem Handy je Visum eine Zeile untereinander.
        let pass = gemeinsam::ist_pass(&t, &e);
        let visa = if pass { gemeinsam::visa_zeilen(&live, e.get("Document Number").unwrap_or(""), sprache::aktuell()) } else { vec![] };
        let visa_rows: Vec<VisaRow> = visa.iter().map(|(z, x)| {
            let warn = if z.abgelaufen { String::new() } else { ablauf::badge(x, ablauf::status(&s.cfg, &typ(v, &x.type_id), x, &archive)) };
            visa_row(z, warn)
        }).collect();
        let visa_ids: Vec<String> = visa.iter().map(|(z, _)| z.uuid.clone()).collect();
        // Gespeichertes Foto der Datenseite (Visum: der Visumseite), 14.17; dekodiert wird im Hintergrund.
        let foto = gemeinsam::seitenfoto_label(&t).and_then(|l| gemeinsam::seitenfoto(&e).and_then(|n| v.attachment(&e.uuid, &n)).map(|b| (tr(l), b)));
        w.set_d_attachments(Rc::new(VecModel::from(e.attachments.iter().map(ss).collect::<Vec<_>>())).into());
        w.set_d_visa_show(pass);
        w.set_d_visas(Rc::new(VecModel::from(visa_rows)).into());
        w.set_d_can_giro(can_giro);
        w.set_d_can_guest(can_guest);
        match &foto {
            Some((l, _)) => w.set_d_page_photo_label(ss(l.to_uppercase())),
            None => { w.set_d_page_photo_label(ss("")); w.set_d_page_photo(Image::default()); }
        }
        if let Some((_, bytes)) = foto {
            let u = uuid.to_string();
            std::thread::spawn(move || {
                let Some(buf) = foto_puffer(&bytes, 1600) else { return };
                let _ = slint::invoke_from_event_loop(move || {
                    with_st(|s| { if s.detail.as_ref().is_some_and(|d| d.uuid == u) { s.w().set_d_page_photo(Image::from_rgba8(buf)); } });
                });
            });
        }
        let mrz = sonder::mrz_of(&e, &t);
        let keep = s.detail.as_ref().filter(|d| d.uuid == uuid);
        let (back_shown, revealed) = keep.map(|d| (d.back_shown, d.revealed.clone())).unwrap_or_default();
        let code = codezeigen::code_of(&e, &t);
        // Code-Karten: „Code abspielen“ statt des QR-Knopfs
        let qr = if code.is_some() { None } else { sonder::qr_of(&e, &t) };
        let app_url = (t.id == "payment_service").then(|| e.get("URL").filter(|u| !u.trim().is_empty() && !(cfg!(target_os = "ios") && u.trim().starts_with("androidapp://"))).map(String::from)
            .or_else(|| sonder::provider_web(e.get("Provider").unwrap_or("")).map(String::from))).flatten();
        // Bilder der Karte (unmaskiert); gerastert wird im Hintergrund.
        let svg = is_card.then(|| {
            let d = design_of(s, &e, &t);
            let logo_dir = s.data_dir.join("logos");
            let v = s.vault.as_ref();
            (sonder::bild(v, &logo_dir, &d, &e, &t, false, false, false, s.cfg.style(), &[]), sonder::bild(v, &logo_dir, &d, &e, &t, true, false, false, s.cfg.style(), &[]))
        });
        let portraits = svg.as_ref().map(|(f, b)| (f.portrait, b.portrait)).unwrap_or_default();
        let jobs = svg.as_ref().map(|(f, b)| (f.svg.clone(), f.portrait, b.svg.clone(), b.portrait));
        s.detail = Some(Detail { uuid: uuid.to_string(), front: Image::default(), back: Image::default(), back_shown, rows, revealed, svg, sonderkarte: gemeinsam::sonderkarte(&t.id), mrz: mrz.clone(), qr: qr.clone(), code: code.clone(), app_url: app_url.clone(), visas: visa_ids, totp: totp_code });
        w.set_d_title(ss(if e.title.is_empty() { tr("untitled") } else { e.title.clone() }));
        w.set_d_sub(ss(if is_card { String::new() } else { e.get("UserName").unwrap_or("").to_string() }));
        let path = folder_path(&s.folders, &e.folder);
        w.set_d_path(ss([type_name(&t), path].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")));
        w.set_d_favorite(e.favorite);
        w.set_d_is_card(is_card);
        w.set_d_portrait(portraits.0);
        w.set_d_portrait_back(portraits.1);
        let (banner, red) = ablauf::banner(&t, &e, st);
        w.set_d_banner(ss(banner));
        w.set_d_banner_red(red);
        w.set_d_neuigkeit(neuigkeit);
        // Hotel-WLAN nach der Abreise: Verschieben ins Archiv vorschlagen.
        w.set_d_banner_action(ss(if t.id == "wifi" && red { tr("moveToArchive") } else { String::new() }));
        w.set_d_notes(ss(&notes));
        w.set_d_notes_ref(verweise.contains_key("Notes"));
        w.set_d_modified(ss(trf("modifiedOn", &[("date", &chrono::Local.from_utc_datetime(&e.modified).format(i18n::datumsformat(sprache::aktuell())).to_string())])));
        w.set_d_qr(ss(qr.as_ref().map(|q| q.0.clone()).unwrap_or_default()));
        w.set_d_code(code.is_some());
        w.set_d_has_app(app_url.is_some());
        // Ausweise und Pässe: MRZ aus den Feldern berechnet, mit Prüfung der Prüfziffern.
        let refs: Vec<&str> = mrz.iter().map(String::as_str).collect();
        match sonder::mrz_image(&mrz, w.get_dark(), w.window().scale_factor()) {
            Some((img, ratio)) => {
                let checks = doks::mrz::verify(&refs).map(|c| (c.iter().filter(|x| **x).count(), c.len()));
                w.set_d_mrz(img);
                w.set_d_mrz_ratio(ratio);
                w.set_d_mrz_text(ss(match checks { Some((ok, n)) if ok == n => trf("mrzChecksOk", &[("n", &n.to_string())]), Some(_) => tr("mrzChecksBad"), None => String::new() }));
                w.set_d_mrz_bad(checks.is_some_and(|(ok, n)| ok != n));
                w.set_d_mrz_show(true);
            }
            None => w.set_d_mrz_show(false),
        }
        s.show_detail();
        if show { w.set_screen(ss("detail")); }
        jobs
    }).flatten();
    let Some((front, fp, back, bp)) = job else { return };
    let scale = w.window().scale_factor();
    let width_px = ((w.window().size().width as f32 - 32.0 * scale).min(440.0 * scale)).max(64.0) as f64;
    let uuid = uuid.to_string();
    std::thread::spawn(move || {
        for (back_side, svg, portrait) in [(false, front, fp), (true, back, bp)] {
            let b = sonder::Bild { svg, portrait };
            let Some(buf) = b.raster(width_px) else { continue };
            let uuid = uuid.clone();
            let _ = slint::invoke_from_event_loop(move || {
                with_st(|s| {
                    let Some(dt) = s.detail.as_mut().filter(|dt| dt.uuid == uuid) else { return };
                    let img = Image::from_rgba8_premultiplied(buf);
                    if back_side { dt.back = img } else { dt.front = img }
                    s.show_detail();
                });
            });
        }
    });
}

thread_local! { static UHR: slint::Timer = slint::Timer::default(); }

/// Zeile der Detailansicht angetippt: Geheimes aufdecken, sonst kopieren.
fn d_tap(i: usize) {
    let secret = with_st(|s| s.detail.as_ref().and_then(|d| d.rows.get(i).map(|r| r.secret))).flatten();
    match secret {
        Some(true) => d_reveal(i),
        Some(false) => d_copy(i),
        None => {}
    }
}

fn d_reveal(i: usize) {
    with_st(|s| { if let Some(d) = s.detail.as_mut() { if !d.revealed.remove(&i) { d.revealed.insert(i); } } s.show_detail(); });
}

fn d_copy(i: usize) {
    let Some(r) = with_st(|s| s.detail.as_ref().and_then(|d| d.rows.get(i).cloned())).flatten() else { return };
    // Zwei-Faktor-Code: der gerade gültige
    if r.kind == "totp" {
        if let Some(c) = with_st(|s| s.detail.as_ref().and_then(|d| d.totp.as_ref().map(totp::Totp::code))).flatten() { copy_value(&r.label, &c); }
        return;
    }
    // Verknüpfter Eintrag: Titel kopieren, nicht die Kennung
    let v = if r.kind == "entry" { r.value.clone() } else { r.copy.clone() };
    copy_value(&r.label, &v);
}

/// Öffnen-Knopf: Adresse im Browser, E-Mail, Anruf oder Sprung zum verknüpften Eintrag.
fn d_open(i: usize) {
    let Some(r) = with_st(|s| s.detail.as_ref().and_then(|d| d.rows.get(i).cloned())).flatten() else { return };
    match r.kind.as_str() {
        "entry" => open_uuid(&r.copy),
        "email" => open_url(&format!("mailto:{}", r.copy.trim())),
        "phone" => open_url(&format!("tel:{}", r.copy.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect::<String>())),
        _ => {
            let u = r.copy.trim();
            open_url(&if u.contains("://") { u.to_string() } else { format!("https://{u}") });
        }
    }
}

fn open_url(url: &str) {
    #[cfg(target_os = "ios")]
    if ios::url(url) { return; }
    // Findet das System keine passende App, meldet es sich über `hinweis`.
    if with_activity(|env, act| { let s = env.new_string(url)?; env.call_method(act, "openUrl", "(Ljava/lang/String;)V", &[JValue::Object(&s)])?; Ok(()) }).is_none() {
        flash(tr("openFailed"));
    }
}

fn d_flip() {
    with_st(|s| { if let Some(d) = s.detail.as_mut() { d.back_shown = !d.back_shown; } s.show_detail(); });
}

/// Tippen auf die Karte (fx, fy = Anteil der gezeigten Seite): Steht dort ein Datenfeld, wird es kopiert, sonst dreht sie sich.
fn karte_getippt(zoom: bool, fx: f64, fy: f64) {
    let innen = (0.0..=1.0).contains(&fx) && (0.0..=1.0).contains(&fy);
    let feld = innen.then(|| gezeigte_seite(zoom)).flatten()
        .and_then(|(svg, felder, gekennzeichnet)| klickfeld::finden(card::texte_bei(&svg, fx, fy), &felder, gekennzeichnet).cloned());
    match feld {
        Some(f) => copy_value(&f.label, &f.wert),
        None if zoom => zoom_flip(),
        None => d_flip(),
    }
}

/// Gezeigte Seite der offenen Karte: Bild, kopierbare Felder und ob das Bild seine Felder kennzeichnet (Bankkarten).
fn gezeigte_seite(zoom: bool) -> Option<(String, Vec<klickfeld::Feld>, bool)> {
    with_st(|s| {
        let d = s.detail.as_ref()?;
        let (vorn, hinten) = d.svg.as_ref()?;
        let back = if zoom { s.zoom_back } else { d.back_shown };
        let bild = if back { hinten } else { vorn };
        let mut felder: Vec<klickfeld::Feld> = d.rows.iter().filter(|r| r.auf_karte)
            .map(|r| klickfeld::Feld { key: r.key.clone(), label: r.label.clone(), wert: r.copy.clone(), geheim: r.secret }).collect();
        if !d.mrz.is_empty() { felder.push(klickfeld::Feld { key: "MRZ".into(), label: "MRZ".into(), wert: d.mrz.join("\n"), geheim: false }); }
        Some((bild.svg.clone(), felder, !d.sonderkarte))
    }).flatten()
}

/// Vollbild quer (4.16): die Karte um 90° gedreht über den ganzen Bildschirm, Tippen dreht sie um.
fn zoom_open() {
    let back = with_st(|s| s.detail.as_ref().map(|d| d.back_shown)).flatten().unwrap_or(false);
    with_st(|s| s.zoom_back = back);
    zoom_render();
}

fn zoom_render() {
    let Some((w, seiten, back)) = with_st(|s| {
        let d = s.detail.as_ref()?;
        let (f, b) = d.svg.as_ref()?;
        let bild = |x: &sonder::Bild| sonder::Bild { svg: x.svg.clone(), portrait: x.portrait };
        Some((s.w(), [bild(f), bild(b)], s.zoom_back))
    }).flatten() else { return };
    let size = w.window().size();
    let (sw, sh) = (size.width as f64, size.height as f64);
    // Nur bei hochkant gehaltenem Handy quer liegende Karten drehen; hält man es quer, steht die Karte gerade und groß.
    let hochkant = sh >= sw;
    let drehen = |b: &sonder::Bild| hochkant && !b.portrait;
    w.set_zoom_back(back);
    w.set_zoom_quer(drehen(&seiten[0]));
    w.set_zoom_quer_back(drehen(&seiten[1]));
    w.set_zoom_open(true);
    // Beide Seiten vorab zeichnen: Umdrehen ist dann eine Animation ohne Warten.
    std::thread::spawn(move || {
        // Querformat: lange Kartenseite entlang der Bildschirmhöhe, dann um 90° drehen. Hochformat bleibt stehen.
        let zeichne = |bild: &sonder::Bild| if bild.portrait {
            let px = (sh * 0.92 / card::ASPECT).min(sw * 0.92 * card::ASPECT);
            bild.raster(px)
        } else if !hochkant {
            // Handy quer: Karte ungedreht, so breit wie möglich
            bild.raster((sw * 0.92).min(sh * 0.92 * card::ASPECT))
        } else {
            let px = (sh * 0.92).min(sw * 0.92 * card::ASPECT);
            bild.raster(px).map(|b| sonder::drehen(&b))
        };
        let (vorn, hinten) = (zeichne(&seiten[0]), zeichne(&seiten[1]));
        let _ = slint::invoke_from_event_loop(move || { with_st(|s| { if s.detail.is_some() {
            let w = s.w();
            if let Some(b) = vorn { w.set_zoom_img(Image::from_rgba8_premultiplied(b)); }
            if let Some(b) = hinten { w.set_zoom_img_back(Image::from_rgba8_premultiplied(b)); }
        } }); });
    });
}

fn zoom_flip() {
    // Nur die Seite wechseln; beide Bilder sind schon gezeichnet, die Oberfläche dreht animiert.
    with_st(|s| { s.zoom_back = !s.zoom_back; let b = s.zoom_back; s.w().set_zoom_back(b); });
}

fn zoom_close() {
    with_st(|s| { let w = s.w(); w.set_zoom_open(false); w.set_zoom_img(Image::default()); w.set_zoom_img_back(Image::default()); });
}

/// „QR-Code groß zeigen“ (12.4): weiß auf ganzer Breite, Bildschirm auf volle Helligkeit.
fn qr_open() {
    let Some((w, title, data)) = with_st(|s| { let (t, d) = s.detail.as_ref()?.qr.clone()?; Some((s.w(), t, d)) }).flatten() else { return };
    let size = w.window().size();
    let px = (size.width.min(size.height) as f32 * 0.86) as u32;
    let Some(svg) = sonder::qr_svg(&data, px) else { return };
    let Some(buf) = card::rasterize(&svg, px, px) else { return };
    w.set_qr_title(ss(title));
    w.set_qr_img(Image::from_rgba8_premultiplied(buf));
    widget::stand();
    w.set_qr_open(true);
    codezeigen::helligkeit(true);
}

fn qr_close() {
    with_st(|s| { let w = s.w(); w.set_qr_open(false); w.set_qr_img(Image::default()); });
    codezeigen::helligkeit(false);
}

fn d_app() {
    if let Some(u) = with_st(|s| s.detail.as_ref().and_then(|d| d.app_url.clone())).flatten() { open_url(&u); }
}

fn d_mrz_copy() {
    if let Some(m) = with_st(|s| s.detail.as_ref().map(|d| d.mrz.join("\n"))).flatten().filter(|m| !m.is_empty()) { copy_value("MRZ", &m); }
}

/// Zeile der Visa-Tabelle für das Handy: Land · Art oben, darunter Gültigkeit, dann Seite und Einreisen.
pub(crate) fn visa_row(z: &gemeinsam::VisaZeile, warn: String) -> VisaRow {
    let titel = [z.land.as_str(), z.art.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let einreisen = if z.einreisen.is_empty() { String::new() } else { format!("{}{}{}", tr("visaColEntries"), tr("colon"), z.einreisen) };
    let mehr = [z.seite.clone(), einreisen].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    // „gültig bis …“ steht schon für sich, ein Zeitraum bekommt die Spaltenbezeichnung davor
    let gueltig = if z.gueltig.contains('–') { format!("{}{}{}", tr("visaColValid"), tr("colon"), z.gueltig) } else { z.gueltig.clone() };
    VisaRow { titel: ss(if titel.is_empty() { tr("type_visa") } else { titel }), gueltig: ss(gueltig), mehr: ss(mehr), foto: z.foto,
              abgelaufen: z.abgelaufen, warn: ss(warn) }
}

/// Foto (PNG/JPEG) als Pixelpuffer, höchstens `max` Pixel an der längeren Seite (wie `bild` in src/visa_ui.rs).
fn foto_puffer(bytes: &[u8], max: u32) -> Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>> {
    let b = image::load_from_memory(bytes).ok()?;
    let b = if b.width().max(b.height()) > max { b.resize(max, max, image::imageops::FilterType::Triangle) } else { b };
    let rgba = b.to_rgba8();
    Some(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height()))
}

/// Seitenfoto eines Eintrags groß zeigen (Antippen oder Zurück schließt); dekodiert im Hintergrund.
fn foto_zeigen(uuid: &str) {
    let Some((w, titel, bytes)) = with_st(|s| {
        let v = s.vault.as_mut()?;
        let e = v.entries().0.into_iter().find(|e| e.uuid == uuid)?;
        let t = typ(v, &e.type_id);
        let bytes = v.attachment(&e.uuid, &gemeinsam::seitenfoto(&e)?)?;
        let label = tr(gemeinsam::seitenfoto_label(&t).unwrap_or("docPagePhotoSaved"));
        let titel = if e.title.trim().is_empty() { label } else { format!("{} · {label}", e.title) };
        Some((s.w(), titel, bytes))
    }).flatten() else { return };
    let _ = w;
    foto_zeigen_mit(titel, bytes);
}

/// Ein Foto groß zeigen (Antippen oder Zurück schließt).
fn foto_zeigen_mit(titel: String, bytes: Vec<u8>) {
    let Some(w) = with_st(|s| s.w()) else { return };
    w.set_photo_title(ss(titel));
    w.set_photo_img(Image::default());
    w.set_photo_open(true);
    std::thread::spawn(move || {
        let Some(buf) = foto_puffer(&bytes, 2000) else { return };
        let _ = slint::invoke_from_event_loop(move || { with_st(|s| { let w = s.w(); if w.get_photo_open() { w.set_photo_img(Image::from_rgba8(buf)); } }); });
    });
}

fn photo_close() {
    with_st(|s| { let w = s.w(); w.set_photo_open(false); w.set_photo_img(Image::default()); });
}

/// Aktionen der Visa-Tabelle und des Seitenfotos in den Details: „open:i“, „photo:i“, „add“, „page“.
fn d_visa(k: &str) {
    let Some((uuid, visas)) = with_st(|s| s.detail.as_ref().map(|d| (d.uuid.clone(), d.visas.clone()))).flatten() else { return };
    let nr = |k: &str| k.split_once(':').and_then(|(_, i)| i.parse::<usize>().ok()).and_then(|i| visas.get(i).cloned());
    if k == "page" { foto_zeigen(&uuid); }
    else if k.starts_with("open:") { if let Some(u) = nr(k) { open_uuid(&u); } }
    else if k.starts_with("photo:") { if let Some(u) = nr(k) { foto_zeigen(&u); } }
    else if k == "add" {
        // Neues Visum mit der Passnummer, im Ordner des Passes
        let work = with_st(|s| {
            let v = s.vault.as_mut()?;
            let pass = v.entries().0.into_iter().find(|e| e.uuid == uuid)?;
            let nr = pass.get("Document Number").unwrap_or("").trim().to_string();
            if nr.is_empty() { return Some(Err(())); }
            let mut work = v.new_entry("visa");
            work.set("Passport Number", &nr);
            work.folder = pass.folder.clone();
            Some(Ok(work))
        }).flatten();
        match work {
            Some(Ok(work)) => edit::open_editor(work, true),
            Some(Err(())) => flash(tr("visaNeedsNumber")),
            None => {}
        }
    }
}

/// „GiroCode-Karte erstellen“ (13.2): verknüpfte Konto-Karte aus den Daten der Bankkarte anlegen und zeigen.
fn d_giro() {
    let Some(uuid) = with_st(|s| s.detail.as_ref().map(|d| d.uuid.clone())).flatten() else { return };
    let r = with_st(|s| {
        let v = s.vault.as_mut()?;
        let live = v.entries().0;
        let e = live.iter().find(|e| e.uuid == uuid)?;
        let t = typ(v, &e.type_id);
        let iban = gemeinsam::norm_iban(e.get("IBAN").unwrap_or(""));
        if !t.is_payment_card || iban.len() < 15 { return None; }
        // Schon vorhanden? Dann nur hinspringen.
        if let Some(have) = live.iter().find(|x| !x.in_trash && x.type_id == "bank_account" && gemeinsam::norm_iban(x.get("IBAN").unwrap_or("")) == iban) {
            return Some((Ok(()), have.uuid.clone(), tr("giroExists")));
        }
        let mut k = v.new_entry("bank_account");
        gemeinsam::giro_konto(&mut k, e, sprache::aktuell());
        let r = v.upsert(&k);
        Some((r, k.uuid.clone(), tr("giroCreated")))
    }).flatten();
    let Some((r, neu, msg)) = r else { return };
    if edit::after_change(r, Some(msg)) { open_uuid(&neu); }
}

/// Liste nach einem Abgleich oder einer Änderung neu aufbauen (Karten neu zeichnen).
fn reload_list() {
    let Some((v, pw)) = with_st(|s| { s.generation += 1; s.vault.take().map(|v| (v, s.password.clone())) }).flatten() else { return };
    opened(Ok(v), pw, 0);
}

/// Der Autofill-Dienst hat in die Tresordatei geschrieben: geöffneten Tresor neu von der Platte lesen,
/// damit das nächste Speichern hier die Änderung nicht überschreibt.
fn reload_from_disk(path: PathBuf) {
    let Some((pw, same)) = with_st(|s| (s.password.clone(), s.vault.as_ref().is_some_and(|v| v.path == path))) else { return };
    if !same { return; }
    std::thread::spawn(move || {
        let r = schluessel::oeffnen(&path, &pw);
        let _ = slint::invoke_from_event_loop(move || {
            let still = with_st(|s| s.vault.as_ref().is_some_and(|v| v.path == path)).unwrap_or(false);
            if !still { return; }
            if let Ok(v) = r {
                // Was hier noch nicht gespeichert ist, zuerst mit der Datei zusammenführen; ebenso neu lesen, wenn sie seit
                // dem Öffnen eben schon wieder geändert wurde. Erst ein ganz aktueller Stand ersetzt den im Speicher.
                match with_st(|s| s.vault.as_mut().filter(|v| v.dirty).map(|v| v.save_if_dirty())).flatten() {
                    Some(Err(e)) => { flash(trf("saveFailed", &[("error", &e.to_string())])); return; }
                    Some(Ok(())) => { reload_from_disk(path); return; }
                    None if v.datei_geaendert() => { reload_from_disk(path); return; }
                    None => {}
                }
                with_st(|s| { s.generation += 1; s.vault = None; });
                opened(Ok(v), pw, 0);
                sync_android::push(true);
            }
        });
    });
}

// ---- Rückrufe aus Kotlin -----------------------------------------------------------------------

fn jstr(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() { return None; }
    env.get_string(s).ok().map(Into::into)
}

/// Hinweis aus der Activity (Textschlüssel), wenn eine Aktion des Nutzers dort scheitert.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeHinweis<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, key: JString<'l>) {
    if let Some(k) = jstr(&mut env, &key) { let _ = slint::invoke_from_event_loop(move || flash(tr(&k))); }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeScanResult<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, text: JString<'l>, error: JString<'l>) {
    let (t, e) = (jstr(&mut env, &text), jstr(&mut env, &error));
    let _ = slint::invoke_from_event_loop(move || sync_android::scan_result(t, e));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_decodeQr<'l>(env: JNIEnv<'l>, _c: JClass<'l>, y: JByteArray<'l>, w: jint, h: jint, stride: jint) -> jstring {
    let Ok(bytes) = env.convert_byte_array(&y) else { return std::ptr::null_mut() };
    match sync_android::decode_qr(&bytes, w as usize, h as usize, stride as usize) {
        Some(s) => env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeLock<'l>(_env: JNIEnv<'l>, _this: JObject<'l>) {
    let _ = slint::invoke_from_event_loop(|| { with_st(|s| s.sperren()); });
}

/// App verlassen, ohne zu sperren: nicht gespeicherte Eingaben sichern, falls das System die App beendet.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeHintergrund<'l>(_env: JNIEnv<'l>, _this: JObject<'l>) {
    let _ = slint::invoke_from_event_loop(|| { with_st(entwurf_handy::im_hintergrund); });
}

/// Autofill: Tresor mit dem (per Fingerabdruck entschlüsselten) Passwort öffnen und passende Anmeldungen
/// als JSON liefern: [{"uuid","title","user","pass","match"}], bei Einträgen mit Zwei-Faktor-Code dazu "totp" und "clipSecs".
/// Läuft im Autofill-Prozess ohne Slint.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_findLogins<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, pw: JString<'l>, pkg: JString<'l>, domain: JString<'l>) -> jstring {
    let dir = jstr(&mut env, &dir).unwrap_or_default();
    let pw = jstr(&mut env, &pw).unwrap_or_default();
    let pkg = jstr(&mut env, &pkg).unwrap_or_default();
    let domain = jstr(&mut env, &domain).unwrap_or_default();
    sprache::kotlin_sprache(&mut env, Path::new(&dir));
    let out = find_logins(Path::new(&dir), &pw, &pkg, &domain);
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Wie gut passen die Adressen eines Eintrags zur App bzw. Webseite? 2 = gleiche App oder gleicher Rechner
/// (auch Unterseite wie login.bank.de zu bank.de), 1 = gleiche Domain (zonasegura.viabcp.com zu viabcp.com), 0 = gar nicht.
fn url_score(adr: &[String], pkg: &str, seite: &str) -> u8 {
    let app = format!("androidapp://{pkg}");
    adr.iter().map(|u| if !pkg.is_empty() && adressen::passt(u, &app) > 0 { 2 } else { adressen::passt(u, seite) }).max().unwrap_or(0)
}

/// Heißt die App wie die Webseite des Eintrags (`com.comdirect.phototan` zu comdirect.de)? Nur ein Hinweis für die Reihenfolge:
/// Einen Paketnamen kann jede App tragen, deshalb wird so ein Eintrag nie von selbst eingesetzt.
fn app_aehnlich(pkg: &str, url: &str) -> bool {
    let d = import::base_domain(&import::host_of(url));
    let name = d.split('.').next().unwrap_or("").replace('-', "").to_lowercase();
    if name.len() < 3 || url.starts_with("androidapp://") { return false; }
    pkg.to_lowercase().split('.').any(|t| { let t = t.replace('_', ""); t == name || (name.len() >= 5 && t.contains(&name)) })
}

/// Alle Anmeldungen für das Ausfüllen: passende zuerst (`match`), dann ähnlich benannte, dann der Rest nach Titel.
/// Archivierte nur, wenn es sonst nichts gibt (wie am PC): passende nur ohne aktuelle passende, übrige nur ohne aktuelle.
fn find_logins(dir: &Path, pw: &str, pkg: &str, domain: &str) -> String {
    let t0 = Instant::now();
    let Some(path) = merker::ausfuell_tresor(dir) else { return serde_json::json!({"error": sprache::kt("andAfNoVault")}).to_string() };
    let mut v = match schluessel::oeffnen(&path, pw) { Ok(v) => v, Err(vault::VaultError::WrongPassword) => return serde_json::json!({"error": sprache::kt("andWrongPassword")}).to_string(),
        Err(e) => return serde_json::json!({"error": e.to_string()}).to_string() };
    let (live, _) = v.entries();
    let archiv = ablauf::archive_folders(&v, &v.folders());
    let clip = Cfg::load(dir).clip_secs;
    let mut alle = vec![];
    for e in live.iter().filter(|e| e.get("Password").is_some()) {
        // KeePass-Feldverweise ({REF:…}) und Platzhalter: Autofill bekommt die aufgelösten Werte.
        let f = |k: &str| verweise::feld(&live, e, k);
        let adr = adressen::adressen(&live, e);
        let score = url_score(&adr, pkg, domain);
        let rang = if score > 0 { score + 1 } else { u8::from(domain.is_empty() && adr.iter().any(|u| app_aehnlich(pkg, u))) };
        // Vielflieger- und Kundenkonten: Die Nummer der Karte ist dort oft der Benutzername.
        let user = ["UserName", "Member Number", "Customer Number"].iter().map(|k| f(k)).find(|w| !w.trim().is_empty()).unwrap_or_default();
        let mut j = serde_json::json!({"uuid": e.uuid, "title": f("Title"), "user": user, "pass": f("Password"), "match": score > 0,
            // Genau diese App: ohne Rückfrage einsetzen. Webadressen meldet die fremde App selbst, da wird immer ausgewählt.
            "sofort": !pkg.is_empty() && adr.contains(&format!("androidapp://{pkg}"))});
        // Zwei-Faktor-Code: die Autofill-Activity legt ihn nach dem Ausfüllen in die Zwischenablage.
        if let Some(t) = totp::from_values(&e.values) { j["totp"] = serde_json::json!(t.code()); j["clipSecs"] = serde_json::json!(clip); }
        alle.push((rang, f("Title").to_lowercase(), j, archiv.contains(&e.folder)));
    }
    ablauf::archivierte_weg(&mut alle, |x| x.3, |aktuell, alt| aktuell.0 > 1 || alt.0 <= 1);
    alle.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    log::info!("Autofill-Suche: {} Treffer, {} Einträge, {} ms", alle.iter().filter(|x| x.0 > 1).count(), alle.len(), t0.elapsed().as_millis());
    serde_json::Value::Array(alle.into_iter().map(|x| x.2).collect()).to_string()
}

/// Dateiname des Tresors zum Ausfüllen; null = es gibt keinen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_ausfuellTresor<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>) -> jstring {
    let dir = PathBuf::from(jstr(&mut env, &dir).unwrap_or_default());
    merker::ausfuell_tresor(&dir).and_then(|p| env.new_string(merker::name(&p)).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// Die vorgefertigte Skia-Bibliothek ist mit einem neueren NDK gebaut und erwartet `std::__hash_memory`,
/// das libc++ aus NDK 28 noch nicht hat. Ersatz (FNV-1a, 64 bit); wird nur von Skia für Hash-Tabellen benutzt.
/// Entfällt mit NDK 29.
#[unsafe(no_mangle)]
pub extern "C" fn _ZNSt6__ndk113__hash_memoryEPKvm(p: *const u8, len: usize) -> usize {
    let bytes = if p.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(p, len) } };
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h as usize
}

/// Gewähltes Bild aus der Android-Auswahl (QR-Code aus Bildschirmfoto, MRZ aus Foto der Datenseite).
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeImagePicked<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, data: JByteArray<'l>, name: JString<'l>) {
    let bytes = if data.is_null() { None } else { env.convert_byte_array(&data).ok() };
    let name = jstr(&mut env, &name).unwrap_or_default();
    let _ = slint::invoke_from_event_loop(move || bild_gewaehlt(bytes, name));
}

/// Ergebnis der Bildauswahl (auf dem UI-Faden); ohne Inhalt: mit Namen = nicht lesbar, ohne Namen = abgebrochen.
fn bild_gewaehlt(bytes: Option<Vec<u8>>, name: String) {
    if bytes.is_none() && !name.is_empty() { flash(tr("imageUnreadable")); }
    match bytes {
        Some(b) => { if !gauth::bild_ergebnis(Some(&b)) { edit::image_picked(b, name) } }
        None => if !gauth::bild_ergebnis(None) { edit::bild_abgebrochen() },
    }
}

/// Bildauswahl des Systems öffnen; `false`, wenn es keine gibt (PC-Oberflächentest).
fn bild_waehlen() -> bool {
    #[cfg(target_os = "ios")]
    { ios::bild(); true }
    #[cfg(not(target_os = "ios"))]
    { with_activity(|env, act| { env.call_method(act, "pickImage", "()V", &[])?; Ok(()) }).is_some() || cfg!(test) }
}

// ---- Zurück-Taste ------------------------------------------------------------------------------

/// Zurück-Taste, wenn sie kein Bildschirm selbst behandelt: offene Dialoge schließen, sonst eine Ebene zurück.
/// `false` = nicht behandelt (Android darf die App dann in den Hintergrund legen).
fn back() -> bool {
    let Some(w) = with_st(|s| s.w()) else { return false };
    if w.get_chipreq_open() { chip_handy::dialog_ergebnis(false); return true; }
    if w.get_confirm_open() { edit::confirm_result(false); return true; }
    if w.get_gen_open() { w.set_gen_open(false); return true; }
    if w.global::<Gestalt>().get_farbe_offen() { w.global::<Gestalt>().set_farbe_offen(false); return true; }
    if w.get_af_open() { w.set_af_open(false); return true; }
    if w.get_pick_open() { w.set_pick_open(false); with_st(|s| s.pick = None); return true; }
    if w.get_qr_open() { qr_close(); return true; }
    if w.get_code_open() { codezeigen::code_close(); return true; }
    if w.get_schritt_open() { schritt::leeren(&w); return true; }
    if w.get_photo_open() { photo_close(); return true; }
    if w.get_zoom_open() { zoom_close(); return true; }
    if w.get_l_menu() { w.set_l_menu(false); return true; }
    if w.get_d_menu() { w.set_d_menu(false); return true; }
    if w.get_pair_mode() != "" { sync_android::pair_cancel(); return true; }
    match w.get_screen().as_str() {
        "detail" => { with_st(|s| s.close_detail()); true }
        "editor" => { edit::ed_cancel(); true }
        "einlesen" => { einlesen::ue_cancel(); true }
        "gauth" => { gauth::abbrechen(); true }
        "gestalt" => { gestalt::abbrechen(); true }
        "types" => { typen::schliessen(); true }
        "kategorien" => { if w.global::<Kategorien>().get_offen() >= 0 { w.global::<Kategorien>().set_offen(-1); } else { kategorien::schliessen(); } true }
        "type" => { typen::abbrechen(); true }
        "vorlagen" => { vorlagen_handy::zurueck(); true }
        "list" => {
            // Geöffneter Ordner: eine Ebene höher; Kategorie oder Suche: zurück zu „Alle Einträge“.
            if folder_up() { return true; }
            with_st(|s| {
                if s.cat == ablauf::ALL && s.query.is_empty() { return false; }
                s.cat = ablauf::ALL.into();
                s.query.clear();
                s.w().set_query(ss(""));
                s.apply_filter("");
                true
            }).unwrap_or(false)
        }
        "newtype" | "trash" | "folder" | "sync" | "sicherheit" => { w.set_screen(ss("list")); true }
        "pwchange" => { w.set_screen(ss(if w.get_pc_reset() { "list" } else { "settings" })); true }
        "help" => { w.set_screen(ss("settings")); true }
        "remind" => { rm_later(); true }
        "settings" => { with_st(|s| s.w().set_screen(ss(if s.vault.is_some() { "list" } else { "unlock" }))); true }
        "adopt" => { adopt_ende(); true }
        "sicherungen" => { sicherungen::schliessen(); true }
        "vaults" => { if w.get_vlt_confirm() >= 0 { w.set_vlt_confirm(-1); } else { tresore::schliessen(); } true }
        _ => false,
    }
}

// ---- Start -------------------------------------------------------------------------------------

mod embedded_logos { include!(concat!(env!("OUT_DIR"), "/logos.rs")); }

/// Logoordner anmelden; eingebaute und importierte Logos bleiben gepackt, bis eine Karte sie zeigt.
fn logos_anmelden(data_dir: &Path) {
    match datenpaket::logos_bereitstellen(embedded_logos::LOGOS, data_dir, &data_dir.join("logos")) {
        Ok(0) => {}
        Ok(n) => log::info!("cardfold: {n} nicht mehr nötige Logos entfernt"),
        Err(e) => log::warn!("cardfold: Logoordner: {e}"),
    }
}

/// Von Rust gefüllte Auswahllisten und die Hilfe in der aktuellen Sprache setzen.
fn listen_texte(w: &AppWindow) {
    w.set_st_clip_items(Rc::new(VecModel::from(clip_labels().iter().map(ss).collect::<Vec<_>>())).into());
    w.set_st_lock_items(Rc::new(VecModel::from(lock_labels().iter().map(ss).collect::<Vec<_>>())).into());
    w.set_st_warn_items(Rc::new(VecModel::from(warn_items())).into());
    w.set_st_warn_labels(Rc::new(VecModel::from(ablauf::WARN_KIND_KEYS.iter().map(|k| ss(tr(k))).collect::<Vec<_>>())).into());
    w.set_help_items(Rc::new(VecModel::from(help_items())).into());
}

/// Nach einem Sprachwechsel: alle Texte, die Rust in die Oberfläche legt, neu aufbauen
/// (Auswahllisten, Tresorname, Liste mit Kategorien und Überschriften, offene Detailansicht).
fn texte_neu(w: &AppWindow) {
    listen_texte(w);
    refresh_vaults(w);
    let offen = with_st(|s| { s.show_cfg(); s.vault.is_some() }).unwrap_or(false);
    if offen {
        let scr = w.get_screen();
        reload_list();
        w.set_screen(scr);
    }
}

/// Bezeichnung einer Vorwarnzeit für die Auswahl in den Einstellungen.
fn warn_items() -> Vec<SharedString> { ablauf::WARN_DAYS.iter().map(|d| ss(ablauf::warn_label(*d))).collect() }

/// Panik (auch in Hintergrundfäden) mit Ort und Zeit in „absturz.txt“ im App-Speicher und im Systemprotokoll festhalten.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn absturz_protokoll(dir: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let ort = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let text = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let faden = std::thread::current().name().unwrap_or("?").to_string();
        let zeile = format!("{} · Faden {faden} · {ort} · {text}\n", chrono::Local::now().format("%d.%m.%Y %H:%M:%S"));
        log::error!("Absturz: {zeile}");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("absturz.txt")) { use std::io::Write; let _ = f.write_all(zeile.as_bytes()); }
    }));
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("cardfold"));
    let t0 = Instant::now();
    let data_dir = app.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/data/de.physikalis.cardfold/files"));
    absturz_protokoll(data_dir.clone());
    logos_anmelden(&data_dir);
    let _ = doks::LOGO_DIR.set(data_dir.join("logos"));
    let _ = vault::NACH_SPEICHERN.set(orte::nach_speichern);
    let _ = APP.set(app.clone());
    slint::android::init(app).expect("Slint-Android");
    let w = AppWindow::new().expect("Fenster");
    start(&w, data_dir);
    log::info!("Oberfläche bereit: {} ms", t0.elapsed().as_millis());
    w.run().expect("Ereignisschleife");
}

/// iPhone/iPad (Vorstufe): dieselbe Handy-Oberfläche über das Winit-Backend von Slint. Aufgerufen aus ios/main.m;
/// die Bibliothek wird dafür als staticlib gebaut (ios/cargo-ios.sh). Zwischenablage, Sperre, Datei- und Bildauswahl,
/// Touch ID/Face ID, Kamera und Mitteilungen laufen über ios.rs, ios/bruecke.m und ios/kamera.m, NFC über ios/chip.m, das Ausfüllen über Tastatur, Safari- und AutoFill-Erweiterung (ios/tastatur, ios/safari, ios/autofill).
#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
pub extern "C" fn cardfold_ios_main() {
    let t0 = Instant::now();
    // App-Sandbox: HOME zeigt auf den Container der App; Tresore und Einstellungen unter Library/Application Support.
    let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    let data_dir = home.join("Library").join("Application Support").join("Cardfold");
    let _ = std::fs::create_dir_all(&data_dir);
    absturz_protokoll(data_dir.clone());
    logos_anmelden(&data_dir);
    let _ = doks::LOGO_DIR.set(data_dir.join("logos"));
    let _ = vault::NACH_SPEICHERN.set(orte::nach_speichern);
    let w = AppWindow::new().expect("Fenster");
    w.set_ios(true);
    start(&w, data_dir);
    tastatur_ios::start(&w);
    ios::start(&w);
    ios::oeffnen_einrichten();
    log::info!("Oberfläche bereit: {} ms", t0.elapsed().as_millis());
    w.run().expect("Ereignisschleife");
}

/// Zustand anlegen und alle Rückrufe verbinden (auf dem Handy aus `android_main`, am PC aus dem Oberflächentest).
fn start(w: &AppWindow, data_dir: PathBuf) {
    datenort::setzen(data_dir.clone());
    merker::start(&data_dir);
    entwurf_handy::aufraeumen(&data_dir);
    // Hier für alle Geräte: Fehlte der Ordner, bliebe ein Wappen-Import ohne jede Wirkung.
    let _ = doks::WAPPEN_DIR.set(data_dir.join("wappen"));
    let cfg = Cfg::load(&data_dir);
    // Sprache vor allen übersetzten Texten bestimmen: nachgeladene Dateien, dann Wahl bzw. Systemsprache.
    let lang = sprache::start(&data_dir, cfg.sprache.as_deref());
    w.global::<L>().on_tr(|k, l| ss(bio_wort(i18n::tr(&schluessel(&k), l.max(0) as usize))));
    w.global::<LF>().on_f(|k, n, v, l| ss(i18n::trf(&schluessel(&k), l.max(0) as usize, &[(n.as_str(), v.as_str())])));
    // iPhone/iPad: Ziffernfeld im Fokus → Ziffernblock (Android regelt das über den Eingabetyp selbst).
    let ww = w.as_weak();
    w.on_kb_number(move |z| {
        #[cfg(target_os = "ios")]
        if let Some(w) = ww.upgrade() { tastatur_ios::ziffern(&w, z); }
        #[cfg(not(target_os = "ios"))]
        let _ = (&ww, z);
    });
    sprache::anwenden(w, lang);
    let model = Rc::new(VecModel::<Item>::default());
    w.set_items(model.clone().into());
    let tpl_model = Rc::new(VecModel::<Tpl>::default());
    w.set_ed_templates(tpl_model.clone().into());
    let tpl = Rc::new(templates::Templates::load_mit(&datenpaket::designs(embedded_logos::DESIGNS, &datenort::config_dir())));
    let name = vault_path(&data_dir).and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| tr("andNoVault"));
    w.set_vault_name(ss(&name));
    let install_id = sync_android::install_id(&data_dir);
    // Uhr der Zwei-Faktor-Codes (läuft nur sichtbar mit, wenn ein Eintrag mit Code offen ist)
    UHR.with(|t| t.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(1), || { with_st(|s| s.totp_uhr()); }));
    let land = with_activity(|env, act| { let o = env.call_method(act, "country", "()Ljava/lang/String;", &[])?.l()?; Ok(jstr(env, &JString::from(o))) }).flatten();
    #[cfg(target_os = "ios")]
    let land = land.or_else(|| Some(ios::land()));
    let land = land.map(|c| c.to_uppercase()).filter(|c| c.len() == 2);
    ST.with(|s| *s.borrow_mut() = Some(St { unlock_typed: None, w: w.as_weak(), data_dir, vault: None, password: String::new(), password_frueher: None, rows: vec![], visible: vec![], model, tpl, generation: 0,
        install_id, sync: Default::default(), detail: None, cfg, folders: vec![], folder_imgs: HashMap::new(), cats: vec![], cat: ablauf::ALL.into(),
        cur_folder: String::new(), query: String::new(), img_cache: HashMap::new(), daten: None, daten_bisher: None, land, zoom_back: false,
        ed: None, ed_gen: 0, tpl_model, confirm: None, pick: None, fe: None, trash: vec![] }));

    w.on_unlock(|pw| { if !pw.is_empty() { unlock_typed(pw.to_string()) } });
    w.on_rm_submit(|pw| rm_submit(&pw));
    w.on_rm_later(rm_later);
    w.on_rm_forgot(rm_forgot);
    bio::connect(w);
    w.on_pick_vault(|i| pick_vault(i as usize));
    w.on_new_vault(open_new_vault);
    tresore::verbinden(&w);
    sicherungen::verbinden(w);
    sicherheit_android::verbinden(&w);
    w.on_lock(|| { with_st(|s| s.lock()); });
    w.on_back(back);
    w.on_open_sync(sync_android::open_sync);
    w.on_sync_now(sync_android::sync_now);
    w.on_sync_rename(|n| sync_android::umbenennen(&n));
    w.on_sync_add(sync_android::sync_add);
    w.on_sync_join(|| sync_android::open_join(false));
    w.on_sync_remove(|id| sync_android::sync_remove(&id));
    w.on_pair_cancel(sync_android::pair_cancel);
    w.on_chipreq_result(chip_handy::dialog_ergebnis);
    w.on_pair_start(|c, a, i| sync_android::pair_start(&c, &a, i, vec![]));
    w.on_pair_scan(|| {
        #[cfg(target_os = "ios")]
        ios::kamera("pair", &tr("andKtScanPairHint"), "", &tr("andKtCameraDeniedCode"));
        with_activity(|env, act| { env.call_method(act, "scanQr", "()V", &[])?; Ok(()) });
    });
    w.on_start_from_device(|| { with_st(|s| s.w().set_adopt_new(false)); sync_android::open_join(true) });
    w.on_adopt(|n, a, b| {
        if with_st(|s| s.w().get_adopt_new()).unwrap_or(false) { create_vault(&n, &a, &b) } else { sync_android::adopt(&n, &a, &b) }
    });
    w.on_adopt_cancel(adopt_ende);
    w.on_search(|q| { with_st(|s| s.apply_filter(&q)); });
    w.on_open_entry(|p| open_entry(p as usize));
    w.on_cat_pick(|i| cat_pick(i.max(0) as usize));
    w.on_l_up(|| { folder_up(); });
    w.on_d_close(|| { with_st(|s| s.close_detail()); });
    w.on_d_card_tap(zoom_open);
    // Handy im Vollbild gedreht: neu zeichnen (gerade bzw. gedreht passend zur Haltung)
    w.on_zoom_resize(|| { if with_st(|s| s.w().get_zoom_open()).unwrap_or(false) { zoom_render(); } });
    w.on_d_flip(d_flip);
    w.on_d_karte(|x, y| karte_getippt(false, x as f64, y as f64));
    w.on_zoom_karte(|x, y| karte_getippt(true, x as f64, y as f64));
    w.on_zoom_flip(zoom_flip);
    w.on_zoom_close(zoom_close);
    w.on_qr_show(qr_open);
    w.on_d_visa(|k| d_visa(&k));
    w.on_d_guest_card(gaestekarte_drucken);
    w.on_d_open_type(|| { if let Some(id) = with_st(|s| { let u = s.detail.as_ref()?.uuid.clone(); s.vault.as_mut()?.entries().0.into_iter().find(|e| e.uuid == u).map(|e| e.type_id) }).flatten() { typen::aus_detail(&id); } });
    w.on_d_giro(d_giro);
    w.on_photo_close(photo_close);
    w.on_qr_close(qr_close);
    w.on_d_app(d_app);
    w.on_d_mrz_copy(d_mrz_copy);
    w.on_open_settings(|| { with_st(|s| { s.show_cfg(); s.w().set_screen(ss("settings")); }); });
    listen_texte(w);
    w.on_st_lang_load(sprache::laden_waehlen);
    w.on_st_autofill_open(|| call_void("openAutofillSettings"));
    w.on_st_tastatur_open(|| call_void("openKeyboardSettings"));
    // Nur zu „eingerichtet“ wechseln: 0 hieße „gibt es nicht“ und kommt nach einem Wert 1 nicht mehr vor.
    w.on_st_autofill_check(|| { with_st(|s| { let n = autofill_state(); if n > 0 && s.w().get_st_autofill() != n { s.w().set_st_autofill(n); } }); });
    w.on_st_lang_template(sprache::vorlage_speichern);
    w.on_st_wappen_import(|| {
        #[cfg(target_os = "ios")]
        ios::wappen_waehlen();
        call_void("pickEmblemFile");
    });
    w.set_st_wappen_stand(ss(wappen_liste()));
    w.on_st_daten_holen(daten::holen);
    w.on_st_eigene_loeschen(daten::eigene_loeschen_fragen);
    w.on_st_logos_loeschen(daten::logos_loeschen_fragen);
    w.on_st_bedarfsliste(daten::bedarfsliste_speichern);
    w.on_st_daten_holen_art(daten::holen_art);
    w.on_neu_zeigen(bank::neu_zeigen);
    w.on_neu_ergebnis(bank::neu_ergebnis);
    w.on_st_daten_importieren(|| {
        anhang::auswahl_vergessen();
        #[cfg(target_os = "ios")]
        ios::daten_waehlen();
        call_void("pickDataFiles");
    });
    w.on_st_wappen_remove(wappen_entfernen);
    w.on_st_wappen_web(|| open_url(wappen::WERKSTATT));
    w.set_st_wappen(doks::WAPPEN_DIR.get().map_or(0, |d| wappen::anzahl(d)) as i32);
    w.set_old_android((1..29).contains(&sdk_int())); // ANDROID9
    w.on_open_help(|| { with_st(|s| s.w().set_screen(ss("help"))); });
    w.on_help_close(|| { with_st(|s| s.w().set_screen(ss("settings"))); });
    w.on_settings_close(|| { with_st(|s| s.w().set_screen(ss(if s.vault.is_some() { "list" } else { "unlock" }))); });
    w.on_st_changed(|k, i| {
        let i = i.max(0) as usize;
        let relist = with_st(|s| {
            let c = &mut s.cfg;
            let relist = match k.as_str() {
                "theme" => { c.theme = i.min(2); false }
                "icons" => { c.list_icons = i == 0; true }
                "iconsize" => { c.icons_large = i == 1; true }
                "detail" => { c.detail_compact = i == 0; false }
                "text" => { c.text_style = i.min(2); true }
                "clip" => { c.clip_secs = CLIP_SECS[i.min(CLIP_SECS.len() - 1)]; false }
                "lock" => { c.lock_secs = LOCK_SECS[i.min(LOCK_SECS.len() - 1)]; false }
                "screenoff" => { c.lock_screen_off = i == 0; false }
                "reminder" => { c.reminder_enabled = i == 1; false }
                "maskzero" => { c.mask_zero = i == 1; true }
                "archsilent" => { c.archive_silent = i == 1; true }
                "notifylocked" => { c.notify_locked = i == 1; true }
                "notifynames" => { c.notify_names = i == 1; true }
                "screenshots" => {
                    c.screenshots_blocked = i == 1;
                    // Merkdatei für den nächsten Start (MainActivity.onCreate liest sie vor dem ersten Bild).
                    let m = s.data_dir.join("bildschirmfotos-erlaubt");
                    if c.screenshots_blocked { let _ = std::fs::remove_file(&m); } else { let _ = std::fs::write(&m, b"1"); }
                    false
                }
                // Sprache: eigener Weg (speichert selbst und baut die Texte neu auf)
                "lang" => { return None; }
                w if w.starts_with("warn") => {
                    let kind: usize = w[4..].parse().unwrap_or(3);
                    c.warn_days[kind.min(6)] = ablauf::WARN_DAYS[i.min(ablauf::WARN_DAYS.len() - 1)];
                    true
                }
                _ => false,
            };
            s.cfg.save(&s.data_dir);
            s.cfg.apply_lock();
            s.show_cfg();
            Some(relist)
        }).flatten();
        let Some(relist) = relist else { if k == "lang" { sprache::waehlen(i); } return; };
        if k == "clip" && !cfg!(target_os = "ios") && with_st(|s| s.cfg.clip_secs() == 0 || s.cfg.clip_secs() > 30).unwrap_or(false) { call_void("askNotify"); }
        if k == "notifylocked" && i == 1 { call_void("askNotify"); }
        if k == "screenshots" { with_activity(|env, act| { env.call_method(act, "setSecure", "(Z)V", &[JValue::Bool((i == 1) as u8)])?; Ok(()) }); }
        if relist && with_st(|s| s.vault.is_some()).unwrap_or(false) { reload_list(); with_st(|s| s.w().set_screen(ss("settings"))); }
    });
    w.on_d_reveal(|i| d_reveal(i as usize));
    w.on_d_copy(|i| d_copy(i as usize));
    w.on_d_tap(|i| d_tap(i as usize));
    w.on_d_open(|i| d_open(i as usize));
    w.on_copy(|p, key| {
        let r = with_st(|s| match s.visible.get(p as usize) { Some((Vis::Entry(i), _)) => s.rows[*i].values.get(key.as_str()).cloned(), _ => None });
        if let Some(v) = r.flatten() {
            let v = klickfeld::reiner_wert("text", &key, &v);
            let label = match key.as_str() { "Card Number" => tr("field_cardNumber"), "UserName" => tr("field_userName"), "Password" => tr("field_password"), k => k.to_string() };
            copy_value(&label, &v);
        }
    });
    edit::connect(w);
    gestalt::connect(w);
    typen::connect(w);
    kategorien::connect(w);
    vorlagen_handy::connect(w);
    schluessel::connect(w);
    anhang::connect(w);
    codezeigen::connect(w);
    widget::connect(w);
    schritt::connect(w);
    gauth::connect(w);
    with_st(|s| { s.show_cfg(); s.cfg.apply_lock(); });
    w.set_bio_available(bio::moeglich());
    #[cfg(target_os = "ios")]
    ios::bio_uebernehmen();
    refresh_vaults(w);
    w.set_bio_enrolled(bio::ok());
    bio::lauschen(w.get_screen() == "unlock");
    let (top, bottom) = insets_px();
    if top > 0 { let s = w.window().scale_factor(); w.set_top_inset(top as f32 / s + 4.0); w.set_bottom_inset(bottom as f32 / s + 4.0); }
}

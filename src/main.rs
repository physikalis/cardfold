//! Cardfold in Rust/Slint: derselbe Funktionsumfang wie die Flutter-Fassung 0.1.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(non_snake_case)] // das Programm heißt „Cardfold“

#[cfg(windows)]
mod aufraeumen;
mod bankdaten;
mod bankdaten_ui;
mod vorbelegung;
#[cfg(test)]
mod oberflaeche_test;
#[cfg(test)]
mod ohne_logos_test;
#[cfg(test)]
mod i18n_pruefung;
mod card;
mod datenort;
mod datenpaket;
mod logolager;
mod design;
mod entwurf;
mod gaestekarte;
mod mrz_lesen;
// Pass-Chip (BAC, Secure Messaging, DG1/DG2): am PC nur getestet, gelesen wird auf dem Handy per NFC
#[allow(dead_code)]
mod pass_chip;
mod mrz_ui;
mod chip_handy_ui;
mod share;
mod doks;
mod esta;
#[allow(dead_code)] // MRZ-Erkennung für den Ausweis-Scan; die Oberfläche baut der Hauptchat
mod i18n;
mod browser;
mod browser_schluessel;
mod browser_eigen;
mod browser_ui;
mod adressen;
mod ewallet;
mod import;
mod import_ui;
mod import_formate;
mod wappen;
#[cfg(windows)]
mod clip_win;
#[cfg(windows)]
use clip_win as clip;
#[cfg(target_os = "linux")]
mod clip_linux;
#[cfg(target_os = "linux")]
use clip_linux as clip;
#[cfg(windows)]
mod hello;

/// Windows Hello für diesen Tresor eingerichtet? (Außerhalb von Windows nie.)
fn hello_enabled(p: &Path) -> bool {
    #[cfg(windows)] { hello::enabled(p) }
    #[cfg(not(windows))] { let _ = p; false }
}
mod folders_ui;
mod keyfile;
mod notfall;
#[cfg(windows)]
mod autotype_win;
#[cfg(windows)]
use autotype_win as autotype;
#[cfg(target_os = "linux")]
mod autotype_linux;
#[cfg(target_os = "linux")]
use autotype_linux as autotype;
#[cfg(any(windows, target_os = "linux"))]
mod autotype_ui;
mod tippfolge;
mod icons;
mod settings;
mod instanz;
#[path = "../android/rust/src/zwischenstand.rs"]
mod zwischenstand;
#[cfg(target_os = "linux")]
mod linux;
mod eigenes_netz;
mod sync;
mod sync_ui;
mod wege;
mod templates;
mod types;
mod update;
mod update_ui;
mod vault;
mod verweise;
mod passphrase;
mod staerke;
mod sicherheit;
mod sicherheit_ui;
mod wlan;
#[cfg(any(windows, target_os = "linux"))]
mod kamera;
mod totp;
mod totp_uebernahme;
mod totp_ui;
mod vielflieger;
mod baum_ui;
mod klickfeld;
mod ruhe;
mod strichcode;
mod codekarte;
mod code_lesen;
mod qr_ui;
mod vorlagen;
mod generator_ui;
#[cfg(test)]
mod generator_test;
#[cfg(test)]
mod klickfeld_test;
mod visa_ui;

use card::{Face, Logos};
use design::*;
use entwurf::{De, GEN_COLORS, SWATCHES, bank_logo_name, bank_logo_of_design_id, design_logo_name, parse_hex};
use settings::Settings;
use slint::{Color, ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use templates::Templates;
use types::*;
use vault::{Entry, Vault, VaultError};

slint::include_modules!();

const CARDS: &str = "_cards";
const ALL: &str = "_all";
/// Wählbare Vorwarnzeiten in Tagen (2, 4, 6, 8 Wochen; 2, 3, 6, 9, 12 Monate).
const WARN_DAYS: [i64; 9] = [14, 28, 42, 56, 61, 91, 183, 274, 365];
/// Rückkehr zur diskreten Ansicht (Sekunden ohne Bedienung, 0 = nie).
const DISCREET_SECS: [u64; 5] = [30, 60, 120, 300, 0];
const FAVS: &str = "_favorites";
const EXPIRING: &str = "_expiring";
const MIN_PW: usize = 8;
/// „Nie“ (Sperre) bzw. „nur auf Vergessen“ (Zwischenablage). Jeder entscheidet selbst; die Hilfe nennt Vor- und Nachteile.
const NEVER: u64 = u64::MAX;
const IDLE_SECS: [u64; 8] = [60, 120, 300, 600, 900, 1800, 3600, NEVER];
const BG_SECS: [u64; 8] = [0, 30, 60, 120, 300, 900, 3600, NEVER];
const CLIP_SECS: [u64; 8] = [10, 20, 30, 45, 60, 120, 600, NEVER];
const TYPE_ICONS: [&str; 16] = ["credit_card", "account_balance", "badge", "card_membership", "health_and_safety", "key", "wifi", "sticky_note_2",
    "shopping_bag", "directions_car", "flight", "home", "school", "work", "local_library", "redeem"];
/// Kennzeichen eines Kopierwerts, der stattdessen zu einem Eintrag springt („vi::uuid“ folgt).
const ENTRY_LINK: &str = "\u{1}entry:";

/// Kennungsfelder der Bezahldienste; welche ein Anbieter nutzt, sagt `provider_fields`.
const PROVIDER_ID_FIELDS: [&str; 5] = ["Phone", "Email", "Pix Key", "UserName", "Linked Account"];

/// Felder, die ein Bezahldienst wirklich nutzt (leer gewählt oder unbekannt: alle).
fn provider_fields(id: &str) -> Vec<&'static str> {
    match id {
        "yape" | "plin" | "bim" | "tunki" | "bizum" | "mbway" | "swish" | "twint" | "vipps" | "nequi" | "daviplata" | "alipay" | "wechatpay" => vec!["Phone"],
        "pix" => vec!["Pix Key"],
        "paypal" => vec!["Email", "UserName"],
        "wise" | "revolut" => vec!["Email", "Phone", "UserName"],
        "wero" | "zelle" => vec!["Phone", "Email"],
        "mercadopago" => vec!["Email", "Phone", "Linked Account"],
        "codi" => vec!["Phone", "Linked Account"],
        "venmo" | "cashapp" => vec!["UserName", "Phone"],
        "upi" => vec!["UserName", "Phone"],
        _ => PROVIDER_ID_FIELDS.to_vec(),
    }
}

/// Regionen der Bezahldienste für den Anbieterdialog.
const PROVIDER_REGIONS: [(&str, &[&str]); 5] = [
    ("regionPeru", &["yape", "plin", "bim", "tunki"]),
    ("regionLatam", &["pix", "mercadopago", "nequi", "daviplata", "codi"]),
    ("regionEurope", &["paypal", "wero", "revolut", "wise", "bizum", "mbway", "twint", "swish", "vipps"]),
    ("regionNorthAmerica", &["zelle", "venmo", "cashapp"]),
    ("regionAsia", &["upi", "alipay", "wechatpay"]),
];

/// Feldtypen für eigene Felder; die Auswahllisten stehen am Ende (ab `CUSTOM_SELECT_FROM` mit Eingabe der Einträge).
const CUSTOM_KINDS: [&str; 18] = ["text", "multiline", "number", "secret", "password", "phone", "email", "url", "link", "iban", "bic", "expiry", "date", "boolean", "pan", "username",
    "select", "select_free"];
const CUSTOM_SELECT_FROM: usize = 16;

// ---- kleine Helfer --------------------------------------------------------------------

/// Größe der Logos in der Kartenliste (logische Pixel), wie im freigegebenen Entwurf.
const LOGO_W: f32 = 46.0;
const LOGO_H: f32 = 19.0;
/// Breite der offenen Karte in der Detailansicht (logische Pixel).
const CARD_DETAIL_W: f32 = 344.0;

fn ss(s: impl AsRef<str>) -> SharedString { s.as_ref().into() }
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
fn smodel(v: Vec<String>) -> ModelRc<SharedString> { model(v.into_iter().map(SharedString::from).collect()) }
fn col(c: u32) -> Color { Color::from_argb_encoded(c) }
/// Bricht einen Text an Wortgrenzen in Zeilen von höchstens `max` Zeichen um (Folgezeilen ohne Aufzählungspunkt eingerückt).
fn umbrechen(text: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut zeile = String::new();
    for wort in text.split_whitespace() {
        if !zeile.is_empty() && zeile.chars().count() + 1 + wort.chars().count() > max {
            out.push(std::mem::take(&mut zeile));
            if text.starts_with("• ") { zeile.push_str("   "); }
        }
        if !zeile.is_empty() && !zeile.ends_with("   ") { zeile.push(' '); }
        zeile.push_str(wort);
    }
    if !zeile.trim().is_empty() { out.push(zeile); }
    out
}

fn argb(c: Color) -> u32 { c.as_argb_encoded() }

fn type_icon(name: &str) -> &'static str {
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
        x => x,
    };
    icons::icon(n)
}

fn is_cloud_path(p: &str) -> bool {
    let p = p.to_lowercase();
    if p.contains("\\mega\\") || p.contains("/mega/") { return true; }
    ["onedrive", "dropbox", "google drive", "googledrive", "my drive", "icloud", "pcloud", "nextcloud", "schul-cloud"].iter().any(|m| p.contains(m))
}

fn mime_of(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.ends_with(".png") { "image/png" } else if n.ends_with(".jpg") || n.ends_with(".jpeg") { "image/jpeg" }
    else if n.ends_with(".gif") { "image/gif" } else if n.ends_with(".webp") { "image/webp" } else if n.ends_with(".svg") { "image/svg+xml" } else { "image/png" }
}

fn data_uri(name: &str, bytes: &[u8]) -> String {
    use base64::Engine;
    format!("data:{};base64,{}", mime_of(name), base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn now_ms() -> i64 { chrono::Utc::now().timestamp_millis() }

/// „0.2.0 Build 172 · 28.12.2026 07:10“ – Version, fortlaufende Build-Nummer und Bauzeit in Ortszeit.
fn build_info(lang: usize) -> String {
    let when = env!("CARDFOLD_BUILT").parse::<i64>().ok().and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map(|t| t.with_timezone(&chrono::Local).format(&format!("{} %H:%M", i18n::datumsformat(lang))).to_string()).unwrap_or_default();
    let version = env!("CARGO_PKG_VERSION");
    match env!("CARDFOLD_BUILD") {
        "" => format!("{version} · {when}"),
        build => format!("{version} Build {build} · {when}"),
    }
}

fn today() -> chrono::NaiveDate { chrono::Local::now().date_naive() }

/// Datumseingaben vereinheitlichen: `ddmmyyyy`, `ddmmyy`, `d.m.yy`, `d/m/yyyy`, `d-m-yyyy` → `dd.mm.yyyy`.
/// Zweistellige Jahre: bei Geburtsdaten das letzte passende Jahrhundert, sonst 20xx. Unklares bleibt unverändert.
fn normalize_date(v: &str, key: &str) -> Option<String> {
    use chrono::Datelike;
    let v = v.trim();
    if v.is_empty() { return None; }
    let parts: Vec<&str> = if v.chars().all(|c| c.is_ascii_digit()) {
        match v.len() { 8 => vec![&v[0..2], &v[2..4], &v[4..8]], 6 => vec![&v[0..2], &v[2..4], &v[4..6]], _ => return None }
    } else {
        let p: Vec<&str> = v.split(['.', '/', '-', ' ']).filter(|s| !s.is_empty()).collect();
        if p.len() != 3 || !p.iter().all(|s| s.chars().all(|c| c.is_ascii_digit())) { return None; }
        // ISO-Schreibweise JJJJ-MM-TT (z. B. aus Importen)
        if p[0].len() == 4 { vec![p[2], p[1], p[0]] } else { p }
    };
    let (d, m): (u32, u32) = (parts[0].parse().ok()?, parts[1].parse().ok()?);
    let mut y: i32 = parts[2].parse().ok()?;
    if parts[2].len() == 2 {
        let now = today().year();
        let k = key.to_lowercase();
        let birth = k.contains("birth") || k.contains("geburt") || k.contains("nacimiento");
        y += 2000;
        if birth && y > now { y -= 100; }
    } else if parts[2].len() != 4 { return None; }
    chrono::NaiveDate::from_ymd_opt(y, m, d)?;
    Some(format!("{d:02}.{m:02}.{y:04}"))
}

/// Tage bis zum Monatsende des Ablaufs.
fn days_left(expiry: &str) -> Option<i64> {
    let n = templates::normalize_expiry(expiry)?;
    let (m, y) = n.split_once('/')?;
    let (m, y): (u32, i32) = (m.parse().ok()?, 2000 + y.parse::<i32>().ok()?);
    let first_next = if m == 12 { chrono::NaiveDate::from_ymd_opt(y + 1, 1, 1)? } else { chrono::NaiveDate::from_ymd_opt(y, m + 1, 1)? };
    Some((first_next - chrono::Duration::days(1) - today()).num_days())
}

#[cfg(windows)]
fn idle_secs() -> u64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut li) == 0 { return 0; }
        (GetTickCount().wrapping_sub(li.dwTime) / 1000) as u64
    }
}
#[cfg(target_os = "linux")]
fn idle_secs() -> u64 { linux::leerlauf() }
#[cfg(not(any(windows, target_os = "linux")))]
fn idle_secs() -> u64 { 0 }

/// Bildschirm gesperrt (Windows-Sperrbildschirm)?
#[cfg(windows)]
fn screen_locked() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_SWITCHDESKTOP};
    unsafe {
        let h = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if h.is_null() { return true; }
        CloseDesktop(h);
        false
    }
}
#[cfg(target_os = "linux")]
fn screen_locked() -> bool { linux::gesperrt() }
#[cfg(not(any(windows, target_os = "linux")))]
fn screen_locked() -> bool { false }

// ---- Zustand ----------------------------------------------------------------------------

struct OV { v: Vault, live: Vec<Entry>, trash: Vec<Entry>, types: Vec<CardType> }

impl OV {
    fn new(v: Vault) -> OV { let mut o = OV { v, live: vec![], trash: vec![], types: vec![] }; o.refresh(); o }
    fn refresh(&mut self) {
        let (a, b) = self.v.entries();
        self.live = a;
        self.trash = b;
        self.types = self.v.types();
        // Bankkonto mit GiroCode erscheint als Karte (13.1), solange der Tresor keine eigene Fassung des Typs hat.
        if !self.v.has_type_override("bank_account") {
            if let Some(t) = self.types.iter_mut().find(|t| t.id == "bank_account") { t.show_as_card = true; }
        }
    }
    fn type_of(&self, id: &str) -> CardType { self.types.iter().find(|t| t.id == id).cloned().unwrap_or_else(|| self.v.type_by_id(id)) }
    fn entry(&self, uuid: &str) -> Option<&Entry> { self.live.iter().find(|e| e.uuid == uuid) }
}

#[derive(Clone, PartialEq)]
enum Target { Section(PathBuf, String), Trash(PathBuf), Sync(PathBuf), Types, Templates, Settings, Help, Sicherheit }

#[derive(Clone)]
enum NavAct { None, Go(Target), Folder(usize, String), Entry(usize, String), Cats(usize), NewFolder(usize) }


enum EdRow { Field(FieldDef, bool), Title, Tags, Add }

struct Ed {
    vi: usize,
    is_new: bool,
    work: Entry,
    /// Entwurf, aus dem der Editor stammt; verschwindet mit Speichern oder Verwerfen
    entwurf: Option<PathBuf>,
    /// Stand beim Öffnen des Editors (ein Abgleich kann den Eintrag inzwischen ändern)
    basis: Entry,
    title: String,
    custom: Vec<FieldDef>,
    pending: Vec<(String, Vec<u8>)>,
    /// Im Editor entfernte, schon gespeicherte Anhänge: werden erst beim Speichern gelöscht.
    removed: Vec<String>,
    bank: Option<String>,
    bank_manual: bool,
    bm: bankdaten_ui::BankStand,
    dirty: bool,
    back: bool,
    more: bool,
    revealed: HashSet<String>,
    rows: Vec<EdRow>,
    preview_w: f32,
    tpl: Vec<(String, String, String, Image)>,
    /// Aus einem QR-Code übernommene Felder (Marke „aus QR“).
    from_mrz: HashSet<String>,
    from_qr: HashSet<String>,
    /// Über das gekoppelte Handy aus dem Ausweis-Chip übernommene Felder (Marke „Chip“).
    from_chip: HashSet<String>,
    /// „Zwei-Faktor-Code einrichten“ gedrückt: Zeile für das Feld `otp` bleibt auch leer stehen.
    totp_row: bool,
}

struct Te { vi: usize, id: Option<String>, readonly: bool, name: String, icon: String, show_card: bool, payment: bool, default_design: Option<String>, fields: Vec<FieldDef>,
           new_tag: String, warn: Option<i64>, groups: Vec<String>, from_ed: bool }

enum ConfirmAct { Update, Beenden, Hintergrund, Entwurf(usize, PathBuf), EntwurfWeg(PathBuf), Browser(browser_ui::BrAsk), WipeExport, DeleteFolder(usize, String, String), Discard, DeleteForever(usize, String), DeleteType(usize, String), RemoveDevice(usize, String) }
enum InputAct { EditorField, TypeField, RenameDevice(usize), TypeOptions(usize) }
enum ListAct { FolderBank(Vec<Option<String>>), Move(usize, String, Vec<String>), AutoType(isize, Vec<(usize, String, Option<String>)>), Keyfile(usize, Vec<String>) }
enum SnackAct { Undo(PathBuf, String), Expiring(PathBuf), TrashFile(Vec<PathBuf>) }

struct App {
    /// Banken und Kartenherausgeber; `daten_bisher` nur nach dem Nachladen (für den Vergleich).
    daten: bankdaten::Bankdaten,
    daten_bisher: Option<bankdaten::Bankdaten>,
    up: update_ui::UpdateStand,
    wahl: Option<bankdaten_ui::WahlAkt>,
    w: slint::Weak<AppWindow>,
    st: Settings,
    lang: usize,
    tpl: Templates,
    logo_dir: Option<PathBuf>,
    vaults: Vec<OV>,
    target: Target,
    nav_acts: Vec<NavAct>,
    /// Baumliste neben der schmalen Symbolleiste (1.11): Aktionen ihrer Zeilen.
    nav_sub_acts: Vec<NavAct>,
    query: String,
    items: Vec<(usize, String)>,
    selected: Option<(PathBuf, String)>,
    back: bool,
    detail_back: bool,
    revealed: HashSet<String>,
    detail_copy: Vec<(String, String)>,
    /// Zwei-Faktor-Code des offenen Eintrags (Zeile in d-fields, Uhr im Sekundentakt)
    d_totp: Option<totp::Totp>,
    tile_w: f32,
    cache: HashMap<String, Image>,
    tiles: Rc<VecModel<Tile>>,
    rows: Rc<VecModel<Tile>>,
    unlock_path: Option<PathBuf>,
    /// Windows Hello auf diesem Gerät nutzbar (beim Start im Hintergrund geprüft).
    hello_available: bool,
    nv_folder: Option<PathBuf>,
    ed: Option<Ed>,
    de: Option<De>,
    color_target: String,
    te: Option<Te>,
    types_vault: usize,
    confirm: Option<ConfirmAct>,
    input: Option<InputAct>,
    list: Option<ListAct>,
    fo: Option<folders_ui::FoEdit>,
    ed_folder_ids: Vec<String>,
    gen_target: Option<usize>,
    pw_vault: usize,
    snack_act: Option<SnackAct>,
    snack_timer: Timer,
    clip_timer: Timer,
    clip_value: Option<String>,
    clip_once: bool,
    hidden_since: Option<Instant>,
    /// Passwortfeld der Startseite ist nach Ablauf der Sperrfrist schon geleert.
    pw_geleert: bool,
    opened_at: Instant,
    sync: sync_ui::SyncState,
    /// Misslungene Sicherung nur einmal je Sitzung melden
    sicherung_gemeldet: bool,
    /// Gesperrte Tresore mit bleibendem Browser-Zugang; während einer Anfrage stehen sie ab `ruhe_ab` in `vaults` (ruhe.rs)
    ruhend: Vec<ruhe::Ruhend>,
    ruhe_ab: Option<usize>,
    infobereich: Option<Infobereich>,
    versteckt: bool,
    /// Lage des Fensters: links, oben, Breite, Höhe, maximiert
    lage: Rc<std::cell::Cell<Option<[i64; 5]>>>,
    nur_frage: bool,
    /// Browser-Frage, die auf die Antwort einer anderen Rückfrage wartet (Titel, Text, Knopf)
    br_wartend: Option<(&'static str, String, &'static str, browser_ui::BrAsk)>,
    /// Meldungen, die bei geschlossenem Fenster anfielen
    spaeter: Vec<String>,
    /// Typ-Editor, der beim Sperren offen war (Tresor, Stand): geht nach dem Entsperren weiter
    te_merk: Option<(PathBuf, Te)>,
    im: Option<import_ui::ImState>,
    ga: Option<totp_ui::GaState>,
    /// Kamerafenster des Editors (Zwei-Faktor-QR-Code)
    cam: Option<totp_ui::EdCam>,
    im_vi: usize,
    /// Kartentypen im Bearbeiten-Menü (Indizes in `types`); „Debitkarte“ ist in „Bankkarte“ aufgegangen.
    ed_type_map: Vec<usize>,
    /// Tresor im Dialog „Kategorien festlegen“.
    cats_vi: usize,
    /// Exportdatei für Firefox: wird nach Frist, beim Sperren und beim Beenden überschrieben und gelöscht.
    fx_export: Option<(PathBuf, Instant)>,
}

thread_local! { static APP: RefCell<Option<Weak<RefCell<App>>>> = const { RefCell::new(None) }; }

/// Führt [f] mit dem App-Zustand aus; ist er gerade belegt, kurz danach.
fn with_app(f: impl FnOnce(&mut App) + 'static) {
    let s = APP.with(|a| a.borrow().as_ref().and_then(Weak::upgrade));
    let Some(s) = s else { return };
    match s.try_borrow_mut() {
        Ok(mut app) => f(&mut app),
        Err(_) => Timer::single_shot(Duration::ZERO, move || with_app(f)),
    };
}

impl App {
    fn w(&self) -> AppWindow { self.w.upgrade().expect("Fenster") }
    fn t(&self, k: &str) -> String { i18n::tr(k, self.lang) }
    fn tf(&self, k: &str, a: &[(&str, &str)]) -> String { i18n::trf(k, self.lang, a) }
    /// Eingebauter Name (Vorlage, Muster, Bank) in der Sprache der App.
    fn name_lokal(&self, n: &str) -> String { i18n::name(n, self.lang) }
    fn t_or(&self, k: &str, fallback: &str) -> String { if i18n::has(k) { self.t(k) } else { fallback.to_string() } }
    fn scale(&self) -> f32 { self.w().window().scale_factor() }
    fn style(&self) -> Option<TextStyleKind> { self.st.global_embossed.map(|e| if e { TextStyleKind::Embossed } else { TextStyleKind::Printed }) }

    fn field_label(&self, f: &FieldDef) -> String {
        if let Some(k) = f.label_key.as_deref().filter(|k| i18n::has(k)) { return self.t(k); }
        if let Some(c) = f.custom_label.as_deref().filter(|c| !c.trim().is_empty()) { return c.to_string(); }
        f.key.clone()
    }
    fn type_name(&self, t: &CardType) -> String {
        if let Some(k) = t.name_key.as_deref().filter(|k| i18n::has(k)) { return self.t(k); }
        if let Some(c) = t.custom_name.as_deref().filter(|c| !c.trim().is_empty()) { return c.to_string(); }
        t.id.clone()
    }
    fn country_name(&self, code: &str) -> String { country_code_key(code).map_or_else(|| code.to_string(), |k| self.t(&k)) }
    fn section_name(&self, t: &CardType) -> String { let k = format!("section_{}", t.id); if i18n::has(&k) { self.t(&k) } else { self.type_name(t) } }
    fn network_label(&self, id: &str) -> String { self.t_or(&format!("network_{id}"), id) }
    fn option_label(&self, f: &FieldDef, v: &str) -> String {
        match f.key.as_str() {
            "Network" | "Network 2" => self.network_label(v),
            "Card Kind" => self.t_or(&format!("cardKind_{v}"), v),
            "Document Type" => self.t_or(&format!("docType_{v}"), v),
            "Account Type" => self.t_or(&format!("accountType_{v}"), v),
            "WiFi Security" => if v == "none" { self.t("wifiSecurity_none") } else { doks::wifi_security_label(v) },
            "EAP Method" => v.to_uppercase(),
            "Phase 2" => if v == "none" { self.t("wifiPhase2_none") } else { doks::wifi_phase2_label(v) },
            "Barcode Format" => match v {
                "none" => self.t("barcode_none"),
                _ => { let n = strichcode::format_name(v); if n.is_empty() { v.into() } else { n.into() } }
            },
            "Code Design" => self.t_or(&format!("codeDesign_{v}"), v),
            "Brand Color" => self.t_or(&format!("brandColor_{v}"), v),
            "Provider" => doks::provider(v).map(|p| p.1.to_string()).unwrap_or_else(|| self.t_or(&format!("provider_{v}"), v)),
            "Program" => vielflieger::programm(v).map(|p| p.name.clone()).unwrap_or_else(|| if v == "other" { self.t("program_other") } else { v.to_string() }),
            "Card Design" => self.t_or(&format!("cardDesign_{v}"), v),
            "Seat Preference" => self.t_or(&format!("seat_{v}"), v),
            "Sex" => self.t_or(&format!("sex_{v}"), v),
            "Entries" => self.t_or(&format!("entries_{v}"), v),
            "Billing Cycle" => self.t_or(&format!("billing_{v}"), v),
            "Notice Period" => self.t_or(&format!("notice_{v}"), v),
            _ => v.to_string(),
        }
    }
    fn fmt_date(&self, d: chrono::NaiveDateTime) -> String {
        use chrono::TimeZone;
        let l = chrono::Local.from_utc_datetime(&d);
        l.format(i18n::datumsformat(self.lang)).to_string()
    }
    fn duration_label(&self, s: u64) -> String {
        if s == 0 { self.t("durationImmediately") }
        else if s == NEVER { self.t("durationNever") }
        else if s == 3600 { self.t("durationHour") }
        else if s % 60 == 0 { self.tf("durationMinutes", &[("n", &(s / 60).to_string())]) }
        else { self.tf("durationSeconds", &[("n", &s.to_string())]) }
    }

    fn snack(&mut self, text: String, act: Option<SnackAct>) {
        if self.versteckt && !self.spaeter.contains(&text) { self.spaeter.push(text.clone()); if self.spaeter.len() > 3 { self.spaeter.remove(0); } }
        let w = self.w();
        let (label, ms) = match &act {
            Some(SnackAct::Expiring(_)) => (self.t("show"), 9000),
            Some(SnackAct::TrashFile(_)) => (self.t("moveScreenshotToTrash"), 15000),
            Some(_) => (self.t("undo"), 4500),
            None => (String::new(), 4500),
        };
        w.set_snack_action(ss(label));
        w.set_snack(ss(text));
        self.snack_act = act;
        self.snack_timer.start(TimerMode::SingleShot, Duration::from_millis(ms), || with_app(|a| { a.w().set_snack(ss("")); a.snack_act = None; }));
    }

    fn vault_index(&self, p: &Path) -> Option<usize> { self.vaults.iter().position(|o| o.v.path == p) }

    // ---- Logos, Design, Kartenbilder ------------------------------------------------------

    /// Anzeigename eines Logos: Name der Bank, falls bekannt, sonst der Dateiname.
    fn logo_label(&self, n: &str) -> String {
        self.tpl.banks.iter().find(|b| bank_logo_name(&b.id) == n).map(|b| b.name.clone()).unwrap_or_else(|| n.replace(['-', '_'], " "))
    }

    fn logos_for(&self, d: &CardDesign, network: Option<&str>) -> Logos {
        let Some(dir) = &self.logo_dir else { return card::logos_with(d, network, |_| None) };
        card::logos_with(d, network, |n: &str| logolager::logo_datei(dir, n).map(|p| p.to_string_lossy().replace('\\', "/")))
    }

    fn design_for(&self, e: &Entry, t: &CardType) -> CardDesign {
        if let Some(d) = &e.design { return d.clone(); }
        t.default_design_id.as_deref().and_then(|id| self.tpl.design_by_id(id)).cloned().unwrap_or_else(CardDesign::fallback)
    }

    fn face_of(e: &Entry, t: &CardType, masked: bool) -> Face {
        let plain = |k: &str| e.get(k).map(str::trim).filter(|v| !v.is_empty()).map(String::from);
        let on_card = |k: &str| plain(k).filter(|_| t.field(k).is_none_or(|f| f.show_on_card));
        Face { issuer: plain("Issuer"), product: plain("Product"), number: on_card("Card Number"), holder: on_card("Cardholder"),
               expiry: on_card("Expiry"), valid_from: on_card("Valid From"), cvv: on_card("CVV"), network: plain("Network"), masked,
               iban: on_card("IBAN"), phone: plain("Service Phone"),
               sperre: plain("Block Hotline Domestic"), sperre_ausland: plain("Block Hotline International"), web: plain("URL"),
               barcode: plain("Barcode Value").map(|v| (e.get("Barcode Format").unwrap_or("code128").to_string(), v))
                   .filter(|(f, _)| strichcode::FORMATE_1D.contains(&f.as_str())) }
    }

    fn background_of(&self, vi: usize, uuid: &str, d: &CardDesign, pending: &[(String, Vec<u8>)]) -> Option<String> {
        let name = d.background_image_ref.as_deref()?.strip_prefix("attachment:")?;
        if let Some((_, b)) = pending.iter().find(|(n, _)| n == name) { return Some(data_uri(name, b)); }
        self.vaults.get(vi)?.v.attachment(uuid, name).map(|b| data_uri(name, &b))
    }

    /// Kartenbild eines Eintrags; Vorderseite verdeckt, Rückseite offen.
    /// Kartenbild; `open` zeigt die Vorderseite unmaskiert (nur für die ausgewählte Karte).
    fn card_image(&mut self, vi: usize, e: &Entry, back: bool, open: bool, logical_w: f32) -> Image {
        let px = (logical_w * self.scale()).round().max(16.0);
        let key = format!("{}|{}|{}|{}|{}|{}|{:?}|{}", self.vaults[vi].v.path.display(), e.uuid, e.modified, back, open, px, self.st.global_embossed, self.st.mask_zero);
        if let Some(i) = self.cache.get(&key) { return i.clone(); }
        let t = self.vaults[vi].type_of(&e.type_id);
        let img = match self.special_image(vi, e, &t, back, !back && !open, px as f64, &[]) {
            Some(i) => i,
            None => {
                let d = self.design_for(e, &t);
                let mut face = Self::face_of(e, &t, !back && !open);
                if face.masked { baum_ui::mask_face(&mut face, self.st.mask_zero); }
                let logos = self.logos_for(&d, face.network.as_deref());
                let bg = self.background_of(vi, &e.uuid, &d, &[]);
                card::render(&d, &face, back, self.style(), &logos, bg.as_deref(), px as f64)
            }
        };
        if self.cache.len() > 400 { self.cache.clear(); }
        self.cache.insert(key, img.clone());
        img
    }

    /// Ausweise, Pässe, WLAN, Allzweckkarte und Bezahldienste zeichnet doks.rs, die Konto-Karte mit GiroCode
    /// qr_ui.rs (None = normale Bankkarte).
    fn special_image(&self, vi: usize, e: &Entry, t: &CardType, back: bool, masked: bool, px: f64, pending: &[(String, Vec<u8>)]) -> Option<Image> {
        let (svg, hochkant) = self.special_svg(vi, e, t, back, masked, pending)?;
        let h = (px / 1.5858).round();
        let w = if hochkant { (h / 1.5858).round() } else { px.round() };
        card::rasterize(&svg, w as u32, h as u32).map(slint::Image::from_rgba8_premultiplied)
    }

    /// Bild einer Sonderkarte als SVG und ob es hochkant steht.
    fn special_svg(&self, vi: usize, e: &Entry, t: &CardType, back: bool, masked: bool, pending: &[(String, Vec<u8>)]) -> Option<(String, bool)> {
        if !sonderkarte(&t.id) { return None; }
        let get = |k: &str| e.get(k).map(String::from);
        let v = doks::Values { get: &get };
        let labels = |k: &str| t.field(k).map(|f| self.field_label(f)).unwrap_or_else(|| self.t_or(k, k));
        let look = || {
            let (base, text) = match (e.design.as_ref(), t.id.as_str()) {
                (Some(d), _) => (d.base.colors.clone(), d.text_color),
                (None, "wifi") => (vec![0xFF0F5E63, 0xFF0A3F43], 0xFFFFFFFF),
                (None, "payment_service") => (vec![], 0xFFFFFFFF),
                _ => (vec![0xFF37474F, 0xFF263238], 0xFFFFFFFF),
            };
            let own = e.design.as_ref().and_then(|d| d.bank_logo_ref.as_deref()).and_then(|r| r.strip_prefix("attachment:")).and_then(|n| {
                if let Some((_, b)) = pending.iter().find(|(x, _)| x == n) { return Some(data_uri(n, b)); }
                self.vaults.get(vi)?.v.attachment(&e.uuid, n).map(|b| data_uri(n, &b))
            });
            let logo = own.or_else(|| e.design.as_ref().and_then(|d| self.logos_for(d, None).bank));
            doks::Look { base, text, logo }
        };
        let photo = || -> Option<String> {
            let is_img = |n: &str| { let l = n.to_lowercase(); (l.starts_with("foto") || l.starts_with("photo") || l.starts_with("bild")) && (l.ends_with(".jpg") || l.ends_with(".jpeg") || l.ends_with(".png")) };
            if let Some((n, b)) = pending.iter().find(|(n, _)| is_img(n)) { return Some(data_uri(n, b)); }
            let n = e.attachments.iter().find(|n| is_img(n))?;
            self.vaults.get(vi)?.v.attachment(&e.uuid, n).map(|b| data_uri(n, &b))
        };
        let photo_s;
        if t.id == "bank_account" {
            return Some((self.giro_svg(e, &look(), back, masked), false));
        }
        if codekarte::ist_codekarte(&t.id) {
            let daten = codekarte::daten(e, t, &look(), photo(), &labels);
            let svg = doks::special_svg(&doks::Special::Code { daten }, &v, &labels, back, masked);
            return Some((svg, codekarte::hochkant(e, t)));
        }
        let special = match t.id.as_str() {
            "wifi" => doks::Special::Wifi { look: look() },
            "payment_service" => doks::Special::Payment { look: look(), logo: doks::payment_logo(true, &get, &|n| self.logo_file(&[n.to_string()])) },
            "frequent_flyer" => doks::Special::Flyer { flyer: self.flyer_of(e) },
            "general_card" => {
                let (off, cols) = types::general_layout(e.get(types::F_LAYOUT));
                let rows = all_fields(e, t).into_iter()
                    .filter(|f| !INTERNAL_KEYS.contains(&f.key.as_str()) && !matches!(f.key.as_str(), "Notes" | "Barcode Value" | "Barcode Format") && !off.contains(&f.key))
                    .filter_map(|f| { let v = e.get(&f.key)?.trim().to_string(); (!v.is_empty()).then(|| (self.field_label(&f), if f.protected { "••••••".into() } else { v })) })
                    .collect();
                let title = if e.title.trim().is_empty() { self.type_name(t) } else { e.title.clone() };
                let code = e.get("Barcode Value").map(|v| (e.get("Barcode Format").unwrap_or("").to_string(), v.to_string()))
                    .filter(|(f, _)| f != "none");
                doks::Special::General { title, rows, code, look: look(), cols }
            }
            _ => {
                let kind = doks::doc_kind(&t.id, e.get("Document Type"))?;
                photo_s = photo();
                doks::Special::Doc { kind, photo: photo_s.as_deref() }
            }
        };
        Some((doks::special_svg(&special, &v, &labels, back, masked), false))
    }

    /// Kleines einfarbiges Logo (Bank, sonst Netz) für die Liste: weiß mit Deckkraft, Slint färbt es im Farbschema ein.
    /// Weiße Flächen des Logos werden ausgespart, damit es auf hell und dunkel gleich wirkt.
    fn logo_image(&mut self, e: &Entry, t: &CardType) -> Image {
        let d = self.design_for(e, t);
        let network = e.get("Network").map(str::trim).filter(|v| !v.is_empty()).map(String::from);
        let logos = self.logos_for(&d, network.as_deref());
        let dienst = || (t.id == "payment_service").then(|| doks::payment_logo(false, &|k| e.get(k).map(String::from), &|n| self.logo_file(&[n.to_string()]))).flatten();
        let Some(src) = logos.short.or(logos.bank).or_else(dienst).or(logos.network) else { return Image::default() };
        let k = if self.st.icons_large { 1.6 } else { 1.0 };
        let (bw, bh) = ((LOGO_W * k * self.scale()).round() as u32, (LOGO_H * k * self.scale()).round() as u32);
        let key = format!("logo|{src}|{bw}");
        if let Some(i) = self.cache.get(&key) { return i.clone(); }
        let Some(out) = card::logo_mark(&src, bw, bh) else { return Image::default() };
        let img = Image::from_rgba8(out);
        self.cache.insert(key, img.clone());
        img
    }

    // ---- Start ----------------------------------------------------------------------------

    fn refresh_recent(&mut self) {
        let list: Vec<Recent> = self.st.recent.iter().map(|p| {
            let pb = PathBuf::from(p);
            Recent { path: ss(p), name: ss(pb.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()), missing: !pb.exists(), due: ss(self.due_hint(p)) }
        }).collect();
        self.w().set_recent(model(list));
    }

    fn show_unlock(&mut self, p: PathBuf) {
        if let Some(i) = self.vault_index(&p) {
            self.target = Target::Section(self.vaults[i].v.path.clone(), CARDS.into());
            self.go_home();
            return;
        }
        let w = self.w();
        w.set_unlock_name(ss(p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
        w.set_unlock_path(ss(p.to_string_lossy()));
        w.set_unlock_due(ss(self.due_hint(&p.to_string_lossy())));
        w.set_unlock_error(ss(""));
        w.set_hello_ready(self.hello_available && hello_enabled(&p));
        self.show_keyfile(&p);
        w.set_start_mode(ss("unlock"));
        self.unlock_path = Some(p);
    }

    fn open_recent(&mut self, i: usize) {
        let Some(p) = self.st.recent.get(i).cloned() else { return };
        if !Path::new(&p).exists() { self.snack(self.t("startFileMissing"), None); return; }
        self.show_unlock(PathBuf::from(p));
    }

    fn pick_vault(&mut self) {
        if let Some(p) = rfd::FileDialog::new().set_title(self.t("pickVaultFileTitle")).add_filter("KeePass (KDBX)", &["kdbx"]).pick_file() {
            self.show_unlock(p);
        }
    }

    fn unlock(&mut self, pw: String) {
        let Some(p) = self.unlock_path.clone() else { return };
        if pw.is_empty() { return; }
        let w = self.w();
        w.set_busy(true);
        w.set_unlock_error(ss(""));
        let kf = self.keyfile_for(&p);
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let r = match kf { Some(Err(e)) => Err(VaultError::Other(e)), Some(Ok(b)) => Vault::open_with(&p, &pw, Some(b)), None => Vault::open(&p, &pw) };
            let ms = t0.elapsed().as_millis();
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.opened(p, r, ms, false, true)));
        });
    }

    /// Mit Windows Hello entsperren: Passwort aus dem TPM-geschützten Speicher holen, dann öffnen.
    fn hello_unlock(&mut self) {
        let Some(p) = self.unlock_path.clone() else { return };
        let w = self.w();
        w.set_busy(true);
        w.set_unlock_error(ss(""));
        #[cfg(windows)]
        std::thread::spawn(move || {
            let r = hello::unlock(&p);
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| match r {
                Err(e) => { let w = a.w(); w.set_busy(false); w.set_unlock_error(ss(a.tf("helloFailed", &[("error", &e)]))); }
                Ok(pw) => {
                    let t0 = Instant::now();
                    let kf = a.keyfile_for(&p);
                    std::thread::spawn(move || {
                        let r = match kf { Some(Err(e)) => Err(VaultError::Other(e)), Some(Ok(b)) => Vault::open_with(&p, &pw, Some(b)), None => Vault::open(&p, &pw) };
                        let ms = t0.elapsed().as_millis();
                        let _ = slint::invoke_from_event_loop(move || with_app(move |a| {
                            if matches!(r, Err(VaultError::WrongPassword)) {
                                hello::disable(&p);
                                let w = a.w();
                                w.set_busy(false);
                                w.set_hello_ready(false);
                                w.set_unlock_error(ss(a.t("helloStale")));
                                return;
                            }
                            a.opened(p, r, ms, false, false);
                        }));
                    });
                }
            }));
        });
    }

    /// Windows Hello für einen geöffneten Tresor ein- oder ausschalten.
    fn st_hello(&mut self, vi: usize, on: bool) {
        let Some(o) = self.vaults.get(vi) else { return };
        let (p, name) = (o.v.path.clone(), o.v.name());
        #[cfg(windows)]
        {
            if !on {
                hello::disable(&p);
                self.snack(self.tf("helloOff", &[("name", &name)]), None);
                self.refresh_settings();
                return;
            }
            let pw = o.v.master_password().to_string();
            std::thread::spawn(move || {
                let r = hello::enroll(&p, &pw);
                let _ = slint::invoke_from_event_loop(move || with_app(move |a| {
                    match r {
                        Ok(()) => a.snack(a.tf("helloOn", &[("name", &name)]), None),
                        Err(e) => a.snack(a.tf("helloFailed", &[("error", &e)]), None),
                    }
                    a.refresh_settings();
                }));
            });
        }
        #[cfg(not(windows))]
        { let _ = (p, name, on); }
    }

    /// `typed`: Hauptpasswort eingetippt (nicht Windows Hello) – das zählt als bestandene Passwort-Erinnerung.
    fn opened(&mut self, p: PathBuf, r: Result<Vault, VaultError>, ms: u128, created: bool, typed: bool) {
        let w = self.w();
        w.set_busy(false);
        match r {
            Ok(v) => {
                eprintln!("Tresor geöffnet in {ms} ms");
                self.opened_at = Instant::now();
                self.st.add_recent(&v.path.to_string_lossy());
                let ort = v.path.to_string_lossy().to_string();
                if created || typed || self.st.reminder_next(&ort).is_none() { self.st.reminder_set(&ort, !created && typed, now_ms()); }
                let path = v.path.clone();
                let mut v = v;
                self.ruhe_weg(&path);
                // Der Browser-Zugang hat gerade noch etwas gespeichert: dazunehmen.
                if v.datei_geaendert() { let _ = v.fremdes_uebernehmen(); }
                self.nur_frage = false;
                self.vaults.push(OV::new(v));
                self.store_due(self.vaults.len() - 1);
                self.sync_vault_opened(self.vaults.len() - 1);
                self.nach_speichern(self.vaults.len() - 1);
                self.target = Target::Section(path, CARDS.into());
                w.set_start_mode(ss("list"));
                w.set_locked_note(false);
                self.go_home();
                // Hinweis beim Entsperren: was abläuft (Archiv ausgenommen), mit Sprung zu „Läuft ab“.
                if self.st.unlock_notice {
                    let vi = self.vaults.len() - 1;
                    let arch = self.archive_set(vi);
                    let (mut red, mut yellow) = (0, 0);
                    for e in &self.vaults[vi].live { match self.expiry_status(vi, e, &arch) { Some((true, _)) => red += 1, Some(_) => yellow += 1, None => {} } }
                    if red + yellow > 0 {
                        let p = self.vaults[vi].v.path.clone();
                        let text = match (red, yellow) {
                            (0, y) => self.tf("unlockSoon", &[("n", &y.to_string())]),
                            (r, 0) => self.tf("unlockExpired", &[("n", &r.to_string())]),
                            (r, y) => self.tf("unlockBoth", &[("r", &r.to_string()), ("n", &y.to_string())]),
                        };
                        self.snack(text, Some(SnackAct::Expiring(p)));
                    }
                }
                // Nur nach Windows Hello fragen: Wer das Passwort gerade eingetippt hat, kennt es.
                let due = !typed && self.st.reminder_enabled && self.st.reminder_next(&ort).is_some_and(|n| now_ms() >= n);
                if due { self.open_pw(self.vaults.len() - 1, "remind"); }
                self.entwurf_anbieten(self.vaults.len() - 1);
                // Zuletzt: Der Browser fragt sofort zurück.
                self.br_stand();
            }
            Err(VaultError::WrongPassword) => w.set_unlock_error(ss(self.t(if self.st.keyfiles.contains_key(&p.to_string_lossy().to_string()) { "wrongPasswordOrKeyfile" } else { "wrongPassword" }))),
            Err(e) => {
                let msg = self.tf("openFailed", &[("error", &e.to_string())]);
                if created { w.set_nv_error(ss(msg)) } else { w.set_unlock_error(ss(msg)) }
            }
        }
        let _ = p;
    }

    fn choose_folder(&mut self) {
        if let Some(p) = rfd::FileDialog::new().set_title(self.t("chooseFolder")).pick_folder() {
            let w = self.w();
            w.set_nv_cloud(is_cloud_path(&p.to_string_lossy()));
            w.set_nv_folder(ss(p.to_string_lossy()));
            self.nv_folder = Some(p);
        }
    }

    fn create_vault(&mut self, name: String, p1: String, p2: String) {
        let w = self.w();
        let name = name.trim().to_string();
        let err = |a: &App, k: &str| a.w().set_nv_error(ss(a.t(k)));
        if name.is_empty() { return err(self, "fieldRequired"); }
        let Some(folder) = self.nv_folder.clone() else { return err(self, "noFolderChosen") };
        if p1.chars().count() < MIN_PW { w.set_nv_error(ss(self.tf("passwordTooShort", &[("min", &MIN_PW.to_string())]))); return; }
        if p1 != p2 { return err(self, "passwordsDoNotMatch"); }
        let file: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
        let path = folder.join(format!("{file}.kdbx"));
        if path.exists() { return err(self, "fileExists"); }
        if w.get_nv_adopt() != "" && self.sync.adopt.is_some() { self.adopt_vault(path, p1); return; }
        w.set_busy(true);
        w.set_nv_error(ss(""));
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let r = Vault::create(&path, &p1, &name);
            let ms = t0.elapsed().as_millis();
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.opened(path, r, ms, true, true)));
        });
    }

    fn lock(&mut self) {
        self.sync_lock();
        // Kamera der Authenticator-Übernahme aus, Geheimnisse aus dem Speicher
        if self.ga.take().is_some() { self.w().set_im_open(false); self.w().set_im_cam_on(false); }
        self.cam_close();
        self.fx_wipe(false);
        self.up_suchen();
        // Offene Browser-Frage ohne offenen Tresor: verwerfen (der Browser bekommt „abgebrochen“).
        self.br_wartend = None;
        if matches!(self.confirm, Some(ConfirmAct::Browser(_))) { self.confirm = None; self.w().set_confirm_open(false); }
        if self.vaults.is_empty() { return; }
        // Stand der Termine nach Änderungen merken, damit der Hinweis auf der Startseite stimmt.
        for vi in 0..self.vaults.len() { self.store_due(vi); }
        let entwurf = self.entwurf_sichern();
        let rest = self.rest_speichern().or(entwurf);
        if let Some(te) = self.te.take().filter(|t| !t.readonly) {
            self.te_merk = Some((self.vaults[te.vi].v.path.clone(), te));
        }
        // Offene Rückfrage verwerfen (eine wartende Browser-Anfrage bekommt dann „abgebrochen“).
        self.confirm = None;
        self.ruhe_anlegen();
        self.vaults.clear();
        self.ruhe_anzeigen();
        self.titel();
        self.br_stand();
        self.cache.clear();
        self.ed = None;
        self.de = None;
        self.te = None;
        self.selected = None;
        self.d_totp = None;
        self.w().set_d_fields(model(vec![]));
        self.query.clear();
        self.tiles.set_vec(vec![]);
        self.rows.set_vec(vec![]);
        let w = self.w();
        w.set_ed_open(false);
        w.set_de_open(false);
        w.set_te_open(false);
        w.set_confirm_open(false);
        w.set_input_open(false);
        w.set_pick_open(false);
        w.set_gen_open(false);
        w.set_color_open(false);
        clear_pw(&w); w.set_pw_mode(ss(""));
        w.set_detail_page(false);
        w.set_search(ss(""));
        w.set_page(ss("start"));
        w.set_start_mode(ss("list"));
        w.set_start_as_route(false);
        w.set_locked_note(true);
        self.refresh_recent();
        if let Some(m) = rest { self.snack(m, None); }
    }

    // ---- Hauptansicht ------------------------------------------------------------------

    fn go_home(&mut self) {
        let w = self.w();
        w.set_page(ss("home"));
        w.set_start_as_route(false);
        self.refresh_all();
    }

    /// Fenstertitel: offene Tresore, dazu „portabel“, wenn die Daten neben dem Programm liegen.
    fn titel(&self) {
        let mut t: String = self.vaults.iter().map(|o| format!(" · {}", o.v.name())).collect();
        if datenort::portable_dir().is_some() { t.push_str(&format!(" · {}", self.t("portable"))); }
        self.w().set_title_extra(ss(t));
    }

    fn refresh_all(&mut self) {
        self.titel();
        self.rebuild_nav();
        self.refresh_content();
        self.refresh_settings();
    }


    fn archive_set(&self, vi: usize) -> HashSet<String> { self.archive_folders(vi) }

    /// Ablaufzustand eines Eintrags: Some((abgelaufen, Tage bis Ablauf)), wenn abgelaufen oder innerhalb der Vorwarnzeit.
    /// Die Vorwarnzeit hängt von der Art ab (Einstellungen): Bankkarten 8 Wochen, Reisepässe 9 Monate, Ausweise 3 Monate, sonst 4 Wochen.
    fn expiry_status(&self, vi: usize, e: &Entry, archive: &HashSet<String>) -> Option<(bool, i64)> {
        let (days, window) = self.expiry_days(vi, e, archive)?;
        if days < 0 { Some((true, days)) } else if days <= window { Some((false, days)) } else { None }
    }

    /// Tage bis zum maßgeblichen Termin (Ablauf bzw. letzter Kündigungstag) und Vorwarnzeit; Archiv ausgenommen.
    fn expiry_days(&self, vi: usize, e: &Entry, archive: &HashSet<String>) -> Option<(i64, i64)> {
        if self.st.archive_silent && archive.contains(&e.folder) { return None; }
        if e.type_id == "subscription" {
            // Abos und Verträge: gewarnt wird vor dem letzten Kündigungstag (Laufzeitende minus Kündigungsfrist).
            let raw = e.get("Valid Until").filter(|v| !v.trim().is_empty())?;
            let n = normalize_date(raw, "Valid Until").unwrap_or_else(|| raw.to_string());
            let end = chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok()?;
            let deadline = match e.get("Notice Period").unwrap_or("") {
                "1w" => end - chrono::Duration::days(7), "2w" => end - chrono::Duration::days(14),
                "1m" => end.checked_sub_months(chrono::Months::new(1))?, "2m" => end.checked_sub_months(chrono::Months::new(2))?,
                "3m" => end.checked_sub_months(chrono::Months::new(3))?, "6m" => end.checked_sub_months(chrono::Months::new(6))?,
                _ => end,
            };
            let days = (deadline - today()).num_days();
            let window = self.vaults[vi].type_of(&e.type_id).warn_days.unwrap_or(self.st.warn_days[4]);
            return Some((days, window));
        }
        let days = if let Some(x) = e.get("Expiry").filter(|x| !x.trim().is_empty()) { days_left(x)? }
            else {
                let raw = ["Expiry Date", "Valid Until"].iter().find_map(|k| e.get(k).filter(|v| !v.trim().is_empty()))?;
                let n = normalize_date(raw, "Expiry Date").unwrap_or_else(|| raw.to_string());
                let d = chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok()?;
                (d - today()).num_days()
            };
        let t = self.vaults[vi].type_of(&e.type_id);
        Some((days, self.warn_window(&t, e)))
    }

    /// Termine des Tresors für den Ablaufhinweis bei gesperrtem Tresor merken (Einstellungen, „expiry.due“).
    fn store_due(&mut self, vi: usize) {
        let arch = self.archive_set(vi);
        let heute = today();
        let mut list = vec![];
        if self.st.notify_locked {
            for e in &self.vaults[vi].live {
                let Some((days, window)) = self.expiry_days(vi, e, &arch) else { continue };
                let ab = heute + chrono::Duration::days(days - window);
                let name = self.st.notify_names.then(|| if e.title.trim().is_empty() { self.t("untitled") } else { e.title.clone() });
                list.push(settings::Due { ab: ab.format("%Y-%m-%d").to_string(), abo: e.type_id == "subscription", name });
            }
        }
        let key = self.vaults[vi].v.path.to_string_lossy().to_string();
        let alt = self.st.due.get(&key).cloned().unwrap_or_default();
        if alt == list { return; }
        if list.is_empty() { self.st.due.remove(&key); } else { self.st.due.insert(key, list); }
        self.st.save();
    }

    /// Hinweis für die Startseite: wie viele Einträge des gesperrten Tresors bald ablaufen (ohne Entsperren).
    fn due_hint(&self, path: &str) -> String {
        let heute = today();
        let due: Vec<&settings::Due> = self.st.due.get(path).into_iter().flatten()
            .filter(|d| chrono::NaiveDate::parse_from_str(&d.ab, "%Y-%m-%d").is_ok_and(|ab| ab <= heute)).collect();
        if due.is_empty() || !self.st.notify_locked { return String::new(); }
        let n = due.len();
        let titel = self.tf(if due.iter().all(|d| d.abo) { "andKtDueSubs" } else { "andKtDueCards" }, &[("n", &n.to_string())]);
        let namen: Vec<&str> = due.iter().filter_map(|d| d.name.as_deref()).collect();
        if namen.is_empty() { titel } else { format!("{titel}: {}", namen.join(", ")) }
    }

    /// Vorwarnzeit für einen Eintrag: eigene des Kartentyps, sonst die der Art in den Einstellungen.
    fn warn_window(&self, t: &CardType, e: &Entry) -> i64 {
        if let Some(d) = t.warn_days { return d; }
        self.st.warn_days[Self::warn_kind(t, e.get("Document Type"))]
    }

    /// Art der Vorwarnzeit (Index in den Einstellungen).
    fn warn_kind(t: &CardType, doc: Option<&str>) -> usize {
        if t.is_payment_card { 0 }
            else if t.id == "passport" || (t.id == "identity_card" && doc == Some("passport")) { 1 }
            else if t.id == "identity_card" || t.id == "visa" { 2 }
            else if t.id == "subscription" { 4 }
            else if matches!(t.id.as_str(), "payment_service" | "membership" | "customer_card" | "insurance_card" | "frequent_flyer") { 5 }
            else if t.id == "software_license" { 6 } else { 3 }
    }


    /// Hinweistext zum Ablauf (rot = abgelaufen).
    fn entry_badge(&self, vi: usize, e: &Entry, archive: &HashSet<String>) -> (String, bool) {
        match self.expiry_status(vi, e, archive) {
            Some((true, _)) if e.type_id == "subscription" => (self.t("noticeMissed"), true),
            Some((false, d)) if e.type_id == "subscription" => (self.tf("noticeInDays", &[("days", &d.to_string())]), false),
            Some((true, _)) => (self.t("expired"), true),
            Some((false, d)) if d > 60 => (self.tf("expiresInMonths", &[("months", &(d / 30).to_string())]), false),
            Some((false, d)) if d >= 14 => (self.tf("expiresInWeeks", &[("weeks", &(d / 7).to_string())]), false),
            Some((false, d)) => (self.tf("expiresInDays", &[("days", &d.to_string())]), false),
            None => (String::new(), false),
        }
    }

    fn effective_target(&mut self) -> Target {
        let ok = match &self.target {
            Target::Types | Target::Templates | Target::Settings | Target::Help | Target::Sicherheit => true,
            Target::Section(p, _) | Target::Trash(p) | Target::Sync(p) => self.vault_index(p).is_some(),
        };
        if !ok { self.target = Target::Section(self.vaults[0].v.path.clone(), CARDS.into()); }
        self.target.clone()
    }


    fn go(&mut self, t: Target) {
        sicherheit_ui::rueckweg_loeschen();
        self.target = t;
        self.query.clear();
        self.selected = None;
        self.w().set_search(ss(""));
        self.w().set_detail_page(false);
        self.rebuild_nav();
        self.refresh_content();
    }


    fn nav_close(&mut self, i: usize) {
        let Some(vi) = self.w().get_nav().row_data(i).map(|n| n.vault as usize) else { return };
        if self.vaults.len() <= 1 || vi >= self.vaults.len() { return; }
        self.store_due(vi);
        let entwurf = self.entwurf_sichern();
        let rest = self.vaults[vi].v.sichern_oder_retten().or(entwurf);
        if self.ed.is_some() { self.ed.as_mut().unwrap().entwurf = None; self.close_editor(); }
        self.ruhe_anlegen_fuer(vi);
        self.sync_vault_closed(vi);
        self.vaults.remove(vi);
        self.selected = None;
        self.d_totp = None;
        self.w().set_detail_page(false);
        self.refresh_all();
        self.ruhe_anzeigen();
        self.br_stand();
        if let Some(m) = rest { self.snack(m, None); }
    }


    fn matches(&self, o: &OV, e: &Entry, q: &str) -> bool {
        let t = o.type_of(&e.type_id);
        if e.title.to_lowercase().contains(q) || self.type_name(&t).to_lowercase().contains(q) { return true; }
        let qd = templates::digits(q);
        for f in all_fields(e, &t) {
            if f.protected || INTERNAL_KEYS.contains(&f.key.as_str()) { continue; }
            let Some(v) = e.get(&f.key) else { continue };
            if v.to_lowercase().contains(q) { return true; }
            if f.kind == "select" && self.option_label(&f, v).to_lowercase().contains(q) { return true; }
            if f.kind == "pan" && qd.len() >= 4 && qd.len() == q.replace(' ', "").len() && templates::digits(v).contains(&qd) { return true; }
        }
        false
    }

    fn entry_at(&self, vi: usize, uuid: &str) -> Option<&Entry> { self.vaults.get(vi)?.entry(uuid) }

    fn refresh_content(&mut self) {
        if self.vaults.is_empty() { return; }
        let target = self.effective_target();
        let w = self.w();
        let searching = !self.query.trim().is_empty();
        let content = match (&target, searching) {
            (_, true) | (Target::Section(..), _) => "entries",
            (Target::Trash(_), _) => "trash",
            (Target::Sync(_), _) => "sync",
            (Target::Types, _) => "types",
            (Target::Templates, _) => "templates",
            (Target::Settings, _) => "settings",
            (Target::Help, _) => "help",
            (Target::Sicherheit, _) => "safety",
        };
        w.set_content(ss(content));
        match content {
            "entries" => self.refresh_entries(),
            "trash" => self.refresh_trash(),
            "types" => self.refresh_types(),
            "templates" => self.vorlagen_refresh(),
            "sync" => self.refresh_sync(),
            "safety" => self.si_refresh(),
            "help" => {}
            _ => self.refresh_settings(),
        }
    }

    fn refresh_entries(&mut self) {
        let (mut items, title, can_new, empty) = self.current_items();
        items.sort_by(|a, b| {
            let (ea, eb) = (self.entry_at(a.0, &a.1).unwrap(), self.entry_at(b.0, &b.1).unwrap());
            eb.favorite.cmp(&ea.favorite).then_with(|| ea.title.to_lowercase().cmp(&eb.title.to_lowercase()))
        });
        if let Some((p, u)) = &self.selected {
            if !items.iter().any(|(vi, uu)| &self.vaults[*vi].v.path == p && uu == u) { self.selected = None; self.back = false; }
        }
        let w = self.w();
        w.set_list_title(ss(&title));
        w.set_list_count(ss(format!("  {}", items.len())));
        w.set_can_new(can_new);
        w.set_empty_text(ss(empty));
        self.items = items;
        let n = self.items.len();
        self.refresh_head(n);
        let (cards, rows) = self.build_tiles();
        self.tiles.set_vec(cards);
        self.rows.set_vec(rows);
        self.refresh_detail();
    }

    fn is_selected(&self, vi: usize, uuid: &str) -> bool { self.selected.as_ref().is_some_and(|(p, u)| &self.vaults[vi].v.path == p && u == uuid) }

    fn expiry_badge(&self, expiry: Option<&str>) -> (String, bool) {
        let Some(x) = expiry else { return (String::new(), false) };
        let d = today();
        use chrono::Datelike;
        let (expired, soon) = templates::expiry_state(x, (d.year(), d.month()));
        if expired { return (self.t("expired"), true); }
        if soon { return (self.tf("expiresInDays", &[("days", &days_left(x).unwrap_or(0).max(0).to_string())]), false); }
        (String::new(), false)
    }

    /// Nur Auswahl/Drehung in den vorhandenen Kacheln ändern (damit die Animation läuft).
    fn update_selection(&mut self) {
        let side = self.w().get_side();
        for i in 0..self.tiles.row_count() {
            let mut t = self.tiles.row_data(i).unwrap();
            let (vi, uuid) = parse_key(&t.key);
            let sel = side && self.is_selected(vi, &uuid);
            let show_back = sel && self.back;
            if show_back && t.back.size().width == 0 {
                let e = self.entry_at(vi, &uuid).unwrap().clone();
                t.back = self.card_image(vi, &e, true, false, self.tile_w);
            }
            if show_back && t.portrait != t.portrait_back && t.frames.row_count() == 0 && t.img.size().width > 0 {
                let long = (self.tile_w / 1.5858 * self.scale()).round() as u32;
                t.frames = model(card::flip_frames(&t.img, &t.back, long, 13));
            }
            if t.selected != sel || t.show_back != show_back { t.selected = sel; t.show_back = show_back; self.tiles.set_row_data(i, t); }
            else if show_back { self.tiles.set_row_data(i, t); }
        }
        for i in 0..self.rows.row_count() {
            let mut t = self.rows.row_data(i).unwrap();
            if t.folder { continue; }
            let (vi, uuid) = parse_key(&t.key);
            let sel = side && self.is_selected(vi, &uuid);
            if t.selected != sel { t.selected = sel; self.rows.set_row_data(i, t); }
        }
    }

    fn tile_clicked(&mut self, key: &str) {
        let (vi, uuid) = parse_key(key);
        if self.entry_at(vi, &uuid).is_none() { return; }
        let path = self.vaults[vi].v.path.clone();
        let same = self.selected.as_ref().is_some_and(|(p, u)| *p == path && *u == uuid);
        if !same { self.revealed.clear(); self.detail_back = false; }
        self.selected = Some((path, uuid));
        self.rebuild_nav();
        self.refresh_detail();
    }

    fn selected_entry(&self) -> Option<(usize, Entry)> {
        let (p, u) = self.selected.as_ref()?;
        let vi = self.vault_index(p)?;
        Some((vi, self.vaults[vi].entry(u)?.clone()))
    }

    /// Auswahllisten des Vielfliegerkontos: Programme (nach Name), Stufen des gewählten Programms.
    fn ff_options(&self, key: &str) -> Option<Vec<String>> {
        vielflieger::optionen(key, self.ed.as_ref().and_then(|ed| ed.work.get("Program")))
    }

    /// Logo-Datei unter einem der Namen (erste vorhandene).
    fn logo_file(&self, names: &[String]) -> Option<String> {
        let dir = self.logo_dir.as_ref()?;
        names.iter().find_map(|n| logolager::logo_datei(dir, n)).map(|p| p.to_string_lossy().replace('\\', "/"))
    }

    /// Daten für die Vielfliegerkarte (gemeinsam mit Android in vielflieger.rs).
    fn flyer_of(&self, e: &Entry) -> doks::Flyer {
        let get = |k: &str| e.get(k).map(String::from);
        let name = if e.title.trim().is_empty() { self.t("type_frequentFlyer") } else { e.title.clone() };
        vielflieger::karte(&get, &name, &|n: &[String]| self.logo_file(n))
    }

    /// Zeilen „Vorteile“ in der Detailansicht eines Vielfliegerkontos.
    fn ff_rows(&self, e: &Entry) -> Vec<(String, String)> {
        let get = |k: &str| e.get(k).map(String::from);
        vielflieger::vorteil_zeilen(&get, &|k: &str, a: &[(&str, &str)]| self.tf(k, a))
    }

    fn refresh_detail(&mut self) {
        let w = self.w();
        let Some((vi, roh)) = self.selected_entry() else { self.d_totp = None; w.set_has_detail(false); w.set_detail_page(false); return };
        // KeePass-Feldverweise und Platzhalter für Anzeige und Kopieren auflösen; gespeichert bleibt der Rohtext.
        let (e, verweise) = verweise::aufgeloest(&self.vaults[vi].live, &roh);
        let t = self.vaults[vi].type_of(&e.type_id);
        let fields = all_fields(&e, &t);
        let shows_network = fields.iter().any(|f| f.key == "Network");
        let _ = shows_network;
        let mut rows = vec![];
        let mut copy = vec![];
        let (mut on_card, mut on_card_copy) = (vec![], vec![]);
        let mut notes = String::new();
        for g in types::group_order(&fields) {
            let mut first = true;
            for f in fields.iter().filter(|f| f.group == g && !INTERNAL_KEYS.contains(&f.key.as_str()) && !totp::is_otp_key(&f.key)) {
                let Some(raw) = e.get(&f.key).filter(|v| !v.trim().is_empty()) else { continue };
                // Notizen stehen in einer eigenen Spalte neben den Details.
                if f.key == "Notes" { notes = raw.to_string(); continue; }
                // Was auf der Karte steht, zeigt die offene Karte; die Tabelle enthält nur die übrigen Daten.
                if t.show_as_card && f.copy_below() && !sonderkarte(&t.id) {
                    let label = self.field_label(f);
                    let cv = klickfeld::reiner_wert(&f.kind, &f.key, raw);
                    on_card.push(DField { header: ss(""), key: ss(&f.key), label: ss(&label), value: ss(""), secret: false, revealed: false, kind: ss(&f.kind), warn: ss(""), verweis: ss("") });
                    on_card_copy.push((label, cv));
                    continue;
                }
                let label = self.field_label(f);
                let secret = f.protected;
                let revealed = self.revealed.contains(&f.key);
                let display = if secret && !revealed { "••••••••".to_string() } else {
                    match f.kind.as_str() {
                        "pan" => card::format_pan(raw),
                        "iban" => card::group4(raw),
                        "select" | "select_free" => self.option_label(f, raw),
                        "boolean" => if raw == "true" { self.t("yes") } else { self.t("no") },
                        // Ältere Einträge: Datum einheitlich TT.MM.JJJJ zeigen (gespeichert bleibt, was da steht).
                        "date" => normalize_date(raw, &f.key).unwrap_or_else(|| raw.to_string()),
                        // Lange Maschinendaten (z. B. Inhalt des Flying-Blue-QR-Codes) einzeilig und gekürzt; kopiert wird alles.
                        _ if f.key == "Barcode Value" && raw.chars().count() > 60 => {
                            let k: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
                            if k.chars().count() > 60 { format!("{} …", k.chars().take(60).collect::<String>().trim_end()) } else { k }
                        }
                        _ => raw.to_string(),
                    }
                };
                let mut warn = if matches!(f.key.as_str(), "Expiry" | "Expiry Date" | "Valid Until") { self.entry_badge(vi, &e, &self.archive_set(vi)).0 } else { String::new() };
                // Reisepass: viele Staaten verlangen bei der Einreise noch 6 Monate Gültigkeit.
                if f.key == "Expiry Date" && (t.id == "passport" || e.get("Document Type") == Some("passport")) {
                    if let Some(d) = normalize_date(raw, "Expiry Date").and_then(|n| chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok()) {
                        let left = (d - today()).num_days();
                        if (0..183).contains(&left) { warn = if warn.is_empty() { self.t("passport6Months") } else { format!("{warn} · {}", self.t("passport6Months")) }; }
                    }
                }
                let mut dkind = match f.kind.as_str() { "link" => "url", "username" | "select_free" => "text", "bic" => "iban", k => k };
                // Verknüpftes Konto/Karte: als Chip, Klick springt zum Eintrag gleichen Titels
                let link = (f.key == "Linked Account").then(|| self.vaults[vi].live.iter()
                    .find(|x| !x.in_trash && x.uuid != e.uuid && x.title.trim().eq_ignore_ascii_case(raw.trim())).map(|x| x.uuid.clone())).flatten();
                if link.is_some() { dkind = "entry"; }
                // Textfeld mit Webadresse (z. B. „Banking-App“ mit Play-Store-Link): wie ein Link öffnen
                if dkind == "text" && !secret && { let r = raw.trim().to_ascii_lowercase(); (r.starts_with("https://") || r.starts_with("http://")) && !r.contains(' ') } { dkind = "url"; }
                // Adresse einer Android-App: öffnen kann sie nur das Handy
                if raw.trim().starts_with("androidapp://") { dkind = "text"; }
                let verweis = verweise.get(&f.key).map(|b| self.verweis_text(b)).unwrap_or_default();
                rows.push(DField { header: ss(if first { self.group_label(&g).to_uppercase() } else { String::new() }), key: ss(&f.key), label: ss(&label),
                    value: ss(display), secret, revealed, kind: ss(dkind), warn: ss(warn), verweis: ss(verweis) });
                let cv = if let Some(u) = link { format!("{ENTRY_LINK}{vi}::{u}") } else { klickfeld::reiner_wert(&f.kind, &f.key, raw) };
                copy.push((label, cv));
                first = false;
            }
        }
        // ESTA: was heute gilt und die Regeln dazu (Kuba, Aufenthalt, Einreisen, neuer Pass …)
        if esta::ist_esta(&e) {
            for (n, z) in esta::zeilen(&e, &self.vaults[vi].live, today(), &|k, a| self.tf(k, a)).into_iter().enumerate() {
                let header = if n == 0 { self.tf("estaHead", &[("date", esta::STAND)]).to_uppercase() } else { String::new() };
                rows.push(DField { header: ss(header), key: ss(format!("esta:{n}")), label: ss(&z.label), value: ss(&z.wert), secret: false, revealed: false,
                    kind: ss(if z.url { "url" } else { "text" }), warn: ss(&z.warn), verweis: ss("") });
                copy.push((z.label, z.wert));
            }
        }
        // Bankkarte ↔ Konto-Karte mit GiroCode (gleiche IBAN): Verknüpfung als Chip direkt hinter der IBAN.
        let links = self.giro_links(vi, &e, &t);
        if !links.is_empty() {
            let at = rows.iter().position(|r| r.key == "IBAN").map(|i| i + 1).unwrap_or(rows.len());
            for (k, (label, uuid, title)) in links.into_iter().enumerate() {
                let header = if k == 0 && rows.is_empty() { self.group_label("account_secrets").to_uppercase() } else { String::new() };
                rows.insert(at + k, DField { header: ss(header), key: ss(format!("giro:{uuid}")), label: ss(&label), value: ss(&title), secret: false, revealed: false,
                    kind: ss("entry"), warn: ss(""), verweis: ss("") });
                copy.insert(at + k, (label, format!("{ENTRY_LINK}{vi}::{uuid}")));
            }
        }
        // Zwei-Faktor-Code (statt der Felder mit dem Geheimnis): hinter dem Passwort, sonst am Ende.
        self.d_totp = totp::from_values(&e.values);
        if let Some(tp) = &self.d_totp {
            let label = self.t("field_totp");
            let at = ["Password", "UserName"].iter().find_map(|k| rows.iter().position(|r| r.key == *k)).map(|i| i + 1);
            let header = if at.is_none() { self.t("totpHead").to_uppercase() } else { String::new() };
            let at = at.unwrap_or(rows.len());
            rows.insert(at, DField { header: ss(header), key: ss(totp::KEY_OTP), label: ss(&label), value: ss(totp::group(&tp.code())), secret: false, revealed: false,
                kind: ss("totp"), warn: ss(""), verweis: ss("") });
            copy.insert(at, (label, totp::CODE_FIELD.to_string()));
        }
        self.totp_uhr();
        // Passkey aus KeePassXC: lesbare Angabe; der private Schlüssel wird nie gezeigt oder kopiert.
        if let Some((rp, user)) = verweise::passkey(&e) {
            let label = self.t("passkey");
            let value = self.passkey_text(&rp, &user);
            rows.push(DField { header: ss(self.t("passkey").to_uppercase()), key: ss("Passkey"), label: ss(&label),
                value: ss(&value), secret: false, revealed: false, kind: ss("boolean"), warn: ss(""), verweis: ss("") });
            copy.push((label, value));
        }
        // Ausweise und Pässe: MRZ aus den Feldern berechnet, mit Prüfung der Prüfziffern.
        let mrz = self.mrz_of(&e, &t);
        if !mrz.is_empty() {
            let refs: Vec<&str> = mrz.iter().map(String::as_str).collect();
            let checks = doks::mrz::verify(&refs).map(|c| (c.iter().filter(|x| **x).count(), c.len()));
            let label = self.t("mrzLive");
            let value = mrz.join("\n");
            let warn = match checks { Some((ok, n)) if ok == n => String::new(), Some(_) => self.t("mrzChecksBad"), None => String::new() };
            rows.push(DField { header: ss(self.t("mrzHead")), key: ss("MRZ"), label: ss(&label), value: ss(&value), secret: false, revealed: false, kind: ss("mrz"), warn: ss(warn), verweis: ss("") });
            copy.push((label, value));
            if let Some((ok, n)) = checks.filter(|(ok, n)| ok == n) {
                let _ = ok;
                let l = self.t("mrzCheckDigits");
                let v = self.tf("mrzChecksOk", &[("n", &n.to_string())]);
                rows.push(DField { header: ss(""), key: ss("MRZ Check"), label: ss(&l), value: ss(&v), secret: false, revealed: false, kind: ss("boolean"), warn: ss(""), verweis: ss("") });
                copy.push((l, v));
            }
        }
        // Vielfliegerkonto: Vorteile der Stufe, bei Partnern, Allianz, nächste Stufe (aus den eingebauten Programmdaten).
        if t.id == "frequent_flyer" {
            // Jede Listenzeile (Vorteil) als eigene Detailzeile: mehrzeilige Werte würden sonst unten abgeschnitten.
            let mut n = 0;
            for (label, value) in self.ff_rows(&e) {
                // Lange Fließtexte (Gültigkeit, Verfall, Fluggesellschaften) vorher umbrechen: umbrochener Text lässt die Zeile nicht wachsen.
                let zeilen: Vec<String> = value.split('\n').filter(|z| !z.trim().is_empty()).flat_map(|z| umbrechen(z, 88)).collect();
                for (j, zeile) in zeilen.iter().map(String::as_str).enumerate() {
                    let header = if n == 0 { self.t("ffBenefitsHead").to_uppercase() } else { String::new() };
                    let l = if j == 0 { label.clone() } else { String::new() };
                    rows.push(DField { header: ss(header), key: ss(format!("ff:{n}")), label: ss(&l), value: ss(zeile), secret: false, revealed: false, kind: ss("text"), warn: ss(""), verweis: ss("") });
                    copy.push((label.clone(), zeile.trim_start_matches("• ").to_string()));
                    n += 1;
                }
            }
        }
        // Kopierknöpfe unter der Karte zuerst, dann die Tabelle (Indizes laufen über beide), zuletzt die Notizen.
        let n_card = on_card.len() as i32;
        copy.push((self.t("field_notes"), notes.clone()));
        on_card_copy.extend(copy);
        self.detail_copy = on_card_copy;
        w.set_d_card_fields(model(on_card));
        w.set_d_card_field_count(n_card);
        let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
        w.set_d_title(ss(title));
        w.set_d_subtitle(ss(format!("{} · {}", self.type_name(&t), self.vaults[vi].v.name())));
        w.set_d_notes(ss(&notes));
        w.set_d_notes_verweis(ss(verweise.get("Notes").map(|b| self.verweis_text(b)).unwrap_or_default()));
        w.set_d_has_mrz(!mrz.is_empty());
        w.set_d_type_name(ss(self.type_name(&t)));
        let folder_path = if e.folder.is_empty() { String::new() } else { self.folder_path_pub(vi, &e.folder).replace(" / ", " › ") };
        w.set_d_folder_name(ss(&folder_path));
        // Rückweg „← Ordner“ bzw. „← Kategorie“
        let back = match &self.target {
            _ if sicherheit_ui::aus_uebersicht() => self.t("siTitle"),
            Target::Section(_, sid) if sid.starts_with(baum_ui::FOLDER_SEC) || !self.query.trim().is_empty() => {
                if !self.query.trim().is_empty() { self.t("searchResults") }
                else if e.folder.is_empty() { self.t("folderTop") }
                else { self.vaults[vi].v.folders().into_iter().find(|f| f.uuid == e.folder).map(|f| f.name).unwrap_or_default() }
            }
            Target::Section(_, sid) => self.categories(vi).into_iter().find(|c| c.id == *sid).map(|c| self.cat_name(&c)).unwrap_or_default(),
            _ => String::new(),
        };
        w.set_d_back_label(ss(back));
        let (banner, banner_err) = self.expiry_banner(vi, &e);
        w.set_d_banner(ss(banner));
        w.set_d_banner_error(banner_err);
        w.set_d_is_passport(t.id == "passport" || e.get("Document Type") == Some("passport"));
        // Hotel-WLAN nach der Abreise: Verschieben ins Archiv vorschlagen.
        w.set_d_banner_action(ss(if t.id == "wifi" && banner_err { self.t("moveToArchive") } else { String::new() }));
        w.set_d_modified(ss(self.tf("modifiedOn", &[("date", &self.fmt_date(e.modified))])));
        w.set_d_favorite(e.favorite);
        w.set_d_can_autotype(autotype_geht() && e.get("Password").is_some());
        w.set_d_has_qr(self.qr_of(&e, &t).is_some());
        w.set_d_is_code(self.code_zeigbar(&e, &t).is_some());
        w.set_d_has_app(t.id == "payment_service" && self.app_url(&e).is_some());
        w.set_d_back_hint(ss(if self.st.discreet_secs == 0 || self.st.discreet_secs == NEVER { self.t("backHintEscOnly") }
            else { self.tf("backHint", &[("time", &self.duration_label(self.st.discreet_secs))]) }));
        w.set_d_is_wifi(t.id == "wifi");
        // „GiroCode-Karte erstellen“ nur, solange es keine verknüpfte Konto-Karte gibt (sonst steht der Chip da).
        w.set_d_can_giro(t.is_payment_card && self.giro_links(vi, &e, &t).is_empty()
            && qr_ui::girocode("x", e.get("IBAN").unwrap_or(""), "").is_some());
        w.set_d_fields(model(rows));
        w.set_d_neuigkeit(!self.abweichungen(&e, &t).is_empty());
        w.set_d_attachments(smodel(e.attachments.clone()));
        w.set_d_show_card(t.show_as_card);
        if t.show_as_card {
            let d = self.design_for(&e, &t);
            w.set_d_portrait(hochkant_bild(&e, &t, &d, false));
            w.set_d_portrait_back(hochkant_bild(&e, &t, &d, true));
            // Beide Seiten bereitstellen; die Oberfläche dreht animiert zwischen ihnen.
            let front = self.card_image(vi, &e, false, true, CARD_DETAIL_W);
            let back = self.card_image(vi, &e, true, true, CARD_DETAIL_W);
            let mixed = !sonderkarte(&t.id) && d.orientation != d.side_orientation(true);
            let frames = if mixed { card::flip_frames(&front, &back, (CARD_DETAIL_W / 1.5858 * self.scale()).round() as u32, 19) } else { vec![] };
            w.set_d_frames(model(frames));
            w.set_d_card(front);
            w.set_d_card_back(back);
            w.set_d_back(self.detail_back);
        }
        // Reisepass: Visa als Tabelle; Ausweise, Pässe, Visa: gespeichertes Foto der Datenseite
        self.d_visa_und_foto(vi, &e, &t);
        w.set_has_detail(true);
    }

    fn d_flip(&mut self) { self.detail_back = !self.detail_back; self.refresh_detail(); }

    /// Hinweis zu einem aufgelösten Feldverweis (Tooltip am Verknüpfungssymbol).
    fn verweis_text(&self, b: &verweise::Bericht) -> String { b.text(&|k| self.t(k), &|k, a| self.tf(k, a)) }

    /// „Passkey für example.com, Benutzer erika“
    fn passkey_text(&self, rp: &str, user: &str) -> String {
        let rp = if rp.is_empty() { self.t("passkeyUnknownSite") } else { rp.to_string() };
        if user.is_empty() { self.tf("passkeyFor", &[("site", &rp)]) } else { self.tf("passkeyForUser", &[("site", &rp), ("user", user)]) }
    }

    /// Überschrift einer Feldgruppe: eingebaute übersetzt, eigene wie eingegeben.
    fn group_label(&self, g: &str) -> String { self.t_or(&format!("group_{g}"), g) }

    /// MRZ eines Ausweises/Passes aus seinen Feldern (leer bei anderen Typen und beim Führerschein).
    fn mrz_of(&self, e: &Entry, t: &CardType) -> Vec<String> {
        let Some(kind) = doks::doc_kind(&t.id, e.get("Document Type")) else { return vec![] };
        let get = |k: &str| e.get(k).map(String::from);
        let lines = doks::mrz_lines(kind, &doks::Values { get: &get });
        // nur zeigen, wenn genug eingetragen ist (Nummer und Name)
        if e.get("Document Number").is_none() { return vec![]; }
        lines
    }

    fn d_mrz_copy(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let t = self.vaults[vi].type_of(&e.type_id);
        let m = self.mrz_of(&e, &t);
        if !m.is_empty() { self.copy_value("MRZ", m.join("\n")); }
    }

    /// Ablaufbanner der großen Ansicht: gelb „Läuft in 7 Wochen ab“, rot „Abgelaufen seit 31.10.2026“.
    fn expiry_banner(&self, vi: usize, e: &Entry) -> (String, bool) {
        let arch = self.archive_set(vi);
        let Some((expired, days)) = self.expiry_status(vi, e, &arch) else { return (String::new(), false) };
        let date = (today() + chrono::Duration::days(days)).format("%d.%m.%Y").to_string();
        let mut text = if e.type_id == "subscription" {
            if expired { self.tf("noticeMissedSince", &[("date", &date)]) } else { self.tf("noticeUntil", &[("date", &date), ("days", &days.to_string())]) }
        } else if expired { self.tf("expiredSince", &[("date", &date)]) }
        else if days > 60 { self.tf("expiresInMonths", &[("months", &(days / 30).to_string())]) }
        else if days >= 14 { self.tf("expiresInWeeks", &[("weeks", &(days / 7).to_string())]) }
        else { self.tf("expiresInDays", &[("days", &days.max(0).to_string())]) };
        let t = self.vaults[vi].type_of(&e.type_id);
        if !expired && (t.id == "passport" || e.get("Document Type") == Some("passport")) && days < 183 {
            text = format!("{text} · {}", self.t("passport6Months"));
        }
        (text, expired)
    }

    /// Webadresse zum Öffnen eines Bezahldienstes: eigene Webadresse, sonst die des Anbieters.
    fn app_url(&self, e: &Entry) -> Option<String> {
        e.get("URL").filter(|u| !u.trim().is_empty()).map(String::from)
            .or_else(|| share::provider_web(e.get("Provider").unwrap_or("")).map(String::from))
    }

    fn d_act(&mut self, what: &str) {
        if self.d_visa_act(what) { return; }
        let Some((vi, e)) = self.selected_entry() else { return };
        if let Some(n) = what.strip_prefix("link:") {
            let v = n.parse::<usize>().ok().and_then(|i| self.detail_copy.get(i).map(|x| x.1.clone()));
            if !v.is_some_and(|v| share::open_external(&v)) { self.snack(self.t("openFailed"), None); }
            return;
        }
        match what {
            "app" => {
                if !self.app_url(&e).is_some_and(|u| share::open_external(&u)) { self.snack(self.t("openFailed"), None); }
            }
            "share" => {
                let e = verweise::aufgeloest(&self.vaults[vi].live, &e).0;
                let t = self.vaults[vi].type_of(&e.type_id);
                let lab = |k: &str| t.field(k).map(|f| self.field_label(f)).unwrap_or_else(|| k.to_string());
                let mut text = format!("{}{}{}", lab("SSID"), self.t("colon"), e.get("SSID").unwrap_or(""));
                if let Some(p) = e.get("Password").filter(|p| !p.is_empty()) { text.push_str(&format!("\n{}{}{p}", lab("Password"), self.t("colon"))); }
                if let Some((_, q)) = self.qr_of(&e, &t) { text.push_str(&format!("\n\n{q}")); }
                let title = if e.title.trim().is_empty() { self.type_name(&t) } else { e.title.clone() };
                if let Err(err) = share::text(&title, &text) { self.snack(self.tf("shareFailed", &[("error", &err)]), None); }
            }
            "visa" => {
                let mut work = self.vaults[vi].v.new_entry("visa");
                if let Some(v) = e.get("Document Number").filter(|v| !v.trim().is_empty()) { work.set("Passport Number", v); }
                work.folder = e.folder.clone();
                self.open_editor(vi, work, true);
            }
            "banner" => {
                let Some(target) = self.archive_target(vi) else { return };
                self.move_entry_pub(vi, &e, &target);
                let name = self.t("archive");
                self.snack(self.tf("movedTo", &[("title", &e.title), ("folder", &name)]), None);
            }
            _ => {}
        }
    }

    fn d_open_type(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let p = self.vaults[vi].v.path.clone();
        let _ = p;
        self.go(Target::Types);
        self.type_open(&e.type_id, false);
    }

    fn d_open_folder(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let p = self.vaults[vi].v.path.clone();
        self.go(Target::Section(p, format!("{}{}", baum_ui::FOLDER_SEC, e.folder)));
    }

    fn mask_toggle(&mut self) {
        self.st.mask_zero = !self.st.mask_zero;
        self.st.save();
        self.cache.clear();
        self.refresh_entries();
        self.rebuild_nav();
    }

    /// Kachel auf einen Ordner der Seitenleiste gezogen.
    fn drop_on_nav(&mut self, key: &str, i: usize) {
        let Some(NavAct::Folder(fvi, fu)) = self.nav_acts.get(i).cloned() else { return };
        let (vi, uuid) = parse_key(key);
        if vi != fvi { return; }
        let Some(e) = self.entry_at(vi, &uuid).cloned() else { return };
        if e.folder != fu { self.move_entry_pub(vi, &e, &fu); }
    }

    /// Klick auf die offene Karte (fx, fy = Anteil von Breite/Höhe der gezeigten Seite): Steht dort ein Datenfeld, wird es
    /// kopiert; auf freier Fläche dreht sich die Karte. Gilt für alle Kartenarten, auch in der Vergrößerung.
    fn d_card_tap(&mut self, fx: f32, fy: f32) {
        match self.feld_bei(fx as f64, fy as f64) {
            Some(f) => self.copy_value(&f.label, f.wert),
            None => self.d_flip(),
        }
    }

    fn feld_bei(&self, fx: f64, fy: f64) -> Option<klickfeld::Feld> {
        if !(0.0..=1.0).contains(&fx) || !(0.0..=1.0).contains(&fy) { return None; }
        let (svg, felder, gekennzeichnet) = self.offene_seite()?;
        klickfeld::finden(card::texte_bei(&svg, fx, fy), &felder, gekennzeichnet).cloned()
    }

    /// Gezeigte Seite der offenen Karte: Bild, kopierbare Felder und ob das Bild seine Felder kennzeichnet (Bankkarten).
    fn offene_seite(&self) -> Option<(String, Vec<klickfeld::Feld>, bool)> {
        let (vi, roh) = self.selected_entry()?;
        let (e, _) = verweise::aufgeloest(&self.vaults[vi].live, &roh);
        let t = self.vaults[vi].type_of(&e.type_id);
        let back = self.detail_back;
        let svg = match self.special_svg(vi, &e, &t, back, false, &[]) {
            Some((svg, _)) => svg,
            None => {
                let d = self.design_for(&e, &t);
                let face = Self::face_of(&e, &t, false);
                let logos = self.logos_for(&d, face.network.as_deref());
                card::design_to_svg(&d, &face, back, self.style(), &logos, None)
            }
        };
        let mut felder: Vec<klickfeld::Feld> = all_fields(&e, &t).iter()
            .filter(|f| klickfeld::anklickbar(&f.kind, &f.key) && !INTERNAL_KEYS.contains(&f.key.as_str()) && !totp::is_otp_key(&f.key))
            .filter_map(|f| Some(klickfeld::Feld { key: f.key.clone(), label: self.field_label(f), wert: klickfeld::reiner_wert(&f.kind, &f.key, e.get(&f.key)?), geheim: f.protected }))
            .collect();
        let mrz = self.mrz_of(&e, &t);
        if !mrz.is_empty() { felder.push(klickfeld::Feld { key: "MRZ".into(), label: "MRZ".into(), wert: mrz.join("\n"), geheim: false }); }
        Some((svg, felder, !sonderkarte(&t.id)))
    }

    /// Offene Karte verdecken (Esc, Klick daneben).
    fn d_close(&mut self) {
        if self.selected.is_none() { return; }
        self.selected = None;
        self.detail_back = false;
        self.revealed.clear();
        self.w().set_zoom_open(false);
        self.rebuild_nav();
        self.refresh_detail();
        // Aus der Sicherheitsübersicht geöffnet: dorthin zurück
        if sicherheit_ui::aus_uebersicht() { self.go(Target::Sicherheit); }
    }

    fn d_reveal(&mut self, i: usize) {
        let Some(f) = self.w().get_d_fields().row_data(i) else { return };
        let k = f.key.to_string();
        if !self.revealed.remove(&k) { self.revealed.insert(k); }
        self.refresh_detail();
    }

    fn copy_value(&mut self, label: &str, value: String) {
        let secs = self.st.clipboard_secs;
        // Zusätzlich „bis zum ersten Einfügen“: verzögerte Bereitstellung.
        #[cfg(any(windows, target_os = "linux"))]
        let once = self.st.clipboard_once && clip::copy_once(&value);
        #[cfg(not(any(windows, target_os = "linux")))]
        let once = false;
        let ok = if once { Ok(()) } else { clip_setzen(&value) };
        match ok {
            Ok(()) => {
                // Länger als 30 s: fester Hinweis unten mit „Vergessen“, bis gelöscht wird.
                let w = self.w();
                w.set_clip_note(ss(if secs > 30 { self.tf("clipNote", &[("label", label)]) } else { String::new() }));
                self.clip_value = Some(value.clone());
                self.clip_once = once;
                let dur = self.duration_label(secs);
                let msg = match (once, secs == NEVER) {
                    (true, true) => self.tf("copiedOnceForget", &[("label", label)]),
                    (true, false) => self.tf("copiedOnce", &[("label", label), ("duration", &dur)]),
                    (false, true) => self.tf("copiedUntilForget", &[("label", label)]),
                    (false, false) => self.tf("copiedFor", &[("label", label), ("duration", &dur)]),
                };
                if secs == NEVER {
                    self.clip_timer.stop();
                } else {
                    let ww = w.as_weak();
                    self.clip_timer.start(TimerMode::SingleShot, Duration::from_secs(secs), move || {
                        if once { forget_once(); } else { clear_clip_if(&value); }
                        if let Some(w) = ww.upgrade() { w.set_clip_note(ss("")); }
                    });
                }
                self.snack(msg, None);
            }
            Err(e) => self.snack(e.to_string(), None),
        }
    }

    /// „Vergessen“: eigene Kopie sofort aus der Zwischenablage nehmen.
    fn clip_forget(&mut self) {
        self.clip_timer.stop();
        if self.clip_once { forget_once(); }
        if let Some(v) = self.clip_value.take() { clear_clip_if(&v); }
        self.w().set_clip_note(ss(""));
    }

    fn d_copy(&mut self, i: usize) {
        let Some((label, v)) = self.detail_copy.get(i).cloned() else { return };
        // Verknüpfter Eintrag (Chip): dorthin springen statt kopieren
        if let Some(key) = v.strip_prefix(ENTRY_LINK) { let (vi, u) = parse_key(key); self.show_entry(vi, &u); return; }
        // Zwei-Faktor-Code: der gerade gültige, nicht der beim Öffnen gezeigte
        if v == totp::CODE_FIELD { let Some(c) = self.d_totp.as_ref().map(totp::Totp::code) else { return }; self.copy_value(&label, c); return; }
        self.copy_value(&label, v);
    }

    fn d_attachment(&mut self, i: usize) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let Some(name) = e.attachments.get(i).cloned() else { return };
        let Some(bytes) = self.vaults[vi].v.attachment(&e.uuid, &name) else { return };
        if let Some(p) = rfd::FileDialog::new().set_file_name(&name).save_file() {
            if let Err(err) = std::fs::write(&p, bytes) { self.snack(self.tf("saveFailed", &[("error", &err.to_string())]), None); }
        }
    }

    fn after_change(&mut self, vi: usize, r: Result<(), VaultError>) -> bool {
        if let Some(o) = self.vaults.get_mut(vi) { o.refresh(); }
        // Ruhende Tresore (Anfrage aus dem Browser) kommen nie in die Anzeige.
        if !self.ruht(vi) {
            let hinten = self.ruhe_ab.map(|n| self.vaults.split_off(n));
            self.rebuild_nav();
            self.refresh_content();
            self.vaults.extend(hinten.into_iter().flatten());
        }
        self.nach_speichern(vi);
        if let Err(e) = &r { self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None); }
        r.is_ok()
    }

    /// Was beim Speichern nebenbei geschah: fremde Änderungen übernommen, Sicherung misslungen (einmal je Sitzung).
    fn nach_speichern(&mut self, vi: usize) {
        let Some(o) = self.vaults.get_mut(vi) else { return };
        let (fremd, sicherung) = (std::mem::take(&mut o.v.zusammengefuehrt), o.v.backup_issue.take());
        if let Some(i) = sicherung.filter(|_| !self.sicherung_gemeldet) { self.sicherung_gemeldet = true; self.snack(i, None); }
        if fremd { self.snack(self.t("vaultMergedOutside"), None); }
    }

    /// Im Editor, Design- oder Typ-Editor steht etwas, das noch nicht gespeichert ist.
    fn ungespeichert(&self) -> bool {
        self.de.is_some() || self.te.is_some() || self.ed.as_ref().is_some_and(|e| e.dirty || self.w().get_ed_entry_title() != e.title.as_str())
    }

    /// Noch nicht Geschriebenes vor dem Sperren oder Beenden sichern. Geht es nicht, kommt der Stand in die Sicherungen.
    fn rest_speichern(&mut self) -> Option<String> {
        self.vaults.iter_mut().chain(self.ruhend.iter_mut().filter_map(|r| r.offen.as_mut())).filter_map(|o| o.v.sichern_oder_retten()).last()
    }

    /// Schließen des Fensters: erlaubt, wenn nichts verloren geht.
    fn darf_schliessen(&mut self) -> bool {
        if self.ungespeichert() { self.ask(self.t("discardChangesTitle"), self.t("discardChangesText"), self.t("quitAnyway"), true, ConfirmAct::Beenden); return false; }
        if let Some(m) = self.rest_speichern() { self.ask(self.t("unsavedTitle"), m, self.t("quitAnyway"), true, ConfirmAct::Beenden); return false; }
        true
    }

    /// Beenden, sobald die Sicherung am zweiten Ort (oft Netzlaufwerk) geschrieben ist, höchstens 60 s warten.
    fn beenden(&mut self) {
        if vault::second_pending() > 0 { self.snack(self.t("backupSecondWaiting"), None); }
        let t0 = Instant::now();
        std::thread::spawn(move || {
            while vault::second_pending() > 0 && t0.elapsed() < Duration::from_secs(60) { std::thread::sleep(Duration::from_millis(200)); }
            instanz::ende();
            let _ = slint::invoke_from_event_loop(|| { let _ = slint::quit_event_loop(); });
        });
    }

    /// Vor dem Sperren: Ungespeichertes aus dem Editor verschlüsselt ablegen (nur mit dem Tresor lesbar, höchstens 24 Stunden).
    fn entwurf_sichern(&mut self) -> Option<String> {
        let titel = self.w().get_ed_entry_title().to_string();
        if !self.ungespeichert() { return None; }
        let ed = self.ed.as_ref()?;
        let mut work = ed.work.clone();
        if let Some(de) = &self.de { work.design = Some(de.design.clone()); }
        if !ed.custom.is_empty() { work.set(EXTRA_FIELDS_KEY, &serde_json::Value::Array(ed.custom.iter().map(FieldDef::to_json).collect()).to_string()); }
        let e = zwischenstand::Entwurf { neu: ed.is_new, eintrag: zwischenstand::eintrag_json(&work), basis: zwischenstand::eintrag_json(&ed.basis), titel,
                                         bank: ed.bank.clone(), bank_gewaehlt: ed.bank_manual, anhaenge: ed.pending.clone(), entfernt: ed.removed.clone() };
        let (vi, alt) = (ed.vi, ed.entwurf.clone());
        match zwischenstand::ablegen(&settings::config_dir(), &mut self.vaults[vi].v, &e, now_ms()) {
            Ok(p) => { if let Some(a) = alt.filter(|a| *a != p) { let _ = std::fs::remove_file(a); } None }
            Err(e) => Some(format!("{} ({e})", self.t("andDraftFailed"))),
        }
    }

    fn entwurf_anbieten(&mut self, vi: usize) {
        if self.confirm.is_some() || self.w().get_pw_mode() != "" { return; }
        let dir = settings::config_dir();
        zwischenstand::aufraeumen(&dir, now_ms());
        let Some((p, e)) = zwischenstand::liste(&dir, &self.vaults[vi].v, now_ms()).into_iter().next() else { self.te_fortsetzen(vi); return };
        let titel = if e.titel.trim().is_empty() { self.t("untitled") } else { e.titel };
        self.ask(self.t("andDraftTitle"), self.tf("andDraftText", &[("title", &titel)]), self.t("andDraftContinue"), false, ConfirmAct::Entwurf(vi, p));
    }

    fn entwurf_fortsetzen(&mut self, vi: usize, p: PathBuf) {
        let Some(o) = self.vaults.get_mut(vi) else { return };
        let Some((_, e)) = zwischenstand::liste(&settings::config_dir(), &o.v, now_ms()).into_iter().find(|(q, _)| *q == p) else { self.snack(self.t("andDraftGone"), None); return };
        // Wurde der Eintrag inzwischen gelöscht, entsteht er neu.
        let da = o.live.iter().find(|x| !e.neu && Some(x.uuid.as_str()) == e.eintrag["uuid"].as_str()).cloned();
        let neu = da.is_none();
        let jetzt = da.unwrap_or_else(|| o.v.new_entry(e.eintrag["typ"].as_str().unwrap_or("login")));
        let (basis, mut work) = (if neu { jetzt.clone() } else { e.basis(&jetzt) }, jetzt);
        zwischenstand::eintrag_setzen(&mut work, &e.eintrag);
        self.open_editor(vi, work, neu);
        self.w().set_ed_entry_title(ss(&e.titel));
        if let Some(ed) = self.ed.as_mut() {
            (ed.basis, ed.bank, ed.bank_manual, ed.pending, ed.removed, ed.dirty, ed.entwurf) = (basis, e.bank, e.bank_gewaehlt, e.anhaenge, e.entfernt, true, Some(p));
        }
        let anhaenge = self.ed_anhaenge();
        self.w().set_ed_attachments(smodel(anhaenge));
        self.te_fortsetzen(vi);
    }

    /// Beim Sperren offener Typ-Editor: mit allen Eingaben wieder öffnen.
    fn te_fortsetzen(&mut self, vi: usize) {
        let Some((p, mut te)) = self.te_merk.take() else { return };
        if self.vaults.get(vi).is_none_or(|o| o.v.path != p) { self.te_merk = Some((p, te)); return; }
        te.vi = vi;
        te.from_ed &= self.ed.is_some();
        let titel = self.t(if te.id.is_some() { "editType" } else { "newType" });
        self.te = Some(te);
        self.te_open_dialog(titel);
        self.w().set_te_template_index(0);
    }

    /// Ein zweiter Start hat hierher verwiesen.
    fn gerufen(&mut self, datei: Option<PathBuf>) {
        self.nach_vorn();
        let Some(p) = datei.filter(|p| p.is_file()) else { return };
        self.tresor_zeigen(p);
    }

    /// Diesen Tresor anzeigen, auch wenn schon ein anderer offen ist: offen = seine Liste, sonst seine Entsperrseite.
    fn tresor_zeigen(&mut self, p: PathBuf) {
        if self.ungespeichert() { self.snack(self.t("openAfterSaving"), None); return; }
        self.close_editor();
        let w = self.w();
        if !self.vaults.is_empty() && self.vault_index(&p).is_none() { w.set_page(ss("start")); w.set_start_as_route(true); }
        self.show_unlock(p);
    }

    fn nach_vorn(&mut self) { self.nur_frage = false; self.fenster_zeigen(); }

    fn d_favorite(&mut self) {
        let Some((vi, mut e)) = self.selected_entry() else { return };
        e.favorite = !e.favorite;
        let r = self.vaults[vi].v.upsert(&e);
        self.after_change(vi, r);
    }

    fn d_trash(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let r = self.vaults[vi].v.move_to_trash(&e.uuid);
        let ok = r.is_ok();
        self.selected = None;
        self.w().set_detail_page(false);
        self.after_change(vi, r);
        if ok {
            let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
            self.snack(self.tf("movedToTrash", &[("title", &title)]), Some(SnackAct::Undo(self.vaults[vi].v.path.clone(), e.uuid)));
        }
    }

    fn snack_act(&mut self) {
        match self.snack_act.take() {
            Some(SnackAct::Undo(p, uuid)) => if let Some(vi) = self.vault_index(&p) {
                let r = self.vaults[vi].v.restore(&uuid);
                self.after_change(vi, r);
            },
            Some(SnackAct::Expiring(p)) => self.go(Target::Section(p, EXPIRING.into())),
            Some(SnackAct::TrashFile(ps)) => {
                let ok = ps.iter().filter(|p| p.exists()).fold(true, |ok, p| import_ui::in_papierkorb(p) && ok);
                self.w().set_snack(ss(""));
                self.snack(self.t(if ok { "screenshotTrashed" } else { "screenshotTrashFailed" }), None);
                return;
            }
            None => {}
        }
        self.w().set_snack(ss(""));
    }

    // ---- Papierkorb ----------------------------------------------------------------------

    fn trash_vault(&self) -> Option<usize> { if let Target::Trash(p) = &self.target { self.vault_index(p) } else { None } }

    fn trash_sorted(&self, vi: usize) -> Vec<Entry> {
        let mut v = self.vaults[vi].trash.clone();
        v.sort_by(|a, b| b.modified.cmp(&a.modified));
        v
    }

    fn refresh_trash(&mut self) {
        let Some(vi) = self.trash_vault() else { return };
        let items: Vec<Tile> = self.trash_sorted(vi).iter().map(|e| {
            let t = self.vaults[vi].type_of(&e.type_id);
            let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
            Tile { key: ss(&e.uuid), title: ss(title), sub: ss(format!("{} · {}", self.type_name(&t), self.tf("modifiedOn", &[("date", &self.fmt_date(e.modified))]))),
                   img: Image::default(), back: Image::default(), show_back: false, portrait: false, portrait_back: false, frames: model(vec![]), icon: ss(type_icon(&t.icon)), favorite: false,
                   warn: ss(""), warn_error: false, selected: false, logo: Image::default() , depth: 0, folder: false, expanded: false, count: ss("") }
        }).collect();
        self.w().set_trash_items(model(items));
    }

    fn restore(&mut self, i: usize) {
        let Some(vi) = self.trash_vault() else { return };
        let Some(e) = self.trash_sorted(vi).get(i).cloned() else { return };
        let r = self.vaults[vi].v.restore(&e.uuid);
        let ok = r.is_ok();
        self.after_change(vi, r);
        if ok { let title = if e.title.is_empty() { self.t("untitled") } else { e.title }; self.snack(self.tf("restored", &[("title", &title)]), None); }
    }

    fn delete_forever(&mut self, i: usize) {
        let Some(vi) = self.trash_vault() else { return };
        let Some(e) = self.trash_sorted(vi).get(i).cloned() else { return };
        let title = if e.title.is_empty() { self.t("untitled") } else { e.title };
        self.ask(self.t("deletePermanently"), self.tf("deletePermanentlyConfirm", &[("title", &title)]), self.t("deletePermanently"), true, ConfirmAct::DeleteForever(vi, e.uuid));
    }

    // ---- Schlüsseldatei ------------------------------------------------------------------------

    /// Inhalt der gemerkten Schlüsseldatei zum Tresor (None = keine gesetzt).
    fn keyfile_for(&self, vault: &Path) -> Option<Result<Vec<u8>, String>> {
        let kp = self.st.keyfiles.get(&vault.to_string_lossy().to_string())?;
        Some(std::fs::read(kp).map_err(|e| self.tf("keyfileMissing", &[("path", kp), ("error", &e.to_string())])))
    }

    fn show_keyfile(&self, vault: &Path) {
        let name = self.st.keyfiles.get(&vault.to_string_lossy().to_string())
            .map(|k| Path::new(k).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).unwrap_or_default();
        self.w().set_unlock_keyfile(ss(name));
    }

    /// Entsperrbildschirm: Schlüsseldatei wählen (oder mit Abbrechen entfernen).
    fn unlock_choose_keyfile(&mut self) {
        let Some(p) = self.unlock_path.clone() else { return };
        let key = p.to_string_lossy().to_string();
        match rfd::FileDialog::new().set_title(self.t("keyfileChoose")).pick_file() {
            Some(k) => { self.st.keyfiles.insert(key, k.to_string_lossy().to_string()); }
            None => { self.st.keyfiles.remove(&key); }
        }
        self.st.save();
        self.show_keyfile(&p);
    }

    /// Einstellungen: Schlüsseldatei anlegen, vorhandene verwenden oder entfernen.
    fn st_keyfile(&mut self, vi: usize) {
        let Some(o) = self.vaults.get(vi) else { return };
        let mut acts = vec!["new", "use"];
        if o.v.has_keyfile() { acts.push("remove"); }
        let names: Vec<String> = acts.iter().map(|a| self.t(&format!("keyfileAct_{a}"))).collect();
        let w = self.w();
        w.set_pick_title(ss(self.t("keyfile")));
        w.set_pick_items(smodel(names));
        w.set_pick_selected(-1);
        w.set_pick_open(true);
        self.list = Some(ListAct::Keyfile(vi, acts.iter().map(|s| s.to_string()).collect()));
    }

    fn keyfile_chosen(&mut self, vi: usize, acts: Vec<String>, i: usize) {
        let Some(act) = acts.get(i).cloned() else { return };
        let Some(o) = self.vaults.get(vi) else { return };
        let vpath = o.v.path.clone();
        let vname = o.v.name();
        let (bytes, path) = match act.as_str() {
            "new" => {
                let Some(k) = rfd::FileDialog::new().set_title(self.t("keyfileSave")).set_file_name(format!("{vname}.keyx")).add_filter("KeePass-Schlüsseldatei", &["keyx"]).save_file() else { return };
                if k.parent() == vpath.parent() { self.snack(self.t("keyfileSameFolder"), None); }
                let b = match keyfile::new_keyfile() { Ok(b) => b, Err(e) => { self.snack(self.tf("saveFailed", &[("error", &e)]), None); return; } };
                if let Err(e) = std::fs::write(&k, &b) { self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None); return; }
                (Some(b), Some(k))
            }
            "use" => {
                let Some(k) = rfd::FileDialog::new().set_title(self.t("keyfileChoose")).pick_file() else { return };
                match std::fs::read(&k) { Ok(b) => (Some(b), Some(k)), Err(e) => { self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None); return; } }
            }
            _ => (None, None),
        };
        let r = self.vaults[vi].v.set_keyfile(bytes);
        let ok = r.is_ok();
        let key = vpath.to_string_lossy().to_string();
        if ok {
            match &path { Some(k) => { self.st.keyfiles.insert(key, k.to_string_lossy().to_string()); } None => { self.st.keyfiles.remove(&key); } }
            self.st.save();
        }
        self.after_change(vi, r);
        if ok { self.snack(self.t(if path.is_some() { "keyfileSet" } else { "keyfileRemoved" }), None); }
    }

    /// Notfallblatt als HTML schreiben und im Browser öffnen (dort drucken).
    fn st_emergency(&mut self, vi: usize) {
        let Some(o) = self.vaults.get(vi) else { return };
        let bdir = vault::backup_dir_for(&o.v.path, None).display().to_string();
        let second = self.st.second_backup.clone();
        let html = notfall::sheet_html(&o.v, &o.live, self.lang, &o.v.path.display().to_string(), &bdir, second.as_deref());
        let name: String = o.v.name().chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        let p = std::env::temp_dir().join(format!("Cardfold Notfallblatt {name}.html"));
        match std::fs::write(&p, html) {
            Ok(()) => {
                let _ = std::process::Command::new("explorer").arg(&p).spawn();
                self.snack(self.t("emergencyOpened"), None);
                // Der Browser hat die Seite nach kurzer Zeit geladen; danach die Datei nicht im Temp-Ordner liegen lassen.
                Timer::single_shot(Duration::from_secs(120), move || { let _ = import::wipe_file(&p); });
            }
            Err(e) => self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None),
        }
    }

    fn ask(&mut self, title: String, text: String, label: String, danger: bool, act: ConfirmAct) {
        let w = self.w();
        w.set_confirm_title(ss(title));
        w.set_confirm_text(ss(text));
        w.set_confirm_label(ss(label));
        w.set_confirm_danger(danger);
        w.set_confirm_open(true);
        self.confirm = Some(act);
    }

    fn confirm_result(&mut self, ok: bool) {
        self.w().set_confirm_open(false);
        let Some(act) = self.confirm.take() else { return };
        if !ok {
            if matches!(act, ConfirmAct::Browser(_)) { drop(act); self.nach_rueckfrage(); return; }
            if let ConfirmAct::Entwurf(_, p) = act { self.ask(self.t("andDraftDiscardTitle"), self.t("andDraftDiscardText"), self.t("discard"), true, ConfirmAct::EntwurfWeg(p)); }
            return;
        }
        match act {
            ConfirmAct::Entwurf(vi, p) => self.entwurf_fortsetzen(vi, p),
            ConfirmAct::EntwurfWeg(p) => { let _ = std::fs::remove_file(p); if !self.vaults.is_empty() { self.te_fortsetzen(self.vaults.len() - 1); } }
            ConfirmAct::Browser(a) => { self.br_confirmed(a); self.nach_rueckfrage(); }
            ConfirmAct::Hintergrund => self.hintergrund(),
            ConfirmAct::WipeExport => self.fx_wipe(true),
            ConfirmAct::Update => self.up_starten(),
            ConfirmAct::Beenden => { self.ed = None; self.de = None; self.te = None; self.beenden(); }
            ConfirmAct::Discard => self.close_editor(),
            ConfirmAct::DeleteFolder(vi, u, n) => self.fo_delete_confirmed(vi, u, n),
            ConfirmAct::DeleteForever(vi, uuid) => { let r = self.vaults[vi].v.delete_permanently(&uuid); self.after_change(vi, r); }
            ConfirmAct::RemoveDevice(vi, id) => self.sync_remove_confirmed(vi, &id),
            ConfirmAct::DeleteType(vi, id) => {
                let r = self.vaults[vi].v.delete_type(&id);
                match r {
                    Ok(()) => { self.w().set_te_open(false); self.te = None; self.after_change(vi, Ok(())); }
                    Err(e) => self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None),
                }
            }
        }
    }

    // ---- Eintrag bearbeiten ------------------------------------------------------------------

    fn new_entry(&mut self) {
        // Der Knopf steht auch über Einstellungen, Hilfe usw.: von dort zuerst in die Liste, der Editor gehört zu ihr.
        if matches!(self.target, Target::Types | Target::Templates | Target::Settings | Target::Help | Target::Sicherheit) {
            let Some(p) = self.vaults.first().map(|o| o.v.path.clone()) else { return };
            self.go(Target::Section(p, ALL.into()));
        }
        let Target::Section(p, sid) = self.target.clone() else { return };
        let Some(vi) = self.vault_index(&p) else { return };
        let id = self.default_type_for(vi, &sid);
        let mut work = self.vaults[vi].v.new_entry(&id);
        if let Some(fu) = sid.strip_prefix(baum_ui::FOLDER_SEC) { work.folder = fu.to_string(); }
        if let Some(tag) = self.vaults[vi].type_of(&id).new_tag.clone() { if !work.tags.contains(&tag) { work.tags.push(tag); } }
        self.open_editor(vi, work, true);
    }

    fn d_edit(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        self.open_editor(vi, e, false);
    }

    fn open_editor(&mut self, vi: usize, work: Entry, is_new: bool) {
        let custom = parse_extra_fields(work.values.get(EXTRA_FIELDS_KEY).map(String::as_str));
        let bm = self.bm_neu(&work, &self.vaults[vi].type_of(&work.type_id), is_new);
        let ed = Ed { vi, is_new, title: work.title.clone(), entwurf: None, basis: work.clone(), work, custom, pending: vec![], removed: vec![], bank: None, bank_manual: false, bm, dirty: false,
                      back: false, more: false, revealed: HashSet::new(), rows: vec![], preview_w: 388.0, tpl: vec![], from_qr: HashSet::new(), from_mrz: HashSet::new(), from_chip: HashSet::new(), totp_row: false };
        self.ed = Some(ed);
        self.ed_folders_init();
        let w = self.w();
        w.set_ed_title(ss(self.t(if is_new { "newEntry" } else { "editEntry" })));
        w.set_ed_error(ss(""));
        w.set_ed_saving(false);
        w.set_ed_entry_title(ss(&self.ed.as_ref().unwrap().title));
        self.ed_vorbelegen(false, None);
        self.ed_rebuild(true);
        self.ed_templates();
        w.set_ed_tag_suggest(smodel(self.ed_tag_suggestions()));
        w.set_ed_open(true);
    }

    fn ed_type(&self) -> CardType { let ed = self.ed.as_ref().unwrap(); self.vaults[ed.vi].type_of(&ed.work.type_id) }

    fn ed_design(&self) -> CardDesign {
        let ed = self.ed.as_ref().unwrap();
        ed.work.design.clone().unwrap_or_else(|| self.design_for(&ed.work, &self.ed_type()))
    }

    fn auto_title(&self) -> String {
        let ed = self.ed.as_ref().unwrap();
        let name = vorbelegung::kartenname(ed.work.get("Issuer").unwrap_or(""), ed.work.get("Product").unwrap_or(""));
        if !name.is_empty() { return name; }
        if esta::ist_esta(&ed.work) { return "ESTA USA".into(); }
        let t = self.ed_type();
        let pan = templates::digits(ed.work.get("Card Number").unwrap_or(""));
        if pan.len() >= 4 { return format!("{} {}", self.type_name(&t), card::mask_pan(&pan)); }
        self.type_name(&t)
    }

    /// Feldliste des Editors; [full] baut das Modell neu, sonst werden nur geänderte Zeilen ersetzt.
    fn ed_rebuild(&mut self, full: bool) { self.ed_rebuild_mit(full, &HashSet::new()); }

    /// `neu`: von Cardfold gefüllte Felder, deren Wert auch ins Eingabefeld gehört.
    fn ed_rebuild_mit(&mut self, full: bool, neu: &HashSet<String>) {
        let t = self.ed_type();
        let w = self.w();
        let mut rows: Vec<EdRow> = vec![];
        // Bezahldienste: nur die Felder des gewählten Anbieters (Pix-Schlüssel nur bei Pix, Name nur bei „Eigener Anbieter“).
        let anbieter = self.ed.as_ref().unwrap().work.get("Provider").unwrap_or("").to_string();
        let kennung = provider_fields(&anbieter);
        let passt = |f: &FieldDef| t.id != "payment_service" || match f.key.as_str() {
            "Provider Name" => anbieter == "other",
            k if PROVIDER_ID_FIELDS.contains(&k) => kennung.contains(&k),
            _ => true,
        };
        // Reisepass: das frühere Textfeld „Eingetragene Visa“ nur noch, wenn darin etwas steht (sonst Visa-Tabelle)
        let visas_leer = self.ed.as_ref().unwrap().work.get("Visas").is_none_or(|v| v.trim().is_empty());
        let passt = |f: &FieldDef| passt(f) && !(f.key == "Visas" && visas_leer) && esta::feld_passt(&f.key, &self.ed.as_ref().unwrap().work);
        // WLAN: Benutzername, EAP-Verfahren usw. nur bei Firmennetzen (oder wenn schon etwas darin steht)
        let wl_firma = doks::wifi_enterprise(self.ed.as_ref().unwrap().work.get("WiFi Security").unwrap_or(""));
        let wl_gefuellt = |k: &str| self.ed.as_ref().unwrap().work.get(k).is_some_and(|v| !v.trim().is_empty());
        let passt = |f: &FieldDef| passt(f) && (t.id != "wifi" || !doks::WIFI_EAP_FIELDS.contains(&f.key.as_str()) || wl_firma || wl_gefuellt(&f.key));
        rows.extend(Self::ed_rows_of_type(&t, &passt));
        for r in rows.iter_mut() {
            if let EdRow::Field(f, _) = r { if t.id == "payment_service" && f.key == "Provider" { f.options = self.provider_order(&f.options); } }
            if let EdRow::Field(f, _) = r { if t.id == "frequent_flyer" { if let Some(o) = self.ff_options(&f.key) { f.options = o; } } }
        }
        // Kategorien (Tags) vor den Notizen, sonst am Ende
        let notes_at = rows.iter().position(|r| matches!(r, EdRow::Field(f, _) if f.key == "Notes")).unwrap_or(rows.len());
        rows.insert(notes_at, EdRow::Tags);
        let ed = self.ed.as_ref().unwrap();
        let type_keys: HashSet<&str> = t.fields.iter().map(|f| f.key.as_str()).collect();
        let mut known: HashSet<String> = type_keys.iter().map(|s| s.to_string()).collect();
        for f in &ed.custom { if !type_keys.contains(f.key.as_str()) { known.insert(f.key.clone()); rows.push(EdRow::Field(f.clone(), true)); } }
        // Passkey-Felder von KeePassXC erscheinen nicht in der Form; sie bleiben im Eintrag und werden unverändert gespeichert.
        let mut orphans: Vec<&str> = ed.work.values.keys().map(String::as_str).filter(|k| !INTERNAL_KEYS.contains(k) && !known.contains(*k) && !types::hidden_field(k)).collect();
        // „Zwei-Faktor-Code einrichten“: Zeile für das Geheimnis, auch solange sie noch leer ist
        if ed.totp_row && !orphans.contains(&totp::KEY_OTP) && !known.contains(totp::KEY_OTP) { orphans.push(totp::KEY_OTP); }
        orphans.sort();
        for k in orphans { rows.push(EdRow::Field(types::orphan_field_of(k, ed.work.protected.contains(k)), true)); }
        rows.push(EdRow::Add);
        w.set_ed_can_address(type_keys.contains("URL") && !ed.work.values.iter().any(|(k, v)| adressen::ist_weitere(k) && v.is_empty()));
        w.set_ed_can_totp(!ed.totp_row && totp::from_values(&ed.work.values).is_none() && !ed.work.values.keys().any(|k| totp::is_otp_key(k)));

        let mut out = vec![];
        let (gen_off, gen_cols) = types::general_layout(ed.work.get(types::F_LAYOUT));
        // Ausweise, Pässe, Visa: Form in 4 Spalten, Feldnummern wie auf dem Dokument (aus dessen Vorlage)
        let doc = matches!(t.id.as_str(), "identity_card" | "passport" | "visa");
        let cols: i32 = if doc { 4 } else { 3 };
        let nummern: Vec<(String, String)> = match doks::doc_kind(&t.id, ed.work.get("Document Type")) {
            Some(kind) => { let get = |k: &str| ed.work.get(k).map(String::from); doks::field_numbers(kind, &doks::Values { get: &get }) }
            None => vec![],
        };
        let mut last_group = String::new();
        let mut custom_header = false;
        let fokus = self.ed.as_ref().unwrap().bm.fokus;
        for r in &rows {
            let mut header = String::new();
            let mut ef = EField { key: ss(""), label: ss(""), kind: ss(""), value: ss(""), options: smodel(vec![]), idx: 0, secret: false, revealed: false,
                                  header: ss(""), error: ss(""), hint: ss(""), custom: false, generator: false,
                                  note: ss(""), warn: false, choose: ss(""), list: 0, focus: false, span: 1, badge: ss(""), reset: false, oncard: -1, kindtext: ss("") };
            match r {
                EdRow::Title => { ef.kind = ss("_title"); ef.label = ss(self.t(if t.is_payment_card { "cardName" } else { "field_title" })); ef.span = if t.is_payment_card { 1 } else { 2 }; }
                EdRow::Tags => { ef.kind = ss("_tags"); ef.label = ss(self.t("categories")); ef.span = cols; }
                EdRow::Add => { ef.kind = ss("_add"); ef.span = cols; }
                EdRow::Field(f, custom) => {
                    if *custom { if !custom_header { header = self.t("customFields"); custom_header = true; } }
                    else if f.group != last_group { last_group = f.group.clone(); }
                    let v = ed.work.get(&f.key).unwrap_or("").to_string();
                    ef.span = match f.kind.as_str() { "multiline" => cols, "pan" => 2, _ => 1 };
                    if doc && matches!(f.key.as_str(), "Issuing Authority" | "Address") { ef.span = 2; }
                    // Allzweckkarte: Tabelle Feldname | Feldtyp | Wert | Auf Karte, eine Zeile je Feld
                    if t.id == "general_card" && !matches!(f.key.as_str(), "Notes" | "Barcode Value" | "Barcode Format") {
                        ef.span = 3;
                        ef.oncard = if gen_off.contains(&f.key) { 0 } else { 1 };
                        ef.kindtext = ss(self.kind_label(&f.kind, &f.key));
                    }
                    let gefuellt = ed.work.get(&f.key).is_some_and(|v| !v.is_empty());
                    let marke = if ed.from_chip.contains(&f.key) && gefuellt { "badgeFromChip" } else if ed.from_mrz.contains(&f.key) && gefuellt { "badgeFromMrz" } else if ed.from_qr.contains(&f.key) && gefuellt { if crate::codekarte::ist_codekarte(&t.id) { "badgeFromCode" } else { "badgeFromQr" } } else { ed.bm.marke(&ed.work, &f.key) };
                    if !marke.is_empty() { ef.badge = ss(self.t(marke)); }
                    ef.reset = ed.bm.herkunft.zurueck(&ed.work, &f.key).is_some();
                    ef.key = ss(&f.key);
                    ef.label = ss(self.field_label(f));
                    // Nummern wie auf dem Dokument (Pass: 1. Name … 7. Behörde; Führerschein: 4a, 4b …)
                    if let Some((_, n)) = nummern.iter().find(|(k, _)| *k == f.key) {
                        ef.label = ss(format!("{}{} {}", n, if n.ends_with(|c: char| c.is_ascii_digit()) { "." } else { "" }, self.field_label(f)));
                    }
                    ef.custom = *custom;
                    let kind = match f.kind.as_str() { "select" | "boolean" | "multiline" => f.kind.as_str(), "secret" | "password" | "username" | "bic" | "select_free" => "text", "link" => "url", k => k };
                    if f.kind == "select_free" && !f.options.is_empty() { ef.list = 2; }
                    ef.kind = ss(kind);
                    ef.secret = f.protected || f.kind == "secret" || f.kind == "password";
                    ef.revealed = ed.revealed.contains(&f.key);
                    ef.generator = f.kind == "password";
                    match f.kind.as_str() {
                        "select" => {
                            let mut opts = f.options.clone();
                            if !v.is_empty() && !opts.contains(&v) { opts.push(v.clone()); }
                            ef.idx = opts.iter().position(|o| *o == v).map(|i| i as i32 + 1).unwrap_or(0);
                            let mut labels = vec![self.t("none")];
                            labels.extend(opts.iter().map(|o| self.option_label(f, o)));
                            ef.options = smodel(labels);
                            ef.value = ss(&v);
                        }
                        "pan" => {
                            ef.value = ss(if v.is_empty() { String::new() } else { card::format_pan(&v) });
                            ef.focus = fokus && f.key == "Card Number";
                            let d = templates::digits(&v);
                            let erkannt = self.daten.netz(&d).map(|n| self.tf("networkDetected", &[("network", &self.network_label(&n))]));
                            match bankdaten::pruefziffer(&d) {
                                Some(false) => ef.error = ss(self.t("luhnInvalid")),
                                Some(true) => ef.hint = ss([Some(self.t("luhnValid")), erkannt].into_iter().flatten().collect::<Vec<_>>().join(" · ")),
                                None => ef.hint = ss(erkannt.filter(|_| !d.is_empty()).unwrap_or_default()),
                            }
                        }
                        "expiry" => {
                            ef.value = ss(&v);
                            if !v.trim().is_empty() && v.trim().len() >= 4 && templates::normalize_expiry(&v).is_none() { ef.error = ss(self.t("invalidExpiry")); }
                        }
                        _ => ef.value = ss(&v),
                    }
                    // KeePass-Feldverweis: im Feld steht der Rohtext, darunter, worauf er zeigt
                    if v.contains('{') && ef.hint.is_empty() {
                        let b = verweise::aufloesen_mit_bericht(&self.vaults[ed.vi].live, &ed.work, &v).1;
                        if b.ist_verweis() { ef.hint = ss(self.verweis_text(&b)); }
                    }
                    let z = self.ed_zusatz(&f.key);
                    if t.is_payment_card && f.key == "Issuer" { ef.hint = ss(self.ed_erkannt()); }
                    ef.note = ss(z.note);
                    ef.warn = z.warn;
                    ef.choose = ss(z.choose);
                    ef.list = ef.list.max(z.list);
                    if t.id == "payment_service" && f.key == "Provider" { ef.list = 2; }
                    // Ausweise: „Land/Vorlage“ aus den Ländern mit eigener Vorlage, freie Eingabe bleibt möglich
                    if doks::is_special(&t.id) && f.key == "Issuing State" { ef.list = 2; ef.label = ss(self.t("countryTemplate")); }
                    if (t.id == "wifi" && f.key == "SSID") || (t.id == "payment_service" && f.key == "Receive QR") || (t.id == "frequent_flyer" && f.key == "Barcode Value") {
                        ef.choose = ss(self.t("qrFromImage"));
                    }
                    // Kunden- und Mitgliedskarten: Code aus einem Bild lesen, EAN-/UPC-Prüfziffer prüfen
                    if codekarte::ist_codekarte(&t.id) && f.key == "Barcode Value" {
                        ef.choose = ss(self.t("codeFromImage"));
                        let fmt = ed.work.get("Barcode Format").unwrap_or("qr");
                        if !v.trim().is_empty() && fmt != "none" && !codekarte::abspielbar(fmt, &v) {
                            ef.error = ss(if !strichcode::pruefziffer_ok(fmt, &v) { self.t("codeCheckDigit") }
                                else { self.tf("codeNotEncodable", &[("format", strichcode::format_name(fmt))]) });
                        }
                    }
                    if codekarte::ist_codekarte(&t.id) && f.key == "Brand Color" { ef.hint = ss(self.t("brandColorHint")); }
                    // Zwei-Faktor-Geheimnis: Eingabe prüfen, aktuellen Code als Bestätigung zeigen, QR-Code einlesen
                    if f.key == totp::KEY_OTP {
                        ef.kind = ss("otp");
                        ef.choose = ss(self.t("totpQrPc"));
                        ef.focus = ed.totp_row && v.is_empty();
                        if v.trim().is_empty() { ef.note = ss(self.t("totpNote")); }
                        if !v.trim().is_empty() {
                            match totp::parse_input(&v) {
                                Some(tp) => ef.hint = ss(self.tf("totpCurrent", &[("code", &totp::group(&tp.code()))])),
                                None => ef.error = ss(self.t(if totp::is_migration(&v) { "totpMigration" } else { "totpInvalid" })),
                            }
                        }
                    }
                }
            }
            ef.header = ss(header);
            out.push(ef);
        }
        let ed = self.ed.as_mut().unwrap();
        ed.rows = rows;
        ed.bm.fokus = false;
        let _ed = ();
        // Zeilen der dichten Form: bis zu drei Spalten (Ausweise vier), breite Felder belegen mehrere.
        let mut lines: Vec<EdLine> = vec![];
        let (mut cur, mut used, mut head) = (vec![], 0, String::new());
        for (i, r) in out.iter().enumerate() {
            let span = r.span.clamp(1, cols);
            if (used + span > cols || !r.header.is_empty()) && !cur.is_empty() {
                lines.push(EdLine { header: ss(std::mem::take(&mut head)), cells: model(std::mem::take(&mut cur)), spans: model(vec![]) });
                used = 0;
            }
            if !r.header.is_empty() { head = r.header.to_string(); }
            cur.push(i as i32);
            used += span;
        }
        if !cur.is_empty() { lines.push(EdLine { header: ss(head), cells: model(cur), spans: model(vec![]) }); }
        for l in &mut lines {
            let sp: Vec<i32> = l.cells.iter().map(|i| out[i as usize].span.clamp(1, cols)).collect();
            l.spans = model(sp);
        }
        let lines_changed = w.get_ed_lines().row_count() != lines.len() || w.get_ed_fields().row_count() != out.len();
        w.set_ed_cols(cols);
        if full || lines_changed { w.set_ed_lines(model(lines)); }
        self.ed_visa_zeilen();
        w.set_ed_tags(smodel(self.ed.as_ref().unwrap().work.tags.iter().map(|t| i18n::tag_zeigen(t, self.lang)).collect()));
        w.set_ed_attachments(smodel(self.ed_anhaenge()));
        w.set_ed_type_name(ss(self.type_name(&t)));
        let erkannt = if t.is_payment_card && !self.ed_erkannt().is_empty() {
            let ed = self.ed.as_ref().unwrap();
            let was: Vec<&str> = ["Issuer", "Product"].iter().filter_map(|k| ed.work.get(k)).filter(|v| !v.trim().is_empty()).collect();
            if was.is_empty() { String::new() } else { self.tf("recognizedFrom", &[("what", &was.join(" · "))]) }
        } else { String::new() };
        w.set_ed_recognized(ss(erkannt));
        let ed = self.ed.as_ref().unwrap();
        if full {
            w.set_ed_fields(model(out));
        } else {
            let m = w.get_ed_fields();
            if m.row_count() != out.len() { w.set_ed_fields(model(out)); }
            else {
                for (i, r) in out.into_iter().enumerate() {
                    let old = m.row_data(i).unwrap();
                    let gefuellt = matches!(&ed.rows[i], EdRow::Field(f, _) if neu.contains(&f.key));
                    // Den gerade getippten Text nicht überschreiben: nur Zusatzangaben vergleichen.
                    if old.error != r.error || old.hint != r.hint || old.idx != r.idx || old.revealed != r.revealed || old.label != r.label || old.kind != r.kind
                        || old.note != r.note || old.warn != r.warn || old.choose != r.choose || old.list != r.list || old.badge != r.badge || old.reset != r.reset || gefuellt
                        || (old.kind == "select" && old.value != r.value) {
                        let mut n = r;
                        if n.kind != "select" && n.kind != "boolean" && !gefuellt { n.value = old.value.clone(); }
                        m.set_row_data(i, n);
                    }
                }
            }
        }
        // Kopfzeilen
        // Ein Kartentyp „Bankkarte“: Kredit oder Debit steht im Feld Kartenart; alte Debitkarten bleiben lesbar.
        let types = &self.vaults[self.ed.as_ref().unwrap().vi].types;
        let map: Vec<usize> = (0..types.len()).filter(|&i| types[i].id != "debit_card" || types[i].id == t.id).collect();
        let names: Vec<String> = map.iter().map(|&i| self.type_name(&types[i])).collect();
        let tidx = map.iter().position(|&i| types[i].id == t.id).map(|i| i as i32).unwrap_or(-1);
        self.ed_type_map = map;
        w.set_ed_types(smodel(names));
        w.set_ed_type_index(tidx);
        w.set_ed_show_card(t.show_as_card);
        w.set_ed_is_general(t.id == "general_card");
        w.set_ed_gen_cols(gen_cols as i32);
        w.set_ed_is_code(codekarte::ist_codekarte(&t.id));
        if t.id == "general_card" || codekarte::ist_codekarte(&t.id) { self.ed_gen_state(); }
        w.set_ed_is_doc(matches!(t.id.as_str(), "identity_card" | "passport" | "visa"));
        w.set_ed_can_esta(t.id == "visa");
        w.set_ed_chip_phone_ok(self.ed_chip_handy_moeglich());
        w.set_ed_can_save_type(t.id == "general_card" || !self.ed.as_ref().unwrap().custom.is_empty());
        w.set_ed_title_hint(ss(self.auto_title()));
        w.set_ed_type_line(ss(format!("{} · {}", self.type_name(&t), self.vaults[self.ed.as_ref().unwrap().vi].v.name())));
        let ed = self.ed.as_ref().unwrap();
        let d = self.ed_design();
        w.set_ed_style_index(if d.text_style == TextStyleKind::Embossed { 0 } else { 1 });
        w.set_ed_style_note(ss(match self.style() {
            Some(s) => self.tf("textStyleGlobalActive", &[("style", &self.t(if s == TextStyleKind::Embossed { "textStyleEmbossed" } else { "textStylePrinted" }))]),
            None => String::new(),
        }));
        w.set_ed_more(ed.more);
        self.ed_preview();
    }

    /// Feldzeilen des Editors in der Reihenfolge des Kartentyps (auch bei Zahlkarten), mit der Bezeichnung an ihrem
    /// Platz: bei Zahlkarten hinter dem Produkt, aus dem sie entsteht (sonst hinter Bank bzw. Nummer), sonst vorn.
    fn ed_rows_of_type(t: &CardType, passt: &dyn Fn(&FieldDef) -> bool) -> Vec<EdRow> {
        let mut rows = vec![];
        for g in types::group_order(&t.fields) {
            for f in t.fields.iter().filter(|f| f.group == g && !INTERNAL_KEYS.contains(&f.key.as_str()) && passt(f)) {
                rows.push(EdRow::Field(f.clone(), false));
            }
        }
        rows.insert(Self::title_position(t, &rows), EdRow::Title);
        rows
    }

    /// Platz der Bezeichnung in der Feldliste des Editors.
    fn title_position(t: &CardType, rows: &[EdRow]) -> usize {
        if !t.is_payment_card { return 0; }
        ["Product", "Issuer", "Card Number"].iter()
            .find_map(|k| rows.iter().position(|r| matches!(r, EdRow::Field(f, _) if f.key == *k)))
            .map(|i| i + 1).unwrap_or(0)
    }

    fn ed_face(&self, masked: bool) -> Face { let ed = self.ed.as_ref().unwrap(); Self::face_of(&ed.work, &self.ed_type(), masked) }

    fn ed_preview(&mut self) {
        self.ed_mrz();
        let Some(ed) = self.ed.as_ref() else { return };
        if !self.ed_type().show_as_card { return; }
        let px = (ed.preview_w * self.scale()).round() as f64;
        if let Some(img) = self.special_image(ed.vi, &ed.work, &self.ed_type(), ed.back, false, px.max(64.0), &ed.pending) {
            let w = self.w();
            w.set_ed_portrait(codekarte::hochkant(&ed.work, &self.ed_type()));
            w.set_ed_preview(img);
            return;
        }
        let d = self.ed_design();
        let face = self.ed_face(false);
        let logos = self.logos_for(&d, face.network.as_deref());
        let bg = self.background_of(ed.vi, &ed.work.uuid, &d, &ed.pending);
        let px = (ed.preview_w * self.scale()).round() as f64;
        let img = card::render(&d, &face, ed.back, self.style(), &logos, bg.as_deref(), px.max(64.0));
        let w = self.w();
        w.set_ed_portrait(d.side_orientation(ed.back) == Orientation::Portrait);
        w.set_ed_preview(img);
    }

    /// Ausweise und Pässe: MRZ beim Tippen mitrechnen und mit grün markierten Prüfziffern zeigen.
    fn ed_mrz(&mut self) {
        let Some(ed) = self.ed.as_ref() else { return };
        let t = self.ed_type();
        let kind = doks::doc_kind(&t.id, ed.work.get("Document Type"));
        let lines = match kind {
            Some(k) => { let get = |key: &str| ed.work.get(key).map(String::from); doks::mrz_lines(k, &doks::Values { get: &get }) }
            None => vec![],
        };
        let w = self.w();
        if lines.is_empty() { w.set_ed_mrz_show(false); return; }
        let dark = w.global::<Th>().get_dark();
        let svg = doks::mrz_strip_svg(&lines, if dark { "#7ee2a8" } else { "#0b7a3b" }, if dark { "#e6eceb" } else { "#1a1c1c" });
        let cols = lines.iter().map(|l| l.chars().count()).max().unwrap_or(30) as f64;
        let px = ((cols * 6.0 + 8.0) * 2.0 * self.scale() as f64).round() as u32;
        let hgt = (((lines.len() as f64) * 11.0 + 6.0) * 2.0 * self.scale() as f64).round() as u32;
        if let Some(img) = card::rasterize(&svg, px, hgt).map(slint::Image::from_rgba8_premultiplied) {
            w.set_ed_mrz(img);
            w.set_ed_mrz_ratio((hgt as f32) / (px as f32));
            w.set_ed_mrz_show(true);
        }
    }

    /// Vorlagen im Editor: Vorschläge zur Bank bzw. Grundmuster, mit „Weitere“ alle Banken.
    fn ed_templates(&mut self) {
        let Some(ed) = self.ed.as_ref() else { return };
        let face = { let mut f = self.ed_face(true); if f.number.is_none() { f.number = Some("4111111111111111".into()); f.masked = true; } f };
        let bank = ed.bank.as_deref().and_then(|b| self.tpl.bank(b));
        let mut list: Vec<(CardDesign, String, String, Face)> = vec![];
        let head = match bank { Some(b) => self.tf("andSuggestionsFor", &[("name", &i18n::name(&b.name, self.lang))]), None => self.t("design_suggestions") };
        if let Some(b) = bank {
            for (i, p) in b.products.iter().enumerate() {
                let f = Face { issuer: Some(b.name.clone()), product: Some(p.product.clone()), network: p.network.clone().or(face.network.clone()), ..face.clone() };
                list.push((p.design.clone(), p.product.clone(), if i == 0 { head.clone() } else { String::new() }, f));
            }
        } else {
            for (i, d) in self.tpl.base.iter().enumerate() { list.push((d.clone(), i18n::name(&d.name, self.lang), if i == 0 { head.clone() } else { String::new() }, face.clone())); }
        }
        if ed.more {
            if bank.is_some() {
                for (i, d) in self.tpl.base.iter().enumerate() { list.push((d.clone(), i18n::name(&d.name, self.lang), if i == 0 { self.t("design_basePatterns") } else { String::new() }, face.clone())); }
            }
            for b in self.tpl.weitere(ed.bank.as_deref(), self.land().as_deref()) {
                for (i, p) in b.products.iter().enumerate() {
                    let f = Face { issuer: Some(b.name.clone()), product: Some(p.product.clone()), network: p.network.clone().or(face.network.clone()), ..face.clone() };
                    list.push((p.design.clone(), p.product.clone(), if i == 0 { format!("{} · {}", self.country_name(&b.country), i18n::name(&b.name, self.lang)) } else { String::new() }, f));
                }
            }
        }
        let px = (152.0 * self.scale()).round() as f64;
        let style = self.style();
        let mut out = vec![];
        for (d, name, header, f) in list {
            let key = format!("tpl|{}|{}|{}|{:?}|{:?}", d.id, px, f.number.as_deref().unwrap_or(""), f.network, style);
            let img = match self.cache.get(&key) {
                Some(i) => i.clone(),
                None => {
                    let logos = self.logos_for(&d, f.network.as_deref());
                    let i = card::render(&d, &f, false, style, &logos, None, px);
                    self.cache.insert(key, i.clone());
                    i
                }
            };
            out.push((d.id.clone(), name, header, img));
        }
        self.ed.as_mut().unwrap().tpl = out;
        self.ed_tpl_model();
    }

    fn ed_tpl_model(&mut self) {
        let cur = self.ed_design().id;
        let ed = self.ed.as_ref().unwrap();
        let v: Vec<Tpl> = ed.tpl.iter().map(|(id, name, header, img)| Tpl { id: ss(id), name: ss(name), img: img.clone(), selected: *id == cur, header: ss(header) }).collect();
        self.w().set_ed_templates(model(v));
    }

    fn ed_field_def(&self, i: usize) -> Option<FieldDef> {
        match self.ed.as_ref()?.rows.get(i)? { EdRow::Field(f, _) => Some(f.clone()), _ => None }
    }

    /// „↺“: den überschriebenen automatischen Wert wiederherstellen.
    fn ed_field_reset(&mut self, i: usize) {
        let Some(f) = self.ed_field_def(i) else { return };
        let ed = self.ed.as_mut().unwrap();
        let Some(v) = ed.bm.herkunft.zurueck(&ed.work, &f.key).map(String::from) else { return };
        ed.bm.herkunft.schreiben(&mut ed.work, &f.key, &v);
        ed.dirty = true;
        if matches!(f.key.as_str(), "Card Number" | "Issuer" | "Product") { self.ed_vorbelegen(true, Some(&f.key)); }
        self.ed_rebuild(true);
        self.ed_preview();
    }

    /// Allzweckkarte: Haken „Auf Karte“ je Feld.
    fn ed_oncard(&mut self, i: usize, on: bool) {
        let Some(key) = self.w().get_ed_fields().row_data(i).map(|f| f.key.to_string()) else { return };
        let Some(ed) = self.ed.as_mut() else { return };
        let (mut off, cols) = types::general_layout(ed.work.get(types::F_LAYOUT));
        off.retain(|k| *k != key);
        if !on { off.push(key); }
        ed.work.set(types::F_LAYOUT, &types::general_layout_json(&off, cols));
        ed.dirty = true;
        self.ed_rebuild(false);
        self.ed_preview();
    }

    /// Block GESTALTUNG der Allzweckkarte: Farbe, Verlauf, Spalten, Logo/Bild.
    fn ed_gen(&mut self, act: &str, val: i32) {
        let Some(ed) = self.ed.as_mut() else { return };
        match act {
            "cols" => {
                let (off, _) = types::general_layout(ed.work.get(types::F_LAYOUT));
                ed.work.set(types::F_LAYOUT, &types::general_layout_json(&off, val.clamp(0, 2) as u8));
                ed.dirty = true;
                self.ed_rebuild(false);
                self.ed_preview();
            }
            "color" | "gradient" => {
                let mut d = self.ed_design();
                entwurf::flaeche(&mut d, act, val);
                self.ed_set_design(d);
                self.ed_gen_state();
                self.ed_preview();
            }
            "logo" => {
                let Some(p) = rfd::FileDialog::new().set_title(self.t("chooseImage")).add_filter(self.t("wlImages"), &["png", "jpg", "jpeg", "svg", "webp"]).pick_file() else { return };
                let Ok(bytes) = std::fs::read(&p) else { return };
                let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
                let name = format!("logo.{ext}");
                let ed = self.ed.as_mut().unwrap();
                ed.pending.retain(|(n, _)| !n.starts_with("logo."));
                ed.pending.push((name.clone(), bytes));
                let mut d = self.ed_design();
                d.bank_logo_ref = Some(format!("attachment:{name}"));
                self.ed_set_design(d);
                self.ed_gen_state();
                self.ed_preview();
            }
            "logo-clear" => {
                let mut d = self.ed_design();
                d.bank_logo_ref = None;
                self.ed_set_design(d);
                self.ed_gen_state();
                self.ed_preview();
            }
            _ => {}
        }
    }

    fn ed_gen_state(&self) {
        let d = self.ed_design();
        let c = d.base.colors.first().copied().unwrap_or(0) | 0xFF000000;
        let w = self.w();
        w.set_ed_gen_color(GEN_COLORS.iter().position(|x| *x == c).map(|i| i as i32).unwrap_or(-1));
        w.set_ed_gen_gradient(d.base.colors.len() > 1);
        w.set_ed_gen_logo(d.bank_logo_ref.as_deref().is_some_and(|r| r.starts_with("attachment:")));
    }

    /// Allzweckkarte: Felder und Gestaltung des Eintrags als neuen Kartentyp speichern.
    fn ed_save_as_type(&mut self) {
        let Some(ed) = self.ed.as_ref() else { return };
        let t = self.ed_type();
        let mut fields = t.fields.clone();
        for f in &ed.custom { if !fields.iter().any(|x| x.key == f.key) { let mut f = f.clone(); f.show_on_card = true; fields.push(f); } }
        if t.id == "general_card" {
            let (off, _) = types::general_layout(ed.work.get(types::F_LAYOUT));
            for f in fields.iter_mut() { if off.contains(&f.key) { f.show_on_card = false; } }
        }
        let title = self.w().get_ed_entry_title().trim().to_string();
        let name = if title.is_empty() { self.tf("copyOf", &[("name", &self.type_name(&t))]) } else { title };
        let design = ed.work.design.as_ref().map(|d| d.id.clone()).or(t.default_design_id.clone());
        let groups = types::group_order(&fields);
        self.te = Some(Te { vi: ed.vi, id: None, readonly: false, name, icon: t.icon.clone(), show_card: true, payment: t.is_payment_card, default_design: design,
                            fields, new_tag: t.new_tag.clone().unwrap_or_default(), warn: t.warn_days, groups, from_ed: true });
        self.te_open_dialog(self.t("newType"));
        self.w().set_te_template_index(0);
    }

    fn ed_tag_add(&mut self, tag: String) {
        let tag = i18n::tag_speichern(tag.trim().trim_start_matches('#'), self.lang);
        let Some(ed) = self.ed.as_mut() else { return };
        if tag.is_empty() || ed.work.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) { return; }
        ed.work.tags.push(tag);
        ed.dirty = true;
        let tags = ed.work.tags.iter().map(|t| i18n::tag_zeigen(t, self.lang)).collect();
        self.w().set_ed_tags(smodel(tags));
    }

    /// Anhänge des Eintrags, wie sie nach dem Speichern aussehen: gespeicherte ohne entfernte, dazu neu angehängte.
    fn ed_anhaenge(&self) -> Vec<String> {
        let Some(ed) = self.ed.as_ref() else { return vec![] };
        let mut v: Vec<String> = ed.work.attachments.iter().filter(|n| !ed.removed.contains(n)).cloned().collect();
        for (n, _) in &ed.pending { if !v.contains(n) { v.push(n.clone()); } }
        v
    }

    /// „Datei anhängen“: beliebige Datei, wird verschlüsselt im Tresor abgelegt (KeePass-Anhang).
    fn ed_attach(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("attachFile")).pick_file() else { return };
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => { self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None); return; }
        };
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "datei".into());
        self.ed_attach_datei(name, bytes);
    }

    fn ed_attach_datei(&mut self, name: String, bytes: Vec<u8>) {
        let Some(ed) = self.ed.as_mut() else { return };
        ed.pending.retain(|(n, _)| *n != name);
        ed.removed.retain(|n| *n != name);
        ed.pending.push((name.clone(), bytes));
        ed.dirty = true;
        let v = self.ed_anhaenge();
        self.w().set_ed_attachments(smodel(v));
        self.snack(self.tf("attachAdded", &[("name", &name)]), None);
    }

    fn ed_attach_remove(&mut self, i: usize) {
        let Some(name) = self.ed_anhaenge().get(i).cloned() else { return };
        let Some(ed) = self.ed.as_mut() else { return };
        ed.pending.retain(|(n, _)| *n != name);
        if ed.work.attachments.contains(&name) && !ed.removed.contains(&name) { ed.removed.push(name); }
        ed.dirty = true;
        let v = self.ed_anhaenge();
        self.w().set_ed_attachments(smodel(v));
    }

    fn ed_tag_remove(&mut self, i: usize) {
        let Some(ed) = self.ed.as_mut() else { return };
        if i < ed.work.tags.len() { ed.work.tags.remove(i); ed.dirty = true; }
        let tags = ed.work.tags.iter().map(|t| i18n::tag_zeigen(t, self.lang)).collect();
        self.w().set_ed_tags(smodel(tags));
    }

    /// Vorschläge für „+ Tag“: alle Tags des Tresors und die Tags der Kategorien.
    fn ed_tag_suggestions(&self) -> Vec<String> {
        let Some(ed) = self.ed.as_ref() else { return vec![] };
        let mut all: Vec<String> = self.categories(ed.vi).into_iter().map(|c| c.tag).filter(|t| !t.is_empty()).collect();
        for e in &self.vaults[ed.vi].live { all.extend(e.tags.iter().cloned()); }
        all.sort_by_key(|t| t.to_lowercase());
        all.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        all.retain(|t| !ed.work.tags.iter().any(|x| x.eq_ignore_ascii_case(t)));
        all.iter().map(|t| i18n::tag_zeigen(t, self.lang)).collect()
    }

    fn ed_field_edited(&mut self, i: usize, text: String) {
        let Some(f) = self.ed_field_def(i) else { return };
        let ed = self.ed.as_mut().unwrap();
        ed.dirty = true;
        if f.kind == "pan" {
            ed.work.set(&f.key, &templates::digits(&text));
        } else if matches!(f.kind.as_str(), "iban" | "bic") {
            ed.work.set(&f.key, &klickfeld::reiner_wert(&f.kind, &f.key, &text));
        } else {
            let v = match f.kind.as_str() { "expiry" | "date" => text.trim().to_string(), _ => text.clone() };
            // Eine geleerte weitere Adresse bleibt als Zeile stehen, bis gespeichert wird; `set` würde sie mitten im Tippen entfernen.
            if adressen::ist_weitere(&f.key) { ed.work.values.insert(f.key.clone(), v); } else { ed.work.set(&f.key, &v); }
        }
        self.ed_von_hand(&f.key, &text);
        // Das Modell muss zeigen, was im Feld steht. Sonst bliebe das Feld leer, wenn Cardfold
        // später denselben Wert wie vor dem Löschen wieder einträgt (keine Änderung im Modell).
        if vorbelegung::VERWALTET.contains(&f.key.as_str()) {
            let m = self.w().get_ed_fields();
            if let Some(mut r) = m.row_data(i) { r.value = ss(&text); m.set_row_data(i, r); }
        }
        let (gefuellt, bank_neu) = match f.key.as_str() {
            "Card Number" | "Issuer" | "Product" => self.ed_vorbelegen(true, Some(&f.key)),
            _ => Default::default(),
        };
        self.ed_rebuild_mit(false, &gefuellt);
        if bank_neu { self.ed_templates(); }
    }

    fn ed_field_index(&mut self, i: usize, idx: i32) {
        let Some(f) = self.ed_field_def(i) else { return };
        let ed = self.ed.as_mut().unwrap();
        let mut opts = f.options.clone();
        let cur = ed.work.get(&f.key).unwrap_or("").to_string();
        if !cur.is_empty() && !opts.contains(&cur) { opts.push(cur); }
        let v = if idx <= 0 { String::new() } else { opts.get(idx as usize - 1).cloned().unwrap_or_default() };
        ed.work.set(&f.key, &v);
        ed.dirty = true;
        self.ed_von_hand(&f.key, &v);
        self.ed_rebuild(false);
    }

    /// Datumsfeld verlassen: 12081984 bzw. 120884 → 12.08.1984.
    fn ed_field_left(&mut self, i: usize) {
        let Some(f) = self.ed_field_def(i) else { return };
        let Some(ed) = self.ed.as_mut() else { return };
        let Some(n) = ed.work.get(&f.key).and_then(|v| normalize_date(v, &f.key)) else { return };
        if ed.work.get(&f.key) == Some(n.as_str()) { return; }
        ed.work.set(&f.key, &n);
        ed.dirty = true;
        self.ed_rebuild(false);
        self.ed_preview();
    }

    fn ed_reveal(&mut self, i: usize) {
        let Some(f) = self.ed_field_def(i) else { return };
        let ed = self.ed.as_mut().unwrap();
        if !ed.revealed.remove(&f.key) { ed.revealed.insert(f.key); }
        self.ed_rebuild(false);
    }

    fn ed_type_changed(&mut self, idx: usize) {
        let vi = self.ed.as_ref().unwrap().vi;
        let idx = self.ed_type_map.get(idx).copied().unwrap_or(idx);
        let Some(t) = self.vaults[vi].types.get(idx).cloned() else { return };
        let ed = self.ed.as_mut().unwrap();
        if t.id == ed.work.type_id { return; }
        ed.work.type_id = t.id.clone();
        for f in &t.fields {
            if let Some(dv) = f.default_value.as_deref().filter(|d| !d.is_empty()) {
                // Vorgaben, die von Cardfold stammen, folgen dem neuen Typ.
                if ed.work.get(&f.key).is_none() || ed.bm.herkunft.ist_eigen(&ed.work, &f.key) { ed.bm.herkunft.schreiben(&mut ed.work, &f.key, dv); }
            }
        }
        ed.dirty = true;
        self.ed_vorbelegen(true, None);
        self.ed_rebuild(true);
        self.ed_templates();
    }

    fn list_result(&mut self, i: usize) {
        self.w().set_pick_open(false);
        match self.list.take() {
            Some(ListAct::FolderBank(ids)) => self.fo_bank_chosen(ids, i),
            Some(ListAct::Move(vi, uuid, ids)) => self.move_chosen(vi, uuid, ids, i),
            Some(ListAct::Keyfile(vi, acts)) => self.keyfile_chosen(vi, acts, i),
            #[cfg(any(windows, target_os = "linux"))]
            Some(ListAct::AutoType(h, list)) => { self.nach_rueckfrage(); self.autotype_chosen(h, list, i) }
            #[cfg(not(any(windows, target_os = "linux")))]
            Some(ListAct::AutoType(..)) => self.nach_rueckfrage(),
            None => {}
        }
    }

    fn ed_set_design(&mut self, d: CardDesign) {
        let ed = self.ed.as_mut().unwrap();
        ed.work.design = Some(d);
        ed.dirty = true;
        self.ed_rebuild(false);
        self.ed_tpl_model();
    }

    fn ed_style(&mut self, i: i32) {
        let mut d = self.ed_design();
        d.text_style = if i == 0 { TextStyleKind::Embossed } else { TextStyleKind::Printed };
        self.ed_set_design(d);
    }

    fn ed_template(&mut self, id: &str) {
        let Some(d) = self.tpl.design_by_id(id).cloned() else { return };
        // Wechsel auf ein allgemeines Muster: das Banklogo der bisherigen Karte mitnehmen.
        let d = entwurf::mit_banklogo(d, &self.ed_design());
        self.ed_set_design(d);
    }

    /// Ausweise: Passbild („foto…“) oder Foto der Datenseite („datenseite…“) als verschlüsselter Anhang.
    fn ed_doc_photo(&mut self, kind: &str) {
        let title = self.t(if kind == "page" { "docPagePhoto" } else { "docPortrait" });
        let Some(p) = rfd::FileDialog::new().set_title(title).add_filter(self.t("wlImages"), &["png", "jpg", "jpeg"]).pick_file() else { return };
        let Ok(bytes) = std::fs::read(&p) else { return };
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_else(|| "jpg".into());
        let prefix = if kind == "page" { "datenseite" } else { "foto" };
        let name = format!("{prefix}.{ext}");
        let Some(ed) = self.ed.as_mut() else { return };
        ed.pending.retain(|(n, _)| !n.to_lowercase().starts_with(prefix));
        ed.pending.push((name.clone(), bytes));
        ed.dirty = true;
        self.ed_preview();
        self.snack(self.tf("photoAttached", &[("name", &name)]), None);
    }

    /// „ESTA aus PDF übernehmen“: Angaben eintragen und das PDF verschlüsselt anhängen.
    fn ed_esta_pdf(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("estaPdf")).add_filter("PDF", &["pdf"]).pick_file() else { return };
        match std::fs::read(&p) { Ok(b) => self.ed_esta_bytes(b), Err(_) => self.snack(self.t("estaPdfUnreadable"), None) }
    }

    pub(crate) fn ed_esta_bytes(&mut self, bytes: Vec<u8>) {
        let dauer = self.t("estaDuration");
        let Some(ed) = self.ed.as_mut() else { return };
        let r = esta::aus_pdf(&bytes, ed.work.get("Passport Number").unwrap_or(""), today()).map(|a| a.eintragen(&mut ed.work, &dauer));
        match r {
            Ok(felder) => {
                ed.dirty = true;
                self.ed_attach_datei("ESTA.pdf".into(), bytes);
                let t = self.ed_type();
                let namen: Vec<String> = felder.iter().filter_map(|k| t.field(k)).map(|f| self.field_label(f)).collect();
                self.ed_rebuild(true);
                self.snack(self.tf("estaPdfDone", &[("fields", &namen.join(", "))]), None);
            }
            Err(f) => self.snack(self.t(f.schluessel()), None),
        }
    }

    fn ed_custom_image(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("chooseImage")).add_filter("Bilder", &["png", "jpg", "jpeg", "webp", "gif", "svg"]).pick_file() else { return };
        let Ok(bytes) = std::fs::read(&p) else { return };
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "bild.png".into());
        let ed = self.ed.as_mut().unwrap();
        ed.pending.retain(|(n, _)| *n != name);
        ed.pending.push((name.clone(), bytes));
        let mut d = self.ed_design();
        d.background_image_ref = Some(format!("attachment:{name}"));
        self.ed_set_design(d);
        self.snack(self.tf("imageAttached", &[("name", &name)]), None);
    }

    fn ed_add_field(&mut self) {
        let w = self.w();
        w.set_input_title(ss(self.t("addCustomField")));
        w.set_input_label(ss(self.t("fieldName")));
        w.set_input_value(ss(""));
        w.set_input_error(ss(""));
        w.set_input_with_kind(true);
        w.set_input_with_group(false);
        w.set_input_kinds(smodel(CUSTOM_KINDS.iter().map(|k| self.t(&format!("fieldKind_{k}"))).collect()));
        w.set_input_groups(smodel(FIELD_GROUPS.iter().map(|g| self.t(&format!("group_{g}"))).collect()));
        w.set_input_kind(0);
        w.set_input_group(FIELD_GROUPS.len() as i32 - 1);
        w.set_input_protected(false);
        w.set_input_options(ss(""));
        w.set_input_select_from(CUSTOM_SELECT_FROM as i32);
        w.set_input_open(true);
        self.input = Some(InputAct::EditorField);
    }

    fn input_result(&mut self, ok: bool, value: String) {
        let w = self.w();
        let Some(act) = self.input.take() else { w.set_input_open(false); return };
        if !ok { w.set_input_open(false); return; }
        let name = value.trim().to_string();
        match act {
            InputAct::EditorField | InputAct::TypeField => {
                let existing: HashSet<String> = match act {
                    InputAct::EditorField => { let ed = self.ed.as_ref().unwrap(); all_fields(&ed.work, &self.ed_type()).iter().map(|f| f.key.to_lowercase()).chain(ed.custom.iter().map(|f| f.key.to_lowercase())).collect() }
                    _ => self.te.as_ref().unwrap().fields.iter().map(|f| f.key.to_lowercase()).collect(),
                };
                let err = if name.is_empty() { Some("fieldRequired") }
                    else if existing.contains(&name.to_lowercase()) || INTERNAL_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&name)) { Some("fieldNameTaken") } else { None };
                if let Some(k) = err { w.set_input_error(ss(self.t(k))); self.input = Some(act); return; }
                let kind = CUSTOM_KINDS[w.get_input_kind().clamp(0, CUSTOM_KINDS.len() as i32 - 1) as usize];
                let options = if matches!(kind, "select" | "select_free") { types::parse_options(&w.get_input_options()) } else { vec![] };
                // Eine Auswahlliste ohne Einträge hätte nichts zum Wählen.
                if kind == "select" && options.is_empty() { w.set_input_error(ss(self.t("optionsRequired"))); self.input = Some(act); return; }
                let mut f = FieldDef::custom(&name, kind);
                f.options = options;
                f.custom_label = Some(name.clone());
                f.protected = w.get_input_protected() || kind == "secret" || kind == "password";
                f.group = if matches!(act, InputAct::TypeField) {
                    let te = self.te.as_ref().unwrap();
                    let mut g = te.groups.clone();
                    for x in types::group_order(&te.fields) { if !g.contains(&x) { g.push(x); } }
                    g.get(w.get_input_group().max(0) as usize).cloned().unwrap_or_else(|| "other".into())
                } else { "other".into() };
                w.set_input_open(false);
                if matches!(act, InputAct::EditorField) {
                    let ed = self.ed.as_mut().unwrap();
                    ed.custom.push(f);
                    ed.dirty = true;
                    self.ed_rebuild(true);
                } else {
                    self.te.as_mut().unwrap().fields.push(f);
                    self.te_refresh();
                }
            }
            InputAct::RenameDevice(vi) => { w.set_input_open(false); self.sync_renamed(vi, name); }
            InputAct::TypeOptions(fi) => {
                // Einträge wie angezeigt (übersetzte Bezeichnungen) zurück auf die gespeicherten Werte abbilden.
                let Some(f) = self.te.as_ref().and_then(|te| te.fields.get(fi)).cloned() else { w.set_input_open(false); return };
                let neu: Vec<String> = types::parse_options(&value).into_iter().map(|o| {
                    f.options.iter().find(|x| x.eq_ignore_ascii_case(&o) || self.option_label(&f, x).eq_ignore_ascii_case(&o)).cloned().unwrap_or(o)
                }).collect();
                if f.kind == "select" && neu.is_empty() { w.set_input_error(ss(self.t("optionsRequired"))); self.input = Some(act); return; }
                w.set_input_open(false);
                if let Some(x) = self.te.as_mut().and_then(|te| te.fields.get_mut(fi)) { x.options = neu; }
                self.te_refresh();
            }
        }
    }

    fn ed_remove_field(&mut self, i: usize) {
        let Some(f) = self.ed_field_def(i) else { return };
        let ed = self.ed.as_mut().unwrap();
        ed.custom.retain(|d| d.key != f.key);
        ed.work.set(&f.key, "");
        if f.key == totp::KEY_OTP { ed.totp_row = false; }
        ed.dirty = true;
        self.ed_rebuild(true);
    }

    /// „Zwei-Faktor-Code einrichten“: leere Zeile für das Geheimnis (eintippen, Adresse einfügen oder QR-Code lesen).
    fn ed_totp_add(&mut self) {
        let Some(ed) = self.ed.as_mut() else { return };
        ed.totp_row = true;
        self.ed_rebuild(true);
    }

    /// „Weitere Adresse“: leere Zeile für eine zweite Webadresse desselben Kontos.
    fn ed_address_add(&mut self) {
        let Some(ed) = self.ed.as_mut() else { return };
        ed.work.values.insert(adressen::freies_feld(|k| ed.work.values.contains_key(k)), String::new());
        self.ed_rebuild(true);
    }

    /// QR-Code des Zwei-Faktor-Codes lesen: zuerst ein Bild in der Zwischenablage (Bildschirmausschnitt),
    /// sonst eine Bilddatei wählen.
    /// Gelesenes Zwei-Faktor-Geheimnis ins Feld `otp` des Editors.
    pub(crate) fn ed_totp_set(&mut self, code: &str) {
        let Some(ed) = self.ed.as_mut() else { return };
        ed.work.set(totp::KEY_OTP, code.trim());
        ed.totp_row = true;
        ed.from_qr.insert(totp::KEY_OTP.to_string());
        ed.dirty = true;
        self.ed_rebuild(true);
    }

    fn ed_totp_qr(&mut self) {
        let mut datei = None;
        #[cfg(any(windows, target_os = "linux"))]
        let mut codes: Vec<String> = clip::image_gray().map(|(g, w, h)| wlan::decode_qr_gray_scaled(&g, w, h)).unwrap_or_default();
        #[cfg(not(any(windows, target_os = "linux")))]
        let mut codes: Vec<String> = vec![];
        if !codes.iter().any(|c| c.to_ascii_lowercase().starts_with("otpauth")) {
            let Some(p) = rfd::FileDialog::new().set_title(self.t("qrPickImage")).add_filter(self.t("wlImages"), &["png", "jpg", "jpeg", "webp", "bmp"]).pick_file() else { return };
            codes = match wlan::decode_qr_file(&p) { Ok(c) => c, Err(e) => { self.snack(e, None); return; } };
            datei = Some(p);
        }
        if self.ed.is_none() { return; }
        let Some(code) = codes.iter().find(|c| totp::parse_uri(c).is_some() || totp::einzelkonto(c).is_some()) else {
            let k = if codes.iter().any(|c| totp::is_migration(c)) { "totpMigration" } else { "totpNoQr" };
            self.snack(self.t(k), None);
            return;
        };
        self.ed_totp_set(code);
        match datei {
            // Bildschirmfotos mit dem Geheimnis nicht liegen lassen: Erinnerung mit Knopf „In den Papierkorb“.
            Some(p) => {
                let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.snack(self.tf("screenshotDelete", &[("file", &name)]), Some(SnackAct::TrashFile(vec![p.clone()])));
            }
            None => self.snack(self.t("totpFromClipboard"), None),
        }
    }

    fn ed_generate(&mut self, i: usize) {
        self.gen_target = Some(i);
        self.w().set_gen_open(true);
        self.gen_refresh();
    }

    fn gen_refresh(&mut self) {
        let w = self.w();
        let key = |lvl: usize| ["strength_veryWeak", "strength_weak", "strength_fair", "strength_strong", "strength_veryStrong"][lvl.min(4)];
        if w.get_gen_words() {
            // Passphrase: Stärke aus der Entropie des Verfahrens (log2 der Listenlänge je Wort), nicht aus dem Ergebnis geschätzt.
            let code = i18n::code(self.lang);
            let liste = passphrase::wortliste(&code);
            let o = passphrase::Optionen { woerter: w.get_gen_word_count().round().max(1.0) as usize, trenner: w.get_gen_separator().to_string(),
                                           gross: w.get_gen_capitalize(), ziffer: w.get_gen_digit() };
            let pw = passphrase::erzeugen(liste, &o);
            let bits = passphrase::entropie_bits(liste.len(), o.woerter, o.ziffer);
            let lvl = passphrase::stufe(bits);
            let info = self.tf("generatorListInfo", &[("count", &liste.len().to_string()), ("bits", &passphrase::bits_text(liste.len(), &code))]);
            w.set_gen_strength(ss(format!("{} · {info}", self.tf("strength", &[("level", &format!("{} ({} bit)", self.t(key(lvl)), bits.round()))]))));
            w.set_gen_level(lvl as i32);
            w.set_gen_value(ss(pw));
            return;
        }
        let pw = settings::generate(w.get_gen_length() as usize, w.get_gen_lower(), w.get_gen_upper(), w.get_gen_digits(), w.get_gen_symbols(), w.get_gen_ambiguous()).unwrap_or_default();
        let lvl = settings::strength(&pw);
        w.set_gen_strength(ss(self.tf("strength", &[("level", &format!("{} ({} bit)", self.t(key(lvl)), settings::entropy_bits(&pw).round()))])));
        w.set_gen_level(lvl as i32);
        w.set_gen_value(ss(pw));
    }

    fn gen_apply(&mut self) {
        let w = self.w();
        w.set_gen_open(false);
        let pw = w.get_gen_value().to_string();
        let Some(i) = self.gen_target.take() else { return };
        let Some(f) = self.ed_field_def(i) else { return };
        let ed = self.ed.as_mut().unwrap();
        ed.work.set(&f.key, &pw);
        ed.dirty = true;
        let m = w.get_ed_fields();
        if let Some(mut r) = m.row_data(i) { r.value = ss(&pw); m.set_row_data(i, r); }
        // Neues Modell, damit das Eingabefeld den erzeugten Wert zeigt.
        self.ed_rebuild(true);
    }

    fn ed_save(&mut self) {
        let t = self.ed_type();
        let auto = self.auto_title();
        let dauer = self.t("estaDuration");
        let w = self.w();
        let ed = self.ed.as_mut().unwrap();
        // Vielfliegerkonto: Anmeldeseite des Programms als Webadresse, solange keine eingetragen ist
        if t.id == "frequent_flyer" && ed.work.get("URL").is_none() {
            if let Some(u) = ed.work.get("Program").and_then(crate::vielflieger::login_url) { ed.work.set("URL", &u); }
        }
        for f in t.fields.iter().chain(ed.custom.iter()) {
            if f.kind == "expiry" {
                if let Some(v) = ed.work.get(&f.key).map(String::from) {
                    match templates::normalize_expiry(&v) { Some(n) => ed.work.set(&f.key, &n), None => { w.set_ed_error(ss(self.t_or("invalidExpiry", "MM/JJ"))); return; } }
                }
            }
            if f.kind == "date" {
                if let Some(n) = ed.work.get(&f.key).and_then(|v| normalize_date(v, &f.key)) { ed.work.set(&f.key, &n); }
            }
            // Lücken gehören zur Anzeige, nicht in den gespeicherten Wert (auch bei übernommenen Einträgen)
            if matches!(f.kind.as_str(), "pan" | "iban" | "bic") {
                if let Some(n) = ed.work.get(&f.key).map(|v| klickfeld::reiner_wert(&f.kind, &f.key, v)) { ed.work.set(&f.key, &n); }
            }
        }
        esta::ergaenzen(&mut ed.work, &dauer);
        ed.work.values.retain(|k, v| !adressen::ist_weitere(k) || !v.trim().is_empty());
        let extra = if ed.custom.is_empty() { String::new() } else { serde_json::Value::Array(ed.custom.iter().map(FieldDef::to_json).collect()).to_string() };
        ed.work.set(EXTRA_FIELDS_KEY, &extra);
        let title = w.get_ed_entry_title().trim().to_string();
        ed.work.title = if title.is_empty() { auto } else { title };
        // Neu eingetipptes Zwei-Faktor-Geheimnis als otpauth://-Adresse ablegen (wie KeePassXC); Adressen bleiben.
        if let Some(raw) = ed.work.get(totp::KEY_OTP).map(String::from) {
            let user = ed.work.get("UserName").unwrap_or("").to_string();
            match totp::for_save(&raw, &ed.work.title, &user) {
                Ok(Some(v)) => ed.work.set(totp::KEY_OTP, &v),
                Ok(None) => {}
                Err(()) => { w.set_ed_error(ss(self.t("totpInvalid"))); return; }
            }
        }
        ed.work.modified = chrono::Utc::now().naive_utc();
        let vi = ed.vi;
        let work = ed.work.clone();
        // Kopien: Scheitert das Speichern, bleibt alles im Editor für den nächsten Versuch.
        let (basis, pending, removed) = (ed.basis.clone(), ed.pending.clone(), ed.removed.clone());
        let (bank, manual) = (ed.bank.clone(), ed.bank_manual);
        w.set_ed_saving(true);
        let mut r = self.vaults[vi].v.speichern_ab(&basis, &work);
        for n in removed.iter().filter(|n| !pending.iter().any(|(p, _)| p == *n)) { if r.is_ok() { r = self.vaults[vi].v.remove_attachment(&work.uuid, n); } }
        for (n, b) in pending { if r.is_ok() { r = self.vaults[vi].v.add_attachment(&work.uuid, &n, b); } }
        if let Err(e) = r {
            w.set_ed_saving(false);
            self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None);
            return;
        }
        let pan = templates::digits(work.get("Card Number").unwrap_or(""));
        let mut learned = None;
        // Gemerkt wird nur, was die Liste nicht schon selbst erkennt.
        let land = self.land();
        let erkannt = self.daten.aus_nummer(&pan, &HashMap::new()).and_then(|t| t.bank).map(|b| self.daten.im_land(b, land.as_deref()).id.clone());
        if let (true, Some(b)) = (manual, bank) {
            if pan.len() >= 6 && erkannt.as_deref() != Some(&b) {
                let prefix = pan[..6].to_string();
                if self.vaults[vi].v.learned_bins().get(&prefix) != Some(&b) && self.vaults[vi].v.learn_bin(&prefix, &b).is_ok() {
                    learned = Some(self.tf("bankLearned", &[("prefix", &prefix), ("bank", &self.daten.bank(&b).map(|x| x.kurz().to_string()).unwrap_or(b.clone()))]));
                }
            }
        }
        self.selected = Some((self.vaults[vi].v.path.clone(), work.uuid.clone()));
        self.close_editor();
        self.after_change(vi, Ok(()));
        if let Some(m) = learned { self.snack(m, None); }
    }

    fn ed_cancel(&mut self) {
        let dirty = self.ed.as_ref().is_some_and(|e| e.dirty) || self.w().get_ed_entry_title() != self.ed.as_ref().map(|e| e.title.clone()).unwrap_or_default().as_str();
        if dirty { self.ask(self.t("discardChangesTitle"), self.t("discardChangesText"), self.t("discard"), true, ConfirmAct::Discard); }
        else { self.close_editor(); }
    }

    fn close_editor(&mut self) {
        if let Some(p) = self.ed.take().and_then(|e| e.entwurf) { let _ = std::fs::remove_file(p); }
        let w = self.w();
        w.set_ed_open(false);
        w.set_ed_fields(model(vec![]));
        w.set_ed_templates(model(vec![]));
    }

    // ---- Design-Editor ------------------------------------------------------------------------

    fn de_open(&mut self) {
        let Some(ed) = self.ed.as_ref() else { return };
        let d = self.ed_design();
        let face = self.ed_face(false);
        let logos = self.logos_for(&d, face.network.as_deref());
        let bg = self.background_of(ed.vi, &ed.work.uuid, &d, &ed.pending);
        let logo_names: Vec<String> = self.logo_dir.as_deref().map(logolager::logo_namen).unwrap_or_default();
        // Logo der Bank: aus der Kartennummer/Bankwahl im Editor, sonst aus dem bisherigen Bank-Design.
        let bank_logo = ed.bank.as_deref().map(bank_logo_name).or_else(|| bank_logo_of_design_id(&d.id)).filter(|n| logo_names.contains(n));
        let names: Vec<String> = std::iter::once(self.t("design_logoNone")).chain(logo_names.iter().map(|n| self.logo_label(n))).collect();
        self.de = Some(De { design: d, shape: 0, preview_w: 420.0, face, background: bg, logos, logo_names, bank_logo });
        let w = self.w();
        w.set_de_logos(smodel(names));
        w.set_shape_kinds(smodel(["design_shape_none", "design_shape_curve", "design_shape_diagonal", "design_shape_wave", "design_shape_band", "design_shape_arc", "design_shape_circle", "design_shape_split"].map(|k| self.t(k)).to_vec()));
        w.set_pattern_kinds(smodel(["design_pattern_none", "design_pattern_guilloche", "design_pattern_carbon", "design_pattern_dots", "design_pattern_lines", "design_pattern_waves", "design_pattern_grid", "design_pattern_brushed"].map(|k| self.t(k)).to_vec()));
        w.set_finish_kinds(smodel(["design_finish_matte", "design_finish_gloss", "design_finish_metallic", "design_finish_holographic", "design_finish_plain"].map(|k| self.t(k)).to_vec()));
        w.set_style_kinds(smodel(["design_textStyle_embossed", "design_textStyle_printed"].map(|k| self.t(k)).to_vec()));
        w.set_chip_kinds(smodel(["design_chip_gold", "design_chip_silver", "design_chip_none"].map(|k| self.t(k)).to_vec()));
        w.set_number_kinds(smodel(["design_number_front", "design_number_back", "design_number_none"].map(|k| self.t(k)).to_vec()));
        w.set_orientation_kinds(smodel(["design_orientation_landscape", "design_orientation_portrait"].map(|k| self.t(k)).to_vec()));
        w.set_logo_kinds(smodel(["design_logo_topLeft", "design_logo_topRight", "design_logo_bottomLeft", "design_logo_bottomRight", "design_logo_center"].map(|k| self.t(k)).to_vec()));
        w.set_swatches(model(SWATCHES.iter().map(|c| col(*c)).collect()));
        let tpl: Vec<Tpl> = ed.tpl.iter().map(|(id, name, header, img)| Tpl { id: ss(id), name: ss(name), img: img.clone(), selected: false, header: ss(header) }).collect();
        w.set_de_templates(model(tpl));
        self.de_refresh();
        w.set_de_open(true);
    }

    fn de_refresh(&mut self) {
        let Some(de) = self.de.as_ref() else { return };
        let d = &de.design;
        let layer = d.shapes.get(de.shape);
        let ui = DesignUi {
            c1: col(d.base.colors[0]), c2: col(*d.base.colors.last().unwrap()), gradient: !d.base.is_solid(), angle: d.base.angle as f32,
            shape_index: de.shape as i32, s_kind: layer.map(|l| l.kind.index()).unwrap_or(0), s_color: col(layer.map(|l| l.fill.colors[0]).unwrap_or(0xFF808080)),
            s_position: layer.map(|l| l.position).unwrap_or(0.6) as f32, s_size: layer.map(|l| l.size).unwrap_or(0.5) as f32,
            s_mirror: layer.is_some_and(|l| l.mirror), s_opacity: layer.map(|l| l.opacity).unwrap_or(0.9) as f32,
            p_kind: d.pattern.as_ref().map(|p| p.kind.index()).unwrap_or(0), p_color: col(d.pattern.as_ref().map(|p| p.color).unwrap_or(0xFFFFFFFF)),
            p_opacity: d.pattern.as_ref().map(|p| p.opacity).unwrap_or(0.08) as f32, p_scale: d.pattern.as_ref().map(|p| p.scale).unwrap_or(1.0) as f32,
            finish: d.finish.index(), text_style: d.text_style.index(), text_color: col(d.text_color), chip: d.chip.index(), contactless: d.contactless,
            number: d.number_placement.index(), orientation: d.orientation.index(), logo_pos: d.bank_logo_position.index(),
            logo_index: design_logo_name(d).and_then(|n| de.logo_names.iter().position(|x| *x == n)).map(|i| i as i32 + 1).unwrap_or(0),
            logo_tint: d.logo_tint.is_some(), logo_color: col(d.logo_tint.unwrap_or(0xFFFFFFFF)),
            logo_bank: ss(de.bank_logo.as_deref().filter(|n| design_logo_name(d).as_deref() != Some(*n)).map(|n| self.logo_label(n)).unwrap_or_default()),
        };
        let px = (de.preview_w * self.scale()).round() as f64;
        if let Some(p) = std::env::var_os("CARDFOLD_DEBUG_SVG") {
            let _ = std::fs::write(p, card::design_to_svg(d, &de.face, false, self.style(), &de.logos, de.background.as_deref()));
        }
        let img = card::render(d, &de.face, false, self.style(), &de.logos, de.background.as_deref(), px.max(64.0));
        let w = self.w();
        w.set_de(ui);
        w.set_de_portrait(d.orientation == Orientation::Portrait);
        w.set_de_preview(img);
    }

    fn de_set(&mut self, what: &str, v: f32) {
        let Some(mut de) = self.de.take() else { return };
        de.set(what, v, |d, n| self.logos_for(d, n));
        self.de = Some(de);
        self.de_refresh();
    }

    fn de_pick(&mut self, target: &str) {
        let Some(de) = self.de.as_ref() else { return };
        let c = de.farbe(target);
        self.color_target = target.into();
        let w = self.w();
        w.set_color_hex(ss(format!("#{:06X}", c & 0xFFFFFF)));
        w.set_color_error(ss(""));
        w.set_color_open(true);
    }

    fn color_chosen(&mut self, c: u32) {
        self.w().set_color_open(false);
        let Some(de) = self.de.as_mut() else { return };
        de.farbe_setzen(&self.color_target, c);
        self.de_refresh();
    }

    fn de_export(&mut self) {
        let Some(de) = self.de.as_ref() else { return };
        let name = format!("{}.svg", if de.design.name.is_empty() { self.t("group_card") } else { de.design.name.clone() });
        let Some(p) = rfd::FileDialog::new().set_file_name(&name).add_filter("SVG", &["svg"]).save_file() else { return };
        let svg = card::design_to_svg(&de.design, &Face { masked: true, ..de.face.clone() }, false, self.style(), &de.logos, de.background.as_deref());
        if let Err(e) = std::fs::write(&p, svg) { self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None); }
    }

    fn de_apply(&mut self) {
        let Some(de) = self.de.take() else { return };
        self.w().set_de_open(false);
        self.ed_set_design(de.fertig());
    }

    // ---- Kartentypen -------------------------------------------------------------------------

    fn refresh_types(&mut self) {
        let vi = self.types_vault.min(self.vaults.len() - 1);
        let w = self.w();
        w.set_vault_names(smodel(self.vaults.iter().map(|o| o.v.name()).collect()));
        w.set_types_vault(vi as i32);
        let o = &self.vaults[vi];
        let row = |t: &CardType| TypeRow { id: ss(&t.id), name: ss(self.type_name(t)), icon: ss(type_icon(&t.icon)),
            sub: ss(self.tf("fieldCount", &[("count", &t.fields.len().to_string())])), custom: !t.built_in };
        w.set_types_builtin(model(o.types.iter().filter(|t| t.built_in).map(row).collect()));
        w.set_types_custom(model(o.types.iter().filter(|t| !t.built_in).map(row).collect()));
    }

    fn type_open(&mut self, id: &str, copy: bool) {
        let vi = self.types_vault.min(self.vaults.len() - 1);
        let t = self.vaults[vi].type_of(id);
        let te = if copy {
            Te { vi, id: None, readonly: false, name: self.tf("copyOf", &[("name", &self.type_name(&t))]), icon: t.icon.clone(), show_card: t.show_as_card,
                 payment: t.is_payment_card, default_design: t.default_design_id.clone(), fields: t.fields.clone(),
                 new_tag: t.new_tag.clone().unwrap_or_default(), warn: t.warn_days, groups: types::group_order(&t.fields), from_ed: false }
        } else {
            // Auch eingebaute Typen sind bearbeitbar: gespeichert wird eine überlagernde Fassung im Tresor.
            Te { vi, id: Some(t.id.clone()), readonly: false, name: self.type_name(&t), icon: t.icon.clone(), show_card: t.show_as_card,
                 payment: t.is_payment_card, default_design: t.default_design_id.clone(), fields: t.fields.clone(),
                 new_tag: t.new_tag.clone().unwrap_or_default(), warn: t.warn_days, groups: types::group_order(&t.fields), from_ed: false }
        };
        let title = if te.readonly { self.type_name(&t) } else if te.id.is_some() { self.t("editType") } else { self.t("newType") };
        // Vorlage wie in Flutter: beim Kopieren der Ausgangstyp, sonst „Keine“ (Index 0).
        let tpl = if copy { self.vaults[vi].types.iter().position(|x| x.id == t.id).map(|p| p as i32 + 1).unwrap_or(0) } else { 0 };
        self.te = Some(te);
        self.te_open_dialog(title);
        self.w().set_te_template_index(tpl);
    }

    fn type_new(&mut self) {
        let vi = self.types_vault.min(self.vaults.len() - 1);
        self.te = Some(Te { vi, id: None, readonly: false, name: String::new(), icon: "credit_card".into(), show_card: true, payment: false, default_design: None, fields: vec![],
                            new_tag: String::new(), warn: None, groups: vec!["card".into(), "other".into()], from_ed: false });
        self.te_open_dialog(self.t("newType"));
        self.w().set_te_template_index(0);
    }

    fn te_open_dialog(&mut self, title: String) {
        let w = self.w();
        w.set_te_title(ss(title));
        w.set_te_error(ss(""));
        let vi = self.te.as_ref().unwrap().vi;
        w.set_te_templates(smodel(std::iter::once(self.t("none")).chain(self.vaults[vi].types.iter().map(|t| self.type_name(t))).collect()));
        w.set_te_icons(smodel(TYPE_ICONS.iter().map(|n| self.t_or(&format!("icon_{n}"), n)).collect()));
        w.set_te_kinds(model(self.te_kinds_model()));
        self.te_refresh();
        w.set_te_open(true);
    }

    fn te_refresh(&mut self) {
        let Some(te) = self.te.as_ref() else { return };
        let w = self.w();
        w.set_te_readonly(te.readonly);
        w.set_te_name(ss(&te.name));
        w.set_te_icon(TYPE_ICONS.iter().position(|n| *n == te.icon).map(|i| i as i32).unwrap_or(-1));
        w.set_te_icon_glyph(ss(type_icon(&te.icon)));
        w.set_te_show_card(te.show_card);
        let builtin = te.id.as_deref().is_some_and(|id| types::builtin_type(id).is_some());
        let overridden = builtin && te.id.as_deref().is_some_and(|id| self.vaults[te.vi].v.has_type_override(id));
        w.set_te_can_delete(te.id.is_some() && !te.readonly && (!builtin || overridden));
        w.set_te_delete_label(ss(if builtin { self.t("typeReset") } else { self.t("deleteType") }));
        // Tabelle: Gruppenzeile, dann ihre Felder in der Reihenfolge des Typs.
        let mut rows: Vec<TRow> = vec![];
        let mut groups = te.groups.clone();
        for g in types::group_order(&te.fields) { if !groups.contains(&g) { groups.push(g); } }
        for g in &groups {
            rows.push(TRow { group: true, fi: -1, label: ss(self.group_label(g)), kind: -1, kind_label: ss(""), on_card: false, copy: false, secret: false,
                             custom: !i18n::has(&format!("group_{g}")), is_list: false, options: ss("") });
            for (fi, f) in te.fields.iter().enumerate().filter(|(_, f)| f.group == *g) {
                let k = types::KIND_MENU.iter().position(|(_, k)| *k == f.kind).map(|p| p as i32).unwrap_or(-1);
                let is_list = matches!(f.kind.as_str(), "select" | "select_free");
                let options = f.options.iter().map(|o| self.option_label(f, o)).collect::<Vec<_>>().join(", ");
                let kind_label = if is_list && !f.options.is_empty() { format!("{} ({})", self.kind_label(&f.kind, &f.key), f.options.len()) } else { self.kind_label(&f.kind, &f.key) };
                rows.push(TRow { group: false, fi: fi as i32, label: ss(self.field_label(f)), kind: k, kind_label: ss(kind_label),
                                 on_card: f.show_on_card, copy: f.copy_below(), secret: f.protected, custom: false, is_list, options: ss(options) });
            }
        }
        w.set_te_rows(model(rows));
        w.set_te_tag(ss(i18n::tag_zeigen(&te.new_tag, self.lang)));
        // Vorwarnzeit: „wie Einstellung (…)“ oder eigene
        let probe = te.id.as_deref().map(|id| self.vaults[te.vi].type_of(id)).unwrap_or_else(|| CardType::from_json(&serde_json::json!({"id": "x"})).unwrap());
        let wk = Self::warn_kind(&probe, None);
        let label = |d: i64| if d > 56 { self.tf("warnMonths", &[("n", &((d + 15) / 30).to_string())]) } else { self.tf("warnWeeks", &[("n", &(d / 7).to_string())]) };
        let mut items = vec![self.tf("warnAsSetting", &[("time", &label(self.st.warn_days[wk]))])];
        items.extend(WARN_DAYS.iter().map(|d| label(*d)));
        w.set_te_warn_items(smodel(items));
        w.set_te_warn(te.warn.and_then(|d| WARN_DAYS.iter().position(|x| *x == d)).map(|p| p as i32 + 1).unwrap_or(0));
        let used = te.id.as_deref().map(|id| self.vaults[te.vi].live.iter().filter(|e| !e.in_trash && e.type_id == id).count()).unwrap_or(0);
        w.set_te_info(ss(self.tf("typeAppliesTo", &[("n", &used.to_string()), ("type", &te.name)])));
    }

    fn te_template(&mut self, i: usize) {
        let Some(te) = self.te.as_mut() else { return };
        if i == 0 { te.fields.clear(); self.te_refresh(); return; }
        let Some(src) = self.vaults[te.vi].types.get(i - 1).cloned() else { return };
        te.icon = src.icon.clone();
        te.show_card = src.show_as_card;
        te.payment = src.is_payment_card;
        te.default_design = src.default_design_id.clone();
        te.fields = src.fields.clone();
        te.groups = types::group_order(&te.fields);
        self.te_refresh();
    }

    /// Bezahldienste nach Standort: zuerst die Dienste des Landes, dann was überall genutzt wird
    /// (PayPal, Wise, Revolut), dann die Region, dann der Rest, „Eigener Anbieter“ zuletzt.
    fn provider_order(&self, opts: &[String]) -> Vec<String> {
        let land = self.land().unwrap_or_default().to_uppercase();
        let sprache = i18n::code(self.lang);
        let land_eigen: &[&str] = match land.as_str() {
            "PE" => &["yape", "plin", "bim", "tunki"], "BR" => &["pix", "mercadopago"], "CO" => &["nequi", "daviplata"], "MX" => &["codi", "mercadopago"],
            "AR" | "CL" | "UY" => &["mercadopago"], "ES" => &["bizum"], "PT" => &["mbway"], "CH" => &["twint"], "SE" => &["swish"],
            "NO" | "DK" | "FI" => &["vipps"], "DE" | "FR" | "BE" | "NL" | "LU" | "AT" => &["wero"], "US" => &["zelle", "venmo", "cashapp"],
            "IN" => &["upi"], "CN" => &["alipay", "wechatpay"], _ => if sprache == "es" || sprache.starts_with("es-") || sprache.starts_with("es_") { &["bizum", "mercadopago"] } else { &[] },
        };
        let allgemein = ["paypal", "wise", "revolut"];
        let region: &[&str] = match land.as_str() {
            "PE" | "BR" | "CO" | "MX" | "AR" | "CL" | "UY" | "EC" | "BO" => &["yape", "plin", "bim", "tunki", "pix", "mercadopago", "nequi", "daviplata", "codi"],
            "US" | "CA" => &["zelle", "venmo", "cashapp"],
            "IN" | "CN" => &["upi", "alipay", "wechatpay"],
            _ => &["wero", "bizum", "mbway", "twint", "swish", "vipps"],
        };
        let mut out: Vec<String> = vec![];
        for id in land_eigen.iter().chain(allgemein.iter()).chain(region.iter()) {
            if opts.iter().any(|o| o == id) && !out.iter().any(|o| o == id) { out.push(id.to_string()); }
        }
        for o in opts { if o != "other" && !out.contains(o) { out.push(o.clone()); } }
        if opts.iter().any(|o| o == "other") { out.push("other".into()); }
        out
    }

    /// Dialog „Anbieter wählen“: drei Spalten nach Regionen (eigene Region zuerst), rechts die Felder des Anbieters.
    fn pv_open(&mut self) {
        let Some(ed) = self.ed.as_ref() else { return };
        let cur = ed.work.get("Provider").unwrap_or("").to_string();
        let land = self.land().unwrap_or_default().to_uppercase();
        let opts: Vec<String> = doks::PAYMENT_PROVIDERS.iter().map(|p| p.0.to_string()).collect();
        let order = self.provider_order(&opts);
        // Regionen: die mit dem ersten Dienst der Reihenfolge zuerst
        let mut regions: Vec<(&str, &[&str])> = PROVIDER_REGIONS.to_vec();
        regions.sort_by_key(|(_, ids)| ids.iter().filter_map(|id| order.iter().position(|o| o == id)).min().unwrap_or(99));
        let item = |id: &str| {
            let p = doks::provider(id);
            PvItem { id: ss(id), name: ss(p.map(|p| p.1).unwrap_or(id)), color: slint::Color::from_rgb_u8(((p.map_or(0x777777, |p| p.2) >> 16) & 0xff) as u8, ((p.map_or(0x777777, |p| p.2) >> 8) & 0xff) as u8, (p.map_or(0x777777, |p| p.2) & 0xff) as u8) }
        };
        // Spalte 1: Allgemein genutzte und die des Landes, dann die Regionen auf drei Spalten verteilt
        let mut cols: Vec<PvCol> = vec![];
        let top: Vec<PvItem> = order.iter().take(if land.is_empty() { 3 } else { 5 }).filter(|id| *id != "other").map(|id| item(id)).collect();
        cols.push(PvCol { title: ss(self.t("providersCommon")), items: model(top) });
        for (k, ids) in regions {
            let mut ids: Vec<&str> = ids.to_vec();
            ids.sort_by_key(|id| order.iter().position(|o| o == id).unwrap_or(99));
            cols.push(PvCol { title: ss(self.t(k)), items: model(ids.into_iter().map(item).collect()) });
        }
        cols.push(PvCol { title: ss(self.t("providerOwn")), items: model(vec![PvItem { id: ss("other"), name: ss(self.t("provider_other")), color: slint::Color::from_rgb_u8(0x77, 0x77, 0x77) }]) });
        // auf drei Spalten verteilen, Gruppen bleiben ganz
        let total: usize = cols.iter().map(|c| c.items.row_count() + 2).sum();
        let mut columns: Vec<Vec<PvCol>> = vec![vec![], vec![], vec![]];
        let (mut ci, mut acc) = (0usize, 0usize);
        for c in cols {
            let n = c.items.row_count() + 2;
            if ci < 2 && acc > 0 && acc + n / 2 > (total * (ci + 1)) / 3 { ci += 1; }
            acc += n;
            columns[ci].push(c);
        }
        let w = self.w();
        w.set_pv_cols(model(columns.into_iter().map(|g| PvColumn { groups: model(g) }).collect()));
        self.pv_pick(if cur.is_empty() { order.first().cloned().unwrap_or_default() } else { cur });
        w.set_pv_open(true);
    }

    fn pv_pick(&mut self, id: String) {
        let t = self.ed.as_ref().map(|_| self.ed_type());
        let w = self.w();
        let name = doks::provider(&id).map(|p| p.1.to_string()).unwrap_or_else(|| self.t("provider_other"));
        let mut felder: Vec<String> = vec![];
        if let Some(t) = t {
            for k in provider_fields(&id).iter().chain(["Account Holder", "Receive QR"].iter()) {
                if let Some(f) = t.field(k) { felder.push(self.field_label(f)); }
            }
        }
        w.set_pv_sel(ss(&id));
        w.set_pv_sel_name(ss(name));
        w.set_pv_fields(smodel(felder));
    }

    fn pv_ok(&mut self, qr: bool) {
        let id = self.w().get_pv_sel().to_string();
        self.w().set_pv_open(false);
        let Some(ed) = self.ed.as_mut() else { return };
        ed.work.set("Provider", &id);
        ed.dirty = true;
        self.ed_von_hand("Provider", &id);
        self.ed_rebuild(true);
        self.ed_preview();
        if qr { self.ed_qr_bild("Receive QR"); }
    }

    /// Bezeichnung eines Feldtyps; KeePass-Standardfelder heißen nach ihrer Rolle.
    fn kind_label(&self, kind: &str, key: &str) -> String {
        match (kind, key) {
            (_, "UserName") => self.t("fieldKind_username"),
            (_, "URL") => self.t("fieldKind_url"),
            _ => self.t_or(&format!("fieldKind_{kind}"), kind),
        }
    }

    fn te_kinds_model(&self) -> Vec<KindItem> {
        let mut last = "";
        types::KIND_MENU.iter().map(|(g, k)| {
            let head = if *g != last { last = g; self.t(&format!("kindGroup_{g}")) } else { String::new() };
            KindItem { head: ss(head), label: ss(self.t(&format!("fieldKind_{k}"))), desc: ss(self.t_or(&format!("kindDesc_{k}"), "")) }
        }).collect()
    }

    /// Zeile der Typtabelle (Gruppe oder Feld) umbenannt.
    fn te_label(&mut self, row: usize, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() { return; }
        let Some(r) = self.w().get_te_rows().row_data(row) else { return };
        let gl: Vec<String> = { let te = self.te.as_ref().unwrap(); te.groups.clone() };
        let Some(te) = self.te.as_mut() else { return };
        if r.group {
            // Gruppe: den wievielten Gruppenkopf trifft die Zeile?
            let gi = (0..row).filter(|i| self.w().get_te_rows().row_data(*i).is_some_and(|x| x.group)).count();
            let Some(old) = gl.get(gi).cloned() else { return };
            let te = self.te.as_mut().unwrap();
            for f in te.fields.iter_mut().filter(|f| f.group == old) { f.group = text.clone(); }
            if let Some(g) = te.groups.iter_mut().find(|g| **g == old) { *g = text; }
        } else if let Some(f) = te.fields.get_mut(r.fi as usize) {
            f.custom_label = Some(text);
            f.label_key = None;
        }
        self.te_refresh();
    }

    fn te_kind(&mut self, fi: usize, k: usize) {
        let Some(te) = self.te.as_mut() else { return };
        let Some((_, kind)) = types::KIND_MENU.get(k) else { return };
        let mut ask = false;
        if let Some(f) = te.fields.get_mut(fi) {
            f.kind = kind.to_string();
            if matches!(*kind, "password" | "secret") { f.protected = true; }
            ask = matches!(*kind, "select" | "select_free") && f.options.is_empty();
        }
        self.te_refresh();
        // Neue Auswahlliste: gleich nach den Einträgen fragen.
        if ask { self.te_options(fi); }
    }

    fn te_flag(&mut self, fi: usize, what: &str, on: bool) {
        let Some(te) = self.te.as_mut() else { return };
        if let Some(f) = te.fields.get_mut(fi) {
            match what { "card" => f.show_on_card = on, "copy" => f.copy = Some(on), "secret" => f.protected = on, _ => {} }
        }
        self.te_refresh();
    }

    /// Feld per Griff von Zeile `from` nach Zeile `to` gezogen; es kommt in die Gruppe darüber.
    fn te_drop(&mut self, from: usize, to: usize) {
        let rows: Vec<TRow> = self.w().get_te_rows().iter().collect();
        if from >= rows.len() || rows[from].group || from == to { return; }
        let mut order: Vec<TRow> = rows.clone();
        let r = order.remove(from);
        let to = to.clamp(1, order.len());
        order.insert(to, r);
        let Some(te) = self.te.as_mut() else { return };
        let mut groups = te.groups.clone();
        for g in types::group_order(&te.fields) { if !groups.contains(&g) { groups.push(g); } }
        let mut gi = 0usize;
        let mut cur = groups.first().cloned().unwrap_or_else(|| "other".into());
        let mut fields = vec![];
        for r in &order {
            if r.group { cur = groups.get(gi).cloned().unwrap_or(cur); gi += 1; continue; }
            if let Some(mut f) = te.fields.get(r.fi as usize).cloned() { f.group = cur.clone(); fields.push(f); }
        }
        te.fields = fields;
        te.groups = groups;
        self.te_refresh();
    }

    /// Einträge einer Auswahlliste im Kartentyp festlegen (Komma-getrennt, Reihenfolge wie eingegeben).
    fn te_options(&mut self, fi: usize) {
        let Some(f) = self.te.as_ref().and_then(|te| te.fields.get(fi)).cloned() else { return };
        let w = self.w();
        w.set_input_title(ss(self.tf("optionsTitle", &[("field", &self.field_label(&f))])));
        w.set_input_label(ss(self.t("optionsLabel")));
        w.set_input_value(ss(f.options.iter().map(|o| self.option_label(&f, o)).collect::<Vec<_>>().join(", ")));
        w.set_input_error(ss(""));
        w.set_input_with_kind(false);
        w.set_input_with_group(false);
        w.set_input_open(true);
        self.input = Some(InputAct::TypeOptions(fi));
    }

    fn te_add_group(&mut self) {
        let base = self.t("newGroup");
        let Some(te) = self.te.as_mut() else { return };
        let mut n = 1;
        let mut name = base.clone();
        while te.groups.contains(&name) { n += 1; name = format!("{base} {n}"); }
        te.groups.push(name);
        self.te_refresh();
    }

    fn te_save(&mut self) {
        let Some(te) = self.te.as_ref() else { return };
        // Nicht `te-name` der Oberfläche: Das Getippte steht nur hier.
        let name = te.name.trim().to_string();
        if name.is_empty() { self.w().set_te_error(ss(self.t("fieldRequired"))); return; }
        let id = te.id.clone().unwrap_or_else(|| { let mut b = [0u8; 16]; let _ = getrandom::fill(&mut b); format!("custom.{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>()) });
        // Eingebauter Typ: Kennung bleibt, unveränderter Name bleibt übersetzbar.
        let orig = types::builtin_type(&id);
        let (name_key, custom_name) = match orig {
            Some(b) if self.type_name(b) == name => (b.name_key.clone(), None),
            _ => (None, Some(name)),
        };
        let t = CardType { id, name_key, custom_name, icon: te.icon.clone(), built_in: orig.is_some(), is_payment_card: te.payment, show_as_card: te.show_card,
                           default_design_id: te.default_design.clone(), fields: te.fields.clone(),
                           new_tag: Some(te.new_tag.trim().to_string()).filter(|t| !t.is_empty()), warn_days: te.warn };
        let vi = te.vi;
        let from_ed = te.from_ed;
        let new_id = t.id.clone();
        let r = self.vaults[vi].v.save_type(t);
        // Nicht gespeichert: Der Editor bleibt mit allen Eingaben offen.
        if let Err(e) = &r { self.w().set_te_error(ss(self.tf("saveFailed", &[("error", &e.to_string())]))); return; }
        self.te = None;
        self.w().set_te_open(false);
        let ok = r.is_ok();
        self.after_change(vi, r);
        // „Als eigenen Kartentyp speichern“: der Eintrag im Editor bekommt den neuen Typ, seine Zusatzfelder sind jetzt Typfelder.
        if ok && from_ed && self.ed.is_some() {
            let ed = self.ed.as_mut().unwrap();
            ed.work.type_id = new_id;
            ed.custom.clear();
            ed.dirty = true;
            self.ed_rebuild(true);
            self.ed_preview();
        }
    }

    fn te_delete(&mut self) {
        let Some(te) = self.te.as_ref() else { return };
        let Some(id) = te.id.clone() else { return };
        let vi = te.vi;
        if types::builtin_type(&id).is_some() {
            let name = self.type_name(&self.vaults[vi].type_of(&id));
            self.ask(self.t("typeReset"), self.tf("typeResetConfirm", &[("name", &name)]), self.t("typeReset"), true, ConfirmAct::DeleteType(vi, id));
            return;
        }
        let o = &self.vaults[vi];
        let used = o.live.iter().chain(&o.trash).filter(|e| e.type_id == id).count();
        if used > 0 { self.w().set_te_error(ss(self.tf("typeInUse", &[("count", &used.to_string())]))); return; }
        let name = self.type_name(&o.type_of(&id));
        self.ask(self.t("deleteType"), self.tf("deleteTypeConfirm", &[("name", &name)]), self.t("delete"), true, ConfirmAct::DeleteType(vi, id));
    }

    // ---- Einstellungen und Hauptpasswort --------------------------------------------------------

    fn refresh_settings(&mut self) {
        let w = self.w();
        // Menü: „Wie das System“, dann jede Sprache in ihrem eigenen Namen.
        let lang = self.st.locale.as_deref().and_then(i18n::index).map_or(0, |i| i + 1);
        let mut items = vec![self.t("languageSystem")];
        items.extend(i18n::namen());
        w.set_st_lang_items(smodel(items));
        w.set_st_lang(lang as i32);
        w.set_st_wappen(wappen::anzahl(&wappen_dir()) as i32);
        w.set_st_wappen_stand(ss(wappen::kodes(&wappen_dir()).join(" · ")));
        w.set_st_text(match self.st.global_embossed { None => 0, Some(true) => 1, Some(false) => 2 });
        w.set_st_idle(IDLE_SECS.iter().position(|s| *s == self.st.idle_secs).unwrap_or(2) as i32);
        w.set_st_bg(BG_SECS.iter().position(|s| *s == self.st.background_secs).unwrap_or(4) as i32);
        w.set_st_clip(CLIP_SECS.iter().position(|s| *s == self.st.clipboard_secs).unwrap_or(2) as i32);
        w.set_st_reminder(self.st.reminder_enabled);
        w.set_st_ruhe_items(smodel(["browserStayLock", "browserStayScreen", "browserStayQuit"].iter().map(|k| self.t(k)).collect()));
        w.set_st_ruhe(self.st.browser_ruhe as i32);
        w.set_st_clip_once(self.st.clipboard_once);
        w.set_ui_theme(self.st.theme as i32);
        w.set_list_icons(self.st.list_icons);
        w.set_list_thumbs(self.st.list_thumbs);
        w.set_icons_large(self.st.icons_large);
        w.set_detail_compact(self.st.detail_compact);
        w.set_st_backup(ss(self.st.second_backup.clone().unwrap_or_default()));
        w.set_st_idle_items(smodel(IDLE_SECS.iter().map(|s| self.duration_label(*s)).collect()));
        w.set_st_bg_items(smodel(BG_SECS.iter().map(|s| self.duration_label(*s)).collect()));
        w.set_st_warn_items(smodel(WARN_DAYS.iter().map(|d| match *d { d if d > 56 => self.tf("warnMonths", &[("n", &((d + 15) / 30).to_string())]), d => self.tf("warnWeeks", &[("n", &(d / 7).to_string())]) }).collect()));
        w.set_st_warn(model(self.st.warn_days.iter().map(|d| WARN_DAYS.iter().position(|x| x == d).unwrap_or(4) as i32).collect()));
        w.set_st_discreet_items(smodel(DISCREET_SECS.iter().map(|s| if *s == 0 { self.t("never") } else { self.duration_label(*s) }).collect()));
        w.set_st_discreet(DISCREET_SECS.iter().position(|x| *x == self.st.discreet_secs).unwrap_or(1) as i32);
        w.set_mask_zero(self.st.mask_zero);
        w.set_st_tray(self.st.tray);
        w.set_st_tray_da(self.symbol_geht());
        w.set_st_archive_silent(self.st.archive_silent);
        w.set_st_unlock_notice(self.st.unlock_notice);
        w.set_st_notify_locked(self.st.notify_locked);
        w.set_st_notify_names(self.st.notify_names);
        w.set_st_clip_items(smodel(CLIP_SECS.iter().map(|s| if *s == NEVER { self.t("clipForgetOnly") } else { self.duration_label(*s) }).collect()));
        w.set_vault_names(smodel(self.vaults.iter().map(|o| o.v.name()).collect()));
        w.set_hello_available(self.hello_available);
        w.set_st_hello(model(self.vaults.iter().map(|o| hello_enabled(&o.v.path)).collect()));
        self.refresh_bankdaten_settings();
        self.up_anzeigen();
    }

    fn st_changed(&mut self, what: &str, i: i32) {
        let i = i.max(0) as usize;
        match what {
            "lang" => {
                self.st.locale = i.checked_sub(1).filter(|k| *k < i18n::anzahl()).map(i18n::code);
                self.sprache_setzen(self.st.lang_index());
            }
            "text" => { self.st.global_embossed = [None, Some(true), Some(false)][i.min(2)]; self.cache.clear(); }
            "idle" => self.st.idle_secs = IDLE_SECS[i.min(IDLE_SECS.len() - 1)],
            "bg" => self.st.background_secs = BG_SECS[i.min(BG_SECS.len() - 1)],
            "clip" => self.st.clipboard_secs = CLIP_SECS[i.min(CLIP_SECS.len() - 1)],
            w if w.starts_with("warn") => { let k: usize = w[4..].parse().unwrap_or(3); self.st.warn_days[k.min(6)] = WARN_DAYS[i.min(WARN_DAYS.len() - 1)]; }
            "theme" => self.st.theme = i.min(2),
            "discreet" => self.st.discreet_secs = DISCREET_SECS[i.min(DISCREET_SECS.len() - 1)],
            "tray" => self.st.tray = i == 1,
            "maskzero" => { self.st.mask_zero = i == 1; self.cache.clear(); }
            "archsilent" => self.st.archive_silent = i == 1,
            "unlocknote" => self.st.unlock_notice = i == 1,
            "notifylocked" => self.st.notify_locked = i == 1,
            "notifynames" => self.st.notify_names = i == 1,
            "icons" => { self.st.list_icons = i < 2; self.st.list_thumbs = i == 0; }
            "iconsize" => { self.st.icons_large = i == 1; }
            "detail" => self.st.detail_compact = i == 0,
            "cliponce" => self.st.clipboard_once = i == 1,
            "land" => self.land_gewaehlt(i),
            "browser" => { self.br_toggle(i == 1); return; }
            "browserruhe" => self.st.browser_ruhe = i.min(2) as u8,
            "reminder" => self.st.reminder_enabled = i == 1,
            _ => {}
        }
        self.st.save();
        if what == "lang" || what == "text" || what == "iconsize" || what == "maskzero" || what == "archsilent" || what.starts_with("warn") { self.refresh_all(); } else { self.refresh_settings(); }
    }

    /// Sprache umschalten: Rust-Texte, Kleingedrucktes der Karten und Slint (über -1, damit Slint auch nach
    /// dem Nachladen von Texten derselben Sprache neu auswertet).
    fn sprache_setzen(&mut self, lang: usize) {
        self.lang = lang;
        self.w().set_build_info(build_info(lang).into());
        i18n::SPRACHE.store(lang, std::sync::atomic::Ordering::Relaxed);
        let w = self.w();
        let l = w.global::<L>();
        l.set_lang(-1);
        l.set_lang(lang as i32);
    }

    /// „Sprachdatei laden …“: ARB-Datei prüfen, in den Datenordner (`sprachen`) übernehmen und auf die Sprache umschalten.
    fn st_lang_load(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("langLoad")).add_filter(self.t("langFileFilter"), &["arb", "json"]).pick_file() else { return };
        let text = match std::fs::metadata(&p) {
            Ok(m) if m.len() as usize > i18n::MAX_BYTES => Err(i18n::Fehler::neu("langErrTooLarge", format!("{} KB", i18n::MAX_BYTES / 1024))),
            _ => std::fs::read_to_string(&p).map_err(|e| i18n::Fehler::neu("langErrRead", e.to_string())),
        };
        match text.and_then(|t| i18n::laden_und_merken(&t, &settings::config_dir().join(i18n::ORDNER))) {
            Ok((i, n)) => {
                self.st.locale = Some(i18n::code(i));
                self.st.save();
                self.sprache_setzen(i);
                self.refresh_all();
                let name = i18n::namen().get(i).cloned().unwrap_or_default();
                self.snack(self.tf("langLoaded", &[("name", &name), ("count", &n.to_string())]), None);
            }
            Err(e) => self.snack(e.text(self.lang), None),
        }
    }

    /// Sammel-SVG mit einer Ebene je Land in den Datenordner übernehmen (im Hintergrund).
    fn st_wappen_import(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("wappenImport")).add_filter("SVG", &["svg", "svgz"]).pick_files() else { return };
        self.wappen_uebernehmen(p);
    }

    /// Wappendateien im Hintergrund übernehmen (Sammeldatei oder einzelne Wappen aus der Werkstatt).
    pub(crate) fn wappen_uebernehmen(&mut self, dateien: Vec<PathBuf>) {
        self.w().set_st_wappen_laeuft(true);
        self.snack(self.t("wappenRunning"), None);
        std::thread::spawn(move || {
            let (mut n, mut fehler) = (0, vec![]);
            for p in dateien {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let r = match std::fs::metadata(&p) {
                    Ok(m) if m.len() > wappen::MAX_BYTES => Err(i18n::Fehler::neu("wappenErrTooLarge", "")),
                    _ => std::fs::read(&p).map_err(|e| i18n::Fehler::neu("wappenErrRead", e.to_string())).and_then(|b| wappen::importieren(&name, &b, &wappen_dir())),
                };
                match r { Ok(k) => n += k, Err(e) => fehler.push((name, e)) }
            }
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| {
                a.w().set_st_wappen_laeuft(false);
                let mut text: Vec<String> = fehler.into_iter().map(|(name, e)| format!("{name}: {}", e.text(a.lang))).collect();
                if n > 0 { text.insert(0, a.tf("wappenCount", &[("count", &n.to_string())])); }
                a.wappen_neu(text.join("\n"));
            }));
        });
    }

    fn st_wappen_remove(&mut self) {
        wappen::entfernen(&wappen_dir());
        let text = self.tf("wappenCount", &[("count", "0")]);
        self.wappen_neu(text);
    }

    fn wappen_neu(&mut self, meldung: String) {
        self.cache.clear();
        self.refresh_all();
        self.refresh_settings();
        self.snack(meldung, None);
    }

    /// „Vorlage zum Übersetzen speichern …“: alle Schlüssel mit englischem und deutschem Text als ARB.
    fn st_lang_template(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("langTemplate")).set_file_name("cardfold-vorlage.arb").add_filter(self.t("langFileFilter"), &["arb"]).save_file() else { return };
        match std::fs::write(&p, i18n::vorlage()) {
            Ok(()) => self.snack(self.tf("langTemplateSaved", &[("path", &p.display().to_string())]), None),
            Err(e) => self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None),
        }
    }

    fn st_choose_backup(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("secondBackupDir")).pick_folder() else { return };
        let s = p.to_string_lossy().to_string();
        if is_cloud_path(&s) { self.snack(self.t("cloudWarning"), None); return; }
        self.st.second_backup = Some(s.clone());
        *vault::secondary_backup_dir().lock().unwrap() = Some(s);
        self.st.save();
        self.refresh_settings();
    }

    fn st_remove_backup(&mut self) {
        self.st.second_backup = None;
        *vault::secondary_backup_dir().lock().unwrap() = None;
        self.st.save();
        self.refresh_settings();
    }

    /// Passwortfrage eines offenen Tresors neu ansetzen: nach bewiesenem Passwort später, sonst von vorn.
    fn reminder(&mut self, vi: usize, bestanden: bool) {
        let p = self.vaults[vi].v.path.to_string_lossy().to_string();
        self.st.reminder_set(&p, bestanden, now_ms());
    }

    fn open_pw(&mut self, vi: usize, mode: &str) {
        if vi >= self.vaults.len() { return; }
        self.pw_vault = vi;
        let w = self.w();
        let name = self.vaults[vi].v.name();
        let (title, text) = match mode {
            "remind" => (self.t("reminderTitle"), self.tf("reminderText", &[("vault", &name)])),
            "reset" => (self.t("setNewPasswordTitle"), self.t("setNewPasswordText")),
            _ => (self.t("changeMasterPassword"), name),
        };
        w.set_pw_title(ss(title));
        w.set_pw_text(ss(text));
        w.set_pw_error(ss(""));
        w.set_pw_ok(ss(""));
        clear_pw(&w); w.set_pw_mode(ss(mode));
    }

    fn pw_submit(&mut self, a: String, b: String, c: String) {
        let w = self.w();
        let mode = w.get_pw_mode().to_string();
        let vi = self.pw_vault;
        if vi >= self.vaults.len() { clear_pw(&w); w.set_pw_mode(ss("")); return; }
        if mode == "remind" {
            if a.is_empty() { return; }
            if self.vaults[vi].v.verify_password(&a) {
                self.reminder(vi, true);
                clear_pw(&w); w.set_pw_mode(ss(""));
                self.snack(self.t("reminderCorrect"), None);
                self.entwurf_anbieten(vi);
            } else { w.set_pw_error(ss(self.t("reminderWrong"))); }
            return;
        }
        if mode == "change" && !self.vaults[vi].v.verify_password(&a) { w.set_pw_error(ss(self.t("wrongPassword"))); return; }
        if b.chars().count() < MIN_PW { w.set_pw_error(ss(self.tf("passwordTooShort", &[("min", &MIN_PW.to_string())]))); return; }
        if b != c { w.set_pw_error(ss(self.t("passwordsDoNotMatch"))); return; }
        match self.vaults[vi].v.change_password(&b) {
            Ok(()) => {
                clear_pw(&w); w.set_pw_mode(ss("")); self.reminder(vi, false);
                // Das per Hello gespeicherte Passwort ist jetzt veraltet.
                let p = self.vaults[vi].v.path.clone();
                if hello_enabled(&p) {
                    #[cfg(windows)] hello::disable(&p);
                    self.snack(self.t("helloPwChanged"), None);
                    self.refresh_settings();
                } else { self.snack(self.t("passwordChanged"), None); }
            }
            Err(e) => w.set_pw_error(ss(self.tf("saveFailed", &[("error", &e.to_string())]))),
        }
    }

    fn pw_cancel(&mut self) {
        let w = self.w();
        let erinnert = w.get_pw_mode() == "remind" && self.pw_vault < self.vaults.len();
        if erinnert { self.reminder(self.pw_vault, false); }
        clear_pw(&w); w.set_pw_mode(ss(""));
        if erinnert { self.entwurf_anbieten(self.pw_vault); }
    }

    // ---- Sperre ---------------------------------------------------------------------------

    fn tick(&mut self) {
        self.ruhe_tick(screen_locked());
        // Nur für die Auto-Type-Auswahl nach vorn geholt und dort abgebrochen: wieder weg.
        if self.nur_frage && matches!(self.list, Some(ListAct::AutoType(..))) && !self.w().get_pick_open() { self.list = None; self.nach_rueckfrage(); }
        self.br_tick();
        self.sync_tick();
        self.up_tick();
        if let Some(issue) = vault::take_second_issue() { self.snack(issue, None); }
        if let Some(e) = Settings::fehler() { self.snack(self.tf("settingsNotSaved", &[("error", &e)]), None); }
        if self.fx_export.as_ref().is_some_and(|(_, t)| t.elapsed() >= import_ui::FX_EXPORT_LIFETIME) { self.fx_wipe(true); }
        // Kopie „bis zum ersten Einfügen“ wurde eingefügt (oder ersetzt): Hinweis weg.
        #[cfg(any(windows, target_os = "linux"))]
        if clip::take_done() && self.clip_once {
            self.clip_timer.stop();
            self.clip_value = None;
            self.w().set_clip_note(ss(""));
        }
        if self.vaults.is_empty() { self.pw_feld_tick(); return; }
        // Leerlauf zählt frühestens ab dem Entsperren, sonst sperrt eine lange Pause davor sofort wieder.
        let idle = idle_secs().min(self.opened_at.elapsed().as_secs());
        if idle >= self.st.idle_secs { self.lock(); return; }
        self.discreet_tick();
        self.totp_uhr();
        let hidden = self.versteckt || self.w().window().is_minimized() || screen_locked();
        if hidden {
            let since = *self.hidden_since.get_or_insert_with(Instant::now);
            if since.elapsed().as_secs() >= self.st.background_secs { self.hidden_since = None; self.lock(); }
        } else { self.hidden_since = None; }
    }

    /// Kein Tresor offen: ein getipptes, nicht abgeschicktes Hauptpasswort nach denselben Fristen aus dem Feld nehmen.
    fn pw_feld_tick(&mut self) {
        let w = self.w();
        let weg = if self.versteckt || w.window().is_minimized() || screen_locked() {
            self.hidden_since.get_or_insert_with(Instant::now).elapsed().as_secs() >= self.st.background_secs
        } else { self.hidden_since = None; false };
        let faellig = weg || idle_secs() >= self.st.idle_secs;
        if faellig && !self.pw_geleert { w.set_unlock_leeren(w.get_unlock_leeren().wrapping_add(1)); }
        self.pw_geleert = faellig;
    }

    /// Zwei-Faktor-Code der Detailansicht nachführen: Restzeit jede Sekunde, der Code beim Wechsel.
    fn totp_uhr(&mut self) {
        let w = self.w();
        let g = w.global::<Otp>();
        let Some(tp) = self.d_totp.as_ref() else { g.set_left(0); return };
        g.set_period(tp.period as i32);
        g.set_left(tp.remaining() as i32);
        g.set_left_text(ss(self.tf("durationSeconds", &[("n", &tp.remaining().to_string())])));
        let code = ss(totp::group(&tp.code()));
        let m = w.get_d_fields();
        if let Some(i) = (0..m.row_count()).find(|&i| m.row_data(i).is_some_and(|r| r.kind == "totp")) {
            let mut r = m.row_data(i).unwrap();
            if r.value != code { r.value = code; m.set_row_data(i, r); }
        }
    }

    fn tile_width(&mut self, w: f32) {
        // In 24-px-Stufen rendern; dazwischen skaliert Slint das Bild.
        let b = ((w / 24.0).ceil() * 24.0).max(48.0);
        if (b - self.tile_w).abs() < 0.5 { return; }
        self.tile_w = b;
        if !self.vaults.is_empty() && self.w().get_content() == "entries" {
            let (cards, _) = self.build_tiles();
            self.tiles.set_vec(cards);
        }
    }
}

fn parse_key(k: &str) -> (usize, String) {
    let (a, b) = k.split_once("::").unwrap_or(("0", k));
    (a.parse().unwrap_or(0), b.to_string())
}

/// Land einer Bank für Überschriften (eingebaute Länder übersetzt, sonst das Kürzel).
fn country_code_key(code: &str) -> Option<String> {
    match code.to_uppercase().as_str() {
        "" => Some("design_unknownCountry".into()),
        "UK" => Some("design_country_GB".into()),
        c => { let k = format!("design_country_{c}"); i18n::has(&k).then_some(k) }
    }
}

/// Felder des Typs, eigene Zusatzfelder und übrige Werte ohne Definition.
fn all_fields(e: &Entry, t: &CardType) -> Vec<FieldDef> {
    let mut out = t.fields.clone();
    let mut known: HashSet<String> = t.fields.iter().map(|f| f.key.clone()).collect();
    for f in parse_extra_fields(e.values.get(EXTRA_FIELDS_KEY).map(String::as_str)) { if known.insert(f.key.clone()) { out.push(f); } }
    let mut rest: Vec<&String> = e.values.keys().filter(|k| !INTERNAL_KEYS.contains(&k.as_str()) && !known.contains(*k) && !types::hidden_field(k)).collect();
    rest.sort();
    for k in rest { out.push(types::orphan_field_of(k, e.protected.contains(k))); }
    out
}

/// Zeichnet Cardfold diesen Typ selbst (Ausweise, WLAN, Allzweck, Bezahldienste, Konto-Karte mit GiroCode)
/// statt als Bankkarte mit Design?
pub(crate) fn sonderkarte(type_id: &str) -> bool { doks::is_special(type_id) || type_id == "bank_account" }

/// Kartenbild hochkant? Sonderkarten sind quer, außer der App-Code-Karte; sonst entscheidet das Design.
pub(crate) fn hochkant_bild(e: &Entry, t: &CardType, d: &CardDesign, back: bool) -> bool {
    if codekarte::ist_codekarte(&t.id) { return codekarte::hochkant(e, t); }
    !sonderkarte(&t.id) && d.side_orientation(back) == Orientation::Portrait
}

fn forget_once() {
    #[cfg(any(windows, target_os = "linux"))]
    clip::forget();
}

fn clip_setzen(text: &str) -> Result<(), arboard::Error> {
    #[cfg(target_os = "linux")] { clip::setzen(text) }
    #[cfg(not(target_os = "linux"))] { arboard::Clipboard::new()?.set_text(text) }
}

/// Zwischenablage leeren, falls dort noch genau dieser Wert liegt (fremde Kopien bleiben).
fn clear_clip_if(value: &str) {
    #[cfg(target_os = "linux")]
    let _ = clip::mit(|c| { if c.get_text().ok().as_deref() == Some(value) { c.clear()?; } Ok(()) });
    #[cfg(not(target_os = "linux"))]
    if let Ok(mut c) = arboard::Clipboard::new() {
        if c.get_text().ok().as_deref() == Some(value) { let _ = c.set_text(String::new()); let _ = c.clear(); }
    }
}

/// Unter Wayland darf ein Programm nicht in fremde Fenster tippen.
fn autotype_geht() -> bool {
    #[cfg(target_os = "linux")] { autotype::verfuegbar() }
    #[cfg(not(target_os = "linux"))] { cfg!(windows) }
}

/// Ordner der selbst importierten Wappen (bleibt bei Updates erhalten).
fn wappen_dir() -> PathBuf { settings::config_dir().join("wappen") }

fn logo_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CARDFOLD_LOGOS").map(PathBuf::from).filter(|p| p.is_dir()) { return Some(p); }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if let Some(p) = [dir.join("logos"), dir.join("../../../cardfold/assets/brand/logos")].into_iter().find(|p| p.is_dir()) { return Some(p); }
    // Sonst die eingebauten Logos; ausgepackt wird nur, was eine Karte zeigt.
    let out = datenort::cache_dir().join(format!("logos-{}", env!("CARGO_PKG_VERSION")));
    // Importierte Logos (Einstellungen → Daten) gehen den eingebauten vor.
    datenpaket::logos_bereitstellen(embedded_logos::LOGOS, &datenort::config_dir(), &out).ok()?;
    Some(out)
}

pub(crate) mod embedded_logos { include!(concat!(env!("OUT_DIR"), "/logos.rs")); }

/// Liegt das Fensterrechteck zu einem nennenswerten Teil auf dem sichtbaren Desktop (alle Bildschirme)?
fn window_visible(x: i64, y: i64, w: i64, h: i64) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};
        let (vx, vy, vw, vh) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN) as i64, GetSystemMetrics(SM_YVIRTUALSCREEN) as i64, GetSystemMetrics(SM_CXVIRTUALSCREEN) as i64, GetSystemMetrics(SM_CYVIRTUALSCREEN) as i64) };
        let ix = (x + w).min(vx + vw) - x.max(vx);
        let iy = (y + h).min(vy + vh) - y.max(vy);
        // Titelleiste muss erreichbar sein: oben innerhalb, mindestens 200 × 100 Pixel sichtbar.
        ix >= 200 && iy >= 100 && y >= vy && y < vy + vh - 50
    }
    #[cfg(not(windows))]
    { let _ = (x, y, w, h); true }
}

/// Größe und Lage so anpassen, dass das Fenster ganz in den freien Bereich `frei` (links, oben, rechts, unten) passt.
/// `titel`: Höhe der Titelleiste, die zur Innengröße hinzukommt.
#[cfg(any(windows, test))]
fn einpassen(x: i32, y: i32, b: i32, h: i32, titel: i32, frei: [i32; 4]) -> [i32; 4] {
    let (b, h) = (b.min(frei[2] - frei[0]), h.min(frei[3] - frei[1] - titel));
    [x.min(frei[2] - b).max(frei[0]), y.min(frei[3] - h - titel).max(frei[1]), b, h]
}

/// Beim ersten Start: Auf kleinen Bildschirmen ragte das Fenster sonst rechts und unten hinaus. true = passt; kurz nach
/// dem Start gibt es das Fenster noch nicht, und eine Änderung wirkt erst danach, deshalb noch einmal aufrufen.
#[cfg(windows)]
fn auf_den_bildschirm(w: &AppWindow) -> bool {
    use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST}};
    let win = w.window();
    if win.is_maximized() || win.is_minimized() { return true; }
    let (p, g) = (win.position(), win.size());
    if g.width < 200 || g.height < 200 { return false; }
    // Die Lage zählt ab dem unsichtbaren Rand, den Windows links, rechts und unten um das Fenster legt.
    let rand = (8.0 * win.scale_factor()) as i32;
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..unsafe { std::mem::zeroed() } };
    if unsafe { GetMonitorInfoW(MonitorFromPoint(POINT { x: p.x, y: p.y }, MONITOR_DEFAULTTONEAREST), &mut mi) } == 0 { return true; }
    let f = mi.rcWork;
    let neu = einpassen(p.x + rand, p.y, g.width as i32, g.height as i32, (32.0 * win.scale_factor()) as i32, [f.left, f.top, f.right, f.bottom]);
    if neu == [p.x + rand, p.y, g.width as i32, g.height as i32] || neu[2] < 200 || neu[3] < 200 { return true; }
    win.set_size(slint::PhysicalSize::new(neu[2] as u32, neu[3] as u32));
    win.set_position(slint::PhysicalPosition::new(neu[0] - rand, neu[1]));
    false
}

/// Gemerkte Lage auf das Fenster übertragen. Gibt es sie nicht (gleich maximiert gestartet) oder liegt sie auf einem
/// inzwischen abgezogenen Bildschirm, steht das Fenster in üblicher Größe auf dem Hauptbildschirm.
fn lage_setzen(w: &AppWindow, [x, y, b, h, max]: [i64; 5]) {
    let (win, m) = (w.window(), w.window().scale_factor() as f64);
    let gut = b >= 400 && h >= 300 && window_visible(x, y, b, h);
    let [x, y, b, h] = if gut { [x, y, b, h] } else { [60.0, 40.0, 1200.0, 680.0].map(|z: f64| (z * m) as i64) };
    win.set_position(slint::PhysicalPosition::new(x as i32, y as i32));
    win.set_size(slint::PhysicalSize::new(b as u32, h as u32));
    // Slint merkt sich „maximiert“ über das Verstecken hinweg und gäbe es dem neuen Fenster sonst nicht weiter.
    win.set_maximized(false);
    win.set_maximized(max == 1);
}

/// Panik (auch in Hintergrundfäden) mit Ort und Zeit in „absturz.txt“ festhalten; Werte aus dem Tresor stehen nicht darin.
fn absturz_protokoll(dir: PathBuf) {
    let vorher = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let ort = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let text = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let faden = std::thread::current().name().unwrap_or("?").to_string();
        let zeile = format!("{} Version {} · Faden {faden} · {ort} · {text}\n", chrono::Local::now().format("%d.%m.%Y %H:%M:%S"), env!("CARGO_PKG_VERSION"));
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("absturz.txt")) { use std::io::Write; let _ = f.write_all(zeile.as_bytes()); }
        vorher(info);
    }));
}

fn main() {
    // Aufruf durch die Deinstallation: Spuren entfernen, kein Fenster.
    #[cfg(windows)]
    if std::env::args_os().nth(1).is_some_and(|a| a == "--aufraeumen") { aufraeumen::run(); return; }
    absturz_protokoll(settings::config_dir());
    // „Öffnen mit“: Tresorpfad als Startargument. Läuft Cardfold schon, übernimmt das vorhandene Fenster.
    let datei = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.is_file()).map(|p| std::path::absolute(&p).unwrap_or(p));
    if !instanz::anmelden(&settings::config_dir(), datei.as_deref(), |p| { let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.gerufen(p))); }) { return; }
    std::thread::spawn(eigenes_netz::nach_absturz);
    update::reste_entfernen();
    let t0 = Instant::now();
    // Reste eines früheren Notfallblatts (z. B. nach Absturz) aus dem Temp-Ordner entfernen.
    if let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("Cardfold Notfallblatt ") && n.ends_with(".html") { let _ = import::wipe_file(&e.path()); }
        }
    }
    // Nachgeladene Sprachen vor der Sprachwahl laden (ungültige Dateien werden übergangen).
    for (datei, r) in i18n::ordner_laden(&settings::config_dir().join(i18n::ORDNER)) {
        if let Err(e) = r { eprintln!("Sprachdatei {datei} übergangen: {}", e.text(0)); }
    }
    let st = Settings::load();
    *vault::secondary_backup_dir().lock().unwrap() = st.second_backup.clone();
    let w = AppWindow::new().expect("Fenster");
    w.set_auf_windows(cfg!(windows));
    let lang = st.lang_index();
    w.set_build_info(build_info(lang).into());
    i18n::SPRACHE.store(lang, std::sync::atomic::Ordering::Relaxed);
    w.global::<L>().on_tr(|k, l| ss(i18n::tr(&k, l.max(0) as usize)));
    w.global::<L>().set_lang(lang as i32);
    w.set_version(ss(env!("CARGO_PKG_VERSION")));
    let tiles = Rc::new(VecModel::<Tile>::default());
    let rows = Rc::new(VecModel::<Tile>::default());
    w.set_nav_collapsed(st.nav_collapsed);
    w.set_list_icons(st.list_icons);
    w.set_list_thumbs(st.list_thumbs);
    w.set_icons_large(st.icons_large);
    w.set_tiles(ModelRc::from(tiles.clone()));
    w.set_rows(ModelRc::from(rows.clone()));
    let (daten, daten_bisher) = bankdaten_ui::starten();
    let app = App {
        daten, daten_bisher, up: Default::default(), wahl: None,
        w: w.as_weak(), st, lang, tpl: Templates::load_mit(&datenpaket::designs(embedded_logos::DESIGNS, &datenort::config_dir())), logo_dir: { let _ = doks::WAPPEN_DIR.set(wappen_dir()); logo_dir().inspect(|d| { let _ = doks::LOGO_DIR.set(d.clone()); }) }, vaults: vec![], target: Target::Settings, nav_acts: vec![], nav_sub_acts: vec![], query: String::new(),
        items: vec![], selected: None, back: false, detail_back: false, revealed: HashSet::new(), detail_copy: vec![], d_totp: None, tile_w: 312.0, cache: HashMap::new(),
        tiles, rows, unlock_path: None, hello_available: false, nv_folder: None, ed: None, de: None, color_target: String::new(), te: None, types_vault: 0, confirm: None,
        input: None, list: None, fo: None, ed_folder_ids: vec![], gen_target: None, pw_vault: 0, snack_act: None, snack_timer: Timer::default(), clip_timer: Timer::default(), clip_value: None, clip_once: false, hidden_since: None, pw_geleert: false, opened_at: Instant::now(),
        sync: Default::default(),
        sicherung_gemeldet: false, ruhend: vec![], ruhe_ab: None, infobereich: None, versteckt: false, lage: Default::default(), nur_frage: false, br_wartend: None, spaeter: vec![], te_merk: None, im: None, ga: None, cam: None, im_vi: 0, ed_type_map: vec![], cats_vi: 0, fx_export: None,
    };
    let s = Rc::new(RefCell::new(app));
    APP.with(|a| *a.borrow_mut() = Some(Rc::downgrade(&s)));
    s.borrow_mut().refresh_recent();

    macro_rules! on {
        ($name:ident, |$($arg:ident),*| $body:expr) => {
            w.$name(move |$($arg),*| { if std::env::var_os("CARDFOLD_DEBUG").is_some() { eprintln!("cb {}", stringify!($name)); } #[cfg(target_os = "linux")] linux::bedient(); with_app(move |a| { let _ = &a; $body(a) }); });
        };
    }
    on!(on_open_recent, |i| |a: &mut App| a.open_recent(i as usize));
    on!(on_remove_recent, |i| |a: &mut App| { if (i as usize) < a.st.recent.len() { a.st.recent.remove(i as usize); a.st.save(); } a.refresh_recent(); });
    on!(on_pick_vault, | | |a: &mut App| a.pick_vault());
    on!(on_unlock, |pw| |a: &mut App| a.unlock(pw.to_string()));
    on!(on_biometric, | | |a: &mut App| a.hello_unlock());
    on!(on_st_hello_toggle, |i, on| |a: &mut App| a.st_hello(i.max(0) as usize, on));
    on!(on_choose_folder, | | |a: &mut App| a.choose_folder());
    on!(on_create_vault, |n, p1, p2| |a: &mut App| a.create_vault(n.to_string(), p1.to_string(), p2.to_string()));
    on!(on_back_to_vaults, | | |a: &mut App| a.go_home());
    on!(on_search_changed, |q| |a: &mut App| { a.query = q.to_string(); a.rebuild_nav(); a.refresh_content(); });
    on!(on_lock, | | |a: &mut App| a.lock());
    on!(on_ruhe_ende, | | |a: &mut App| a.ruhe_ende());
    on!(on_nav_clicked, |i| |a: &mut App| a.nav_clicked(i as usize));
    on!(on_nav_close, |i| |a: &mut App| a.nav_close(i as usize));
    on!(on_new_entry, | | |a: &mut App| a.new_entry());
    on!(on_tile_edit, |k| |a: &mut App| a.tile_edit(&k));
    on!(on_d_move, | | |a: &mut App| a.d_move());
    #[cfg(any(windows, target_os = "linux"))]
    on!(on_d_autotype, | | |a: &mut App| a.d_autotype());
    on!(on_nav_collapse_toggle, |b| |a: &mut App| a.nav_collapse(b));
    on!(on_fo_mode_set, |i| |a: &mut App| a.fo_mode_set(i));
    on!(on_fo_choose_bank, | | |a: &mut App| a.fo_choose_bank());
    on!(on_fo_choose_image, | | |a: &mut App| a.fo_choose_image());
    on!(on_fo_glyph_set, |i| |a: &mut App| a.fo_glyph_set(i));
    on!(on_fo_save, | | |a: &mut App| a.fo_save());
    on!(on_fo_delete, | | |a: &mut App| a.fo_delete());
    on!(on_ed_folder_changed, |i| |a: &mut App| a.ed_folder_changed(i));
    on!(on_tile_clicked, |k| |a: &mut App| a.tile_clicked(&k));
    on!(on_tile_width, |px| |a: &mut App| a.tile_width(px));
    on!(on_d_flip, | | |a: &mut App| a.d_flip());
    on!(on_d_card_tap, |x, y| |a: &mut App| a.d_card_tap(x, y));
    on!(on_clip_forget, | | |a: &mut App| a.clip_forget());
    on!(on_open_help, | | |a: &mut App| a.go(Target::Help));
    on!(on_d_close, | | |a: &mut App| a.d_close());
    on!(on_d_zoom, | | |a: &mut App| a.zoom_open());
    on!(on_ed_mrz_foto, | | |a: &mut App| a.ed_mrz_foto());
    on!(on_ed_chip_phone, | | |a: &mut App| a.ed_chip_handy());
    on!(on_chip_wait_cancel, | | |a: &mut App| a.chip_handy_abbrechen());
    on!(on_ed_oncard, |i, on| |a: &mut App| a.ed_oncard(i as usize, on));
    on!(on_ed_gen, |act, v| |a: &mut App| a.ed_gen(&act, v));
    on!(on_ed_doc_photo, |k| |a: &mut App| a.ed_doc_photo(&k));
    on!(on_ed_esta_pdf, | | |a: &mut App| a.ed_esta_pdf());
    on!(on_pv_pick, |id| |a: &mut App| a.pv_pick(id.to_string()));
    on!(on_pv_ok, |qr| |a: &mut App| a.pv_ok(qr));
    on!(on_d_act, |k| |a: &mut App| a.d_act(&k));
    on!(on_ed_visa, |k| |a: &mut App| a.ed_visa(&k));
    on!(on_ed_save_as_type, | | |a: &mut App| a.ed_save_as_type());
    on!(on_ed_field_reset, |i| |a: &mut App| a.ed_field_reset(i.max(0) as usize));
    on!(on_ed_tag_add, |t| |a: &mut App| { a.ed_tag_add(t.to_string()); let s = a.ed_tag_suggestions(); a.w().set_ed_tag_suggest(smodel(s)); });
    on!(on_ed_attach, | | |a: &mut App| a.ed_attach());
    on!(on_ed_attach_remove, |i| |a: &mut App| a.ed_attach_remove(i.max(0) as usize));
    on!(on_ed_tag_remove, |i| |a: &mut App| { a.ed_tag_remove(i.max(0) as usize); let s = a.ed_tag_suggestions(); a.w().set_ed_tag_suggest(smodel(s)); });
    on!(on_ed_open_type, | | |a: &mut App| {
        if a.ed.is_none() { return; }
        let dirty = a.ed.as_ref().is_some_and(|e| e.dirty);
        if dirty { a.snack(a.t("saveFirst"), None); return; }
        let id = a.ed_type().id.clone();
        a.close_editor();
        a.go(Target::Types);
        a.type_open(&id, false);
    });
    on!(on_cats_act, |k, i| |a: &mut App| a.cats_act(&k, i));
    on!(on_cats_save_edit, | | |a: &mut App| a.cats_save_edit());
    on!(on_tile_zoom, |k| |a: &mut App| { a.tile_clicked(&k); a.zoom_open(); });
    on!(on_zoom_step, |d| |a: &mut App| a.zoom_step(d));
    on!(on_d_mrz_copy, | | |a: &mut App| a.d_mrz_copy());
    on!(on_d_open_type, | | |a: &mut App| a.d_open_type());
    on!(on_d_open_folder, | | |a: &mut App| a.d_open_folder());
    on!(on_mask_toggle, | | |a: &mut App| a.mask_toggle());
    on!(on_open_subfolder, |k| |a: &mut App| a.open_subfolder(&k));
    on!(on_nav_toggle, |i| |a: &mut App| a.nav_toggle(i.max(0) as usize));
    on!(on_nav_foot, |k| |a: &mut App| a.nav_foot(&k));
    generator_ui::wire(&w);
    on!(on_drop_on_nav, |k, i| |a: &mut App| { if i >= 0 { a.drop_on_nav(&k, i as usize); } });
    on!(on_d_favorite_toggle, | | |a: &mut App| a.d_favorite());
    on!(on_d_edit, | | |a: &mut App| a.d_edit());
    on!(on_d_trash, | | |a: &mut App| a.d_trash());
    on!(on_d_copy, |i| |a: &mut App| a.d_copy(i as usize));
    on!(on_d_reveal, |i| |a: &mut App| a.d_reveal(i as usize));
    on!(on_d_attachment, |i| |a: &mut App| a.d_attachment(i as usize));
    on!(on_snack_act, | | |a: &mut App| a.snack_act());
    on!(on_restore, |i| |a: &mut App| a.restore(i as usize));
    on!(on_delete_forever, |i| |a: &mut App| a.delete_forever(i as usize));
    on!(on_ed_type_changed, |i| |a: &mut App| a.ed_type_changed(i as usize));
    on!(on_ed_title_edited, |t| |a: &mut App| { if let Some(ed) = a.ed.as_mut() { ed.dirty = true; let _ = &t; } });
    on!(on_ed_field_edited, |i, t| |a: &mut App| a.ed_field_edited(i as usize, t.to_string()));
    on!(on_ed_field_index, |i, k| |a: &mut App| a.ed_field_index(i as usize, k));
    on!(on_ed_field_reveal, |i| |a: &mut App| a.ed_reveal(i as usize));
    on!(on_ed_field_generate, |i| |a: &mut App| a.ed_generate(i as usize));
    on!(on_ed_field_remove, |i| |a: &mut App| a.ed_remove_field(i as usize));
    on!(on_ed_add_field, | | |a: &mut App| a.ed_add_field());
    on!(on_ed_totp_add, | | |a: &mut App| a.ed_totp_add());
    on!(on_ed_address_add, | | |a: &mut App| a.ed_address_add());
    on!(on_ed_field_choose, |i| |a: &mut App| a.ed_waehlen(i as usize));
    on!(on_ed_totp_cam, |_i| |a: &mut App| a.ed_totp_cam());
    on!(on_cam_tick, | | |a: &mut App| a.cam_tick());
    on!(on_cam_close, | | |a: &mut App| a.cam_close());
    on!(on_cam_all_clicked, | | |a: &mut App| a.cam_all());
    on!(on_wahl_gesucht, |t| |a: &mut App| a.wahl_gesucht(&t));
    on!(on_wahl_bestaetigt, | | |a: &mut App| a.wahl_bestaetigt());
    on!(on_wahl_gewaehlt, |i| |a: &mut App| a.wahl_gewaehlt(i as usize));
    on!(on_neu_zeigen, | | |a: &mut App| a.neu_zeigen());
    on!(on_neu_ergebnis, |m| |a: &mut App| a.neu_ergebnis(m));
    on!(on_st_daten_holen, | | |a: &mut App| a.daten_holen());
    on!(on_st_daten_importieren, | | |a: &mut App| a.daten_importieren());
    on!(on_st_eigene_loeschen, | | |a: &mut App| a.eigene_bankdaten_loeschen());
    on!(on_st_bedarfsliste, | | |a: &mut App| a.bedarfsliste_speichern());
    on!(on_st_logos_loeschen, | | |a: &mut App| a.logos_loeschen_fragen());
    on!(on_ed_style, |i| |a: &mut App| a.ed_style(i));
    on!(on_ed_template, |id| |a: &mut App| a.ed_template(&id));
    on!(on_ed_toggle_more, | | |a: &mut App| { if let Some(ed) = a.ed.as_mut() { ed.more = !ed.more; } a.w().set_ed_more(a.ed.as_ref().is_some_and(|e| e.more)); a.ed_templates(); });
    on!(on_ed_custom_design, | | |a: &mut App| a.de_open());
    on!(on_ed_custom_image, | | |a: &mut App| a.ed_custom_image());
    on!(on_ed_flip, | | |a: &mut App| { if let Some(ed) = a.ed.as_mut() { ed.back = !ed.back; } a.ed_preview(); });
    on!(on_ed_save, | | |a: &mut App| a.ed_save());
    on!(on_ed_cancel, | | |a: &mut App| a.ed_cancel());
    on!(on_ed_preview_width, |px| |a: &mut App| { if let Some(ed) = a.ed.as_mut() { if (ed.preview_w - px).abs() > 1.0 { ed.preview_w = px; a.ed_preview(); } } });
    on!(on_de_set, |k, v| |a: &mut App| a.de_set(&k, v));
    on!(on_de_pick, |k| |a: &mut App| a.de_pick(&k));
    on!(on_de_shape_select, |i| |a: &mut App| { if let Some(de) = a.de.as_mut() { de.shape = i.clamp(0, 1) as usize; } a.de_refresh(); });
    on!(on_de_template, |id| |a: &mut App| { if let (Some(d), Some(de)) = (a.tpl.design_by_id(&id).cloned(), a.de.as_mut()) { de.design = d; de.shape = 0; } a.de_refresh(); });
    on!(on_de_apply, | | |a: &mut App| a.de_apply());
    on!(on_de_cancel, | | |a: &mut App| { a.de = None; a.w().set_de_open(false); });
    on!(on_de_export, | | |a: &mut App| a.de_export());
    on!(on_de_preview_width, |px| |a: &mut App| { if let Some(de) = a.de.as_mut() { if (de.preview_w - px).abs() > 1.0 { de.preview_w = px; a.de_refresh(); } } });
    on!(on_swatch_chosen, |i| |a: &mut App| a.color_chosen(SWATCHES[(i.max(0) as usize).min(31)]));
    on!(on_color_chosen, |h| |a: &mut App| match parse_hex(&h) { Some(c) => a.color_chosen(c), None => a.w().set_color_error(ss(a.t("design_hexInvalid"))) });
    on!(on_types_vault_changed, |i| |a: &mut App| { a.types_vault = i.max(0) as usize; a.refresh_types(); });
    on!(on_type_new, | | |a: &mut App| a.type_new());
    on!(on_type_open, |id| |a: &mut App| a.type_open(&id, false));
    on!(on_type_copy, |id| |a: &mut App| a.type_open(&id, true));
    on!(on_te_name_edited, |t| |a: &mut App| { if let Some(te) = a.te.as_mut() { te.name = t.to_string(); } });
    on!(on_te_icon_changed, |i| |a: &mut App| { if let Some(te) = a.te.as_mut() { te.icon = TYPE_ICONS[(i.max(0) as usize).min(15)].into(); } a.te_refresh(); });
    on!(on_te_show_card_changed, |b| |a: &mut App| { if let Some(te) = a.te.as_mut() { te.show_card = b; } a.te_refresh(); });
    on!(on_te_template, |i| |a: &mut App| a.te_template(i.max(0) as usize));
    on!(on_te_remove, |i| |a: &mut App| { if let Some(te) = a.te.as_mut() { if (i as usize) < te.fields.len() { te.fields.remove(i as usize); } } a.te_refresh(); });
    on!(on_te_add, | | |a: &mut App| {
        a.ed_add_field_dialog_for_type();
    });
    on!(on_te_save, | | |a: &mut App| a.te_save());
    on!(on_te_label, |r, t| |a: &mut App| a.te_label(r.max(0) as usize, t.to_string()));
    on!(on_te_kind, |fi, k| |a: &mut App| a.te_kind(fi.max(0) as usize, k.max(0) as usize));
    on!(on_te_flag, |fi, k, on| |a: &mut App| a.te_flag(fi.max(0) as usize, &k, on));
    on!(on_te_drop, |f, t| |a: &mut App| a.te_drop(f.max(0) as usize, t.max(0) as usize));
    on!(on_te_add_group, | | |a: &mut App| a.te_add_group());
    on!(on_te_options, |fi| |a: &mut App| a.te_options(fi.max(0) as usize));
    on!(on_cats_move, |from, to| |a: &mut App| a.cats_move(from, to));
    on!(on_nav_sub_clicked, |i| |a: &mut App| a.nav_sub_clicked(i.max(0) as usize));
    on!(on_nav_sub_toggle, |i| |a: &mut App| a.nav_sub_toggle(i.max(0) as usize));
    on!(on_te_tag_edited, |t| |a: &mut App| { let t = i18n::tag_speichern(&t, a.lang); if let Some(te) = a.te.as_mut() { te.new_tag = t; } });
    on!(on_te_warn_changed, |i| |a: &mut App| { if let Some(te) = a.te.as_mut() { te.warn = if i <= 0 { None } else { WARN_DAYS.get(i as usize - 1).copied() }; } });
    on!(on_te_delete, | | |a: &mut App| a.te_delete());
    on!(on_te_close, | | |a: &mut App| { a.te = None; a.w().set_te_open(false); });
    on!(on_st_changed, |k, i| |a: &mut App| a.st_changed(&k, i));
    on!(on_st_choose_backup, | | |a: &mut App| a.st_choose_backup());
    on!(on_st_lang_load, | | |a: &mut App| a.st_lang_load());
    on!(on_st_lang_template, | | |a: &mut App| a.st_lang_template());
    on!(on_st_wappen_import, | | |a: &mut App| a.st_wappen_import());
    on!(on_st_wappen_remove, | | |a: &mut App| a.st_wappen_remove());
    on!(on_st_wappen_web, | | |_a: &mut App| { let _ = std::process::Command::new("explorer").arg(wappen::WERKSTATT).spawn(); });
    on!(on_st_remove_backup, | | |a: &mut App| a.st_remove_backup());
    on!(on_st_change_password, |i| |a: &mut App| a.open_pw(i.max(0) as usize, "change"));
    on!(on_st_emergency, |i| |a: &mut App| a.st_emergency(i.max(0) as usize));
    on!(on_st_keyfile, |i| |a: &mut App| a.st_keyfile(i.max(0) as usize));
    on!(on_st_import, |i| |a: &mut App| a.im_open(i.max(0) as usize));
    on!(on_st_import_ewallet, |i| |a: &mut App| a.ew_open(i.max(0) as usize));
    on!(on_st_import_wlan, |i| |a: &mut App| a.wl_open(i.max(0) as usize));
    on!(on_st_import_totp, |i| |a: &mut App| a.ga_open(i.max(0) as usize));
    on!(on_si_waehlen, |i| |a: &mut App| a.si_waehlen(i));
    on!(on_si_oeffnen, |i| |a: &mut App| a.si_oeffnen(i));
    on!(on_si_alt_geaendert, |i| |a: &mut App| a.si_alt(i));
    on!(on_d_qr_big, | | |a: &mut App| a.qr_big());
    on!(on_ed_field_left, |i| |a: &mut App| a.ed_field_left(i.max(0) as usize));
    on!(on_d_guest_card, | | |a: &mut App| a.guest_card());
    on!(on_d_giro_card, | | |a: &mut App| a.giro_card());
    on!(on_im_admin, | | |a: &mut App| a.wl_admin());
    on!(on_st_export_firefox, |i| |a: &mut App| a.fx_export(i.max(0) as usize));
    on!(on_im_choose, | | |a: &mut App| a.im_choose());
    on!(on_im_cam, | | |a: &mut App| a.ga_cam());
    on!(on_im_cam_tick, | | |a: &mut App| a.ga_cam_tick());
    on!(on_im_choice, |i, c| |a: &mut App| a.im_choice(i, c));
    on!(on_im_wl_toggle, |i, on| |a: &mut App| a.im_wl_toggle(i, on));
    on!(on_im_wl_all, |on| |a: &mut App| a.im_wl_all(on));
    on!(on_im_run, | | |a: &mut App| a.im_run());
    on!(on_im_cancel, | | |a: &mut App| a.im_cancel());
    on!(on_unlock_choose_keyfile, | | |a: &mut App| a.unlock_choose_keyfile());
    on!(on_confirm_result, |ok| |a: &mut App| a.confirm_result(ok));
    on!(on_input_result, |ok, v| |a: &mut App| a.input_result(ok, v.to_string()));
    on!(on_pick_result, |i| |a: &mut App| a.list_result(i.max(0) as usize));
    on!(on_gen_refresh, | | |a: &mut App| a.gen_refresh());
    on!(on_gen_apply, | | |a: &mut App| a.gen_apply());
    on!(on_pw_submit, |x, y, z| |a: &mut App| a.pw_submit(x.to_string(), y.to_string(), z.to_string()));
    on!(on_pw_forgot, | | |a: &mut App| { let vi = a.pw_vault; a.open_pw(vi, "reset"); });
    on!(on_pw_cancel, | | |a: &mut App| a.pw_cancel());
    on!(on_sync_now, | | |a: &mut App| a.sync_now());
    on!(on_sync_add, | | |a: &mut App| a.sync_add());
    on!(on_netz_schalten, | | |a: &mut App| a.netz_schalten());
    on!(on_sync_join, | | |a: &mut App| a.sync_join());
    on!(on_sync_remove, |i| |a: &mut App| a.sync_remove(i as usize));
    on!(on_sync_rename, | | |a: &mut App| a.sync_rename());
    on!(on_pair_cancel, | | |a: &mut App| a.pair_cancel());
    on!(on_pair_start, |c, ad, i| |a: &mut App| a.pair_start(c.to_string(), ad.to_string(), i));
    on!(on_start_from_device, | | |a: &mut App| a.start_from_device());
    on!(on_up_installieren, | | |a: &mut App| a.up_installieren());
    on!(on_up_suchen, | | |a: &mut App| a.up_suchen());
    on!(on_up_ordner_waehlen, | | |a: &mut App| a.up_ordner_waehlen());
    on!(on_up_beenden_schalten, |an| |a: &mut App| a.up_beenden_schalten(an));

    let ticker = Timer::default();
    ticker.start(TimerMode::Repeated, Duration::from_secs(1), || with_app(|a| a.tick()));

    if let Some(p) = datei { with_app(move |a| a.show_unlock(p)); }
    // Messhilfe: Tresor direkt öffnen (CARDFOLD_OPEN + CARDFOLD_PW).
    if let (Some(p), Some(pw)) = (std::env::var_os("CARDFOLD_OPEN"), std::env::var("CARDFOLD_PW").ok()) {
        let p = PathBuf::from(p);
        with_app(move |a| { a.show_unlock(p); a.unlock(pw); });
    }
    eprintln!("Start bis Fenster: {:?}", t0.elapsed());
    // Auto-Type: globales Tastenkürzel Strg+Alt+A
    #[cfg(any(windows, target_os = "linux"))]
    if autotype_geht() {
        let ok = autotype::start_hotkey(|h| { let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.autotype_hotkey(h))); });
        w.set_autotype_status(ss(i18n::tr(if ok { "autotypeHotkey" } else { "autotypeHotkeyBusy" }, lang)));
    }
    // Windows Hello im Hintergrund prüfen (die Abfrage kann einen Moment dauern).
    #[cfg(windows)]
    std::thread::spawn(|| {
        let ok = hello::available();
        let _ = slint::invoke_from_event_loop(move || with_app(move |a| {
            a.hello_available = ok;
            if let Some(p) = a.unlock_path.clone() { a.w().set_hello_ready(ok && hello_enabled(&p)); }
            a.w().set_hello_available(ok);
        }));
    });
    with_app(|a| a.br_startup());
    // Fensterlage vom letzten Mal wiederherstellen, wenn sie noch auf einem Bildschirm liegt.
    let geo = s.borrow().lage.clone();
    if let Some([x, y, ww, hh, max]) = s.borrow().st.window {
        if ww >= 400 && hh >= 300 && window_visible(x, y, ww, hh) {
            lage_setzen(&w, [x, y, ww, hh, max]);
            geo.set(Some([x, y, ww, hh, max]));
        }
    }
    // Testschalter: Lage und Größe fest vorgeben (auch außerhalb der Bildschirme), z. B. CARDFOLD_POS=3000,0,1500,950
    if let Ok(p) = std::env::var("CARDFOLD_POS") {
        let v: Vec<i32> = p.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() == 4 && v[2] > 0 && v[3] > 0 {
            w.window().set_position(slint::PhysicalPosition::new(v[0], v[1]));
            w.window().set_size(slint::PhysicalSize::new(v[2] as u32, v[3] as u32));
        }
    }
    // Lage laufend merken (nur im normalen Zustand; minimiert liefert Windows -32000).
    let geo_timer = Timer::default();
    {
        let (ww, geo) = (w.as_weak(), geo.clone());
        geo_timer.start(slint::TimerMode::Repeated, Duration::from_secs(1), move || {
            let Some(w) = ww.upgrade() else { return };
            let win = w.window();
            if win.is_minimized() || !w.window().is_visible() { return; }
            let last = geo.get().unwrap_or([0, 0, 0, 0, 0]);
            if win.is_maximized() { geo.set(Some([last[0], last[1], last[2], last[3], 1])); return; }
            let (p, sz) = (win.position(), win.size());
            if sz.width < 200 || sz.height < 150 { return; }
            geo.set(Some([p.x as i64, p.y as i64, sz.width as i64, sz.height as i64, 0]));
        });
    }
    {
        let a = Rc::downgrade(&s);
        w.window().on_close_requested(move || {
            // Mitten in einem Dateidialog ist die Oberfläche belegt: dann bleibt das Fenster offen.
            let Some(a) = a.upgrade() else { return slint::CloseRequestResponse::HideWindow };
            let Ok(mut a) = a.try_borrow_mut() else { return slint::CloseRequestResponse::KeepWindowShown };
            if a.darf_schliessen() {
                if a.in_den_hintergrund() { return if a.versteckt { slint::CloseRequestResponse::HideWindow } else { slint::CloseRequestResponse::KeepWindowShown }; }
                if vault::second_pending() == 0 { instanz::ende(); let _ = slint::quit_event_loop(); return slint::CloseRequestResponse::HideWindow; }
                a.beenden();
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
    }
    // Symbol im Infobereich: nur sichtbar, solange das Fenster zu oder dorthin minimiert ist.
    if let Ok(t) = Infobereich::new() {
        let _ = t.hide();
        t.on_zeigen(|| with_app(|a| a.nach_vorn()));
        t.on_sperren_jetzt(|| with_app(|a| a.lock()));
        t.on_schluss(|| with_app(|a| a.ruhe_schluss()));
        s.borrow_mut().infobereich = Some(t);
    }
    with_app(|a| a.refresh_settings());
    let klein = Timer::default();
    klein.start(TimerMode::Repeated, Duration::from_millis(250), || with_app(|a| a.minimiert_pruefen()));
    w.show().expect("Fenster");
    #[cfg(windows)]
    if geo.get().is_none() && std::env::var_os("CARDFOLD_POS").is_none() {
        fn einmal_noch(ww: slint::Weak<AppWindow>, rest: u32) {
            if rest == 0 { return; }
            Timer::single_shot(Duration::from_millis(50), move || if ww.upgrade().is_some_and(|w| !auf_den_bildschirm(&w)) { einmal_noch(ww, rest - 1); });
        }
        einmal_noch(w.as_weak(), 60);
    }
    slint::run_event_loop_until_quit().expect("Ereignisschleife");
    let _ = w.hide();
    eigenes_netz::schliessen();
    drop(geo_timer);
    if let (Some(g), Ok(mut a)) = (geo.get(), s.try_borrow_mut()) { if a.st.window != Some(g) { a.st.window = Some(g); a.st.save(); } }
    browser_ui::stop();
    // Eine noch liegende Firefox-Exportdatei beim Beenden nicht zurücklassen.
    if let Ok(mut a) = s.try_borrow_mut() { a.fx_wipe(false); }
    let update = s.try_borrow().ok().and_then(|a| a.up_beim_beenden());
    // Tresore und Schlüssel aus dem Speicher, bevor auf das Setup gewartet wird.
    drop(s);
    if let Some(u) = update {
        let bereit = update::starten(&u, false).map(|mut k| update::auf_setup_warten(&mut k));
        if matches!(bereit, Ok(false)) { let mut st = Settings::load(); st.update_abgelehnt = u.fassung.build; st.save(); }
    }
}

impl App {
    fn ed_add_field_dialog_for_type(&mut self) {
        self.ed_add_field();
        let groups = self.te.as_ref().map(|te| { let mut g = te.groups.clone(); for x in types::group_order(&te.fields) { if !g.contains(&x) { g.push(x); } } g }).unwrap_or_default();
        let w = self.w();
        w.set_input_groups(smodel(groups.iter().map(|g| self.group_label(g)).collect()));
        w.set_input_group(groups.len() as i32 - 1);
        w.set_input_with_group(true);
        self.input = Some(InputAct::TypeField);
    }
}

/// Passwortfelder des Dialogs leeren (beim Öffnen und Schließen, damit nichts im Speicher stehen bleibt).
fn clear_pw(w: &AppWindow) {
    w.set_pw_a(ss(""));
    w.set_pw_b(ss(""));
    w.set_pw_c(ss(""));
}

#[cfg(test)]
mod reihenfolge_tests {
    use super::*;

    #[test]
    fn fenster_passt_auf_kleine_bildschirme() {
        let frei = [0, 0, 1024, 720];
        assert_eq!(super::einpassen(34, 26, 1280, 820, 32, frei), [0, 0, 1024, 688]);
        assert_eq!(super::einpassen(300, 100, 800, 600, 32, frei), [224, 88, 800, 600]);
        assert_eq!(super::einpassen(10, 20, 800, 600, 32, frei), [10, 20, 800, 600], "passt schon");
        assert_eq!(super::einpassen(1900, 10, 1280, 820, 32, [1024, 0, 3584, 1400]), [1900, 10, 1280, 820], "zweiter Bildschirm");
    }

    fn keys(rows: &[EdRow]) -> Vec<String> {
        rows.iter().filter_map(|r| match r { EdRow::Field(f, _) => Some(f.key.clone()), EdRow::Title => Some(String::new()), _ => None }).collect()
    }

    /// 5.10: Bearbeiten folgt dem Kartentyp, auch bei der Bankkarte; die Bezeichnung steht hinter dem Produkt.
    #[test]
    fn editor_follows_card_type() {
        let t = types::builtin_type("credit_card").unwrap();
        let k = keys(&App::ed_rows_of_type(t, &|_| true));
        let mut want: Vec<String> = t.fields.iter().map(|f| f.key.clone()).collect();
        let p = want.iter().position(|k| k == "Product").unwrap();
        want.insert(p + 1, String::new());
        assert_eq!(k, want);
        assert_eq!(k[..8], ["Card Number", "Issuer", "Product", "", "Card Kind", "Network", "Network 2", "Cardholder"]);
        // Geänderte Reihenfolge im Kartentyp gilt auch im Editor (Netz vor die Nummer gezogen)
        let mut t2 = t.clone();
        let n = t2.fields.iter().position(|f| f.key == "Network").unwrap();
        let f = t2.fields.remove(n);
        t2.fields.insert(0, f);
        assert_eq!(keys(&App::ed_rows_of_type(&t2, &|_| true))[..5], ["Network", "Card Number", "Issuer", "Product", ""]);
        // Andere Typen: Bezeichnung vorn, danach die Felder des Typs
        let w = types::builtin_type("wifi").unwrap();
        let k = keys(&App::ed_rows_of_type(w, &|_| true));
        assert_eq!(k[0], "");
        assert_eq!(k[1..].to_vec(), types::group_order(&w.fields).iter()
            .flat_map(|g| w.fields.iter().filter(move |f| f.group == *g).map(|f| f.key.clone())).collect::<Vec<_>>());
    }

    /// 6.21/7.12: Felder, Bezeichnungen und Gruppen der Bankkarte wie in den Entscheidungen (E).
    #[test]
    fn bank_card_like_decisions() {
        let t = types::builtin_type("credit_card").unwrap();
        assert_eq!(types::group_order(&t.fields), ["card", "account_secrets", "online_banking", "contact", "other"]);
        let de = |k: &str| i18n::tr(t.field(k).unwrap().label_key.as_deref().unwrap(), 0);
        let labels: Vec<String> = t.fields.iter().filter(|f| f.key != "Notes").map(|f| de(&f.key)).collect();
        assert_eq!(labels, ["Kartennummer", "Bank", "Produkt", "Kartenart", "Kartennetz", "Zweites Kartennetz", "Karteninhaber", "Gültig ab", "Gültig bis",
            "Prüfnummer (CVV)", "Kartenfolgenummer", "PIN", "Konto / IBAN", "CCI / BIC", "Verfügungsrahmen", "Online-Benutzer", "Online-Passwort",
            "Login-Seite", "Sperrnummer", "Service-Telefon", "Banking-App"]);
        for g in ["account_secrets", "online_banking", "contact"] {
            for lang in 0..3 { assert!(i18n::has(&format!("group_{g}")) && !i18n::tr(&format!("group_{g}"), lang).is_empty()); }
        }
        for f in &t.fields {
            for lang in 0..3 { assert_ne!(i18n::tr(f.label_key.as_deref().unwrap(), lang), f.label_key.clone().unwrap(), "Übersetzung fehlt: {:?}", f.label_key); }
        }
        assert!(types::builtin_type(types::OLD_DEBIT_TYPE).is_none(), "Debitkarte ist kein eigener Typ mehr");
    }
}

#[cfg(test)]
mod datum_tests {
    #[test]
    fn dates() {
        assert_eq!(super::normalize_date("24121975", "Birth Date").as_deref(), Some("24.12.1975"));
        assert_eq!(super::normalize_date("241275", "Geburtsdatum").as_deref(), Some("24.12.1975"));
        assert_eq!(super::normalize_date("2027-02-28", "Expiry Date").as_deref(), Some("28.02.2027"));
        assert_eq!(super::normalize_date("010330", "Expiry Date").as_deref(), Some("01.03.2030"));
        assert_eq!(super::normalize_date("1.3.2030", "x").as_deref(), Some("01.03.2030"));
        assert_eq!(super::normalize_date("31022020", "x"), None);
        assert_eq!(super::normalize_date("März 2030", "x"), None);
    }
}

/// Vorder- und Rückseite einer Bankvorlage als PNG (nur von Hand: CARDFOLD_DREH_PNG=<Ordner> cargo test -- --ignored dreh).
#[cfg(test)]
mod dreh_vorschau {

    #[test]
    #[ignore]
    fn dreh() {
        let Ok(dir) = std::env::var("CARDFOLD_DREH_PNG") else { return };
        let tpl = super::Templates::load();
        let d = tpl.design_by_id("bank.bank-norwegian.visa").expect("Vorlage").clone();
        let logos = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/logos");
        let l = super::card::logos_with(&d, Some("visa"), |n: &str| { let p = logos.join(format!("{n}.svg")); p.exists().then(|| p.to_string_lossy().replace('\\', "/")) });
        let face = super::Face { issuer: Some("Bank Norwegian".into()), number: Some("4111111111111111".into()), holder: Some("ERIKA MUSTERFRAU".into()),
            expiry: Some("08/29".into()), cvv: Some("123".into()), network: Some("visa".into()), ..Default::default() };
        for (n, back) in [("vorn", false), ("hinten", true)] {
            let svg = super::card::design_to_svg(&d, &face, back, None, &l, None);
            std::fs::write(format!("{dir}/norwegian {n}.png"), super::card::svg_png(&svg, 1000).unwrap()).unwrap();
        }
        // Echte Zwischenbilder der Drehung, wie sie die Oberfläche zeigt (lange Seite 600 px).
        let f = super::card::render(&d, &face, false, None, &l, None, 951.0);
        let b = super::card::render(&d, &face, true, None, &l, None, 951.0);
        for (i, im) in super::card::flip_frames(&f, &b, 600, 19).iter().enumerate() {
            let buf = im.to_rgba8_premultiplied().unwrap();
            let pm = resvg::tiny_skia::PixmapRef::from_bytes(buf.as_bytes(), buf.width(), buf.height()).unwrap();
            pm.save_png(format!("{dir}/bild {i:02}.png")).unwrap();
        }
    }
}

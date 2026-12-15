//! Cardfold in Rust/Slint: derselbe Funktionsumfang wie die Flutter-Fassung 0.1.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod aufraeumen;
mod bankdaten;
mod bankdaten_ui;
mod vorbelegung;
#[cfg(test)]
mod oberflaeche_test;
mod card;
mod datenort;
mod design;
mod doks;
#[allow(dead_code)] // MRZ-Erkennung für den Ausweis-Scan; die Oberfläche baut der Hauptchat
mod mrz_lesen;
mod i18n;
mod browser;
mod browser_ui;
mod ewallet;
mod import;
mod import_ui;
#[cfg(windows)]
mod clip_win;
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
mod autotype_ui;
mod icons;
mod settings;
mod sync;
mod sync_ui;
mod templates;
mod types;
mod vault;

use card::{Face, Logos};
use design::*;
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
const FAVS: &str = "_favorites";
const EXPIRING: &str = "_expiring";
const ALWAYS_SHOWN: [&str; 3] = [CARDS, "login", "secure_note"];
const MIN_PW: usize = 8;
/// „Nie“ (Sperre) bzw. „nur auf Vergessen“ (Zwischenablage). Jeder entscheidet selbst; die Hilfe nennt Vor- und Nachteile.
const NEVER: u64 = u64::MAX;
const IDLE_SECS: [u64; 8] = [60, 120, 300, 600, 900, 1800, 3600, NEVER];
const BG_SECS: [u64; 8] = [0, 30, 60, 120, 300, 900, 3600, NEVER];
const CLIP_SECS: [u64; 8] = [10, 20, 30, 45, 60, 120, 600, NEVER];
const TYPE_ICONS: [&str; 16] = ["credit_card", "account_balance", "badge", "card_membership", "health_and_safety", "key", "wifi", "sticky_note_2",
    "shopping_bag", "directions_car", "flight", "home", "school", "work", "local_library", "redeem"];
const CUSTOM_KINDS: [&str; 13] = ["text", "multiline", "number", "secret", "password", "phone", "email", "url", "iban", "expiry", "date", "boolean", "pan"];
const SWATCHES: [u32; 32] = [0xFF0D0D0F, 0xFF1B1B1D, 0xFF2C2C2A, 0xFF444441, 0xFF6B6E73, 0xFF9EA4AC, 0xFFC9CED4, 0xFFF1EFE8, 0xFFFFFFFF, 0xFFB8913F,
    0xFFE2C47F, 0xFFF3DE9A, 0xFF8C6B3E, 0xFFB76E79, 0xFFE8C5B5, 0xFF3A2A10, 0xFF002A8D, 0xFF0B2A6B, 0xFF12408F, 0xFF2F6FEB, 0xFF00A3E0, 0xFF0E4D3A,
    0xFF1E6E55, 0xFF00B140, 0xFF7A0C1E, 0xFFD7261E, 0xFFF07A1A, 0xFFFFC72C, 0xFF5B1F7A, 0xFF8A2F9E, 0xFFC2185B, 0xFF00897B];

// ---- kleine Helfer --------------------------------------------------------------------

/// Größe der Logos in der Kartenliste (logische Pixel), wie im freigegebenen Entwurf.
const LOGO_W: f32 = 46.0;
const LOGO_H: f32 = 19.0;
/// Breite der offenen Karte in der Detailansicht (logische Pixel).
const CARD_DETAIL_W: f32 = 440.0;

fn ss(s: impl AsRef<str>) -> SharedString { s.as_ref().into() }
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
fn smodel(v: Vec<String>) -> ModelRc<SharedString> { model(v.into_iter().map(SharedString::from).collect()) }
fn col(c: u32) -> Color { Color::from_argb_encoded(c) }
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

fn shift(c: u32) -> u32 {
    let (r, g, b) = ((c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF);
    let light = (r + g + b) as f64 / 3.0 > 128.0;
    let ch = |v: u32| -> u32 { (if light { v as f64 * 0.8 } else { v as f64 + (255 - v) as f64 * 0.25 }).round().clamp(0.0, 255.0) as u32 };
    (c & 0xFF000000) | (ch(r) << 16) | (ch(g) << 8) | ch(b)
}

fn parse_hex(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() { 6 => Some(0xFF000000 | v), 8 => Some(v), _ => None }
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

/// Banklogo, das zu einem Bank-Design gehört (Kennung `bank.<bank>.<produkt>`), als Logoname.
fn bank_logo_of_design_id(id: &str) -> Option<String> {
    let p: Vec<&str> = id.split('.').collect();
    if p.len() >= 3 && p[0] == "bank" { Some(bank_logo_name(p[1])) } else { None }
}

/// Logoname (Dateiname ohne .svg) zu einer Bankkennung.
fn bank_logo_name(bank_id: &str) -> String {
    match bank_id { "easybank-de" => "easybank", "amex-de" => "amex", "diners-pe" => "diners", x => x }.to_string()
}

/// Name des Banklogos, das ein Design tatsächlich zeigt (None = keins).
fn design_logo_name(d: &CardDesign) -> Option<String> {
    match d.bank_logo_ref.as_deref() {
        Some(r) => r.strip_prefix("asset:logos/").map(|n| n.trim_end_matches(".svg").to_string()),
        None => bank_logo_of_design_id(&d.id),
    }
}

/// „abc1234+ · 14.12.2026 00:35“ – Commit des Builds und Bauzeit in Ortszeit.
fn build_info() -> String {
    let when = env!("CARDFOLD_BUILT").parse::<i64>().ok().and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map(|t| t.with_timezone(&chrono::Local).format("%d.%m.%Y %H:%M").to_string()).unwrap_or_default();
    let commit = env!("CARDFOLD_COMMIT");
    if commit.is_empty() { when } else { format!("{commit} · {when}") }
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
        p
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
#[cfg(not(windows))]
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
#[cfg(not(windows))]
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
    }
    fn type_of(&self, id: &str) -> CardType { self.types.iter().find(|t| t.id == id).cloned().unwrap_or_else(|| self.v.type_by_id(id)) }
    fn entry(&self, uuid: &str) -> Option<&Entry> { self.live.iter().find(|e| e.uuid == uuid) }
}

#[derive(Clone, PartialEq)]
enum Target { Section(PathBuf, String), Trash(PathBuf), Sync(PathBuf), Types, Settings, Help }

#[derive(Clone)]
enum NavAct { None, Go(Target), Another, Lock }

struct Section { id: String, label: String, icon: &'static str, type_ids: Vec<String>, count: usize, default_type: String }

enum EdRow { Field(FieldDef, bool), Title, Design, Add }

struct Ed {
    vi: usize,
    is_new: bool,
    work: Entry,
    title: String,
    custom: Vec<FieldDef>,
    pending: Vec<(String, Vec<u8>)>,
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
}

struct De { design: CardDesign, shape: usize, preview_w: f32, face: Face, background: Option<String>, logos: Logos,
            /// Verfügbare Logos (Dateinamen ohne .svg), Logo der erkannten Bank
            logo_names: Vec<String>, bank_logo: Option<String> }

struct Te { vi: usize, id: Option<String>, readonly: bool, name: String, icon: String, show_card: bool, payment: bool, default_design: Option<String>, fields: Vec<FieldDef> }

enum ConfirmAct { Browser(browser_ui::BrAsk), WipeExport, DeleteFolder(usize, String, String), Discard, DeleteForever(usize, String), DeleteType(usize, String), RemoveDevice(usize, String) }
enum InputAct { EditorField, TypeField, RenameField(usize), RenameDevice(usize) }
enum ListAct { FolderBank(Vec<Option<String>>), Move(usize, String, Vec<String>), AutoType(isize, Vec<(usize, String, Option<String>)>), Keyfile(usize, Vec<String>) }
enum SnackAct { Undo(PathBuf, String) }

struct App {
    /// Banken und Kartenherausgeber; `daten_bisher` nur nach dem Nachladen (für den Vergleich).
    daten: bankdaten::Bankdaten,
    daten_bisher: Option<bankdaten::Bankdaten>,
    wahl: Option<bankdaten_ui::WahlAkt>,
    laedt: bool,
    w: slint::Weak<AppWindow>,
    st: Settings,
    lang: usize,
    tpl: Templates,
    logo_dir: Option<PathBuf>,
    vaults: Vec<OV>,
    target: Target,
    nav_acts: Vec<NavAct>,
    query: String,
    items: Vec<(usize, String)>,
    selected: Option<(PathBuf, String)>,
    back: bool,
    detail_back: bool,
    revealed: HashSet<String>,
    detail_copy: Vec<(String, String)>,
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
    opened_at: Instant,
    sync: sync_ui::SyncState,
    im: Option<import_ui::ImState>,
    im_vi: usize,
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
    fn section_name(&self, t: &CardType) -> String { let k = format!("section_{}", t.id); if i18n::has(&k) { self.t(&k) } else { self.type_name(t) } }
    fn network_label(&self, id: &str) -> String { self.t_or(&format!("network_{id}"), id) }
    fn option_label(&self, f: &FieldDef, v: &str) -> String {
        match f.key.as_str() {
            "Network" | "Network 2" => self.network_label(v),
            "Card Kind" => self.t_or(&format!("cardKind_{v}"), v),
            "Document Type" => self.t_or(&format!("docType_{v}"), v),
            "Account Type" => self.t_or(&format!("accountType_{v}"), v),
            "WiFi Security" => if v == "none" { self.t("wifiSecurity_none") } else { v.to_uppercase() },
            "Barcode Format" => match v {
                "none" => self.t("barcode_none"), "code128" => "Code 128".into(), "ean13" => "EAN-13".into(), "qr" => "QR".into(),
                "pdf417" => "PDF417".into(), "aztec" => "Aztec".into(), "datamatrix" => "Data Matrix".into(), _ => v.into(),
            },
            "Provider" => doks::provider(v).map(|p| p.1.to_string()).unwrap_or_else(|| self.t_or(&format!("provider_{v}"), v)),
            "Sex" => self.t_or(&format!("sex_{v}"), v),
            _ => v.to_string(),
        }
    }
    fn fmt_date(&self, d: chrono::NaiveDateTime) -> String {
        use chrono::TimeZone;
        let l = chrono::Local.from_utc_datetime(&d);
        match self.lang { 1 => l.format("%-m/%-d/%Y").to_string(), 2 => l.format("%-d/%-m/%Y").to_string(), _ => l.format("%-d.%-m.%Y").to_string() }
    }
    fn duration_label(&self, s: u64) -> String {
        if s == 0 { self.t("durationImmediately") }
        else if s == NEVER { self.t("durationNever") }
        else if s == 3600 { self.t("durationHour") }
        else if s % 60 == 0 { self.tf("durationMinutes", &[("n", &(s / 60).to_string())]) }
        else { self.tf("durationSeconds", &[("n", &s.to_string())]) }
    }

    fn snack(&mut self, text: String, act: Option<SnackAct>) {
        let w = self.w();
        w.set_snack_action(ss(if act.is_some() { self.t("undo") } else { String::new() }));
        w.set_snack(ss(text));
        self.snack_act = act;
        self.snack_timer.start(TimerMode::SingleShot, Duration::from_millis(4500), || with_app(|a| { a.w().set_snack(ss("")); a.snack_act = None; }));
    }

    fn vault_index(&self, p: &Path) -> Option<usize> { self.vaults.iter().position(|o| o.v.path == p) }

    // ---- Logos, Design, Kartenbilder ------------------------------------------------------

    /// Anzeigename eines Logos: Name der Bank, falls bekannt, sonst der Dateiname.
    fn logo_label(&self, n: &str) -> String {
        self.tpl.banks.iter().find(|b| bank_logo_name(&b.id) == n).map(|b| b.name.clone()).unwrap_or_else(|| n.replace(['-', '_'], " "))
    }

    fn logos_for(&self, d: &CardDesign, network: Option<&str>) -> Logos {
        let Some(dir) = &self.logo_dir else { return Logos::default() };
        card::logos_with(d, network, |n: &str| { let p = dir.join(format!("{n}.svg")); p.exists().then(|| p.to_string_lossy().replace('\\', "/")) })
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
               iban: on_card("IBAN"), phone: plain("Service Phone") }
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
        let key = format!("{}|{}|{}|{}|{}|{}|{:?}", self.vaults[vi].v.path.display(), e.uuid, e.modified, back, open, px, self.st.global_embossed);
        if let Some(i) = self.cache.get(&key) { return i.clone(); }
        let t = self.vaults[vi].type_of(&e.type_id);
        let img = match self.special_image(vi, e, &t, back, !back && !open, px as f64, &[]) {
            Some(i) => i,
            None => {
                let d = self.design_for(e, &t);
                let face = Self::face_of(e, &t, !back && !open);
                let logos = self.logos_for(&d, face.network.as_deref());
                let bg = self.background_of(vi, &e.uuid, &d, &[]);
                card::render(&d, &face, back, self.style(), &logos, bg.as_deref(), px as f64)
            }
        };
        if self.cache.len() > 400 { self.cache.clear(); }
        self.cache.insert(key, img.clone());
        img
    }

    /// Ausweise, Pässe, WLAN, Allzweckkarte und Bezahldienste zeichnet doks.rs (None = normale Bankkarte).
    fn special_image(&self, vi: usize, e: &Entry, t: &CardType, back: bool, masked: bool, px: f64, pending: &[(String, Vec<u8>)]) -> Option<Image> {
        if !doks::is_special(&t.id) { return None; }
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
            let logo = e.design.as_ref().and_then(|d| self.logos_for(d, None).bank);
            doks::Look { base, text, logo }
        };
        let photo = || -> Option<String> {
            let is_img = |n: &str| { let l = n.to_lowercase(); (l.starts_with("foto") || l.starts_with("photo") || l.starts_with("bild")) && (l.ends_with(".jpg") || l.ends_with(".jpeg") || l.ends_with(".png")) };
            if let Some((n, b)) = pending.iter().find(|(n, _)| is_img(n)) { return Some(data_uri(n, b)); }
            let n = e.attachments.iter().find(|n| is_img(n))?;
            self.vaults.get(vi)?.v.attachment(&e.uuid, n).map(|b| data_uri(n, &b))
        };
        let photo_s;
        let special = match t.id.as_str() {
            "wifi" => doks::Special::Wifi { look: look() },
            "payment_service" => doks::Special::Payment { look: look() },
            "general_card" => {
                let rows = all_fields(e, t).into_iter()
                    .filter(|f| !INTERNAL_KEYS.contains(&f.key.as_str()) && !matches!(f.key.as_str(), "Notes" | "Barcode Value"))
                    .filter_map(|f| { let v = e.get(&f.key)?.trim().to_string(); (!v.is_empty()).then(|| (self.field_label(&f), if f.protected { "••••••".into() } else { v })) })
                    .collect();
                let title = if e.title.trim().is_empty() { self.type_name(t) } else { e.title.clone() };
                doks::Special::General { title, rows, qr: e.get("Barcode Value").map(String::from), look: look() }
            }
            _ => {
                let kind = doks::doc_kind(&t.id, e.get("Document Type"))?;
                photo_s = photo();
                doks::Special::Doc { kind, photo: photo_s.as_deref() }
            }
        };
        let svg = doks::special_svg(&special, &v, &labels, back, masked);
        let h = (px / 1.5858).round();
        card::rasterize(&svg, px.round() as u32, h as u32).map(slint::Image::from_rgba8_premultiplied)
    }

    /// Kleines einfarbiges Logo (Bank, sonst Netz) für die Liste: weiß mit Deckkraft, Slint färbt es im Farbschema ein.
    /// Weiße Flächen des Logos werden ausgespart, damit es auf hell und dunkel gleich wirkt.
    fn logo_image(&mut self, e: &Entry, t: &CardType) -> Image {
        let d = self.design_for(e, t);
        let network = e.get("Network").map(str::trim).filter(|v| !v.is_empty()).map(String::from);
        let logos = self.logos_for(&d, network.as_deref());
        let Some(src) = logos.short.or(logos.bank).or(logos.network) else { return Image::default() };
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
            Recent { path: ss(p), name: ss(pb.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()), missing: !pb.exists() }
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
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.opened(p, r, ms, false)));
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
                            a.opened(p, r, ms, false);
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

    fn opened(&mut self, p: PathBuf, r: Result<Vault, VaultError>, ms: u128, created: bool) {
        let w = self.w();
        w.set_busy(false);
        match r {
            Ok(v) => {
                eprintln!("Tresor geöffnet in {ms} ms");
                self.opened_at = Instant::now();
                self.st.add_recent(&v.path.to_string_lossy());
                if created || self.st.reminder_next_ms.is_none() { self.reset_reminder(); }
                let path = v.path.clone();
                self.vaults.push(OV::new(v));
                self.sync_vault_opened(self.vaults.len() - 1);
                browser_ui::broadcast(false);
                if let Some(issue) = self.vaults.last().and_then(|o| o.v.backup_issue.clone()) { eprintln!("Sicherung: {issue}"); }
                self.target = Target::Section(path, CARDS.into());
                w.set_start_mode(ss("list"));
                w.set_locked_note(false);
                self.go_home();
                let due = self.st.reminder_enabled && self.st.reminder_next_ms.is_some_and(|n| now_ms() >= n);
                if due { self.open_pw(self.vaults.len() - 1, "remind"); }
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
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.opened(path, r, ms, true)));
        });
    }

    fn lock(&mut self) {
        self.sync_lock();
        self.fx_wipe(false);
        if self.vaults.is_empty() { return; }
        browser_ui::broadcast(true);
        // Offene Rückfrage verwerfen (eine wartende Browser-Anfrage bekommt dann „abgebrochen“).
        self.confirm = None;
        self.vaults.clear();
        self.cache.clear();
        self.ed = None;
        self.de = None;
        self.te = None;
        self.selected = None;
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
    }

    // ---- Hauptansicht ------------------------------------------------------------------

    fn go_home(&mut self) {
        let w = self.w();
        w.set_page(ss("home"));
        w.set_start_as_route(false);
        self.refresh_all();
    }

    fn refresh_all(&mut self) {
        self.rebuild_nav();
        self.refresh_content();
        self.refresh_settings();
    }

    fn sections(&self, vi: usize) -> Vec<Section> {
        let o = &self.vaults[vi];
        let count = |ids: &[String]| o.live.iter().filter(|e| ids.contains(&e.type_id)).count();
        let pay: Vec<String> = o.types.iter().filter(|t| t.is_payment_card).map(|t| t.id.clone()).collect();
        let def = if pay.iter().any(|t| t == "credit_card") { "credit_card".to_string() } else { pay.first().cloned().unwrap_or_else(|| o.types[0].id.clone()) };
        let all_ids: Vec<String> = o.types.iter().map(|t| t.id.clone()).collect();
        let mut out = vec![Section { id: ALL.into(), label: self.t("sectionAll"), icon: icons::icon("apps"), count: o.live.len(), type_ids: all_ids, default_type: def.clone() }];
        let favs = o.live.iter().filter(|e| e.favorite).count();
        if favs > 0 { out.push(Section { id: FAVS.into(), label: self.t("sectionFavorites"), icon: icons::icon("star"), count: favs, type_ids: vec![], default_type: def.clone() }); }
        out.push(Section { id: CARDS.into(), label: self.t("sectionCards"), icon: icons::icon("credit_card"), count: count(&pay), type_ids: pay, default_type: def });
        for t in o.types.iter().filter(|t| !t.is_payment_card && t.id != "passport") {
            // Ausweise und Reisepässe stehen gemeinsam unter „Ausweise“.
            let ids = if t.id == "identity_card" { vec![t.id.clone(), "passport".into()] } else { vec![t.id.clone()] };
            let n = count(&ids);
            if n == 0 && !ALWAYS_SHOWN.contains(&t.id.as_str()) { continue; }
            out.push(Section { id: t.id.clone(), label: self.section_name(t), icon: type_icon(&t.icon), type_ids: ids, count: n, default_type: t.id.clone() });
        }
        let known: HashSet<&str> = o.types.iter().map(|t| t.id.as_str()).collect();
        let mut orphans: Vec<&str> = o.live.iter().map(|e| e.type_id.as_str()).filter(|id| !known.contains(id)).collect();
        orphans.sort();
        orphans.dedup();
        for id in orphans {
            let t = o.type_of(id);
            let ids = vec![id.to_string()];
            out.push(Section { id: id.into(), label: self.type_name(&t), icon: type_icon(&t.icon), count: count(&ids), type_ids: ids, default_type: id.into() });
        }
        let arch = self.archive_set(vi);
        let soon = o.live.iter().filter(|e| self.expiry_status(vi, e, &arch).is_some()).count();
        if soon > 0 { out.push(Section { id: EXPIRING.into(), label: self.t("sectionExpiring"), icon: icons::icon("schedule"), count: soon, type_ids: vec![], default_type: "credit_card".into() }); }
        out
    }

    /// Ordner, die als Archiv gelten (Name „Archiv“/„Archive“/„Archivo“) samt Unterordnern: dort keine Ablaufhinweise.
    fn archive_set(&self, vi: usize) -> HashSet<String> {
        let folders = self.vaults[vi].v.folders();
        let is_arch = |n: &str| matches!(n.trim().to_lowercase().as_str(), "archiv" | "archive" | "archivo" | "alte karten" | "old cards");
        let mut out: HashSet<String> = folders.iter().filter(|f| is_arch(&f.name)).map(|f| f.uuid.clone()).collect();
        loop {
            let before = out.len();
            for f in &folders { if out.contains(&f.parent) { out.insert(f.uuid.clone()); } }
            if out.len() == before { break; }
        }
        out
    }

    /// Ablaufzustand eines Eintrags: Some((abgelaufen, Tage bis Ablauf)), wenn abgelaufen oder innerhalb der Vorwarnzeit.
    /// Die Vorwarnzeit hängt von der Art ab (Einstellungen): Bankkarten 8 Wochen, Reisepässe 9 Monate, Ausweise 3 Monate, sonst 4 Wochen.
    fn expiry_status(&self, vi: usize, e: &Entry, archive: &HashSet<String>) -> Option<(bool, i64)> {
        if archive.contains(&e.folder) { return None; }
        let days = if let Some(x) = e.get("Expiry").filter(|x| !x.trim().is_empty()) { days_left(x)? }
            else {
                let raw = ["Expiry Date", "Valid Until"].iter().find_map(|k| e.get(k).filter(|v| !v.trim().is_empty()))?;
                let n = normalize_date(raw, "Expiry Date").unwrap_or_else(|| raw.to_string());
                let d = chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok()?;
                (d - today()).num_days()
            };
        let t = self.vaults[vi].type_of(&e.type_id);
        let w = &self.st.warn_days;
        let window = if t.is_payment_card { w[0] }
            else if t.id == "passport" || (t.id == "identity_card" && e.get("Document Type") == Some("passport")) { w[1] }
            else if t.id == "identity_card" { w[2] } else { w[3] };
        if days < 0 { Some((true, days)) } else if days <= window { Some((false, days)) } else { None }
    }

    /// Hinweistext zum Ablauf (rot = abgelaufen).
    fn entry_badge(&self, vi: usize, e: &Entry, archive: &HashSet<String>) -> (String, bool) {
        match self.expiry_status(vi, e, archive) {
            Some((true, _)) => (self.t("expired"), true),
            Some((false, d)) if d > 60 => (self.tf("expiresInMonths", &[("months", &(d / 30).to_string())]), false),
            Some((false, d)) => (self.tf("expiresInDays", &[("days", &d.to_string())]), false),
            None => (String::new(), false),
        }
    }

    fn effective_target(&mut self) -> Target {
        let ok = match &self.target {
            Target::Types | Target::Settings | Target::Help => true,
            Target::Section(p, _) | Target::Trash(p) | Target::Sync(p) => self.vault_index(p).is_some(),
        };
        if !ok { self.target = Target::Section(self.vaults[0].v.path.clone(), CARDS.into()); }
        self.target.clone()
    }

    fn rebuild_nav(&mut self) {
        if self.vaults.is_empty() { return; }
        let target = self.effective_target();
        let searching = !self.query.trim().is_empty();
        let mut items = vec![];
        let mut acts = vec![];
        let item = |kind: &str, vi: usize, icon: &str, label: String, count: String, t: &Option<Target>| NavItem {
            kind: ss(kind), vault: vi as i32, id: ss(""), label: ss(label), icon: ss(icon), count: ss(count), dirty: false,
            selected: !searching && t.as_ref() == Some(&target), closable: false,
        };
        for vi in 0..self.vaults.len() {
            let o = &self.vaults[vi];
            items.push(NavItem { kind: ss("vault"), vault: vi as i32, id: ss(""), label: ss(o.v.name()), icon: ss(""), count: ss(""), dirty: o.v.dirty, selected: false, closable: self.vaults.len() > 1 });
            acts.push(NavAct::None);
            for s in self.sections(vi) {
                let t = Some(Target::Section(o.v.path.clone(), s.id.clone()));
                items.push(item("item", vi, s.icon, s.label, s.count.to_string(), &t));
                acts.push(NavAct::Go(t.unwrap()));
            }
            let t = Some(Target::Trash(o.v.path.clone()));
            items.push(item("item", vi, icons::icon("delete_outline"), self.t("trash"), o.trash.len().to_string(), &t));
            acts.push(NavAct::Go(t.unwrap()));
            let t = Some(Target::Sync(o.v.path.clone()));
            let paired = o.v.sync_members().iter().filter(|m| m.active()).count().saturating_sub(1);
            items.push(item("item", vi, icons::icon("sync"), self.t("sync"), if paired > 0 { paired.to_string() } else { String::new() }, &t));
            acts.push(NavAct::Go(t.unwrap()));
            items.push(item("divider", vi, "", String::new(), String::new(), &None));
            acts.push(NavAct::None);
        }
        for (icon, label, t) in [("category_outlined", "manageTypes", Target::Types), ("settings_outlined", "settings", Target::Settings), ("help_outline", "help", Target::Help)] {
            let t = Some(t);
            items.push(item("item", 0, icons::icon(icon), self.t(label), String::new(), &t));
            acts.push(NavAct::Go(t.unwrap()));
        }
        items.push(item("item", 0, icons::icon("add_to_photos_outlined"), self.t("openAnotherVault"), String::new(), &None));
        acts.push(NavAct::Another);
        items.push(item("item", 0, icons::icon("lock_outline"), self.t("lockNow"), String::new(), &None));
        acts.push(NavAct::Lock);
        self.nav_acts = acts;
        self.w().set_nav(model(items));
    }

    fn go(&mut self, t: Target) {
        self.target = t;
        self.query.clear();
        self.selected = None;
        self.w().set_search(ss(""));
        self.w().set_detail_page(false);
        self.rebuild_nav();
        self.refresh_content();
    }

    fn nav_clicked(&mut self, i: usize) {
        match self.nav_acts.get(i).cloned() {
            Some(NavAct::Go(t)) => self.go(t),
            Some(NavAct::Another) => {
                let w = self.w();
                w.set_start_as_route(true);
                w.set_start_mode(ss("list"));
                w.set_locked_note(false);
                self.refresh_recent();
                w.set_page(ss("start"));
            }
            Some(NavAct::Lock) => self.lock(),
            _ => {}
        }
    }

    fn nav_close(&mut self, i: usize) {
        let Some(vi) = self.w().get_nav().row_data(i).map(|n| n.vault as usize) else { return };
        if self.vaults.len() <= 1 || vi >= self.vaults.len() { return; }
        self.sync_vault_closed(vi);
        self.vaults.remove(vi);
        self.selected = None;
        self.refresh_all();
    }

    /// Einträge der aktuellen Ansicht (Bereich oder Suche).
    fn current_items(&self) -> (Vec<(usize, String)>, String, bool, String) {
        let q = self.query.trim().to_lowercase();
        if !q.is_empty() {
            let mut v = vec![];
            for (vi, o) in self.vaults.iter().enumerate() {
                for e in &o.live { if self.matches(o, e, &q) { v.push((vi, e.uuid.clone())); } }
            }
            return (v, self.t("searchResults"), false, self.tf("noSearchResults", &[("query", self.query.trim())]));
        }
        let Target::Section(p, sid) = &self.target else { return (vec![], String::new(), false, String::new()) };
        let Some(vi) = self.vault_index(p) else { return (vec![], String::new(), false, String::new()) };
        let secs = self.sections(vi);
        let s = secs.iter().find(|s| &s.id == sid).unwrap_or(&secs[0]);
        let o = &self.vaults[vi];
        let arch = if s.id == EXPIRING { self.archive_set(vi) } else { HashSet::new() };
        let v = o.live.iter().filter(|e| match s.id.as_str() {
            ALL => true,
            FAVS => e.favorite,
            EXPIRING => self.expiry_status(vi, e, &arch).is_some(),
            _ => s.type_ids.contains(&e.type_id),
        }).map(|e| (vi, e.uuid.clone())).collect();
        let title = if self.vaults.len() > 1 { format!("{} · {}", s.label, o.v.name()) } else { s.label.clone() };
        (v, title, true, self.t("noEntries"))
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
            (Target::Settings, _) => "settings",
            (Target::Help, _) => "help",
        };
        w.set_content(ss(content));
        match content {
            "entries" => self.refresh_entries(),
            "trash" => self.refresh_trash(),
            "types" => self.refresh_types(),
            "sync" => self.refresh_sync(),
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
        if self.folder_clicked(key) { return; }
        let (vi, uuid) = parse_key(key);
        let Some(e) = self.entry_at(vi, &uuid) else { return };
        let show_card = self.vaults[vi].type_of(&e.type_id).show_as_card;
        let path = self.vaults[vi].v.path.clone();
        let same = self.selected.as_ref().is_some_and(|(p, u)| *p == path && *u == uuid);
        let w = self.w();
        if !w.get_side() {
            if !same { self.revealed.clear(); }
            self.selected = Some((path, uuid));
            self.detail_back = false;
            self.refresh_detail();
            w.set_detail_page(true);
            return;
        }
        let _ = show_card;
        if !same {
            self.selected = Some((path, uuid));
            self.detail_back = false;
            self.revealed.clear();
        }
        self.update_selection();
        self.refresh_detail();
    }

    fn selected_entry(&self) -> Option<(usize, Entry)> {
        let (p, u) = self.selected.as_ref()?;
        let vi = self.vault_index(p)?;
        Some((vi, self.vaults[vi].entry(u)?.clone()))
    }

    fn refresh_detail(&mut self) {
        let w = self.w();
        let Some((vi, e)) = self.selected_entry() else { w.set_has_detail(false); w.set_detail_page(false); return };
        let t = self.vaults[vi].type_of(&e.type_id);
        let fields = all_fields(&e, &t);
        let shows_network = fields.iter().any(|f| f.key == "Network");
        let _ = shows_network;
        let mut rows = vec![];
        let mut copy = vec![];
        let (mut on_card, mut on_card_copy) = (vec![], vec![]);
        for g in FIELD_GROUPS {
            let mut first = true;
            for f in fields.iter().filter(|f| f.group == g && !INTERNAL_KEYS.contains(&f.key.as_str())) {
                let Some(raw) = e.get(&f.key).filter(|v| !v.trim().is_empty()) else { continue };
                // Was auf der Karte steht, zeigt die offene Karte; die Tabelle enthält nur die übrigen Daten.
                if t.show_as_card && f.show_on_card && !doks::is_special(&t.id) {
                    let label = self.field_label(f);
                    let cv = if f.kind == "pan" || f.kind == "iban" { raw.replace(' ', "") } else { raw.to_string() };
                    on_card.push(DField { header: ss(""), key: ss(&f.key), label: ss(&label), value: ss(""), secret: false, revealed: false, kind: ss(&f.kind), warn: ss("") });
                    on_card_copy.push((label, cv));
                    continue;
                }
                let label = self.field_label(f);
                let secret = f.protected;
                let revealed = self.revealed.contains(&f.key);
                let display = if secret && !revealed { "••••••••".to_string() } else {
                    match f.kind.as_str() {
                        "pan" => card::format_pan(raw),
                        "select" => self.option_label(f, raw),
                        "boolean" => if raw == "true" { self.t("yes") } else { self.t("no") },
                        _ => raw.to_string(),
                    }
                };
                let warn = if matches!(f.key.as_str(), "Expiry" | "Expiry Date" | "Valid Until") { self.entry_badge(vi, &e, &self.archive_set(vi)).0 } else { String::new() };
                rows.push(DField { header: ss(if first { self.t(&format!("group_{g}")) } else { String::new() }), key: ss(&f.key), label: ss(&label),
                    value: ss(display), secret, revealed, kind: ss(&f.kind), warn: ss(warn) });
                let cv = if f.kind == "pan" || f.kind == "iban" { raw.replace(' ', "") } else { raw.to_string() };
                copy.push((label, cv));
                first = false;
            }
        }
        // Kopierknöpfe unter der Karte zuerst, dann die Tabelle (Indizes laufen über beide).
        let n_card = on_card.len() as i32;
        on_card_copy.extend(copy);
        self.detail_copy = on_card_copy;
        w.set_d_card_fields(model(on_card));
        w.set_d_card_field_count(n_card);
        let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
        w.set_d_title(ss(title));
        w.set_d_subtitle(ss(format!("{} · {}", self.type_name(&t), self.vaults[vi].v.name())));
        w.set_d_modified(ss(self.tf("modifiedOn", &[("date", &self.fmt_date(e.modified))])));
        w.set_d_favorite(e.favorite);
        w.set_d_can_autotype(cfg!(windows) && e.get("Password").is_some());
        w.set_d_fields(model(rows));
        w.set_d_neuigkeit(!self.abweichungen(&e, &t).is_empty());
        w.set_d_attachments(smodel(e.attachments.clone()));
        w.set_d_show_card(t.show_as_card);
        if t.show_as_card {
            let d = self.design_for(&e, &t);
            w.set_d_portrait(d.orientation == Orientation::Portrait && !doks::is_special(&t.id));
            w.set_d_portrait_back(d.side_orientation(true) == Orientation::Portrait && !doks::is_special(&t.id));
            // Beide Seiten bereitstellen; die Oberfläche dreht animiert zwischen ihnen.
            let front = self.card_image(vi, &e, false, true, CARD_DETAIL_W);
            let back = self.card_image(vi, &e, true, true, CARD_DETAIL_W);
            let mixed = !doks::is_special(&t.id) && d.orientation != d.side_orientation(true);
            let frames = if mixed { card::flip_frames(&front, &back, (CARD_DETAIL_W / 1.5858 * self.scale()).round() as u32, 19) } else { vec![] };
            w.set_d_frames(model(frames));
            w.set_d_card(front);
            w.set_d_card_back(back);
            w.set_d_back(self.detail_back);
        }
        w.set_has_detail(true);
    }

    fn d_flip(&mut self) { self.detail_back = !self.detail_back; self.refresh_detail(); }

    /// Klick auf die offene Karte (fx, fy = Anteil von Breite/Höhe): Feld kopieren, sonst umdrehen.
    fn d_card_tap(&mut self, fx: f32, fy: f32) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let t = self.vaults[vi].type_of(&e.type_id);
        if doks::is_special(&t.id) { self.d_flip(); return; }
        let d = self.design_for(&e, &t);
        let face = Self::face_of(&e, &t, false);
        let hit = card::field_at(&d, &face, self.detail_back, self.style(), fx as f64, fy as f64)
            .and_then(|k| e.get(k).map(|v| (k, v.trim().to_string())));
        match hit {
            Some((k, v)) => {
                let label = t.field(k).map(|f| self.field_label(f)).unwrap_or_else(|| k.to_string());
                let v = if k == "Card Number" { v.replace(' ', "") } else { v };
                self.copy_value(&label, v);
            }
            None => self.d_flip(),
        }
    }

    /// Offene Karte verdecken (Esc, Klick daneben).
    fn d_close(&mut self) {
        if self.selected.is_none() { return; }
        self.selected = None;
        self.detail_back = false;
        self.revealed.clear();
        self.update_selection();
        self.refresh_detail();
    }

    fn d_reveal(&mut self, i: usize) {
        let Some(f) = self.w().get_d_fields().row_data(i) else { return };
        let k = f.key.to_string();
        if !self.revealed.remove(&k) { self.revealed.insert(k); }
        self.refresh_detail();
    }

    fn copy_value(&mut self, label: &str, value: String) {
        let secs = self.st.clipboard_secs;
        // Zusätzlich „bis zum ersten Einfügen“: verzögerte Bereitstellung (nur Windows).
        #[cfg(windows)]
        let once = self.st.clipboard_once && clip_win::copy_once(&value);
        #[cfg(not(windows))]
        let once = false;
        let ok = if once { Ok(()) } else { arboard::Clipboard::new().and_then(|mut c| c.set_text(value.clone())) };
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
        if let Err(e) = r { self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None); }
        if let Some(o) = self.vaults.get_mut(vi) { o.refresh(); }
        self.rebuild_nav();
        self.refresh_content();
        true
    }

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
        if let Some(SnackAct::Undo(p, uuid)) = self.snack_act.take() {
            if let Some(vi) = self.vault_index(&p) {
                let r = self.vaults[vi].v.restore(&uuid);
                self.after_change(vi, r);
            }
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
        let html = notfall::sheet_html(&o.v, &o.live, self.lang, &bdir, second.as_deref());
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
        if !ok { return; }
        match act {
            ConfirmAct::Browser(a) => self.br_confirmed(a),
            ConfirmAct::WipeExport => self.fx_wipe(true),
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
        let Target::Section(p, sid) = self.target.clone() else { return };
        let Some(vi) = self.vault_index(&p) else { return };
        let def = self.sections(vi).into_iter().find(|s| s.id == sid).map(|s| s.default_type).unwrap_or_else(|| "credit_card".into());
        let id = if self.vaults[vi].types.iter().any(|t| t.id == def) { def } else { self.vaults[vi].types[0].id.clone() };
        let work = self.vaults[vi].v.new_entry(&id);
        self.open_editor(vi, work, true);
    }

    fn d_edit(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        self.open_editor(vi, e, false);
    }

    fn open_editor(&mut self, vi: usize, work: Entry, is_new: bool) {
        let custom = parse_extra_fields(work.values.get(EXTRA_FIELDS_KEY).map(String::as_str));
        let bm = self.bm_neu(&work, &self.vaults[vi].type_of(&work.type_id), is_new);
        let ed = Ed { vi, is_new, title: work.title.clone(), work, custom, pending: vec![], bank: None, bank_manual: false, bm, dirty: false,
                      back: false, more: false, revealed: HashSet::new(), rows: vec![], preview_w: 388.0, tpl: vec![] };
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
        for g in FIELD_GROUPS {
            for f in t.fields.iter().filter(|f| f.group == g && !INTERNAL_KEYS.contains(&f.key.as_str())) { rows.push(EdRow::Field(f.clone(), false)); }
        }
        // Zahlkarten: Nummer, Bank, Produkt, Kartenname, dann Netz und Art. Sonst der Titel zuerst.
        if t.is_payment_card {
            let mut vorne = vec![];
            for key in ["Card Number", "Issuer", "Product", "", "Network", "Card Kind"] {
                if key.is_empty() { vorne.push(EdRow::Title); }
                else if let Some(i) = rows.iter().position(|r| matches!(r, EdRow::Field(f, _) if f.key == key)) { vorne.push(rows.remove(i)); }
            }
            vorne.append(&mut rows);
            rows = vorne;
        } else {
            rows.insert(0, EdRow::Title);
        }
        if t.show_as_card { rows.push(EdRow::Design); }
        let ed = self.ed.as_ref().unwrap();
        let type_keys: HashSet<&str> = t.fields.iter().map(|f| f.key.as_str()).collect();
        let mut known: HashSet<String> = type_keys.iter().map(|s| s.to_string()).collect();
        for f in &ed.custom { if !type_keys.contains(f.key.as_str()) { known.insert(f.key.clone()); rows.push(EdRow::Field(f.clone(), true)); } }
        let mut orphans: Vec<&String> = ed.work.values.keys().filter(|k| !INTERNAL_KEYS.contains(&k.as_str()) && !known.contains(*k)).collect();
        orphans.sort();
        for k in orphans { rows.push(EdRow::Field(FieldDef::custom(k, "text"), true)); }
        rows.push(EdRow::Add);

        let mut out = vec![];
        let mut last_group = String::new();
        let mut custom_header = false;
        let fokus = self.ed.as_ref().unwrap().bm.fokus;
        for r in &rows {
            let mut header = String::new();
            let mut ef = EField { key: ss(""), label: ss(""), kind: ss(""), value: ss(""), options: smodel(vec![]), idx: 0, secret: false, revealed: false,
                                  header: ss(""), error: ss(""), hint: ss(""), custom: false, generator: false,
                                  note: ss(""), warn: false, choose: ss(""), list: 0, focus: false };
            match r {
                EdRow::Title => { ef.kind = ss("_title"); ef.label = ss(self.t(if t.is_payment_card { "cardName" } else { "field_title" })); }
                EdRow::Design => { ef.kind = ss("_design"); header = self.t("design"); }
                EdRow::Add => { ef.kind = ss("_add"); if !custom_header { header = self.t("customFields"); } }
                EdRow::Field(f, custom) => {
                    if *custom { if !custom_header { header = self.t("customFields"); custom_header = true; } }
                    else if f.group != last_group { header = self.t(&format!("group_{}", f.group)); last_group = f.group.clone(); }
                    let v = ed.work.get(&f.key).unwrap_or("").to_string();
                    ef.key = ss(&f.key);
                    ef.label = ss(self.field_label(f));
                    ef.custom = *custom;
                    let kind = match f.kind.as_str() { "select" | "boolean" | "multiline" => f.kind.as_str(), "secret" | "password" => "text", k => k };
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
                    let z = self.ed_zusatz(&f.key);
                    if t.is_payment_card && f.key == "Issuer" {
                        ef.label = ss(self.t("bankOrIssuer"));
                        ef.hint = ss(self.ed_erkannt());
                    }
                    ef.note = ss(z.note);
                    ef.warn = z.warn;
                    ef.choose = ss(z.choose);
                    ef.list = z.list;
                }
            }
            ef.header = ss(header);
            out.push(ef);
        }
        let ed = self.ed.as_mut().unwrap();
        ed.rows = rows;
        ed.bm.fokus = false;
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
                        || old.note != r.note || old.warn != r.warn || old.choose != r.choose || old.list != r.list || gefuellt
                        || (old.kind == "select" && old.value != r.value) {
                        let mut n = r;
                        if n.kind != "select" && n.kind != "boolean" && !gefuellt { n.value = old.value.clone(); }
                        m.set_row_data(i, n);
                    }
                }
            }
        }
        // Kopfzeilen
        let names: Vec<String> = self.vaults[self.ed.as_ref().unwrap().vi].types.iter().map(|t| self.type_name(t)).collect();
        let tidx = self.vaults[self.ed.as_ref().unwrap().vi].types.iter().position(|x| x.id == t.id).map(|i| i as i32).unwrap_or(-1);
        w.set_ed_types(smodel(names));
        w.set_ed_type_index(tidx);
        w.set_ed_show_card(t.show_as_card);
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

    fn ed_face(&self, masked: bool) -> Face { let ed = self.ed.as_ref().unwrap(); Self::face_of(&ed.work, &self.ed_type(), masked) }

    fn ed_preview(&mut self) {
        let Some(ed) = self.ed.as_ref() else { return };
        if !self.ed_type().show_as_card { return; }
        let px = (ed.preview_w * self.scale()).round() as f64;
        if let Some(img) = self.special_image(ed.vi, &ed.work, &self.ed_type(), ed.back, false, px.max(64.0), &ed.pending) {
            let w = self.w();
            w.set_ed_portrait(false);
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

    /// Vorlagen im Editor: Vorschläge zur Bank bzw. Grundmuster, mit „Weitere“ alle Banken.
    fn ed_templates(&mut self) {
        let Some(ed) = self.ed.as_ref() else { return };
        let face = { let mut f = self.ed_face(true); if f.number.is_none() { f.number = Some("4111111111111111".into()); f.masked = true; } f };
        let bank = ed.bank.as_deref().and_then(|b| self.tpl.bank(b));
        let mut list: Vec<(CardDesign, String, String, Face)> = vec![];
        let head = match bank { Some(b) => format!("Vorschläge für {}", b.name), None => "Vorschläge".into() };
        if let Some(b) = bank {
            for (i, p) in b.products.iter().enumerate() {
                let f = Face { issuer: Some(b.name.clone()), product: Some(p.product.clone()), network: p.network.clone().or(face.network.clone()), ..face.clone() };
                list.push((p.design.clone(), p.product.clone(), if i == 0 { head.clone() } else { String::new() }, f));
            }
        } else {
            for (i, d) in self.tpl.base.iter().enumerate() { list.push((d.clone(), d.name.clone(), if i == 0 { head.clone() } else { String::new() }, face.clone())); }
        }
        if ed.more {
            if bank.is_some() {
                for (i, d) in self.tpl.base.iter().enumerate() { list.push((d.clone(), d.name.clone(), if i == 0 { "Grundmuster".into() } else { String::new() }, face.clone())); }
            }
            let mut banks: Vec<&templates::BankProfile> = self.tpl.banks.iter().filter(|b| Some(b.id.as_str()) != ed.bank.as_deref() && !b.products.is_empty()).collect();
            banks.sort_by(|a, b| a.country.cmp(&b.country).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
            for b in banks {
                for (i, p) in b.products.iter().enumerate() {
                    let f = Face { issuer: Some(b.name.clone()), product: Some(p.product.clone()), network: p.network.clone().or(face.network.clone()), ..face.clone() };
                    list.push((p.design.clone(), p.product.clone(), if i == 0 { format!("{} · {}", country_name(&b.country), b.name) } else { String::new() }, f));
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

    fn ed_field_edited(&mut self, i: usize, text: String) {
        let Some(f) = self.ed_field_def(i) else { return };
        let ed = self.ed.as_mut().unwrap();
        ed.dirty = true;
        if f.kind == "pan" {
            ed.work.set(&f.key, &templates::digits(&text));
        } else {
            let v = match f.kind.as_str() { "expiry" | "date" => text.trim().to_string(), _ => text.clone() };
            ed.work.set(&f.key, &v);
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

    fn ed_reveal(&mut self, i: usize) {
        let Some(f) = self.ed_field_def(i) else { return };
        let ed = self.ed.as_mut().unwrap();
        if !ed.revealed.remove(&f.key) { ed.revealed.insert(f.key); }
        self.ed_rebuild(false);
    }

    fn ed_type_changed(&mut self, idx: usize) {
        let vi = self.ed.as_ref().unwrap().vi;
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
            #[cfg(windows)]
            Some(ListAct::AutoType(h, list)) => self.autotype_chosen(h, list, i),
            #[cfg(not(windows))]
            Some(ListAct::AutoType(..)) => {}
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
        let Some(mut d) = self.tpl.design_by_id(id).cloned() else { return };
        // Wechsel auf ein allgemeines Muster: das Banklogo der bisherigen Karte mitnehmen.
        if d.bank_logo_ref.is_none() && bank_logo_of_design_id(&d.id).is_none() {
            let old = self.ed_design();
            d.bank_logo_ref = old.bank_logo_ref.clone().or_else(|| bank_logo_of_design_id(&old.id).map(|n| format!("asset:logos/{n}.svg")));
            if d.bank_logo_ref.is_some() { d.bank_logo_position = old.bank_logo_position; d.logo_tint = old.logo_tint; }
        }
        self.ed_set_design(d);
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
                let mut f = FieldDef::custom(&name, kind);
                f.custom_label = Some(name.clone());
                f.protected = w.get_input_protected() || kind == "secret" || kind == "password";
                f.group = if matches!(act, InputAct::TypeField) { FIELD_GROUPS[w.get_input_group().clamp(0, 8) as usize].to_string() } else { "other".into() };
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
            InputAct::RenameField(i) => {
                w.set_input_open(false);
                if name.is_empty() { return; }
                if let Some(f) = self.te.as_mut().unwrap().fields.get_mut(i) { f.custom_label = Some(name); f.label_key = None; }
                self.te_refresh();
            }
        }
    }

    fn ed_remove_field(&mut self, i: usize) {
        let Some(f) = self.ed_field_def(i) else { return };
        let ed = self.ed.as_mut().unwrap();
        ed.custom.retain(|d| d.key != f.key);
        ed.work.set(&f.key, "");
        ed.dirty = true;
        self.ed_rebuild(true);
    }

    fn ed_generate(&mut self, i: usize) {
        self.gen_target = Some(i);
        self.w().set_gen_open(true);
        self.gen_refresh();
    }

    fn gen_refresh(&mut self) {
        let w = self.w();
        let pw = settings::generate(w.get_gen_length() as usize, w.get_gen_lower(), w.get_gen_upper(), w.get_gen_digits(), w.get_gen_symbols(), w.get_gen_ambiguous()).unwrap_or_default();
        let lvl = settings::strength(&pw);
        let key = ["strength_veryWeak", "strength_weak", "strength_fair", "strength_strong", "strength_veryStrong"][lvl.min(4)];
        w.set_gen_strength(ss(format!("{}: {} ({} bit)", self.t("strength"), self.t(key), settings::entropy_bits(&pw).round())));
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
        let w = self.w();
        let ed = self.ed.as_mut().unwrap();
        for f in t.fields.iter().chain(ed.custom.iter()) {
            if f.kind == "expiry" {
                if let Some(v) = ed.work.get(&f.key).map(String::from) {
                    match templates::normalize_expiry(&v) { Some(n) => ed.work.set(&f.key, &n), None => { w.set_ed_error(ss(self.t_or("invalidExpiry", "MM/JJ"))); return; } }
                }
            }
            if f.kind == "date" {
                if let Some(n) = ed.work.get(&f.key).and_then(|v| normalize_date(v, &f.key)) { ed.work.set(&f.key, &n); }
            }
        }
        let extra = if ed.custom.is_empty() { String::new() } else { serde_json::Value::Array(ed.custom.iter().map(FieldDef::to_json).collect()).to_string() };
        ed.work.set(EXTRA_FIELDS_KEY, &extra);
        let title = w.get_ed_entry_title().trim().to_string();
        ed.work.title = if title.is_empty() { auto } else { title };
        ed.work.modified = chrono::Utc::now().naive_utc();
        let vi = ed.vi;
        let work = ed.work.clone();
        let pending = std::mem::take(&mut ed.pending);
        let (bank, manual) = (ed.bank.clone(), ed.bank_manual);
        w.set_ed_saving(true);
        let mut r = self.vaults[vi].v.upsert(&work);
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
        self.ed = None;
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
        let logo_names: Vec<String> = self.logo_dir.as_ref().and_then(|dir| std::fs::read_dir(dir).ok()).map(|rd| {
            let mut v: Vec<String> = rd.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".svg").map(String::from)).collect();
            v.sort_by_key(|n| n.to_lowercase());
            v
        }).unwrap_or_default();
        // Logo der Bank: aus der Kartennummer/Bankwahl im Editor, sonst aus dem bisherigen Bank-Design.
        let bank_logo = ed.bank.as_deref().map(bank_logo_name).or_else(|| bank_logo_of_design_id(&d.id)).filter(|n| logo_names.contains(n));
        let names: Vec<String> = std::iter::once(self.t("design_logoNone")).chain(logo_names.iter().map(|n| self.logo_label(n))).collect();
        self.de = Some(De { design: d, shape: 0, preview_w: 420.0, face, background: bg, logos, logo_names, bank_logo });
        let w = self.w();
        w.set_de_logos(smodel(names));
        w.set_shape_kinds(smodel(["design_shape_none", "design_shape_curve", "design_shape_diagonal", "design_shape_wave", "design_shape_band", "design_shape_arc", "design_shape_circle", "design_shape_split"].map(|k| self.t(k)).to_vec()));
        w.set_pattern_kinds(smodel(["design_pattern_none", "design_pattern_guilloche", "design_pattern_carbon", "design_pattern_dots", "design_pattern_lines", "design_pattern_waves", "design_pattern_grid", "design_pattern_brushed"].map(|k| self.t(k)).to_vec()));
        w.set_finish_kinds(smodel(["design_finish_matte", "design_finish_gloss", "design_finish_metallic", "design_finish_holographic"].map(|k| self.t(k)).to_vec()));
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

    fn de_layer(de: &mut De) -> &mut ShapeLayer {
        while de.design.shapes.len() <= de.shape {
            let base = de.design.base.colors[0];
            de.design.shapes.push(ShapeLayer { kind: ShapeKind::None, fill: Gradient::solid(shift(base)), position: 0.6, size: 0.5, mirror: false, opacity: 0.9 });
        }
        &mut de.design.shapes[de.shape]
    }

    fn de_set(&mut self, what: &str, v: f32) {
        let Some(de) = self.de.as_mut() else { return };
        let d = &mut de.design;
        let i = v.round() as i32;
        match what {
            "gradient" => {
                if v > 0.5 { let c = d.base.colors[0]; d.base.colors = vec![c, shift(c)]; if d.base.angle == 0.0 { d.base.angle = 135.0; } }
                else { d.base.colors.truncate(1); }
            }
            "angle" => d.base.angle = v.round() as f64,
            "s-kind" => {
                let k = ShapeKind::from_index(i);
                if k == ShapeKind::None { if de.shape < de.design.shapes.len() { de.design.shapes.remove(de.shape); } }
                else { let base = de.design.base.colors[0]; let l = Self::de_layer(de); if l.kind == ShapeKind::None { l.fill = Gradient::solid(shift(base)); } l.kind = k; }
            }
            "s-position" => Self::de_layer(de).position = v as f64,
            "s-size" => Self::de_layer(de).size = v as f64,
            "s-opacity" => Self::de_layer(de).opacity = v as f64,
            "s-mirror" => Self::de_layer(de).mirror = v > 0.5,
            "p-kind" => {
                let k = PatternKind::from_index(i);
                if k == PatternKind::None { d.pattern = None; }
                else { let p = d.pattern.get_or_insert(PatternLayer { kind: k, color: 0xFFFFFFFF, opacity: 0.08, scale: 1.0 }); p.kind = k; }
            }
            "p-opacity" => if let Some(p) = d.pattern.as_mut() { p.opacity = v as f64 },
            "p-scale" => if let Some(p) = d.pattern.as_mut() { p.scale = v as f64 },
            "finish" => d.finish = FinishKind::from_index(i),
            "text-style" => d.text_style = TextStyleKind::from_index(i),
            "chip" => d.chip = ChipKind::from_index(i),
            "contactless" => d.contactless = v > 0.5,
            "number" => d.number_placement = NumberPlacement::from_index(i),
            "orientation" => d.orientation = Orientation::from_index(i),
            "logo-pos" => d.bank_logo_position = LogoPosition::from_index(i),
            "logo" => d.bank_logo_ref = Some(match i { 0 => "none".into(), _ => de.logo_names.get(i as usize - 1).map(|n| format!("asset:logos/{n}.svg")).unwrap_or_else(|| "none".into()) }),
            "logo-bank" => if let Some(n) = &de.bank_logo { d.bank_logo_ref = Some(format!("asset:logos/{n}.svg")); },
            "logo-tint" => d.logo_tint = if v > 0.5 { Some(d.logo_tint.unwrap_or(0xFFFFFFFF)) } else { None },
            _ => {}
        }
        if what.starts_with("logo") && what != "logo-pos" {
            let network = de.face.network.clone();
            let d = de.design.clone();
            let logos = self.logos_for(&d, network.as_deref());
            if let Some(de) = self.de.as_mut() { de.logos = logos; }
        }
        self.de_refresh();
    }

    fn de_pick(&mut self, target: &str) {
        let Some(de) = self.de.as_ref() else { return };
        let d = &de.design;
        let c = match target {
            "c1" => d.base.colors[0], "c2" => *d.base.colors.last().unwrap(),
            "s" => d.shapes.get(de.shape).map(|l| l.fill.colors[0]).unwrap_or(0xFF808080),
            "p" => d.pattern.as_ref().map(|p| p.color).unwrap_or(0xFFFFFFFF), "l" => d.logo_tint.unwrap_or(0xFFFFFFFF), _ => d.text_color,
        };
        self.color_target = target.into();
        let w = self.w();
        w.set_color_hex(ss(format!("#{:06X}", c & 0xFFFFFF)));
        w.set_color_error(ss(""));
        w.set_color_open(true);
    }

    fn color_chosen(&mut self, c: u32) {
        self.w().set_color_open(false);
        let Some(de) = self.de.as_mut() else { return };
        match self.color_target.as_str() {
            "c1" => de.design.base.colors[0] = c,
            "c2" => { if de.design.base.colors.len() < 2 { de.design.base.colors.push(c) } else { *de.design.base.colors.last_mut().unwrap() = c } }
            "s" => Self::de_layer(de).fill = Gradient::solid(c),
            "p" => if let Some(p) = de.design.pattern.as_mut() { p.color = c },
            "l" => de.design.logo_tint = Some(c),
            _ => de.design.text_color = c,
        }
        self.de_refresh();
    }

    fn de_export(&mut self) {
        let Some(de) = self.de.as_ref() else { return };
        let name = format!("{}.svg", if de.design.name.is_empty() { "Karte" } else { &de.design.name });
        let Some(p) = rfd::FileDialog::new().set_file_name(&name).add_filter("SVG", &["svg"]).save_file() else { return };
        let svg = card::design_to_svg(&de.design, &Face { masked: true, ..de.face.clone() }, false, self.style(), &de.logos, de.background.as_deref());
        if let Err(e) = std::fs::write(&p, svg) { self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None); }
    }

    fn de_apply(&mut self) {
        let Some(mut de) = self.de.take() else { return };
        de.design.shapes.retain(|l| l.kind != ShapeKind::None);
        self.w().set_de_open(false);
        if de.design.id.is_empty() || !de.design.id.starts_with("custom") {
            // Wird aus einem Bank-Design ein eigenes, bleibt das Banklogo fest eingetragen (sonst stünde nur der Bankname als Text da).
            if de.design.bank_logo_ref.is_none() { de.design.bank_logo_ref = bank_logo_of_design_id(&de.design.id).map(|n| format!("asset:logos/{n}.svg")); }
            de.design.id = "custom".into();
        }
        self.ed_set_design(de.design);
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
                 payment: t.is_payment_card, default_design: t.default_design_id.clone(), fields: t.fields.clone() }
        } else {
            // Auch eingebaute Typen sind bearbeitbar: gespeichert wird eine überlagernde Fassung im Tresor.
            Te { vi, id: Some(t.id.clone()), readonly: false, name: self.type_name(&t), icon: t.icon.clone(), show_card: t.show_as_card,
                 payment: t.is_payment_card, default_design: t.default_design_id.clone(), fields: t.fields.clone() }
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
        self.te = Some(Te { vi, id: None, readonly: false, name: String::new(), icon: "credit_card".into(), show_card: true, payment: false, default_design: None, fields: vec![] });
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
        let rows: Vec<TField> = te.fields.iter().map(|f| TField { label: ss(self.field_label(f)),
            sub: ss(format!("{} · {}{}", self.t(&format!("fieldKind_{}", f.kind)), self.t(&format!("group_{}", f.group)), if f.protected { " · 🔒" } else { "" })) }).collect();
        w.set_te_fields(model(rows));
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
        self.te_refresh();
    }

    fn te_save(&mut self) {
        let Some(te) = self.te.as_ref() else { return };
        let name = self.w().get_te_name().trim().to_string();
        let name = if name.is_empty() { te.name.trim().to_string() } else { name };
        if name.is_empty() { self.w().set_te_error(ss(self.t("fieldRequired"))); return; }
        let id = te.id.clone().unwrap_or_else(|| { let mut b = [0u8; 16]; let _ = getrandom::fill(&mut b); format!("custom.{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>()) });
        // Eingebauter Typ: Kennung bleibt, unveränderter Name bleibt übersetzbar.
        let orig = types::builtin_type(&id);
        let (name_key, custom_name) = match orig {
            Some(b) if self.type_name(b) == name => (b.name_key.clone(), None),
            _ => (None, Some(name)),
        };
        let t = CardType { id, name_key, custom_name, icon: te.icon.clone(), built_in: orig.is_some(), is_payment_card: te.payment, show_as_card: te.show_card,
                           default_design_id: te.default_design.clone(), fields: te.fields.clone() };
        let vi = te.vi;
        let r = self.vaults[vi].v.save_type(t);
        self.te = None;
        self.w().set_te_open(false);
        self.after_change(vi, r);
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
        let lang = self.st.locale.as_deref().and_then(|l| i18n::LANGS.iter().position(|c| l.starts_with(c))).map_or(0, |i| i + 1);
        let mut items = vec![self.t("languageSystem")];
        items.extend(i18n::LANG_NAMES.iter().map(|s| s.to_string()));
        w.set_st_lang_items(smodel(items));
        w.set_st_lang(lang as i32);
        w.set_st_text(match self.st.global_embossed { None => 0, Some(true) => 1, Some(false) => 2 });
        w.set_st_idle(IDLE_SECS.iter().position(|s| *s == self.st.idle_secs).unwrap_or(2) as i32);
        w.set_st_bg(BG_SECS.iter().position(|s| *s == self.st.background_secs).unwrap_or(4) as i32);
        w.set_st_clip(CLIP_SECS.iter().position(|s| *s == self.st.clipboard_secs).unwrap_or(2) as i32);
        w.set_st_reminder(self.st.reminder_enabled);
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
        w.set_st_clip_items(smodel(CLIP_SECS.iter().map(|s| if *s == NEVER { self.t("clipForgetOnly") } else { self.duration_label(*s) }).collect()));
        w.set_vault_names(smodel(self.vaults.iter().map(|o| o.v.name()).collect()));
        w.set_hello_available(self.hello_available);
        w.set_st_hello(model(self.vaults.iter().map(|o| hello_enabled(&o.v.path)).collect()));
        self.refresh_bankdaten_settings();
    }

    fn st_changed(&mut self, what: &str, i: i32) {
        let i = i.max(0) as usize;
        match what {
            "lang" => {
                self.st.locale = i.checked_sub(1).and_then(|k| i18n::LANGS.get(k)).map(|s| s.to_string());
                self.lang = self.st.lang_index();
                self.w().global::<L>().set_lang(self.lang as i32);
            }
            "text" => { self.st.global_embossed = [None, Some(true), Some(false)][i.min(2)]; self.cache.clear(); }
            "idle" => self.st.idle_secs = IDLE_SECS[i.min(IDLE_SECS.len() - 1)],
            "bg" => self.st.background_secs = BG_SECS[i.min(BG_SECS.len() - 1)],
            "clip" => self.st.clipboard_secs = CLIP_SECS[i.min(CLIP_SECS.len() - 1)],
            w if w.starts_with("warn") => { let k: usize = w[4..].parse().unwrap_or(3); self.st.warn_days[k.min(3)] = WARN_DAYS[i.min(WARN_DAYS.len() - 1)]; }
            "theme" => self.st.theme = i.min(2),
            "icons" => { self.st.list_icons = i < 2; self.st.list_thumbs = i == 0; }
            "iconsize" => { self.st.icons_large = i == 1; }
            "detail" => self.st.detail_compact = i == 0,
            "cliponce" => self.st.clipboard_once = i == 1,
            "land" => self.land_gewaehlt(i),
            "browser" => { self.br_toggle(i == 1); return; }
            "reminder" => { self.st.reminder_enabled = i == 1; if i == 1 && self.st.reminder_next_ms.is_none() { self.reset_reminder(); } }
            _ => {}
        }
        self.st.save();
        if what == "lang" || what == "text" || what == "iconsize" || what.starts_with("warn") { self.refresh_all(); } else { self.refresh_settings(); }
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

    fn reset_reminder(&mut self) {
        self.st.reminder_stage = 0;
        self.st.reminder_next_ms = Some(now_ms() + settings::REMINDER_DAYS[0] * 86_400_000);
        self.st.save();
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
                self.st.reminder_stage = if self.st.reminder_next_ms.is_none() { 0 } else { (self.st.reminder_stage + 1).min(settings::REMINDER_DAYS.len() - 1) };
                self.st.reminder_next_ms = Some(now_ms() + settings::REMINDER_DAYS[self.st.reminder_stage] * 86_400_000);
                self.st.save();
                clear_pw(&w); w.set_pw_mode(ss(""));
                self.snack(self.t("reminderCorrect"), None);
            } else { w.set_pw_error(ss(self.t("reminderWrong"))); }
            return;
        }
        if mode == "change" && !self.vaults[vi].v.verify_password(&a) { w.set_pw_error(ss(self.t("wrongPassword"))); return; }
        if b.chars().count() < MIN_PW { w.set_pw_error(ss(self.tf("passwordTooShort", &[("min", &MIN_PW.to_string())]))); return; }
        if b != c { w.set_pw_error(ss(self.t("passwordsDoNotMatch"))); return; }
        match self.vaults[vi].v.change_password(&b) {
            Ok(()) => {
                clear_pw(&w); w.set_pw_mode(ss("")); self.reset_reminder();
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
        if w.get_pw_mode() == "remind" {
            self.st.reminder_stage = 0;
            self.st.reminder_next_ms = Some(now_ms() + settings::REMINDER_DAYS[0] * 86_400_000);
            self.st.save();
        }
        clear_pw(&w); w.set_pw_mode(ss(""));
    }

    // ---- Sperre ---------------------------------------------------------------------------

    fn tick(&mut self) {
        self.sync_tick();
        if let Some(issue) = vault::take_second_issue() { self.snack(issue, None); }
        if self.fx_export.as_ref().is_some_and(|(_, t)| t.elapsed() >= import_ui::FX_EXPORT_LIFETIME) { self.fx_wipe(true); }
        // Kopie „bis zum ersten Einfügen“ wurde eingefügt (oder ersetzt): Hinweis weg.
        #[cfg(windows)]
        if clip_win::take_done() && self.clip_once {
            self.clip_timer.stop();
            self.clip_value = None;
            self.w().set_clip_note(ss(""));
        }
        if self.vaults.is_empty() { self.hidden_since = None; return; }
        // Leerlauf zählt frühestens ab dem Entsperren, sonst sperrt eine lange Pause davor sofort wieder.
        let idle = idle_secs().min(self.opened_at.elapsed().as_secs());
        if idle >= self.st.idle_secs { self.lock(); return; }
        let hidden = self.w().window().is_minimized() || screen_locked();
        if hidden {
            let since = *self.hidden_since.get_or_insert_with(Instant::now);
            if since.elapsed().as_secs() >= self.st.background_secs { self.hidden_since = None; self.lock(); }
        } else { self.hidden_since = None; }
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

fn country_name(code: &str) -> String {
    match code.to_uppercase().as_str() {
        "DE" => "Deutschland", "AT" => "Österreich", "CH" => "Schweiz", "PE" => "Peru", "ES" => "Spanien", "FR" => "Frankreich", "IT" => "Italien",
        "NL" => "Niederlande", "PL" => "Polen", "PT" => "Portugal", "GB" | "UK" => "Vereinigtes Königreich", "US" => "USA", "" => "Ohne Land", c => return c.to_string(),
    }.into()
}

/// Felder des Typs, eigene Zusatzfelder und übrige Werte ohne Definition.
fn all_fields(e: &Entry, t: &CardType) -> Vec<FieldDef> {
    let mut out = t.fields.clone();
    let mut known: HashSet<String> = t.fields.iter().map(|f| f.key.clone()).collect();
    for f in parse_extra_fields(e.values.get(EXTRA_FIELDS_KEY).map(String::as_str)) { if known.insert(f.key.clone()) { out.push(f); } }
    let mut rest: Vec<&String> = e.values.keys().filter(|k| !INTERNAL_KEYS.contains(&k.as_str()) && !known.contains(*k)).collect();
    rest.sort();
    for k in rest { out.push(FieldDef::custom(k, "text")); }
    out
}

fn forget_once() {
    #[cfg(windows)]
    clip_win::forget();
}

/// Zwischenablage leeren, falls dort noch genau dieser Wert liegt (fremde Kopien bleiben).
fn clear_clip_if(value: &str) {
    if let Ok(mut c) = arboard::Clipboard::new() {
        if c.get_text().ok().as_deref() == Some(value) { let _ = c.set_text(String::new()); let _ = c.clear(); }
    }
}

fn logo_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CARDFOLD_LOGOS").map(PathBuf::from).filter(|p| p.is_dir()) { return Some(p); }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if let Some(p) = [dir.join("logos"), dir.join("../../../cardfold/assets/brand/logos")].into_iter().find(|p| p.is_dir()) { return Some(p); }
    // Sonst die eingebauten Logos einmalig in den lokalen Programmordner auspacken.
    let out = datenort::cache_dir().join(format!("logos-{}", env!("CARGO_PKG_VERSION")));
    std::fs::create_dir_all(&out).ok()?;
    for (name, bytes) in embedded_logos::LOGOS {
        let p = out.join(name);
        if std::fs::metadata(&p).map(|m| m.len() as usize) .ok() != Some(bytes.len()) { std::fs::write(&p, bytes).ok()?; }
    }
    Some(out)
}

mod embedded_logos { include!(concat!(env!("OUT_DIR"), "/logos.rs")); }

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

fn main() {
    // Aufruf durch die Deinstallation: Spuren entfernen, kein Fenster.
    #[cfg(windows)]
    if std::env::args_os().nth(1).is_some_and(|a| a == "--aufraeumen") { aufraeumen::run(); return; }
    let t0 = Instant::now();
    // Reste eines früheren Notfallblatts (z. B. nach Absturz) aus dem Temp-Ordner entfernen.
    if let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("Cardfold Notfallblatt ") && n.ends_with(".html") { let _ = import::wipe_file(&e.path()); }
        }
    }
    let st = Settings::load();
    *vault::secondary_backup_dir().lock().unwrap() = st.second_backup.clone();
    let w = AppWindow::new().expect("Fenster");
    w.set_build_info(build_info().into());
    let lang = st.lang_index();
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
        daten, daten_bisher, wahl: None, laedt: false,
        w: w.as_weak(), st, lang, tpl: Templates::load(), logo_dir: logo_dir(), vaults: vec![], target: Target::Settings, nav_acts: vec![], query: String::new(),
        items: vec![], selected: None, back: false, detail_back: false, revealed: HashSet::new(), detail_copy: vec![], tile_w: 312.0, cache: HashMap::new(),
        tiles, rows, unlock_path: None, hello_available: false, nv_folder: None, ed: None, de: None, color_target: String::new(), te: None, types_vault: 0, confirm: None,
        input: None, list: None, fo: None, ed_folder_ids: vec![], gen_target: None, pw_vault: 0, snack_act: None, snack_timer: Timer::default(), clip_timer: Timer::default(), clip_value: None, clip_once: false, hidden_since: None, opened_at: Instant::now(),
        sync: Default::default(),
        im: None, im_vi: 0, fx_export: None,
    };
    let s = Rc::new(RefCell::new(app));
    APP.with(|a| *a.borrow_mut() = Some(Rc::downgrade(&s)));
    s.borrow_mut().refresh_recent();

    macro_rules! on {
        ($name:ident, |$($arg:ident),*| $body:expr) => {
            w.$name(move |$($arg),*| { if std::env::var_os("CARDFOLD_DEBUG").is_some() { eprintln!("cb {}", stringify!($name)); } with_app(move |a| { let _ = &a; $body(a) }); });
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
    on!(on_nav_clicked, |i| |a: &mut App| a.nav_clicked(i as usize));
    on!(on_nav_close, |i| |a: &mut App| a.nav_close(i as usize));
    on!(on_new_entry, | | |a: &mut App| a.new_entry());
    on!(on_new_folder, | | |a: &mut App| a.new_folder());
    on!(on_tile_edit, |k| |a: &mut App| a.tile_edit(&k));
    on!(on_row_drop, |k, i| |a: &mut App| a.row_drop(&k, i));
    on!(on_d_move, | | |a: &mut App| a.d_move());
    #[cfg(windows)]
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
    on!(on_ed_field_choose, |i| |a: &mut App| a.ed_waehlen(i as usize));
    on!(on_wahl_gesucht, |t| |a: &mut App| a.wahl_gesucht(&t));
    on!(on_wahl_bestaetigt, | | |a: &mut App| a.wahl_bestaetigt());
    on!(on_wahl_gewaehlt, |i| |a: &mut App| a.wahl_gewaehlt(i as usize));
    on!(on_neu_zeigen, | | |a: &mut App| a.neu_zeigen());
    on!(on_neu_ergebnis, |b| |a: &mut App| a.neu_ergebnis(b));
    on!(on_st_bankdaten_laden, | | |a: &mut App| a.bankdaten_laden());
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
    on!(on_te_move, |i, d| |a: &mut App| {
        if let Some(te) = a.te.as_mut() { let (i, j) = (i as usize, (i + d) as usize); if j < te.fields.len() && i < te.fields.len() { te.fields.swap(i, j); } }
        a.te_refresh();
    });
    on!(on_te_rename, |i| |a: &mut App| {
        let Some(f) = a.te.as_ref().and_then(|te| te.fields.get(i as usize)).cloned() else { return };
        let w = a.w();
        w.set_input_title(ss(a.t("renameField")));
        w.set_input_label(ss(a.t("fieldName")));
        w.set_input_value(ss(a.field_label(&f)));
        w.set_input_error(ss(""));
        w.set_input_with_kind(false);
        w.set_input_open(true);
        a.input = Some(InputAct::RenameField(i as usize));
    });
    on!(on_te_remove, |i| |a: &mut App| { if let Some(te) = a.te.as_mut() { if (i as usize) < te.fields.len() { te.fields.remove(i as usize); } } a.te_refresh(); });
    on!(on_te_add, | | |a: &mut App| {
        a.ed_add_field_dialog_for_type();
    });
    on!(on_te_save, | | |a: &mut App| a.te_save());
    on!(on_te_delete, | | |a: &mut App| a.te_delete());
    on!(on_te_close, | | |a: &mut App| { a.te = None; a.w().set_te_open(false); });
    on!(on_st_changed, |k, i| |a: &mut App| a.st_changed(&k, i));
    on!(on_st_choose_backup, | | |a: &mut App| a.st_choose_backup());
    on!(on_st_remove_backup, | | |a: &mut App| a.st_remove_backup());
    on!(on_st_change_password, |i| |a: &mut App| a.open_pw(i.max(0) as usize, "change"));
    on!(on_st_emergency, |i| |a: &mut App| a.st_emergency(i.max(0) as usize));
    on!(on_st_keyfile, |i| |a: &mut App| a.st_keyfile(i.max(0) as usize));
    on!(on_st_import, |i| |a: &mut App| a.im_open(i.max(0) as usize));
    on!(on_st_import_ewallet, |i| |a: &mut App| a.ew_open(i.max(0) as usize));
    on!(on_st_export_firefox, |i| |a: &mut App| a.fx_export(i.max(0) as usize));
    on!(on_im_choose, | | |a: &mut App| a.im_choose());
    on!(on_im_choice, |i, c| |a: &mut App| a.im_choice(i, c));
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
    on!(on_sync_join, | | |a: &mut App| a.sync_join());
    on!(on_sync_remove, |i| |a: &mut App| a.sync_remove(i as usize));
    on!(on_sync_rename, | | |a: &mut App| a.sync_rename());
    on!(on_pair_cancel, | | |a: &mut App| a.pair_cancel());
    on!(on_pair_start, |c, ad, i| |a: &mut App| a.pair_start(c.to_string(), ad.to_string(), i));
    on!(on_start_from_device, | | |a: &mut App| a.start_from_device());

    let ticker = Timer::default();
    ticker.start(TimerMode::Repeated, Duration::from_secs(1), || with_app(|a| a.tick()));

    // „Öffnen mit“: Tresorpfad als Startargument.
    if let Some(p) = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.is_file()) { with_app(move |a| a.show_unlock(p)); }
    // Messhilfe: Tresor direkt öffnen (CARDFOLD_OPEN + CARDFOLD_PW).
    if let (Some(p), Some(pw)) = (std::env::var_os("CARDFOLD_OPEN"), std::env::var("CARDFOLD_PW").ok()) {
        let p = PathBuf::from(p);
        with_app(move |a| { a.show_unlock(p); a.unlock(pw); });
    }
    eprintln!("Start bis Fenster: {:?}", t0.elapsed());
    // Auto-Type: globales Tastenkürzel Strg+Alt+A
    #[cfg(windows)]
    {
        let ok = autotype_win::start_hotkey(|h| { let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.autotype_hotkey(h))); });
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
    let geo = Rc::new(std::cell::Cell::new(None::<[i64; 5]>));
    if let Some([x, y, ww, hh, max]) = s.borrow().st.window {
        if ww >= 400 && hh >= 300 && window_visible(x, y, ww, hh) {
            w.window().set_position(slint::PhysicalPosition::new(x as i32, y as i32));
            w.window().set_size(slint::PhysicalSize::new(ww as u32, hh as u32));
            if max == 1 { w.window().set_maximized(true); }
            geo.set(Some([x, y, ww, hh, max]));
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
    // Beenden erst, wenn die Sicherung am zweiten Ort (oft Netzlaufwerk) geschrieben ist, höchstens 60 s warten.
    {
        let ww = w.as_weak();
        w.window().on_close_requested(move || {
            if vault::second_pending() == 0 { return slint::CloseRequestResponse::HideWindow; }
            if let Some(w) = ww.upgrade() { w.set_snack_action(ss("")); w.set_snack(ss(i18n::tr("backupSecondWaiting", w.global::<L>().get_lang().max(0) as usize))); }
            let t0 = Instant::now();
            std::thread::spawn(move || {
                while vault::second_pending() > 0 && t0.elapsed() < Duration::from_secs(60) { std::thread::sleep(Duration::from_millis(200)); }
                let _ = slint::invoke_from_event_loop(|| { let _ = slint::quit_event_loop(); });
            });
            slint::CloseRequestResponse::KeepWindowShown
        });
    }
    w.run().expect("Ereignisschleife");
    drop(geo_timer);
    if let (Some(g), Ok(mut a)) = (geo.get(), s.try_borrow_mut()) { if a.st.window != Some(g) { a.st.window = Some(g); a.st.save(); } }
    browser_ui::stop();
    // Eine noch liegende Firefox-Exportdatei beim Beenden nicht zurücklassen.
    if let Ok(mut a) = s.try_borrow_mut() { a.fx_wipe(false); }
    drop(s);
}

impl App {
    fn ed_add_field_dialog_for_type(&mut self) {
        self.ed_add_field();
        self.w().set_input_with_group(true);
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
mod datum_tests {
    #[test]
    fn dates() {
        assert_eq!(super::normalize_date("24121975", "Birth Date").as_deref(), Some("24.12.1975"));
        assert_eq!(super::normalize_date("241275", "Geburtsdatum").as_deref(), Some("24.12.1975"));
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

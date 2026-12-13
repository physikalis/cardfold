//! Cardfold-Android-Probe: derselbe Rust-Kern wie am PC (KDBX, Kartengrafik), Slint-Oberfläche,
//! Kotlin nur für Fingerabdruck/Keystore, Zwischenablage und den Autofill-Dienst (über JNI).
#[path = "../../../src/design.rs"] #[allow(dead_code)] mod design;
#[path = "../../../src/card.rs"] #[allow(dead_code)] mod card;
#[path = "../../../src/templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../../../src/types.rs"] #[allow(dead_code)] mod types;
#[path = "../../../src/vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../../../src/import.rs"] #[allow(dead_code)] mod import;
#[path = "../../../src/sync.rs"] #[allow(dead_code)] mod sync;
#[path = "../../../src/i18n.rs"] #[allow(dead_code)] mod i18n;
// Nur lesend eingebunden: Material-Symbolname → Zeichen der Ikonenschrift (gleiche Tabelle wie am PC).
#[path = "../../../src/icons.rs"] #[allow(dead_code)] mod icons;
mod sync_android;
mod pwgen;
mod edit;
mod autofill;

slint::include_modules!();

use jni::objects::{JClass, JObject, JString, JValue};
use jni::objects::JByteArray;
use jni::sys::{jboolean, jint, jstring};
use jni::{JNIEnv, JavaVM};
use slint::{ComponentHandle, Image, Model, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

static APP: OnceLock<slint::android::AndroidApp> = OnceLock::new();

fn ss(s: impl AsRef<str>) -> SharedString { SharedString::from(s.as_ref()) }

// ---- JNI: Aufrufe in die Kotlin-Activity -------------------------------------------------------

fn with_activity<R>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
    let app = APP.get()?;
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }.ok()?;
    let mut env = vm.attach_current_thread_permanently().ok()?;
    let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let r = f(&mut env, &act);
    if env.exception_check().unwrap_or(false) { let _ = env.exception_describe(); let _ = env.exception_clear(); }
    match r { Ok(v) => Some(v), Err(e) => { log::error!("JNI: {e}"); None } }
}

fn call_bool(name: &str) -> bool {
    with_activity(|env, act| env.call_method(act, name, "()Z", &[])?.z()).unwrap_or(false)
}

/// ANDROID9: Android-Version (API-Stufe) für Hinweise; 0, wenn unbekannt.
fn sdk_int() -> i32 {
    with_activity(|env, act| env.call_method(act, "sdkInt", "()I", &[])?.i()).unwrap_or(0)
}

fn call_void(name: &str) {
    with_activity(|env, act| { env.call_method(act, name, "()V", &[])?; Ok(()) });
}

fn call_void_str(name: &str, arg: &str) {
    with_activity(|env, act| { let s = env.new_string(arg)?; env.call_method(act, name, "(Ljava/lang/String;)V", &[JValue::Object(&s)])?; Ok(()) });
}

fn insets_px() -> (i32, i32) {
    with_activity(|env, act| {
        let v = env.call_method(act, "insets", "()I", &[])?.i()?;
        Ok((v >> 16, v & 0xFFFF))
    }).unwrap_or((0, 0))
}

fn copy_to_clipboard(label: &str, text: &str, secs: u32) {
    with_activity(|env, act| {
        let (l, t) = (env.new_string(label)?, env.new_string(text)?);
        env.call_method(act, "copyText", "(Ljava/lang/String;Ljava/lang/String;I)V", &[JValue::Object(&l), JValue::Object(&t), JValue::Int(secs as i32)])?;
        Ok(())
    });
}

// ---- Einstellungen (einstellungen.json in den App-Daten) ----------------------------------------

/// Löschzeiten der Zwischenablage in Sekunden; 0 = erst auf „Vergessen“.
const CLIP_SECS: [u32; 6] = [10, 30, 120, 600, 3600, 0];
const CLIP_LABELS: [&str; 6] = ["10 s", "30 s", "2 min", "10 min", "1 h", "Nur auf „Vergessen“"];
/// Sperre nach Verlassen der App in Sekunden; -1 = nie.
const LOCK_SECS: [i32; 6] = [0, 30, 120, 600, 3600, -1];
const LOCK_LABELS: [&str; 6] = ["Sofort", "30 s", "2 min", "10 min", "1 h", "Nie"];

#[derive(Clone)]
struct Cfg { theme: usize, list_icons: bool, icons_large: bool, detail_compact: bool, clip_secs: u32, lock_secs: i32, lock_screen_off: bool,
             /// Schrift auf allen Karten: 0 = je Karte, 1 = alle geprägt, 2 = alle gedruckt (wie „design.globalTextStyle“ am PC)
             text_style: usize }

impl Default for Cfg {
    fn default() -> Self { Cfg { theme: 0, list_icons: true, icons_large: false, detail_compact: true, clip_secs: 30, lock_secs: 120, lock_screen_off: true, text_style: 0 } }
}

impl Cfg {
    fn load(dir: &Path) -> Cfg {
        let d = Cfg::default();
        let Ok(t) = std::fs::read_to_string(dir.join("einstellungen.json")) else { return d };
        let Ok(j) = serde_json::from_str::<serde_json::Value>(&t) else { return d };
        let b = |k: &str, v: bool| j.get(k).and_then(|x| x.as_bool()).unwrap_or(v);
        let n = |k: &str| j.get(k).and_then(|x| x.as_i64());
        Cfg { theme: n("theme").map_or(d.theme, |x| x.clamp(0, 2) as usize), list_icons: b("listIcons", d.list_icons), icons_large: b("iconsLarge", d.icons_large),
              detail_compact: b("detailCompact", d.detail_compact),
              clip_secs: n("clipSecs").map(|x| x as u32).filter(|x| CLIP_SECS.contains(x)).unwrap_or(d.clip_secs),
              lock_secs: n("lockSecs").map(|x| x as i32).filter(|x| LOCK_SECS.contains(x)).unwrap_or(d.lock_secs),
              lock_screen_off: b("lockScreenOff", d.lock_screen_off),
              text_style: n("textStyle").map_or(0, |x| x.clamp(0, 2) as usize) }
    }
    fn save(&self, dir: &Path) {
        let j = serde_json::json!({ "theme": self.theme, "listIcons": self.list_icons, "iconsLarge": self.icons_large, "detailCompact": self.detail_compact,
                                    "clipSecs": self.clip_secs, "lockSecs": self.lock_secs, "lockScreenOff": self.lock_screen_off, "textStyle": self.text_style });
        let _ = std::fs::write(dir.join("einstellungen.json"), j.to_string());
    }
    fn clip_secs(&self) -> u32 { self.clip_secs }
    fn clip_hint(&self) -> String {
        match self.clip_secs { 0 => "bleibt bis „Vergessen“ (Benachrichtigung oben)".into(), s if s < 60 => format!("wird nach {s} s gelöscht"), 3600 => "wird nach 1 h gelöscht".into(), s => format!("wird nach {} min gelöscht", s / 60) }
    }
    /// Einheitliche Schrift für alle Karten (None = wie bei jeder Karte eingestellt).
    fn style(&self) -> Option<design::TextStyleKind> {
        match self.text_style { 1 => Some(design::TextStyleKind::Embossed), 2 => Some(design::TextStyleKind::Printed), _ => None }
    }
    /// Sperrregeln an Kotlin geben (Verlassen der App, Bildschirm aus).
    fn apply_lock(&self) {
        let (secs, off) = (self.lock_secs, self.lock_screen_off);
        with_activity(|env, act| { env.call_method(act, "setLockPolicy", "(IZ)V", &[JValue::Int(secs), JValue::Bool(off as u8)])?; Ok(()) });
    }
}

/// Hilfe: Absätze aus den gemeinsamen Übersetzungen (Deutsch), mit Art für die Darstellung.
fn help_items() -> Vec<HelpPara> {
    let p = |kind: &str, key: &str| HelpPara { kind: ss(kind), text: ss(i18n::tr(key, 0)) };
    let mut v = vec![p("text", "helpIntro"),
         p("title", "helpClipTitle"), p("sub", "helpClipShort"), p("text", "helpClipShortPro"), p("text", "helpClipShortCon"),
         p("sub", "helpClipLong"), p("text", "helpClipLongPro"), p("text", "helpClipLongCon"),
         p("sub", "helpClipOnce"), p("text", "helpClipOncePro"), p("text", "helpClipOnceCon"), p("note", "helpClipCardfold"),
         p("title", "helpLockTitle"), p("sub", "helpLockShort"), p("text", "helpLockShortPro"), p("text", "helpLockShortCon"),
         p("sub", "helpLockLong"), p("text", "helpLockLongPro"), p("text", "helpLockLongCon"),
         p("tip", "helpRecommendation")];
    // ANDROID9: vor Android 10 darf jede App im Hintergrund die Zwischenablage lesen.
    if (1..29).contains(&sdk_int()) {
        v.insert(2, HelpPara { kind: ss("tip"), text: ss("Dieses Gerät hat Android 9 oder älter. Dort dürfen auch Apps im Hintergrund die Zwischenablage lesen, nicht nur die App im Vordergrund. Lange Zeiten sind hier deutlich riskanter; empfohlen sind 10–30 s. Außerdem bekommt das System keine Sicherheitsupdates mehr – kurze Sperrzeiten sind sinnvoll.") });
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
    let p = dir.join(format!("{n}.svg"));
    p.exists().then(|| p.to_string_lossy().into_owned())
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
}

/// Sichtbare Zeile der Liste: Ordner (Index in `folders`) oder Eintrag (Index in `rows`).
#[derive(Clone, Copy, PartialEq)]
enum Vis { Folder(usize), Entry(usize) }

/// Geöffneter Eintrag der Detailansicht. Die unmaskierte Karte gibt es nur hier, nie in der Liste.
#[derive(Default)]
struct Detail {
    uuid: String,
    front: Image,
    back: Image,
    back_shown: bool,
    /// Zeilen des Textblocks: (Bezeichnung, Kopierwert).
    copy: Vec<(String, String)>,
    /// Textblock: (Bezeichnung, Anzeige, geheim).
    lines: Vec<(String, String, bool)>,
    revealed: HashSet<usize>,
    /// Für Antippen auf der Karte: Gestaltung, Kartendaten, Feld → (Bezeichnung, Kopierwert).
    design: Option<design::CardDesign>,
    face: card::Face,
    on_card: HashMap<String, (String, String)>,
}

struct St {
    w: slint::Weak<AppWindow>,
    data_dir: PathBuf,
    vault: Option<vault::Vault>,
    password: String,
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
    expanded: HashSet<String>,
    query: String,
    /// Bildzwischenspeicher (Miniaturen, Vorlagen, Ordnerbilder); wird beim Sperren geleert.
    img_cache: HashMap<String, Image>,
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

fn with_st<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> { ST.with(|s| s.borrow_mut().as_mut().map(f)) }

fn vault_path(dir: &Path) -> Option<PathBuf> {
    // Zuletzt übernommener Tresor („aktuell“), sonst der erste nach Namen.
    if let Ok(n) = std::fs::read_to_string(dir.join("aktuell")) { let p = dir.join(n.trim()); if p.exists() { return Some(p); } }
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "kdbx")).collect();
    v.sort();
    v.into_iter().next()
}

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
    w.set_vault_name(ss(cur.as_ref().map(stem).unwrap_or_else(|| "Kein Tresor".into())));
}

/// Fingerabdruck gilt für den Tresor, für den er eingerichtet wurde (Datei „bio_tresor“).
fn bio_ok() -> bool {
    if !call_bool("bioEnrolled") { return false; }
    let Some(dir) = with_st(|s| s.data_dir.clone()) else { return false };
    match std::fs::read_to_string(dir.join("bio_tresor")) {
        Ok(n) => vault_path(&dir).and_then(|p| p.file_name().map(|f| f.to_string_lossy() == n.trim())).unwrap_or(false),
        Err(_) => false,
    }
}

/// Startfenster sichtbar: Sensor still lauschen lassen, sonst abschalten (nur für den Tresor des Fingerabdrucks).
fn arm_bio(on: bool) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let on = on && bio_ok();
    let can = with_activity(|env, act| env.call_method(act, "bioListen", "(Z)Z", &[JValue::Bool(on as u8)])?.z()).unwrap_or(false);
    // Gleich anzeigen, was die Activity zugesagt hat; nativeBioListening korrigiert, falls der Sensor doch nicht startet.
    w.set_bio_listening(on && can);
}

fn pick_vault(i: usize) {
    let Some((w, dir)) = with_st(|s| (s.w(), s.data_dir.clone())) else { return };
    if let Some(p) = vault_files(&dir).get(i) {
        let _ = std::fs::write(dir.join("aktuell"), p.file_name().unwrap().to_string_lossy().as_bytes());
    }
    refresh_vaults(&w);
    w.set_bio_enrolled(bio_ok());
    w.set_status(ss(""));
    w.set_pw(ss(""));
    arm_bio(w.get_screen() == "unlock");
}

fn open_new_vault() {
    let Some(w) = with_st(|s| { s.sync.adopt = None; s.w() }) else { return };
    w.set_adopt_new(true);
    w.set_adopt_info(ss("Der Tresor liegt nur auf diesem Gerät, im geschützten App-Speicher. Den Fingerabdruck richtest du danach in den Einstellungen ein; mit anderen Geräten verbindest du ihn unter „Synchronisation“."));
    // Namen vorschlagen (änderbar): „Mein Tresor“, sonst „Mein Tresor 2“ …
    let dir = with_st(|s| s.data_dir.clone()).unwrap_or_default();
    let name = (1..100).map(|n| if n == 1 { "Mein Tresor".to_string() } else { format!("Mein Tresor {n}") })
        .find(|n| !dir.join(format!("{n}.kdbx")).exists()).unwrap_or_default();
    w.set_adopt_name(ss(name));
    w.set_adopt_error(ss(""));
    w.set_screen(ss("adopt"));
}

/// Neuen, leeren Tresor im App-Speicher anlegen und öffnen.
fn create_vault(name: &str, p1: &str, p2: &str) {
    let Some((w, dir)) = with_st(|s| (s.w(), s.data_dir.clone())) else { return };
    let name = name.trim().to_string();
    if name.is_empty() { w.set_adopt_error(ss("Bitte einen Namen eingeben.")); return; }
    if p1.chars().count() < 8 { w.set_adopt_error(ss("Das Hauptpasswort braucht mindestens 8 Zeichen.")); return; }
    if p1 != p2 { w.set_adopt_error(ss("Die Passwörter stimmen nicht überein.")); return; }
    let file: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let path = dir.join(format!("{file}.kdbx"));
    if path.exists() { w.set_adopt_error(ss("Ein Tresor mit diesem Namen liegt schon auf dem Gerät.")); return; }
    let pw = p1.to_string();
    w.set_busy(true);
    w.set_adopt_error(ss(""));
    std::thread::spawn(move || {
        let r = vault::Vault::create(&path, &pw, &name);
        if r.is_ok() { let _ = std::fs::write(path.parent().unwrap().join("aktuell"), path.file_name().unwrap().to_string_lossy().as_bytes()); }
        let _ = slint::invoke_from_event_loop(move || {
            let Some(w) = with_st(|s| s.w()) else { return };
            if let Err(e) = &r { w.set_busy(false); w.set_adopt_error(ss(format!("Anlegen fehlgeschlagen: {e}"))); return; }
            w.set_screen(ss("unlock"));
            opened(r, pw, 0);
        });
    });
}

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
        w.set_d_folder(ss(""));
        w.set_d_menu(false);
        if w.get_screen() == "detail" { w.set_screen(ss("list")); }
    }

    fn show_cfg(&self) {
        let w = self.w();
        let c = &self.cfg;
        w.set_st_theme(c.theme as i32);
        w.set_st_list_icons(c.list_icons);
        w.set_st_icons_large(c.icons_large);
        w.set_st_detail_compact(c.detail_compact);
        w.set_st_text(c.text_style as i32);
        w.set_st_clip(CLIP_SECS.iter().position(|x| *x == c.clip_secs).unwrap_or(1) as i32);
        w.set_st_lock(LOCK_SECS.iter().position(|x| *x == c.lock_secs).unwrap_or(2) as i32);
        w.set_st_lock_screen_off(c.lock_screen_off);
        w.set_vault_open(self.vault.is_some());
        w.set_st_vault_name(ss(self.vault.as_ref().map(|v| v.name()).unwrap_or_default()));
    }

    fn show_detail(&self) {
        let Some(d) = &self.detail else { return };
        let w = self.w();
        w.set_d_back(d.back_shown);
        w.set_d_card(d.front.clone());
        w.set_d_card_back(d.back.clone());
        let lines: Vec<DLine> = d.lines.iter().enumerate().map(|(i, (l, v, secret))| {
            let revealed = d.revealed.contains(&i);
            DLine { label: ss(l), value: ss(if *secret && !revealed { "••••••••" } else { v }), secret: *secret, revealed }
        }).collect();
        w.set_d_lines(Rc::new(VecModel::from(lines)).into());
    }

    /// Listenzeile für einen Eintrag bzw. Ordner.
    fn item(&self, v: Vis, depth: i32, search: bool) -> Item {
        match v {
            Vis::Entry(i) => {
                let r = &self.rows[i];
                // In der Suche: Ordnerpfad anzeigen (bei Zugängen zusätzlich den Benutzer).
                let sub = if search {
                    let p = folder_path(&self.folders, &r.folder);
                    [p, r.sub.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
                } else { r.sub.clone() };
                Item {
                    title: ss(&r.title), sub: ss(sub), is_card: r.is_card,
                    has_number: r.values.get("Card Number").is_some_and(|v| !v.is_empty()),
                    has_user: r.values.get("UserName").is_some_and(|v| !v.is_empty()),
                    has_pw: r.values.get("Password").is_some_and(|v| !v.is_empty()),
                    folder: false, depth, expanded: false, count: 0,
                    icon: ss(r.icon), icon_img: Image::default(), icon_tint: false,
                    thumb: r.thumb.clone(), portrait: r.portrait, favorite: r.favorite,
                }
            }
            Vis::Folder(k) => {
                let f = &self.folders[k];
                let mut count = self.rows.iter().filter(|r| r.folder == f.uuid || self.is_below(&r.folder, &f.uuid)).count() as i64;
                // Nur Unterordner, keine Einträge: keine Zahl zeigen (−1), ganz leer: „leer“ (0)
                if count == 0 && self.folders.iter().any(|g| g.parent == f.uuid) { count = -1; }
                Item {
                    title: ss(&f.name), sub: ss(""), is_card: false, has_number: false, has_user: false, has_pw: false,
                    folder: true, depth, expanded: self.expanded.contains(&f.uuid), count: count as i32,
                    icon: ss(folder_glyph(&f.icon)), icon_img: self.folder_imgs.get(&f.uuid).cloned().unwrap_or_default(),
                    icon_tint: f.icon.starts_with("bank:"),
                    thumb: Image::default(), portrait: false, favorite: false,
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

    fn refresh_row(&self, i: usize) {
        let search = !self.query.trim().is_empty();
        if let Some(p) = self.visible.iter().position(|(v, _)| *v == Vis::Entry(i)) {
            self.model.set_row_data(p, self.item(Vis::Entry(i), self.visible[p].1, search));
        }
    }

    fn refresh_folder_row(&self, k: usize) {
        if let Some(p) = self.visible.iter().position(|(v, _)| *v == Vis::Folder(k)) {
            self.model.set_row_data(p, self.item(Vis::Folder(k), self.visible[p].1, false));
        }
    }

    /// Liste neu aufbauen: ohne Suche als Ordnerbaum (Ordner oben, Einträge ohne Ordner unten), mit Suche flach.
    fn apply_filter(&mut self, q: &str) {
        self.query = q.to_string();
        let q = q.trim().to_lowercase();
        let mut vis: Vec<(Vis, i32)> = vec![];
        if !q.is_empty() {
            for (i, r) in self.rows.iter().enumerate() {
                let path = folder_path(&self.folders, &r.folder).to_lowercase();
                if r.title.to_lowercase().contains(&q) || r.sub.to_lowercase().contains(&q) || path.contains(&q) { vis.push((Vis::Entry(i), 0)); }
            }
        } else {
            let known: HashSet<&str> = self.folders.iter().map(|f| f.uuid.as_str()).collect();
            let mut by_folder: HashMap<&str, Vec<usize>> = HashMap::new();
            for (i, r) in self.rows.iter().enumerate() {
                let f = if known.contains(r.folder.as_str()) { r.folder.as_str() } else { "" };
                by_folder.entry(f).or_default().push(i);
            }
            fn walk(s: &St, parent: &str, depth: i32, by: &HashMap<&str, Vec<usize>>, out: &mut Vec<(Vis, i32)>) {
                for (k, f) in s.folders.iter().enumerate().filter(|(_, f)| f.parent == parent) {
                    out.push((Vis::Folder(k), depth));
                    if s.expanded.contains(&f.uuid) {
                        walk(s, &f.uuid, depth + 1, by, out);
                        for &i in by.get(f.uuid.as_str()).into_iter().flatten() { out.push((Vis::Entry(i), depth + 1)); }
                    }
                }
            }
            walk(self, "", 0, &by_folder, &mut vis);
            for &i in by_folder.get("").into_iter().flatten() { vis.push((Vis::Entry(i), 0)); }
        }
        let search = !q.is_empty();
        let items: Vec<Item> = vis.iter().map(|(v, d)| self.item(*v, *d, search)).collect();
        self.visible = vis;
        self.model.set_vec(items);
    }

    fn lock(&mut self) {
        self.vault = None;
        self.password.clear();
        self.rows.clear();
        self.visible.clear();
        self.folders.clear();
        self.folder_imgs.clear();
        self.img_cache.clear();
        self.expanded.clear();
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
        w.set_screen(ss("unlock"));
        sync_android::on_lock(self);
    }
}

fn logos_for(dir: &Path, d: &design::CardDesign, network: Option<&str>) -> card::Logos {
    let f = |n: &str| { let p = dir.join(format!("{n}.svg")); p.exists().then(|| p.to_string_lossy().into_owned()) };
    let from_ref = |r: &Option<String>| r.as_deref().and_then(|r| r.strip_prefix("asset:logos/")).and_then(|n| f(n.trim_end_matches(".svg")));
    let bank = from_ref(&d.bank_logo_ref).or_else(|| {
        let p: Vec<&str> = d.id.split('.').collect();
        if p.len() >= 3 && p[0] == "bank" { f(match p[1] { "easybank-de" => "easybank", "amex-de" => "amex", "diners-pe" => "diners", x => x }) } else { None }
    });
    let network = from_ref(&d.network_logo_ref).or_else(|| network.and_then(f));
    card::Logos { bank, network }
}

fn face_of(e: &vault::Entry, t: &types::CardType, masked: bool) -> card::Face {
    let plain = |k: &str| e.get(k).map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    let on_card = |k: &str| plain(k).filter(|_| t.field(k).is_none_or(|f| f.show_on_card));
    card::Face { issuer: plain("Issuer"), product: plain("Product"), number: on_card("Card Number"), holder: on_card("Cardholder"),
                 expiry: on_card("Expiry"), valid_from: on_card("Valid From"), cvv: on_card("CVV"), network: plain("Network"), masked }
}

/// Vorderseite für die Miniatur in der Liste: ohne Kartendaten (nur Bank, Produkt, Netz; Nummer ganz verdeckt).
fn thumb_face(e: &vault::Entry, t: &types::CardType) -> card::Face {
    let f = face_of(e, t, true);
    let m = card::MASK.to_string().repeat(4);
    card::Face { number: f.number.as_ref().map(|_| [m.as_str(); 4].join(" ")), holder: None, expiry: None, valid_from: None, cvv: None, masked: false, ..f }
}

/// Hintergrundbild aus dem Anhang (Design „attachment:<Name>“) als data-URI.
fn background_of(v: &vault::Vault, uuid: &str, d: &design::CardDesign) -> Option<String> {
    let name = d.background_image_ref.as_deref()?.strip_prefix("attachment:")?;
    let bytes = v.attachment(uuid, name)?;
    Some(data_uri(name, &bytes))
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

fn start_unlock(pw: String) {
    let Some((dir, w)) = with_st(|s| (s.data_dir.clone(), s.w())) else { return };
    let Some(path) = vault_path(&dir) else {
        w.set_status(ss(format!("Kein Tresor in {}", dir.display())));
        return;
    };
    w.set_busy(true);
    w.set_status(ss(""));
    std::thread::spawn(move || {
        let t0 = Instant::now();
        let r = vault::Vault::open(&path, &pw);
        let ms = t0.elapsed().as_millis();
        log::info!("Entsperren: {ms} ms");
        let _ = slint::invoke_from_event_loop(move || opened(r, pw, ms));
    });
}

/// Auftrag für den Zeichen-Faden: Kartenminiatur bzw. Ordnerbild.
enum Job {
    Thumb { i: usize, key: String, d: design::CardDesign, face: card::Face, logos: card::Logos, bg: Option<String>, px: f64 },
    Logo { k: usize, key: String, src: String, w: u32, h: u32 },
    Png { k: usize, key: String, png: Vec<u8>, w: u32, h: u32 },
}

fn opened(r: Result<vault::Vault, vault::VaultError>, pw: String, unlock_ms: u128) {
    let Some(w) = with_st(|s| s.w()) else { return };
    w.set_busy(false);
    let mut v = match r {
        Ok(v) => v,
        Err(vault::VaultError::WrongPassword) => { w.set_status(ss("Falsches Passwort")); return; }
        Err(e) => { w.set_status(ss(format!("Fehler: {e}"))); return; }
    };
    let t0 = Instant::now();
    let (mut live, _) = v.entries();
    live.sort_by(|a, b| b.favorite.cmp(&a.favorite).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    let (top, bottom) = insets_px();
    let scale = w.window().scale_factor();
    w.set_top_inset(top as f32 / scale + 4.0);
    w.set_bottom_inset(bottom as f32 / scale + 4.0);
    let large = with_st(|s| s.cfg.icons_large).unwrap_or(false);
    // Miniaturbreite wie in android.slint (54 bzw. 82 px), Ordnerlogo 40 × 24 bzw. 54 × 32 px.
    let tpx = ((if large { 82.0 } else { 54.0 }) * scale).round() as f64;
    let (lw, lh) = (((if large { 54.0 } else { 40.0 }) * scale).round() as u32, ((if large { 32.0 } else { 24.0 }) * scale).round() as u32);
    let ipx = (28.0 * scale).round() as u32;
    let mut jobs: Vec<Job> = vec![];
    let generation = with_st(|s| {
        s.rows.clear();
        let logo_dir = s.data_dir.join("logos");
        let ts = s.cfg.text_style;
        let list_icons = s.cfg.list_icons;
        s.folders = v.folders();
        s.folder_imgs.clear();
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
            let t = v.type_by_id(&e.type_id);
            let is_card = t.show_as_card || e.design.is_some();
            // Diskret: Karten ohne Nummer, nur Name und Miniatur; Zugänge mit Benutzername.
            let sub = if is_card { String::new() } else { e.get("UserName").unwrap_or("").to_string() };
            let mut row = Row { title: e.title.clone(), sub, is_card, uuid: e.uuid.clone(), values: e.values.clone(), folder: e.folder.clone(),
                                favorite: e.favorite, icon: sym(&t.icon), thumb: Image::default(), portrait: false };
            if is_card {
                let d = design_of(s, e, &t);
                row.portrait = d.orientation == design::Orientation::Portrait;
                if list_icons {
                    let key = format!("thumb|{}|{}|{tpx}|{ts}", e.uuid, e.modified);
                    match s.img_cache.get(&key) {
                        Some(i) => row.thumb = i.clone(),
                        None => {
                            let face = thumb_face(e, &t);
                            let logos = logos_for(&logo_dir, &d, face.network.as_deref());
                            let bg = background_of(&v, &e.uuid, &d);
                            jobs.push(Job::Thumb { i: s.rows.len(), key, d, face, logos, bg, px: tpx });
                        }
                    }
                }
            }
            s.rows.push(row);
        }
        s.vault = Some(v);
        s.password = pw;
        let q = s.query.clone();
        s.apply_filter(&q);
        s.generation
    }).unwrap_or(0);
    let list_ms = t0.elapsed().as_millis();
    refresh_vaults(&w);
    w.set_vault_name(ss(with_st(|s| s.vault.as_ref().map(|v| v.name())).flatten().unwrap_or_default()));
    w.set_vault_open(true);
    w.set_bio_enrolled(bio_ok());
    sync_android::after_unlock();
    let scr = w.get_screen();
    if scr == "unlock" || scr == "adopt" { w.set_screen(ss("list")); }
    if unlock_ms > 0 { w.set_info(ss(format!("Entsperren {unlock_ms} ms · Liste {list_ms} ms"))); }
    let style = with_st(|s| s.cfg.style()).flatten();
    let n = jobs.len();
    std::thread::spawn(move || {
        let t0 = Instant::now();
        for job in jobs {
            match job {
                Job::Thumb { i, key, d, face, logos, bg, px } => {
                    let svg = card::design_to_svg(&d, &face, false, style, &logos, bg.as_deref());
                    let (pw, ph) = card::card_size_px(px, d.orientation);
                    let Some(buf) = card::rasterize(&svg, pw.round() as u32, ph.round() as u32) else { continue };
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
    if let Some(k) = f.label_key.as_deref().filter(|k| i18n::has(k)) { return i18n::tr(k, 0); }
    if let Some(c) = f.custom_label.as_deref().filter(|c| !c.trim().is_empty()) { return c.to_string(); }
    f.key.clone()
}

fn option_label(f: &types::FieldDef, v: &str) -> String {
    let t_or = |k: String| if i18n::has(&k) { i18n::tr(&k, 0) } else { v.to_string() };
    match f.key.as_str() {
        "Network" | "Network 2" => t_or(format!("network_{v}")),
        "Card Kind" => t_or(format!("cardKind_{v}")),
        "Document Type" => t_or(format!("docType_{v}")),
        "Account Type" => t_or(format!("accountType_{v}")),
        "WiFi Security" => if v == "none" { i18n::tr("wifiSecurity_none", 0) } else { v.to_uppercase() },
        "Barcode Format" => match v {
            "none" => i18n::tr("barcode_none", 0), "code128" => "Code 128".into(), "ean13" => "EAN-13".into(), "qr" => "QR".into(),
            "pdf417" => "PDF417".into(), "aztec" => "Aztec".into(), "datamatrix" => "Data Matrix".into(), _ => v.into(),
        },
        _ => v.to_string(),
    }
}

/// Kurzer Hinweis oben in der App (verschwindet nach 4 s).
fn flash(msg: impl Into<String>) {
    let Some(w) = with_st(|s| s.w()) else { return };
    w.set_status(ss(msg.into()));
    let ww = w.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_secs(4), move || { if let Some(w) = ww.upgrade() { w.set_status(ss("")); } });
}

/// Kopieren mit Hinweis oben in der App; die Löschzeit kommt aus den Einstellungen.
fn copy_value(label: &str, value: &str) {
    let Some((secs, hint)) = with_st(|s| (s.cfg.clip_secs(), s.cfg.clip_hint())) else { return };
    copy_to_clipboard(label, value, secs);
    flash(format!("{label} kopiert – {hint}"));
}

/// Karte angetippt (fx, fy = Anteil von Breite/Höhe): Feld kopieren, sonst umdrehen.
fn card_tap(fx: f32, fy: f32) {
    let hit = with_st(|s| {
        let d = s.detail.as_ref()?;
        let key = card::field_at(d.design.as_ref()?, &d.face, d.back_shown, s.cfg.style(), fx as f64, fy as f64)?;
        d.on_card.get(key).cloned()
    }).flatten();
    match hit {
        Some((label, v)) => copy_value(&label, &v),
        None => { with_st(|s| { if let Some(d) = s.detail.as_mut() { d.back_shown = !d.back_shown; } s.show_detail(); }); }
    }
}

/// Zeile in der Liste angetippt: Ordner auf-/zuklappen, Eintrag öffnen.
fn open_entry(p: usize) {
    let hit = with_st(|s| s.visible.get(p).map(|(v, _)| *v)).flatten();
    match hit {
        Some(Vis::Folder(k)) => {
            with_st(|s| {
                let id = s.folders[k].uuid.clone();
                if !s.expanded.remove(&id) { s.expanded.insert(id); }
                let q = s.query.clone();
                s.apply_filter(&q);
            });
        }
        Some(Vis::Entry(i)) => {
            if let Some(uuid) = with_st(|s| s.rows.get(i).map(|r| r.uuid.clone())).flatten() { open_uuid(&uuid); }
        }
        None => {}
    }
}

fn open_uuid(uuid: &str) { open_uuid_ex(uuid, true) }

/// Detailansicht füllen; `show` wechselt auf den Bildschirm „detail“ (sonst nur auffrischen).
fn open_uuid_ex(uuid: &str, show: bool) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let job = with_st(|s| {
        let v = s.vault.as_mut()?;
        let (live, _) = v.entries();
        let Some(e) = live.into_iter().find(|e| e.uuid == uuid) else { s.close_detail(); return None };
        let t = v.type_by_id(&e.type_id);
        let is_card = t.show_as_card || e.design.is_some();
        // Felder wie am PC: Typfelder, Zusatzfelder, übrige Werte; was auf der Karte steht, wird Kopierknopf.
        let mut fields = t.fields.clone();
        let mut known: HashSet<String> = fields.iter().map(|f| f.key.clone()).collect();
        for f in types::parse_extra_fields(e.values.get(types::EXTRA_FIELDS_KEY).map(String::as_str)) { if known.insert(f.key.clone()) { fields.push(f); } }
        let mut rest: Vec<&String> = e.values.keys().filter(|k| !types::INTERNAL_KEYS.contains(&k.as_str()) && !known.contains(*k)).collect();
        rest.sort();
        for k in rest { fields.push(types::FieldDef::custom(k, "text")); }
        let (mut on_card, mut copy, mut lines) = (HashMap::new(), vec![], vec![]);
        for g in types::FIELD_GROUPS {
            for f in fields.iter().filter(|f| f.group == g && !types::INTERNAL_KEYS.contains(&f.key.as_str())) {
                let Some(raw) = e.get(&f.key).filter(|v| !v.trim().is_empty()) else { continue };
                let label = field_label(f);
                let cv = if f.kind == "pan" || f.kind == "iban" { raw.replace(' ', "") } else { raw.to_string() };
                if is_card && f.show_on_card { on_card.insert(f.key.clone(), (label, cv)); continue; }
                let shown = match f.kind.as_str() {
                    "pan" => card::format_pan(raw),
                    "select" => option_label(f, raw),
                    "boolean" => if raw == "true" { "ja".into() } else { "nein".into() },
                    _ => raw.to_string(),
                };
                lines.push((label.clone(), shown, f.protected || f.kind == "secret" || f.kind == "password"));
                copy.push((label, cv));
            }
        }
        let keep = s.detail.as_ref().filter(|d| d.uuid == uuid);
        let (back_shown, revealed) = keep.map(|d| (d.back_shown, d.revealed.clone())).unwrap_or_default();
        s.detail = Some(Detail { uuid: uuid.to_string(), front: Image::default(), back: Image::default(), back_shown, copy, lines, revealed,
                                 design: None, face: card::Face::default(), on_card });
        w.set_d_title(ss(if e.title.is_empty() { "Ohne Titel".to_string() } else { e.title.clone() }));
        w.set_d_sub(ss(if is_card { String::new() } else { e.get("UserName").unwrap_or("").to_string() }));
        w.set_d_folder(ss(folder_path(&s.folders, &e.folder)));
        w.set_d_favorite(e.favorite);
        w.set_d_is_card(is_card);
        s.show_detail();
        if show { w.set_screen(ss("detail")); }
        if !is_card { return None; }
        let d = design_of(s, &e, &t);
        w.set_d_portrait(d.orientation == design::Orientation::Portrait);
        let logos = logos_for(&s.data_dir.join("logos"), &d, e.get("Network").map(str::trim).filter(|v| !v.is_empty()));
        let face = face_of(&e, &t, false);
        let bg = s.vault.as_ref().and_then(|v| background_of(v, &e.uuid, &d));
        if let Some(dt) = s.detail.as_mut() { dt.design = Some(d.clone()); dt.face = face.clone(); }
        Some((d, face, logos, bg, s.cfg.style()))
    }).flatten();
    let Some((d, face, logos, bg, style)) = job else { return };
    let scale = w.window().scale_factor();
    let width_px = ((w.window().size().width as f32 - 32.0 * scale).min(440.0 * scale)).max(64.0) as f64;
    let uuid = uuid.to_string();
    std::thread::spawn(move || {
        for back in [false, true] {
            let svg = card::design_to_svg(&d, &face, back, style, &logos, bg.as_deref());
            let (pw, ph) = card::card_size_px(width_px, d.orientation);
            let Some(buf) = card::rasterize(&svg, pw.round() as u32, ph.round() as u32) else { continue };
            let uuid = uuid.clone();
            let _ = slint::invoke_from_event_loop(move || {
                with_st(|s| {
                    let Some(dt) = s.detail.as_mut().filter(|dt| dt.uuid == uuid) else { return };
                    let img = Image::from_rgba8_premultiplied(buf);
                    if back { dt.back = img } else { dt.front = img }
                    s.show_detail();
                });
            });
        }
    });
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
        let r = vault::Vault::open(&path, &pw);
        let _ = slint::invoke_from_event_loop(move || {
            let still = with_st(|s| s.vault.as_ref().is_some_and(|v| v.path == path)).unwrap_or(false);
            if !still { return; }
            if let Ok(v) = r {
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

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeBioResult<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, ok: jboolean, msg: JString<'l>, pw: JString<'l>) {
    let msg = jstr(&mut env, &msg).unwrap_or_default();
    let pw = jstr(&mut env, &pw);
    let ok = ok != 0;
    let _ = slint::invoke_from_event_loop(move || {
        let Some(w) = with_st(|s| s.w()) else { return };
        w.set_bio_enrolled(bio_ok());
        match (ok, pw) {
            // Passwort wird schon geprüft: der Finger kam zu spät.
            (true, Some(_)) if w.get_busy() => {}
            (true, Some(pw)) => start_unlock(pw),
            _ => w.set_status(ss(msg)),
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeBioListening<'l>(_env: JNIEnv<'l>, _this: JObject<'l>, on: jboolean) {
    let on = on != 0;
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(w) = with_st(|s| s.w()) { w.set_bio_listening(on && w.get_screen() == "unlock"); }
    });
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
    let _ = slint::invoke_from_event_loop(|| { with_st(|s| if s.vault.is_some() { s.lock() }); });
}

/// Autofill: Tresor mit dem (per Fingerabdruck entschlüsselten) Passwort öffnen und passende Anmeldungen
/// als JSON liefern: [{"title","user","pass","match"}]. Läuft im Autofill-Prozess ohne Slint.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_findLogins<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, pw: JString<'l>, pkg: JString<'l>, domain: JString<'l>) -> jstring {
    let dir = jstr(&mut env, &dir).unwrap_or_default();
    let pw = jstr(&mut env, &pw).unwrap_or_default();
    let pkg = jstr(&mut env, &pkg).unwrap_or_default();
    let domain = jstr(&mut env, &domain).unwrap_or_default();
    let out = find_logins(Path::new(&dir), &pw, &pkg, &domain);
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Wie gut passt der Eintrag (Feld URL) zur App bzw. Webseite? 2 = gleiche App oder gleicher Rechner
/// (auch Unterseite wie login.bank.de zu bank.de), 1 = gleiche Domain (zonasegura.viabcp.com zu viabcp.com), 0 = gar nicht.
fn url_score(url: &str, pkg: &str, want_host: &str) -> u8 {
    if !pkg.is_empty() && url == format!("androidapp://{pkg}") { return 2; }
    let h = import::host_of(url);
    if want_host.is_empty() || h.is_empty() || url.starts_with("androidapp://") { return 0; }
    if h == want_host || want_host.ends_with(&format!(".{h}")) { return 2; }
    if import::base_domain(&h) == import::base_domain(want_host) { 1 } else { 0 }
}

fn find_logins(dir: &Path, pw: &str, pkg: &str, domain: &str) -> String {
    let t0 = Instant::now();
    let Some(path) = vault_path(dir) else { return serde_json::json!({"error": "kein Tresor"}).to_string() };
    let mut v = match vault::Vault::open(&path, pw) { Ok(v) => v, Err(e) => return serde_json::json!({"error": e.to_string()}).to_string() };
    let (live, _) = v.entries();
    let want_host = import::host_of(domain);
    let mut scored = vec![];
    let mut others = vec![];
    for e in live.iter().filter(|e| e.get("Password").is_some()) {
        let score = url_score(e.get("URL").unwrap_or(""), pkg, &want_host);
        let j = serde_json::json!({"title": e.title, "user": e.get("UserName").unwrap_or(""), "pass": e.get("Password").unwrap_or(""), "match": score > 0});
        if score > 0 { scored.push((score, j)) } else { others.push(j) }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    let mut hits: Vec<serde_json::Value> = scored.into_iter().map(|(_, j)| j).collect();
    log::info!("Autofill-Suche: {} Treffer, {} weitere, {} ms", hits.len(), others.len(), t0.elapsed().as_millis());
    hits.extend(others.into_iter().take(3));
    serde_json::Value::Array(hits).to_string()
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

// ---- Zurück-Taste ------------------------------------------------------------------------------

/// Zurück-Taste, wenn sie kein Bildschirm selbst behandelt: offene Dialoge schließen, sonst eine Ebene zurück.
/// `false` = nicht behandelt (Android darf die App dann in den Hintergrund legen).
fn back() -> bool {
    let Some(w) = with_st(|s| s.w()) else { return false };
    if w.get_confirm_open() { edit::confirm_result(false); return true; }
    if w.get_gen_open() { w.set_gen_open(false); return true; }
    if w.get_af_open() { w.set_af_open(false); return true; }
    if w.get_pick_open() { w.set_pick_open(false); with_st(|s| s.pick = None); return true; }
    if w.get_l_menu() { w.set_l_menu(false); return true; }
    if w.get_d_menu() { w.set_d_menu(false); return true; }
    if w.get_pair_mode() != "" { sync_android::pair_cancel(); return true; }
    match w.get_screen().as_str() {
        "detail" => { with_st(|s| s.close_detail()); true }
        "editor" => { edit::ed_cancel(); true }
        "newtype" | "trash" | "folder" | "sync" => { w.set_screen(ss("list")); true }
        "pwchange" | "help" => { w.set_screen(ss("settings")); true }
        "settings" => { with_st(|s| s.w().set_screen(ss(if s.vault.is_some() { "list" } else { "unlock" }))); true }
        "adopt" => { with_st(|s| { s.sync.adopt = None; s.w().set_screen(ss("unlock")); }); true }
        _ => false,
    }
}

// ---- Start -------------------------------------------------------------------------------------

mod embedded_logos { include!(concat!(env!("OUT_DIR"), "/logos.rs")); }

/// Eingebaute Banklogos nach files/logos legen (nur fehlende oder geänderte), damit jedes Gerät sie hat.
fn unpack_logos(data_dir: &Path) {
    let dir = data_dir.join("logos");
    if std::fs::create_dir_all(&dir).is_err() { return; }
    let mut n = 0;
    for (name, bytes) in embedded_logos::LOGOS {
        let p = dir.join(name);
        if std::fs::metadata(&p).map(|m| m.len() as usize).ok() != Some(bytes.len()) && std::fs::write(&p, bytes).is_ok() { n += 1; }
    }
    if n > 0 { log::info!("cardfold: {n} Logos ausgepackt"); }
}

#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("cardfold"));
    let t0 = Instant::now();
    let data_dir = app.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/data/de.physikalis.cardfold.rs/files"));
    unpack_logos(&data_dir);
    let _ = APP.set(app.clone());
    slint::android::init(app).expect("Slint-Android");
    let w = AppWindow::new().expect("Fenster");
    let model = Rc::new(VecModel::<Item>::default());
    w.set_items(model.clone().into());
    let tpl_model = Rc::new(VecModel::<Tpl>::default());
    w.set_ed_templates(tpl_model.clone().into());
    let tpl = Rc::new(templates::Templates::load());
    let name = vault_path(&data_dir).and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "Kein Tresor".into());
    w.set_vault_name(ss(&name));
    let install_id = sync_android::install_id(&data_dir);
    let cfg = Cfg::load(&data_dir);
    ST.with(|s| *s.borrow_mut() = Some(St { w: w.as_weak(), data_dir, vault: None, password: String::new(), rows: vec![], visible: vec![], model, tpl, generation: 0,
        install_id, sync: Default::default(), detail: None, cfg, folders: vec![], folder_imgs: HashMap::new(), expanded: HashSet::new(), query: String::new(),
        img_cache: HashMap::new(), ed: None, ed_gen: 0, tpl_model, confirm: None, pick: None, fe: None, trash: vec![] }));

    w.on_unlock(|pw| { if !pw.is_empty() { start_unlock(pw.to_string()) } });
    w.on_bio_unlock(|| { with_activity(|env, act| { env.call_method(act, "bioUnlock", "()V", &[])?; Ok(()) }); });
    w.on_bio_enroll(|| {
        let Some((pw, dir)) = with_st(|s| (s.password.clone(), s.data_dir.clone())) else { return };
        if let Some(f) = vault_path(&dir).and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned())) {
            let _ = std::fs::write(dir.join("bio_tresor"), f);
        }
        call_void_str("bioEnroll", &pw);
    });
    w.on_pick_vault(|i| pick_vault(i as usize));
    w.on_new_vault(open_new_vault);
    w.on_lock(|| { with_st(|s| s.lock()); });
    w.on_back(back);
    w.on_open_sync(sync_android::open_sync);
    w.on_sync_now(sync_android::sync_now);
    w.on_sync_add(sync_android::sync_add);
    w.on_sync_join(|| sync_android::open_join(false));
    w.on_sync_remove(|i| sync_android::sync_remove(i as usize));
    w.on_pair_cancel(sync_android::pair_cancel);
    w.on_pair_start(|c, a, i| sync_android::pair_start(&c, &a, i, vec![]));
    w.on_pair_scan(|| { with_activity(|env, act| { env.call_method(act, "scanQr", "()V", &[])?; Ok(()) }); });
    w.on_start_from_device(|| { with_st(|s| s.w().set_adopt_new(false)); sync_android::open_join(true) });
    w.on_adopt(|n, a, b| {
        if with_st(|s| s.w().get_adopt_new()).unwrap_or(false) { create_vault(&n, &a, &b) } else { sync_android::adopt(&n, &a, &b) }
    });
    w.on_adopt_cancel(|| { with_st(|s| { s.sync.adopt = None; s.w().set_screen(ss("unlock")); }); });
    w.on_search(|q| { with_st(|s| s.apply_filter(&q)); });
    w.on_open_entry(|p| open_entry(p as usize));
    w.on_d_close(|| { with_st(|s| s.close_detail()); });
    w.on_d_card_tap(card_tap);
    w.on_open_settings(|| { with_st(|s| { s.show_cfg(); s.w().set_screen(ss("settings")); }); });
    w.set_st_clip_items(Rc::new(VecModel::from(CLIP_LABELS.iter().map(ss).collect::<Vec<_>>())).into());
    w.set_st_lock_items(Rc::new(VecModel::from(LOCK_LABELS.iter().map(ss).collect::<Vec<_>>())).into());
    w.set_help_items(Rc::new(VecModel::from(help_items())).into());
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
                _ => false,
            };
            s.cfg.save(&s.data_dir);
            s.cfg.apply_lock();
            s.show_cfg();
            relist
        }).unwrap_or(false);
        if k == "clip" && with_st(|s| s.cfg.clip_secs() == 0 || s.cfg.clip_secs() > 30).unwrap_or(false) { call_void("askNotify"); }
        if relist { reload_list(); with_st(|s| s.w().set_screen(ss("settings"))); }
    });
    w.on_d_reveal(|i| { with_st(|s| { if let Some(d) = s.detail.as_mut() { let i = i as usize; if !d.revealed.remove(&i) { d.revealed.insert(i); } } s.show_detail(); }); });
    w.on_d_copy(|i| {
        if let Some((label, v)) = with_st(|s| s.detail.as_ref().and_then(|d| d.copy.get(i as usize).cloned())).flatten() { copy_value(&label, &v); }
    });
    w.on_copy(|p, key| {
        let r = with_st(|s| match s.visible.get(p as usize) { Some((Vis::Entry(i), _)) => s.rows[*i].values.get(key.as_str()).cloned(), _ => None });
        if let Some(v) = r.flatten() {
            let v: String = if key == "Card Number" { v.chars().filter(|c| !c.is_whitespace()).collect() } else { v };
            let label = match key.as_str() { "Card Number" => "Kartennummer", "UserName" => "Benutzername", "Password" => "Passwort", k => k };
            copy_value(label, &v);
        }
    });
    edit::connect(&w);
    with_st(|s| { s.show_cfg(); s.cfg.apply_lock(); });
    w.set_bio_available(call_bool("bioAvailable"));
    // Übergang: Fingerabdruck aus einer älteren Version gehört zum bisher aktuellen Tresor.
    if call_bool("bioEnrolled") {
        if let Some(dir) = with_st(|s| s.data_dir.clone()) {
            if !dir.join("bio_tresor").exists() {
                if let Some(f) = vault_path(&dir).and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned())) {
                    let _ = std::fs::write(dir.join("bio_tresor"), f);
                }
            }
        }
    }
    refresh_vaults(&w);
    w.set_bio_enrolled(bio_ok());
    w.on_bio_arm(arm_bio);
    arm_bio(w.get_screen() == "unlock");
    let (top, bottom) = insets_px();
    if top > 0 { let s = w.window().scale_factor(); w.set_top_inset(top as f32 / s + 4.0); w.set_bottom_inset(bottom as f32 / s + 4.0); }
    w.set_info(ss(format!("Oberfläche bereit nach {} ms (ab Rust-Start)", t0.elapsed().as_millis())));
    log::info!("Oberfläche bereit: {} ms", t0.elapsed().as_millis());
    w.run().expect("Ereignisschleife");
}

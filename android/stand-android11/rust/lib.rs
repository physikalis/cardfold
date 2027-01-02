//! Cardfold-Android-Probe: derselbe Rust-Kern wie am PC (KDBX, Kartengrafik), Slint-Oberfläche,
//! Kotlin nur für Fingerabdruck/Keystore, Zwischenablage und den Autofill-Dienst (über JNI).
#[path = "../../../src/design.rs"] #[allow(dead_code)] mod design;
#[path = "../../../src/klickfeld.rs"] mod klickfeld;
#[path = "../../../src/card.rs"] #[allow(dead_code)] mod card;
#[path = "../../../src/templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../../../src/types.rs"] #[allow(dead_code)] mod types;
#[path = "../../../src/vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../../../src/sync.rs"] #[allow(dead_code)] mod sync;
#[path = "../../../src/i18n.rs"] #[allow(dead_code)] mod i18n;
mod sync_android;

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
struct Cfg { theme: usize, list_icons: bool, icons_large: bool, detail_compact: bool, clip_secs: u32, lock_secs: i32, lock_screen_off: bool }

impl Default for Cfg {
    fn default() -> Self { Cfg { theme: 0, list_icons: true, icons_large: false, detail_compact: true, clip_secs: 30, lock_secs: 120, lock_screen_off: true } }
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
              lock_screen_off: b("lockScreenOff", d.lock_screen_off) }
    }
    fn save(&self, dir: &Path) {
        let j = serde_json::json!({ "theme": self.theme, "listIcons": self.list_icons, "iconsLarge": self.icons_large, "detailCompact": self.detail_compact,
                                    "clipSecs": self.clip_secs, "lockSecs": self.lock_secs, "lockScreenOff": self.lock_screen_off });
        let _ = std::fs::write(dir.join("einstellungen.json"), j.to_string());
    }
    fn clip_secs(&self) -> u32 { self.clip_secs }
    fn clip_hint(&self) -> String {
        match self.clip_secs { 0 => "bleibt bis „Vergessen“ (Benachrichtigung oben)".into(), s if s < 60 => format!("wird nach {s} s gelöscht"), 3600 => "wird nach 1 h gelöscht".into(), s => format!("wird nach {} min gelöscht", s / 60) }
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
    vec![p("text", "helpIntro"),
         p("title", "helpClipTitle"), p("sub", "helpClipShort"), p("text", "helpClipShortPro"), p("text", "helpClipShortCon"),
         p("sub", "helpClipLong"), p("text", "helpClipLongPro"), p("text", "helpClipLongCon"),
         p("sub", "helpClipOnce"), p("text", "helpClipOncePro"), p("text", "helpClipOnceCon"), p("note", "helpClipCardfold"),
         p("title", "helpLockTitle"), p("sub", "helpLockShort"), p("text", "helpLockShortPro"), p("text", "helpLockShortCon"),
         p("sub", "helpLockLong"), p("text", "helpLockLongPro"), p("text", "helpLockLongCon"),
         p("tip", "helpRecommendation")]
}

// ---- Zustand -----------------------------------------------------------------------------------

struct Row {
    title: String,
    sub: String,
    is_card: bool,
    uuid: String,
    values: HashMap<String, String>,
    logo: Image,
}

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
    visible: Vec<usize>,
    model: Rc<VecModel<Item>>,
    tpl: Rc<templates::Templates>,
    generation: u64,
    install_id: String,
    sync: sync_android::SyncSt,
    detail: Option<Detail>,
    cfg: Cfg,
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

fn item_of(r: &Row) -> Item {
    Item {
        title: ss(&r.title), sub: ss(&r.sub), is_card: r.is_card,
        logo: r.logo.clone(),
        has_number: r.values.get("Card Number").is_some_and(|v| !v.is_empty()),
        has_user: r.values.get("UserName").is_some_and(|v| !v.is_empty()),
        has_pw: r.values.get("Password").is_some_and(|v| !v.is_empty()),
    }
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
        if w.get_screen() == "detail" { w.set_screen(ss("list")); }
    }

    fn show_cfg(&self) {
        let w = self.w();
        let c = &self.cfg;
        w.set_st_theme(c.theme as i32);
        w.set_st_list_icons(c.list_icons);
        w.set_st_icons_large(c.icons_large);
        w.set_st_detail_compact(c.detail_compact);
        w.set_st_clip(CLIP_SECS.iter().position(|x| *x == c.clip_secs).unwrap_or(1) as i32);
        w.set_st_lock(LOCK_SECS.iter().position(|x| *x == c.lock_secs).unwrap_or(2) as i32);
        w.set_st_lock_screen_off(c.lock_screen_off);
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

    fn refresh_row(&self, i: usize) {
        if let Some(p) = self.visible.iter().position(|&v| v == i) { self.model.set_row_data(p, item_of(&self.rows[i])); }
    }

    fn apply_filter(&mut self, q: &str) {
        let q = q.trim().to_lowercase();
        self.visible = (0..self.rows.len()).filter(|&i| {
            q.is_empty() || self.rows[i].title.to_lowercase().contains(&q) || self.rows[i].sub.to_lowercase().contains(&q)
        }).collect();
        let items: Vec<Item> = self.visible.iter().map(|&i| item_of(&self.rows[i])).collect();
        self.model.set_vec(items);
    }

    fn lock(&mut self) {
        self.vault = None;
        self.password.clear();
        self.rows.clear();
        self.visible.clear();
        self.model.set_vec(vec![]);
        self.generation += 1;
        self.close_detail();
        let w = self.w();
        w.set_pw(ss(""));
        w.set_query(ss(""));
        w.set_status(ss(""));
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
    let k = if with_st(|s| s.cfg.icons_large).unwrap_or(false) { 1.6 } else { 1.0 };
    let (lw, lh) = ((46.0 * k * scale).round() as u32, (19.0 * k * scale).round() as u32);
    let mut jobs = vec![];
    let generation = with_st(|s| {
        s.rows.clear();
        let logo_dir = s.data_dir.join("logos");
        for e in &live {
            let t = v.type_by_id(&e.type_id);
            let is_card = t.show_as_card || e.design.is_some();
            // Diskret: Karten ohne Nummer, nur Name und Logo; Zugänge mit Benutzername.
            let sub = if is_card { String::new() } else { e.get("UserName").unwrap_or("").to_string() };
            if is_card {
                let d = design_of(s, e, &t);
                let network = e.get("Network").map(str::trim).filter(|v| !v.is_empty());
                let logos = logos_for(&logo_dir, &d, network);
                if let Some(src) = logos.bank.or(logos.network) { jobs.push((s.rows.len(), src)); }
            }
            s.rows.push(Row { title: e.title.clone(), sub, is_card, uuid: e.uuid.clone(), values: e.values.clone(), logo: Image::default() });
        }
        s.vault = Some(v);
        s.password = pw;
        s.apply_filter("");
        s.generation
    }).unwrap_or(0);
    let list_ms = t0.elapsed().as_millis();
    w.set_vault_name(ss(with_st(|s| s.vault.as_ref().map(|v| v.name())).flatten().unwrap_or_default()));
    w.set_bio_enrolled(call_bool("bioEnrolled"));
    sync_android::after_unlock();
    if w.get_screen() != "sync" { w.set_screen(ss("list")); }
    w.set_info(ss(format!("Entsperren {unlock_ms} ms · Liste {list_ms} ms")));
    let n = jobs.len();
    std::thread::spawn(move || {
        let t0 = Instant::now();
        let mut done: HashMap<String, Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>> = HashMap::new();
        for (i, src) in jobs {
            let buf = done.entry(src.clone()).or_insert_with(|| card::logo_mark(&src, lw, lh)).clone();
            let Some(buf) = buf else { continue };
            let g = generation;
            let _ = slint::invoke_from_event_loop(move || {
                with_st(|s| {
                    if s.generation != g || i >= s.rows.len() { return; }
                    s.rows[i].logo = Image::from_rgba8(buf);
                    s.refresh_row(i);
                });
            });
        }
        log::info!("{n} Logos: {} ms", t0.elapsed().as_millis());
    });
    // Nach einem Abgleich: offene Detailansicht mit dem neuen Stand zeigen (oder schließen, falls gelöscht).
    if let Some(uuid) = with_st(|s| s.detail.as_ref().map(|d| d.uuid.clone())).flatten() { open_uuid(&uuid); }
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
    let pre = match f.key.as_str() { "Network" | "Network 2" => "network_", "Card Kind" => "cardKind_", "Document Type" => "docType_", "Account Type" => "accountType_", _ => "" };
    let k = format!("{pre}{v}");
    if !pre.is_empty() && i18n::has(&k) { i18n::tr(&k, 0) } else { v.to_string() }
}

/// Kopieren mit Hinweis oben in der App; die Löschzeit kommt aus den Einstellungen.
fn copy_value(label: &str, value: &str) {
    let Some((secs, hint, w)) = with_st(|s| (s.cfg.clip_secs(), s.cfg.clip_hint(), s.w())) else { return };
    copy_to_clipboard(label, value, secs);
    w.set_status(ss(format!("{label} kopiert – {hint}")));
    let ww = w.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_secs(4), move || { if let Some(w) = ww.upgrade() { w.set_status(ss("")); } });
}

/// Karte angetippt (fx, fy = Anteil von Breite/Höhe): Feld kopieren, sonst umdrehen.
fn card_tap(fx: f32, fy: f32) {
    let hit = with_st(|s| {
        let d = s.detail.as_ref()?;
        let key = card::field_at(d.design.as_ref()?, &d.face, d.back_shown, None, fx as f64, fy as f64)?;
        d.on_card.get(key).cloned()
    }).flatten();
    match hit {
        Some((label, v)) => copy_value(&label, &v),
        None => { with_st(|s| { if let Some(d) = s.detail.as_mut() { d.back_shown = !d.back_shown; } s.show_detail(); }); }
    }
}

/// Eintrag in der Liste angetippt.
fn open_entry(p: usize) {
    if let Some(uuid) = with_st(|s| s.visible.get(p).map(|&i| s.rows[i].uuid.clone())).flatten() { open_uuid(&uuid); }
}

fn open_uuid(uuid: &str) {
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
                lines.push((label.clone(), shown, f.protected));
                copy.push((label, cv));
            }
        }
        let keep = s.detail.as_ref().filter(|d| d.uuid == uuid);
        let (back_shown, revealed) = keep.map(|d| (d.back_shown, d.revealed.clone())).unwrap_or_default();
        s.detail = Some(Detail { uuid: uuid.to_string(), front: Image::default(), back: Image::default(), back_shown, copy, lines, revealed,
                                 design: None, face: card::Face::default(), on_card });
        w.set_d_title(ss(if e.title.is_empty() { "Ohne Titel".to_string() } else { e.title.clone() }));
        w.set_d_sub(ss(if is_card { String::new() } else { e.get("UserName").unwrap_or("").to_string() }));
        w.set_d_is_card(is_card);
        s.show_detail();
        w.set_screen(ss("detail"));
        if !is_card { return None; }
        let d = design_of(s, &e, &t);
        w.set_d_portrait(d.orientation == design::Orientation::Portrait);
        let logos = logos_for(&s.data_dir.join("logos"), &d, e.get("Network").map(str::trim).filter(|v| !v.is_empty()));
        let face = face_of(&e, &t, false);
        if let Some(dt) = s.detail.as_mut() { dt.design = Some(d.clone()); dt.face = face.clone(); }
        Some((d, face, logos))
    }).flatten();
    let Some((d, face, logos)) = job else { return };
    let scale = w.window().scale_factor();
    let width_px = (w.window().size().width as f32 - 32.0 * scale).max(64.0) as f64;
    let uuid = uuid.to_string();
    std::thread::spawn(move || {
        for back in [false, true] {
            let svg = card::design_to_svg(&d, &face, back, None, &logos, None);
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

/// Liste nach einem Abgleich neu aufbauen (Karten neu zeichnen).
fn reload_list() {
    let Some((v, pw)) = with_st(|s| { s.generation += 1; s.vault.take().map(|v| (v, s.password.clone())) }).flatten() else { return };
    opened(Ok(v), pw, 0);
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
        w.set_bio_enrolled(call_bool("bioEnrolled"));
        match (ok, pw) {
            (true, Some(pw)) => start_unlock(pw),
            _ => w.set_status(ss(msg)),
        }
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

fn find_logins(dir: &Path, pw: &str, pkg: &str, domain: &str) -> String {
    let t0 = Instant::now();
    let Some(path) = vault_path(dir) else { return serde_json::json!({"error": "kein Tresor"}).to_string() };
    let mut v = match vault::Vault::open(&path, pw) { Ok(v) => v, Err(e) => return serde_json::json!({"error": e.to_string()}).to_string() };
    let (live, _) = v.entries();
    let host = |u: &str| u.split("://").nth(1).unwrap_or(u).split(['/', ':', '?']).next().unwrap_or("").trim_start_matches("www.").to_lowercase();
    let want_domain = host(domain);
    let mut hits = vec![];
    let mut others = vec![];
    for e in live.iter().filter(|e| e.get("Password").is_some()) {
        let url = e.get("URL").unwrap_or("");
        let exact = (!pkg.is_empty() && url == format!("androidapp://{pkg}"))
            || (!want_domain.is_empty() && { let h = host(url); !h.is_empty() && (h == want_domain || want_domain.ends_with(&format!(".{h}"))) });
        let j = serde_json::json!({"title": e.title, "user": e.get("UserName").unwrap_or(""), "pass": e.get("Password").unwrap_or(""), "match": exact});
        if exact { hits.push(j) } else { others.push(j) }
    }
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

// ---- Start -------------------------------------------------------------------------------------

#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("cardfold"));
    let t0 = Instant::now();
    let data_dir = app.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/data/de.physikalis.cardfold.rs/files"));
    let _ = APP.set(app.clone());
    slint::android::init(app).expect("Slint-Android");
    let w = AppWindow::new().expect("Fenster");
    let model = Rc::new(VecModel::<Item>::default());
    w.set_items(model.clone().into());
    let tpl = Rc::new(templates::Templates::load());
    let name = vault_path(&data_dir).and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "Kein Tresor".into());
    w.set_vault_name(ss(&name));
    let install_id = sync_android::install_id(&data_dir);
    let cfg = Cfg::load(&data_dir);
    ST.with(|s| *s.borrow_mut() = Some(St { w: w.as_weak(), data_dir, vault: None, password: String::new(), rows: vec![], visible: vec![], model, tpl, generation: 0, install_id, sync: Default::default(), detail: None, cfg }));

    w.on_unlock(|pw| { if !pw.is_empty() { start_unlock(pw.to_string()) } });
    w.on_bio_unlock(|| { with_activity(|env, act| { env.call_method(act, "bioUnlock", "()V", &[])?; Ok(()) }); });
    w.on_bio_enroll(|| { if let Some(pw) = with_st(|s| s.password.clone()) { call_void_str("bioEnroll", &pw); } });
    w.on_lock(|| { with_st(|s| s.lock()); });
    w.on_open_sync(sync_android::open_sync);
    w.on_sync_now(sync_android::sync_now);
    w.on_sync_add(sync_android::sync_add);
    w.on_sync_join(|| sync_android::open_join(false));
    w.on_sync_remove(|i| sync_android::sync_remove(i as usize));
    w.on_pair_cancel(sync_android::pair_cancel);
    w.on_pair_start(|c, a, i| sync_android::pair_start(&c, &a, i, vec![]));
    w.on_pair_scan(|| { with_activity(|env, act| { env.call_method(act, "scanQr", "()V", &[])?; Ok(()) }); });
    w.on_start_from_device(|| sync_android::open_join(true));
    w.on_adopt(|n, a, b| sync_android::adopt(&n, &a, &b));
    w.on_adopt_cancel(|| { with_st(|s| { s.sync.adopt = None; s.w().set_screen(ss("unlock")); }); });
    w.on_search(|q| { with_st(|s| s.apply_filter(&q)); });
    w.on_open_entry(|p| open_entry(p as usize));
    w.on_d_close(|| { with_st(|s| s.close_detail()); });
    w.on_d_card_tap(card_tap);
    w.on_open_settings(|| { with_st(|s| { s.show_cfg(); s.w().set_screen(ss("settings")); }); });
    w.set_st_clip_items(Rc::new(VecModel::from(CLIP_LABELS.iter().map(ss).collect::<Vec<_>>())).into());
    w.set_st_lock_items(Rc::new(VecModel::from(LOCK_LABELS.iter().map(ss).collect::<Vec<_>>())).into());
    w.set_help_items(Rc::new(VecModel::from(help_items())).into());
    w.on_open_help(|| { with_st(|s| s.w().set_screen(ss("help"))); });
    w.on_help_close(|| { with_st(|s| s.w().set_screen(ss("settings"))); });
    w.on_settings_close(|| { with_st(|s| s.w().set_screen(ss(if s.vault.is_some() { "list" } else { "unlock" }))); });
    w.on_st_changed(|k, i| {
        let i = i.max(0) as usize;
        let relist = with_st(|s| {
            let c = &mut s.cfg;
            let relist = match k.as_str() {
                "theme" => { c.theme = i.min(2); false }
                "icons" => { c.list_icons = i == 0; false }
                "iconsize" => { c.icons_large = i == 1; true }
                "detail" => { c.detail_compact = i == 0; false }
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
        let r = with_st(|s| s.visible.get(p as usize).and_then(|&i| s.rows[i].values.get(key.as_str()).cloned()).map(|v| (v, s.w())));
        if let Some((v, w)) = r.flatten() {
            let _ = w;
            let v: String = if key == "Card Number" { v.chars().filter(|c| !c.is_whitespace()).collect() } else { v };
            let label = match key.as_str() { "Card Number" => "Kartennummer", "UserName" => "Benutzername", "Password" => "Passwort", k => k };
            copy_value(label, &v);
        }
    });
    with_st(|s| { s.show_cfg(); s.cfg.apply_lock(); });
    w.set_bio_available(call_bool("bioAvailable"));
    w.set_bio_enrolled(call_bool("bioEnrolled"));
    let (top, bottom) = insets_px();
    if top > 0 { let s = w.window().scale_factor(); w.set_top_inset(top as f32 / s + 4.0); w.set_bottom_inset(bottom as f32 / s + 4.0); }
    w.set_info(ss(format!("Oberfläche bereit nach {} ms (ab Rust-Start)", t0.elapsed().as_millis())));
    log::info!("Oberfläche bereit: {} ms", t0.elapsed().as_millis());
    w.run().expect("Ereignisschleife");
}

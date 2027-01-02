//! Einstellungen (wie settings.dart), gespeichert als JSON im Benutzerprofil,
//! sowie Passwortgenerator und Stärkeschätzung (wie password_generator.dart).

use serde_json::{json, Value};
use std::path::PathBuf;

pub struct Settings {
    pub idle_secs: u64,
    pub background_secs: u64,
    pub clipboard_secs: u64,
    /// Zusätzlich: nach dem ersten Einfügen leeren (nur Windows).
    pub clipboard_once: bool,
    /// None = je Karte, Some(true) = alle geprägt, Some(false) = alle gedruckt
    pub global_embossed: Option<bool>,
    /// None = Systemsprache
    pub locale: Option<String>,
    pub recent: Vec<String>,
    pub second_backup: Option<String>,
    pub reminder_enabled: bool,
    /// Je Tresor: Zeitpunkt der nächsten Passwortfrage (ms) und Stufe in `REMINDER_DAYS`
    pub reminder: std::collections::BTreeMap<String, (i64, usize)>,
    /// Zufällige Kennung dieser Installation (Geräteschlüssel gelten nur hier).
    pub install_id: String,
    pub device_name: Option<String>,
    /// Darstellung: 0 = System, 1 = hell, 2 = dunkel
    pub theme: usize,
    /// Logos/Symbole in der Liste anzeigen
    pub list_icons: bool,
    /// Große Logos/Symbole in der Liste
    pub icons_large: bool,
    /// Details als kompaktes Textfeld (wie eWallet) statt Tabelle
    pub detail_compact: bool,
    /// Beim Minimieren aus der Taskleiste in den Infobereich
    pub tray: bool,
    /// Karten in der Liste als Miniatur ihres Designs statt Banklogo
    pub list_thumbs: bool,
    /// Linke Leiste eingeklappt (nur Symbole)
    pub nav_collapsed: bool,
    /// Fensterlage beim letzten Beenden: x, y, Breite, Höhe (physische Pixel), maximiert (0/1).
    pub window: Option<[i64; 5]>,
    /// Zugeklappte Ordner (Kennungen)
    pub folders_closed: Vec<String>,
    /// Schlüsseldatei je Tresor (Tresorpfad → Pfad der Schlüsseldatei)
    pub keyfiles: std::collections::BTreeMap<String, String>,
    /// Browser-Anschluss (Erweiterung KeePassXC-Browser) eingeschaltet.
    pub browser: bool,
    /// Browser-Zugang nach dem Sperren (ruhe.rs): 0 gleich mitsperren, 1 bis zur Bildschirmsperre, 2 bis zum Beenden
    pub browser_ruhe: u8,
    /// Der Hinweis, dass Cardfold für den Browser im Hintergrund bleibt, war schon da.
    pub ruhe_erklaert: bool,
    /// Vorwarnzeit für Ablaufhinweise in Tagen: Bankkarten, Reisepässe, Ausweise, alles andere.
    /// Bankkarten, Reisepässe, Ausweise, alles andere, Abos (vor Kündigungsfrist), Bezahldienste/Mitgliedschaften/Versicherungen, Softwarelizenzen.
    pub warn_days: [i64; 7],
    /// Rückkehr von der großen Kartenansicht in die diskrete Ansicht nach so vielen Sekunden ohne Bedienung (0 = nie).
    pub discreet_secs: u64,
    /// Diskrete Kacheln: Ziffern als 0 statt als Punkte.
    pub mask_zero: bool,
    /// Archivordner melden keine Abläufe.
    pub archive_silent: bool,
    /// Windows: beim Entsperren einen Hinweis zeigen, wenn etwas abläuft.
    pub unlock_notice: bool,
    /// Benachrichtigungen mit Namen der Karte (Standard: ohne).
    pub notify_names: bool,
    /// Android: Benachrichtigung auch bei gesperrtem Tresor. Am PC: Ablaufhinweis auf der Startseite, ohne Entsperren.
    pub notify_locked: bool,
    /// Termine für den Ablaufhinweis bei gesperrtem Tresor (Tresorpfad → Einträge). Nur „ab wann“ (JJJJ-MM-TT),
    /// ob es ein Abo ist, und den Namen nur mit „Namen zeigen“; Karteninhalte nie.
    pub due: std::collections::BTreeMap<String, Vec<Due>>,
    /// Sicherheitsübersicht: Passwörter gelten ab so vielen Tagen als sehr alt (0 = nicht prüfen).
    pub pw_old_days: i64,
    /// Land für Bankdaten (Kürzel); None = aus der Spracheinstellung des Systems.
    pub land: Option<String>,
    /// Selbst gewählter Update-Ordner; None = der Ordner, aus dem das Setup gestartet wurde.
    pub update_ordner: Option<String>,
    /// Bereitliegendes Update beim Beenden installieren.
    pub update_beim_beenden: bool,
    /// Build, dessen Installation beim Beenden abgelehnt wurde; er wird nicht erneut von selbst gestartet.
    pub update_abgelehnt: u32,
}

/// Ein bald fälliger Eintrag für den Hinweis bei gesperrtem Tresor.
#[derive(Clone, Debug, PartialEq)]
pub struct Due { pub ab: String, pub abo: bool, pub name: Option<String> }

pub const REMINDER_DAYS: [i64; 4] = [1, 3, 7, 14];

/// Ordner der Einstellungen (%APPDATA%\Cardfold, portabel: `Daten` neben der exe).
pub fn config_dir() -> PathBuf { crate::datenort::config_dir() }

static FEHLER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn file() -> PathBuf { config_dir().join("einstellungen.json") }

impl Settings {
    pub fn load() -> Settings {
        let j: Value = std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({}));
        let u = |k: &str, d: u64| j.get(k).and_then(Value::as_u64).unwrap_or(d);
        Settings {
            idle_secs: u("lock.idleDesktopSeconds", 300),
            background_secs: u("lock.backgroundDesktopSeconds", 300),
            clipboard_secs: u("clipboard.clearSeconds", 30),
            clipboard_once: j.get("clipboard.clearAfterPaste").and_then(|v| v.as_bool()).unwrap_or(false),
            global_embossed: j.get("design.globalTextStyle").and_then(Value::as_str).map(|s| s == "embossed"),
            locale: j.get("ui.locale").and_then(Value::as_str).map(String::from),
            recent: j.get("vaults.recent").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default(),
            second_backup: j.get("backup.secondaryDir").and_then(Value::as_str).map(String::from),
            reminder_enabled: j.get("reminder.enabled").and_then(Value::as_bool).unwrap_or(true),
            reminder: match j.get("reminder.vaults").and_then(Value::as_object) {
                Some(o) => o.iter().filter_map(|(k, v)| Some((k.clone(), (v[0].as_i64()?, v[1].as_u64()? as usize)))).collect(),
                // Bis Fassung 0.3.0 galt eine Frist für alle Tresore.
                None => j.get("reminder.nextMillis").and_then(Value::as_i64).map(|n| j["vaults.recent"].as_array().into_iter().flatten()
                    .filter_map(|p| Some((p.as_str()?.to_lowercase(), (n, u("reminder.stage", 0) as usize)))).collect()).unwrap_or_default(),
            },
            install_id: j.get("sync.installId").and_then(Value::as_str).map(String::from).unwrap_or_default(),
            device_name: j.get("sync.deviceName").and_then(Value::as_str).map(String::from),
            theme: u("ui.theme", 0).min(2) as usize,
            list_icons: j.get("ui.listIcons").and_then(Value::as_bool).unwrap_or(true),
            icons_large: j.get("ui.iconsLarge").and_then(Value::as_bool).unwrap_or(false),
            detail_compact: j.get("ui.detailCompact").and_then(Value::as_bool).unwrap_or(true),
            tray: j.get("ui.minimizeToTray").and_then(Value::as_bool).unwrap_or(true),
            list_thumbs: j.get("ui.listThumbs").and_then(Value::as_bool).unwrap_or(true),
            nav_collapsed: j.get("ui.navCollapsed").and_then(Value::as_bool).unwrap_or(false),
            window: j.get("ui.window").and_then(Value::as_array).filter(|a| a.len() == 5).map(|a| { let v = |i: usize| a[i].as_i64().unwrap_or(0); [v(0), v(1), v(2), v(3), v(4)] }),
            keyfiles: j.get("vaults.keyfiles").and_then(Value::as_object).map(|o| o.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect()).unwrap_or_default(),
            folders_closed: j.get("ui.foldersClosed").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default(),
            browser: j.get("browser.enabled").and_then(Value::as_bool).unwrap_or(false),
            browser_ruhe: u("browser.afterLock", crate::ruhe::BEENDEN as u64).min(2) as u8,
            ruhe_erklaert: j.get("browser.afterLockShown").and_then(Value::as_bool).unwrap_or(false),
            warn_days: { let d = |k: &str, v: i64| j.get(k).and_then(Value::as_i64).unwrap_or(v); [d("expiry.bankDays", 56), d("expiry.passportDays", 274), d("expiry.idDays", 91), d("expiry.otherDays", 28), d("expiry.noticeDays", 14), d("expiry.serviceDays", 28), d("expiry.softwareDays", 28)] },
            discreet_secs: u("ui.discreetSeconds", 60),
            mask_zero: j.get("ui.maskZero").and_then(Value::as_bool).unwrap_or(false),
            archive_silent: j.get("expiry.archiveSilent").and_then(Value::as_bool).unwrap_or(true),
            unlock_notice: j.get("expiry.unlockNotice").and_then(Value::as_bool).unwrap_or(true),
            notify_names: j.get("expiry.notifyNames").and_then(Value::as_bool).unwrap_or(false),
            notify_locked: j.get("expiry.notifyLocked").and_then(Value::as_bool).unwrap_or(true),
            due: j.get("expiry.due").and_then(Value::as_object).map(|o| o.iter().map(|(k, v)| (k.clone(),
                v.as_array().into_iter().flatten().filter_map(|e| Some(Due {
                    ab: e.get("ab")?.as_str()?.to_string(),
                    abo: e.get("abo").and_then(Value::as_bool).unwrap_or(false),
                    name: e.get("name").and_then(Value::as_str).map(String::from),
                })).collect())).collect()).unwrap_or_default(),
            pw_old_days: j.get("security.oldDays").and_then(Value::as_i64).filter(|d| crate::sicherheit::ALT_TAGE.contains(d)).unwrap_or(crate::sicherheit::ALT_VORGABE),
            land: j.get("bank.land").and_then(Value::as_str).map(String::from),
            update_ordner: j.get("update.dir").and_then(Value::as_str).map(String::from),
            update_beim_beenden: j.get("update.onQuit").and_then(Value::as_bool).unwrap_or(true),
            update_abgelehnt: u("update.declinedBuild", 0) as u32,
        }
    }

    /// Kennung der Installation; wird beim ersten Abruf erzeugt und gespeichert.
    pub fn install_id(&mut self) -> String {
        if self.install_id.is_empty() {
            let mut b = [0u8; 12];
            getrandom::fill(&mut b).expect("Zufallsquelle");
            self.install_id = b.iter().map(|x| format!("{x:02x}")).collect();
            self.save();
        }
        self.install_id.clone()
    }

    pub fn device_name(&self) -> String {
        self.device_name.clone().filter(|n| !n.trim().is_empty())
            .or_else(|| std::env::var("COMPUTERNAME").ok().or_else(|| std::env::var("HOSTNAME").ok()).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| "Computer".into())
    }

    pub fn save(&self) {
        let mut j = json!({
            "lock.idleDesktopSeconds": self.idle_secs,
            "lock.backgroundDesktopSeconds": self.background_secs,
            "clipboard.clearSeconds": self.clipboard_secs,
            "clipboard.clearAfterPaste": self.clipboard_once,
            "vaults.recent": self.recent,
            "reminder.enabled": self.reminder_enabled,
            "reminder.vaults": self.reminder,
            "ui.theme": self.theme,
            "ui.listIcons": self.list_icons,
            "ui.iconsLarge": self.icons_large,
            "ui.detailCompact": self.detail_compact,
            "ui.minimizeToTray": self.tray,
            "ui.listThumbs": self.list_thumbs,
            "ui.navCollapsed": self.nav_collapsed,
            "ui.foldersClosed": self.folders_closed,
            "vaults.keyfiles": self.keyfiles,
            "browser.enabled": self.browser,
            "browser.afterLock": self.browser_ruhe,
            "browser.afterLockShown": self.ruhe_erklaert,
            "expiry.bankDays": self.warn_days[0],
            "expiry.passportDays": self.warn_days[1],
            "expiry.idDays": self.warn_days[2],
            "expiry.otherDays": self.warn_days[3],
            "expiry.noticeDays": self.warn_days[4],
            "expiry.serviceDays": self.warn_days[5],
            "expiry.softwareDays": self.warn_days[6],
            "ui.discreetSeconds": self.discreet_secs,
            "ui.maskZero": self.mask_zero,
            "expiry.archiveSilent": self.archive_silent,
            "expiry.unlockNotice": self.unlock_notice,
            "expiry.notifyNames": self.notify_names,
            "expiry.notifyLocked": self.notify_locked,
            "security.oldDays": self.pw_old_days,
            "update.onQuit": self.update_beim_beenden,
            "update.declinedBuild": self.update_abgelehnt,
        });
        let o = j.as_object_mut().unwrap();
        if let Some(e) = self.global_embossed { o.insert("design.globalTextStyle".into(), json!(if e { "embossed" } else { "printed" })); }
        if let Some(l) = &self.locale { o.insert("ui.locale".into(), json!(l)); }
        if let Some(d) = &self.second_backup { o.insert("backup.secondaryDir".into(), json!(d)); }
        if !self.install_id.is_empty() { o.insert("sync.installId".into(), json!(self.install_id)); }
        if let Some(d) = &self.device_name { o.insert("sync.deviceName".into(), json!(d)); }
        if let Some(w) = self.window { o.insert("ui.window".into(), json!(w)); }
        if let Some(l) = &self.land { o.insert("bank.land".into(), json!(l)); }
        if let Some(d) = &self.update_ordner { o.insert("update.dir".into(), json!(d)); }
        if !self.due.is_empty() {
            o.insert("expiry.due".into(), json!(self.due.iter().map(|(k, v)| (k.clone(), Value::from(v.iter().map(|d| {
                let mut e = json!({ "ab": d.ab, "abo": d.abo });
                if let Some(n) = &d.name { e["name"] = json!(n); }
                e
            }).collect::<Vec<_>>()))).collect::<serde_json::Map<String, Value>>()));
        }
        let f = file();
        // Erst daneben schreiben: Ein Absturz mittendrin darf die Einstellungen nicht leeren.
        let neu = f.with_extension("json.neu");
        let r = std::fs::create_dir_all(f.parent().unwrap()).and_then(|_| std::fs::write(&neu, serde_json::to_string_pretty(&j).unwrap())).and_then(|_| std::fs::rename(&neu, &f));
        if let Err(e) = r { *FEHLER.lock().unwrap() = Some(e.to_string()); }
    }

    /// Warum sich die Einstellungen zuletzt nicht speichern ließen (einmal abholen).
    pub fn fehler() -> Option<String> { FEHLER.lock().unwrap().take() }

    /// Nächste Passwortfrage für einen Tresor. `bestanden`: eine Stufe weiter, sonst wieder von vorn.
    pub fn reminder_set(&mut self, tresor: &str, bestanden: bool, jetzt: i64) {
        let k = tresor.to_lowercase();
        let stufe = match self.reminder.get(&k) { Some((_, s)) if bestanden => (s + 1).min(REMINDER_DAYS.len() - 1), _ => 0 };
        self.reminder.insert(k, (jetzt + REMINDER_DAYS[stufe] * 86_400_000, stufe));
        self.save();
    }
    pub fn reminder_next(&self, tresor: &str) -> Option<i64> { self.reminder.get(&tresor.to_lowercase()).map(|(n, _)| *n) }

    pub fn add_recent(&mut self, path: &str) {
        self.recent.retain(|p| !p.eq_ignore_ascii_case(path));
        self.recent.insert(0, path.into());
        self.recent.truncate(10);
        self.save();
    }

    /// Sprachindex (Reihenfolge `i18n::LANGS`, danach nachgeladene); Systemsprache, wenn nicht gesetzt; unbekannt → Englisch.
    pub fn lang_index(&self) -> usize {
        let code = self.locale.clone().unwrap_or_else(system_lang);
        crate::i18n::index(&code).unwrap_or(crate::i18n::ERSATZ)
    }
}

pub fn system_lang() -> String {
    for k in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(k) { if !v.is_empty() { return v.to_lowercase(); } }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if n > 1 { return String::from_utf16_lossy(&buf[..(n - 1) as usize]).to_lowercase(); }
    }
    "en".into()
}

// ---- Passwortgenerator --------------------------------------------------------------

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!#$%&()*+,-./:;<=>?@[]^_{|}~";
const AMBIGUOUS: &str = "Il1O0o|";

fn rand_below(n: usize) -> usize {
    // Zufall aus dem Betriebssystem, ohne Verzerrung (Verwerfungsmethode).
    let n = n as u64;
    let limit = u64::MAX - (u64::MAX % n);
    loop {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).expect("Zufallsquelle");
        let v = u64::from_le_bytes(b);
        if v < limit { return (v % n) as usize; }
    }
}

pub fn generate(length: usize, lower: bool, upper: bool, digits: bool, symbols: bool, avoid_ambiguous: bool) -> Option<String> {
    let filt = |s: &str| -> Vec<char> { s.chars().filter(|c| !avoid_ambiguous || !AMBIGUOUS.contains(*c)).collect() };
    let classes: Vec<Vec<char>> = [(lower, LOWER), (upper, UPPER), (digits, DIGITS), (symbols, SYMBOLS)].iter()
        .filter(|(on, _)| *on).map(|(_, s)| filt(s)).filter(|c| !c.is_empty()).collect();
    if classes.is_empty() || length < classes.len() { return None; }
    let all: Vec<char> = classes.concat();
    let mut chars: Vec<char> = classes.iter().map(|c| c[rand_below(c.len())]).collect();
    while chars.len() < length { chars.push(all[rand_below(all.len())]); }
    for i in (1..chars.len()).rev() { let j = rand_below(i + 1); chars.swap(i, j); }
    Some(chars.into_iter().collect())
}

const COMMON: [&str; 19] = ["password", "passwort", "contraseña", "123456", "12345678", "123456789", "1234567890", "qwerty", "qwertz", "abc123",
    "letmein", "iloveyou", "admin", "welcome", "hallo123", "passwort1", "password1", "111111", "000000"];

pub fn entropy_bits(pw: &str) -> f64 {
    if pw.is_empty() || COMMON.contains(&pw.to_lowercase().as_str()) { return 0.0; }
    let mut pool = 0.0;
    if pw.chars().any(|c| c.is_ascii_lowercase()) { pool += 26.0; }
    if pw.chars().any(|c| c.is_ascii_uppercase()) { pool += 26.0; }
    if pw.chars().any(|c| c.is_ascii_digit()) { pool += 10.0; }
    if pw.chars().any(|c| !c.is_ascii_alphanumeric()) { pool += 33.0; }
    let r: Vec<i64> = pw.chars().map(|c| c as i64).collect();
    let mut eff = 1.0;
    for i in 1..r.len() { eff += if (r[i] - r[i - 1]).abs() <= 1 { 0.5 } else { 1.0 }; }
    let distinct = r.iter().collect::<std::collections::HashSet<_>>().len().max(2) as f64;
    let bits = eff * (pool as f64).log2();
    let cap = r.len() as f64 * (distinct * 2.0).log2();
    bits.min(cap)
}

/// 0 sehr schwach … 4 sehr stark
pub fn strength(pw: &str) -> usize {
    let b = entropy_bits(pw);
    if b < 28.0 { 0 } else if b < 40.0 { 1 } else if b < 60.0 { 2 } else if b < 80.0 { 3 } else { 4 }
}

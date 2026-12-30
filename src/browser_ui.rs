//! Browser-Anschluss in der App: lauscht nur auf 127.0.0.1, beantwortet die Anfragen der Erweiterung
//! „KeePassXC-Browser“ aus den geöffneten Tresoren und meldet Sperren und Entsperren.
//! Verknüpfen und Überschreiben einer Anmeldung fragt Cardfold vorher nach.

use crate::browser::{self, Backend, GroupNode, Login, SetLogin, Session};
use crate::{ss, with_app, App, ConfirmAct};
use sha2::Digest;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

struct Server {
    token: String,
    port: u16,
    stop: AtomicBool,
    conns: Mutex<Vec<Arc<Mutex<TcpStream>>>>,
}

static SERVER: Mutex<Option<Arc<Server>>> = Mutex::new(None);

pub fn config_dir() -> PathBuf { crate::settings::config_dir() }
fn port_file() -> PathBuf { config_dir().join("browser.json") }

/// Antwort von Cardfold abwarten; der Auftrag läuft im Ereignisfaden. None = Cardfold beendet bzw. abgebrochen.
fn call<T: Send + 'static>(f: impl FnOnce(&mut App, mpsc::Sender<T>) + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    slint::invoke_from_event_loop(move || with_app(move |a| f(a, tx))).ok()?;
    rx.recv().ok()
}

struct UiBackend;

impl Backend for UiBackend {
    fn db_hash(&mut self, unlock: bool) -> Option<String> { call(move |a, tx| { let _ = tx.send(a.br_hash(unlock)); }).flatten() }
    fn associate(&mut self, browser: &str, id_key: &str) -> Result<String, u8> {
        let (b, k) = (browser.to_string(), id_key.to_string());
        call(move |a, tx| a.br_associate(b, k, tx)).unwrap_or(Err(browser::E_CANCELLED))
    }
    fn test_associate(&mut self, id: &str, key: &str) -> bool {
        let keys = vec![(id.to_string(), key.to_string())];
        call(move |a, tx| { let _ = tx.send(!a.br_vaults(&keys).is_empty()); }).unwrap_or(false)
    }
    fn logins(&mut self, keys: &[(String, String)], url: &str, _submit: &str) -> Result<Vec<Login>, u8> {
        let (keys, url) = (keys.to_vec(), url.to_string());
        call(move |a, tx| { let _ = tx.send(a.br_logins(&keys, &url)); }).unwrap_or(Err(browser::E_NOT_OPENED))
    }
    fn set_login(&mut self, keys: &[(String, String)], l: SetLogin) -> Result<(), u8> {
        let keys = keys.to_vec();
        call(move |a, tx| a.br_set_login(&keys, l, tx)).unwrap_or(Err(browser::E_CANCELLED))
    }
    fn generate_password(&mut self) -> Option<String> {
        call(|a, tx| {
            let w = a.w();
            let _ = tx.send(crate::settings::generate(w.get_gen_length().max(16.0) as usize, w.get_gen_lower(), w.get_gen_upper(), w.get_gen_digits(), w.get_gen_symbols(), w.get_gen_ambiguous()));
        }).flatten()
    }
    fn lock(&mut self) { call(|a, tx| { a.lock(); let _ = tx.send(()); }); }
    fn groups(&mut self, keys: &[(String, String)]) -> Result<GroupNode, u8> {
        let keys = keys.to_vec();
        call(move |a, tx| { let _ = tx.send(a.br_groups(&keys)); }).unwrap_or(Err(browser::E_NOT_OPENED))
    }
    fn create_group(&mut self, keys: &[(String, String)], path: &str) -> Result<(String, String), u8> {
        let (keys, path) = (keys.to_vec(), path.to_string());
        call(move |a, tx| { let _ = tx.send(a.br_create_group(&keys, &path)); }).unwrap_or(Err(browser::E_CREATE_GROUP))
    }
    fn totp(&mut self, uuid_hex: &str) -> Option<String> {
        let uuid = browser::hex_to_b64(uuid_hex)?;
        call(move |a, tx| { let _ = tx.send(a.br_totp(&uuid)); }).flatten()
    }
}

/// Lauscher starten (falls nicht schon aktiv) und Port samt Zugangsschlüssel für `cardfold-browser.exe` ablegen.
pub fn start() -> Result<(), String> {
    let mut g = SERVER.lock().unwrap();
    if g.is_some() { return Ok(()); }
    let l = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let mut t = [0u8; 32];
    getrandom::fill(&mut t).map_err(|e| e.to_string())?;
    let srv = Arc::new(Server { token: browser::hex(&t), port, stop: AtomicBool::new(false), conns: Mutex::new(vec![]) });
    let _ = std::fs::create_dir_all(config_dir());
    let info = serde_json::json!({"port": port, "token": srv.token, "pid": std::process::id()});
    std::fs::write(port_file(), info.to_string()).map_err(|e| e.to_string())?;
    let s2 = srv.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            if s2.stop.load(Ordering::SeqCst) { break; }
            if let Ok(c) = c { let s3 = s2.clone(); std::thread::spawn(move || connection(c, s3)); }
        }
    });
    *g = Some(srv);
    Ok(())
}

/// Lauscher beenden, Verbindungen trennen, Portdatei löschen.
pub fn stop() {
    let Some(srv) = SERVER.lock().unwrap().take() else { return };
    srv.stop.store(true, Ordering::SeqCst);
    for c in srv.conns.lock().unwrap().drain(..) { let _ = c.lock().unwrap().shutdown(std::net::Shutdown::Both); }
    let _ = TcpStream::connect(("127.0.0.1", srv.port));
    // Nur die eigene Portdatei löschen (ein zweites Cardfold könnte inzwischen eine eigene geschrieben haben).
    if std::fs::read_to_string(port_file()).is_ok_and(|t| t.contains(&srv.token)) { let _ = std::fs::remove_file(port_file()); }
}

pub fn running() -> bool { SERVER.lock().unwrap().is_some() }

/// „database-locked“ bzw. „database-unlocked“ an alle verbundenen Browser.
pub fn broadcast(locked: bool) {
    let Some(srv) = SERVER.lock().unwrap().clone() else { return };
    let msg = if locked { br#"{"action":"database-locked"}"#.as_slice() } else { br#"{"action":"database-unlocked"}"#.as_slice() };
    for c in srv.conns.lock().unwrap().iter() { let _ = browser::write_frame(&mut *c.lock().unwrap(), msg); }
}

fn connection(c: TcpStream, srv: Arc<Server>) {
    let _ = c.set_nodelay(true);
    let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut r = match c.try_clone() { Ok(r) => r, Err(_) => return };
    let Ok(Some(hello)) = browser::read_frame(&mut r) else { return };
    let Ok(h) = serde_json::from_slice::<serde_json::Value>(&hello) else { return };
    use crate::browser_schluessel::{gleich, nachweis};
    let frage = h["frage"].as_str().unwrap_or("");
    if frage.is_empty() || !gleich(h["nachweis"].as_str().unwrap_or(""), &nachweis(&srv.token, frage, "vermittler")) { return; }
    let _ = c.set_read_timeout(None);
    let antwort = serde_json::json!({"nachweis": nachweis(&srv.token, frage, "cardfold")});
    if browser::write_frame(&mut &c, antwort.to_string().as_bytes()).is_err() { return; }
    let w = Arc::new(Mutex::new(c));
    srv.conns.lock().unwrap().push(w.clone());
    let mut ses = Session::new(h["browser"].as_str().unwrap_or("Browser"));
    let mut be = UiBackend;
    while let Ok(Some(f)) = browser::read_frame(&mut r) {
        let Ok(req) = serde_json::from_slice::<serde_json::Value>(&f) else { continue };
        if let Some(k) = browser::Schluessel::aus_uebergabe(&req) { ses.uebernehmen(k); continue; }
        if let Some(out) = ses.handle(&mut be, &req) {
            if browser::write_frame(&mut *w.lock().unwrap(), out.to_string().as_bytes()).is_err() { break; }
        }
    }
    srv.conns.lock().unwrap().retain(|x| !Arc::ptr_eq(x, &w));
}

// ---- Anmeldung beim Browser (Windows-Registry) ----------------------------------------------------

#[cfg(windows)]
mod reg {
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;
    const NO_WINDOW: u32 = 0x0800_0000;
    /// (Registry-Schlüssel, Beschreibungsdatei). Brave, Vivaldi und Opera lesen den Chrome-Schlüssel.
    pub const KEYS: [(&str, &str); 4] = [
        ("HKCU\\Software\\Mozilla\\NativeMessagingHosts\\org.keepassxc.keepassxc_browser", "firefox"),
        ("HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts\\org.keepassxc.keepassxc_browser", "chrome"),
        ("HKCU\\Software\\Chromium\\NativeMessagingHosts\\org.keepassxc.keepassxc_browser", "chrome"),
        ("HKCU\\Software\\Microsoft\\Edge\\NativeMessagingHosts\\org.keepassxc.keepassxc_browser", "chrome"),
    ];
    fn reg(args: &[&str]) -> bool {
        Command::new("reg").args(args).creation_flags(NO_WINDOW).output().map(|o| o.status.success()).unwrap_or(false)
    }
    pub fn exists(key: &str) -> bool { reg(&["query", key]) }
    /// Weder Werte noch Unterschlüssel.
    pub fn is_empty(key: &str) -> bool {
        Command::new("reg").args(["query", key]).creation_flags(NO_WINDOW).output()
            .is_ok_and(|o| o.status.success() && o.stdout.iter().all(u8::is_ascii_whitespace))
    }
    pub fn export(key: &str, file: &Path) -> bool { reg(&["export", key, &file.display().to_string(), "/y"]) }
    pub fn import(file: &Path) -> bool { reg(&["import", &file.display().to_string()]) }
    pub fn set_default(key: &str, value: &str) -> bool { reg(&["add", key, "/ve", "/t", "REG_SZ", "/d", value, "/f"]) }
    pub fn delete(key: &str) -> bool { reg(&["delete", key, "/f"]) }
    /// Standardwert direkt aus der Registry: die Ausgabe von `reg query` verfälscht Umlaute in Pfaden.
    pub fn query_default(key: &str) -> Option<String> {
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
        let sub: Vec<u16> = key.strip_prefix("HKCU\\")?.encode_utf16().chain([0]).collect();
        let mut buf = [0u16; 1024];
        let mut len = std::mem::size_of_val(&buf) as u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), std::ptr::null(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
        (r == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    }
}

fn backup_dir() -> PathBuf { config_dir().join("browser-vorher") }

/// Übergeordnete Schlüssel unterhalb von `HKCU\Software`, der nächste zuerst.
#[cfg(windows)]
fn parents(key: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(key), |k| k.rsplit_once('\\').map(|(p, _)| p)).skip(1).take_while(|k| k.matches('\\').count() >= 2)
}

/// Cardfold als Native-Messaging-Programm eintragen; vorherige Einträge (z. B. von KeePassXC) werden gesichert.
#[cfg(windows)]
pub fn register() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let host = exe.with_file_name("cardfold-browser.exe");
    if !host.is_file() { return Err(crate::i18n::tf("errFileMissing", &[("path", &host.display().to_string())])); }
    let dir = config_dir();
    std::fs::create_dir_all(backup_dir()).map_err(|e| e.to_string())?;
    let base = serde_json::json!({"name": browser::HOST_NAME, "description": "Cardfold (kompatibel mit KeePassXC-Browser)", "path": host.display().to_string(), "type": "stdio"});
    for kind in ["firefox", "chrome"] {
        let mut m = base.clone();
        if kind == "firefox" { m["allowed_extensions"] = serde_json::json!(["keepassxc-browser@keepassxc.org"]); } else {
            m["allowed_origins"] = serde_json::json!(["chrome-extension://pdffhmdngciaglkoonimfcmckehcpafo/", "chrome-extension://oboonakemofpalcgghocfoadofidjkkk/"]);
        }
        std::fs::write(dir.join(format!("cardfold-browser-{kind}.json")), serde_json::to_string_pretty(&m).unwrap()).map_err(|e| e.to_string())?;
    }
    for (i, (key, kind)) in reg::KEYS.iter().enumerate() {
        let manifest = dir.join(format!("cardfold-browser-{kind}.json")).display().to_string();
        let bak = backup_dir().join(format!("{i}.reg"));
        let absent = backup_dir().join(format!("{i}.fehlte"));
        // Nur sichern, solange noch keine eigene Sicherung da ist (zweimal Einschalten überschreibt sie nicht).
        if !bak.exists() && !absent.exists() {
            if reg::exists(key) {
                if reg::query_default(key).as_deref() != Some(&manifest) && !reg::export(key, &bak) { return Err(crate::i18n::tf("errRegBackup", &[("key", key)])); }
            } else {
                // Merken, welche Elternschlüssel erst durch uns entstehen (z. B. ohne installiertes Chromium).
                let new: Vec<&str> = parents(key).filter(|k| !reg::exists(k)).collect();
                std::fs::write(&absent, new.join("\n")).map_err(|e| e.to_string())?;
            }
        }
        if !reg::set_default(key, &manifest) { return Err(crate::i18n::tf("errRegWrite", &[("key", key)])); }
    }
    Ok(())
}

/// Eigene Einträge entfernen und die gesicherten wiederherstellen.
#[cfg(windows)]
pub fn unregister() -> Result<(), String> {
    for (i, (key, kind)) in reg::KEYS.iter().enumerate() {
        let bak = backup_dir().join(format!("{i}.reg"));
        let absent = backup_dir().join(format!("{i}.fehlte"));
        let manifest = config_dir().join(format!("cardfold-browser-{kind}.json")).display().to_string();
        let current = reg::query_default(key);
        let ours = current.as_deref() == Some(manifest.as_str());
        // Inzwischen von jemand anderem eingetragen (anderes Cardfold, KeePassXC): stehen lassen.
        if current.is_some() && !ours {
            let _ = std::fs::remove_file(&bak);
            let _ = std::fs::remove_file(&absent);
        } else if bak.exists() {
            let _ = reg::delete(key);
            if !reg::import(&bak) { return Err(crate::i18n::tf("errRegRestore", &[("key", key)])); }
            let _ = std::fs::remove_file(&bak);
        } else {
            if ours { let _ = reg::delete(key); }
            let new = std::fs::read_to_string(&absent).unwrap_or_default();
            for parent in parents(key).filter(|p| new.lines().any(|l| l == *p)) {
                if reg::is_empty(parent) { let _ = reg::delete(parent); }
            }
            let _ = std::fs::remove_file(&absent);
        }
    }
    let _ = std::fs::remove_dir(backup_dir());
    for kind in ["firefox", "chrome"] { let _ = std::fs::remove_file(config_dir().join(format!("cardfold-browser-{kind}.json"))); }
    Ok(())
}

#[cfg(not(windows))]
pub fn register() -> Result<(), String> { Err(crate::i18n::t("errLinuxLater")) }
#[cfg(not(windows))]
pub fn unregister() -> Result<(), String> { Ok(()) }

/// Rückfrage im Bestätigungsdialog, Antwort geht an den wartenden Browser.
pub enum BrAsk {
    Associate { vi: usize, id: String, key: String, tx: mpsc::Sender<Result<String, u8>> },
    Update { vi: usize, uuid: String, login: String, password: String, tx: mpsc::Sender<Result<(), u8>> },
}

impl App {
    fn br_raise(&self) {
        #[cfg(windows)]
        crate::autotype_win::raise_own();
        let _ = slint::ComponentHandle::show(&self.w());
    }

    /// Kennung des ersten geöffneten Tresors (wie KeePassXC: SHA-256 über die Wurzel-UUID in Hex).
    pub(crate) fn br_hash(&mut self, unlock: bool) -> Option<String> {
        let Some(o) = self.vaults.first() else {
            if unlock { self.br_raise(); }
            return None;
        };
        Some(browser::hex(&sha2::Sha256::digest(o.v.root_hex().as_bytes())))
    }

    /// Zwei-Faktor-Code eines Eintrags (Kennung Base64) aus den geöffneten Tresoren.
    pub(crate) fn br_totp(&self, uuid: &str) -> Option<String> {
        self.vaults.iter().find_map(|o| o.entry(uuid)).and_then(|e| crate::totp::from_values(&e.values)).map(|t| t.code())
    }

    /// Tresore, mit denen einer der Schlüssel verknüpft ist.
    pub(crate) fn br_vaults(&self, keys: &[(String, String)]) -> Vec<usize> {
        (0..self.vaults.len()).filter(|&vi| keys.iter().any(|(id, key)| {
            self.vaults[vi].v.meta_text(&format!("{}{id}", browser::ASSOC_PREFIX)).is_some_and(|k| !k.is_empty() && k == *key)
        })).collect()
    }

    pub(crate) fn br_associate(&mut self, browser_name: String, key: String, tx: mpsc::Sender<Result<String, u8>>) {
        if self.vaults.is_empty() { let _ = tx.send(Err(browser::E_NOT_OPENED)); return; }
        let vi = 0;
        let base = format!("Cardfold {browser_name} ({})", self.st.device_name());
        let mut id = base.clone();
        let mut n = 2;
        while self.vaults[vi].v.meta_text(&format!("{}{id}", browser::ASSOC_PREFIX)).is_some() { id = format!("{base} {n}"); n += 1; }
        let vault = self.vaults[vi].v.name();
        let text = self.tf("browserAssocText", &[("browser", &browser_name), ("vault", &vault), ("name", &id)]);
        self.br_raise();
        self.ask(self.t("browserAssocTitle"), text, self.t("browserAssocOk"), false, ConfirmAct::Browser(BrAsk::Associate { vi, id, key, tx }));
    }

    /// Antwort aus dem Bestätigungsdialog.
    pub(crate) fn br_confirmed(&mut self, a: BrAsk) {
        match a {
            BrAsk::Associate { vi, id, key, tx } => {
                if vi >= self.vaults.len() { let _ = tx.send(Err(browser::E_NOT_OPENED)); return; }
                let v = &mut self.vaults[vi].v;
                v.set_meta_text(&format!("{}{id}", browser::ASSOC_PREFIX), Some(key));
                v.set_meta_text(&format!("{}{id}", browser::CREATED_PREFIX), Some(chrono::Local::now().format("%d.%m.%Y").to_string()));
                let r = v.save();
                let ok = r.is_ok();
                self.after_change(vi, r);
                let _ = tx.send(if ok { Ok(id.clone()) } else { Err(browser::E_ASSOCIATION) });
                if ok { self.snack(self.tf("browserAssocDone", &[("name", &id)]), None); }
            }
            BrAsk::Update { vi, uuid, login, password, tx } => {
                let Some(e) = self.vaults.get(vi).and_then(|o| o.live.iter().find(|e| e.uuid == uuid).cloned()) else { let _ = tx.send(Err(browser::E_NO_UUID)); return };
                // Steht im Feld nur ein KeePass-Feldverweis, ändert sich wie bei KeePassXC das Original; der Verweis bleibt.
                let alle = &self.vaults[vi].live;
                let mut geaendert = vec![e.clone()];
                if !login.is_empty() && crate::verweise::feld(alle, &e, "UserName") != login { crate::verweise::setzen(alle, &e, "UserName", &login, &mut geaendert); }
                crate::verweise::setzen(alle, &e, "Password", &password, &mut geaendert);
                let r = geaendert.iter().try_for_each(|x| self.vaults[vi].v.upsert(x));
                let ok = r.is_ok();
                self.after_change(vi, r);
                let _ = tx.send(if ok { Ok(()) } else { Err(browser::E_CANCELLED) });
                if ok { self.snack(self.tf("browserSaved", &[("title", &e.title)]), None); }
            }
        }
    }

    pub(crate) fn br_logins(&mut self, keys: &[(String, String)], url: &str) -> Result<Vec<Login>, u8> {
        if self.vaults.is_empty() { return Err(browser::E_NOT_OPENED); }
        let vis = self.br_vaults(keys);
        if vis.is_empty() { return Err(browser::E_ASSOCIATION); }
        let host = crate::import::host_of(url);
        let mut hits: Vec<(u8, Login)> = vec![];
        for vi in vis {
            let folders: std::collections::HashMap<String, String> = self.vaults[vi].v.folders().into_iter().map(|f| (f.uuid, f.name)).collect();
            let alle = &self.vaults[vi].live;
            for e in alle.iter().filter(|e| e.get("Password").is_some()) {
                // KeePass-Feldverweise ({REF:…}) und Platzhalter: der Browser bekommt die aufgelösten Werte.
                let f = |k: &str| crate::verweise::feld(alle, e, k);
                let score = browser::url_score(&f("URL"), &host);
                if score == 0 { continue; }
                hits.push((score, Login { uuid: browser::b64_to_hex(&e.uuid), name: f("Title"), login: f("UserName"),
                                          password: f("Password"), group: folders.get(&e.folder).cloned().unwrap_or_default(),
                                          totp: crate::totp::from_values(&e.values).map(|t| t.code()).unwrap_or_default() }));
            }
        }
        // Genaue Treffer zuerst; gibt es welche, keine bloß „gleiche Domain“.
        let best = hits.iter().map(|h| h.0).max().unwrap_or(0);
        let mut out: Vec<Login> = hits.into_iter().filter(|h| h.0 == best).map(|h| h.1).collect();
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(out)
    }

    pub(crate) fn br_set_login(&mut self, keys: &[(String, String)], l: SetLogin, tx: mpsc::Sender<Result<(), u8>>) {
        if self.vaults.is_empty() { let _ = tx.send(Err(browser::E_NOT_OPENED)); return; }
        let Some(&vi) = self.br_vaults(keys).first() else { let _ = tx.send(Err(browser::E_ASSOCIATION)); return };
        if !l.uuid.is_empty() {
            let Some(uuid) = browser::hex_to_b64(&l.uuid).filter(|u| self.vaults[vi].live.iter().any(|e| e.uuid == *u)) else { let _ = tx.send(Err(browser::E_NO_UUID)); return };
            let e = self.vaults[vi].live.iter().find(|e| e.uuid == uuid).unwrap();
            let user = if l.login.is_empty() { crate::verweise::feld(&self.vaults[vi].live, e, "UserName") } else { l.login.clone() };
            let text = self.tf("browserUpdateText", &[("title", &e.title), ("user", &user)]);
            self.br_raise();
            self.ask(self.t("browserUpdateTitle"), text, self.t("browserUpdateOk"), false, ConfirmAct::Browser(BrAsk::Update { vi, uuid, login: l.login, password: l.password, tx }));
            return;
        }
        // Neue Anmeldung: in der Erweiterung schon bestätigt, also ohne zweite Rückfrage anlegen.
        let mut e = self.vaults[vi].v.new_entry("login");
        let host = crate::import::host_of(&l.url);
        e.title = if host.is_empty() { l.url.clone() } else { host };
        e.set("URL", &l.url);
        e.set("UserName", &l.login);
        e.set("Password", &l.password);
        if let Some(f) = browser::hex_to_b64(&l.group_uuid).filter(|f| self.vaults[vi].v.folders().iter().any(|x| x.uuid == *f)) { e.folder = f; }
        let r = self.vaults[vi].v.upsert(&e);
        let ok = r.is_ok();
        self.after_change(vi, r);
        let _ = tx.send(if ok { Ok(()) } else { Err(browser::E_CANCELLED) });
        if ok { self.snack(self.tf("browserSaved", &[("title", &e.title)]), None); }
    }

    fn br_target(&self, keys: &[(String, String)]) -> Option<usize> {
        if self.vaults.is_empty() { return None; }
        Some(self.br_vaults(keys).first().copied().unwrap_or(0))
    }

    pub(crate) fn br_groups(&mut self, keys: &[(String, String)]) -> Result<GroupNode, u8> {
        let vi = self.br_target(keys).ok_or(browser::E_NOT_OPENED)?;
        let folders = self.vaults[vi].v.folders();
        fn kids(all: &[crate::vault::Folder], parent: &str) -> Vec<GroupNode> {
            all.iter().filter(|f| f.parent == parent).map(|f| GroupNode { name: f.name.clone(), uuid: browser::b64_to_hex(&f.uuid), children: kids(all, &f.uuid) }).collect()
        }
        Ok(GroupNode { name: self.vaults[vi].v.name(), uuid: self.vaults[vi].v.root_hex(), children: kids(&folders, "") })
    }

    pub(crate) fn br_create_group(&mut self, keys: &[(String, String)], path: &str) -> Result<(String, String), u8> {
        let vi = self.br_target(keys).ok_or(browser::E_NOT_OPENED)?;
        let mut parent = String::new();
        let mut last = String::new();
        for name in path.split('/').map(str::trim).filter(|n| !n.is_empty()) {
            let found = self.vaults[vi].v.folders().into_iter().find(|f| f.parent == parent && f.name.eq_ignore_ascii_case(name)).map(|f| f.uuid);
            parent = match found { Some(u) => u, None => self.vaults[vi].v.create_folder(name, &parent, "", None).map_err(|_| browser::E_CREATE_GROUP)? };
            last = name.to_string();
        }
        if last.is_empty() { return Err(browser::E_CREATE_GROUP); }
        self.after_change(vi, Ok(()));
        Ok((last, browser::b64_to_hex(&parent)))
    }

    /// Schalter in den Einstellungen.
    pub(crate) fn br_toggle(&mut self, on: bool) {
        let r = if on { register().and_then(|_| start()) } else { stop(); unregister() };
        match r {
            Ok(()) => {
                self.st.browser = on;
                self.st.save();
                self.snack(self.t(if on { "browserOn" } else { "browserOff" }), None);
            }
            Err(e) => {
                if on { stop(); let _ = unregister(); }
                self.snack(self.tf("browserFailed", &[("error", &e)]), None);
            }
        }
        self.w().set_st_browser(self.st.browser);
        self.w().set_browser_status(ss(self.br_status()));
    }

    pub(crate) fn br_status(&self) -> String {
        if !self.st.browser { return self.t("browserHint"); }
        if running() { self.t("browserActive") } else { self.t("browserInactive") }
    }

    /// Beim Programmstart: Anschluss wieder aufnehmen, falls eingeschaltet.
    pub(crate) fn br_startup(&mut self) {
        if self.st.browser {
            // Eintrag nachziehen, falls Cardfold inzwischen woanders liegt.
            #[cfg(windows)]
            {
                let host = std::env::current_exe().ok().map(|e| e.with_file_name("cardfold-browser.exe"));
                let want = config_dir().join("cardfold-browser-firefox.json");
                let manifest_ok = std::fs::read_to_string(&want).ok().zip(host).is_some_and(|(t, h)| t.contains(&serde_json::to_string(&h.display().to_string()).unwrap_or_default()));
                if !manifest_ok { let _ = register(); }
            }
            if let Err(e) = start() { self.snack(self.tf("browserFailed", &[("error", &e)]), None); }
        }
        self.w().set_st_browser(self.st.browser);
        self.w().set_browser_status(ss(self.br_status()));
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn elternschluessel_bis_unter_software() {
        let p: Vec<&str> = super::parents(r"HKCU\Software\Chromium\NativeMessagingHosts\org.keepassxc.keepassxc_browser").collect();
        assert_eq!(p, [r"HKCU\Software\Chromium\NativeMessagingHosts", r"HKCU\Software\Chromium"]);
    }
}

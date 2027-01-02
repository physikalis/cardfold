//! Abgleich in der Oberfläche: Netzdienst starten, Stände weiterreichen, Kopplung, Geräteliste.

use crate::sync::{self, Engine, Event, Group, Identity, Member};
use crate::*;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

#[derive(Clone)]
pub struct Adopt { pub group: Group, pub members: Vec<Member>, pub me: Identity, pub bytes: Vec<u8>, pub pw: String }

#[derive(Default)]
pub struct SyncState {
    pub engine: Option<Engine>,
    /// zuletzt weitergereichter Speicherstand je Tresordatei
    pub pushed: HashMap<PathBuf, u64>,
    /// Statuszeile je Abgleichsgruppe
    pub status: HashMap<String, String>,
    /// Letzter Fehler eines von selbst gestarteten oder ankommenden Abgleichs (mit Uhrzeit), bis wieder einer gelingt
    pub fehler: Option<String>,
    /// letzter Abgleich je Gerät
    pub last: HashMap<String, chrono::DateTime<chrono::Local>>,
    /// Kopplung als neues Gerät: Some(None) = neuer Tresor (Startseite), Some(Some(p)) = in geöffneten Tresor
    pub join_target: Option<Option<PathBuf>>,
    pub host: Option<PathBuf>,
    pub found: Vec<(String, SocketAddr)>,
    pub adopt: Option<Adopt>,
    /// Eigenes WLAN nach getaner Arbeit schließen
    pub netz_ende: Option<Instant>,
    /// Laufende Chip-Anfrage an ein Handy (chip_handy_ui.rs)
    pub chip: Option<crate::chip_handy_ui::ChipLauf>,
}

fn hhmm() -> String { chrono::Local::now().format("%H:%M").to_string() }

pub(crate) fn qr_image(data: &str) -> Image {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M) else { return Image::default() };
    let (w, q) = (code.width(), 2usize);
    let n = w + 2 * q;
    let colors = code.to_colors();
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(n as u32, n as u32);
    let px = buf.make_mut_slice();
    for y in 0..n {
        for x in 0..n {
            let dark = x >= q && y >= q && x < q + w && y < q + w && colors[(y - q) * w + (x - q)] == qrcode::Color::Dark;
            let v = if dark { 0 } else { 255 };
            px[y * n + x] = Rgba8Pixel { r: v, g: v, b: v, a: 255 };
        }
    }
    Image::from_rgba8(buf)
}

impl App {
    pub(crate) fn sync_engine(&mut self) -> Option<Engine> {
        if self.sync.engine.is_none() {
            crate::wege::einrichten();
            let cb = |e: Event| { let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.sync_event(e))); };
            match Engine::start(IpAddr::V4(Ipv4Addr::UNSPECIFIED), sync::TCP_PORT, sync::UDP_PORT, cb) {
                Ok(e) => { eprintln!("Abgleich: TCP {}", e.port()); e.set_merker(crate::settings::config_dir().join("abgleich-adressen.json")); self.sync.engine = Some(e); }
                Err(e) => { self.snack(self.tf("syncFailed", &[("error", &e.to_string())]), None); return None; }
            }
        }
        self.sync.engine.clone()
    }

    fn vault_by_sync(&self, sync_id: &str) -> Option<usize> {
        self.vaults.iter().position(|o| o.v.sync_group().is_some_and(|g| g.sync_id == sync_id))
    }

    fn sync_vi(&self) -> Option<usize> { if let Target::Sync(p) = &self.target { self.vault_index(p) } else { None } }

    /// Neu geöffneter Tresor: Netzdienst starten, wenn der Tresor schon gekoppelt ist.
    pub fn sync_vault_opened(&mut self, vi: usize) {
        let iid = self.st.install_id();
        let v = &self.vaults[vi].v;
        if v.sync_identity(&iid).is_some() && v.sync_members().len() > 1 && self.sync_engine().is_some() { self.sync_push(true); }
    }

    pub fn sync_vault_closed(&mut self, vi: usize) {
        if let (Some(e), Some(g)) = (&self.sync.engine, self.vaults.get(vi).and_then(|o| o.v.sync_group())) { e.remove_vault(&g.sync_id); }
        if let Some(o) = self.vaults.get(vi) { self.sync.pushed.remove(&o.v.path); }
    }

    pub fn sync_lock(&mut self) {
        self.chip_handy_abbrechen();
        if let Some(e) = &self.sync.engine { e.clear(); e.set_suche(false); }
        self.sync.pushed.clear();
        self.sync.join_target = None;
        self.sync.host = None;
        self.sync.adopt = None;
        let w = self.w();
        w.set_pair_mode(ss(""));
        w.set_nv_adopt(ss(""));
    }

    /// Geänderte Stände an den Netzdienst geben (nach jedem Speichern).
    pub(crate) fn sync_push(&mut self, kick: bool) {
        let Some(e) = self.sync.engine.clone() else { return };
        let iid = self.st.install_id();
        for o in &self.vaults {
            if self.sync.pushed.get(&o.v.path) == Some(&o.v.generation) { continue; }
            self.sync.pushed.insert(o.v.path.clone(), o.v.generation);
            if let Some(s) = o.v.sync_snapshot(&iid) {
                let sid = s.group.sync_id.clone();
                e.set_vault(s);
                if kick { e.sync_now(&sid); }
            }
        }
    }

    pub fn sync_tick(&mut self) {
        if self.sync.engine.is_none() { return; }
        self.sync_push(false);
        let w = self.w();
        let koppelt = w.get_pair_mode() != "";
        // Das eigene WLAN bleibt nur so lange offen, wie es gebraucht wird.
        let fertig = self.vaults.is_empty() && self.sync.adopt.is_none() || self.sync.netz_ende.is_some_and(|t| Instant::now() >= t);
        if fertig && !koppelt && !w.get_netz_busy() && crate::eigenes_netz::offen() { self.netz_schalten(); }
        // Abgelaufenen Kopplungscode erneuern, solange er angezeigt wird.
        if w.get_pair_mode() == "host" && self.sync.engine.as_ref().is_some_and(|e| e.pairing_abgelaufen()) { self.sync_add(); }
        if w.get_page() == "home" && w.get_content() == "sync" { self.refresh_sync(); }
    }

    fn netz_bald_zu(&mut self) { self.sync.netz_ende = Some(Instant::now() + Duration::from_secs(120)); }

    // ---- Ereignisse aus dem Netz ----

    pub fn sync_event(&mut self, ev: Event) {
        let w = self.w();
        if matches!(ev, Event::Received { .. } | Event::Done { .. } | Event::PairedHost { .. } | Event::Joined { .. }) { self.sync.fehler = None; }
        match ev {
            Event::Received { sync_id, from, from_name, bytes, pw } => {
                let Some(vi) = self.vault_by_sync(&sync_id) else { return };
                self.netz_bald_zu();
                let r = self.vaults[vi].v.merge_transfer(&bytes, &pw);
                self.vaults[vi].refresh();
                match r {
                    Ok(_) => {
                        self.sync.last.insert(from, chrono::Local::now());
                        self.sync.status.insert(sync_id, self.tf("syncLast", &[("time", &hhmm()), ("name", &from_name)]));
                        self.sync_push(false);
                        self.rebuild_nav();
                        self.refresh_content();
                    }
                    Err(e) => {
                        let text = self.tf("syncFailed", &[("error", &e.to_string())]);
                        self.sync.status.insert(sync_id, text.clone());
                        self.snack(text, None);
                    }
                }
            }
            Event::Done { sync_id, from_name, exchanged } => {
                if !exchanged { self.sync.status.insert(sync_id, self.tf("syncUpToDate", &[("time", &hhmm()), ("name", &from_name)])); }
            }
            Event::PairedHost { sync_id, member } => {
                let Some(vi) = self.vault_by_sync(&sync_id) else { return };
                self.netz_bald_zu();
                let v = &mut self.vaults[vi].v;
                let mut m = v.sync_members();
                m.retain(|x| x.id != member.id);
                m.push(member.clone());
                v.set_sync_members(&m);
                let r = v.save();
                self.sync.last.insert(member.id.clone(), chrono::Local::now());
                self.sync.status.insert(sync_id, self.tf("syncLast", &[("time", &hhmm()), ("name", &member.name)]));
                self.sync.host = None;
                w.set_pair_mode(ss(""));
                w.set_pair_busy(false);
                if self.after_change(vi, r) { self.snack(self.tf("syncPaired", &[("name", &member.name)]), None); }
                self.sync_push(false);
            }
            Event::Joined { group, members, vault_name, host_name, me, bytes, pw } => {
                w.set_pair_busy(false);
                self.netz_bald_zu();
                let host_id = members.iter().find(|m| m.name == host_name).map(|m| m.id.clone());
                match self.sync.join_target.take() {
                    Some(Some(path)) => {
                        w.set_pair_mode(ss(""));
                        let Some(vi) = self.vault_index(&path) else { return };
                        let v = &mut self.vaults[vi].v;
                        let r = v.merge_transfer(&bytes, &pw).and_then(|_| v.sync_store_joined(&me, &group, &members));
                        if let Some(h) = host_id { self.sync.last.insert(h, chrono::Local::now()); }
                        self.sync.status.insert(group.sync_id.clone(), self.tf("syncLast", &[("time", &hhmm()), ("name", &host_name)]));
                        if self.after_change(vi, r) { self.snack(self.tf("syncPaired", &[("name", &host_name)]), None); }
                        self.sync_push(false);
                    }
                    _ => {
                        w.set_pair_mode(ss(""));
                        self.sync.adopt = Some(Adopt { group, members, me, bytes, pw });
                        w.set_nv_adopt(ss(self.tf("adoptFrom", &[("name", &host_name), ("vault", &vault_name)])));
                        w.set_nv_name(ss(vault_name));
                        w.set_nv_error(ss(""));
                        w.set_start_mode(ss("new"));
                    }
                }
            }
            Event::PairFailed(msg) => {
                w.set_pair_busy(false);
                let mut text = self.tf("syncPairFailed", &[("error", &msg)]);
                if public_network() { text = format!("{text}\n{}", self.t("syncPublicNetwork")); }
                w.set_pair_status(ss(text));
            }
            Event::Found { label, addr } => {
                if !self.sync.found.iter().any(|(_, a)| *a == addr) {
                    self.sync.found.push((label, addr));
                    w.set_pair_found(smodel(self.sync.found.iter().map(|(l, a)| if a.ip() == IpAddr::V4(sync::USB_IP) { l.clone() } else { format!("{l}  ({})", a.ip()) }).collect()));
                    if self.sync.found.len() == 1 { w.set_pair_found_index(0); }
                }
            }
            Event::Error(msg) => {
                eprintln!("Abgleich: {msg}");
                // Fremde Programme, die den Anschluss nur abtasten, sind kein Fehler des Abgleichs.
                if !msg.contains(&self.t("errSyncUnknownRequest")) { self.sync.fehler = Some(format!("{} · {msg}", hhmm())); }
            }
            Event::NichtErreicht { sync_id, getrennt, grund } => {
                let t = match grund {
                    Some(g) => self.tf("syncFailed", &[("error", &g)]),
                    None => self.t(if getrennt { "syncIsolated" } else { "syncUnreachable" }),
                };
                self.sync.status.insert(sync_id, t);
            }
            Event::ChipAngenommen { id, handy } => self.chip_angenommen(&id, &handy),
            Event::ChipErgebnis { id, handy, ergebnis } => self.chip_ergebnis(&id, &handy, ergebnis),
            // Der PC liest keine Chips (kein Chipleser gemeldet): Anfragen kommen hier nicht an.
            Event::ChipGefragt { .. } | Event::ChipEnde { .. } => {}
        }
        if w.get_page() == "home" && w.get_content() == "sync" { self.refresh_sync(); }
    }

    // ---- Seite ----

    pub fn refresh_sync(&mut self) {
        let Some(vi) = self.sync_vi() else { return };
        let iid = self.st.install_id();
        let w = self.w();
        let v = &self.vaults[vi].v;
        let me = v.sync_identity(&iid);
        w.set_sync_vault(ss(v.name()));
        w.set_sync_me(ss(me.as_ref().map(|m| m.name.clone()).unwrap_or_else(|| self.st.device_name())));
        let mut status = match (&me, v.sync_group()) {
            (Some(_), Some(g)) => self.sync.status.get(&g.sync_id).cloned().unwrap_or_else(|| self.t("syncNever")),
            _ => self.t("syncNotSetUp"),
        };
        if let Some(f) = self.sync.fehler.as_ref().filter(|f| me.is_some() && !status.contains(f.split_once(" · ").map_or("", |(_, m)| m))) { status = format!("{status}\n{f}"); }
        w.set_sync_status(ss(status));
        let mut devs: Vec<SyncDev> = vec![];
        if let Some(me) = &me {
            let mut ms = v.sync_members();
            ms.retain(|m| m.active());
            ms.sort_by_key(|m| (m.id != me.device_id, m.name.to_lowercase()));
            for m in ms {
                let this = m.id == me.device_id;
                let sub = if this { self.t("syncThisDevice") } else {
                    let seen = match self.sync.engine.as_ref().and_then(|e| e.peer_addr(&m.id)) {
                        Some(a) if a.ip() == IpAddr::V4(sync::USB_IP) => self.t("syncViaUsb"),
                        Some(a) => self.tf("syncSeen", &[("addr", &a.ip().to_string())]),
                        None => self.t("syncNotSeen"),
                    };
                    match self.sync.last.get(&m.id) {
                        Some(t) => format!("{} · {seen}", self.tf("syncLastShort", &[("time", &t.format("%H:%M").to_string())])),
                        None => seen,
                    }
                };
                devs.push(SyncDev { name: ss(&m.name), sub: ss(sub), this, phone: m.kind == "phone" });
            }
        }
        w.set_sync_devices(model(devs));
        w.set_sync_firewall_note(cfg!(windows) && self.sync.engine.is_some());
    }

    pub fn sync_now(&mut self) {
        let Some(vi) = self.sync_vi() else { return };
        let iid = self.st.install_id();
        let name = self.st.device_name();
        if self.sync_engine().is_none() { return; }
        let r = self.vaults[vi].v.sync_setup(&name, &iid).map(|_| ());
        if !self.after_change(vi, r) { return; }
        self.sync_push(false);
        if let Some(g) = self.vaults[vi].v.sync_group() {
            self.sync.status.insert(g.sync_id.clone(), self.t("syncRunning"));
            if let Some(e) = &self.sync.engine { e.sync_now(&g.sync_id); }
        }
        self.refresh_sync();
    }

    /// Gastgeber: QR-Code und Code zeigen, auf das neue Gerät warten.
    pub fn sync_add(&mut self) {
        let Some(vi) = self.sync_vi() else { return };
        let iid = self.st.install_id();
        let name = self.st.device_name();
        let Some(e) = self.sync_engine() else { return };
        let r = self.vaults[vi].v.sync_setup(&name, &iid).map(|_| ());
        if !self.after_change(vi, r) { return; }
        self.sync_push(false);
        let Some(g) = self.vaults[vi].v.sync_group() else { return };
        let code = sync::new_pair_code();
        e.offer_pairing(&g.sync_id, &code);
        let ips: Vec<String> = sync::local_addrs().iter().map(|(ip, _)| ip.to_string()).collect();
        let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        let w = self.w();
        w.set_pair_qr(qr_image(&format!("cardfold-pair:1:{digits}:{}:{}", e.port(), ips.join(","))));
        w.set_pair_code(ss(&code));
        w.set_pair_addrs(ss(if ips.is_empty() { self.t("syncNoNetwork") } else { ips.iter().map(|i| format!("{i}:{}", e.port())).collect::<Vec<_>>().join(", ") }));
        w.set_pair_status(ss(if public_network() { self.t("syncPublicNetwork") } else { self.t("syncWaiting") }));
        w.set_pair_busy(true);
        w.set_pair_mode(ss("host"));
        self.sync.host = Some(self.vaults[vi].v.path.clone());
    }

    /// Eigenes WLAN des PCs öffnen oder schließen; läuft nebenher, weil Windows dafür einige Sekunden braucht.
    pub fn netz_schalten(&mut self) {
        let w = self.w();
        if w.get_netz_busy() { return; }
        w.set_netz_busy(true);
        self.sync.netz_ende = None;
        w.set_netz_fehler(ss(""));
        let zu = crate::eigenes_netz::offen() || w.get_netz_name() != "";
        std::thread::spawn(move || {
            let r = if zu { crate::eigenes_netz::schliessen(); Ok(None) } else { crate::eigenes_netz::oeffnen().map(Some) };
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.netz_geschaltet(r)));
        });
    }

    fn netz_geschaltet(&mut self, r: Result<Option<crate::eigenes_netz::Netz>, String>) {
        let w = self.w();
        w.set_netz_busy(false);
        match r {
            Ok(Some(n)) => { w.set_netz_qr(qr_image(&crate::eigenes_netz::qr_text(&n))); w.set_netz_name(ss(&n.name)); w.set_netz_passwort(ss(&n.passwort)); }
            Ok(None) => { w.set_netz_name(ss("")); w.set_netz_passwort(ss("")); }
            Err(e) => w.set_netz_fehler(ss(self.tf("netFailed", &[("error", &e)]))),
        }
        // Die Adressen im Kopplungscode gelten für das neue Netz mit.
        if w.get_pair_mode() == "host" { self.sync_add(); }
    }

    fn open_join(&mut self, target: Option<PathBuf>) {
        if self.sync_engine().is_none() { return; }
        self.sync.join_target = Some(target);
        self.sync.found.clear();
        if let Some(e) = &self.sync.engine { e.set_suche(true); }
        let w = self.w();
        w.set_pair_found(smodel(vec![]));
        w.set_pair_found_index(-1);
        w.set_pair_code_input(ss(""));
        w.set_pair_addr_input(ss(""));
        w.set_pair_status(ss(if sync::local_addrs().is_empty() { self.t("syncNoNetwork") } else if public_network() { self.t("syncPublicNetwork") } else { String::new() }));
        w.set_pair_busy(false);
        w.set_pair_mode(ss("join"));
    }

    pub fn sync_join(&mut self) {
        let Some(vi) = self.sync_vi() else { return };
        let p = self.vaults[vi].v.path.clone();
        self.open_join(Some(p));
    }

    pub fn start_from_device(&mut self) { self.open_join(None); }

    pub fn pair_start(&mut self, code: String, addr: String, idx: i32) {
        let w = self.w();
        let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() != 8 { w.set_pair_status(ss(self.t("syncCodeDigits"))); return; }
        let mut addrs: Vec<SocketAddr> = vec![];
        let a = addr.trim();
        if !a.is_empty() {
            let parsed = a.parse::<SocketAddr>().ok().or_else(|| a.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, sync::TCP_PORT)));
            match parsed { Some(x) => addrs.push(x), None => { w.set_pair_status(ss(self.t("syncChooseDevice"))); return; } }
        }
        if let Some((_, x)) = usize::try_from(idx).ok().and_then(|i| self.sync.found.get(i)) { addrs.push(*x); }
        // Ohne Adresse ruft das andere Gerät an (USB-Kabel).
        let wartet = addrs.is_empty();
        let Some(e) = self.sync_engine() else { return };
        let iid = self.st.install_id();
        // Schon eingerichteter Tresor behält seinen Geräteschlüssel, sonst stünde das Gerät doppelt in der Liste.
        let existing = match &self.sync.join_target { Some(Some(p)) => self.vaults.iter().find(|x| &x.v.path == p).and_then(|x| x.v.sync_identity(&iid)), _ => None };
        match existing { Some(me) => e.join_as(addrs, &digits, me), None => e.join(addrs, &digits, &self.st.device_name(), &iid) }
        w.set_pair_busy(true);
        w.set_pair_status(ss(self.t(if wartet { "syncWaiting" } else { "syncPairing" })));
    }

    pub fn pair_cancel(&mut self) {
        if let Some(e) = &self.sync.engine { e.cancel_pairing(); e.set_suche(false); }
        self.sync.join_target = None;
        self.sync.host = None;
        let w = self.w();
        w.set_pair_mode(ss(""));
        w.set_pair_busy(false);
    }

    /// Neuer Tresor aus einer Kopplung (Startseite → „Von anderem Gerät übernehmen“).
    pub fn adopt_vault(&mut self, path: PathBuf, pw: String) -> bool {
        // Erst nach Erfolg verwerfen: Ein zweiter Versuch (anderer Ordner, Platz geschaffen) soll dieselben Daten übernehmen.
        let Some(a) = self.sync.adopt.clone() else { return false };
        let w = self.w();
        w.set_busy(true);
        w.set_nv_error(ss(""));
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let r = Vault::adopt(&path, &a.bytes, &a.pw, &pw).and_then(|mut v| {
                let r = v.sync_store_joined(&a.me, &a.group, &a.members);
                if r.is_err() { let _ = std::fs::remove_file(&path); }
                r.map(|_| v)
            });
            let ms = t0.elapsed().as_millis();
            let _ = slint::invoke_from_event_loop(move || with_app(move |app| {
                if r.is_ok() { app.sync.adopt = None; app.w().set_nv_adopt(ss("")); }
                app.opened(path, r, ms, true, true);
            }));
        });
        true
    }

    pub fn sync_remove(&mut self, i: usize) {
        let Some(vi) = self.sync_vi() else { return };
        let Some(d) = self.w().get_sync_devices().row_data(i) else { return };
        let iid = self.st.install_id();
        let v = &self.vaults[vi].v;
        let Some(me) = v.sync_identity(&iid) else { return };
        let mut ms = v.sync_members();
        ms.retain(|m| m.active());
        ms.sort_by_key(|m| (m.id != me.device_id, m.name.to_lowercase()));
        let Some(m) = ms.get(i).filter(|m| m.name == d.name.as_str() && m.id != me.device_id) else { return };
        let (title, text) = (self.t("syncRemoveDevice"), self.tf("syncRemoveConfirm", &[("name", &m.name)]));
        let label = self.t("remove");
        self.ask(title, text, label, true, ConfirmAct::RemoveDevice(vi, m.id.clone()));
    }

    pub fn sync_remove_confirmed(&mut self, vi: usize, id: &str) {
        let v = &mut self.vaults[vi].v;
        let mut ms = v.sync_members();
        for m in ms.iter_mut().filter(|m| m.id == id) { m.removed = Some(chrono::Utc::now().timestamp()); }
        v.set_sync_members(&ms);
        let r = v.save();
        self.after_change(vi, r);
        self.sync_push(false);
        self.refresh_sync();
    }

    pub fn sync_rename(&mut self) {
        let Some(vi) = self.sync_vi() else { return };
        let w = self.w();
        w.set_input_title(ss(self.t("syncRenameDevice")));
        w.set_input_label(ss(self.t("syncThisDevice")));
        w.set_input_value(ss(self.st.device_name()));
        w.set_input_error(ss(""));
        w.set_input_with_kind(false);
        w.set_input_open(true);
        self.input = Some(InputAct::RenameDevice(vi));
    }

    pub fn sync_renamed(&mut self, vi: usize, name: String) {
        if name.is_empty() { return; }
        self.st.device_name = Some(name.clone());
        self.st.save();
        let iid = self.st.install_id();
        let v = &mut self.vaults[vi].v;
        if let Some(mut me) = v.sync_identity(&iid) {
            me.name = name.clone();
            v.set_meta_text(crate::vault::KEY_SYNC_LOCAL, Some(me.to_json()));
            let mut ms = v.sync_members();
            for m in ms.iter_mut().filter(|m| m.id == me.device_id) { m.name = name.clone(); m.renamed = chrono::Utc::now().timestamp(); }
            v.set_sync_members(&ms);
            let r = v.save();
            self.after_change(vi, r);
            self.sync_push(false);
        }
        self.refresh_sync();
    }
}

// Nur am PC (nicht in sync.rs: die Datei teilt sich die Android-App, die kein `windows`-Crate hat).
/// Windows: Ist der PC gerade in einem Netz, das Windows als „öffentlich“ einstuft? Dort lässt die
/// Firewall-Regel des Installers (nur private Netze) das Handy nicht herein.
#[cfg(windows)]
fn public_network() -> bool {
    use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager, NLM_ENUM_NETWORK_CONNECTED, NLM_NETWORK_CATEGORY_PUBLIC};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(nlm) = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL) else { return false };
        let Ok(nets) = nlm.GetNetworks(NLM_ENUM_NETWORK_CONNECTED) else { return false };
        loop {
            let mut one = [None];
            let mut n = 0u32;
            if nets.Next(&mut one, Some(&mut n)).is_err() || n == 0 { return false; }
            if let Some(net) = one[0].take() {
                if net.GetCategory().is_ok_and(|c| c == NLM_NETWORK_CATEGORY_PUBLIC) { return true; }
            }
        }
    }
}
#[cfg(not(windows))]
fn public_network() -> bool { false }

#[cfg(test)]
mod netz_tests {
    /// Die Abfrage des Netzprofils läuft ohne Absturz.
    #[test]
    fn netzprofil() { println!("öffentliches Netz: {}", super::public_network()); }
}

//! Abgleich auf Android: derselbe Kern wie am PC (sync.rs), Oberfläche in android.slint.

use crate::sync::{self, Engine, Event, Group, Identity, Member};
use crate::*;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

pub struct Adopt { pub group: Group, pub members: Vec<Member>, pub me: Identity, pub bytes: Vec<u8>, pub pw: String }

#[derive(Default)]
pub struct SyncSt {
    pub engine: Option<Engine>,
    pub pushed: Option<u64>,
    pub status: String,
    /// Letzter Fehler eines selbsttätigen oder eingehenden Abgleichs; leer, sobald wieder einer gelingt
    pub fehler: String,
    pub last: HashMap<String, String>,
    pub found: Vec<(String, SocketAddr)>,
    /// Kopplung von der Entsperrseite: neuer Tresor
    pub join_new: bool,
    pub adopt: Option<Adopt>,
    pub timer: Option<slint::Timer>,
    /// Chip-Anfrage eines gekoppelten PCs (chip_handy.rs)
    pub chip: Option<crate::chip_handy::Fern>,
    /// Eigene Anfrage an ein gekoppeltes Handy (Gerät ohne NFC, z. B. iPad)
    pub chip_frage: Option<crate::chip_handy::Frage>,
}

fn hhmm() -> String { chrono::Local::now().format("%H:%M").to_string() }

pub fn install_id(dir: &Path) -> String {
    let f = dir.join("install-id");
    if let Ok(s) = std::fs::read_to_string(&f) { if !s.trim().is_empty() { return s.trim().into(); } }
    let mut b = [0u8; 12];
    getrandom::fill(&mut b).expect("Zufall");
    let id: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let _ = std::fs::write(f, &id);
    id
}

/// Selbst gewählter Gerätename (Datei im App-Speicher)
const GERAETENAME: &str = "geraetename";

/// Dieses Gerät umbenennen; verbundene Geräte erfahren den Namen beim nächsten Abgleich.
pub fn umbenennen(name: &str) {
    let name = name.trim().to_string();
    if name.is_empty() { return; }
    let r = with_st(|s| {
        std::fs::write(s.data_dir.join(GERAETENAME), &name).map_err(|e| vault::VaultError::Other(e.to_string()))?;
        let iid = s.install_id.clone();
        let Some(v) = s.vault.as_mut() else { return Ok(()) };
        let Some(mut me) = v.sync_identity(&iid) else { return Ok(()) };
        me.name = name.clone();
        v.set_meta_text(vault::KEY_SYNC_LOCAL, Some(me.to_json()));
        let mut ms = v.sync_members();
        for m in ms.iter_mut().filter(|m| m.id == me.device_id) { m.name = name.clone(); m.renamed = chrono::Utc::now().timestamp(); }
        v.set_sync_members(&ms);
        v.save()
    }).unwrap_or(Ok(()));
    if edit::after_change(r, Some(trf("andRenamedTo", &[("name", &name)]))) { refresh_sync(); }
}

pub fn device_name() -> String {
    if let Some(n) = with_st(|s| std::fs::read_to_string(s.data_dir.join(GERAETENAME)).ok()).flatten().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) { return n; }
    #[cfg(target_os = "ios")]
    return super::ios::geraet();
    #[cfg(not(target_os = "ios"))]
    with_activity(|env, act| {
        let o = env.call_method(act, "deviceName", "()Ljava/lang/String;", &[])?.l()?;
        let s: String = env.get_string(&JString::from(o))?.into();
        Ok(s)
    }).unwrap_or_else(|| "Android".into())
}

fn multicast(on: bool) { with_activity(|env, act| { env.call_method(act, "multicast", "(Z)V", &[JValue::Bool(on as u8)])?; Ok(()) }); }

fn qr_image(data: &str) -> Image {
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

pub fn engine() -> Option<Engine> {
    if let Some(e) = with_st(|s| s.sync.engine.clone()).flatten() { return Some(e); }
    let cb = |e: Event| { let _ = slint::invoke_from_event_loop(move || on_event(e)); };
    match Engine::start(IpAddr::V4(Ipv4Addr::UNSPECIFIED), sync::TCP_PORT, sync::UDP_PORT, cb) {
        Ok(e) => {
            log::info!("Abgleich: TCP {}", e.port());
            multicast(true);
            if let Some(d) = with_st(|s| s.data_dir.join("abgleich-adressen.json")) { e.set_merker(d); }
            #[cfg(target_os = "ios")]
            super::ios::nachbarn(e.port());
            // Chip-Anfragen gekoppelter PCs nur mit NFC annehmen (sonst sagt der Dienst „kein Chipleser“)
            e.set_chip_reader(crate::einlesen::nfc_zustand() > 0);
            with_st(|s| s.sync.engine = Some(e.clone()));
            Some(e)
        }
        Err(err) => {
            log::error!("Abgleich: {err}");
            let text = trf("andNetUnavailable", &[("error", &err.to_string())]);
            with_st(|s| { s.w().set_pair_status(ss(&text)); s.sync.status = text; });
            None
        }
    }
}

/// Wie [`engine`] für eine Aktion des Nutzers: Fehlt das Netz, erfährt er es gleich.
pub fn engine_oder_melden() -> Option<Engine> {
    let e = engine();
    if e.is_none() { if let Some(t) = with_st(|s| s.sync.status.clone()) { flash(t); } refresh_sync(); }
    e
}

/// Nach dem Entsperren: Netzdienst starten, wenn der Tresor schon gekoppelt ist.
pub fn after_unlock() {
    let ready = with_st(|s| s.vault.as_ref().is_some_and(|v| v.sync_identity(&s.install_id).is_some() && v.sync_members().len() > 1)).unwrap_or(false);
    // Beim Sperren geht der Empfang von Rundrufen aus; der Netzdienst läuft weiter und braucht ihn jetzt wieder.
    if ready && engine().is_some() { multicast(true); push(true); }
}

pub fn on_lock(s: &mut St) {
    if let Some(e) = &s.sync.engine { e.clear(); }
    s.sync.pushed = None;
    s.sync.fehler.clear();
    s.sync.adopt = None;
    s.sync.join_new = false;
    s.sync.timer = None;
    crate::chip_handy::bei_sperre(s);
    s.w().set_pair_mode(ss(""));
    multicast(false);
}

/// Neuen Stand an den Netzdienst geben.
pub fn push(kick: bool) {
    with_st(|s| {
        let (Some(e), Some(v)) = (s.sync.engine.clone(), s.vault.as_ref()) else { return };
        if s.sync.pushed == Some(v.generation) && !kick { return; }
        s.sync.pushed = Some(v.generation);
        if let Some(snap) = v.sync_snapshot(&s.install_id) {
            let sid = snap.group.sync_id.clone();
            e.set_vault(snap);
            if kick { e.sync_now(&sid); }
        }
    });
}

/// Zurück aus dem Hintergrund (iOS): Das System nimmt angehaltenen Apps die Anmeldung im Netz und manchmal den Anschluss weg.
/// Wieder anmelden, abgleichen und prüfen, ob der Anschluss noch antwortet; sonst den Netzdienst neu starten.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn aus_hintergrund() {
    let Some(port) = with_st(|s| s.sync.engine.as_ref().map(|e| e.port())).flatten() else { return };
    #[cfg(target_os = "ios")]
    super::ios::nachbarn(port);
    push(true);
    std::thread::spawn(move || {
        // Einen verlorenen Anschluss öffnet der Netzdienst nach drei Fehlern (1,5 s) selbst wieder.
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if antwortet(port) { return; }
        }
        let _ = slint::invoke_from_event_loop(move || neu_starten(port));
    });
}

/// Nimmt der eigene Anschluss Verbindungen an?
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
fn antwortet(port: u16) -> bool {
    std::net::TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), std::time::Duration::from_secs(1)).is_ok()
}

/// Netzdienst am Anschluss `port` ersetzen; eine offene Kopplungsanzeige bekommt einen neuen Code.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
fn neu_starten(port: u16) {
    let Some(alt) = with_st(|s| { s.sync.pushed = None; s.sync.engine.take_if(|e| e.port() == port) }).flatten() else { return };
    log::warn!("Abgleich: Anschluss {port} antwortet nicht mehr, Netzdienst startet neu");
    alt.clear();
    if engine().is_none() { return; }
    push(true);
    if with_st(|s| s.w().get_pair_mode() == "host").unwrap_or(false) { sync_add(); }
}

pub(crate) fn on_event(ev: Event) {
    let Some(w) = with_st(|s| s.w()) else { return };
    match ev {
        Event::Received { from, from_name, bytes, pw, .. } => {
            let r = with_st(|s| s.vault.as_mut().map(|v| v.merge_transfer(&bytes, &pw))).flatten();
            match r {
                Some(Ok(n)) => {
                    with_st(|s| { s.sync.fehler.clear(); s.sync.status = trf("syncLast", &[("time", &hhmm()), ("name", &from_name)]); s.sync.last.insert(from, hhmm()); });
                    push(false);
                    edit::gespeichert_melden();
                    if n > 0 { reload_list(); }
                }
                Some(Err(e)) => { with_st(|s| s.sync.status = trf("syncFailed", &[("error", &e.to_string())])); }
                None => {}
            }
        }
        Event::Done { from_name, exchanged, .. } => {
            with_st(|s| s.sync.fehler.clear());
            if !exchanged { with_st(|s| s.sync.status = trf("syncUpToDate", &[("time", &hhmm()), ("name", &from_name)])); }
        }
        Event::PairedHost { member, .. } => {
            let r = with_st(|s| {
                let Some(v) = s.vault.as_mut() else { return Ok(()) };
                let mut m = v.sync_members();
                m.retain(|x| x.id != member.id);
                m.push(member.clone());
                v.set_sync_members(&m);
                v.save()
            }).unwrap_or(Ok(()));
            with_st(|s| {
                s.sync.status = match &r { Ok(()) => trf("syncPaired", &[("name", &member.name)]), Err(e) => trf("saveFailed", &[("error", &e.to_string())]) };
                s.sync.last.insert(member.id.clone(), hhmm());
            });
            if let Err(e) = r { flash(trf("saveFailed", &[("error", &e.to_string())])); } else { edit::gespeichert_melden(); }
            w.set_pair_mode(ss(""));
            push(false);
        }
        Event::Joined { group, members, vault_name, host_name, me, bytes, pw } => {
            w.set_pair_busy(false);
            w.set_pair_mode(ss(""));
            // Ohne geöffneten Tresor (Entsperrseite) immer als neuen Tresor übernehmen.
            let new = with_st(|s| std::mem::take(&mut s.sync.join_new) || s.vault.is_none()).unwrap_or(true);
            if new {
                with_st(|s| s.sync.adopt = Some(Adopt { group, members, me, bytes, pw }));
                w.set_adopt_info(ss(trf("andAdoptInfo", &[("host", &host_name), ("vault", &vault_name)])));
                // Freien Namen vorschlagen, damit nichts überschrieben wird und kein Tippen nötig ist.
                let dir = with_st(|s| s.data_dir.clone()).unwrap_or_default();
                let free = |n: &str| !dir.join(format!("{n}.kdbx")).exists();
                let mut name = vault_name.clone();
                if !free(&name) { name = format!("{vault_name} ({host_name})"); }
                let mut i = 2;
                while !free(&name) { name = format!("{vault_name} ({host_name}) {i}"); i += 1; }
                w.set_adopt_name(ss(name));
                w.set_adopt_error(ss(""));
                w.set_screen(ss("adopt"));
            } else {
                let r = with_st(|s| s.vault.as_mut().map(|v| v.merge_transfer(&bytes, &pw).and_then(|_| v.sync_store_joined(&me, &group, &members)))).flatten();
                with_st(|s| s.sync.status = match &r { Some(Err(e)) => trf("syncPairFailed", &[("error", &e.to_string())]), _ => trf("andPairedSynced", &[("name", &host_name), ("time", &hhmm())]) });
                push(false);
                reload_list();
            }
        }
        Event::PairFailed(msg) => { w.set_pair_busy(false); w.set_pair_status(ss(trf("syncPairFailed", &[("error", &msg.to_string())]))); }
        Event::Found { label, addr } => {
            with_st(|s| {
                if s.sync.found.iter().any(|(_, a)| *a == addr) { return; }
                s.sync.found.push((label, addr));
                let items: Vec<SharedString> = s.sync.found.iter().map(|(l, a)| ss(format!("{l} ({})", a.ip()))).collect();
                w.set_pair_found(Rc::new(VecModel::from(items)).into());
                if s.sync.found.len() == 1 { w.set_pair_found_index(0); }
            });
        }
        Event::Error(msg) => {
            log::warn!("Abgleich: {msg}");
            // Fragt ein Gerät nach einem anderen, hier nicht geöffneten Tresor, ist das kein Fehler dieses Tresors.
            let anderer = msg.contains(&crate::i18n::t("errSyncVaultNotOpenHere"));
            with_st(|s| if s.vault.is_some() && !anderer { s.sync.fehler = format!("{} · {}", hhmm(), trf("syncFailed", &[("error", &msg)])); });
        }
        // Mit Grund: Das Gerät war da, aber der Abgleich brach ab.
        Event::NichtErreicht { getrennt, grund, .. } => {
            let text = match grund { Some(g) => trf("syncFailed", &[("error", &g)]), None => tr(if getrennt { "syncIsolated" } else { "syncUnreachable" }) };
            with_st(|s| s.sync.status = text);
        }
        Event::ChipGefragt { von, anfrage, .. } => crate::chip_handy::gefragt(von, anfrage),
        Event::ChipEnde { id, .. } => crate::chip_handy::ende(&id),
        Event::ChipAngenommen { id, handy } => crate::chip_handy::angenommen(&id, &handy),
        Event::ChipErgebnis { id, handy, ergebnis } => crate::chip_handy::ergebnis(&id, &handy, ergebnis),
    }
    refresh_sync();
}

pub fn refresh_sync() {
    // Vorher holen: `device_name` greift selbst auf den Zustand zu.
    let geraet = device_name();
    with_st(|s| {
        let w = s.w();
        let Some(v) = s.vault.as_ref() else { return };
        let me = v.sync_identity(&s.install_id);
        w.set_sync_me(ss(me.as_ref().map(|m| m.name.clone()).unwrap_or(geraet)));
        w.set_sync_status(ss(if me.is_none() { tr("andSyncNotSetUp") } else if s.sync.status.is_empty() { tr("syncNever") } else { s.sync.status.clone() }));
        w.set_sync_error(ss(if me.is_none() { "" } else { s.sync.fehler.as_str() }));
        let mut devs = vec![];
        if let Some(me) = &me {
            let mut ms = v.sync_members();
            ms.retain(|m| m.active());
            ms.sort_by_key(|m| (m.id != me.device_id, m.name.to_lowercase()));
            for m in ms {
                let this = m.id == me.device_id;
                let sub = if this { tr("andThisDeviceLower") } else {
                    let seen = match s.sync.engine.as_ref().and_then(|e| e.peer_addr(&m.id)) { Some(a) => trf("syncSeen", &[("addr", &a.ip().to_string())]), None => tr("syncNotSeen") };
                    match s.sync.last.get(&m.id) { Some(t) => trf("andLastSynced", &[("time", t), ("seen", &seen)]), None => seen }
                };
                devs.push(SyncDev { id: ss(&m.id), name: ss(&m.name), sub: ss(sub), this, phone: m.kind == "phone" });
            }
        }
        w.set_sync_devices(Rc::new(VecModel::from(devs)).into());
    });
}

fn setup() -> bool {
    let name = device_name();
    let r = with_st(|s| { let iid = s.install_id.clone(); s.vault.as_mut().map(|v| v.sync_setup(&name, &iid).map(|_| ())) }).flatten();
    match r {
        Some(Ok(())) => true,
        Some(Err(e)) => { let t = trf("andKtError", &[("error", &e.to_string())]); with_st(|s| s.sync.status = t.clone()); flash(t); false }
        None => false,
    }
}

pub fn open_sync() {
    let Some(w) = with_st(|s| s.w()) else { return };
    w.set_screen(ss("sync"));
    refresh_sync();
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(1), || {
        let Some((w, e)) = with_st(|s| (s.w(), s.sync.engine.clone())) else { return };
        if w.get_screen() != "sync" { with_st(|s| s.sync.timer = None); return; }
        // Der angezeigte Code gilt nur kurz: rechtzeitig einen neuen zeigen (wie am PC).
        if w.get_pair_mode() == "host" && e.is_some_and(|e| e.pairing_abgelaufen()) { sync_add(); }
        push(false);
        refresh_sync();
    });
    with_st(|s| s.sync.timer = Some(t));
}

pub fn sync_now() {
    if engine_oder_melden().is_none() || !setup() { return; }
    with_st(|s| { s.sync.fehler.clear(); s.sync.status = tr("syncRunning"); });
    push(true);
    refresh_sync();
}

pub fn sync_add() {
    let Some(e) = engine_oder_melden() else { return };
    if !setup() { return; }
    push(false);
    let Some((w, g)) = with_st(|s| (s.w(), s.vault.as_ref().and_then(|v| v.sync_group()))) else { return };
    let Some(g) = g else { return };
    let code = sync::new_pair_code();
    e.offer_pairing(&g.sync_id, &code);
    let ips: Vec<String> = sync::local_addrs().iter().map(|(ip, _)| ip.to_string()).collect();
    let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    w.set_pair_qr(qr_image(&format!("cardfold-pair:1:{digits}:{}:{}", e.port(), ips.join(","))));
    w.set_pair_code(ss(&code));
    w.set_pair_addrs(ss(if ips.is_empty() { tr("andNoWifi") } else { ips.iter().map(|i| format!("{i}:{}", e.port())).collect::<Vec<_>>().join(", ") }));
    w.set_pair_status(ss(tr("syncWaiting")));
    w.set_pair_busy(true);
    w.set_pair_mode(ss("host"));
}

pub fn open_join(new: bool) {
    // Die Kopplungsansicht immer zeigen: scheitert der Netzdienst, steht der Grund dort (vorher blieb der Knopf scheinbar ohne Wirkung).
    let netz = engine().is_some();
    with_st(|s| {
        s.sync.join_new = new;
        s.sync.found.clear();
        let w = s.w();
        w.set_pair_found(Rc::new(VecModel::<SharedString>::default()).into());
        w.set_pair_found_index(-1);
        w.set_pair_code_input(ss(""));
        w.set_pair_addr_input(ss(""));
        if netz { w.set_pair_status(ss(if sync::local_addrs().is_empty() { tr("andNoWifiHint") } else { String::new() })); }
        w.set_pair_busy(false);
        w.set_pair_mode(ss("join"));
    });
}

pub fn pair_start(code: &str, addr: &str, idx: i32, extra: Vec<SocketAddr>) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 8 { w.set_pair_status(ss(tr("syncCodeDigits"))); return; }
    let mut addrs = extra;
    let a = addr.trim();
    if !a.is_empty() {
        match a.parse::<SocketAddr>().ok().or_else(|| a.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, sync::TCP_PORT))) {
            Some(x) => addrs.push(x),
            None => { w.set_pair_status(ss(tr("andAddrUnreadable"))); return; }
        }
    }
    if let Some(x) = with_st(|s| usize::try_from(idx).ok().and_then(|i| s.sync.found.get(i)).map(|f| f.1)).flatten() { addrs.push(x); }
    // Ohne Adresse wird gewartet: Ein PC am USB-Kabel ruft von sich aus an.
    let warten = addrs.is_empty();
    let Some(e) = engine_oder_melden() else { return };
    let iid = with_st(|s| s.install_id.clone()).unwrap_or_default();
    // Schon eingerichteter Tresor behält seinen Geräteschlüssel, sonst stünde das Handy doppelt in der Liste.
    let existing = with_st(|s| if s.sync.join_new { None } else { s.vault.as_ref().and_then(|v| v.sync_identity(&iid)) }).flatten();
    match existing { Some(me) => e.join_as(addrs, &digits, me), None => e.join(addrs, &digits, &device_name(), &iid) }
    w.set_pair_busy(true);
    w.set_pair_status(ss(tr(if warten { "syncWaiting" } else { "syncPairing" })));
}

/// Ergebnis der Scan-Ansicht: „cardfold-pair:1:<code>:<port>:<ip,ip>“.
pub fn scan_result(text: Option<String>, error: Option<String>) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let Some(t) = text else { if let Some(e) = error { w.set_pair_status(ss(e)); } return };
    let p: Vec<&str> = t.split(':').collect();
    if p.len() < 5 || p[0] != "cardfold-pair" || p[1] != "1" { w.set_pair_status(ss(tr("andNotPairCode"))); return; }
    let port: u16 = p[3].parse().unwrap_or(sync::TCP_PORT);
    let addrs: Vec<SocketAddr> = p[4].split(',').filter_map(|ip| ip.parse::<IpAddr>().ok()).map(|ip| SocketAddr::new(ip, port)).collect();
    w.set_pair_code_input(ss(p[2]));
    pair_start(p[2], "", -1, addrs);
}

pub fn pair_cancel() {
    if let Some(e) = with_st(|s| s.sync.engine.clone()).flatten() { e.cancel_pairing(); }
    with_st(|s| { s.sync.join_new = false; let w = s.w(); w.set_pair_mode(ss("")); w.set_pair_busy(false); });
}

/// Gekoppeltes Gerät entfernen: erst fragen.
pub fn sync_remove(id: &str) {
    let Some(name) = with_st(|s| s.vault.as_ref()?.sync_members().into_iter().find(|m| m.id == id).map(|m| m.name)).flatten() else { return };
    edit::ask(tr("syncRemoveDevice"), trf("syncRemoveConfirm", &[("name", &name)]), tr("remove"), true, edit::ConfirmAct::GeraetWeg(id.to_string()));
}

pub fn geraet_entfernen(id: &str) {
    let r = with_st(|s| {
        let Some(v) = s.vault.as_mut() else { return Ok(()) };
        let mut all = v.sync_members();
        for m in all.iter_mut().filter(|m| m.id == id) { m.removed = Some(chrono::Utc::now().timestamp()); }
        v.set_sync_members(&all);
        v.save()
    }).unwrap_or(Ok(()));
    edit::after_change(r, None);
    refresh_sync();
}

/// Übernommenen Tresor mit eigenem Passwort speichern und öffnen.
pub fn adopt(name: &str, p1: &str, p2: &str) {
    let Some((w, dir)) = with_st(|s| (s.w(), s.data_dir.clone())) else { return };
    let name = name.trim();
    if name.is_empty() { w.set_adopt_error(ss(tr("andNameRequired"))); return; }
    if p1.chars().count() < 8 { w.set_adopt_error(ss(tr("andMasterPwTooShort"))); return; }
    if p1 != p2 { w.set_adopt_error(ss(tr("passwordsDoNotMatch"))); return; }
    let file: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let path = dir.join(format!("{file}.kdbx"));
    if path.exists() { w.set_adopt_error(ss(tr("andVaultNameTaken"))); return; }
    let Some(a) = with_st(|s| s.sync.adopt.take()).flatten() else { return };
    let pw = p1.to_string();
    w.set_busy(true);
    std::thread::spawn(move || {
        let r = vault::Vault::adopt(&path, &a.bytes, &a.pw, &pw).and_then(|mut v| { v.sync_store_joined(&a.me, &a.group, &a.members)?; Ok(v) });
        let _ = slint::invoke_from_event_loop(move || match r {
            Ok(v) => { tresore::neu(&path); neuen_zeigen(v, pw); }
            // Die Kopplungsdaten bleiben, damit ein zweiter Versuch ohne neues Koppeln möglich ist.
            Err(e) => {
                let _ = std::fs::remove_file(&path);
                with_st(|s| { s.sync.adopt = Some(a); let w = s.w(); w.set_busy(false); w.set_adopt_error(ss(trf("andCreateFailed", &[("error", &e.to_string())]))); });
            }
        });
    });
}

/// QR-Code aus der Y-Ebene eines Kamerabilds lesen.
pub fn decode_qr(y: &[u8], width: usize, height: usize, stride: usize) -> Option<String> {
    if y.len() < stride * (height - 1) + width { return None; }
    // Halbe Auflösung reicht für einen Bildschirm-QR-Code und ist viermal schneller.
    let (w2, h2) = (width / 2, height / 2);
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(w2, h2, |x, yy| y[(yy * 2) * stride + x * 2]);
    for g in img.detect_grids() { if let Ok((_, s)) = g.decode() { return Some(s); } }
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, yy| y[yy * stride + x]);
    for g in img.detect_grids() { if let Ok((_, s)) = g.decode() { return Some(s); } }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn eigener_anschluss_wird_geprueft() {
        let l = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(super::antwortet(port));
        drop(l);
        assert!(!super::antwortet(port), "geschlossener Anschluss gilt als offen");
    }
}

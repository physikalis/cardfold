//! Auto-Type unter Linux mit X11: globales Tastenkürzel Strg+Alt+A und Eintippen über die XTEST-Erweiterung.
//! Wayland lässt beides für fremde Fenster nicht zu; dort ist die Funktion aus (`verfuegbar`).
//!
//! Wie unter Windows wird nur getippt, solange das Zielfenster vorn bleibt. Zeichen, die auf der Tastatur nicht
//! direkt liegen, kommen für die Dauer der Folge auf freie Tasten; danach ist die Belegung wie vorher.

use crate::tippfolge::{Act, VK_ENTER_, VK_SPACE_};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

type Erg<T> = Result<T, Box<dyn std::error::Error>>;
const STRG: u32 = 0xffe3;
const UMSCHALT: u32 = 0xffe1;
const FESTSTELL: u32 = 0xffe5;

/// X11-Sitzung? Unter Wayland sähe Cardfold nur Fenster alter Programme.
pub fn verfuegbar() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some()
}

struct X { c: RustConnection, wurzel: Window }

impl X {
    fn neu() -> Erg<X> {
        let (c, n) = x11rb::connect(None)?;
        let wurzel = c.setup().roots[n].root;
        Ok(X { c, wurzel })
    }
    fn atom(&self, name: &str) -> Erg<Atom> { Ok(self.c.intern_atom(false, name.as_bytes())?.reply()?.atom) }
    fn werte(&self, w: Window, name: &str) -> Erg<Vec<u32>> {
        let a = self.atom(name)?;
        Ok(self.c.get_property(false, w, a, AtomEnum::ANY, 0, 4096)?.reply()?.value32().map(|i| i.collect()).unwrap_or_default())
    }
    fn vorn(&self) -> Erg<Window> {
        // Ohne Fensterverwaltung zählt das Fenster mit der Tastatur.
        match self.werte(self.wurzel, "_NET_ACTIVE_WINDOW")?.first() { Some(w) if *w > 1 => Ok(*w), _ => Ok(self.c.get_input_focus()?.reply()?.focus) }
    }
    fn titel(&self, w: Window) -> Erg<String> {
        let a = self.atom("_NET_WM_NAME")?;
        let mut r = self.c.get_property(false, w, a, AtomEnum::ANY, 0, 1024)?.reply()?;
        if r.value.is_empty() { r = self.c.get_property(false, w, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 1024)?.reply()?; }
        Ok(String::from_utf8_lossy(&r.value).into_owned())
    }
    fn eigen(&self, w: Window) -> Erg<bool> { Ok(self.werte(w, "_NET_WM_PID")?.first() == Some(&std::process::id())) }
    fn holen(&self, w: Window) -> Erg<()> {
        let e = ClientMessageEvent::new(32, w, self.atom("_NET_ACTIVE_WINDOW")?, [2u32, x11rb::CURRENT_TIME, 0, 0, 0]);
        self.c.send_event(false, self.wurzel, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, e)?;
        self.c.sync()?;
        Ok(())
    }
    /// (erste Taste, Zeichen je Taste, Belegung)
    fn belegung(&self) -> Erg<(u8, usize, Vec<u32>)> {
        let (a, b) = (self.c.setup().min_keycode, self.c.setup().max_keycode);
        let r = self.c.get_keyboard_mapping(a, b - a + 1)?.reply()?;
        Ok((a, r.keysyms_per_keycode as usize, r.keysyms))
    }
    fn taste(&self, code: u8, runter: bool) -> Erg<()> {
        self.c.xtest_fake_input(if runter { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT }, code, x11rb::CURRENT_TIME, self.wurzel, 0, 0, 0)?;
        self.c.sync()?;
        Ok(())
    }
}

pub fn window_title(h: isize) -> String { X::neu().and_then(|x| x.titel(h as Window)).unwrap_or_default() }
pub fn is_own_window(h: isize) -> bool { X::neu().and_then(|x| x.eigen(h as Window)).unwrap_or(false) }
pub fn foreground() -> isize { if !verfuegbar() { return 0; } X::neu().and_then(|x| x.vorn()).map_or(0, |w| w as isize) }

/// Cardfold-Fenster nach vorn holen.
pub fn raise_own() {
    if !verfuegbar() { return; }
    let _ = X::neu().and_then(|x| {
        for w in x.werte(x.wurzel, "_NET_CLIENT_LIST")? { if x.eigen(w)? { return x.holen(w); } }
        Ok(())
    });
}

/// Eigener Faden für Strg+Alt+A. `false` = nicht verfügbar oder schon vergeben.
pub fn start_hotkey(on_hotkey: impl Fn(isize) + Send + 'static) -> bool {
    if !verfuegbar() { return false; }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let anmelden = || -> Erg<X> {
            let x = X::neu()?;
            let (erste, je, tab) = x.belegung()?;
            let i = tab.chunks(je.max(1)).position(|k| k.contains(&('a' as u32))).ok_or("XTEST: keycode a")?;
            // Feststelltaste (Lock) und Num-Taste (Mod2) dürfen an sein.
            for zusatz in [0u16, 2, 16, 18] {
                x.c.grab_key(true, x.wurzel, ModMask::from(4u16 | 8 | zusatz), erste + i as u8, GrabMode::ASYNC, GrabMode::ASYNC)?.check()?;
            }
            Ok(x)
        };
        let x = anmelden();
        let _ = tx.send(x.is_ok());
        let Ok(x) = x else { return };
        while let Ok(e) = x.c.wait_for_event() {
            if matches!(e, Event::KeyPress(_)) { on_hotkey(x.vorn().map_or(0, |w| w as isize)); }
        }
    });
    rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
}

fn zeichen(c: char) -> u32 {
    match c { '\n' | '\r' => 0xff0d, '\t' => 0xff09, ' '..='~' | '\u{a0}'..='\u{ff}' => c as u32, _ => 0x0100_0000 | c as u32 }
}

fn steuer(vk: u16) -> u32 { if vk == VK_ENTER_ { 0xff0d } else if vk == VK_SPACE_ { 0x20 } else { 0xff09 } }

/// Tippt die Folge in [target] (im eigenen Faden aufrufen). Fehlertext oder None.
pub fn type_into(target: isize, acts: &[Act]) -> Option<String> {
    match tippen(target as Window, acts) { Ok(e) => e.map(String::from), Err(e) => Some(e.to_string()) }
}

fn tippen(ziel: Window, acts: &[Act]) -> Erg<Option<&'static str>> {
    let x = X::neu()?;
    let (erste, je, tab) = x.belegung()?;
    let je = je.max(1);
    let code = |sym: u32| tab.chunks(je).position(|k| k.contains(&sym)).map(|i| erste + i as u8);
    let halt: Vec<u8> = [STRG, 0xffe4, UMSCHALT, 0xffe2, 0xffe9, 0xffea, 0xffe7, 0xffe8, 0xffeb, 0xffec, 0xfe03].iter().filter_map(|s| code(*s)).collect();
    let t0 = Instant::now();
    loop {
        let k = x.c.query_keymap()?.reply()?.keys;
        if !halt.iter().any(|c| k[*c as usize / 8] & (1 << (c % 8)) != 0) { break; }
        if t0.elapsed() > Duration::from_secs(5) { return Ok(Some("modifiers")); }
        std::thread::sleep(Duration::from_millis(20));
    }
    if x.vorn()? != ziel { x.holen(ziel)?; }
    std::thread::sleep(Duration::from_millis(80));

    // Gewählte Belegung (z. B. Deutsch/Spanisch) steht in den Bits 13 und 14 des Tastenzustands.
    let stand = u16::from(x.c.query_pointer(x.wurzel)?.reply()?.mask);
    let gruppe = (stand >> 13 & 3) as usize;
    let mut wo: HashMap<u32, (u8, bool)> = HashMap::new();
    if gruppe < 2 {
        for (i, k) in tab.chunks(je).enumerate() {
            for (n, s) in k.iter().skip(gruppe * 2).take(2).enumerate() { if *s != 0 { wo.entry(*s).or_insert((erste + i as u8, n == 1)); } }
        }
    }
    let mut fehlend: Vec<u32> = acts.iter().flat_map(|a| match a { Act::Text(t) => t.chars().map(zeichen).collect(), Act::Key(k) => vec![steuer(*k)], _ => vec![] })
        .filter(|s| !wo.contains_key(s)).collect();
    fehlend.sort_unstable();
    fehlend.dedup();
    let frei: Vec<u8> = tab.chunks(je).enumerate().rev().filter(|(_, k)| k.iter().all(|s| *s == 0)).map(|(i, _)| erste + i as u8).take(fehlend.len()).collect();
    if frei.len() < fehlend.len() { return Ok(Some("keys")); }
    for (c, s) in frei.iter().zip(&fehlend) {
        x.c.change_keyboard_mapping(1, *c, je as u8, &vec![*s; je])?.check()?;
        wo.insert(*s, (*c, false));
    }
    if !frei.is_empty() { x.c.sync()?; std::thread::sleep(Duration::from_millis(150)); }
    let (um, fest) = (code(UMSCHALT), code(FESTSTELL).filter(|_| stand & 2 != 0));
    let wechsel = |c: Option<u8>| -> Erg<()> { if let Some(c) = c { x.taste(c, true)?; x.taste(c, false)?; } Ok(()) };
    wechsel(fest)?;

    let r = (|| -> Erg<Option<&'static str>> {
        for a in acts {
            let folge: Vec<u32> = match a {
                Act::Delay(ms) => { std::thread::sleep(Duration::from_millis((*ms).min(10_000))); continue; }
                Act::Key(k) => vec![steuer(*k)],
                Act::Text(t) => t.chars().map(zeichen).collect(),
            };
            for s in folge {
                if x.vorn()? != ziel { return Ok(Some("focus")); }
                let (c, gross) = wo[&s];
                let um = um.filter(|_| gross);
                if let Some(u) = um { x.taste(u, true)?; }
                let r = x.taste(c, true).and_then(|_| x.taste(c, false));
                if let Some(u) = um { x.taste(u, false)?; }
                r?;
                std::thread::sleep(Duration::from_millis(6));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(None)
    })();
    // Immer zurückstellen. Die Programme lesen die Belegung erst beim Verarbeiten, deshalb kurz warten.
    let _ = wechsel(fest);
    if !frei.is_empty() {
        std::thread::sleep(Duration::from_millis(300));
        for c in &frei { let _ = x.c.change_keyboard_mapping(1, *c, je as u8, &vec![0; je]); }
    }
    let _ = x.c.sync();
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Echtes Fenster auf einem X-Server (im Bauablauf Xvfb): Kommt an, was getippt wurde, auch „ñ“, „€“ und „{“?
    #[test]
    fn tippt_in_fenster() {
        if !verfuegbar() { return; }
        let x = X::neu().unwrap();
        let w = x.c.generate_id().unwrap();
        x.c.create_window(0, w, x.wurzel, 0, 0, 200, 50, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().event_mask(EventMask::KEY_PRESS | EventMask::EXPOSURE)).unwrap();
        x.c.change_property8(PropMode::REPLACE, w, AtomEnum::WM_NAME, AtomEnum::STRING, b"Probe").unwrap();
        x.c.map_window(w).unwrap();
        x.c.sync().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        x.c.set_input_focus(InputFocus::PARENT, w, x11rb::CURRENT_TIME).unwrap();
        x.c.sync().unwrap();
        assert_eq!(window_title(w as isize), "Probe");
        let vorher = x.belegung().unwrap();
        let text = "Erika ñ€{Z}7!";
        let faden = std::thread::spawn(move || type_into(w as isize, &[Act::Text(text.into()), Act::Key(crate::tippfolge::VK_TAB_)]));
        let (mut an, ende) = (vec![], Instant::now() + Duration::from_secs(5));
        while Instant::now() < ende && an.len() < text.chars().count() + 1 {
            match x.c.poll_for_event().unwrap() {
                Some(Event::KeyPress(k)) => {
                    let (erste, je, tab) = x.belegung().unwrap();
                    let z = &tab[(k.detail - erste) as usize * je..][..je];
                    if (UMSCHALT..=0xffee).contains(&z[0]) { continue; }
                    an.push(if u16::from(k.state) & 1 != 0 { z[1] } else { z[0] });
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        assert_eq!(faden.join().unwrap(), None);
        assert_eq!(an, text.chars().map(zeichen).chain([0xff09]).collect::<Vec<_>>());
        assert_eq!(x.belegung().unwrap().2, vorher.2, "Belegung nicht zurückgestellt");
        // Fremdes Fenster vorn: kein Zeichen
        assert_eq!(type_into(x.wurzel as isize, &[Act::Text("geheim".into())]).as_deref(), Some("focus"));
    }
}

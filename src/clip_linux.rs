//! Zwischenablage unter Linux. Der Text lebt im Programm, das ihn anbietet: Die Verbindung bleibt deshalb offen.
//!
//! „Bis zum ersten Einfügen“: Unter X11 gehört die Auswahl einem eigenen unsichtbaren Fenster, das den Text genau
//! einmal liefert; unter Wayland übernimmt das wl-clipboard-rs (wo der Desktop es zulässt, sonst gilt nur die Frist).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

static ABLAGE: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
static DONE: AtomicBool = AtomicBool::new(false);
/// Nummer der gültigen Kopie; ältere Fäden hören auf.
static LAUF: AtomicU64 = AtomicU64::new(0);

/// Auf die offene Zwischenablage zugreifen.
pub fn mit<T>(f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> Result<T, arboard::Error> {
    let mut a = ABLAGE.lock().unwrap();
    if a.is_none() { *a = Some(arboard::Clipboard::new()?); }
    f(a.as_mut().unwrap())
}

/// Text setzen; Programme, die den Verlauf der Zwischenablage führen, werden um Auslassung gebeten.
pub fn setzen(text: &str) -> Result<(), arboard::Error> {
    use arboard::SetExtLinux;
    LAUF.fetch_add(1, Ordering::SeqCst);
    mit(|c| c.set().exclude_from_history().text(text.to_string()))
}

pub fn copy_once(text: &str) -> bool {
    DONE.store(false, Ordering::SeqCst);
    let nr = LAUF.fetch_add(1, Ordering::SeqCst) + 1;
    let text = text.to_string();
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        use wl_clipboard_rs::copy::{MimeType, Options, ServeRequests, Source};
        let mut o = Options::new();
        o.serve_requests(ServeRequests::Only(1)).foreground(true).sensitive(true);
        let Ok(p) = o.prepare_copy(Source::Bytes(text.into_bytes().into()), MimeType::Text) else { return false };
        std::thread::spawn(move || { let _ = p.serve(); if LAUF.load(Ordering::SeqCst) == nr { DONE.store(true, Ordering::SeqCst); } });
        return true;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let gelaufen = anbieten(nr, &text, &tx).unwrap_or(false);
        if gelaufen && LAUF.load(Ordering::SeqCst) == nr { DONE.store(true, Ordering::SeqCst); }
    });
    rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
}

/// Auswahl übernehmen und den Text einmal liefern. `true` = eingefügt oder von einer fremden Kopie ersetzt.
fn anbieten(nr: u64, text: &str, bereit: &std::sync::mpsc::Sender<bool>) -> Result<bool, Box<dyn std::error::Error>> {
    let (c, n) = x11rb::connect(None)?;
    let atom = |s: &str| -> Result<Atom, Box<dyn std::error::Error>> { Ok(c.intern_atom(false, s.as_bytes())?.reply()?.atom) };
    let (ablage, ziele, utf8, klar) = (atom("CLIPBOARD")?, atom("TARGETS")?, atom("UTF8_STRING")?, atom("text/plain;charset=utf-8")?);
    let (geheim, zeit) = (atom("x-kde-passwordManagerHint")?, atom("TIMESTAMP")?);
    let w = c.generate_id()?;
    c.create_window(0, w, c.setup().roots[n].root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())?;
    c.set_selection_owner(w, ablage, x11rb::CURRENT_TIME)?;
    if c.get_selection_owner(ablage)?.reply()?.owner != w { return Ok(false); }
    let _ = bereit.send(true);
    let mut ende: Option<Instant> = None;
    loop {
        if LAUF.load(Ordering::SeqCst) != nr { return Ok(false); }   // beim Trennen verschwindet die Auswahl
        // Manche Programme fragen beim Einfügen mehrmals: kurz danach erst schließen.
        if ende.is_some_and(|e| Instant::now() > e) { return Ok(true); }
        match c.poll_for_event()? {
            Some(Event::SelectionClear(_)) => return Ok(true),
            Some(Event::SelectionRequest(r)) => {
                let p = if r.property == 0 { r.target } else { r.property };
                let mut ok = true;
                if r.target == ziele { c.change_property32(PropMode::REPLACE, r.requestor, p, AtomEnum::ATOM, &[ziele, utf8, klar, AtomEnum::STRING.into(), geheim, zeit])?; }
                else if r.target == geheim { c.change_property8(PropMode::REPLACE, r.requestor, p, AtomEnum::STRING, b"secret")?; }
                else if r.target == zeit { c.change_property32(PropMode::REPLACE, r.requestor, p, AtomEnum::INTEGER, &[x11rb::CURRENT_TIME])?; }
                else if [utf8, klar, AtomEnum::STRING.into()].contains(&r.target) {
                    c.change_property8(PropMode::REPLACE, r.requestor, p, r.target, text.as_bytes())?;
                    ende.get_or_insert(Instant::now() + Duration::from_millis(1500));
                } else { ok = false; }
                let e = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor, selection: r.selection, target: r.target, property: if ok { p } else { 0 } };
                c.send_event(false, r.requestor, EventMask::NO_EVENT, e)?;
                c.flush()?;
            }
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(15)),
        }
    }
}

pub fn forget() {
    LAUF.fetch_add(1, Ordering::SeqCst);
    if std::env::var_os("WAYLAND_DISPLAY").is_some() { let _ = wl_clipboard_rs::copy::clear(wl_clipboard_rs::copy::ClipboardType::Regular, wl_clipboard_rs::copy::Seat::All); }
}

pub fn take_done() -> bool { DONE.swap(false, Ordering::SeqCst) }

/// Bild in der Zwischenablage (Bildschirmausschnitt mit QR-Code) als Graustufen: (Pixel, Breite, Höhe).
pub fn image_gray() -> Option<(Vec<u8>, usize, usize)> {
    let b = mit(|c| c.get_image()).ok()?;
    let g = b.bytes.chunks_exact(4).map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8).collect();
    Some((g, b.width, b.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Auf einem X-Server: einmal einfügen klappt, danach ist die Zwischenablage leer; Vergessen leert sofort.
    #[test]
    fn nur_einmal_einfuegen() {
        if !crate::autotype_linux::verfuegbar() { return; }
        let lesen = || arboard::Clipboard::new().unwrap().get_text().ok();
        setzen("Dauerhaft").unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(lesen().as_deref(), Some("Dauerhaft"));
        assert!(copy_once("Einmalig ñ€"));
        assert!(!take_done());
        assert_eq!(lesen().as_deref(), Some("Einmalig ñ€"));
        std::thread::sleep(Duration::from_millis(1900));
        assert!(take_done());
        assert_eq!(lesen(), None);
        assert!(copy_once("Zweites"));
        forget();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(lesen(), None);
    }
}

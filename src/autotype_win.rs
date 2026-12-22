//! Auto-Type unter Windows: globales Tastenkürzel Strg+Alt+A (wie KeePass) und Eintippen per SendInput.
//!
//! Getippt wird nur, solange das Zielfenster vorn bleibt: Wechselt der Fokus mitten in der Folge, bricht
//! Cardfold ab, damit ein Passwort nie in einem fremden Fenster landet.

#![allow(unsafe_op_in_unsafe_fn)]

use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::core::BOOL;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetMessageW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
    MSG, SW_RESTORE, WM_HOTKEY,
};

/// Ein Schritt der Tippfolge.
#[derive(Clone, Debug, PartialEq)]
pub enum Act { Text(String), Key(u16), Delay(u64) }

pub const VK_TAB_: u16 = VK_TAB;
pub const VK_ENTER_: u16 = VK_RETURN;
pub const VK_SPACE_: u16 = VK_SPACE;

/// Titel eines Fensters.
pub fn window_title(h: isize) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h as HWND, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Gehört das Fenster zu Cardfold selbst?
pub fn is_own_window(h: isize) -> bool {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h as HWND, &mut pid); pid == GetCurrentProcessId() }
}

/// Cardfold-Fenster wiederherstellen und nach vorn holen (nach dem Tastenkürzel erlaubt Windows das).
pub fn raise_own() {
    unsafe extern "system" fn cb(h: HWND, _l: LPARAM) -> BOOL {
        if IsWindowVisible(h) != 0 && is_own_window(h as isize) && !window_title(h as isize).is_empty() {
            if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); }
            SetForegroundWindow(h);
            return 0;
        }
        1
    }
    unsafe { EnumWindows(Some(cb), 0); }
}

pub fn foreground() -> isize { unsafe { GetForegroundWindow() as isize } }

/// Startet einen eigenen Faden mit Nachrichtenschleife für Strg+Alt+A. [on_hotkey] bekommt das Vordergrundfenster.
/// Liefert false, wenn das Kürzel schon vergeben ist (z. B. KeePassXC läuft).
pub fn start_hotkey(on_hotkey: impl Fn(isize) + Send + 'static) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let ok = RegisterHotKey(std::ptr::null_mut(), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, b'A' as u32) != 0;
        let _ = tx.send(ok);
        if !ok { return; }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY { on_hotkey(GetForegroundWindow() as isize); }
        }
    });
    rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
}

fn key_down(vk: i32) -> bool { unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 } }

fn send(inputs: &[INPUT]) { unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32); } }

fn kb(vk: VIRTUAL_KEY, scan: u16, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

/// Tippt die Folge in [target] (im eigenen Faden aufrufen). Fehlertext oder None.
pub fn type_into(target: isize, acts: &[Act]) -> Option<String> {
    // erst warten, bis Strg/Alt/Umschalt/Windows losgelassen sind (sonst entstehen Tastenkürzel)
    let t0 = Instant::now();
    while [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| key_down(*k as i32)) {
        if t0.elapsed() > Duration::from_secs(5) { return Some("modifiers".into()); }
        std::thread::sleep(Duration::from_millis(20));
    }
    unsafe { if GetForegroundWindow() as isize != target { SetForegroundWindow(target as HWND); } }
    std::thread::sleep(Duration::from_millis(80));
    for a in acts {
        if foreground() != target { return Some("focus".into()); }
        match a {
            Act::Delay(ms) => std::thread::sleep(Duration::from_millis((*ms).min(10_000))),
            Act::Key(vk) => { send(&[kb(*vk, 0, 0), kb(*vk, 0, KEYEVENTF_KEYUP)]); std::thread::sleep(Duration::from_millis(25)); }
            Act::Text(t) => {
                for u in t.encode_utf16() {
                    send(&[kb(0, u, KEYEVENTF_UNICODE), kb(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
        }
    }
    None
}

/// Tippfolge aus einer KeePass-Sequenz wie „{USERNAME}{TAB}{PASSWORD}{ENTER}“.
pub fn parse(seq: &str, field: impl Fn(&str) -> String) -> Vec<Act> {
    let mut out: Vec<Act> = vec![];
    let push_text = |out: &mut Vec<Act>, s: &str| {
        if s.is_empty() { return; }
        if let Some(Act::Text(t)) = out.last_mut() { t.push_str(s); } else { out.push(Act::Text(s.to_string())); }
    };
    let mut rest = seq;
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('{') {
            // {{} und {}} sind wörtliche Klammern
            if let Some(r) = stripped.strip_prefix("{}") { push_text(&mut out, "{"); rest = r; continue; }
            if let Some(r) = stripped.strip_prefix("}}") { push_text(&mut out, "}"); rest = r; continue; }
            let Some(end) = stripped.find('}') else { push_text(&mut out, rest); break };
            let tok = &stripped[..end];
            rest = &stripped[end + 1..];
            let up = tok.to_uppercase();
            let (name, arg) = match up.split_once([' ', '=']) { Some((a, b)) => (a.to_string(), b.trim().to_string()), None => (up.clone(), String::new()) };
            let times = arg.parse::<usize>().unwrap_or(1).clamp(1, 50);
            match name.as_str() {
                "TAB" => for _ in 0..times { out.push(Act::Key(VK_TAB_)) },
                "ENTER" => for _ in 0..times { out.push(Act::Key(VK_ENTER_)) },
                "SPACE" => for _ in 0..times { out.push(Act::Key(VK_SPACE_)) },
                "DELAY" => out.push(Act::Delay(arg.parse().unwrap_or(0))),
                "USERNAME" => push_text(&mut out, &field("UserName")),
                "PASSWORD" => push_text(&mut out, &field("Password")),
                "URL" => push_text(&mut out, &field("URL")),
                "TITLE" => push_text(&mut out, &field("Title")),
                "NOTES" => push_text(&mut out, &field("Notes")),
                // Zwei-Faktor-Code: {TOTP} (KeePassXC) bzw. {TIMEOTP} (KeePass 2)
                "TOTP" | "TIMEOTP" => push_text(&mut out, &field(crate::totp::CODE_FIELD)),
                _ if up.starts_with("S:") => push_text(&mut out, &field(&tok[2..])),
                // Feldverweis direkt in der Sequenz: als ganzer Platzhalter an den Aufrufer
                _ if up.starts_with("REF:") => push_text(&mut out, &field(&format!("{{{tok}}}"))),
                _ => {} // Unbekanntes überspringen statt Unsinn zu tippen
            }
        } else if let Some(r) = rest.strip_prefix('~') {
            out.push(Act::Key(VK_ENTER_)); rest = r;
        } else {
            let n = rest.find(['{', '~']).unwrap_or(rest.len());
            push_text(&mut out, &rest[..n]);
            rest = &rest[n..];
        }
    }
    out
}

/// Fenstertitel passt zu einem Muster mit * als Platzhalter (ohne Groß-/Kleinschreibung).
pub fn wildcard(pattern: &str, title: &str) -> bool {
    let (p, t) = (pattern.to_lowercase(), title.to_lowercase());
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 { return p == t; }
    let mut pos = 0;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() { continue; }
        match t[pos..].find(part) {
            Some(f) => { if i == 0 && f != 0 { return false; } pos += f + part.len(); }
            None => return false,
        }
    }
    parts.last().is_some_and(|l| l.is_empty() || t.ends_with(l))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sequenz() {
        let f = |k: &str| match k { "UserName" => "erika".into(), "Password" => "p{w}".into(), _ => String::new() };
        assert_eq!(parse("{USERNAME}{TAB}{PASSWORD}{ENTER}", f), vec![Act::Text("erika".into()), Act::Key(VK_TAB_), Act::Text("p{w}".into()), Act::Key(VK_ENTER_)]);
        assert_eq!(parse("a{{}b{}}~{DELAY 200}", |_| String::new()), vec![Act::Text("a{b}".into()), Act::Key(VK_ENTER_), Act::Delay(200)]);
        let z = |k: &str| if k == crate::totp::CODE_FIELD { "123456".into() } else { String::new() };
        assert_eq!(parse("{TOTP}{ENTER}", z), vec![Act::Text("123456".into()), Act::Key(VK_ENTER_)]);
        assert_eq!(parse("{TimeOtp}", z), vec![Act::Text("123456".into())]);
        assert!(wildcard("*Amazon*", "Anmelden – Amazon.de – Mozilla Firefox"));
        assert!(!wildcard("Amazon*", "Anmelden – Amazon.de"));
    }
}

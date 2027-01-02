//! Auto-Type unter Windows: globales Tastenkürzel Strg+Alt+A (wie KeePass) und Eintippen per SendInput.
//!
//! Getippt wird nur, solange das Zielfenster vorn bleibt: Wechselt der Fokus mitten in der Folge, bricht
//! Cardfold ab, damit ein Passwort nie in einem fremden Fenster landet.

#![allow(unsafe_op_in_unsafe_fn)]

use crate::tippfolge::Act;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::core::BOOL;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetMessageW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
    MSG, SW_RESTORE, WM_HOTKEY,
};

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

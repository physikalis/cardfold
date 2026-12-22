//! „Bis zum ersten Einfügen“ unter Windows: verzögerte Bereitstellung der Zwischenablage.
//!
//! Cardfold legt nur eine Ankündigung (CF_UNICODETEXT ohne Daten) in die Zwischenablage. Erst wenn ein Programm
//! einfügt, fragt Windows über WM_RENDERFORMAT nach dem Text; Cardfold liefert ihn und leert die Zwischenablage
//! kurz danach. Zusätzlich wird die Kopie vom Windows-Verlauf und vom Cloud-Abgleich ausgeschlossen – sonst würde
//! der Verlauf den Text sofort abholen und damit das „erste Einfügen“ vorwegnehmen.

#![allow(unsafe_op_in_unsafe_fn)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardOwner, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer, PostMessageW, RegisterClassW, SetTimer,
    HWND_MESSAGE, MSG, WM_APP, WM_DESTROYCLIPBOARD, WM_RENDERALLFORMATS, WM_RENDERFORMAT, WM_TIMER, WNDCLASSW,
};

const CF_UNICODETEXT: u32 = 13;
const MSG_COPY: u32 = WM_APP + 1;
const MSG_FORGET: u32 = WM_APP + 2;
const TIMER_CLEAR: usize = 1;
/// So lange nach der ersten Abfrage bleibt der Text liegen (manche Programme fragen beim Einfügen mehrmals).
const CLEAR_AFTER_MS: u32 = 1500;

static HWND_PTR: AtomicUsize = AtomicUsize::new(0);
static PENDING: Mutex<Option<Vec<u16>>> = Mutex::new(None);
/// Neue Kopie, die das Fenster beim nächsten MSG_COPY übernimmt (EmptyClipboard räumt vorher die alte ab).
static NEXT: Mutex<Option<Vec<u16>>> = Mutex::new(None);
/// Wurde unsere Kopie eingefügt und geleert oder von einer fremden Kopie ersetzt? (fürs Ausblenden des Hinweises)
static DONE: AtomicBool = AtomicBool::new(false);

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

fn hwnd() -> HWND {
    static START: OnceLock<()> = OnceLock::new();
    START.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let class = wide("CardfoldClipOnce");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(wnd_proc);
            wc.hInstance = GetModuleHandleW(std::ptr::null());
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let h = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), wc.hInstance, std::ptr::null());
            HWND_PTR.store(h as usize, Ordering::SeqCst);
            let _ = tx.send(());
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 { DispatchMessageW(&msg); }
        });
        let _ = rx.recv();
    });
    HWND_PTR.load(Ordering::SeqCst) as HWND
}

/// Text bis zum ersten Einfügen bereitstellen.
pub fn copy_once(text: &str) -> bool {
    let h = hwnd();
    if h.is_null() { return false; }
    *NEXT.lock().unwrap() = Some(text.encode_utf16().chain(std::iter::once(0)).collect());
    unsafe { PostMessageW(h, MSG_COPY, 0, 0) != 0 }
}

/// Eigene Kopie sofort entfernen (Zeit abgelaufen oder „Vergessen“).
pub fn forget() {
    let h = HWND_PTR.load(Ordering::SeqCst) as HWND;
    if !h.is_null() { unsafe { PostMessageW(h, MSG_FORGET, 0, 0); } }
}

/// Einmal abfragen, ob die Kopie inzwischen eingefügt/ersetzt wurde.
pub fn take_done() -> bool { DONE.swap(false, Ordering::SeqCst) }

/// Bild in der Zwischenablage (z. B. Bildschirmausschnitt mit QR-Code) als Graustufen: (Pixel, Breite, Höhe).
/// Gelesen wird das Format CF_DIB mit 24 oder 32 Bit je Pixel; alles andere liefert `None`.
pub fn image_gray() -> Option<(Vec<u8>, usize, usize)> {
    use windows_sys::Win32::System::DataExchange::{GetClipboardData, IsClipboardFormatAvailable};
    use windows_sys::Win32::System::Memory::GlobalSize;
    const CF_DIB: u32 = 8;
    unsafe {
        if IsClipboardFormatAvailable(CF_DIB) == 0 || !open(std::ptr::null_mut()) { return None; }
        let h = GetClipboardData(CF_DIB);
        let bytes = if h.is_null() { None } else {
            let p = GlobalLock(h) as *const u8;
            let r = (!p.is_null()).then(|| std::slice::from_raw_parts(p, GlobalSize(h)).to_vec());
            if !p.is_null() { GlobalUnlock(h); }
            r
        };
        CloseClipboard();
        dib_gray(&bytes?)
    }
}

/// Geräteunabhängige Bitmap (BITMAPINFOHEADER + Pixel) in Graustufen umrechnen.
fn dib_gray(b: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
    let u32_at = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let hsize = u32_at(0)? as usize;
    let w = u32_at(4)? as i32;
    let hgt = u32_at(8)? as i32;
    let bpp = b.get(14..16).map(|x| u16::from_le_bytes([x[0], x[1]]))? as usize;
    let comp = u32_at(16)?;
    if w <= 0 || hgt == 0 || !(bpp == 24 || bpp == 32) || !(comp == 0 || comp == 3) { return None; }
    let (w, h) = (w as usize, hgt.unsigned_abs() as usize);
    if w > 20000 || h > 20000 { return None; }
    let masks = if comp == 3 && hsize == 40 { 12 } else { 0 };
    let start = hsize + masks;
    let stride = (w * bpp / 8 + 3) & !3;
    if b.len() < start + stride * h { return None; }
    let mut gray = vec![0u8; w * h];
    for y in 0..h {
        // Positive Höhe: Zeilen von unten nach oben
        let row = if hgt > 0 { h - 1 - y } else { y };
        let line = &b[start + row * stride..];
        for x in 0..w {
            let px = &line[x * bpp / 8..];
            let (bl, g, r) = (px[0] as u32, px[1] as u32, px[2] as u32);
            gray[y * w + x] = ((r * 77 + g * 150 + bl * 29) >> 8) as u8;
        }
    }
    Some((gray, w, h))
}

unsafe fn open(h: HWND) -> bool {
    for _ in 0..10 {
        if OpenClipboard(h) != 0 { return true; }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

unsafe fn global(bytes: &[u8]) -> *mut core::ffi::c_void {
    let g = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
    if g.is_null() { return g; }
    let p = GlobalLock(g) as *mut u8;
    if !p.is_null() { std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len()); GlobalUnlock(g); }
    g
}

unsafe fn clear_if_ours(h: HWND) {
    if GetClipboardOwner() == h && open(h) { EmptyClipboard(); CloseClipboard(); }
    *PENDING.lock().unwrap() = None;
}

unsafe extern "system" fn wnd_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        MSG_COPY => {
            KillTimer(h, TIMER_CLEAR);
            if open(h) {
                EmptyClipboard();
                *PENDING.lock().unwrap() = NEXT.lock().unwrap().take();
                DONE.store(false, Ordering::SeqCst);
                SetClipboardData(CF_UNICODETEXT, std::ptr::null_mut());
                // Vom Windows-Verlauf, Cloud-Abgleich und Zwischenablage-Programmen ausnehmen.
                let zero = 0u32.to_le_bytes();
                SetClipboardData(RegisterClipboardFormatW(wide("ExcludeClipboardContentFromMonitorProcessing").as_ptr()), global(&zero));
                SetClipboardData(RegisterClipboardFormatW(wide("CanIncludeInClipboardHistory").as_ptr()), global(&zero));
                SetClipboardData(RegisterClipboardFormatW(wide("CanUploadToCloudClipboard").as_ptr()), global(&zero));
                CloseClipboard();
            }
            0
        }
        MSG_FORGET => { KillTimer(h, TIMER_CLEAR); clear_if_ours(h); 0 }
        WM_RENDERFORMAT => {
            if wp as u32 == CF_UNICODETEXT {
                let text = PENDING.lock().unwrap().clone();
                if let Some(t) = text {
                    let bytes: Vec<u8> = t.iter().flat_map(|c| c.to_le_bytes()).collect();
                    SetClipboardData(CF_UNICODETEXT, global(&bytes));
                    // Kurz danach leeren: das erste Einfügen ist erledigt.
                    SetTimer(h, TIMER_CLEAR, CLEAR_AFTER_MS, None);
                }
            }
            0
        }
        WM_TIMER if wp == TIMER_CLEAR => {
            KillTimer(h, TIMER_CLEAR);
            clear_if_ours(h);
            DONE.store(true, Ordering::SeqCst);
            0
        }
        // Programmende: nichts mehr ausliefern, Ankündigung entfernen.
        WM_RENDERALLFORMATS => { if open(h) { EmptyClipboard(); CloseClipboard(); } *PENDING.lock().unwrap() = None; 0 }
        // Jemand anderes hat kopiert (oder wir haben geleert): unsere Kopie ist weg.
        WM_DESTROYCLIPBOARD => {
            if PENDING.lock().unwrap().take().is_some() { DONE.store(true, Ordering::SeqCst); }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

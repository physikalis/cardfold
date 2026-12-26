//! iPhone/iPad: Eigenschaften der Bildschirmtastatur für das Eingabefeld von winit.
//!
//! winit 0.30 übergeht auf iOS den Eingabezweck (`set_ime_purpose` ist dort ohne Wirkung), seine Ansicht
//! `WinitUIView` meldet UIKit also nur die Grundeinstellungen: Buchstabentastatur, Großschreibung am
//! Satzanfang, Autokorrektur und „intelligente“ Anführungszeichen. Für einen Passwortmanager ist das falsch
//! (aus „test1234“ würde „Test1234“). Deshalb hängt dieses Modul der Klasse zur Laufzeit die passenden
//! Antworten aus dem Protokoll UITextInputTraits an: keine Großschreibung, keine Korrektur, keine
//! Ersetzungen, und für Ziffernfelder (Kartennummer, Datum, Kopplungscode) den Ziffernblock.

use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::WinitWindowAccessor;
use slint::ComponentHandle;

/// Hat gerade ein Ziffernfeld den Fokus?
static ZIFFERN: AtomicBool = AtomicBool::new(false);
/// Sind die Methoden angehängt? (Bis dahin versucht jeder Aufruf es erneut.)
static FERTIG: AtomicBool = AtomicBool::new(false);

#[link(name = "objc", kind = "dylib")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn class_addMethod(cls: *mut c_void, sel: *mut c_void, imp: *const c_void, types: *const c_char) -> bool;
    fn objc_msgSend();
}

// Werte aus UIKit (UITextInputTraits): UIKeyboardTypeDefault = 0, UIKeyboardTypeNumberPad = 4;
// …TypeNo = 1 bei Autokorrektur, Rechtschreibprüfung und den „Smart“-Ersetzungen; Großschreibung None = 0.
extern "C" fn tastaturart(_this: *mut c_void, _cmd: *mut c_void) -> isize { if ZIFFERN.load(Ordering::Relaxed) { 4 } else { 0 } }
extern "C" fn nein(_this: *mut c_void, _cmd: *mut c_void) -> isize { 1 }
extern "C" fn keine(_this: *mut c_void, _cmd: *mut c_void) -> isize { 0 }

/// Methoden einmalig an `WinitUIView` anhängen (die Klasse gibt es erst, wenn winit das Fenster angelegt hat).
fn einrichten() {
    if FERTIG.load(Ordering::Relaxed) { return; }
    unsafe {
        let klasse = objc_getClass(c"WinitUIView".as_ptr());
        if klasse.is_null() { log::warn!("WinitUIView noch nicht da: Tastatureinstellungen später"); return; }
        FERTIG.store(true, Ordering::Relaxed);
        let typ = c"q@:".as_ptr();
        let neu = |name: &std::ffi::CStr, f: extern "C" fn(*mut c_void, *mut c_void) -> isize| {
            class_addMethod(klasse, sel_registerName(name.as_ptr()), f as *const c_void, typ);
        };
        neu(c"keyboardType", tastaturart);
        neu(c"autocapitalizationType", keine);
        neu(c"autocorrectionType", nein);
        neu(c"spellCheckingType", nein);
        neu(c"smartQuotesType", nein);
        neu(c"smartDashesType", nein);
        neu(c"smartInsertDeleteType", nein);
    }
}

/// Beim Start (nach dem Anlegen des Fensters) aufrufen.
pub fn start(w: &crate::AppWindow) {
    let ww = w.as_weak();
    // winit legt seine Ansicht erst in der laufenden Ereignisschleife an.
    slint::Timer::single_shot(std::time::Duration::from_millis(50), move || {
        einrichten();
        if let Some(w) = ww.upgrade() { neu_laden(&w); }
    });
}

/// Ein Eingabefeld hat den Fokus bekommen oder verloren; `ziffern` = es erwartet nur Ziffern.
pub fn ziffern(w: &crate::AppWindow, ziffern: bool) {
    einrichten();
    if ZIFFERN.swap(ziffern, Ordering::Relaxed) != ziffern { neu_laden(w); }
}

/// UIKit liest die Eigenschaften nur beim Öffnen der Tastatur; `reloadInputViews` lässt sie neu lesen.
fn neu_laden(w: &crate::AppWindow) {
    let ansicht = w.window().with_winit_window(|ww| match ww.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::UiKit(h)) => Some(h.ui_view.as_ptr()),
        _ => None,
    }).flatten();
    let Some(ansicht) = ansicht else { return };
    unsafe {
        let senden: extern "C" fn(*mut c_void, *mut c_void) = std::mem::transmute(objc_msgSend as *const ());
        senden(ansicht, sel_registerName(c"reloadInputViews".as_ptr()));
    }
}

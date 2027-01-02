//! Ein Cardfold je Datenordner. Ein zweiter Start (Symbol, „Öffnen mit“) holt das vorhandene Fenster nach vorn und
//! reicht die angeklickte Tresordatei weiter; zwei Fenster würden sich Einstellungen und Browser-Anschluss überschreiben.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static ENDE: AtomicBool = AtomicBool::new(false);

/// Dieses Programm endet gerade: keine weiteren Starts annehmen, der nächste wartet und öffnet selbst.
pub fn ende() { ENDE.store(true, Ordering::SeqCst); }

/// `false`: Ein laufendes Cardfold hat übernommen, dieses hier soll enden.
/// Sonst gilt dieses als das eine; `ruf` bekommt spätere Starts mit ihrer Datei.
pub fn anmelden(ordner: &Path, datei: Option<&Path>, ruf: impl Fn(Option<PathBuf>) + Send + 'static) -> bool {
    let _ = std::fs::create_dir_all(ordner);
    plattform::anmelden(ordner, datei, ruf)
}

#[cfg(windows)]
mod plattform {
    use super::*;
    use sha2::Digest;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

    pub fn anmelden(ordner: &Path, datei: Option<&Path>, ruf: impl Fn(Option<PathBuf>) + Send + 'static) -> bool {
        let h = crate::browser::hex(&sha2::Sha256::digest(ordner.to_string_lossy().to_lowercase().as_bytes())[..8]);
        let name = |teil: &str| format!("Local\\Cardfold-{h}-{teil}\0").encode_utf16().collect::<Vec<u16>>();
        let ereignis = |teil: &str| unsafe { CreateEventW(std::ptr::null(), 0, 0, name(teil).as_ptr()) };
        let (an, da, zettel) = (ereignis("ruf"), ereignis("da"), ordner.join("oeffnen.txt"));
        // Endet das andere gerade, antwortet es nicht mehr: bis zu 20 s auf sein Ende warten.
        for _ in 0..12 {
            let m = unsafe { CreateMutexW(std::ptr::null(), 0, name("einmal").as_ptr()) };
            if m.is_null() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS { break; } // Mutex bleibt bis zum Programmende offen
            match datei { Some(d) => { let _ = std::fs::write(&zettel, d.to_string_lossy().as_bytes()); } None => { let _ = std::fs::remove_file(&zettel); } }
            let uebernommen = unsafe { AllowSetForegroundWindow(ASFW_ANY); SetEvent(an); WaitForSingleObject(da, 1500) == WAIT_OBJECT_0 };
            unsafe { CloseHandle(m) };
            if uebernommen { return false; }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let (an, da) = (an as isize, da as isize);
        std::thread::spawn(move || loop {
            if unsafe { WaitForSingleObject(an as HANDLE, INFINITE) } != WAIT_OBJECT_0 || ENDE.load(Ordering::SeqCst) { return; }
            let p = std::fs::read_to_string(&zettel).ok().map(PathBuf::from);
            let _ = std::fs::remove_file(&zettel);
            unsafe { SetEvent(da as HANDLE) };
            ruf(p);
        });
        true
    }
}

#[cfg(unix)]
mod plattform {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::time::Duration;

    pub fn anmelden(ordner: &Path, datei: Option<&Path>, ruf: impl Fn(Option<PathBuf>) + Send + 'static) -> bool {
        let ort = ordner.join("cardfold.sock");
        for _ in 0..12 {
            let Ok(mut s) = UnixStream::connect(&ort) else { break };
            let _ = s.set_read_timeout(Some(Duration::from_millis(1500)));
            let _ = s.write_all(datei.map(|d| d.as_os_str().as_bytes()).unwrap_or_default());
            let _ = s.shutdown(std::net::Shutdown::Write);
            if s.read_exact(&mut [0u8; 1]).is_ok() { return false; }
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = std::fs::remove_file(&ort);
        let Ok(l) = UnixListener::bind(&ort) else { return true };
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                if ENDE.load(Ordering::SeqCst) { return; }
                let mut b = vec![];
                if s.set_read_timeout(Some(Duration::from_secs(1))).is_err() || s.read_to_end(&mut b).is_err() || s.write_all(b"j").is_err() { continue; }
                ruf((!b.is_empty()).then(|| std::ffi::OsString::from_vec(b).into()));
            }
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Der zweite Start übergibt seine Datei (auch mit Umlauten) und endet; ein anderer Datenordner stört nicht.
    #[test]
    fn zweiter_start_uebergibt() {
        let d = std::env::temp_dir().join(format!("cardfold-instanz-{}", std::process::id()));
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(anmelden(&d.join("a"), None, move |p| tx.send(p).unwrap()));
        let datei = Path::new("Müll & Söhne.kdbx");
        assert!(!anmelden(&d.join("a"), Some(datei), |_| {}));
        assert_eq!(rx.recv().unwrap().as_deref(), Some(datei));
        assert!(!anmelden(&d.join("a"), None, |_| {}));
        assert_eq!(rx.recv().unwrap(), None);
        assert!(anmelden(&d.join("b"), None, |_| {}));
        let _ = std::fs::remove_dir_all(d);
    }
}

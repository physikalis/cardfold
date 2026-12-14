//! Windows Hello: Hauptpasswort mit einem Schlüssel im Sicherheitschip (TPM) schützen.
//!
//! Wie KeePassXC: Windows legt unter dem Namen „Cardfold“ ein Schlüsselpaar an, dessen privater Teil
//! das Gerät nie verlässt und nur nach Hello (Finger, Gesicht oder Windows-PIN) unterschreibt.
//! Je Tresor gibt es eine zufällige Aufgabe (32 Byte). Ihre Unterschrift (RSA, deterministisch)
//! ergibt über BLAKE2s den Schlüssel, mit dem das Hauptpasswort (ChaCha20-Poly1305) verschlüsselt
//! in `%APPDATA%\Cardfold\hello.json` liegt. Ohne TPM-Schlüssel ist die Datei wertlos.
#![allow(dead_code)]

use base64::Engine as _;
use blake2::{Blake2s256, Digest};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use std::path::{Path, PathBuf};
use windows::core::HSTRING;
use windows::Security::Credentials::{KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus};
use windows::Security::Cryptography::CryptographicBuffer;

const NAME: &str = "Cardfold";
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

fn file() -> PathBuf { crate::datenort::config_dir().join("hello.json") }

/// Schlüsselpaar aus Windows entfernen (nur beim Deinstallieren).
pub fn delete_key() -> bool {
    KeyCredentialManager::DeleteAsync(&HSTRING::from(NAME)).and_then(|op| op.join()).is_ok()
}

fn key_of(p: &Path) -> String { p.to_string_lossy().to_lowercase() }

fn load() -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(file()).ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

fn store(m: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let f = file();
    if let Some(d) = f.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    std::fs::write(&f, serde_json::Value::Object(m.clone()).to_string()).map_err(|e| e.to_string())
}

/// Kann dieses Gerät Windows Hello (eingerichtet, mit Schlüsselspeicher)?
pub fn available() -> bool {
    KeyCredentialManager::IsSupportedAsync().and_then(|op| op.join()).unwrap_or(false)
}

/// Ist Hello für diesen Tresor eingerichtet?
pub fn enabled(p: &Path) -> bool { load().contains_key(&key_of(p)) }

pub fn disable(p: &Path) {
    let mut m = load();
    if m.remove(&key_of(p)).is_some() { let _ = store(&m); }
}

/// Hello-Fenster nach vorn holen: Es erscheint sonst oft hinter der App.
/// Der Dialog gehört zum Prozess CredentialUIBroker.exe („Windows-Sicherheit“).
fn raise_dialog() {
    std::thread::spawn(|| {
        use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
        use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
        use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow};
        unsafe extern "system" fn each(h: HWND, found: LPARAM) -> i32 {
            unsafe {
                if IsWindowVisible(h) == 0 { return 1; }
                let mut pid = 0u32;
                GetWindowThreadProcessId(h, &mut pid);
                let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if p.is_null() { return 1; }
                let mut buf = [0u16; 512];
                let mut n = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n) != 0;
                CloseHandle(p);
                if ok && String::from_utf16_lossy(&buf[..n as usize]).to_lowercase().ends_with("credentialuibroker.exe") {
                    SetForegroundWindow(h);
                    *(found as *mut bool) = true;
                    return 0;
                }
                1
            }
        }
        for _ in 0..60 {
            let mut found = false;
            unsafe { EnumWindows(Some(each), &mut found as *mut bool as LPARAM); }
            if found { return; }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

fn status_text(s: KeyCredentialStatus) -> String {
    match s {
        KeyCredentialStatus::UserCanceled => "abgebrochen".into(),
        KeyCredentialStatus::NotFound => "kein Hello-Schlüssel vorhanden".into(),
        KeyCredentialStatus::UserPrefersPassword => "Passwort gewählt".into(),
        KeyCredentialStatus::SecurityDeviceLocked => "Sicherheitschip gesperrt".into(),
        _ => "nicht möglich".into(),
    }
}

/// Unterschrift der Aufgabe → 32-Byte-Schlüssel. `create`: Schlüsselpaar bei Bedarf anlegen.
fn derive(challenge: &[u8], create: bool) -> Result<[u8; 32], String> {
    let name = HSTRING::from(NAME);
    raise_dialog();
    let mut r = KeyCredentialManager::OpenAsync(&name).and_then(|o| o.join()).map_err(|e| e.message().to_string())?;
    if r.Status().map_err(|e| e.message().to_string())? == KeyCredentialStatus::NotFound && create {
        raise_dialog();
        r = KeyCredentialManager::RequestCreateAsync(&name, KeyCredentialCreationOption::FailIfExists)
            .and_then(|o| o.join()).map_err(|e| e.message().to_string())?;
    }
    let st = r.Status().map_err(|e| e.message().to_string())?;
    if st != KeyCredentialStatus::Success { return Err(status_text(st)); }
    let cred = r.Credential().map_err(|e| e.message().to_string())?;
    let buf = CryptographicBuffer::CreateFromByteArray(challenge).map_err(|e| e.message().to_string())?;
    raise_dialog();
    let sig = cred.RequestSignAsync(&buf).and_then(|o| o.join()).map_err(|e| e.message().to_string())?;
    let st = sig.Status().map_err(|e| e.message().to_string())?;
    if st != KeyCredentialStatus::Success { return Err(status_text(st)); }
    let mut out = windows::core::Array::<u8>::new();
    CryptographicBuffer::CopyToByteArray(&sig.Result().map_err(|e| e.message().to_string())?, &mut out)
        .map_err(|e| e.message().to_string())?;
    let mut h = Blake2s256::new();
    h.update(b"cardfold-hello-v1");
    h.update(&out[..]);
    Ok(h.finalize().into())
}

/// Hello für einen Tresor einrichten (fragt Hello ab). Blockiert: nur in einem eigenen Thread aufrufen.
pub fn enroll(p: &Path, password: &str) -> Result<(), String> {
    let mut challenge = [0u8; 32];
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut challenge).map_err(|e| e.to_string())?;
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let k = derive(&challenge, true)?;
    let ct = ChaCha20Poly1305::new(Key::from_slice(&k)).encrypt(Nonce::from_slice(&nonce), password.as_bytes())
        .map_err(|_| "Verschlüsseln fehlgeschlagen".to_string())?;
    let mut m = load();
    m.insert(key_of(p), serde_json::json!({ "challenge": B64.encode(challenge), "nonce": B64.encode(nonce), "ct": B64.encode(ct) }));
    store(&m)
}

/// Hauptpasswort per Hello zurückholen. Blockiert: nur in einem eigenen Thread aufrufen.
pub fn unlock(p: &Path) -> Result<String, String> {
    let m = load();
    let e = m.get(&key_of(p)).ok_or("Windows Hello ist für diesen Tresor nicht eingerichtet")?;
    let get = |k: &str| e.get(k).and_then(|v| v.as_str()).and_then(|s| B64.decode(s).ok()).ok_or("hello.json beschädigt");
    let (challenge, nonce, ct) = (get("challenge")?, get("nonce")?, get("ct")?);
    if nonce.len() != 12 { return Err("hello.json beschädigt".into()); }
    let k = derive(&challenge, false)?;
    let pw = ChaCha20Poly1305::new(Key::from_slice(&k)).decrypt(Nonce::from_slice(&nonce), ct.as_ref())
        .map_err(|_| "Der Hello-Schlüssel passt nicht mehr – bitte mit Passwort entsperren und Hello neu einschalten".to_string())?;
    String::from_utf8(pw).map_err(|_| "hello.json beschädigt".into())
}

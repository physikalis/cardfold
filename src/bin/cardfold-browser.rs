//! Vermittler für den Browser-Anschluss (Native Messaging). Der Browser startet dieses Programm, sobald die
//! Erweiterung „KeePassXC-Browser“ Cardfold sucht. Es reicht jede Nachricht an das laufende Cardfold weiter
//! (nur über 127.0.0.1, mit Zugangsschlüssel aus %APPDATA%\Cardfold\browser.json) und gibt die Antworten zurück.
//! Läuft Cardfold nicht oder ist der Anschluss aus, bekommt die Erweiterung „nicht verbunden“.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn read_frame(r: &mut impl Read) -> Option<Vec<u8>> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).ok()?;
    let n = u32::from_le_bytes(len) as usize;
    if n > 4 * 1024 * 1024 { return None; }
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn write_frame(w: &mut impl Write, data: &[u8]) -> std::io::Result<()> {
    w.write_all(&(data.len() as u32).to_le_bytes())?;
    w.write_all(data)?;
    w.flush()
}

fn port_file() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Cardfold").join("browser.json")
}

/// Welcher Browser? Firefox übergibt den Pfad der Beschreibungsdatei, Chrome-artige die Herkunft der Erweiterung.
fn browser_name() -> String {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = args.join(" ").to_lowercase();
    if all.contains("chrome-extension://oboonakemofpalcgghocfoadofidjkkk") { "Edge".into() }
    else if all.contains("chrome-extension://") { "Chrome".into() }
    else if all.contains("firefox") || all.contains("keepassxc-browser@keepassxc.org") || all.contains(".json") { "Firefox".into() }
    else { "Browser".into() }
}

type Out = Arc<Mutex<std::io::Stdout>>;

fn send_out(out: &Out, data: &[u8]) {
    let mut o = out.lock().unwrap();
    if write_frame(&mut *o, data).is_err() { std::process::exit(0); }
}

/// Verbindung zu Cardfold aufbauen und anmelden; Antworten von Cardfold laufen in einem eigenen Faden zum Browser.
fn connect(browser: &str, out: &Out, conn: &Arc<Mutex<Option<TcpStream>>>) -> bool {
    let Ok(text) = std::fs::read_to_string(port_file()) else { return false };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
    let (Some(port), Some(token)) = (v["port"].as_u64(), v["token"].as_str()) else { return false };
    let Ok(mut s) = TcpStream::connect_timeout(&([127, 0, 0, 1], port as u16).into(), std::time::Duration::from_secs(2)) else { return false };
    let _ = s.set_nodelay(true);
    let hello = serde_json::json!({"token": token, "browser": browser}).to_string();
    if write_frame(&mut s, hello.as_bytes()).is_err() { return false; }
    let Ok(mut r) = s.try_clone() else { return false };
    *conn.lock().unwrap() = Some(s);
    let (out, conn) = (out.clone(), conn.clone());
    std::thread::spawn(move || {
        while let Some(f) = read_frame(&mut r) { send_out(&out, &f); }
        // Cardfold beendet: Erweiterung soll ihre Anmeldungen vergessen.
        *conn.lock().unwrap() = None;
        send_out(&out, br#"{"action":"database-locked"}"#);
    });
    true
}

fn main() {
    let browser = browser_name();
    let out: Out = Arc::new(Mutex::new(std::io::stdout()));
    let conn: Arc<Mutex<Option<TcpStream>>> = Arc::new(Mutex::new(None));
    let mut stdin = std::io::stdin().lock();
    while let Some(msg) = read_frame(&mut stdin) {
        let mut sent = false;
        for _ in 0..2 {
            if conn.lock().unwrap().is_none() && !connect(&browser, &out, &conn) { break; }
            let mut g = conn.lock().unwrap();
            if let Some(s) = g.as_mut() {
                if write_frame(s, &msg).is_ok() { sent = true; break; }
                *g = None;
            }
        }
        if !sent {
            let action = serde_json::from_slice::<serde_json::Value>(&msg).ok().and_then(|v| v["action"].as_str().map(String::from)).unwrap_or_default();
            let err = serde_json::json!({"action": action, "errorCode": "5", "error": "Cardfold läuft nicht oder der Browser-Anschluss ist aus."});
            send_out(&out, err.to_string().as_bytes());
        }
    }
}

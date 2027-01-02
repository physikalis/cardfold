//! Vermittler für den Browser-Anschluss (Native Messaging). Der Browser startet dieses Programm, sobald die eigene
//! Erweiterung oder „KeePassXC-Browser“ Cardfold sucht. Es reicht jede Nachricht an das laufende Cardfold weiter
//! (nur über 127.0.0.1, mit Zugangsschlüssel aus browser.json im Datenordner) und gibt die Antworten zurück.
//!
//! Die Erweiterung tauscht ihre Schlüssel nur einmal und gibt nach „nicht verbunden“ ganz auf. Deshalb gehört der
//! Schlüsseltausch hierher und nicht ins Cardfold-Fenster: Startet Cardfold später oder neu, meldet sich der Vermittler
//! von selbst dort an und übergibt die Schlüssel. Bis dahin gilt der Tresor für die Erweiterung als gesperrt.
//! Will der Nutzer im Browser entsperren (`triggerUnlock`) und läuft Cardfold nicht, startet der Vermittler es.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "../browser_schluessel.rs"]
mod browser_schluessel;
#[path = "../datenort.rs"]
mod datenort;
use browser_schluessel::Schluessel;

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

fn port_file() -> PathBuf { datenort::config_dir().join("browser.json") }

/// Welcher Browser? Firefox übergibt den Pfad der Beschreibungsdatei, Chrome-artige die Herkunft der Erweiterung.
fn browser_name(all: &str) -> String {
    // pdffhmdngciaglkoonimfcmckehcpafo = KeePassXC-Browser aus dem Edge-Add-on-Store, oboonakemofpalcgghocfoadofidjkkk = Chrome Web Store
    if all.contains("chrome-extension://pdffhmdngciaglkoonimfcmckehcpafo") { "Edge".into() }
    else if all.contains("chrome-extension://") { "Chrome".into() }
    else if all.contains("firefox") || all.contains("keepassxc-browser@keepassxc.org") || all.contains(".json") { "Firefox".into() }
    else { "Browser".into() }
}

/// Die eigene Erweiterung: Firefox nennt ihre Kennung; Chrome-artige Browser nennen nur die Herkunft, hier alles außer
/// den beiden Kennungen von KeePassXC-Browser. Starten darf uns ohnehin nur, wer in der Beschreibungsdatei steht.
fn eigene(all: &str) -> bool {
    all.contains("cardfold@physikalis.de") || (all.contains("chrome-extension://") && !all.contains("pdffhmdngciaglkoonimfcmckehcpafo") && !all.contains("oboonakemofpalcgghocfoadofidjkkk"))
}

#[derive(Clone)]
struct Wer { browser: String, eigene: bool }

/// Cardfold neben dem Vermittler starten, höchstens alle 10 Sekunden.
fn cardfold_starten(zuletzt: &mut Option<Instant>) -> bool {
    if zuletzt.is_some_and(|z| z.elapsed() < Duration::from_secs(10)) { return true; }
    let Ok(exe) = std::env::current_exe().map(|e| e.with_file_name(format!("Cardfold{}", std::env::consts::EXE_SUFFIX))) else { return false };
    if !exe.is_file() { return false; }
    let befehl = || { let mut c = std::process::Command::new(&exe); c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()); c };
    #[cfg(windows)]
    let gestartet = {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
        use std::os::windows::io::AsRawHandle;
        // Cardfold darf die Leitungen zum Browser nicht erben, sonst bleiben sie nach dem Vermittler offen.
        for h in [std::io::stdin().as_raw_handle(), std::io::stdout().as_raw_handle(), std::io::stderr().as_raw_handle()] { unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0); } }
        // Der Browser beendet beim Schließen alles in seinem Auftrag („Job“); Cardfold soll weiterlaufen.
        const AUS_DEM_JOB: u32 = 0x0100_0000;
        befehl().creation_flags(AUS_DEM_JOB).spawn().or_else(|_| befehl().spawn())
    };
    // Eigene Prozessgruppe: Der Browser beendet beim Schließen die des Vermittlers; Cardfold soll weiterlaufen.
    #[cfg(unix)]
    let gestartet = std::os::unix::process::CommandExt::process_group(&mut befehl(), 0).spawn()
        .map(|mut c| { std::thread::spawn(move || c.wait()); });
    *zuletzt = Some(Instant::now());
    gestartet.is_ok()
}

fn send_out(data: &[u8]) {
    if write_frame(&mut std::io::stdout().lock(), data).is_err() { std::process::exit(0); }
}

#[derive(Default)]
struct Zustand {
    conn: Option<TcpStream>,
    /// Zählt die Verbindungen: Das Ende einer alten darf eine inzwischen neue nicht austragen.
    nr: u64,
    schluessel: Option<Schluessel>,
    /// Inhalt der Portdatei beim letzten Fehlschlag: denselben (veralteten) Port nicht bei jeder Nachricht neu versuchen.
    vergeblich: String,
    /// Gerade getrennt oder in der kurzen Frist nicht erreicht: einmal sofort in Ruhe neu versuchen, falls Cardfold doch läuft.
    sofort: bool,
}

/// Verbindung aufbauen und beide Seiten prüfen; ohne Sperre, denn ein toter Port antwortet unter Windows erst nach Sekunden.
/// `frist` je Schritt: Ein laufendes Cardfold antwortet hier sofort, auch wenn seine Oberfläche beschäftigt ist.
fn anmelden(wer: &Wer, info: &str, frist: Duration) -> Option<TcpStream> {
    let v: Value = serde_json::from_str(info).ok()?;
    let (port, token) = (v["port"].as_u64()?, v["token"].as_str()?);
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], u16::try_from(port).ok()?).into(), frist).ok()?;
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(frist));
    let mut n = [0u8; 24];
    getrandom::fill(&mut n).ok()?;
    let frage: String = n.iter().map(|b| format!("{b:02x}")).collect();
    let hallo = json!({"browser": wer.browser, "eigene": wer.eigene, "frage": frage, "nachweis": browser_schluessel::nachweis(token, &frage, "vermittler")});
    write_frame(&mut s, hallo.to_string().as_bytes()).ok()?;
    // Erst wenn Cardfold sich ausweist, bekommt es die Schlüssel der Erweiterung.
    let a: Value = serde_json::from_slice(&read_frame(&mut s)?).ok()?;
    if !browser_schluessel::gleich(a["nachweis"].as_str()?, &browser_schluessel::nachweis(token, &frage, "cardfold")) { return None; }
    let _ = s.set_read_timeout(None);
    Some(s)
}

/// true = jetzt neu verbunden.
fn verbinden(wer: &Wer, z: &Arc<Mutex<Zustand>>, auch_vergeblich: bool, frist: Duration) -> bool {
    let Ok(info) = std::fs::read_to_string(port_file()) else { return false };
    { let g = z.lock().unwrap(); if g.conn.is_some() || (!auch_vergeblich && g.vergeblich == info) { return false; } }
    let neu = anmelden(wer, &info, frist);
    let mut g = z.lock().unwrap();
    if g.conn.is_some() { return false; }
    let Some(mut s) = neu else { g.vergeblich = info; g.sofort = frist < Duration::from_secs(1); return false };
    if let Some(k) = &g.schluessel { if write_frame(&mut s, k.uebergabe().to_string().as_bytes()).is_err() { return false; } }
    let Ok(mut r) = s.try_clone() else { return false };
    // Unter Windows hat jede Kopie ihre eigene Frist.
    if r.set_read_timeout(None).is_err() { return false; }
    g.vergeblich.clear();
    g.conn = Some(s);
    g.nr += 1;
    let (nr, z) = (g.nr, z.clone());
    std::thread::spawn(move || {
        while let Some(f) = read_frame(&mut r) { send_out(&f); }
        // Cardfold beendet: Erweiterung soll ihre Anmeldungen vergessen. Eine liegen gebliebene Portdatei gilt als veraltet.
        let abgeloest = {
            let mut g = z.lock().unwrap();
            let abgeloest = g.nr != nr;
            if !abgeloest {
                g.conn = None;
                g.vergeblich = std::fs::read_to_string(port_file()).unwrap_or_default();
                g.sofort = true;
            }
            abgeloest
        };
        // „getrennt“ liest nur die eigene Erweiterung: Auf laufende Anfragen kommt keine Antwort mehr.
        send_out(br#"{"action":"database-locked","getrennt":true}"#);
        if abgeloest { send_out(br#"{"action":"database-unlocked"}"#); }
    });
    true
}

/// Weiterreichen; false = keine Verbindung.
fn weiter(z: &Mutex<Zustand>, daten: &[u8]) -> bool {
    let mut g = z.lock().unwrap();
    let Some(s) = g.conn.as_mut() else { return false };
    if write_frame(s, daten).is_ok() { return true; }
    g.conn = None;
    false
}

fn main() {
    let all = std::env::args().skip(1).collect::<Vec<_>>().join(" ").to_lowercase();
    let wer = Wer { browser: browser_name(&all), eigene: eigene(&all) };
    let z = Arc::new(Mutex::new(Zustand::default()));
    {
        let (wer, z) = (wer.clone(), z.clone());
        std::thread::spawn(move || for n in 1u32.. {
            std::thread::sleep(Duration::from_secs(1));
            // Cardfold ist (wieder) da: Die Erweiterung fragt daraufhin selbst nach, ob der Tresor offen ist.
            let sofort = std::mem::take(&mut z.lock().unwrap().sofort);
            if verbinden(&wer, &z, sofort || n % 20 == 0, Duration::from_secs(2)) { send_out(br#"{"action":"database-unlocked"}"#); }
        });
    }
    let mut gestartet = None;
    let mut stdin = std::io::stdin().lock();
    while let Some(msg) = read_frame(&mut stdin) {
        let v: Value = serde_json::from_slice(&msg).unwrap_or_default();
        let action = v["action"].as_str().unwrap_or("");
        if action == "change-public-keys" {
            if let Some((k, antwort)) = browser_schluessel::tausch(&v) {
                let u = k.uebergabe().to_string();
                z.lock().unwrap().schluessel = Some(k);
                weiter(&z, u.as_bytes());
                send_out(antwort.to_string().as_bytes());
                continue;
            }
        }
        if weiter(&z, &msg) { continue; }
        // Die Erweiterung wartet nur 500 ms auf die Antwort.
        verbinden(&wer, &z, false, Duration::from_millis(150));
        if weiter(&z, &msg) { continue; }
        let text = if v["triggerUnlock"] == "true" && cardfold_starten(&mut gestartet) { "Cardfold wird gestartet." } else { "Cardfold läuft nicht oder der Browser-Anschluss ist aus." };
        // „Tresor geschlossen“ statt „nicht verbunden“: Danach würde die Erweiterung nie wieder nachfragen.
        let err = json!({"action": action, "errorCode": "1", "error": text});
        send_out(err.to_string().as_bytes());
    }
}

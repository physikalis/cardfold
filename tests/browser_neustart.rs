//! Der Vermittler `cardfold-browser.exe` übersteht, dass Cardfold später startet oder neu gestartet wird: Die Erweiterung
//! tauscht ihre Schlüssel nur einmal und darf nie „nicht verbunden“ (Fehler 5) oder „kein Schlüssel“ (Fehler 3) sehen.

#[path = "../src/browser_schluessel.rs"]
mod browser_schluessel;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use browser_schluessel::{nachweis, random_key, Schluessel};
use crypto_box::{aead::Aead, PublicKey, SalsaBox};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

fn lesen(r: &mut impl Read) -> Option<Value> {
    let mut n = [0u8; 4];
    r.read_exact(&mut n).ok()?;
    let mut b = vec![0u8; u32::from_le_bytes(n) as usize];
    r.read_exact(&mut b).ok()?;
    serde_json::from_slice(&b).ok()
}
fn schreiben(w: &mut impl Write, v: &Value) {
    let b = v.to_string();
    w.write_all(&(b.len() as u32).to_le_bytes()).unwrap();
    w.write_all(b.as_bytes()).unwrap();
    w.flush().unwrap();
}

/// Lauscher wie in Cardfold; legt die Portdatei ab.
fn cardfold(ordner: &Path, token: &str) -> TcpListener {
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    std::fs::write(ordner.join("browser.json"), json!({"port": l.local_addr().unwrap().port(), "token": token}).to_string()).unwrap();
    l
}
/// Begrüßung annehmen; `echt` = richtiger Gegennachweis.
fn annehmen(l: &TcpListener, token: &str, echt: bool) -> TcpStream {
    l.set_nonblocking(true).unwrap();
    let ende = Instant::now() + Duration::from_secs(30);
    let mut c = loop {
        match l.accept() { Ok((c, _)) => break c, Err(_) if Instant::now() < ende => std::thread::sleep(Duration::from_millis(50)), Err(e) => panic!("keine Verbindung: {e}") }
    };
    c.set_nonblocking(false).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let h = lesen(&mut c).unwrap();
    assert!(!h.to_string().contains(token), "Zugangsschlüssel im Klartext gesendet");
    let frage = h["frage"].as_str().unwrap();
    assert_eq!(h["nachweis"].as_str().unwrap(), nachweis(token, frage, "vermittler"));
    assert_eq!(h["browser"], "Firefox");
    let n = nachweis(if echt { token } else { "falsch" }, frage, "cardfold");
    schreiben(&mut c, &json!({"nachweis": n}));
    c
}

struct Ende(Child);
impl Drop for Ende { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }

fn naechste(rx: &Receiver<Value>) -> Value { rx.recv_timeout(Duration::from_secs(30)).expect("keine Nachricht an den Browser") }

#[test]
fn erweiterung_bleibt_ueber_neustarts_verbunden() {
    let basis = std::env::temp_dir().join(format!("cardfold-browsertest-{}", std::process::id()));
    let ordner = basis.join("Cardfold");
    std::fs::create_dir_all(&ordner).unwrap();
    // Alle drei Wege von datenort::profile_dir, damit der Test nie die echten Einstellungen anfasst.
    let mut kind = Command::new(env!("CARGO_BIN_EXE_cardfold-browser")).arg("C:\\x\\cardfold-browser-firefox.json").arg("keepassxc-browser@keepassxc.org")
        .env("APPDATA", &basis).env("XDG_CONFIG_HOME", &basis).env("HOME", &basis).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (mut ein, mut aus) = (kind.stdin.take().unwrap(), kind.stdout.take().unwrap());
    let _ende = Ende(kind);
    let (tx, rx) = channel();
    std::thread::spawn(move || while let Some(v) = lesen(&mut aus) { if tx.send(v).is_err() { break; } });

    // 1. Firefox startet vor Cardfold: Schlüsseltausch gelingt trotzdem, danach „Tresor geschlossen“.
    let sk = random_key();
    let pk = B64.encode(sk.public_key().as_bytes());
    schreiben(&mut ein, &json!({"action": "change-public-keys", "publicKey": pk, "nonce": B64.encode([5u8; 24]), "clientID": "firefox-1"}));
    let a = naechste(&rx);
    assert_eq!((a["success"].as_str(), a["action"].as_str()), (Some("true"), Some("change-public-keys")));
    assert_eq!(B64.decode(a["nonce"].as_str().unwrap()).unwrap()[..2], [6, 5]);
    let server = PublicKey::from(<[u8; 32]>::try_from(B64.decode(a["publicKey"].as_str().unwrap()).unwrap()).unwrap());
    let kiste = SalsaBox::new(&server, &sk);
    let frage = |n: u8| json!({"action": "get-databasehash", "clientID": "firefox-1", "nonce": B64.encode([n; 24]),
                                "message": B64.encode(kiste.encrypt((&[n; 24]).into(), b"{\"action\":\"get-databasehash\"}".as_slice()).unwrap())});
    schreiben(&mut ein, &frage(1));
    assert_eq!(naechste(&rx)["errorCode"], "1");

    // 2. Ein fremdes Programm auf dem Port weist sich nicht aus: Es bekommt keine Schlüssel.
    let l = cardfold(&ordner, "zugang-0");
    let mut fremd = annehmen(&l, "zugang-0", false);
    assert!(lesen(&mut fremd).is_none(), "Schlüssel an ein fremdes Programm gegeben");
    drop((l, fremd));

    // 3. Cardfold startet, wird beendet und startet neu: jedes Mal ohne Zutun wieder verbunden, mit denselben Schlüsseln.
    for lauf in 1..=2u8 {
        let token = format!("zugang-{lauf}");
        let l = cardfold(&ordner, &token);
        let mut c = annehmen(&l, &token, true);
        let k = Schluessel::aus_uebergabe(&lesen(&mut c).unwrap()).expect("Schlüssel nicht übergeben");
        assert_eq!((k.client_id.as_str(), k.pk.as_bytes()), ("firefox-1", sk.public_key().as_bytes()));
        assert_eq!(naechste(&rx)["action"], "database-unlocked");
        schreiben(&mut ein, &frage(10 + lauf));
        let m = lesen(&mut c).unwrap();
        let klar = SalsaBox::new(&k.pk, &k.sk).decrypt((&[10 + lauf; 24]).into(), B64.decode(m["message"].as_str().unwrap()).unwrap().as_slice());
        assert_eq!(klar.expect("Nachricht nach dem Neustart nicht lesbar"), b"{\"action\":\"get-databasehash\"}");
        schreiben(&mut c, &json!({"action": "antwort", "lauf": lauf}));
        assert_eq!(naechste(&rx)["lauf"], lauf);
        drop((l, c));
        assert_eq!(naechste(&rx)["action"], "database-locked");
        schreiben(&mut ein, &frage(20 + lauf));
        assert_eq!(naechste(&rx)["errorCode"], "1");
    }
    drop(ein);
    let _ = std::fs::remove_dir_all(&basis);
}

/// „Entsperren“ im Browser startet das Cardfold neben dem Vermittler. Hier steht dort nur eine Kopie des Vermittlers selbst
/// (endet ohne Eingabe sofort), nie die echte Oberfläche.
#[test]
fn entsperren_startet_cardfold() {
    let basis = std::env::temp_dir().join(format!("cardfold-starttest-{}", std::process::id()));
    std::fs::create_dir_all(basis.join("Cardfold")).unwrap();
    // Veraltete Portdatei eines abgestürzten Cardfold: darf die Antwort nicht über die 500 ms der Erweiterung hinaus verzögern.
    let tot = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    std::fs::write(basis.join("Cardfold/browser.json"), json!({"port": tot, "token": "alt"}).to_string()).unwrap();
    // Programme in einem eigenen Ordner: Ohne Endung .exe hieße das Programm unter Linux wie der Datenordner.
    std::fs::create_dir_all(basis.join("programm")).unwrap();
    let name = |n: &str| basis.join("programm").join(format!("{n}{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_cardfold-browser"), name("cardfold-browser")).unwrap();
    let antwort = |entsperren: &str| {
        let mut kind = Command::new(name("cardfold-browser")).arg("C:\\x\\cardfold-eigen-firefox.json").arg("cardfold@physikalis.de")
            .env("APPDATA", &basis).env("XDG_CONFIG_HOME", &basis).env("HOME", &basis).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (mut ein, mut aus) = (kind.stdin.take().unwrap(), kind.stdout.take().unwrap());
        let _ende = Ende(kind);
        let t = Instant::now();
        schreiben(&mut ein, &json!({"action": "get-databasehash", "triggerUnlock": entsperren}));
        let a = lesen(&mut aus).unwrap();
        assert!(t.elapsed() < Duration::from_millis(2000), "Antwort nach {:?}", t.elapsed());
        assert_eq!(a["errorCode"], "1");
        a["error"].as_str().unwrap().to_string()
    };
    assert!(antwort("true").contains("läuft nicht"), "ohne Cardfold.exe daneben");
    std::fs::copy(env!("CARGO_BIN_EXE_cardfold-browser"), name("Cardfold")).unwrap();
    assert!(antwort("false").contains("läuft nicht"));
    assert!(antwort("true").contains("wird gestartet"));
    std::thread::sleep(Duration::from_millis(500));
    let _ = std::fs::remove_dir_all(&basis);
}

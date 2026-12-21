//! Testpartner ohne Fenster für den Abgleich im echten WLAN (gleiche Ports wie Cardfold).
//! Aufruf: abgleichpartner <tresor.kdbx>, Passwort in CARDFOLD_PW.
//! Bietet eine Kopplung an (Code und QR-Inhalt stehen in der Ausgabe), arbeitet Abgleiche ein.
//! Liegt im Ordner des Tresors eine Datei „aendern“, ändert er die Notiz der Amex-Karte und gleicht ab;
//! „koppeln“ bietet erneut eine Kopplung an; „ende“ beendet.
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../design.rs"] #[allow(dead_code)] mod design;
#[path = "../templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../types.rs"] #[allow(dead_code)] mod types;
#[path = "../vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../sync.rs"] #[allow(dead_code)] mod sync;

use std::io::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use sync::{Engine, Event};
use vault::Vault;

const IID: &str = "partner-laptop";

fn log(s: impl AsRef<str>) {
    println!("{} {}", chrono::Local::now().format("%H:%M:%S"), s.as_ref());
    let _ = std::io::stdout().flush();
}

fn offer(e: &Engine, v: &Vault) {
    let code = sync::new_pair_code();
    e.offer_pairing(&v.sync_group().unwrap().sync_id, &code);
    let ips: Vec<String> = sync::local_addrs().iter().map(|(ip, _)| ip.to_string()).collect();
    let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    log(format!("KOPPELN Code {code} · QR cardfold-pair:1:{digits}:{}:{}", e.port(), ips.join(",")));
}

fn main() {
    let path = PathBuf::from(std::env::args().nth(1).expect("Tresor"));
    let dir = path.parent().unwrap().to_path_buf();
    let pw = std::env::var("CARDFOLD_PW").expect("CARDFOLD_PW");
    let mut v = Vault::open(&path, &pw).expect("Tresor");
    v.sync_setup("Laptop (Test)", IID).unwrap();
    let (tx, rx) = mpsc::channel::<Event>();
    let e = Engine::start(IpAddr::V4(Ipv4Addr::UNSPECIFIED), sync::TCP_PORT, sync::UDP_PORT, move |ev| { let _ = tx.send(ev); }).expect("Netz");
    log(format!("TCP {} · Adressen {:?} · {} Einträge · Geräte {:?}", e.port(), sync::local_addrs(), v.entries().0.len(),
                v.sync_members().iter().map(|m| m.name.clone()).collect::<Vec<_>>()));
    e.set_vault(v.sync_snapshot(IID).unwrap());
    let sid = v.sync_group().unwrap().sync_id;
    if v.sync_members().len() <= 1 { offer(&e, &v); }
    loop {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(Event::PairedHost { member, .. }) => {
                log(format!("GEKOPPELT {} ({})", member.name, member.kind));
                let mut m = v.sync_members(); m.retain(|x| x.id != member.id); m.push(member); v.set_sync_members(&m); v.save().unwrap();
                e.set_vault(v.sync_snapshot(IID).unwrap());
            }
            Ok(Event::Received { from_name, bytes, pw, .. }) => {
                match v.merge_transfer(&bytes, &pw) {
                    Ok(n) => log(format!("EMPFANGEN von {from_name}: {n} Änderungen eingearbeitet")),
                    Err(err) => log(format!("FEHLER beim Einarbeiten: {err}")),
                }
                e.set_vault(v.sync_snapshot(IID).unwrap());
                let (live, bin) = v.entries();
                log(format!("  Stand: {} Einträge, Papierkorb {}, Titel: {}", live.len(), bin.len(),
                            live.iter().map(|x| x.title.as_str()).collect::<Vec<_>>().join(" | ")));
            }
            Ok(Event::Done { from_name, exchanged, .. }) => log(format!("FERTIG mit {from_name}, ausgetauscht: {exchanged}")),
            Ok(Event::PairFailed(s)) => log(format!("KOPPLUNG FEHLGESCHLAGEN {s}")),
            Ok(Event::Error(s)) => log(format!("Fehler {s}")),
            Ok(Event::Found { label, addr }) => log(format!("gefunden {label} {addr}")),
            Ok(Event::Joined { .. }) => {}
            Ok(other) => log(format!("{other:?}").chars().take(200).collect::<String>()),
            Err(_) => {}
        }
        if dir.join("aendern").exists() {
            let _ = std::fs::remove_file(dir.join("aendern"));
            let (live, _) = v.entries();
            if let Some(mut a) = live.into_iter().find(|x| x.title.starts_with("American Express")) {
                let note = format!("am Laptop geändert {}", chrono::Local::now().format("%H:%M:%S"));
                a.set("Notes", &note);
                v.upsert(&a).unwrap();
                log(format!("GEÄNDERT Amex-Notiz: {note}"));
                e.set_vault(v.sync_snapshot(IID).unwrap());
                e.sync_now(&sid);
            }
        }
        if dir.join("koppeln").exists() { let _ = std::fs::remove_file(dir.join("koppeln")); offer(&e, &v); }
        if dir.join("ende").exists() { let _ = std::fs::remove_file(dir.join("ende")); log("ENDE"); break; }
    }
}

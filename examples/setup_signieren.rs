//! Unterschreibt ein Setup für das Update am PC (siehe src/update.rs) und prüft die Unterschrift gleich.
//!
//! cargo run --example setup_signieren -- anlegen <Schlüsseldatei>
//! cargo run --example setup_signieren -- <Schlüsseldatei> <Setup.exe> <Version> <Build>
//!
//! Das Passwort des Schlüssels kommt aus der Umgebungsvariablen CF_PW, nie aus der Befehlszeile.

use minisign::{KeyPair, SecretKeyBox};
use std::io::Cursor;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let pw = std::env::var("CF_PW").ok().filter(|p| p.len() >= 20).expect("CF_PW fehlt");
    match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["anlegen", datei] => {
            assert!(!std::path::Path::new(datei).exists(), "Schlüsseldatei gibt es schon");
            let KeyPair { pk, sk } = KeyPair::generate_encrypted_keypair(Some(pw)).expect("Schlüssel");
            std::fs::write(datei, sk.to_box(Some("Cardfold Setup")).expect("Schlüssel").to_string()).expect("Schreiben");
            println!("{}", pk.to_base64());
        }
        [key, setup, version, build] => {
            let sk = SecretKeyBox::from_string(&std::fs::read_to_string(key).expect("Schlüsseldatei")).and_then(|b| b.into_secret_key(Some(pw))).expect("Schlüssel öffnen");
            let pk = minisign::PublicKey::from_secret_key(&sk).expect("Schlüssel");
            let inhalt = std::fs::read(setup).expect("Setup lesen");
            let kommentar = format!("cardfold-setup {version} {build}");
            let sig = minisign::sign(Some(&pk), &sk, Cursor::new(&inhalt), Some(&kommentar), Some("Cardfold Setup")).expect("Unterschreiben").to_string();
            let k = minisign_verify::PublicKey::from_base64(&pk.to_base64()).expect("Schlüssel");
            let s = minisign_verify::Signature::decode(&sig).expect("Unterschrift");
            k.verify(&inhalt, &s, false).expect("Gegenprobe");
            assert_eq!(s.trusted_comment(), kommentar);
            std::fs::write(format!("{setup}.minisig"), sig).expect("Schreiben");
            println!("Unterschrieben: {setup}.minisig ({kommentar})");
        }
        _ => panic!("Aufruf siehe Dateikopf"),
    }
}

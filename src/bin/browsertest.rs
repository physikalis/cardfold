//! Testclient für den Browser-Anschluss: spielt die Erweiterung KeePassXC-Browser über `cardfold-browser.exe`.
//! Aufruf: browsertest <Pfad zu cardfold-browser.exe> <Verknüpfungsdatei> <Schritt…>
//! Nachrichten wie in background/keepass.js; „save“, „update“, „groups“ und „group“ brauchen vorher „test“ oder „assoc“.
//! Schritte: keys, hash, assoc, test, logins=<url>, save=<url>,<user>,<pass>, update=<uuid>,<pass>, gen, groups, group=<Pfad>, lock, wait=<Sekunden>

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use crypto_box::{aead::Aead, PublicKey, SalsaBox, SecretKey};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;

fn rnd<const N: usize>() -> [u8; N] { let mut b = [0u8; N]; getrandom::fill(&mut b).unwrap(); b }

fn inc(n: &[u8]) -> Vec<u8> { let mut v = n.to_vec(); for b in v.iter_mut() { let (r, c) = b.overflowing_add(1); *b = r; if !c { break; } } v }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut child = Command::new(&a[1]).arg("C:\\x\\cardfold-browser-firefox.json").arg("keepassxc-browser@keepassxc.org")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("Vermittler startet nicht");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<Value>();
    std::thread::spawn(move || loop {
        let mut l = [0u8; 4];
        if stdout.read_exact(&mut l).is_err() { break; }
        let mut b = vec![0u8; u32::from_le_bytes(l) as usize];
        if stdout.read_exact(&mut b).is_err() { break; }
        let v: Value = serde_json::from_slice(&b).unwrap();
        if v["action"] == "database-locked" || v["action"] == "database-unlocked" { println!("<< Signal: {v}"); continue; }
        let _ = tx.send(v);
    });
    let send = |stdin: &mut std::process::ChildStdin, v: &Value| {
        let s = v.to_string();
        stdin.write_all(&(s.len() as u32).to_le_bytes()).unwrap();
        stdin.write_all(s.as_bytes()).unwrap();
        stdin.flush().unwrap();
    };
    let sk = SecretKey::from(rnd::<32>());
    let my_pk = B64.encode(sk.public_key().as_bytes());
    let client_id = B64.encode(rnd::<24>());
    let assoc_file = std::path::PathBuf::from(&a[2]);
    let mut assoc: Option<(String, String)> = std::fs::read_to_string(&assoc_file).ok().and_then(|t| { let v: Value = serde_json::from_str(&t).ok()?; Some((v["id"].as_str()?.into(), v["key"].as_str()?.into())) });
    let mut server: Option<PublicKey> = None;
    let mut call = |stdin: &mut std::process::ChildStdin, server: &Option<PublicKey>, inner: Value, wait: u64| -> Value {
        let n = rnd::<24>();
        let action = inner["action"].as_str().unwrap().to_string();
        let b = SalsaBox::new(server.as_ref().unwrap(), &sk);
        let msg = B64.encode(b.encrypt((&n).into(), inner.to_string().as_bytes()).unwrap());
        send(stdin, &json!({"action": action, "message": msg, "nonce": B64.encode(n), "clientID": client_id, "triggerUnlock": "false"}));
        let r = rx.recv_timeout(std::time::Duration::from_secs(wait)).expect("keine Antwort");
        if r.get("errorCode").is_some() { return r; }
        let rn = B64.decode(r["nonce"].as_str().unwrap()).unwrap();
        assert_eq!(rn, inc(&n), "Nonce");
        let n2: [u8; 24] = rn.try_into().unwrap();
        let plain = b.decrypt((&n2).into(), B64.decode(r["message"].as_str().unwrap()).unwrap().as_slice()).expect("Antwort nicht entschlüsselbar");
        let v: Value = serde_json::from_slice(&plain).unwrap();
        assert_eq!(v["success"], "true");
        assert_eq!(v["nonce"], r["nonce"]);
        v
    };
    for step in &a[3..] {
        let (cmd, arg) = step.split_once('=').unwrap_or((step.as_str(), ""));
        let keys = || assoc.clone().map(|(i, k)| json!([{"id": i, "key": k}])).unwrap_or(json!([]));
        let out = match cmd {
            "keys" => {
                let n = rnd::<24>();
                send(&mut stdin, &json!({"action": "change-public-keys", "publicKey": my_pk, "nonce": B64.encode(n), "clientID": client_id}));
                let r = rx.recv_timeout(std::time::Duration::from_secs(10)).expect("keine Antwort");
                if r["success"] == "true" {
                    assert_eq!(B64.decode(r["nonce"].as_str().unwrap()).unwrap(), inc(&n));
                    server = Some(PublicKey::from(<[u8; 32]>::try_from(B64.decode(r["publicKey"].as_str().unwrap()).unwrap()).unwrap()));
                }
                r
            }
            "hash" => call(&mut stdin, &server, json!({"action": "get-databasehash", "connectedKeys": []}), 10),
            "assoc" => {
                let id_key = B64.encode(SecretKey::from(rnd::<32>()).public_key().as_bytes());
                let r = call(&mut stdin, &server, json!({"action": "associate", "key": my_pk, "idKey": id_key}), 300);
                if let Some(id) = r["id"].as_str() {
                    assoc = Some((id.into(), id_key.clone()));
                    std::fs::write(&assoc_file, json!({"id": id, "key": id_key}).to_string()).unwrap();
                }
                r
            }
            "test" => { let (i, k) = assoc.clone().unwrap_or_default(); call(&mut stdin, &server, json!({"action": "test-associate", "id": i, "key": k}), 10) }
            "logins" => call(&mut stdin, &server, json!({"action": "get-logins", "id": assoc.clone().unwrap_or_default().0, "url": arg, "keys": keys(), "submitUrl": arg}), 10),
            "save" => {
                let p: Vec<&str> = arg.splitn(3, ',').collect();
                let i = assoc.clone().unwrap_or_default().0;
                call(&mut stdin, &server, json!({"action": "set-login", "url": p[0], "submitUrl": p[0], "login": p[1], "password": p[2], "id": i}), 300)
            }
            "update" => {
                let p: Vec<&str> = arg.splitn(2, ',').collect();
                let i = assoc.clone().unwrap_or_default().0;
                call(&mut stdin, &server, json!({"action": "set-login", "url": "https://x", "uuid": p[0], "submitUrl": "https://x", "login": "", "password": p[1], "id": i}), 300)
            }
            "gen" => call(&mut stdin, &server, json!({"action": "generate-password", "requestID": "1a2b3c4d"}), 10),
            "groups" => call(&mut stdin, &server, json!({"action": "get-database-groups"}), 10),
            "group" => call(&mut stdin, &server, json!({"action": "create-new-group", "groupName": arg}), 10),
            "lock" => call(&mut stdin, &server, json!({"action": "lock-database"}), 10),
            "wait" => { std::thread::sleep(std::time::Duration::from_secs(arg.parse().unwrap_or(1))); json!({"ok": "gewartet"}) }
            _ => json!({"unbekannt": step}),
        };
        println!(">> {step}\n   {out}");
    }
    drop(stdin);
    let _ = child.wait();
}

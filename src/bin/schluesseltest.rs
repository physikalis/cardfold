//! Probe Schlüsseldatei: anlegen, setzen, mit/ohne öffnen; Datei für keepassxc-cli ablegen.
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../design.rs"] #[allow(dead_code)] mod design;
#[path = "../templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../types.rs"] #[allow(dead_code)] mod types;
#[path = "../vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../sync.rs"] #[allow(dead_code)] mod sync;
#[path = "../keyfile.rs"] mod keyfile;
use vault::Vault;
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("S.kdbx"); let _ = std::fs::remove_file(&p);
    let mut v = Vault::create(&p, "test1234", "Schlüsselprobe").unwrap();
    let mut e = v.new_entry("login"); e.title = "Probe".into(); v.upsert(&e).unwrap();
    let k = keyfile::new_keyfile().unwrap();
    std::fs::write(dir.join("S.keyx"), &k).unwrap();
    v.set_keyfile(Some(k.clone())).unwrap();
    drop(v);
    println!("ohne Datei: {}", if Vault::open(&p, "test1234").is_err() { "abgelehnt (richtig)" } else { "GEÖFFNET (falsch)" });
    println!("mit Datei:  {}", if Vault::open_with(&p, "test1234", Some(k)).is_ok() { "geöffnet (richtig)" } else { "ABGELEHNT (falsch)" });
}
